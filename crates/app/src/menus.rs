//! The menu-bar icon with its menu, and the app's own menu while a window is open. What the first one says is the
//! bridge's (neutron_bridge::menu); here it becomes a native menu, built again only when it changes.
//!
//! Upstream: src/main/main.ts (ensureTray, refreshTrayMenu, setApplicationMenu).

use std::sync::Arc;

use neutron_bridge::{
    menu::{MenuItem as Entry, MenuState, menu_items, overall_status, web_calendar_url},
    t,
};
use serde_json::Value as Json;
use tauri::{
    AppHandle, Manager,
    image::Image,
    menu::{IconMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::TrayIconBuilder,
};
use tauri_plugin_opener::OpenerExt;

use crate::{shell::{self, DISPLAY_NAME, Shell}, window};

const TRAY: &str = "neutron";

/// What the menus were last built from.
#[derive(Default)]
pub struct Shown {
    key: String,
    tool_tip: String,
    /// What a click on each entry of the menu-bar menu does.
    actions: Vec<Json>,
    /// For how many accounts the app's menu was built ("Refresh Now" or "Refresh All Accounts").
    accounts: Option<usize>,
    /// The entries of the menu-bar menu as it stands, and its native items. An entry that only changes its words, its
    /// symbol or its greying is changed in place, which also reaches a menu that is open.
    entries: Vec<Entry>,
    built: Vec<Option<Built>>,
}

/// A native item of the menu-bar menu.
enum Built {
    Plain(MenuItem<tauri::Wry>),
    WithSymbol(IconMenuItem<tauri::Wry>),
}

/// The frames of a turning sync symbol (resources/icons/menu/spinner*).
#[cfg(target_os = "macos")]
pub const SPINNER_FRAMES: usize = 12;
/// For the app check, which has no syncing account: every symbol turns.
#[cfg(all(target_os = "macos", feature = "trial"))]
pub static TURN_EVERY_SYMBOL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The frames for a syncing account's symbol; `None` for a symbol that stands still.
#[cfg(target_os = "macos")]
fn spinner(symbol: &str) -> Option<&'static [Image<'static>]> {
    macro_rules! frames {
        ($folder:literal) => {{
            static FRAMES: std::sync::OnceLock<Vec<Image<'static>>> = std::sync::OnceLock::new();
            FRAMES.get_or_init(|| {
                macro_rules! frame {
                    ($number:literal) => {
                        Image::from_bytes(include_bytes!(concat!("../../../resources/icons/menu/", $folder, "/frame-", $number, "@2x.png")))
                    };
                }
                [frame!("00"), frame!("01"), frame!("02"), frame!("03"), frame!("04"), frame!("05"), frame!("06"), frame!("07"), frame!("08"), frame!("09"), frame!("10"), frame!("11")].into_iter().flatten().collect()
            })
        }};
    }
    let frames = match symbol {
        "account-syncing" => frames!("spinner"),
        "account-syncing-warning" => frames!("spinner-warning"),
        "account-syncing-initial" => frames!("spinner-initial"),
        _ => return None,
    };
    (frames.len() == SPINNER_FRAMES).then_some(frames.as_slice())
}

/// Whether a menu that opens is the menu-bar menu as it was last built (told by its entries), and if so, which of its
/// rows keep it open when clicked: Refresh Now, so that one sees the sync turn.
#[cfg(target_os = "macos")]
pub fn rows_that_keep_the_menu_open(app: &AppHandle, titles: &[Option<String>]) -> Vec<usize> {
    let shell = app.state::<Arc<Shell>>();
    let shown = shell.menus.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let label = |entry: &Entry| match entry {
        Entry::Item { label, .. } => Some(label.clone()),
        Entry::Separator => None,
    };
    if shown.entries.is_empty() || !shown.entries.iter().map(label).eq(titles.iter().cloned()) {
        return Vec::new();
    }
    shown.entries.iter().enumerate().filter(|(_, entry)| matches!(entry, Entry::Item { action, .. } if action.get("sync").is_some())).map(|(index, _)| index).collect()
}

#[cfg(target_os = "macos")]
fn entry_symbol(entry: &Entry) -> Option<String> {
    match entry {
        Entry::Item { icon, .. } => icon.clone(),
        Entry::Separator => None,
    }
}

/// One step on for every syncing account's symbol, all in step. (On the main thread, from the open menu's timer.)
#[cfg(target_os = "macos")]
pub fn turn(app: &AppHandle, step: usize) {
    let shell = app.state::<Arc<Shell>>();
    let shown = shell.menus.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    for (entry, built) in shown.entries.iter().zip(&shown.built) {
        #[cfg(feature = "trial")]
        let name = &if TURN_EVERY_SYMBOL.load(std::sync::atomic::Ordering::Relaxed) { Some("account-syncing".to_string()) } else { entry_symbol(entry) };
        #[cfg(not(feature = "trial"))]
        let name = &entry_symbol(entry);
        if let (Some(name), Some(Built::WithSymbol(item))) = (name, built)
            && let Some(frames) = spinner(name)
        {
            let _ = item.set_icon(Some(frames[step % frames.len()].clone()));
        }
    }
}

/// The coloured symbols of the menu (resources/icons/menu), at twice their size for sharp screens.
fn symbol(name: &str) -> Option<Image<'static>> {
    macro_rules! symbols {
        ($($name:literal),*) => {
            match name {
                $($name => include_bytes!(concat!("../../../resources/icons/menu/", $name, "@2x.png")).as_slice(),)*
                _ => return None,
            }
        };
    }
    let png = symbols!(
        "status-connected", "status-connecting", "status-warning", "status-error", "account-connected", "account-connecting", "account-error", "account-warning", "account-syncing",
        "account-syncing-warning", "account-syncing-initial", "blank"
    );
    Image::from_bytes(png).ok()
}

/// The icon in the menu bar. On the Mac a template: the system draws it dark or light like its own. Windows draws no
/// templates (a black one would vanish on a dark task bar), so there it is the app's coloured icon.
///
/// The Mac's picture is 44 pixels high: the menu bar draws a picture at most 22 points high, so that is two pixels
/// to the point, sharp, and the drawing in it comes out 13 by 14 points, the size of Proton Mail Bridge's icon
/// beside it (2.0.0; the 36-pixel picture was stretched to 22 points and stood about 17 by 18 points).
fn tray_icon() -> Option<Image<'static>> {
    if cfg!(windows) {
        return Image::from_bytes(include_bytes!("../../../resources/icons/linux/32x32.png")).ok();
    }
    if cfg!(target_os = "macos") {
        return Image::from_bytes(include_bytes!("../../../resources/icons/menu-bar-icon-mac@2x.png")).ok();
    }
    Image::from_bytes(include_bytes!("../../../resources/icons/menu-bar-icon@2x.png")).ok()
}

/// "Connecting…" until the list of accounts is read; from then on every account has its line.
fn state(shell: &Shell) -> Option<MenuState> {
    shell.manager.is_loaded().then(|| shell.manager.menu_state())
}

pub fn set_up(app: &AppHandle) -> tauri::Result<()> {
    #[cfg(target_os = "macos")]
    {
        crate::menu_pictures::keep_visible();
        crate::menu_spinner::watch(app);
    }
    let mut tray = TrayIconBuilder::with_id(TRAY).show_menu_on_left_click(!cfg!(windows));
    if let Some(icon) = tray_icon() {
        tray = tray.icon_templated(icon); // (a template on the Mac only)
    }
    // On Windows the right button opens the menu, and a click opens the window, as apps in the notification area do.
    #[cfg(windows)]
    let tray = tray.on_tray_icon_event(|tray, event| {
        if let tauri::tray::TrayIconEvent::Click { button: tauri::tray::MouseButton::Left, button_state: tauri::tray::MouseButtonState::Up, .. } = event {
            window::show(tray.app_handle());
        }
    });
    tray.build(app)?;
    rebuild(app);
    Ok(())
}

/// Builds both menus again, whatever they show now (after a change of language).
pub fn rebuild(app: &AppHandle) {
    {
        let shell = app.state::<Arc<Shell>>();
        let mut shown = shell.menus.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        (shown.key, shown.accounts) = (String::new(), None);
    }
    refresh(app);
}

/// Brings the menu-bar menu and its tooltip up to date. (On the main thread.)
pub fn refresh(app: &AppHandle) {
    let shell = app.state::<Arc<Shell>>();
    let Some(tray) = app.tray_by_id(TRAY) else { return };
    let state = state(&shell);
    let items = menu_items(state.as_ref());
    let message = match &state {
        None => overall_status(None).1,
        Some(state) if state.accounts.is_empty() => state.signing_in.as_ref().map(|account| account.message.clone()).unwrap_or_default(),
        Some(state) => {
            let several = state.accounts.len() > 1;
            let lines: Vec<String> = state.accounts.iter().map(|account| match &account.username {
                Some(name) if several => format!("{name}: {}", account.message),
                _ => account.message.clone(),
            }).filter(|line| !line.is_empty()).collect();
            lines.join("\n")
        }
    };
    let tool_tip = format!("{DISPLAY_NAME} v{}{}", env!("CARGO_PKG_VERSION"), if message.is_empty() { String::new() } else { format!(" — {message}") });
    let key = serde_json::to_string(&items).unwrap_or_default();
    let count = shell.manager.count();
    let (new_tip, new_menu, new_count) = {
        let mut shown = shell.menus.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        // (only what changed: on Linux every new tooltip draws the icon again, and an open menu flickers)
        let changed = (shown.tool_tip != tool_tip, shown.key != key, shown.accounts != Some(count));
        if changed.1 {
            shown.actions = items.iter().map(|item| match item {
                Entry::Item { action, .. } => action.clone(),
                Entry::Separator => Json::Null,
            }).collect();
        }
        (shown.tool_tip, shown.key, shown.accounts) = (tool_tip.clone(), key, Some(count));
        changed
    };
    if new_tip {
        let _ = tray.set_tooltip(Some(&tool_tip));
    }
    if new_count {
        set_app_menu(app, count);
    }
    if !new_menu {
        return;
    }
    // The same entries with other words, symbols or greying: the items that are there are changed. A menu that is open
    // shows it at once (a sync that starts or ends); a new menu would only show the next time it opens.
    {
        let mut shown = shell.menus.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        /// What makes an entry another kind of item: a separator, a symbol at all, its shortcut.
        fn kind(entry: &Entry) -> Option<(bool, Option<&'static str>)> {
            match entry {
                Entry::Separator => None,
                Entry::Item { icon, accelerator, .. } => Some((icon.is_some(), *accelerator)),
            }
        }
        if shown.built.len() == items.len() && shown.entries.iter().map(kind).eq(items.iter().map(kind)) {
            for ((before, after), built) in shown.entries.iter().zip(&items).zip(&shown.built) {
                let (Entry::Item { label: old_label, icon: old_icon, enabled: old_enabled, .. }, Entry::Item { label, icon, enabled, .. }, Some(built)) = (before, after, built) else { continue };
                let (was_enabled, is_enabled) = (old_enabled.unwrap_or(true), enabled.unwrap_or(true));
                let _ = match built {
                    Built::Plain(item) => (old_label != label).then(|| item.set_text(label)).transpose().and((was_enabled != is_enabled).then(|| item.set_enabled(is_enabled)).transpose()),
                    Built::WithSymbol(item) => {
                        if old_icon != icon {
                            let _ = item.set_icon(icon.as_deref().and_then(symbol));
                        }
                        (old_label != label).then(|| item.set_text(label)).transpose().and((was_enabled != is_enabled).then(|| item.set_enabled(is_enabled)).transpose())
                    }
                };
            }
            shown.entries = items;
            // (a row the app draws itself does not hear of the change)
            #[cfg(target_os = "macos")]
            crate::menu_rows::redraw();
            return;
        }
    }
    let built = (|| -> tauri::Result<(Menu<tauri::Wry>, Vec<Option<Built>>)> {
        let menu = Menu::new(app)?;
        let mut natives = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            natives.push(match item {
                Entry::Separator => {
                    menu.append(&PredefinedMenuItem::separator(app)?)?;
                    None
                }
                Entry::Item { label, icon, accelerator, enabled, .. } => {
                    let (id, enabled) = (format!("tray:{index}"), enabled.unwrap_or(true));
                    Some(match icon.as_deref().and_then(symbol) {
                        Some(image) => {
                            let item = IconMenuItem::with_id(app, id, label, enabled, Some(image), *accelerator)?;
                            menu.append(&item)?;
                            Built::WithSymbol(item)
                        }
                        None => {
                            let item = MenuItem::with_id(app, id, label, enabled, *accelerator)?;
                            menu.append(&item)?;
                            Built::Plain(item)
                        }
                    })
                }
            });
        }
        Ok((menu, natives))
    })();
    match built {
        Ok((menu, natives)) => {
            let _ = tray.set_menu(Some(menu));
            let mut shown = shell.menus.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            (shown.entries, shown.built) = (items, natives);
        }
        Err(error) => log::warn!("[tray] the menu could not be built: {error}"),
    }
}

/// Whose web calendar: the plain one, the first account's, or one account's.
pub enum Whose<'a> {
    Nobody,
    First,
    Account(&'a str),
}

/// Proton Calendar in the browser; with an account, its address as a hint for Proton's account picker.
pub fn open_web_calendar(app: &AppHandle, whose: Whose) {
    let shell = app.state::<Arc<Shell>>();
    let account = match whose {
        Whose::Nobody => None,
        Whose::First => shell.manager.list().into_iter().next(),
        Whose::Account(id) => shell.manager.by_id(id),
    };
    let address = account.and_then(|account| account.account_label());
    let _ = app.opener().open_url(web_calendar_url(address.as_deref()), None::<&str>);
}

/// Refresh Now, of one account or all.
fn refresh_now(app: &AppHandle, account: Option<String>) {
    let shell = app.state::<Arc<Shell>>().inner().clone();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = shell.manager.refresh(account.as_deref()).await {
            log::warn!("[sync] sync now: {error}");
        }
        shell::changed(&app);
    });
}

/// A click in one of the menus.
pub fn clicked(app: &AppHandle, id: &str) {
    let shell = app.state::<Arc<Shell>>();
    match id {
        "app:settings" => window::open(app, "settings", None),
        "app:overview" => window::open(app, "overview", None),
        "app:calendars" => window::open(app, "calendars", None),
        "app:setup" => window::open(app, "setup", None),
        "app:info" => window::open(app, "info", None),
        "app:refresh" => refresh_now(app, None),
        "app:web-first" => open_web_calendar(app, Whose::First),
        "app:web" => open_web_calendar(app, Whose::Nobody),
        "app:quit" => shell::quit(app),
        "app:close" => {
            if let Some(window) = app.webview_windows().values().find(|window| window.is_focused().unwrap_or(false)) {
                let _ = window.close();
            }
        }
        "app:manual" => drop(app.opener().open_url("https://github.com/to-bi-s/neutron-calendar-bridge#readme", None::<&str>)),
        "app:report" => drop(app.opener().open_url("https://github.com/to-bi-s/neutron-calendar-bridge/issues", None::<&str>)),
        _ => {
            let Some(index) = id.strip_prefix("tray:").and_then(|index| index.parse::<usize>().ok()) else { return };
            let action = shell.menus.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).actions.get(index).cloned().unwrap_or_default();
            let text = |name: &str| action[name].as_str().map(str::to_string);
            if action == "quit" {
                shell::quit(app);
            } else if action == "install-update" {
                if !shell.updates.install() {
                    window::open(app, "info", None);
                }
            } else if action == "web" {
                open_web_calendar(app, Whose::Nobody);
            } else if let Some(account) = text("web") {
                open_web_calendar(app, Whose::Account(&account));
            } else if action.get("sync").is_some() {
                refresh_now(app, text("sync"));
            } else if let Some(page) = text("open") {
                window::open(app, &page, text("account").as_deref());
            }
        }
    }
}

/// The app's own menu on the Mac: the shortcuts of the menu-bar menu work here too. Cmd-W opens the web calendar as
/// there, so closing the window has no shortcut. (Linux and Windows have no menu bar; the window takes the shortcuts.)
fn set_app_menu(app: &AppHandle, accounts: usize) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let built = (|| -> tauri::Result<Menu<tauri::Wry>> {
        let item = |id: &str, label: String, accelerator: Option<&str>| MenuItem::with_id(app, id, label, true, accelerator);
        let separator = || PredefinedMenuItem::separator(app);
        let about = tauri::menu::AboutMetadata {
            name: Some(DISPLAY_NAME.into()),
            version: Some(env!("CARGO_PKG_VERSION").into()),
            short_version: Some(String::new()),
            credits: Some("Bridge for Proton Calendar. Unofficial: not affiliated with or endorsed by Proton AG.".into()),
            copyright: Some("Original work © 2026 Tactless Autist; modifications © 2026 Tobi. GPL-3.0-only.".into()),
            ..Default::default()
        };
        let own = Submenu::with_items(app, DISPLAY_NAME, true, &[
            &PredefinedMenuItem::about(app, Some(&t!("About {app}", app = DISPLAY_NAME)), Some(about))?,
            &separator()?,
            &item("app:settings", t!("Settings…"), Some("CmdOrCtrl+,"))?,
            &separator()?,
            &PredefinedMenuItem::services(app, None)?,
            &separator()?,
            &PredefinedMenuItem::hide(app, Some(&t!("Hide {app}", app = DISPLAY_NAME)))?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &separator()?,
            &item("app:quit", t!("Quit Bridge"), Some("CmdOrCtrl+Q"))?,
        ])?;
        let edit = Submenu::with_items(app, t!("Edit"), true, &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &separator()?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ])?;
        let view = Submenu::with_items(app, t!("View"), true, &[
            &item("app:overview", t!("Overview"), Some("CmdOrCtrl+F1"))?,
            &item("app:calendars", t!("Calendars"), None)?,
            &item("app:setup", t!("Setup"), Some("CmdOrCtrl+U"))?,
            &item("app:info", t!("Info"), Some("CmdOrCtrl+I"))?,
            &separator()?,
            &item("app:refresh", if accounts > 1 { t!("Refresh All Accounts") } else { t!("Refresh Now") }, Some("CmdOrCtrl+R"))?,
            &item("app:web-first", t!("Web Calendar"), Some("CmdOrCtrl+W"))?,
            &separator()?,
            &PredefinedMenuItem::fullscreen(app, None)?,
        ])?;
        let windows = Submenu::with_items(app, t!("Window"), true, &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
            &item("app:close", t!("Close Window"), None)?,
        ])?;
        let help = Submenu::with_items(app, t!("Help"), true, &[
            &item("app:manual", t!("Open GitHub (Manual and Source Code)"), None)?,
            &item("app:report", t!("Report a Problem"), None)?,
            &separator()?,
            &item("app:web", t!("Proton Calendar on the Web"), None)?,
        ])?;
        Menu::with_items(app, &[&own, &edit, &view, &windows, &help])
    })();
    match built {
        Ok(menu) => drop(app.set_menu(menu)),
        Err(error) => log::warn!("[app] the menu could not be built: {error}"),
    }
}

/// What the menu-bar menu says right now.
#[cfg(feature = "trial")]
pub fn listing(app: &AppHandle) -> Json {
    let shell = app.state::<Arc<Shell>>();
    let shown = shell.menus.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    #[cfg(target_os = "macos")]
    let kept = crate::menu_pictures::kept();
    #[cfg(not(target_os = "macos"))]
    let kept = None::<usize>;
    // (symbolsKept: how many pictures macOS 27 was asked to keep visible; null where the system shows them anyway)
    serde_json::json!({ "toolTip": shown.tool_tip, "items": serde_json::from_str::<Json>(&shown.key).unwrap_or_default(), "symbolsKept": kept })
}

#[cfg(test)]
mod tests {
    /// Every symbol the bridge names for a menu entry is a picture the app has.
    #[test]
    fn every_symbol_of_the_menu_is_a_picture() {
        for name in ["status-connected", "status-connecting", "status-warning", "status-error", "account-connected", "account-connecting", "account-error", "account-warning", "account-syncing", "account-syncing-warning", "account-syncing-initial", "blank"] {
            let image = super::symbol(name).unwrap_or_else(|| panic!("no picture for {name}"));
            assert!(image.width() > 0 && image.height() > 0, "{name}");
        }
    }

    /// A syncing account's symbol has its twelve frames; the others stand still.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_sync_symbols_have_their_frames() {
        for name in ["account-syncing", "account-syncing-warning", "account-syncing-initial"] {
            assert_eq!(super::spinner(name).map(<[_]>::len), Some(super::SPINNER_FRAMES), "{name}");
        }
        assert!(super::spinner("account-connected").is_none() && super::spinner("status-connected").is_none());
    }
}
