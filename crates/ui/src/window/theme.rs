//! The look (light, dark, or the system's), and the side panel's width.
//!
//! Upstream: src/renderer/renderer.js (Theme; Side panel width).

use std::cell::{Cell, RefCell};

use wasm_bindgen::JsCast;
use web_sys::{HtmlElement, MediaQueryList};

use super::calendars::update_status_popover;
use crate::dom::{self, Short, document, js_get, on, store, window};

// ─── Theme ───────────────────────────────────────────────────────────────────

thread_local! {
    static SYSTEM_DARK: Option<MediaQueryList> = window().match_media("(prefers-color-scheme: dark)").ok().flatten();
    static THEME_PREFERENCE: RefCell<&'static str> = const { RefCell::new("system") };
}

/// "system", "light" or "dark": what is chosen.
pub fn theme_preference() -> &'static str {
    THEME_PREFERENCE.with_borrow(|preference| *preference)
}

/// The page's root element (where the look and the panel's width are set).
fn root() -> Option<HtmlElement> {
    document().document_element().and_then(|root| root.dyn_into().ok())
}

pub fn apply_theme(preference: &str) {
    let preference = match preference {
        "light" => "light",
        "dark" => "dark",
        _ => "system",
    };
    THEME_PREFERENCE.set(preference);
    let dark = preference == "dark" || (preference == "system" && SYSTEM_DARK.with(|system| system.as_ref().is_some_and(MediaQueryList::matches)));
    if let Some(root) = root() {
        let _ = root.dataset().set("theme", if dark { "dark" } else { "light" });
    }
    // Read by the inline script in index.html before first paint (avoids a light flash). Where storage is not to be
    // had, the setting still lives in the app's configuration.
    store("theme", Some(preference));
}

/// The system changes between light and dark: the window follows, if that is what is chosen.
/// The Appearance tabs (2.0.0: tabs instead of a list to open): the one that is chosen, and the only one the Tab
/// key stops at (the arrow keys go from one to the next, as in any group of choices).
pub fn show_theme_choice(preference: &str) {
    show_tab_choice(&super::elements::els().setting_theme, preference);
}

/// A row of tabs with this one chosen (Appearance, Interface).
pub fn show_tab_choice(tabs: &HtmlElement, value: &str) {
    for tab in crate::dom::all_in(tabs, "[data-value]") {
        let chosen = tab.dataset().get("value").as_deref() == Some(value);
        let _ = tab.set_attribute("aria-checked", if chosen { "true" } else { "false" });
        tab.set_tab_index(if chosen { 0 } else { -1 });
    }
}

pub fn listen() {
    SYSTEM_DARK.with(|system| {
        if let Some(system) = system {
            on(system, "change", |_| apply_theme(theme_preference()));
        }
    });
}

// ─── Side panel width (1.0.6) ────────────────────────────────────────────────

/// The panel's right edge can be dragged, like a side panel in Claude: 235 to 420 px, 338 px by default. The width is
/// remembered in localStorage and read before first paint by the inline script in index.html; a double-click on the
/// edge puts it back.
///
/// 2.0.0, at Tobi's wish: 338 px by default, the width he dragged the window of glass to (at first 283), and never
/// under 235 (1.0.x: 251, as wide as Proton Calendar's, and 200).
/// The numbers are the page's own: styles.css names them (--sidebar-min, --sidebar-default, --sidebar-max), and here
/// they are read from it. So the comparison with the 1.0.x window can hand the new window the old numbers (it does,
/// in its style sheet), and both panels stay the same to the pixel there.
#[derive(Clone, Copy)]
enum Width {
    Min,
    Default,
    Max,
}

fn sidebar_width(which: Width) -> f64 {
    let (name, otherwise) = match which {
        Width::Min => ("--sidebar-min", 235.0),
        Width::Default => ("--sidebar-default", 338.0),
        Width::Max => ("--sidebar-max", 420.0),
    };
    root()
        .and_then(|root| window().get_computed_style(&root).ok().flatten())
        .and_then(|style| style.get_property_value(name).ok())
        .and_then(|value| value.trim().trim_end_matches("px").parse::<f64>().ok())
        .filter(|px| px.is_finite() && *px > 0.0)
        .unwrap_or(otherwise)
}

fn set_sidebar_width(width: f64) -> f64 {
    // (Math.min and Math.max pass on what is not a number)
    let px = if width.is_nan() { f64::NAN } else { super::util::round(sidebar_width(Width::Max).min(sidebar_width(Width::Min).max(width))) };
    if let Some(root) = root() {
        let _ = root.style().set_property("--sidebar-width", &format!("{}px", super::util::number(px)));
    }
    px
}

/// (Where storage is not to be had, the width lasts for this window.)
fn remember_sidebar_width(px: f64) {
    if px == sidebar_width(Width::Default) {
        store("sidebar-width", None);
    } else {
        store("sidebar-width", Some(&super::util::number(px)));
    }
}

/// A drag of the edge: where it began, and the width it has given the panel so far.
#[derive(Clone, Copy)]
struct Drag {
    start_x: f64,
    start_width: f64,
    width: Option<f64>,
}

thread_local! {
    static DRAG: Cell<Option<Drag>> = const { Cell::new(None) };
}

/// The pointer's place across the window, as the event tells it.
fn client_x(event: &web_sys::Event) -> f64 {
    js_get(event, "clientX").as_f64().unwrap_or(f64::NAN)
}

pub fn listen_to_sidebar_resizer() {
    let Some(resizer) = dom::maybe("sidebar-resizer") else { return };
    on(&resizer, "pointerdown", {
        let resizer = resizer.clone();
        move |event| {
            if js_get(&event, "button").as_f64() != Some(0.0) {
                return;
            }
            let Some(sidebar) = resizer.parent_element() else { return };
            DRAG.set(Some(Drag { start_x: client_x(&event), start_width: sidebar.get_bounding_client_rect().width(), width: None }));
            // (a synthetic event, as the window harness sends it, has no pointer to capture)
            let _ = resizer.set_pointer_capture(js_get(&event, "pointerId").as_f64().unwrap_or(0.0) as i32);
            resizer.class("is-dragging", true);
            if let Some(body) = document().body() {
                body.class("is-resizing-sidebar", true);
            }
            event.prevent_default();
        }
    });
    on(&resizer, "pointermove", |event| {
        let Some(drag) = DRAG.get() else { return };
        let width = set_sidebar_width(drag.start_width + client_x(&event) - drag.start_x);
        DRAG.set(Some(Drag { width: Some(width), ..drag }));
        crate::pro::fit(); // a narrower panel wraps the title onto more lines and leaves Herbert less room
    });
    let end_drag = {
        let resizer = resizer.clone();
        move |_: web_sys::Event| {
            let Some(drag) = DRAG.take() else { return };
            if let Some(width) = drag.width {
                remember_sidebar_width(width);
            }
            resizer.class("is-dragging", false);
            if let Some(body) = document().body() {
                body.class("is-resizing-sidebar", false);
            }
            update_status_popover();
        }
    };
    on(&resizer, "pointerup", end_drag.clone());
    on(&resizer, "pointercancel", end_drag);
    on(&resizer, "dblclick", |_| {
        remember_sidebar_width(set_sidebar_width(sidebar_width(Width::Default)));
        crate::pro::fit();
    });
}
