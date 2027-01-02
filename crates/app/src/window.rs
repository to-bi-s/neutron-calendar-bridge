//! The app's window. It is made once and then only hidden, so that it opens at once. On the Mac the app is in the Dock
//! (and has its menu) only while a window is open.

use std::sync::{Arc, Mutex, MutexGuard};

use neutron_bridge::config::Theme;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::shell::{DISPLAY_NAME, Shell};

pub const MAIN: &str = "main";

fn theme(app: &AppHandle) -> Option<tauri::Theme> {
    match app.state::<Arc<Shell>>().manager.settings.load().theme {
        Theme::Light => Some(tauri::Theme::Light),
        Theme::Dark => Some(tauri::Theme::Dark),
        Theme::System => None,
    }
}

/// The Appearance setting, for every window (and what the pages take for the system's).
pub fn tell_theme(app: &AppHandle) {
    app.set_theme(theme(app));
}

/// Whether the app's look is dark right now.
pub fn is_dark(app: &AppHandle) -> bool {
    theme(app).or_else(|| app.get_webview_window(MAIN)?.theme().ok()).is_some_and(|theme| theme == tauri::Theme::Dark)
}

/// The smallest the window can be made.
const SMALLEST: (f64, f64) = (820.0, 560.0);

/// The size the app gives its window, by the number of accounts in the side panel (2.0.0, at Tobi's wish). With one
/// account, or none yet: 1060 by 720 points, as in 1.0.x. With two or more: as high as the side panel needs to show
/// Herbert at his full size above them. Measured, that is 808 points with two accounts and 53 more for each further
/// one; 12 come on top, as the letters are not the same height on every system. (At 720 he is drawn small with two
/// accounts; for a while the window was 820 high whatever the number, which is too much window for one account.)
fn size_for(accounts: usize) -> (f64, f64) {
    let further = f64::from(u8::try_from(accounts.saturating_sub(2)).unwrap_or(u8::MAX));
    (1060.0, if accounts < 2 { 720.0 } else { 820.0 + 53.0 * further })
}

/// That size; on a screen with less room, as high as fits.
fn wanted_size(app: &AppHandle, accounts: usize) -> (f64, f64) {
    let (width, height) = size_for(accounts);
    // (what the screen has left beside the menu bar, the Dock or the task bar, in points)
    let room = app.primary_monitor().ok().flatten().map(|screen| f64::from(screen.work_area().size.height) / screen.scale_factor());
    // (on the Mac the page reaches under the title bar; elsewhere the frame's title bar comes on top of the page)
    let title_bar = if cfg!(target_os = "macos") { 0.0 } else { 40.0 };
    (width, room.map_or(height, |room| height.min(room - title_bar).max(SMALLEST.1)))
}

/// The size the app gave the window last. A window that still has it follows the number of accounts.
static GIVEN: Mutex<Option<(f64, f64)>> = Mutex::new(None);

fn given() -> MutexGuard<'static, Option<(f64, f64)>> {
    GIVEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// An account was added or removed while the app runs: the window takes the size for the new number, also while it
/// is closed. Not a window that was given another size by hand (or fills the screen): that one stays as it is. It
/// grows and shrinks at its lower edge, and is moved up by what would hang below the screen. (On the main thread.)
pub fn follow_accounts(app: &AppHandle) {
    fit_accounts(app, accounts(app));
}

fn accounts(app: &AppHandle) -> usize {
    app.state::<Arc<Shell>>().manager.count()
}

/// The same for a number that is only said. (For the app check, which has no accounts to add.)
#[cfg(feature = "trial")]
pub fn pretend_accounts(app: &AppHandle, accounts: usize) {
    fit_accounts(app, accounts);
}

/// The window's size in points, as it is now. (For the app check.)
#[cfg(feature = "trial")]
pub fn size(app: &AppHandle) -> Option<(f64, f64)> {
    let window = app.get_webview_window(MAIN)?;
    let size = window.inner_size().ok()?.to_logical::<f64>(window.scale_factor().ok()?);
    Some((size.width, size.height))
}

fn fit_accounts(app: &AppHandle, accounts: usize) {
    let Some(window) = app.get_webview_window(MAIN) else { return };
    let wanted = wanted_size(app, accounts);
    let Some(before) = *given() else { return };
    if before == wanted {
        return;
    }
    let (Ok(inner), Ok(outer), Ok(position), Ok(scale)) = (window.inner_size(), window.outer_size(), window.outer_position(), window.scale_factor()) else { return };
    let now = inner.to_logical::<f64>(scale);
    if (now.width - before.0).abs() > 1.0 || (now.height - before.1).abs() > 1.0 {
        return;
    }
    if window.set_size(tauri::LogicalSize::new(wanted.0, wanted.1)).is_err() {
        return;
    }
    *given() = Some(wanted);
    if let Some(area) = window.current_monitor().ok().flatten().map(|screen| *screen.work_area()) {
        let bottom = f64::from(position.y) + f64::from(outer.height) + (wanted.1 - before.1) * scale;
        let below = bottom - f64::from(area.position.y) - f64::from(area.size.height);
        if below > 0.0 {
            let _ = window.set_position(tauri::PhysicalPosition::new(f64::from(position.x), (f64::from(position.y) - below).max(f64::from(area.position.y))));
        }
    }
}

fn build(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let dark = is_dark(app);
    let (width, height) = wanted_size(app, accounts(app));
    *given() = Some((width, height));
    let builder = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::default())
        .title(DISPLAY_NAME)
        .inner_size(width, height)
        .min_inner_size(SMALLEST.0, SMALLEST.1)
        .visible(false)
        .center()
        // (the page's background, before it has drawn)
        .background_color(if dark { tauri::window::Color(0x15, 0x13, 0x1c, 0xff) } else { tauri::window::Color(0xf6, 0xf4, 0xff, 0xff) })
        // The window shows the app's own page and nothing else; links open in the browser (openExternal).
        .on_navigation(|url| url.scheme() == "tauri" || url.host_str() == Some("tauri.localhost"));
    // On the Mac the page reaches under the title bar, with the three buttons on it; elsewhere the ordinary frame.
    // The buttons sit where macOS puts them in a window with a toolbar: the red one's centre 26 points from the left
    // and from the top (measured on macOS 27; before, 23 and 16). The two numbers are what the library takes: the
    // button's left edge, and its centre's distance from the top plus 2. The app's check measures the result.
    #[cfg(target_os = "macos")]
    let builder = builder.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true).traffic_light_position(tauri::LogicalPosition::new(19.0, 28.0));
    // On Linux the window is seamless too: no title bar of its own; the page has the window's three buttons at its
    // top right, and moves the window by its side panel and the strip at its top (crates/ui/src/shell.rs). The
    // window keeps its edges for resizing. (Tobi, 2026-12-25.)
    // And it is a native window all the same, with the shadow, the outline and the round corners of the desktop's
    // own windows: the window is see-through, the page cuts its own corners and draws the outline (styles.css),
    // and GTK is made to draw the frame round it (window_shadow.rs, after the window is made).
    #[cfg(target_os = "linux")]
    let builder = builder.decorations(false).transparent(true).background_color(tauri::window::Color(0, 0, 0, 0));
    // On Windows likewise (Tobi, 2027-01-02: "In windows, the window design shall be seamless too"): no title bar,
    // the three buttons in the page as Windows draws its own. "With shadow" is what keeps the window Windows' own
    // frame without the title bar: the shadow, the fine outline and, on Windows 11, the round corners; and its
    // edges for resizing.
    #[cfg(target_os = "windows")]
    let builder = builder.decorations(false).shadow(true);
    let window = builder.build()?;
    #[cfg(target_os = "linux")]
    crate::window_shadow::frame(DISPLAY_NAME);
    #[cfg(target_os = "macos")]
    crate::page_questions::answer(&window);
    let handle = app.clone();
    window.on_window_event(move |event| {
        let shell = handle.state::<Arc<Shell>>();
        match event {
            // Closing hides it. With "Add Account" open that means "not now": the account being added is dropped.
            WindowEvent::CloseRequested { api, .. } if !shell.is_quitting() => {
                api.prevent_close();
                if let Some(window) = handle.get_webview_window(MAIN) {
                    let _ = window.hide();
                }
                // (nobody sees Herbert's card now: the program that draws it in glass ends, and is started again
                // when the window is opened and the page shows the card)
                crate::glass::close();
                follow_windows(&handle);
                if shell.manager.is_adding() {
                    let manager = shell.manager.clone();
                    tauri::async_runtime::spawn(async move { manager.cancel_add().await });
                }
            }
            // (Linux: a window that fills the screen has square corners; the page is told, it cuts its own.
            // Windows: the page's middle button shows "restore" then.)
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            WindowEvent::Resized(_) => {
                if let Some(window) = handle.get_webview_window(MAIN) {
                    let fills = window.is_maximized().unwrap_or(false) || window.is_fullscreen().unwrap_or(false);
                    let _ = window.eval(format!("document.documentElement.classList.toggle('is-filling', {fills})"));
                }
            }
            WindowEvent::Destroyed => follow_windows(&handle),
            _ => {}
        }
    });
    Ok(window)
}

/// The centre of the window's red button, in points from the window's left and top edge. (For the app check.)
#[cfg(all(feature = "trial", target_os = "macos"))]
#[allow(unsafe_code)]
pub fn close_button(window: &WebviewWindow) -> Option<(f64, f64)> {
    use objc2::{msg_send, runtime::AnyObject};
    use objc2_foundation::NSRect;
    let window = window.ns_window().ok()?.cast::<AnyObject>();
    // SAFETY: the window's own object, asked on the main thread for its close button (0) and where that is.
    unsafe {
        let button: *mut AnyObject = msg_send![window, standardWindowButton: 0isize];
        let button = button.as_ref()?;
        let bounds: NSRect = msg_send![button, bounds];
        let place: NSRect = msg_send![button, convertRect: bounds, toView: std::ptr::null::<AnyObject>()];
        let frame: NSRect = msg_send![window, frame];
        Some((place.origin.x + place.size.width / 2.0, frame.size.height - place.origin.y - place.size.height / 2.0))
    }
}

/// In the Dock only while one of the app's windows can be seen.
pub fn follow_windows(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let open = app.webview_windows().values().any(|window| window.is_visible().unwrap_or(false));
        let _ = app.set_activation_policy(if open { tauri::ActivationPolicy::Regular } else { tauri::ActivationPolicy::Accessory });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Shows the window in front of other apps; never hides it. (On the main thread.)
pub fn show(app: &AppHandle) {
    let window = match app.get_webview_window(MAIN) {
        Some(window) => window,
        None => match build(app) {
            Ok(window) => window,
            Err(error) => return log::error!("[app] the window could not be made: {error}"),
        },
    };
    // (a regular app first: a menu-bar app's window can come up behind others)
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
    // (the program that draws Herbert's card in glass rests while the window is closed: the page asks for it again)
    tell(app, "herbertChanged()");
    // (Whoever calls this asked to see the window. macOS may refuse to make the app the active one; the window is put
    // in front of the other apps' windows all the same.)
    #[cfg(target_os = "macos")]
    #[allow(unsafe_code)]
    if let Ok(native) = window.ns_window() {
        // SAFETY: the window's own object, on the main thread; the message takes nothing and gives nothing.
        let _: () = unsafe { objc2::msg_send![native.cast::<objc2::runtime::AnyObject>(), orderFrontRegardless] };
    }
}

/// Opens the window on one of its pages, for an account.
pub fn open(app: &AppHandle, page: &str, account: Option<&str>) {
    show(app);
    tell(app, &format!("navigate({}, {})", serde_json::json!(page), serde_json::json!(account)));
}

/// Calls the window's side (crates/ui/src/api.rs: `listen`), if the window is there.
pub fn tell(app: &AppHandle, call: &str) {
    if let Some(window) = app.get_webview_window(MAIN) {
        let _ = window.eval(format!("window.__neutron && window.__neutron.{call}"));
    }
}

#[cfg(test)]
mod tests {
    use super::size_for;

    #[test]
    fn the_window_is_as_high_as_the_accounts_under_herbert_need() {
        assert_eq!(size_for(0), (1060.0, 720.0));
        assert_eq!(size_for(1), (1060.0, 720.0));
        assert_eq!(size_for(2), (1060.0, 820.0));
        assert_eq!(size_for(3), (1060.0, 873.0));
        assert_eq!(size_for(4), (1060.0, 926.0));
    }
}
