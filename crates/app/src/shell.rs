//! What the parts of the app share, and its start and end.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}},
    time::Duration,
};

use neutron_bridge::{
    accounts::{AccountManager, Parts},
    bridge::Host,
    keychain::{SafeStorage, system_storage},
    logs::LogFile,
    notices::{Notice, NotificationCenter},
    now_ms,
    proton::{Account, Ping, Proton, ProtonPing},
    server::Server,
    t, texts,
};
use tauri::{AppHandle, Manager};

use crate::{login_item, menus, notify, updates::Updates, window};

pub const DISPLAY_NAME: &str = "Neutron Calendar Bridge";
/// The name things are filed under since the Electron app: the data folder, the log folder, and the entry in the
/// system's password store that the saved login is encrypted with. Another name would be a fresh install.
pub const INTERNAL_NAME: &str = "neutron-calendar-bridge";
const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);

/// The name in use. NEUTRON_PROFILE=dev gives a trial its own folder and password-store entry, next to an installed app.
pub fn internal_name() -> String {
    match std::env::var("NEUTRON_PROFILE") {
        Ok(profile) if !profile.is_empty() && profile.bytes().all(|byte| byte.is_ascii_alphanumeric()) => format!("{INTERNAL_NAME}-{profile}"),
        _ => INTERNAL_NAME.into(),
    }
}

/// Where Electron kept the app's data, and the logs.
fn folders() -> Result<(PathBuf, PathBuf), String> {
    let name = internal_name();
    let home = std::env::home_dir().ok_or("no home folder")?;
    let from = |variable: &str| std::env::var_os(variable).map(PathBuf::from).filter(|path| path.is_absolute());
    if cfg!(target_os = "macos") {
        return Ok((home.join("Library/Application Support").join(&name), home.join("Library/Logs").join(&name)));
    }
    let data = if cfg!(windows) { from("APPDATA").ok_or("no APPDATA folder")? } else { from("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config")) }.join(&name);
    Ok((data.clone(), data.join("logs")))
}

pub struct Shell {
    pub handle: AppHandle,
    pub dir: PathBuf,
    pub manager: Arc<AccountManager>,
    pub server: Server,
    pub notices: Arc<NotificationCenter>,
    pub log: Option<&'static LogFile>,
    pub updates: Arc<Updates>,
    pub menus: Mutex<menus::Shown>,
    /// The CalDAV password on the clipboard: taken off again after a while, if it is still there.
    pub copied: Mutex<Option<String>>,
    pub verifying: AtomicBool,
    quitting: AtomicBool,
    closed: AtomicBool,
}

struct Real(PathBuf);

impl Parts for Real {
    fn storage(&self) -> Box<dyn SafeStorage> {
        system_storage(&internal_name(), &self.0)
    }
    fn proton(&self, _id: &str, _dir: &Path) -> Arc<dyn Proton> {
        Arc::new(Account::default())
    }
    fn ping(&self, _id: &str) -> Arc<dyn Ping> {
        Arc::new(ProtonPing)
    }
}

/// The bridge's news, for the window, the menus and the system.
struct ForBridge(AppHandle);

impl Host for ForBridge {
    fn changed(&self) {
        changed(&self.0);
    }
    fn notify(&self, notice: Notice) {
        let Some(shell) = self.0.try_state::<Arc<Shell>>() else { return };
        let notices = shell.notices.clone();
        tauri::async_runtime::spawn(async move { notices.show(notice) });
    }
    fn set_open_at_login(&self, on: bool) -> Result<(), String> {
        login_item::set(on)
    }
    fn login_item_note(&self) -> Option<String> {
        login_item::note()
    }
}

/// Something the window or the menu shows changed.
pub fn changed(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        window::tell(&handle, "stateChanged()");
        crate::glass::changed();
        menus::refresh(&handle);
        window::follow_accounts(&handle);
    });
}

pub fn error_box(title: &str, message: &str) {
    log::error!("[app] {title}: {message}");
    // (driven by script, nobody is there to close it)
    #[cfg(feature = "trial")]
    if crate::trial::file().is_some() {
        return;
    }
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title(title).set_description(message).show();
}

impl Shell {
    pub fn new(handle: &AppHandle) -> Result<Arc<Self>, String> {
        let (dir, logs) = folders()?;
        neutron_bridge::files::make_private_dir(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
        let log = LogFile::install(&logs).inspect_err(|error| eprintln!("[app] file logging unavailable: {error}")).ok();
        log::info!("[app] {DISPLAY_NAME} {} starting; log: {}", env!("CARGO_PKG_VERSION"), logs.join("bridge.log").display());
        crate::calls::remove_profile_file(&dir); // (one a run before left behind)
        let manager = AccountManager::new(&dir, Arc::new(Real(dir.clone())), Arc::new(ForBridge(handle.clone())), env!("CARGO_PKG_VERSION"));
        let settings = manager.settings.load();
        texts::set_language(texts::resolve_language(&settings.app_language, &system_locale()));
        Ok(Arc::new(Shell {
            handle: handle.clone(),
            dir,
            server: Server::new(manager.clone()),
            notices: NotificationCenter::new(DISPLAY_NAME, notify::display(handle)),
            updates: Arc::new(Updates::new(handle, settings.auto_update)),
            manager,
            log,
            menus: Mutex::default(),
            copied: Mutex::default(),
            verifying: AtomicBool::new(false),
            quitting: AtomicBool::new(false),
            closed: AtomicBool::new(false),
        }))
    }

    pub fn is_quitting(&self) -> bool {
        self.quitting.load(Ordering::SeqCst)
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// Takes the copied password off the clipboard, if it is still there.
    pub fn clear_copied(&self) {
        let Some(copied) = self.copied.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take() else { return };
        if let Ok(mut clipboard) = arboard::Clipboard::new() && clipboard.get_text().is_ok_and(|text| text == copied) {
            let _ = clipboard.clear();
        }
    }
}

/// The system's language and region ("de-DE").
pub fn system_locale() -> String {
    sys_locale::get_locale().unwrap_or_else(|| "en".into())
}

/// The app's language: the setting, or the system's when it is one of ours. The menus are built again in it.
pub fn apply_language(app: &AppHandle) {
    let shell = app.state::<Arc<Shell>>();
    texts::set_language(texts::resolve_language(&shell.manager.settings.load().app_language, &system_locale()));
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || menus::rebuild(&handle));
}

/// Everything after the menu-bar icon: the accounts, the local server, the window.
pub async fn start(shell: Arc<Shell>) {
    let app = shell.handle.clone();
    let (host, port) = shell.manager.listen_on();
    // 2.0.0: started by the system at login, the app stays in the background; opened by hand, it shows its window, and
    // at once: the accounts are known by then and shown as they are ("Signing In", then "Syncing"). A window that
    // came seconds later, when they had all signed in, was no longer let in front of the other apps by macOS.
    let in_background = login_item::started_at_login();
    shell.manager.load();
    window::tell_theme(&app);
    if !in_background {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || window::show(&handle));
    }
    shell.manager.initialize().await;
    login_item::refresh(&shell.manager);
    if let Err(error) = shell.server.start(host, port).await {
        // Another program has the port (or the app runs a second time under another name): said, and then the app
        // ends, as it would be of no use.
        let message = format!("The local calendar server could not start on port {port}: {error}");
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            error_box(&t!("Startup Error"), &message);
            quit(&handle);
        });
        return;
    }
    // (Driven by script, nobody is there to answer the system's question about notifications.)
    #[cfg(feature = "trial")]
    let ask = crate::trial::file().is_none();
    #[cfg(not(feature = "trial"))]
    let ask = true;
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        menus::rebuild(&handle);
        if ask {
            notify::prepare(&handle);
        }
    });
    shell.updates.start();
    #[cfg(feature = "trial")]
    tokio::spawn(crate::trial::follow(app.clone()));
    tokio::spawn(watch(app));
}

/// The menu follows every two seconds; a jump of the clock means the computer slept, and the bridge syncs at once
/// instead of at its next regular time. Ends with a signal to stop (logging out, Ctrl-C), like Quit in the menu.
async fn watch(app: AppHandle) {
    let mut tick = tokio::time::interval(Duration::from_secs(2));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut seen = now_ms();
    let stopped = stop_signal();
    tokio::pin!(stopped);
    loop {
        tokio::select! {
            _ = tick.tick() => {
                let now = now_ms();
                if now - std::mem::replace(&mut seen, now) > 30_000 {
                    app.state::<Arc<Shell>>().manager.woke_up();
                }
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || menus::refresh(&handle));
            }
            () = &mut stopped => return quit(&app),
        }
    }
}

async fn stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let (Ok(mut terminate), Ok(mut interrupt), Ok(mut hang_up)) = (signal(SignalKind::terminate()), signal(SignalKind::interrupt()), signal(SignalKind::hangup())) else {
            return std::future::pending().await;
        };
        tokio::select! { _ = terminate.recv() => {}, _ = interrupt.recv() => {}, _ = hang_up.recv() => {} }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}

/// Quits once the local server and the local copies are closed; after five seconds anyway. A downloaded update is
/// installed on the way out.
pub fn quit(app: &AppHandle) {
    quit_then(app, false);
}

/// The same; `restart`: the app (its new version) is started again afterwards.
pub fn quit_then(app: &AppHandle, restart: bool) {
    let shell = app.state::<Arc<Shell>>().inner().clone();
    if shell.quitting.swap(true, Ordering::SeqCst) {
        return;
    }
    shell.clear_copied();
    crate::glass::close();
    crate::calls::remove_profile_file(&shell.dir);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let started = now_ms();
        let closing = {
            let shell = shell.clone();
            tokio::task::spawn_blocking(move || {
                shell.server.stop();
                shell.manager.shutdown();
            })
        };
        match tokio::time::timeout(SHUTDOWN_GRACE, closing).await {
            Ok(_) => log::info!("[app] quit: the CalDAV server and the local copies closed in {} ms", now_ms() - started),
            Err(_) => log::warn!("[app] quit: still closing after {} ms — quitting anyway", SHUTDOWN_GRACE.as_millis()),
        }
        shell.closed.store(true, Ordering::SeqCst);
        if !shell.updates.finish(restart) {
            app.exit(0);
        }
    });
}

/// The app ends without Quit: what Quit does, without waiting.
pub fn close_now(app: &AppHandle) {
    let shell = app.state::<Arc<Shell>>();
    if shell.closed.swap(true, Ordering::SeqCst) {
        return;
    }
    shell.quitting.store(true, Ordering::SeqCst);
    shell.clear_copied();
    crate::calls::remove_profile_file(&shell.dir);
    shell.server.stop();
    shell.manager.shutdown();
    log::info!("[app] ended from outside: the CalDAV server and the local copies are closed");
}
