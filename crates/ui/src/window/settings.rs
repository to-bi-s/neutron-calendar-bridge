//! The Settings page (and the Info page's update line): the Emails card, the switches, the developer options, the
//! languages, the Pro Version's password, and what happens when one of them is changed.
//!
//! Upstream: src/renderer/renderer.js (renderInvitationLanguage, renderNewCalendarAddress; Invitations;
//! renderRequestStats, calendarEmailsStatusText; renderAppLanguage; the settings' listeners; renderUpdate; the Pro
//! Version's switch).

use std::{cell::RefCell, future::Future};

use serde_json::{Value as Json, json};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{EventTarget, HtmlOptionElement, HtmlSelectElement};

use super::{
    elements::els,
    markdown::{render_markdown, without_title},
    render::render_state,
    state,
    theme::{apply_theme, show_theme_choice, theme_preference},
    util::{Form, confirm, content, field, label, local, locale_compare, number, number_of, or_text, round, run, set_dashboard_error, text, trim},
};
use crate::{
    call,
    dom::{Short, after, all_in, document, escape_html, on, query_all, target},
    i18n::translate,
    json::{Read, is_truthy},
    t, tn,
};

pub const EMAIL_MODE_HINTS: &[(&str, &str)] = &[
    ("test", "Test mode (set in the configuration file): only the listed addresses get emails; a change that would email anyone else is refused."),
    (
        "dry-run",
        "Off: nothing is sent and nothing changes in Proton; the emails that would have gone out are written to the log and listed on the Overview. For trying things out without emailing anyone.",
    ),
    ("live", "On: invitations, updates, cancellations and answers are emailed just like from Proton Calendar."),
];

/// The hint as it stands in index.html (the English key), for when the window puts it back.
pub const DETAILED_LOGGING_HINT: &str = "The log normally leaves out private details such as event titles and addresses. Switch this on only while tracing a problem.";

/// The main card's warning while a developer mode is in force (the mode itself is set under Developer Options).
pub const EMAIL_MODE_WARNINGS: &[(&str, &str)] = &[
    ("test", "Test mode is on (Developer Options): emails go only to the allowed addresses."),
    ("dry-run", "Dry run is on (Developer Options): nothing is sent and nothing changes in Proton."),
];

thread_local! {
    static INVITATION_LANGUAGES_KEY: RefCell<String> = const { RefCell::new(String::new()) };
    static NEW_CALENDAR_ADDRESS_KEY: RefCell<String> = const { RefCell::new(String::new()) };
    static APP_LANGUAGES_KEY: RefCell<String> = const { RefCell::new(String::new()) };
}

/// The language changed: the selects are filled again in the new one.
pub fn forget_languages() {
    INVITATION_LANGUAGES_KEY.set(String::new());
    APP_LANGUAGES_KEY.set(String::new());
}

/// Whether the keyboard is on this element (a select someone is choosing from is left alone).
fn has_focus(element: &JsValue) -> bool {
    document().active_element().is_some_and(|active| {
        let active: &JsValue = &active;
        active == element
    })
}

/// The select's choices, built anew: (value, text) each.
fn fill(select: &HtmlSelectElement, options: impl IntoIterator<Item = (String, String)>) {
    select.set_inner_html("");
    for (value, text) in options {
        if let Ok(option) = document().create_element("option") {
            let option: HtmlOptionElement = option.unchecked_into();
            option.set_value(&value);
            option.set_text_content(Some(&text));
            let _ = select.append_child(&option);
        }
    }
}

/// A language on offer: its code as the select's value, its name as the text.
fn language_option(language: &Json) -> (String, String) {
    (field(language, "code"), content(&language["name"]))
}

/// What "Same as Proton Calendar" means right now: the name of Proton Calendar's invitation language, if it is known.
pub fn proton_language_name(languages: &[Json], proton: &Json) -> Option<String> {
    if !is_truthy(proton) {
        return None;
    }
    let proton = text(proton);
    let short = proton.split(['_', '-']).next().unwrap_or("");
    let found = languages.iter().find(|entry| entry.s("code") == proton || entry.s("code").split('_').next() == Some(short));
    Some(found.filter(|entry| entry.truthy("name")).map_or(proton.clone(), |entry| text(&entry["name"])))
}

/// The choices for the language of invitation emails: Proton Calendar's own first.
pub fn invitation_language_choices(languages: &[Json], proton_name: Option<&str>) -> Vec<(String, String)> {
    let first = match proton_name {
        Some(name) => t!("Same as Proton Calendar ({language})", language = name),
        None => t!("Same as Proton Calendar"),
    };
    std::iter::once(("proton".to_string(), first)).chain(languages.iter().map(language_option)).collect()
}

/// The one that is chosen: a language on offer, else Proton Calendar's.
pub fn invitation_language_chosen(bridge_state: &Json) -> String {
    let chosen = or_text(&bridge_state["invitationEmailLanguage"], "proton");
    if bridge_state.list("invitationEmailLanguages").iter().any(|entry| entry.s("code") == chosen) { chosen } else { "proton".into() }
}

/// 0.31: the language of invitation emails — Proton Calendar's setting, or one of Proton's languages.
fn render_invitation_language(bridge_state: &Json) {
    let elements = els();
    let languages = bridge_state.list("invitationEmailLanguages");
    let proton_name = proton_language_name(languages, &bridge_state["protonInviteLanguage"]);
    let key = json!([languages, proton_name]).to_string();
    let select = &elements.setting_invitation_language;
    if INVITATION_LANGUAGES_KEY.with_borrow(|shown| *shown != key) {
        INVITATION_LANGUAGES_KEY.set(key);
        fill(select, invitation_language_choices(languages, proton_name.as_deref()));
    }
    if !has_focus(select) {
        select.set_value(&invitation_language_chosen(bridge_state));
    }
    select.set_disabled(languages.is_empty());
    elements.invitation_language_hint.text(&if languages.is_empty() {
        t!("The linked proton-calendar-client has no translations yet (rebuild it with the languages patch); emails are in English.")
    } else {
        t!("The emails use Proton's own texts. \"Same as Proton Calendar\" follows the invitation language set in Proton Calendar.")
    });
}

/// 0.37: which of the account's addresses owns calendars made in Calendar.app (only with several addresses).
pub fn render_new_calendar_address(bridge_state: &Json) {
    let elements = els();
    let addresses = bridge_state.list("addresses");
    let show = bridge_state.truthy("signedIn") && addresses.len() > 1;
    elements.new_calendar_address_card.hide(!show);
    if !show {
        return;
    }
    let key = json!([addresses, bridge_state["accountId"]]).to_string();
    let select = &elements.setting_new_calendar_address;
    if NEW_CALENDAR_ADDRESS_KEY.with_borrow(|shown| *shown != key) {
        NEW_CALENDAR_ADDRESS_KEY.set(key);
        fill(select, new_calendar_address_choices(addresses));
    }
    if !has_focus(select) {
        select.set_value(&new_calendar_address_chosen(bridge_state));
    }
}

/// The choices for the address of new calendars: "the first active one" first.
pub fn new_calendar_address_choices(addresses: &[Json]) -> Vec<(String, String)> {
    let first = (String::new(), t!("First active address ({address})", address = addresses.first().map_or_else(|| "undefined".into(), text)));
    std::iter::once(first).chain(addresses.iter().map(|address| (text(address), content(address)))).collect()
}

/// The one that is chosen: one of the addresses, else the first active one ("").
pub fn new_calendar_address_chosen(bridge_state: &Json) -> String {
    let chosen = or_text(&bridge_state["newCalendarAddress"], "");
    if bridge_state.list("addresses").iter().any(|address| address.as_str() == Some(&chosen)) { chosen } else { String::new() }
}

/// The Emails card and the developer options (the selected account's; the invitation log is on its Overview card).
pub fn render_invitations(bridge_state: &Json) {
    let elements = els();
    let signed_in = bridge_state.truthy("signedIn");
    let supported = bridge_state.truthy("invitationsSupported");
    // The mode in force (live unless developer options are on) and the setting the select shows.
    let mode = or_text(&bridge_state["invitationEmailMode"], "live");
    let mode_setting = or_text(&bridge_state["invitationEmailModeSetting"], &mode);

    // Settings card. 1.0.4: one switch — on = live, off = dry run (test mode stays reachable in the configuration file).
    elements.invitation_support_note.hide(supported || !signed_in);
    elements.setting_send_emails.set_checked(mode_setting != "dry-run");
    elements.invitation_mode_hint.text(&label(EMAIL_MODE_HINTS, &mode_setting).map_or_else(String::new, |hint| translate(hint, &[])));
    let warning = label(EMAIL_MODE_WARNINGS, &mode).filter(|_| supported && signed_in).map_or_else(String::new, |warning| translate(warning, &[]));
    elements.invitation_mode_warning.text(&warning);
    elements.invitation_mode_warning.hide(warning.is_empty());
    render_invitation_language(bridge_state);
    elements.setting_notifications.set_checked(bridge_state["notifications"] != false);
    elements.setting_notification_titles.set_checked(bridge_state["notificationTitles"] != false);
    elements.setting_notification_titles.set_disabled(bridge_state["notifications"] == false);
    elements.setting_auto_update.set_checked(bridge_state["autoUpdate"] != false);
    // 1.0.6: the Pro Version — the golden switch, and the golden tag next to the version wherever it shows.
    let pro = bridge_state.truthy("proUnlocked");
    elements.setting_pro.set_checked(pro);
    // 2.0.0: Herbert in Liquid Glass, once he is there. (The setting is the one that chose between the two kinds of
    // window while there was a window of glass, "interface": "simple" is off, everything else on.)
    elements.pro_glass.hide(!pro);
    elements.setting_herbert_glass.set_checked(bridge_state["interface"] != "simple");
    for node in query_all("[data-pro-tag]") {
        node.hide(!pro);
    }
    if pro {
        hide_pro_unlock();
    }

    // Emails about meetings
    let calendar_emails_supported = bridge_state.truthy("calendarEmailsSupported");
    let after = or_text(&bridge_state["calendarEmailsAfter"], "leave");
    elements.calendar_emails_support_note.hide(calendar_emails_supported || !signed_in);
    let disabled = !calendar_emails_supported && signed_in;
    elements.setting_calendar_emails.set_disabled(disabled);
    if !has_focus(&elements.setting_calendar_emails) {
        elements.setting_calendar_emails.set_value(&after);
    }
    elements.calendar_emails_folder_field.hide(after != "folder");
    elements.setting_calendar_emails_folder.set_disabled(disabled);
    if !has_focus(&elements.setting_calendar_emails_folder) {
        elements.setting_calendar_emails_folder.set_value(&or_text(&bridge_state["calendarEmailsFolder"], "Calendar"));
    }
    let emails_status = &bridge_state["calendarEmailsStatus"];
    let status_text = calendar_emails_status_text(emails_status, &after, &mode, signed_in);
    elements.calendar_emails_status.hide(status_text.is_empty());
    elements.calendar_emails_status.text(&status_text);
    elements.calendar_emails_status.class("has-problem", emails_status.truthy("problem"));
    // Developer options: shown, and in force, only while the switch is on.
    let developer_mode = bridge_state.truthy("developerMode");
    elements.setting_developer_mode.set_checked(developer_mode);
    elements.developer_options.hide(!developer_mode);
    let detailed = or_text(&bridge_state["detailedLogging"], "off");
    if !has_focus(&elements.setting_detailed_logging) {
        elements.setting_detailed_logging.set_value(&detailed);
    }
    elements.setting_detailed_logging.set_disabled(!developer_mode);
    elements.detailed_logging_hint.text(&if developer_mode && detailed == "24h" && bridge_state.truthy("detailedLoggingUntil") {
        t!("On until {until}: the log includes private details (titles, addresses, email text).", until = local(&bridge_state["detailedLoggingUntil"], Form::WeekdayClock))
    } else if developer_mode && detailed == "on" {
        t!("On: the log includes private details (titles, addresses, email text) until you switch it off.")
    } else {
        translate(DETAILED_LOGGING_HINT, &[])
    });
    render_request_stats(&bridge_state["requestStats"]);
}

/// "5 min" from a minute on, "30 s" below.
fn minutes(ms: f64) -> String {
    if ms >= 60_000.0 { format!("{} min", number(round(ms / 60_000.0))) } else { format!("{} s", number(round(ms / 1000.0))) }
}

/// How the bridge talks to Proton, line by line (in English: for developers).
fn request_stats_rows(stats: &Json) -> Vec<(&'static str, String)> {
    let time = |at: &Json| local(at, Form::Clock);
    let or = |value: &Json, otherwise: Json| if is_truthy(value) { value.clone() } else { otherwise };
    let mut answers: Vec<(&String, &Json)> = stats["answers"].as_object().map(|answers| answers.iter().collect()).unwrap_or_default();
    answers.sort_by(|(a, _), (b, _)| locale_compare(a, b));
    let answer_text = answers.iter().map(|(kind, count)| format!("{} × {kind}", text(count))).collect::<Vec<_>>().join(", ");
    let passes = or(&stats["lastHourPasses"], json!({ "passes": 0, "full": 0, "requests": 0, "decrypted": 0, "changes": 0 }));
    let cadence = or(&stats["cadence"], json!({ "mode": "fixed", "intervalMs": 0, "nextAt": null }));
    let interval = minutes(cadence["intervalMs"].as_f64().unwrap_or(f64::NAN));
    let cadence_text = if cadence.s("mode") == "fixed" {
        format!("every {interval} (the client lists everything each time)")
    } else {
        format!(
            "{}every {interval}{}",
            if cadence.s("mode") == "quiet" { "quiet: " } else { "things are changing: " },
            if cadence.truthy("nextAt") { format!(", next at {}", time(&cadence["nextAt"])) } else { String::new() }
        )
    };
    let feed = or(&stats["feed"], json!({ "enabled": false, "lastFullAt": null, "calendars": 0, "following": 0 }));
    let feed_text = if feed.truthy("enabled") {
        format!(
            "{} of {} calendar(s) follow their feed; everything last listed in full {} (again at the first check of the day)",
            field(&feed, "following"),
            field(&feed, "calendars"),
            if feed.truthy("lastFullAt") { format!("at {}", time(&feed["lastFullAt"])) } else { "not yet".into() }
        )
    } else {
        "not available with this client: everything is listed each pass".into()
    };
    let last_pass = &stats["lastPass"];
    let decrypt = &stats["decrypt"];
    vec![
        (
            "Last hour",
            format!(
                "{} request(s) ({} since {}); {} sync pass(es), {} of them full, with {} request(s), {} event(s) decrypted, {} change(s)",
                field(stats, "lastHour"),
                field(stats, "requests"),
                time(&stats["since"]),
                field(&passes, "passes"),
                field(&passes, "full"),
                field(&passes, "requests"),
                field(&passes, "decrypted"),
                field(&passes, "changes")
            ),
        ),
        (
            "Last sync pass",
            if is_truthy(last_pass) {
                format!(
                    "{}: {} change(s), {} request(s) during it (also Calendar.app's changes), {} decrypted, {} s, at {}",
                    if last_pass.s("kind") == "full" { "everything listed" } else { "changes only" },
                    field(last_pass, "changes"),
                    field(last_pass, "requests"),
                    field(last_pass, "decrypted"),
                    field(last_pass, "seconds"),
                    time(&last_pass["at"])
                )
            } else {
                "none yet".into()
            },
        ),
        ("Change feeds", feed_text),
        ("Checks", cadence_text),
        (
            "Decrypted",
            if is_truthy(decrypt) {
                format!(
                    "{} event(s) since the app started; {} time(s) an unchanged event was reused ({} kept)",
                    field(decrypt, "decrypted"),
                    field(decrypt, "reused"),
                    field(decrypt, "cached")
                )
            } else {
                "—".into()
            },
        ),
        ("Answers", if answer_text.is_empty() { "—".into() } else { answer_text }),
        ("Sent again", field(stats, "retries")),
        (
            "Session",
            format!(
                "{}; {} sign-in(s), {} renewal(s)",
                if stats.truthy("resumedSession") { "resumed at start" } else { "signed in with the password" },
                field(stats, "signIns"),
                field(stats, "sessionRenewals")
            ),
        ),
        (
            "Slow-downs",
            if stats.truthy("rateLimited") {
                format!(
                    "{} (last at {}, {} s){}",
                    field(stats, "rateLimited"),
                    time(&stats["lastRateLimit"]["at"]),
                    field(&stats["lastRateLimit"], "seconds"),
                    if stats.truthy("pausedUntil") { format!("; waiting until {}", time(&stats["pausedUntil"])) } else { String::new() }
                )
            } else {
                "none".into()
            },
        ),
    ]
}

pub fn request_stats_html(stats: &Json) -> String {
    request_stats_rows(stats).iter().map(|(label, value)| format!("<dt>{}</dt><dd>{}</dd>", escape_html(label), escape_html(value))).collect()
}

/// Developer settings: how the bridge talks to Proton (only while developer options are on).
fn render_request_stats(stats: &Json) {
    let elements = els();
    elements.developer_stats.hide(!is_truthy(stats));
    if !is_truthy(stats) {
        return;
    }
    elements.developer_stats_list.html(&request_stats_html(stats));
}

/// The line under "Emails About Meetings": what happened since the app started, and what is waiting.
pub fn calendar_emails_status_text(status: &Json, after: &str, mode: &str, signed_in: bool) -> String {
    if after == "leave" || !signed_in {
        return String::new();
    }
    if !is_truthy(status) {
        return t!("Starts with the next sync.");
    }
    let mut parts = vec![
        if mode == "dry-run" {
            tn!(
                "Dry run: {count} email would be moved to {destination}.",
                "Dry run: {count} emails would be moved to {destination}.",
                status.n("wouldMove"),
                destination = field(status, "destination")
            )
        } else {
            tn!(
                "Since the app started: {count} email moved to {destination}.",
                "Since the app started: {count} emails moved to {destination}.",
                status.n("moved"),
                destination = field(status, "destination")
            )
        },
        t!(
            "In your Inbox: {waiting} waiting for your answer or for Proton, {left} left for you (reasons in bridge.log).",
            waiting = field(status, "waiting"),
            left = field(status, "left")
        ),
    ];
    if status.truthy("problem") {
        parts.push(t!("Problem: {problem}", problem = text(&status["problem"])));
    }
    parts.join(" ")
}

pub fn render_app_language(bridge_state: &Json) {
    let elements = els();
    let languages = bridge_state.list("appLanguages");
    let key = json!([languages, bridge_state["language"], bridge_state["appLanguage"]]).to_string();
    let select = &elements.setting_language;
    if APP_LANGUAGES_KEY.with_borrow(|shown| *shown != key) {
        APP_LANGUAGES_KEY.set(key);
        fill(select, app_language_choices(bridge_state));
    }
    if !has_focus(select) {
        select.set_value(&or_text(&bridge_state["appLanguage"], "system"));
    }
}

/// The choices for the window's language: the system's first (named, while it is the one in use).
pub fn app_language_choices(bridge_state: &Json) -> Vec<(String, String)> {
    let languages = bridge_state.list("appLanguages");
    let system_name = languages.iter().find(|entry| entry.get("code") == bridge_state.get("language")).filter(|entry| entry.truthy("name")).map(|entry| text(&entry["name"]));
    let system = match system_name.filter(|_| bridge_state.s("appLanguage") == "system") {
        Some(name) => t!("Same as macOS ({language})", language = name),
        None => t!("Same as macOS"),
    };
    std::iter::once(("system".to_string(), system)).chain(languages.iter().map(language_option)).collect()
}

/// What the Info card says about updates.
pub fn update_text(update: &Json) -> String {
    let status = or_text(&update["status"], "unsupported");
    let version = or_text(&update["version"], "");
    let idle = || {
        if update.truthy("automatic") {
            t!("Checked automatically a minute after start and then daily; new versions come from GitHub Releases.")
        } else {
            t!("Automatic checks are off (Settings → General); the button checks now.")
        }
    };
    match status.as_str() {
        "unsupported" => t!("Updates are checked in the installed app only."),
        "checking" => t!("Checking for updates…"),
        "up-to-date" => t!("You have the newest version."),
        "downloading" => t!("Downloading {version}… {percent}%", version = version, percent = if update["percent"].is_null() { "0".into() } else { text(&update["percent"]) }),
        "downloaded" => t!("Version {version} is downloaded. Restart to Update installs it now; otherwise it is installed when the app quits.", version = version),
        "error" => t!("The check failed: {error}", error = or_text(&update["error"], "")),
        _ => idle(),
    }
}

/// 1.0.2: the Info card's update line and buttons, from the updater's state.
pub fn render_update(update: &Json) {
    let elements = els();
    if is_truthy(update) && matches!(update.s("status"), "downloading" | "downloaded") {
        crate::pro::update_available(); // 1.0.6: Herbert tells it once per run
    }
    let status = or_text(&update["status"], "unsupported");
    elements.update_status.text(&update_text(update));
    elements.update_status.class("setting-error", status == "error");
    elements.check_for_updates.disable(matches!(status.as_str(), "unsupported" | "checking" | "downloading" | "downloaded"));
    elements.check_for_updates.set_title(&if status == "unsupported" { t!("Updates are checked in the installed app only.") } else { String::new() });
    elements.install_update.hide(status != "downloaded");
}

/// The switch asks for the donors' password; only the right one turns the Pro Version on. Off needs none.
fn show_pro_unlock() {
    let elements = els();
    elements.pro_unlock.hide(false);
    elements.pro_unlock_error.hide(true);
    elements.pro_password.set_value("");
    after(50, move || {
        let _ = elements.pro_password.focus();
    });
}

fn hide_pro_unlock() {
    let elements = els();
    elements.pro_unlock.hide(true);
    elements.pro_unlock_error.hide(true);
    elements.pro_password.set_value("");
}

/// A listener that asks the app: what the app refuses is said in the side panel.
fn listen<F: Future<Output = Result<(), String>> + 'static>(target: &impl AsRef<EventTarget>, kind: &str, work: impl Fn() -> F + 'static) {
    on(target, kind, move |_| {
        let work = work();
        run(async move {
            if let Err(error) = work.await {
                set_dashboard_error(&error);
            }
        });
    });
}

/// The app saves a setting, and the window shows what it answers with.
async fn save(patch: Json) -> Result<(), String> {
    call!("updateConfig", patch).await?;
    render_state().await
}

/// The same for a setting of the selected account.
async fn save_for_account(patch: Json) -> Result<(), String> {
    call!("updateConfig", patch, state::selected_account_id()).await?;
    render_state().await
}

/// A row of tabs: a click chooses one, the arrow keys go to the next (as in any group of choices).
fn listen_to_tabs(tabs: &web_sys::HtmlElement, choose: impl Fn(String) + Clone + 'static) {
    let chosen = choose.clone();
    on(tabs, "click", move |event| {
        if let Some(value) = target(&event).and_then(|clicked| clicked.up("[data-value]")).and_then(|tab| tab.data("value")) {
            chosen(value);
        }
    });
    let row = tabs.clone();
    on(tabs, "keydown", move |event| {
        let Some(key) = event.dyn_ref::<web_sys::KeyboardEvent>().map(web_sys::KeyboardEvent::key) else { return };
        let step = match key.as_str() {
            "ArrowRight" | "ArrowDown" => 1,
            "ArrowLeft" | "ArrowUp" => -1,
            _ => return,
        };
        event.prevent_default();
        let all = all_in(&row, "[data-value]");
        let Some(at) = all.iter().position(|tab| tab.get_attribute("aria-checked").as_deref() == Some("true")) else { return };
        let next = &all[(at as i32 + step).rem_euclid(all.len() as i32) as usize];
        if let Some(value) = next.data("value") {
            let _ = next.focus();
            choose(value);
        }
    });
}

/// The Appearance the user picked: shown at once, then saved.
fn choose_theme(theme: String) {
    if theme == theme_preference() {
        return;
    }
    apply_theme(&theme);
    show_theme_choice(&theme);
    run(async move {
        if let Err(error) = call!("updateConfig", json!({ "theme": theme })).await {
            set_dashboard_error(&error);
        }
    });
}

/// The settings above the updates (in renderer.js: from "open at login" to the folder for emails about meetings).
pub fn listen_to_settings() {
    let elements = els();

    listen(&elements.open_at_login, "change", || async {
        call!("setOpenAtLogin", els().open_at_login.checked()).await?;
        render_state().await
    });

    listen(&elements.setting_poll_interval, "change", || save(json!({ "pollIntervalMs": number_of(&els().setting_poll_interval.value()) })));

    listen(&elements.setting_lookback, "change", || save(json!({ "eventLookbackDays": number_of(&els().setting_lookback.value()) })));

    // Appearance: a click on a tab, or an arrow key while one of them has the keyboard.
    listen_to_tabs(&elements.setting_theme, choose_theme);
    // (the app tells the page when Herbert's other card is to take its place: pro.rs, `changed`)
    listen(&elements.setting_herbert_glass, "change", || save(json!({ "interface": if els().setting_herbert_glass.checked() { "automatic" } else { "simple" } })));

    listen(&elements.setting_lookahead, "change", || save(json!({ "eventLookaheadDays": number_of(&els().setting_lookahead.value()) })));

    on(&elements.setting_language, "change", |_| {
        run(async {
            let elements = els();
            if let Err(error) = save(json!({ "appLanguage": elements.setting_language.value() })).await {
                set_dashboard_error(&error);
                elements.setting_language.set_value(&or_text(&state::bridge_state()["appLanguage"], "system"));
            }
        });
    });

    on(&elements.setting_invitation_language, "change", |_| {
        run(async {
            let elements = els();
            let language = elements.setting_invitation_language.value();
            if let Err(error) = save_for_account(json!({ "invitationEmailLanguage": language })).await {
                set_dashboard_error(&error);
                elements.setting_invitation_language.set_value(&or_text(&state::bridge_state()["invitationEmailLanguage"], "proton"));
            }
        });
    });

    listen(&elements.setting_send_emails, "change", || async {
        let elements = els();
        let mode = if elements.setting_send_emails.checked() { "live" } else { "dry-run" };
        if mode == "live" && !confirm(&t!("Live mode: answers from Calendar.app are emailed to the real organizers. Switch to live?")) {
            elements.setting_send_emails.set_checked(false);
            return Ok(());
        }
        save(json!({ "invitationEmailMode": mode })).await
    });

    listen(&elements.setting_new_calendar_address, "change", || save_for_account(json!({ "newCalendarAddress": els().setting_new_calendar_address.value() })));

    listen(&elements.setting_calendar_emails, "change", || save_for_account(json!({ "calendarEmailsAfter": els().setting_calendar_emails.value() })));

    on(&elements.setting_calendar_emails_folder, "change", |_| {
        run(async {
            let elements = els();
            let folder = &elements.setting_calendar_emails_folder;
            let name = trim(&folder.value()).to_string();
            let saved: Result<(), String> = async {
                call!("updateConfig", json!({ "calendarEmailsFolder": name }), state::selected_account_id()).await?;
                folder.set_custom_validity("");
                render_state().await
            }
            .await;
            if let Err(message) = saved {
                // e.g. "Inbox" or a name with "/": say why and keep the saved name.
                folder.set_custom_validity(&message);
                folder.report_validity();
                folder.set_value(&or_text(&state::bridge_state()["calendarEmailsFolder"], "Calendar"));
            }
        });
    });

    on(&elements.setting_calendar_emails_folder, "input", |_| els().setting_calendar_emails_folder.set_custom_validity(""));

    on(&elements.setting_calendar_emails_folder, "keydown", |event| {
        if crate::dom::js_get(&event, "key").as_string().as_deref() == Some("Enter") {
            let _ = els().setting_calendar_emails_folder.blur(); // saves (change event)
        }
    });
}

/// The Info card's buttons for updates.
pub fn listen_to_updates() {
    let elements = els();

    on(&elements.check_for_updates, "click", |_| {
        run(async {
            els().check_for_updates.disable(true);
            match call!("checkForUpdates").await {
                Ok(update) => render_update(&update),
                Err(error) => set_dashboard_error(&error),
            }
            let _ = render_state().await;
        });
    });

    listen(&elements.install_update, "click", || async { call!("installUpdate").await.map(|_| ()) });
}

/// The Pro Version's switch, the switches below it, the logs, the changelog and the developer options.
pub fn listen_to_the_rest() {
    let elements = els();

    listen(&elements.setting_pro, "change", || async {
        let elements = els();
        if elements.setting_pro.checked() {
            elements.setting_pro.set_checked(false); // on only once the password was right
            show_pro_unlock();
            return Ok(());
        }
        hide_pro_unlock();
        save(json!({ "proUnlocked": false })).await
    });
    on(&elements.pro_unlock, "submit", |event| {
        event.prevent_default();
        run(async {
            let elements = els();
            let password = elements.pro_password.value();
            elements.pro_password.set_value("");
            let unlocked: Result<(), String> = async {
                if !is_truthy(&call!("unlockPro", password).await?) {
                    elements.pro_unlock_error.hide(false);
                    let _ = elements.pro_password.focus();
                    return Ok(());
                }
                hide_pro_unlock();
                render_state().await?;
                crate::pro::pro_unlocked();
                Ok(())
            }
            .await;
            if let Err(error) = unlocked {
                set_dashboard_error(&error);
            }
        });
    });
    on(&elements.pro_unlock_cancel, "click", |_| hide_pro_unlock());

    listen(&elements.setting_auto_update, "change", || save(json!({ "autoUpdate": els().setting_auto_update.checked() })));

    listen(&elements.setting_notifications, "change", || save(json!({ "notifications": els().setting_notifications.checked() })));

    listen(&elements.setting_notification_titles, "change", || save(json!({ "notificationTitles": els().setting_notification_titles.checked() })));

    listen(&elements.setting_detailed_logging, "change", || async {
        let elements = els();
        let select = &elements.setting_detailed_logging;
        call!("updateConfig", json!({ "detailedLogging": select.value() })).await?;
        let _ = select.blur();
        render_state().await
    });

    listen(&elements.delete_logs, "click", || async {
        call!("deleteLogs").await?;
        els().delete_logs.text(&t!("Deleted"));
        after(1500, || els().delete_logs.text(&t!("Delete the Logs")));
        Ok(())
    });

    on(&elements.open_changelog, "click", |_| {
        run(async {
            let elements = els();
            match call!("getChangelog").await {
                Ok(changelog) => {
                    // The dialog has its own title: the file's "# Changelog" heading is left out.
                    let changelog = or_text(&changelog, "");
                    let text = without_title(&changelog);
                    elements.changelog_body.html(&if trim(text).is_empty() { "<p>The changelog is not part of this build.</p>".to_string() } else { render_markdown(text) });
                }
                Err(error) => elements.changelog_body.html(&format!("<p>{}</p>", escape_html(&error))),
            }
            let _ = elements.changelog_dialog.show_modal();
            elements.changelog_body.set_scroll_top(0);
        });
    });

    on(&elements.close_changelog, "click", |_| els().changelog_dialog.close());

    // A click on the dimmed backdrop (outside the dialog's box) closes it too; Escape does natively.
    on(&elements.changelog_dialog, "click", |event| {
        let elements = els();
        let dialog = &elements.changelog_dialog;
        let dialog_value: &JsValue = dialog;
        if event.target().is_some_and(|target| {
            let target: &JsValue = &target;
            target == dialog_value
        }) {
            dialog.close();
        }
    });

    listen(&elements.setting_developer_mode, "change", || save(json!({ "developerMode": els().setting_developer_mode.checked() })));
}

/// Every text of the label tables here (the test of the catalogs reads them).
#[cfg(test)]
pub fn labels() -> Vec<&'static str> {
    EMAIL_MODE_HINTS.iter().chain(EMAIL_MODE_WARNINGS).map(|(_, label)| *label).chain([DETAILED_LOGGING_HINT]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_update_line_follows_the_updater() {
        assert_eq!(update_text(&Json::Null), "Updates are checked in the installed app only.");
        assert_eq!(update_text(&json!({"status": "idle", "automatic": true})), "Checked automatically a minute after start and then daily; new versions come from GitHub Releases.");
        assert_eq!(update_text(&json!({"status": "idle", "automatic": false})), "Automatic checks are off (Settings → General); the button checks now.");
        assert_eq!(update_text(&json!({"status": "odd", "automatic": false})), "Automatic checks are off (Settings → General); the button checks now.");
        assert_eq!(update_text(&json!({"status": "downloading", "version": "1.2.3", "percent": 40})), "Downloading 1.2.3… 40%");
        assert_eq!(update_text(&json!({"status": "downloading", "version": null, "percent": null})), "Downloading … 0%");
        assert_eq!(update_text(&json!({"status": "error", "error": "no network"})), "The check failed: no network");
        assert_eq!(update_text(&json!({"status": "error", "error": null})), "The check failed: ");
    }

    #[test]
    fn proton_calendars_language_is_named() {
        let languages = [json!({"code": "de_DE", "name": "Deutsch"}), json!({"code": "pt_BR", "name": "Português"})];
        assert_eq!(proton_language_name(&languages, &json!("de_DE")), Some("Deutsch".into()));
        assert_eq!(proton_language_name(&languages, &json!("de")), Some("Deutsch".into()));
        assert_eq!(proton_language_name(&languages, &json!("pt-PT")), Some("Português".into()));
        assert_eq!(proton_language_name(&languages, &json!("xx")), Some("xx".into()));
        assert_eq!(proton_language_name(&languages, &Json::Null), None);
    }

    #[test]
    fn durations_are_minutes_or_seconds() {
        assert_eq!(minutes(60_000.0), "1 min");
        assert_eq!(minutes(300_000.0), "5 min");
        assert_eq!(minutes(30_000.0), "30 s");
        assert_eq!(minutes(0.0), "0 s");
        assert_eq!(minutes(90_000.0), "2 min");
    }

    #[test]
    fn nothing_is_said_about_emails_that_stay() {
        assert_eq!(calendar_emails_status_text(&Json::Null, "leave", "live", true), "");
        assert_eq!(calendar_emails_status_text(&Json::Null, "trash", "live", false), "");
        assert_eq!(calendar_emails_status_text(&Json::Null, "trash", "live", true), "Starts with the next sync.");
    }
}
