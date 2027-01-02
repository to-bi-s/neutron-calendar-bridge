//! What the window asks of the app, by the names Electron's preload gave them (src/main/preload.ts).

use std::{path::Path, sync::Arc, time::Duration};

use neutron_bridge::{bridge::Bridge, mirror::CalendarKind, profile::PROFILE_FILE_NAME, secrets::Credentials, texts};
use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_opener::OpenerExt;

use crate::{menus, shell::{self, Shell}, verification, window};

/// SHA-256 of the donors' password for the Pro Version (a thank-you, not a secret).
const PRO_PASSWORD_SHA256: &str = "b798dbdda6c094dea4c737000509fc0bd4d1bf6d93b68864dfd4138e76069b9c";
/// The profile for Calendar.app holds the CalDAV password: its file goes again after this long, and at quit.
const PROFILE_REMOVAL: Duration = Duration::from_secs(5 * 60);
const COPIED_PASSWORD: Duration = Duration::from_secs(90);

fn profile_folder(dir: &Path) -> std::path::PathBuf {
    dir.join("calendar-app-setup")
}

pub fn remove_profile_file(dir: &Path) {
    let folder = profile_folder(dir);
    if folder.exists() && let Err(error) = std::fs::remove_dir_all(&folder) {
        log::warn!("[setup] could not remove the Calendar.app profile file: {error}");
    }
}

type Answer = Result<Json, String>;

fn said(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// The whole state, with the updates' part: what most calls answer with.
async fn state(shell: &Shell) -> Answer {
    let mut state = shell.manager.view().await.map_err(said)?;
    state["update"] = shell.updates.state();
    Ok(state)
}

/// The account Proton asks to verify: one that restores its session, else the one being signed in.
pub fn verifying(shell: &Shell) -> Option<Arc<Bridge>> {
    shell.manager.list().into_iter().find(|account| account.pending_verification().is_some()).or_else(|| shell.manager.pending())
}

/// What the "Third-Party Licenses" link on the Info page carries in place of a web address.
const LICENSES_LINK: &str = "app:third-party-licenses";

/// The licences of the packages the app is built from (scripts/notices.mjs) are part of the program, as their terms ask.
/// To show them, the page is written out and opened with the browser.
fn open_third_party_licenses(app: &AppHandle) {
    let file = std::env::temp_dir().join("neutron-calendar-bridge-third-party-licenses.html");
    match std::fs::write(&file, include_str!("../notices/THIRD-PARTY-LICENSES.html")) {
        Ok(()) => drop(app.opener().open_path(file.to_string_lossy(), None::<&str>)),
        Err(error) => log::warn!("[app] the third-party licences could not be written out: {error}"),
    }
}

/// One-click setup of Calendar.app: the profile is written to the app's folder (yours only) and handed to macOS, which
/// shows it in System Settings for you to install.
fn set_up_calendar_app(app: &AppHandle, shell: &Arc<Shell>, account: Option<&str>) -> Result<(), String> {
    let profile = shell.manager.account(account).map_err(said)?.caldav_profile().map_err(said)?;
    remove_profile_file(&shell.dir);
    let folder = profile_folder(&shell.dir);
    neutron_bridge::files::make_private_dir(&folder).map_err(said)?;
    let file = folder.join(PROFILE_FILE_NAME);
    neutron_bridge::files::write_private(&file, &profile).map_err(said)?;
    let opened = app.opener().open_path(file.to_string_lossy(), None::<&str>).map_err(said);
    let shell = shell.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(PROFILE_REMOVAL).await;
        remove_profile_file(&shell.dir);
    });
    opened
}

#[tauri::command]
pub async fn bridge(app: AppHandle, window: WebviewWindow, name: String, args: Vec<Json>) -> Answer {
    // Only the app's own page: Proton's verification page has no business here.
    if window.label() != window::MAIN || !window.url().is_ok_and(|url| url.scheme() == "tauri" || url.host_str() == Some("tauri.localhost")) {
        return Err("not allowed".into());
    }
    answer(app, Some(window), name, args).await
}

/// What the window asks, answered: its page asks through `bridge`; the program that draws Herbert's card in glass
/// asks through its link (glass.rs), which has no page and passes no window.
pub async fn answer(app: AppHandle, window: Option<WebviewWindow>, name: String, args: Vec<Json>) -> Answer {
    let shell = app.state::<Arc<Shell>>().inner().clone();
    let none = Json::Null;
    let arg = |at: usize| args.get(at).unwrap_or(&none);
    let text = |at: usize| arg(at).as_str().map(str::to_string);
    let account = |at: usize| shell.manager.account(arg(at).as_str()).map_err(said);
    let manager = &shell.manager;
    match name.as_str() {
        "getBridgeState" => return state(&shell).await,
        "signIn" => {
            let credentials: Credentials = serde_json::from_value(arg(0).clone()).map_err(said)?;
            let signing_in = manager.signing_in(arg(1).as_str()).await.map_err(said)?;
            let signed_in = signing_in.scoped(signing_in.sign_in(credentials, true, None, None)).await;
            shell::changed(&app);
            signed_in.map_err(said)?;
            return state(&shell).await;
        }
        "completeHumanVerification" => {
            let solved = arg(0).is_object().then(|| (arg(0)["token"].as_str().unwrap_or("").to_string(), arg(0)["tokenType"].as_str().unwrap_or("captcha").to_string()));
            let verifying = verifying(&shell).ok_or("Bridge service is not ready")?;
            verifying.scoped(verifying.complete_verification(solved)).await.map_err(said)?;
            return state(&shell).await;
        }
        "cancelHumanVerification" => verifying(&shell).ok_or("Bridge service is not ready")?.cancel_verification(),
        "answerSignInPrompt" => manager.signing_in(arg(0).as_str()).await.map_err(said)?.answer_prompt(serde_json::from_value(arg(1).clone()).map_err(said)?).map_err(said)?,
        "cancelSignInPrompt" => manager.signing_in(arg(0).as_str()).await.map_err(said)?.cancel_prompt(),
        "addAccount" => manager.add_account(),
        "cancelAddAccount" => manager.cancel_add().await,
        "signOut" => manager.sign_out(&text(0).unwrap_or_default()).await.map_err(said)?,
        "removeAccount" => manager.remove(&text(0).unwrap_or_default()).await.map_err(said)?,
        "setAccountOrder" => manager.set_order(&arg(0).as_array().into_iter().flatten().filter_map(|id| id.as_str().map(str::to_string)).collect::<Vec<_>>()).map_err(said)?,
        "getCalendars" => return Ok(json!(account(0)?.served_calendars().map_err(said)?)),
        "getCalDAVConfig" => return account(0)?.caldav_settings(true).map_err(said),
        "getSyncStatus" => return account(0)?.sync_status().map_err(said),
        "getTranslations" => return Ok(json!({ "language": texts::current_language(), "catalog": texts::catalog_for(texts::current_language()).cloned().unwrap_or_default(), "locale": shell::system_locale() })),
        "getChangelog" => return Ok(json!(include_str!("../../../CHANGELOG.md"))),
        "refreshNow" => {
            manager.refresh(arg(0).as_str()).await.map_err(said)?;
            shell::changed(&app);
            return manager.account(arg(0).as_str()).map_err(said)?.sync_status().map_err(said);
        }
        "setOpenAtLogin" => {
            let on = *arg(0) == true;
            manager.account(None).map_err(said)?.set_open_at_login(on).map_err(said)?;
            let program = on.then(crate::login_item::program).flatten();
            manager.settings.update(|config| config.login_item_app_path = program);
        }
        "setCalendarSyncEnabled" => account(0)?.set_calendar_synced(&text(1).unwrap_or_default(), *arg(2) == true).map_err(said)?,
        "syncCalendar" => account(0)?.sync_calendar(&text(1).unwrap_or_default()).map_err(said)?,
        "syncCategory" => {
            let kind: CalendarKind = serde_json::from_value(arg(1).clone()).map_err(|_| format!("Unknown calendar group: {}", arg(1)))?;
            account(0)?.sync_group(kind).map_err(said)?;
        }
        "updateConfig" => {
            manager.change_settings(arg(0), arg(1).as_str()).map_err(said)?;
            if arg(0)["theme"].is_string() {
                window::tell_theme(&app);
            }
            if arg(0)["interface"].is_string() {
                crate::glass::switched(&app);
            }
            if let Some(automatic) = arg(0)["autoUpdate"].as_bool() {
                shell.updates.set_automatic(automatic);
            }
            if arg(0)["appLanguage"].is_string() {
                shell::apply_language(&app);
            }
        }
        // Herbert's card in glass (glass.rs): the page says where the card stands and hears whether it is drawn in
        // glass; and it says what happens in the window. Only the page asks these.
        "herbertGlass" => return Ok(json!(window.is_some() && crate::glass::place(&app, arg(0)))),
        // (It answers at once, and says to nobody that something has changed: the page tells the pointer's place
        // thirty times a second. At first this fell through to the end of this function, which tells the window
        // and the menu that the state has changed and answers with the whole state: with the pointer moving, the
        // window was drawn anew and the menu built anew thirty times a second, and Herbert's pictures were shown
        // three or four times a second. Tobi, 2026-12-25: "Severe framerate issues".)
        "herbertGlassSaw" => {
            if window.is_some() {
                crate::glass::saw(arg(0));
            }
            return Ok(Json::Null);
        }
        "unlockPro" => {
            let given = hex::encode(Sha256::digest(text(0).unwrap_or_default()));
            if !neutron_bridge::digest::same(given.as_bytes(), PRO_PASSWORD_SHA256.as_bytes()) {
                return Ok(json!(false));
            }
            manager.change_settings(&json!({ "proUnlocked": true }), None).map_err(said)?;
            shell::changed(&app);
            return Ok(json!(true));
        }
        "setUpCalendarApp" => {
            return Ok(match set_up_calendar_app(&app, &shell, arg(0).as_str()) {
                Ok(()) => {
                    log::info!("[setup] the Calendar.app profile was handed to System Settings");
                    json!({ "opened": true, "error": null })
                }
                Err(error) => {
                    log::warn!("[setup] Calendar.app profile: {error}");
                    json!({ "opened": false, "error": error })
                }
            });
        }
        "openProfilesSettings" => {
            let _ = app.opener().open_url("x-apple.systempreferences:com.apple.Profiles-Settings.extension", None::<&str>);
            return Ok(Json::Null);
        }
        "openExternal" => {
            if text(0).as_deref() == Some(LICENSES_LINK) {
                open_third_party_licenses(&app);
                return Ok(Json::Null);
            }
            // Only web links the app itself put on the page.
            let allowed = ["https://github.com/", "https://proton.me/", "https://www.gnu.org/", "https://ko-fi.com/"];
            if let Some(url) = text(0).filter(|url| allowed.iter().any(|start| url.starts_with(start))) {
                let _ = app.opener().open_url(url, None::<&str>);
            }
            return Ok(Json::Null);
        }
        "openWebCalendar" => {
            menus::open_web_calendar(&app, menus::Whose::First);
            return Ok(Json::Null);
        }
        "copyCalDAVPassword" => {
            // (clipboard managers may keep it anyway)
            let (_, password) = account(0)?.caldav_login().ok_or("Local CalDAV password is not initialized")?;
            arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(password.clone())).map_err(said)?;
            *shell.copied.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(password);
            let shell = shell.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(COPIED_PASSWORD).await;
                shell.clear_copied();
            });
            return Ok(Json::Null);
        }
        "deleteLogs" => {
            shell.log.ok_or("File logging is not available.")?.delete();
            log::info!("[app] the logs were deleted (Developer settings); a new bridge.log is started");
            return Ok(Json::Null);
        }
        "checkForUpdates" => return Ok(shell.updates.check(true).await),
        "installUpdate" => return Ok(json!(shell.updates.install())),
        "openHumanVerification" => {
            let (send, opened) = tokio::sync::oneshot::channel();
            let handle = app.clone();
            app.run_on_main_thread(move || drop(send.send(verification::open(&handle)))).map_err(said)?;
            let opened = opened.await.map_err(said)?;
            if let Err(error) = &opened {
                log::warn!("[app] Proton's verification window could not be opened: {error}");
            }
            opened?;
            return Ok(Json::Null);
        }
        "windowDrag" => {
            if let Some(window) = &window {
                let _ = window.start_dragging();
            }
            return Ok(Json::Null);
        }
        // (Linux and Windows: the window's own buttons, which are in the page there. Closing goes the window's
        // usual way: it is hidden, and the app stays in the menu bar or the notification area.)
        "windowMinimize" => {
            if let Some(window) = &window {
                let _ = window.minimize();
            }
            return Ok(Json::Null);
        }
        "windowClose" => {
            if let Some(window) = &window {
                let _ = window.close();
            }
            return Ok(Json::Null);
        }
        "windowZoom" => {
            if let Some(window) = &window {
                let _ = if window.is_maximized().unwrap_or(false) { window.unmaximize() } else { window.maximize() };
            }
            return Ok(Json::Null);
        }
        #[cfg(feature = "trial")]
        "trialSay" => {
            crate::trial::say(arg(0));
            return Ok(Json::Null);
        }
        "quit" => {
            shell::quit(&app);
            return Ok(Json::Null);
        }
        other => return Err(format!("the app knows no \"{other}\"")),
    };
    shell::changed(&app);
    state(&shell).await
}

#[cfg(test)]
mod tests {
    use super::LICENSES_LINK;

    /// The page's link and the app's answer to it go together, and the list in the program is one the script made.
    #[test]
    fn the_third_party_licenses_are_in_the_app_and_linked() {
        assert!(include_str!("../../ui/page/index.html").contains(&format!("data-href=\"{LICENSES_LINK}\"")));
        let list = include_str!("../notices/THIRD-PARTY-LICENSES.html");
        assert!(list.starts_with("<!-- made by scripts/notices.mjs for the dependencies "));
        assert!(list.contains("Proton AG") && list.contains("ZETETIC LLC") && list.contains("OpenSSL"));
    }
}
