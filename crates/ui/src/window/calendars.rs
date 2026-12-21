//! The Calendars page: groups, a status dot per calendar (hover or click for the reason) and sync buttons (one
//! calendar, or a whole group). The bridge tells the window when anything changes.
//!
//! Upstream: src/renderer/renderer.js (calendarTogglesPending to updateStatusPopover; the calendar list's listeners).

use std::{cell::RefCell, collections::HashSet};

use serde_json::Value as Json;
use wasm_bindgen::JsCast;
use web_sys::{Event, HtmlElement, HtmlInputElement, Node};

use super::{
    elements::els,
    render::render_state,
    state,
    util::{css_escape, field, labelled, log_time, number, or_text, relative_time, run, set_dashboard_error, text},
};
use crate::{
    call,
    dom::{Short, all_in, document, escape_html, first_in, js_get, on, query, target, window},
    i18n::translate,
    json::Read,
    t,
};

thread_local! {
    /// 0.48: calendars whose tick is being saved (only those wait; the others can be changed meanwhile).
    static CALENDAR_TOGGLES_PENDING: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    /// The list as it was last drawn. Nothing: draw it again whatever the state says.
    static LAST_CALENDAR_LIST_HTML: RefCell<Option<String>> = const { RefCell::new(Some(String::new())) };
    static STATUS_POPOVER: RefCell<StatusPopover> = const { RefCell::new(StatusPopover { calendar_id: None, pinned: false, hint_element: None }) };
}

struct Group {
    kind: &'static str,
    title: &'static str,
    hint: Option<&'static str>,
    no_group_sync: bool,
}

const CALENDAR_GROUPS: [Group; 4] = [
    Group { kind: "own", title: "My Calendars", hint: None, no_group_sync: false },
    Group { kind: "shared", title: "Shared with Me", hint: None, no_group_sync: false },
    Group { kind: "subscribed", title: "Subscribed Calendars", hint: None, no_group_sync: false },
    Group { kind: "holidays", title: "Public Holidays", hint: Some("Synced when the bridge signs in and every day at midnight; the arrows sync one now."), no_group_sync: true },
];

pub const SYNC_ICON: &str = concat!(
    r#"<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M13.2 6.4A5.4 5.4 0 0 0 3.4 4.6" /><path d="M2.8 9.6a5.4 5.4 0 0 0 9.8 1.8" />"#,
    r#"<path class="arrowhead" d="M3.6 1.9v2.9h2.9" /><path class="arrowhead" d="M12.4 14.1v-2.9H9.5" /></svg>"#
);
const QUEUED_ICON: &str = r#"<svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="5.6" /><path d="M8 4.8V8l2.2 1.4" /></svg>"#;

pub const STATUS_LABELS: &[(&str, &str)] = &[("ok", "In Sync"), ("warning", "Needs Attention"), ("error", "Problem"), ("off", "Not Synced")];

/// The status popover: which calendar it belongs to, and whether a click pinned it; or the control whose hint it shows
/// (0.32.7).
struct StatusPopover {
    calendar_id: Option<String>,
    pinned: bool,
    hint_element: Option<HtmlElement>,
}

/// The list is drawn again with the next state, even if nothing visible changed.
pub fn redraw_calendar_list() {
    LAST_CALENDAR_LIST_HTML.set(Some(String::new()));
}

/// The popover belongs to nothing any more (the page changes).
pub fn forget_status_popover() {
    STATUS_POPOVER.with_borrow_mut(|popover| {
        popover.calendar_id = None;
        popover.pinned = false;
        popover.hint_element = None;
    });
}

fn calendar_sync_control(calendar: &Json, signed_in: bool) -> String {
    let id = escape_html(&field(calendar, "protonCalendarId"));
    let name = field(calendar, "displayName");
    if calendar.s("syncState") == "syncing" {
        let warning = if calendar.s("status") == "warning" { " is-warning" } else { "" };
        return format!(
            r#"<span class="sync-control sync-spinning{warning}" data-hint="{}" aria-label="{}">{SYNC_ICON}</span>"#,
            escape_html(&t!("Syncing {name}…", name = name)),
            escape_html(&t!("Syncing"))
        );
    }
    if calendar.s("syncState") == "queued" {
        return if calendar.truthy("queuedManually") {
            let hint = escape_html(&t!("Queued — click to take {name} off the queue", name = name));
            format!(r#"<button type="button" class="sync-control sync-queued" data-sync-calendar="{id}" data-hint="{hint}" aria-label="{hint}">{QUEUED_ICON}</button>"#)
        } else {
            format!(r#"<span class="sync-control sync-queued is-auto" data-hint="{}">{QUEUED_ICON}</span>"#, escape_html(&t!("Queued by the regular sync")))
        };
    }
    if !signed_in || !calendar.truthy("syncEnabled") || calendar.truthy("removed") {
        return r#"<span class="sync-control sync-placeholder" aria-hidden="true"></span>"#.into();
    }
    let hint = escape_html(&t!("Sync {name} now", name = name));
    format!(r#"<button type="button" class="sync-control" data-sync-calendar="{id}" data-hint="{hint}" aria-label="{hint}">{SYNC_ICON}</button>"#)
}

fn calendar_row_html(calendar: &Json, signed_in: bool, toggles_pending: &HashSet<String>) -> String {
    let sync_enabled = calendar["syncEnabled"] != false;
    // lastPolledAt moves on every sync; lastSyncedAt only when something in the calendar changed.
    let sync_parts = if sync_enabled {
        let mut parts = vec![escape_html(&t!("Checked {when}", when = relative_time(&calendar["lastPolledAt"], true)))];
        if calendar.truthy("lastSyncedAt") {
            parts.push(escape_html(&t!("last change {when}", when = relative_time(&calendar["lastSyncedAt"], true))));
        }
        parts
    } else {
        vec![escape_html(&t!("Excluded from Sync"))]
    };
    let state = if calendar.truthy("removed") {
        t!("Removed in Proton")
    } else if calendar.truthy("readOnly") {
        t!("Read-only ({reason})", reason = if calendar.truthy("readOnlyReason") { text(&calendar["readOnlyReason"]) } else { t!("in Proton") })
    } else {
        t!("Active")
    };
    let meta = [vec![escape_html(&field(calendar, "slug")), escape_html(&state)], sync_parts].concat().join(" · ");
    let toggle_disabled = calendar.truthy("removed") || calendar["protonCalendarId"].as_str().is_some_and(|id| toggles_pending.contains(id));
    let status = or_text(&calendar["status"], "ok");
    let id = escape_html(&field(calendar, "protonCalendarId"));
    let excluded = if sync_enabled { "" } else { " is-excluded" };
    let toggle_label = escape_html(&t!("Sync {name} to Calendar.app", name = field(calendar, "displayName")));
    let toggle_title = escape_html(&if sync_enabled { t!("Untick to stop syncing this calendar") } else { t!("Tick to sync this calendar") });
    let checked = if sync_enabled { "checked" } else { "" };
    let disabled = if toggle_disabled { "disabled" } else { "" };
    let color = escape_html(&field(calendar, "color"));
    let name = escape_html(&field(calendar, "displayName"));
    let sync_control = calendar_sync_control(calendar, signed_in);
    let status_class = escape_html(&status);
    let status_label = escape_html(&labelled(STATUS_LABELS, &status));
    let status_message = if calendar.truthy("statusMessage") { format!(": {}", escape_html(&text(&calendar["statusMessage"]))) } else { String::new() };
    let mark = if status == "error" { r#"<span aria-hidden="true">!</span>"# } else { "" };
    format!(
        r#"
        <article class="calendar-row{excluded}">
            <input
                type="checkbox"
                class="calendar-sync-toggle"
                data-calendar-id="{id}"
                aria-label="{toggle_label}"
                title="{toggle_title}"
                {checked}
                {disabled}
            />
            <span class="calendar-swatch" style="background:{color};"></span>
            <div class="calendar-text">
                <div class="calendar-name">{name}</div>
                <div class="calendar-meta">{meta}</div>
            </div>
            <div class="calendar-actions">
                {sync_control}
                <button type="button" class="status-dot status-{status_class}" data-status-calendar="{id}"
                    aria-label="{status_label}{status_message}">{mark}</button>
            </div>
        </article>"#
    )
}

fn group_sync_control(group: &Group, calendars: &[&Json], signed_in: bool) -> String {
    if group.no_group_sync || !signed_in {
        return String::new();
    }
    let synced: Vec<&&Json> = calendars.iter().filter(|calendar| calendar["syncEnabled"] != false && !calendar.truthy("removed")).collect();
    if synced.is_empty() {
        return String::new();
    }
    if synced.iter().any(|calendar| calendar.s("syncState") == "syncing") {
        let warning = if synced.iter().any(|calendar| calendar.s("status") == "warning") { " is-warning" } else { "" };
        return format!(
            r#"<span class="sync-control sync-spinning{warning}" data-hint="{}">{SYNC_ICON}</span>"#,
            escape_html(&t!("Syncing {name}…", name = translate(group.title, &[])))
        );
    }
    let hint = escape_html(&t!("Sync every ticked calendar in {group}", group = translate(group.title, &[])));
    format!(r#"<button type="button" class="sync-control" data-sync-group="{}" data-hint="{hint}" aria-label="{hint}">{SYNC_ICON}</button>"#, group.kind)
}

pub fn calendar_list_html(calendars: &[Json], signed_in: bool, account: Option<&Json>, toggles_pending: &HashSet<String>) -> String {
    // 0.49.9: a signed-out account says so here too, with the way back (the Overview card has the same button).
    let signed_out = match account {
        Some(account) if !signed_in && account.s("health") != "connecting" => {
            let note = escape_html(&t!("This account is signed out. Its calendars are listed again once you sign in."));
            let margin = if calendars.is_empty() { "0" } else { "22px" };
            let id = escape_html(&field(account, "accountId"));
            let again = escape_html(&t!("Sign In Again"));
            format!(
                r#"<p style="color:var(--text-weak);margin:0 0 14px;">{note}</p>
            <div class="button-row" style="margin-bottom:{margin};"><button type="button" class="primary-button" data-reauth-account="{id}">{again}</button></div>"#
            )
        }
        _ => String::new(),
    };
    if !signed_out.is_empty() && calendars.is_empty() {
        return signed_out;
    }
    if calendars.is_empty() {
        return format!(r#"<p style="color:var(--text-weak);margin:0;">{}</p>"#, escape_html(&t!("No calendars mirrored yet.")));
    }
    let groups: String = CALENDAR_GROUPS
        .iter()
        .map(|group| {
            let members: Vec<&Json> = calendars.iter().filter(|calendar| or_text(&calendar["kind"], "own") == group.kind).collect();
            if members.is_empty() {
                return String::new();
            }
            let title = escape_html(&translate(group.title, &[]));
            let sync_control = group_sync_control(group, &members, signed_in);
            let hint = group.hint.map_or_else(String::new, |hint| format!(r#"<p class="calendar-group-hint">{}</p>"#, escape_html(&translate(hint, &[]))));
            let rows: String = members.iter().map(|calendar| calendar_row_html(calendar, signed_in, toggles_pending)).collect();
            format!(
                r#"
                <section class="calendar-group">
                    <header class="calendar-group-header">
                        <h3>{title}</h3>
                        {sync_control}
                    </header>
                    {hint}
                    <div class="calendar-group-list">{rows}</div>
                </section>"#
            )
        })
        .collect();
    signed_out + &groups
}

/// What a focused control in the list stands for: a calendar, or a group.
fn focus_key(element: &web_sys::Element) -> Option<String> {
    ["data-calendar-id", "data-group"].into_iter().find_map(|name| element.get_attribute(name).filter(|value| !value.is_empty()))
}

pub fn render_calendars(calendars: &[Json], signed_in: bool, account: Option<&Json>) {
    let html = CALENDAR_TOGGLES_PENDING.with_borrow(|pending| calendar_list_html(calendars, signed_in, account, pending));
    // Only replace the list when it changed, so running spinners and hover states are not reset.
    if LAST_CALENDAR_LIST_HTML.with_borrow(|shown| shown.as_deref() != Some(&html)) {
        let list = &els().calendar_list;
        // 0.37.16: a rebuilt list would drop the keyboard focus (a switch toggled with Space is gone with its row);
        // the focused control is found again by what it stands for.
        let focused = document().active_element().filter(|focused| {
            let focused: &Node = focused;
            list.contains(Some(focused))
        });
        let key = focused.as_ref().and_then(focus_key);
        let class = focused.as_ref().map_or_else(String::new, web_sys::Element::class_name);
        list.html(&html);
        LAST_CALENDAR_LIST_HTML.set(Some(html));
        if let Some(key) = key {
            let again = all_in(list, "[data-calendar-id], [data-group]").into_iter().find(|element| focus_key(element).as_ref() == Some(&key) && element.class_name() == class);
            if let Some(again) = again {
                let _ = again.focus();
            }
        }
    }
    update_status_popover();
}

/// What the popover says about a calendar: its title, the reason, and when that happened.
pub fn status_popover_text(calendar: &Json) -> (String, String, String) {
    let label = labelled(STATUS_LABELS, &field(calendar, "status"));
    let when = if calendar.truthy("statusAt") { log_time(&calendar["statusAt"]) } else { String::new() };
    if calendar.s("status") == "ok" {
        return (label, t!("Checked {when}.", when = relative_time(&calendar["lastPolledAt"], true)), String::new());
    }
    (label, or_text(&calendar["statusMessage"], ""), when)
}

fn status_popover_html(calendar: &Json) -> String {
    let (title, body, when) = status_popover_text(calendar);
    let mut html = format!(r#"<p class="status-popover-title">{} · {}</p>"#, escape_html(&field(calendar, "displayName")), escape_html(&title));
    if !body.is_empty() {
        html += &format!(r#"<p class="status-popover-body">{}</p>"#, escape_html(&body));
    }
    if !when.is_empty() {
        html += &format!(r#"<p class="status-popover-when">{}</p>"#, escape_html(&when));
    }
    html
}

/// Places the popover under its anchor (above when there is no room), right-aligned to it.
fn place_status_popover(popover: &HtmlElement, anchor: &HtmlElement) {
    let rect = anchor.get_bounding_client_rect();
    let width = f64::from(popover.offset_width());
    let height = f64::from(popover.offset_height());
    let inner = |size: Result<wasm_bindgen::JsValue, wasm_bindgen::JsValue>| size.ok().and_then(|size| size.as_f64()).unwrap_or(f64::NAN);
    let (inner_width, inner_height) = (inner(window().inner_width()), inner(window().inner_height()));
    let left = (inner_width - width - 12.0).min(rect.right() - width + 8.0).max(12.0);
    let below = rect.bottom() + 8.0;
    let top = if below + height > inner_height - 12.0 { rect.top() - height - 8.0 } else { below };
    let style = popover.style();
    let _ = style.set_property("left", &format!("{}px", number(left)));
    let _ = style.set_property("top", &format!("{}px", number(top.max(12.0))));
}

pub fn update_status_popover() {
    let elements = els();
    let popover = &elements.status_popover;
    // A sync control's hint (what the native tooltip used to say, shown at once in the same box as the dots' details).
    let (hint_element, pinned) = STATUS_POPOVER.with_borrow(|popover| (popover.hint_element.clone(), popover.pinned));
    if let Some(control) = hint_element.filter(|_| !pinned) {
        let hint = control.data("hint").filter(|hint| !hint.is_empty());
        if let Some(hint) = hint.filter(|_| control.is_connected() && control.offset_parent().is_some() && control.matches(":hover").unwrap_or(false)) {
            popover.set_class_name("status-popover is-hint");
            popover.html(&format!(r#"<p class="status-popover-body">{}</p>"#, escape_html(&hint)));
            popover.hide(false);
            place_status_popover(popover, &control);
            return;
        }
        STATUS_POPOVER.with_borrow_mut(|popover| popover.hint_element = None);
    }
    let calendar_id = STATUS_POPOVER.with_borrow(|popover| popover.calendar_id.clone());
    let bridge_state = state::bridge_state();
    let calendar = calendar_id.as_deref().and_then(|id| bridge_state.list("calendars").iter().find(|entry| entry["protonCalendarId"].as_str() == Some(id)));
    let anchor = calendar_id.as_deref().filter(|id| !id.is_empty()).and_then(|id| first_in(&elements.calendar_list, &format!(r#"[data-status-calendar="{}"]"#, css_escape(id))));
    // Gone, on a hidden page, or no longer under the mouse (the list was redrawn meanwhile): hide.
    let shown = calendar.zip(anchor.filter(|anchor| anchor.offset_parent().is_some())).filter(|(_, anchor)| pinned || anchor.matches(":hover").unwrap_or(false));
    let Some((calendar, anchor)) = shown else {
        popover.hide(true);
        STATUS_POPOVER.with_borrow_mut(|popover| {
            popover.calendar_id = None;
            popover.pinned = false;
        });
        return;
    };
    popover.set_class_name(&format!("status-popover status-{}{}", field(calendar, "status"), if pinned { " is-pinned" } else { "" }));
    popover.html(&status_popover_html(calendar));
    popover.hide(false);
    place_status_popover(popover, &anchor);
}

/// The nearest element upwards from where the event happened that the selector matches.
fn closest(event: &Event, selector: &str) -> Option<HtmlElement> {
    target(event).and_then(|target| target.up(selector))
}

/// Whether the mouse went to something inside this element.
fn went_inside(element: &HtmlElement, event: &Event) -> bool {
    element.contains(js_get(event, "relatedTarget").dyn_ref::<Node>())
}

pub fn listen() {
    let elements = els();
    let list = &elements.calendar_list;

    // Sync one calendar / a group; a second click on a calendar queued by hand takes it off the queue.
    on(list, "click", |event| {
        let calendar_button = closest(&event, "[data-sync-calendar]");
        let group_button = closest(&event, "[data-sync-group]");
        let dot = closest(&event, "[data-status-calendar]");
        run(async move {
            if let Some(button) = calendar_button.clone().or_else(|| group_button.clone()) {
                button.disable(true);
                let asked = match &calendar_button {
                    Some(calendar_button) => call!("syncCalendar", state::selected_account_id(), calendar_button.data("syncCalendar")).await,
                    None => call!("syncCategory", state::selected_account_id(), group_button.as_ref().and_then(|button| button.data("syncGroup"))).await,
                };
                button.disable(false);
                redraw_calendar_list(); // draw the list again even if nothing visible changed
                if let Err(error) = render_state().await.and(asked.map(|_| ())) {
                    set_dashboard_error(&error);
                }
            } else if let Some(dot) = dot {
                // A click pins the details until a click anywhere else.
                let id = dot.data("statusCalendar");
                STATUS_POPOVER.with_borrow_mut(|popover| {
                    let same_pinned = popover.pinned && popover.calendar_id == id;
                    popover.calendar_id = if same_pinned { None } else { id };
                    popover.pinned = !same_pinned;
                });
                update_status_popover();
            }
        });
    });

    // Hovering a dot shows its details, hovering a sync control its hint; leaving hides them (unless pinned by a click).
    on(list, "mouseover", |event| {
        let dot = closest(&event, "[data-status-calendar]");
        let control = closest(&event, "[data-hint]");
        let pinned = STATUS_POPOVER.with_borrow(|popover| popover.pinned);
        if let Some(dot) = dot.filter(|_| !pinned) {
            STATUS_POPOVER.with_borrow_mut(|popover| popover.calendar_id = dot.data("statusCalendar"));
            update_status_popover();
        } else if let Some(control) = control.filter(|_| !pinned) {
            STATUS_POPOVER.with_borrow_mut(|popover| popover.hint_element = Some(control));
            update_status_popover();
        }
    });
    on(list, "mouseout", |event| {
        let dot = closest(&event, "[data-status-calendar]");
        let control = closest(&event, "[data-hint]");
        let pinned = STATUS_POPOVER.with_borrow(|popover| popover.pinned);
        if dot.is_some_and(|dot| !pinned && !went_inside(&dot, &event)) {
            STATUS_POPOVER.with_borrow_mut(|popover| popover.calendar_id = None);
            update_status_popover();
        } else if control.is_some_and(|control| !went_inside(&control, &event)) {
            STATUS_POPOVER.with_borrow_mut(|popover| popover.hint_element = None);
            update_status_popover();
        }
    });
    on(&document(), "click", |event| {
        let pinned = STATUS_POPOVER.with_borrow(|popover| popover.pinned);
        if pinned && closest(&event, "[data-status-calendar]").is_none() && closest(&event, "#status-popover").is_none() {
            STATUS_POPOVER.with_borrow_mut(|popover| {
                popover.calendar_id = None;
                popover.pinned = false;
            });
            update_status_popover();
        }
    });
    on(&window(), "resize", |_| update_status_popover());
    on(&document(), "keydown", |event| {
        let shows_something = STATUS_POPOVER.with_borrow(|popover| popover.calendar_id.as_deref().is_some_and(|id| !id.is_empty()) || popover.hint_element.is_some());
        if js_get(&event, "key").as_string().as_deref() == Some("Escape") && shows_something {
            forget_status_popover();
            update_status_popover();
        }
    });
    if let Some(content) = query(".nav-content") {
        on(&content, "scroll", |_| update_status_popover());
    }

    on(list, "change", |event| {
        let Some(checkbox) = closest(&event, ".calendar-sync-toggle") else { return };
        let Some(calendar_id) = checkbox.data("calendarId").filter(|id| !id.is_empty()) else { return };
        if CALENDAR_TOGGLES_PENDING.with_borrow(|pending| pending.contains(&calendar_id)) {
            return;
        }
        run(async move {
            // 0.48: only this switch waits while the change is saved (the bridge no longer waits for the sync it
            // starts), so other calendars can be ticked or unticked while an account syncs.
            CALENDAR_TOGGLES_PENDING.with_borrow_mut(|pending| pending.insert(calendar_id.clone()));
            checkbox.disable(true);
            let elements = els();
            match call!("setCalendarSyncEnabled", state::selected_account_id(), calendar_id, checkbox.unchecked_ref::<HtmlInputElement>().checked()).await {
                Ok(_) => elements.dashboard_error.hide(true),
                Err(error) => set_dashboard_error(&error),
            }
            CALENDAR_TOGGLES_PENDING.with_borrow_mut(|pending| pending.remove(&calendar_id));
            LAST_CALENDAR_LIST_HTML.set(None); // the row was disabled by hand above: rebuild it whatever the state says
            if render_state().await.is_err() {
                return;
            }
            // The switch was disabled while the change was saved (a disabled control loses the focus): the keyboard
            // stays on the one that was toggled (0.37.16).
            if let Some(toggle) = first_in(&elements.calendar_list, &format!(r#".calendar-sync-toggle[data-calendar-id="{}"]"#, css_escape(&calendar_id))) {
                let _ = toggle.focus();
            }
        });
    });
}

/// Every text of the label tables here (the test of the catalogs reads them).
#[cfg(test)]
pub fn labels() -> Vec<&'static str> {
    CALENDAR_GROUPS.iter().flat_map(|group| [Some(group.title), group.hint]).flatten().chain(STATUS_LABELS.iter().map(|(_, label)| *label)).collect()
}
