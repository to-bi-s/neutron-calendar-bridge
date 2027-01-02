//! What the window does itself in the app: it is moved by its side panel and the strip at its top (there is no title
//! bar on the Mac), keeps the web view's own menu and reload shortcuts away, and takes the shortcuts where there is no
//! menu bar (Linux, Windows).
//!
//! In Electron these were -webkit-app-region in styles.css and the app's menu.

use wasm_bindgen::JsCast;
use web_sys::{KeyboardEvent, MouseEvent};

use crate::{
    api, call,
    dom::{Short, on, on_capture, spawn, target, window},
};

/// The parts of the window it can be moved by, and what on them is for clicking.
const DRAG: &str = ".auth-sidebar, .nav-sidebar, .window-drag-strip";
const NO_DRAG: &str = "button, input, select, textarea, a, .nav-item, .nav-footer, .herbert-home, .sidebar-resizer, .window-buttons, .caption-buttons";

fn ask(name: &'static str) {
    spawn(async move {
        let _ = call!(name).await;
    });
}

pub fn start() {
    if !api::in_app() {
        return;
    }
    on(&window(), "mousedown", |event| {
        let (Some(mouse), Some(target)) = (event.dyn_ref::<MouseEvent>(), target(&event)) else { return };
        if mouse.button() == 0 && target.up(DRAG).is_some() && target.up(NO_DRAG).is_none() {
            // (a double click makes the window large, or as it was)
            ask(if mouse.detail() == 2 { "windowZoom" } else { "windowDrag" });
        }
    });
    // Linux and Windows: the window has no title bar of its own; its three buttons are in the page (index.html:
    // "window-…" as Ubuntu draws them, "caption-…" as Windows does).
    on(&window(), "click", |event| {
        let Some(button) = target(&event).and_then(|target| target.up(".window-button, .caption-button")) else { return };
        ask(match button.id().rsplit('-').next() {
            Some("minimize") => "windowMinimize",
            Some("maximize") => "windowZoom",
            _ => "windowClose",
        });
    });
    // The web view's own menu offers "Reload", which would empty the window.
    on(&window(), "contextmenu", |event| {
        if target(&event).is_none_or(|target| target.up("input, textarea").is_none()) {
            event.prevent_default();
        }
    });
    let menu_bar = api::platform() == "darwin";
    on_capture(&window(), "keydown", move |event| {
        let Some(pressed) = event.dyn_ref::<KeyboardEvent>() else { return };
        let key = pressed.key().to_lowercase();
        if key == "f5" || ((pressed.ctrl_key() || pressed.meta_key()) && key == "r") {
            event.prevent_default();
        }
        // On the Mac the menu bar has the shortcuts.
        if menu_bar || !pressed.ctrl_key() || pressed.alt_key() || pressed.shift_key() {
            return;
        }
        match key.as_str() {
            "," => crate::window::navigate("settings"),
            "u" => crate::window::navigate("setup"),
            "i" => crate::window::navigate("info"),
            "f1" => crate::window::navigate("overview"),
            "r" => spawn(async {
                let _ = call!("refreshNow", serde_json::Value::Null).await;
            }),
            "w" => ask("openWebCalendar"),
            "q" => ask("quit"),
            _ => return,
        }
        event.prevent_default();
    });
}
