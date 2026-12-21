//! Updates from the GitHub Releases of the public repository. The installed app checks a minute after starting and
//! then once a day (Settings → General → "Check for updates automatically", on by default; off: only the button on
//! Info checks), downloads a newer version in the background and installs it when you click "Restart to Update", or
//! at the next quit. The check asks github.com for the release's `latest.json`; nothing about you is sent. Every
//! update is signed with the app's own update key, and one that is not is refused. A build that is not installed (a
//! trial, a build from the sources) checks nothing: there is nothing to update.
//!
//! Upstream: src/main/updater.ts.

use std::{
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use neutron_bridge::now_ms;
use serde_json::{Value as Json, json};
use tauri::AppHandle;
use tauri_plugin_updater::{Update, UpdaterExt};

/// The first check after starting, and the time between checks while the app runs.
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(60);
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone, PartialEq)]
struct State {
    /// idle | unsupported | checking | downloading | downloaded | up-to-date | error (UpdateStatus in src/shared/types.ts).
    status: &'static str,
    /// The newer version being downloaded or ready to install.
    version: Option<String>,
    /// Download progress, 0–100.
    percent: Option<u8>,
    error: Option<String>,
    /// When the last check finished.
    checked_at: Option<i64>,
    /// The setting: scheduled checks on.
    automatic: bool,
}

pub struct Updates {
    app: AppHandle,
    state: Mutex<State>,
    /// The downloaded update, until it is installed.
    ready: Mutex<Option<(Update, Vec<u8>)>>,
    /// One check or download at a time (a second click waits for the first).
    in_flight: tokio::sync::Mutex<()>,
    schedule: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether this is an installed app that can replace itself: a release build under the app's own name; on the Mac in
/// its bundle, on Linux the AppImage or the app from the .deb (as in 1.0.x; a build from the sources is neither).
fn installed() -> bool {
    if cfg!(debug_assertions) || crate::shell::internal_name() != crate::shell::INTERNAL_NAME {
        return false;
    }
    if cfg!(target_os = "macos") {
        return std::env::current_exe().is_ok_and(|path| path.to_string_lossy().contains(".app/Contents/MacOS/"));
    }
    if cfg!(target_os = "linux") {
        // An AppImage replaces its own file; a .deb is installed by the system, which asks for the password.
        return std::env::var_os("APPIMAGE").is_some() || tauri::utils::platform::bundle_type() == Some(tauri::utils::config::BundleType::Deb);
    }
    true
}

impl Updates {
    pub fn new(app: &AppHandle, automatic: bool) -> Self {
        let status = if installed() { "idle" } else { "unsupported" };
        Updates {
            app: app.clone(),
            state: Mutex::new(State { status, version: None, percent: None, error: None, checked_at: None, automatic }),
            ready: Mutex::default(),
            in_flight: tokio::sync::Mutex::default(),
            schedule: Mutex::default(),
        }
    }

    /// As the window knows it (UpdateState in src/shared/types.ts).
    pub fn state(&self) -> Json {
        let state = held(&self.state);
        json!({ "status": state.status, "version": state.version, "percent": state.percent, "error": state.error, "checkedAt": state.checked_at, "automatic": state.automatic })
    }

    fn set(&self, change: impl FnOnce(&mut State)) {
        let changed = {
            let mut state = held(&self.state);
            let before = state.clone();
            change(&mut state);
            *state != before
        };
        if changed {
            crate::shell::changed(&self.app);
        }
    }

    /// Starts the schedule, if the setting says so. (Needs the app's runtime around it.)
    pub fn start(self: &std::sync::Arc<Self>) {
        let automatic = held(&self.state).automatic;
        self.schedule(automatic);
    }

    fn schedule(self: &std::sync::Arc<Self>, automatic: bool) {
        if let Some(old) = held(&self.schedule).take() {
            old.abort();
        }
        if automatic && installed() {
            let me = self.clone();
            *held(&self.schedule) = Some(tauri::async_runtime::spawn(async move {
                tokio::time::sleep(FIRST_CHECK_DELAY).await;
                loop {
                    me.check(false).await;
                    tokio::time::sleep(CHECK_EVERY).await;
                }
            }));
        }
    }

    pub fn set_automatic(self: &std::sync::Arc<Self>, automatic: bool) {
        let changed = held(&self.state).automatic != automatic;
        self.schedule(automatic);
        if changed {
            log::info!("[update] automatic checks: {}", if automatic { "on (a minute after starting, then daily)" } else { "off (the button on Info only)" });
            self.set(|state| state.automatic = automatic);
        }
    }

    /// Checks now; a manual check says "up to date" when it is, a scheduled one stays quiet about a failure.
    pub async fn check(&self, manual: bool) -> Json {
        if !installed() {
            return self.state();
        }
        let Ok(_one) = self.in_flight.try_lock() else {
            // (a check or a download runs: its outcome is the answer)
            drop(self.in_flight.lock().await);
            return self.state();
        };
        if matches!(held(&self.state).status, "downloaded" | "downloading") {
            return self.state(); // the update is here or on its way: nothing to check
        }
        self.set(|state| (state.status, state.error) = ("checking", None));
        log::info!("[update] checking for updates ({}); this is {}", if manual { "asked" } else { "scheduled" }, env!("CARGO_PKG_VERSION"));
        if let Err(error) = self.look().await {
            log::warn!("[update] the check failed: {error}");
            // A lost connection on a scheduled check is not worth a red card.
            self.set(|state| {
                if manual {
                    (state.status, state.error, state.percent, state.checked_at) = ("error", Some(error), None, Some(now_ms()));
                } else {
                    (state.status, state.percent) = ("idle", None);
                }
            });
        }
        self.state()
    }

    /// Asks for the newest release and, when it is newer, downloads it.
    async fn look(&self) -> Result<(), String> {
        let updater = self.app.updater().map_err(|error| error.to_string())?;
        let Some(update) = updater.check().await.map_err(|error| error.to_string())? else {
            log::info!("[update] up to date");
            self.set(|state| (state.status, state.version, state.percent, state.error, state.checked_at) = ("up-to-date", None, None, None, Some(now_ms())));
            return Ok(());
        };
        let version = update.version.clone();
        log::info!("[update] {version} is available; downloading");
        self.set(|state| (state.status, state.version, state.percent, state.error, state.checked_at) = ("downloading", Some(version.clone()), Some(0), None, Some(now_ms())));
        let mut got = 0u64;
        let bytes = update
            .download(
                |chunk, total| {
                    got += chunk as u64;
                    if let Some(total) = total.filter(|total| *total > 0) {
                        let percent = (got * 100 / total).min(100) as u8;
                        self.set(|state| state.percent = Some(percent));
                    }
                },
                || {},
            )
            .await
            .map_err(|error| error.to_string())?;
        log::info!("[update] {version} downloaded; installed at \"Restart to Update\" or the next quit");
        *held(&self.ready) = Some((update, bytes));
        self.set(|state| (state.status, state.version, state.percent, state.error) = ("downloaded", Some(version), Some(100), None));
        Ok(())
    }

    /// Puts the downloaded update in the app's place. True when there was one and it went in.
    fn put_in_place(&self) -> bool {
        let Some((update, bytes)) = held(&self.ready).take() else { return false };
        match update.install(&bytes) {
            Ok(()) => true,
            Err(error) => {
                log::warn!("[update] {} could not be installed: {error}", update.version);
                self.set(|state| (state.status, state.error, state.percent) = ("error", Some(error.to_string()), None));
                false
            }
        }
    }

    /// "Restart to Update": the bridge is closed, the update installed, and the new version started. False: there is
    /// nothing to install.
    pub fn install(&self) -> bool {
        if held(&self.state).status != "downloaded" {
            return false;
        }
        log::info!("[update] installing {} and restarting", held(&self.state).version.clone().unwrap_or_else(|| "?".into()));
        crate::shell::quit_then(&self.app, true);
        true
    }

    /// At quit: a downloaded update goes in on the way out. `restart`: the new version is started afterwards; true
    /// when that was asked of the app (it ends by itself then).
    pub fn finish(&self, restart: bool) -> bool {
        let installed = self.put_in_place();
        if installed && restart {
            self.app.request_restart();
        }
        installed && restart
    }
}
