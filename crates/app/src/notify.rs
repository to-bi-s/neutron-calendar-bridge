//! Notifications, as each system shows them. A click opens the window on the page the notification is about.
//! Which ones are shown, and how bursts are summed up, is the bridge's (neutron_bridge::notices).

use std::sync::Arc;

use neutron_bridge::notices::{Display, Notice};
use tauri::AppHandle;

use crate::window;

pub fn display(app: &AppHandle) -> Arc<dyn Display> {
    Arc::new(system::Shown::new(app.clone()))
}

/// Once the app has started. (On the main thread.)
pub fn prepare(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    system::prepare(app);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

fn page_of(notice: &Notice) -> String {
    serde_json::to_value(notice.page).ok().and_then(|page| page.as_str().map(str::to_string)).unwrap_or_else(|| "overview".into())
}

/// A notification was clicked.
fn open(app: &AppHandle, page: String, account: Option<String>) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || window::open(&handle, &page, account.as_deref()));
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod system {
    use super::*;

    pub struct Shown;
    impl Shown {
        pub fn new(_app: AppHandle) -> Self {
            Shown
        }
    }
    impl Display for Shown {
        fn show(&self, _notice: &Notice) -> u64 {
            0
        }
        fn close(&self, _shown: u64) {}
    }
}

#[cfg(target_os = "linux")]
mod system {
    use std::{collections::HashMap, sync::{Mutex, atomic::{AtomicU64, Ordering}}};

    use super::*;

    /// Through the desktop's notification service. Each waits in a thread of its own for its click or its end.
    pub struct Shown {
        app: AppHandle,
        last: AtomicU64,
        /// Told to close: its thread closes it.
        closing: Arc<Mutex<HashMap<u64, std::sync::mpsc::Sender<()>>>>,
    }

    impl Shown {
        pub fn new(app: AppHandle) -> Self {
            Shown { app, last: AtomicU64::new(0), closing: Arc::default() }
        }
    }

    impl Display for Shown {
        fn show(&self, notice: &Notice) -> u64 {
            let number = self.last.fetch_add(1, Ordering::Relaxed) + 1;
            let body = match &notice.subtitle {
                Some(subtitle) => format!("{subtitle}\n{}", notice.body),
                None => notice.body.clone(),
            };
            let (app, page, account, closing) = (self.app.clone(), page_of(notice), notice.account_id.clone(), self.closing.clone());
            let (close, closed) = std::sync::mpsc::channel();
            closing.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(number, close);
            let title = notice.title.clone();
            std::thread::spawn(move || {
                let shown = notify_rust::Notification::new().appname(crate::shell::DISPLAY_NAME).icon("neutron-calendar-bridge").summary(&title).body(&body).action("default", "Open").show();
                match shown {
                    Ok(handle) => {
                        let id = handle.id();
                        // (its own thread, so that a close can come while the click is waited for)
                        let waiting = std::thread::spawn(move || handle.wait_for_action(|action| if action == "default" { open(&app, page, account) }));
                        if closed.recv().is_ok() {
                            let _ = std::process::Command::new("gdbus")
                                .args(["call", "--session", "--dest", "org.freedesktop.Notifications", "--object-path", "/org/freedesktop/Notifications", "--method", "org.freedesktop.Notifications.CloseNotification", &id.to_string()])
                                .output();
                        }
                        let _ = waiting.join();
                    }
                    Err(error) => log::warn!("[app] a notification could not be shown: {error}"),
                }
                closing.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&number);
            });
            number
        }

        fn close(&self, shown: u64) {
            if let Some(close) = self.closing.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&shown) {
                let _ = close.send(());
            }
        }
    }
}

#[cfg(windows)]
mod system {
    use std::sync::atomic::{AtomicU64, Ordering};

    use tauri_winrt_notification::Toast;

    use super::*;

    /// The name Windows knows the app's shortcut by: only such an app may show notifications.
    const APP_ID: &str = "io.github.to-bi-s.neutron-calendar-bridge";

    pub struct Shown {
        app: AppHandle,
        last: AtomicU64,
    }

    impl Shown {
        pub fn new(app: AppHandle) -> Self {
            Shown { app, last: AtomicU64::new(0) }
        }
    }

    impl Display for Shown {
        fn show(&self, notice: &Notice) -> u64 {
            let (app, page, account) = (self.app.clone(), page_of(notice), notice.account_id.clone());
            let mut toast = Toast::new(APP_ID).title(&notice.title).text1(notice.subtitle.as_deref().unwrap_or(&notice.body));
            if notice.subtitle.is_some() {
                toast = toast.text2(&notice.body);
            }
            let shown = toast.on_activated(move |_| {
                open(&app, page.clone(), account.clone());
                Ok(())
            }).show();
            if let Err(error) = shown {
                log::warn!("[app] a notification could not be shown: {error}");
            }
            self.last.fetch_add(1, Ordering::Relaxed) + 1
        }

        /// (Windows takes them away by itself after a while.)
        fn close(&self, _shown: u64) {}
    }
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod system {
    use std::sync::{OnceLock, atomic::{AtomicU64, Ordering}};

    use block2::RcBlock;
    use objc2::{ClassType, MainThreadMarker, define_class, msg_send, rc::Retained, runtime::{NSObject, NSObjectProtocol, ProtocolObject}};
    use objc2_foundation::{NSArray, NSBundle, NSDictionary, NSError, NSString};
    use objc2_user_notifications::{
        UNAuthorizationOptions, UNMutableNotificationContent, UNNotification, UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse, UNUserNotificationCenter,
        UNUserNotificationCenterDelegate,
    };

    use super::*;

    /// For the clicks, which the system reports to one object for the whole app.
    static APP: OnceLock<AppHandle> = OnceLock::new();

    define_class!(
        // SAFETY: NSObject has no rules for subclasses; the class holds nothing.
        #[unsafe(super(NSObject))]
        #[name = "NeutronNotifications"]
        struct Listener;

        unsafe impl NSObjectProtocol for Listener {}

        unsafe impl UNUserNotificationCenterDelegate for Listener {
            /// Shown also while the app's window is in front.
            #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
            fn will_present(&self, _center: &UNUserNotificationCenter, _notification: &UNNotification, done: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>) {
                done.call((UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::List,));
            }

            #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
            fn clicked(&self, _center: &UNUserNotificationCenter, response: &UNNotificationResponse, done: &block2::DynBlock<dyn Fn()>) {
                let about = response.notification().request().content().userInfo();
                let text = |key: &str| {
                    // SAFETY: a plain getter; the texts were put in by `show` below.
                    let value: Option<Retained<NSString>> = unsafe { msg_send![&*about, objectForKey: &*NSString::from_str(key)] };
                    value.map(|value| value.to_string()).filter(|value| !value.is_empty())
                };
                if let Some(app) = APP.get() {
                    open(app, text("page").unwrap_or_else(|| "overview".into()), text("account"));
                }
                done.call(());
            }
        }
    );

    thread_local! {
        /// Kept alive: the system holds its listener weakly.
        static LISTENER: std::cell::RefCell<Option<Retained<Listener>>> = const { std::cell::RefCell::new(None) };
    }

    /// Only an app in its bundle may notify (asking as a bare program ends it).
    fn bundled() -> bool {
        NSBundle::mainBundle().bundleIdentifier().is_some() && std::env::current_exe().is_ok_and(|path| path.to_string_lossy().contains(".app/Contents/MacOS/"))
    }

    /// Asks macOS for the permission (it asks you once) and listens for clicks. On the main thread, and only once the
    /// app has started: asked earlier, macOS answers that notifications are not allowed for the app.
    pub fn prepare(app: &AppHandle) {
        if !bundled() || MainThreadMarker::new().is_none() {
            return log::info!("[app] no notifications: the app does not run from its bundle");
        }
        let _ = APP.set(app.clone());
        // SAFETY: a new object of the class above; the centre is the app's own.
        let made: Retained<Listener> = unsafe { msg_send![Listener::class(), new] };
        let center = UNUserNotificationCenter::currentNotificationCenter();
        center.setDelegate(Some(ProtocolObject::from_ref(&*made)));
        let asked = RcBlock::new(|granted: objc2::runtime::Bool, error: *mut NSError| {
            // SAFETY: the system's own error object, or none.
            match unsafe { error.as_ref() } {
                Some(error) => log::warn!("[app] macOS does not let the app show notifications: {}", error.localizedDescription()),
                None if !granted.as_bool() => log::info!("[app] notifications are switched off for the app in System Settings"),
                None => {}
            }
        });
        center.requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound, &asked);
        LISTENER.with(|kept| *kept.borrow_mut() = Some(made));
    }

    pub struct Shown {
        last: AtomicU64,
        available: bool,
    }

    impl Shown {
        pub fn new(_app: AppHandle) -> Self {
            Shown { last: AtomicU64::new(0), available: bundled() }
        }
    }

    fn identifier(number: u64) -> Retained<NSString> {
        NSString::from_str(&format!("neutron-{number}"))
    }

    impl Display for Shown {
        fn show(&self, notice: &Notice) -> u64 {
            let number = self.last.fetch_add(1, Ordering::Relaxed) + 1;
            if !self.available {
                return number;
            }
            // SAFETY: plain setters on a new object, and handing it to the app's own centre.
            unsafe {
                let content = UNMutableNotificationContent::new();
                content.setTitle(&NSString::from_str(&notice.title));
                if let Some(subtitle) = &notice.subtitle {
                    content.setSubtitle(&NSString::from_str(subtitle));
                }
                content.setBody(&NSString::from_str(&notice.body));
                let keys = [&*NSString::from_str("page"), &*NSString::from_str("account")];
                let values = [NSString::from_str(&page_of(notice)), NSString::from_str(notice.account_id.as_deref().unwrap_or(""))];
                let about: Retained<NSDictionary<NSString, NSString>> = NSDictionary::from_retained_objects(&keys, &values);
                content.setUserInfo(&Retained::cast_unchecked::<NSDictionary>(about));
                let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&identifier(number), &content, None);
                let added = RcBlock::new(|error: *mut NSError| {
                    if let Some(error) = error.as_ref() {
                        log::warn!("[app] a notification could not be shown: {}", error.localizedDescription());
                    }
                });
                UNUserNotificationCenter::currentNotificationCenter().addNotificationRequest_withCompletionHandler(&request, Some(&added));
            }
            number
        }

        fn close(&self, shown: u64) {
            if !self.available {
                return;
            }
            let which = NSArray::from_retained_slice(&[identifier(shown)]);
            let center = UNUserNotificationCenter::currentNotificationCenter();
            center.removeDeliveredNotificationsWithIdentifiers(&which);
            center.removePendingNotificationRequestsWithIdentifiers(&which);
        }
    }
}
