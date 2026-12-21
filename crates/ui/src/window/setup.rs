//! The Setup page: Calendar.app's card (Auto Setup and Manual Setup), Thunderbird's and the other apps' pills, and
//! the alert while an app sends a wrong password.
//!
//! Upstream: src/renderer/renderer.js (showManualSetup, renderCalendarApp, renderClientStatus, renderClients,
//! renderCalDAVLogin).

use std::cell::Cell;

use serde_json::{Value as Json, json};
use web_sys::HtmlElement;

use super::{
    elements::els,
    overview::{app_name_of, caldav_login_overview_text},
    util::{Form, local, now, or_text, relative_time},
};
use crate::{
    dom::{Short, document},
    json::{Read, is_truthy},
    t, tn,
};

/// A request in the last 3 hours: the app is connected.
const RECENT_MS: f64 = 3.0 * 60.0 * 60.0 * 1000.0;

thread_local! {
    /// Set up Calendar.app (0.30): the steps after the click stay shown once macOS took the profile.
    static CALENDAR_APP_STEPS_SHOWN: Cell<bool> = const { Cell::new(false) };
}

pub fn show_calendar_app_steps() {
    CALENDAR_APP_STEPS_SHOWN.set(true);
    els().calendar_app_steps.hide(false);
}

/// 0.49: the Apple Calendar card's "Manual Setup": its values and steps behind "Show Instructions".
pub fn show_manual_setup(shown: bool) {
    let elements = els();
    elements.manual_setup_body.hide(!shown);
    elements.toggle_manual_setup.text(&if shown { t!("Hide Instructions") } else { t!("Show Instructions") });
    elements.toggle_manual_setup.attr("aria-expanded", if shown { "true" } else { "false" });
}

/// Whether the app asked in the last 3 hours.
fn recent(status: &Json) -> bool {
    status.truthy("lastRequestAt") && now() - status.n("lastRequestAt") < RECENT_MS
}

/// Set up Calendar.app (0.30): whether Calendar.app talks to the bridge, and the steps after the click.
pub fn render_calendar_app(bridge_state: &Json) {
    let elements = els();
    let never = json!({ "lastRequestAt": null, "thisRun": false });
    let status = if bridge_state.truthy("calendarApp") { &bridge_state["calendarApp"] } else { &never };
    // 0.39: the step names this account's Calendar.app account ("Proton (address)" with several).
    {
        let sentence = t!("Calendar.app then shows your calendars under {account} within a minute.", account = '\0');
        let mut parts = sentence.split('\0');
        let (before, after) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        if let Ok(name) = document().create_element("strong") {
            name.set_text_content(Some(&or_text(&bridge_state["calendarAppAccountName"], "Proton")));
            elements.calendar_app_step_account.replace_children_with_node(&js_sys::Array::of3(&before.into(), &name, &after.into()));
        }
    }
    // Connected = a request in the last 3 hours (Calendar.app refreshes every few minutes while the account exists).
    // 0.37.9: "seen during this run" no longer counts on its own — it kept the card green for the rest of the run
    // after the account had been removed from Calendar.app.
    if recent(status) {
        elements.calendar_app_pill.text(&t!("Connected"));
        elements.calendar_app_pill.set_class_name("status-pill status-healthy");
        elements.calendar_app_text.text(&t!("Calendar.app is connected (last request {when}). Nothing to do.", when = relative_time(&status["lastRequestAt"], true)));
        elements.set_up_calendar_app.text(&t!("Set Up Calendar.app Again"));
    } else if status.truthy("lastRequestAt") {
        elements.calendar_app_pill.text(&t!("Quiet"));
        elements.calendar_app_pill.set_class_name("status-pill status-connecting");
        elements.calendar_app_text.text(&t!("Calendar.app last asked {when}. If the account is gone from Calendar.app, set it up again.", when = relative_time(&status["lastRequestAt"], true)));
        elements.set_up_calendar_app.text(&t!("Set Up Calendar.app Again"));
    } else {
        elements.calendar_app_pill.text(&t!("Not set up"));
        elements.calendar_app_pill.set_class_name("status-pill status-disconnected");
        elements.calendar_app_text.text(&t!("Click Set Up Calendar.app and follow the steps."));
        elements.set_up_calendar_app.text(&t!("Set Up Calendar.app"));
    }
    if !CALENDAR_APP_STEPS_SHOWN.get() {
        elements.calendar_app_steps.hide(true);
    }
    // Signed in or not, the profile needs the bridge's local password, which exists from the first start on.
}

/// 0.49.1: the Thunderbird and other-apps cards' pills — the bridge tells the apps apart by their User-Agent.
/// Connected: a request in the last 3 hours; Quiet: seen before; else Not set up / Untested.
fn render_client_status(status: &Json, pill: &HtmlElement, line: &HtmlElement, app: &str, never: &str) {
    if recent(status) {
        pill.text(&t!("Connected"));
        pill.set_class_name("status-pill status-healthy");
        line.text(&t!("{app} is connected (last request {when}).", app = app, when = relative_time(&status["lastRequestAt"], true)));
        line.hide(false);
    } else if status.truthy("lastRequestAt") {
        pill.text(&t!("Quiet"));
        pill.set_class_name("status-pill status-connecting");
        line.text(&t!("{app} last asked {when}.", app = app, when = relative_time(&status["lastRequestAt"], true)));
        line.hide(false);
    } else {
        pill.text(never);
        pill.set_class_name(if never == t!("Untested") { "status-pill status-connecting" } else { "status-pill status-disconnected" });
        line.hide(true);
    }
}

pub fn render_clients(bridge_state: &Json) {
    let elements = els();
    let never = json!({ "lastRequestAt": null, "name": null });
    let of = |name: &str| if is_truthy(&bridge_state[name]) { bridge_state[name].clone() } else { never.clone() };
    render_client_status(&of("thunderbird"), &elements.thunderbird_pill, &elements.thunderbird_status, "Thunderbird", &t!("Not set up"));
    let other = of("otherClient");
    let name = if other.truthy("name") { super::util::text(&other["name"]) } else { t!("Another app") };
    render_client_status(&other, &elements.other_apps_pill, &elements.other_apps_status, &name, &t!("Untested"));
}

/// An app sends a wrong password (an old one, e.g. after the saved login was lost): the Setup page says so with the
/// password to enter; the Overview points there (the account's card says the same, see `caldav_login_overview_text`).
pub fn render_caldav_login(bridge_state: &Json) {
    let elements = els();
    let trouble = &bridge_state["caldavLogin"];
    elements.caldav_login_alert.hide(!is_truthy(trouble));
    if !is_truthy(trouble) {
        return;
    }
    let time = |at: &Json| local(at, Form::Clock);
    let tries = tn!("once", "{count} times", trouble.n("attempts"));
    let app = app_name_of(trouble);
    elements.caldav_login_kicker.text(&t!("{app} Cannot Sign In", app = app));
    if trouble.truthy("savedPasswordUnreadable") {
        elements.caldav_login_text.text(&caldav_login_overview_text(trouble));
        elements.caldav_login_steps.hide(true);
        return;
    }
    elements.caldav_login_text.text(&t!(
        "{app} sent a wrong password for the bridge {tries} since {since} (last at {last}) — probably one from before. Give it the password shown below:",
        app = app,
        tries = tries,
        since = time(&trouble["since"]),
        last = time(&trouble["lastAt"])
    ));
    // 0.49.3: the second step names where the password goes — Calendar.app's own place, or the app's prompt.
    elements.caldav_login_step_calendar_app.hide(trouble.s("app") != "Calendar.app");
    elements.caldav_login_step_other.hide(trouble.s("app") == "Calendar.app");
    elements.caldav_login_steps.hide(false);
}
