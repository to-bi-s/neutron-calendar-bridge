//! "Open on startup": a login item on the Mac, an autostart entry on Linux, the Run key on Windows.
//!
//! Upstream: src/main/bridge-service.ts (setOpenAtLogin, refreshLoginItem, loginItemNote).

use neutron_bridge::accounts::AccountManager;

static AT_LOGIN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// Whether the system started the app at login, and not somebody by hand: then the app stays in the background, with
/// its window closed until it is opened (2.0.0). Linux and Windows say it with a word after the command
/// (`--at-login`, in the autostart entry and the Run key); the Mac says it in the event that opens the app, which
/// can only be read while the app starts, so this is asked once in the app's setup and kept.
pub fn started_at_login() -> bool {
    *AT_LOGIN.get_or_init(|| std::env::args().skip(1).any(|word| word == neutron_bridge::autostart::AT_LOGIN) || system::opened_as_login_item())
}

/// The program a login start runs, as kept with the settings (to notice when another build registered itself).
pub fn program() -> Option<String> {
    system::program()
}

pub fn set(on: bool) -> Result<(), String> {
    system::set(on)
}

/// What to say under the switch when the system disagrees with it.
pub fn note() -> Option<String> {
    system::note()
}

/// At start: the entry belongs to the app that made it, so it is made again when the system does not have it, and once
/// when the app is another one than then (moved, or another build). One you switched off in the system stays off.
pub fn refresh(manager: &AccountManager) {
    let settings = manager.settings.load();
    if !settings.open_at_login {
        return;
    }
    let Some(program) = program() else { return };
    match system::state() {
        State::Unknown | State::NeedsApproval => {}
        State::On if settings.login_item_app_path.as_deref() == Some(&program) || cfg!(target_os = "linux") => {}
        was => match set(true) {
            Ok(()) => {
                manager.settings.update(|config| config.login_item_app_path = Some(program));
                log::info!("[app] start with the system registered again for this app (it was: {was:?})");
            }
            Err(error) => log::warn!("[app] could not register the start with the system: {error}"),
        },
    }
}

/// (Each system has its own of these.)
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    On,
    Off,
    /// Switched off in System Settings.
    NeedsApproval,
    /// Another program is registered (Linux: the AppImage moved).
    Other,
    Unknown,
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod system {
    use objc2::{msg_send, rc::Retained};
    use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager, NSBundle};
    use objc2_service_management::{SMAppService, SMAppServiceStatus};

    use super::State;

    /// Only an app in its bundle can be a login item (not a program started from a terminal).
    fn bundled() -> bool {
        NSBundle::mainBundle().bundleIdentifier().is_some() && std::env::current_exe().is_ok_and(|path| path.to_string_lossy().contains(".app/Contents/MacOS/"))
    }

    pub fn program() -> Option<String> {
        std::env::current_exe().ok().map(|path| path.to_string_lossy().into_owned())
    }

    pub fn state() -> State {
        if !bundled() {
            return State::Unknown;
        }
        // SAFETY: a plain call into ServiceManagement; the object is the app's own entry.
        let status = unsafe { SMAppService::mainAppService().status() };
        if status == SMAppServiceStatus::Enabled {
            State::On
        } else if status == SMAppServiceStatus::RequiresApproval {
            State::NeedsApproval
        } else {
            State::Off
        }
    }

    pub fn set(on: bool) -> Result<(), String> {
        if !bundled() {
            return Ok(()); // (a trial from a terminal: only the setting is kept)
        }
        // SAFETY: as above.
        let done = unsafe {
            let service = SMAppService::mainAppService();
            if on { service.registerAndReturnError() } else { service.unregisterAndReturnError() }
        };
        done.map_err(|error| error.localizedDescription().to_string())
    }

    /// The "open application" event of this start carries the mark of a login item ('lgit' as its 'prdt').
    pub fn opened_as_login_item() -> bool {
        const fn code(letters: &[u8; 4]) -> u32 {
            u32::from_be_bytes(*letters)
        }
        // SAFETY: plain calls into Foundation, on the main thread while the app starts; the three codes are four
        // letters each (32 bits), as the calls take and give them.
        unsafe {
            let Some(event) = NSAppleEventManager::sharedAppleEventManager().currentAppleEvent() else { return false };
            let kind: u32 = msg_send![&*event, eventID];
            let mark: Option<Retained<NSAppleEventDescriptor>> = msg_send![&*event, paramDescriptorForKeyword: code(b"prdt")];
            kind == code(b"oapp") && mark.is_some_and(|mark| { let mark: u32 = msg_send![&*mark, enumCodeValue]; mark == code(b"lgit") })
        }
    }

    pub fn note() -> Option<String> {
        match state() {
            State::NeedsApproval => Some("macOS has this switched off: System Settings › General › Login Items.".into()),
            State::Off => Some("macOS does not have this app as a login item: untick and tick again.".into()),
            _ => None,
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use std::path::PathBuf;

    use neutron_bridge::{autostart, t};

    use super::State;

    fn file() -> Option<PathBuf> {
        let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|path| path.is_absolute()).or_else(|| Some(std::env::home_dir()?.join(".config")))?;
        Some(autostart::entry_file(&config))
    }

    pub fn program() -> Option<String> {
        let running = std::env::current_exe().ok()?;
        Some(autostart::launch_command(std::env::var("APPIMAGE").ok().as_deref(), &running.to_string_lossy(), |path| std::path::Path::new(path).exists()))
    }

    pub fn state() -> State {
        match file().zip(program()).map(|(file, program)| autostart::status(&file, &program)) {
            Some(autostart::Status::Enabled) => State::On,
            Some(autostart::Status::OtherApp) => State::Other,
            Some(autostart::Status::NotRegistered) => State::Off,
            None => State::Unknown,
        }
    }

    pub fn set(on: bool) -> Result<(), String> {
        let (file, program) = file().zip(program()).ok_or("no place for an autostart entry")?;
        if on {
            autostart::write(&file, &program, &t!("Starts the bridge when you log in")).map_err(|error| error.to_string())
        } else {
            autostart::remove(&file);
            Ok(())
        }
    }

    pub fn note() -> Option<String> {
        None
    }

    pub fn opened_as_login_item() -> bool {
        false // (the entry's command says it)
    }
}

#[cfg(windows)]
mod system {
    use winreg::{RegKey, enums::{HKEY_CURRENT_USER, KEY_SET_VALUE}};

    use neutron_bridge::autostart::AT_LOGIN;

    use super::State;

    /// What Settings › Apps › Startup lists.
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = "io.github.to-bi-s.neutron-calendar-bridge";

    pub fn program() -> Option<String> {
        std::env::current_exe().ok().map(|path| path.to_string_lossy().into_owned())
    }

    /// The program, and the word that says the system started it (an entry without the word is written anew).
    fn command(program: &str) -> String {
        format!("\"{program}\" {AT_LOGIN}")
    }

    fn entry() -> Option<String> {
        RegKey::predef(HKEY_CURRENT_USER).open_subkey(RUN).ok()?.get_value::<String, _>(NAME).ok()
    }

    pub fn state() -> State {
        match (entry(), program()) {
            (Some(entry), Some(program)) if entry == command(&program) => State::On,
            (Some(_), _) => State::Other,
            (None, _) => State::Off,
        }
    }

    pub fn set(on: bool) -> Result<(), String> {
        let run = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN, KEY_SET_VALUE).map_err(|error| error.to_string())?;
        if on {
            let program = program().ok_or("the program's place is not known")?;
            run.set_value(NAME, &command(&program)).map_err(|error| error.to_string())
        } else {
            match run.delete_value(NAME) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.to_string()),
                _ => Ok(()),
            }
        }
    }

    pub fn note() -> Option<String> {
        None
    }

    pub fn opened_as_login_item() -> bool {
        false // (the Run key's command says it)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod system {
    use super::State;

    pub fn program() -> Option<String> {
        None
    }
    pub fn state() -> State {
        State::Unknown
    }
    pub fn set(_on: bool) -> Result<(), String> {
        Ok(())
    }
    pub fn note() -> Option<String> {
        None
    }
    pub fn opened_as_login_item() -> bool {
        false
    }
}
