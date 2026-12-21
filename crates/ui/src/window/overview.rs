//! The Overview (0.36): one card per account, with what needs saying about it and its invitation emails.
//!
//! Upstream: src/renderer/renderer.js (Overview; describeCalDAVError; the label tables under Invitations).

use std::cell::RefCell;

use serde_json::Value as Json;

use super::{
    accounts::{account_name, pill_of},
    elements::els,
    state::accounts_of,
    util::{Form, content, field, label, labelled, local, log_time, number_or_zero, or_text, relative_time, text},
};
use crate::{
    dom::{Short, escape_html},
    i18n::translate,
    json::{Read, is_truthy},
    t, tn,
};

pub const EMAIL_MODE_LABELS: &[(&str, &str)] = &[("test", "Test"), ("dry-run", "Dry run"), ("live", "Live")];
pub const ANSWER_LABELS: &[(&str, &str)] = &[("ACCEPTED", "Accepted"), ("TENTATIVE", "Maybe"), ("DECLINED", "Declined"), ("NEEDS-ACTION", "No answer yet")];
pub const KIND_LABELS: &[(&str, &str)] = &[("invitation", "Invitation"), ("update", "Update"), ("cancellation", "Cancellation"), ("received", "Answer by email")];
pub const DELIVERY_LABELS: &[(&str, &str)] = &[("proton", "Proton, end-to-end"), ("pgp", "PGP"), ("plain", "normal email")];
pub const OUTCOME_LABELS: &[(&str, &str)] =
    &[("sent", "Sent"), ("blocked", "Blocked"), ("dry-run", "Dry run"), ("failed", "Failed"), ("applied", "Applied"), ("skipped", "Not applied"), ("note", "Note")];

fn sync_detail_text(account: &Json) -> String {
    let stats = &account["syncStats"];
    if !is_truthy(stats) || stats.n("totalEvents") <= 0.0 {
        return String::new();
    }
    let direction = if stats.s("lastDirection") == "push" { t!("Pushed to Proton") } else { t!("Pulled from Proton") };
    let mut parts = vec![direction, tn!("{count} event synced", "{count} events synced", stats.n("syncedEvents"))];
    if stats.n("failedEvents") > 0.0 {
        parts.push(t!("{count} failed to decrypt", count = field(stats, "failedEvents")));
    }
    parts.join(" · ")
}

fn invitation_log_html(account: &Json) -> String {
    let mode = or_text(&account["invitationEmailMode"], "live");
    let allowlist = account.list("invitationEmailAllowlist");
    let mode_text = if mode == "test" { tn!("Test · {count} address allowed", "Test · {count} addresses allowed", allowlist.len()) } else { labelled(EMAIL_MODE_LABELS, &mode) };
    let entries = account.list("recentInvitationEmails");
    let items: String = if entries.is_empty() {
        format!(r#"<li class="email-empty">{}</li>"#, escape_html(&t!("No invitation emails from Calendar.app or guests' emailed answers since the app started.")))
    } else {
        entries
            .iter()
            .take(8)
            .map(|entry| {
                let recipients = entry
                    .list("to")
                    .iter()
                    .map(|recipient| {
                        if recipient.truthy("delivery") {
                            format!("{} ({})", field(recipient, "email"), labelled(DELIVERY_LABELS, &text(&recipient["delivery"])))
                        } else {
                            content(&recipient["email"])
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                let line = if entry.s("kind") == "received" {
                    // A guest's emailed answer to one of your meetings: from them, to you.
                    let answer = match label(ANSWER_LABELS, entry.s("answer")) {
                        Some(answer) => translate(answer, &[]),
                        None if entry.truthy("answer") => text(&entry["answer"]),
                        None => t!("Answer"),
                    };
                    t!("{time} · {answer} by email “{title}” ← {from}", time = log_time(&entry["at"]), answer = answer, title = field(entry, "eventTitle"), from = field(entry, "from"))
                } else {
                    let what = if entry.truthy("kind") && entry.s("kind") != "answer" {
                        labelled(KIND_LABELS, &text(&entry["kind"]))
                    } else {
                        match label(ANSWER_LABELS, entry.s("answer")) {
                            Some(answer) => translate(answer, &[]),
                            None => translate(&[&entry["answer"], &entry["method"]].into_iter().find(|value| is_truthy(value)).map_or_else(|| field(entry, "method"), text), &[]),
                        }
                    };
                    format!("{} · {what} “{}” → {recipients}", log_time(&entry["at"]), field(entry, "eventTitle"))
                };
                let detail = if entry.truthy("detail") { format!("<br>{}", escape_html(&text(&entry["detail"]))) } else { String::new() };
                let outcome = field(entry, "outcome");
                format!(
                    r#"<li><span class="email-outcome outcome-{}">{}</span><span class="email-meta">{}{detail}</span></li>"#,
                    escape_html(&outcome),
                    escape_html(&labelled(OUTCOME_LABELS, &outcome)),
                    escape_html(&line)
                )
            })
            .collect()
    };
    let title = escape_html(&t!("Invitation Emails"));
    let (mode, mode_text) = (escape_html(&mode), escape_html(&mode_text));
    format!(
        r#"
        <div class="account-section">
            <p class="ov-label">{title} <span class="mode-badge mode-{mode}">{mode_text}</span></p>
            <ul class="email-log">{items}</ul>
        </div>"#
    )
}

/// 0.49.3: the app a request came from — Calendar.app, Thunderbird, another app's name — or a neutral word.
pub fn app_name_of(entry: &Json) -> String {
    if entry.truthy("app") { text(&entry["app"]) } else { t!("A calendar app") }
}

pub fn caldav_login_overview_text(trouble: &Json) -> String {
    let time = |at: &Json| local(at, Form::Clock);
    let tries = tn!("once", "{count} times", trouble.n("attempts"));
    let app = app_name_of(trouble);
    if trouble.truthy("savedPasswordUnreadable") {
        t!(
            "{app} sent a password the bridge does not know ({tries} since {since}). macOS did not let the app read its saved login (Keychain), which holds the password {app} was given. Quit and reopen the app and choose \"Always Allow\" when macOS asks; {app} then signs in again by itself.",
            app = app,
            tries = tries,
            since = time(&trouble["since"])
        )
    } else {
        t!("{app} sent a wrong password for the bridge {tries} since {since}. The Setup page shows the password to enter.", app = app, tries = tries, since = time(&trouble["since"]))
    }
}

fn alert_html(label: &str, message: &str, extra: &str) -> String {
    let (label, message) = (escape_html(label), escape_html(message));
    format!(
        r#"
        <div class="account-alert">
            <p class="ov-label">{label}</p>
            <p class="ov-message">{message}</p>
            {extra}
        </div>"#
    )
}

/// What a failed Calendar.app request was doing, as a whole phrase per method and target (so each language can
/// inflect it).
pub const CALDAV_PHRASES: &[(&str, &str)] = &[
    ("PUT:event", "Saving an event"),
    ("PUT:calendar", "Saving the calendar"),
    ("DELETE:event", "Deleting an event"),
    ("DELETE:calendar", "Deleting the calendar"),
    ("READ:event", "Reading an event"),
    ("READ:calendar", "Reading the calendar"),
];
const READ_METHODS: [&str; 3] = ["PROPFIND", "REPORT", "GET"];

pub fn describe_caldav_error(entry: &Json, calendars: &[Json]) -> String {
    // Paths look like /calendars/<user>/<calendar-slug>/<event>.ics
    let parts: Vec<&str> = entry.s("path").split('/').collect();
    let part = |index: usize| parts.get(index).copied().filter(|part| !part.is_empty());
    let (root, slug, resource) = (part(1), part(3), part(4));
    let calendar = slug.filter(|_| root == Some("calendars")).and_then(|slug| calendars.iter().find(|candidate| candidate["slug"].as_str() == Some(slug)));
    let target = if resource.is_some() { "event" } else { "calendar" };
    let method = if READ_METHODS.contains(&entry.s("method")) { "READ".to_string() } else { field(entry, "method") };
    let what = match label(CALDAV_PHRASES, &format!("{method}:{target}")) {
        Some(phrase) => translate(phrase, &[]),
        None => format!("{} {}", field(entry, "method"), if resource.is_some() { t!("an event") } else { t!("the calendar") }),
    };
    let place = match (calendar, slug) {
        (Some(calendar), _) => format!(" {}", t!("in “{name}”", name = field(calendar, "displayName"))),
        (None, Some(slug)) => format!(" {}", t!("in “{name}”", name = slug)),
        (None, None) => String::new(),
    };
    // ("where" is a word of Rust's, so `t!` cannot take it as a name.)
    translate(
        "{time} · {what}{where} failed ({status}): {message}",
        &[("time", log_time(&entry["at"])), ("what", what), ("where", place), ("status", field(entry, "status")), ("message", field(entry, "message"))],
    )
}

pub fn account_card_html(account: &Json, several: bool) -> String {
    let id = escape_html(&field(account, "accountId"));
    let errors = account.list("recentCalDAVErrors");
    let pending = number_or_zero(&account["pendingChanges"]);
    let detail = sync_detail_text(account);
    let mut sections = Vec::new();
    if account.truthy("localCopyNote") {
        sections.push(alert_html(&t!("Local Copy"), &text(&account["localCopyNote"]), ""));
    }
    if account.truthy("caldavLogin") {
        sections.push(alert_html(
            &t!("{app} Cannot Sign In", app = app_name_of(&account["caldavLogin"])),
            &caldav_login_overview_text(&account["caldavLogin"]),
            &format!(r#"<div class="button-row"><button type="button" class="secondary-button" data-go-to="setup" data-go-to-account="{id}">{}</button></div>"#, escape_html(&t!("Open Setup"))),
        ));
    }
    if pending != 0.0 {
        sections.push(alert_html(
            &t!("Changes Waiting for Proton"),
            &tn!("{count} change waits to be sent to Proton.", "{count} changes wait to be sent to Proton.", pending),
            &format!(
                r#"<p class="ov-hint">{}</p>"#,
                escape_html(&t!("Made in Calendar.app while Proton could not be reached. They are sent, in order, as soon as it answers again; a change Proton then refuses is undone here and reported."))
            ),
        ));
    }
    let waiting_emails = number_or_zero(&account["waitingEmails"]);
    if waiting_emails != 0.0 {
        sections.push(alert_html(
            &t!("Emails Waiting for Proton"),
            &tn!("{count} email to your guests waits for Proton.", "{count} emails to your guests wait for Proton.", waiting_emails),
            &format!(
                r#"<p class="ov-hint">{}</p>"#,
                escape_html(&t!("Proton asked to slow down while a change was being emailed. The change is saved; the email goes out as soon as the pause is over."))
            ),
        ));
    }
    if let Some(error) = errors.first() {
        let earlier = if errors.len() > 1 { format!(" (+{} earlier)", errors.len() - 1) } else { String::new() };
        sections.push(alert_html(
            &t!("Last Failed Request from {app}", app = app_name_of(error)),
            &(describe_caldav_error(error, account.list("calendars")) + &earlier),
            &format!(r#"<p class="ov-hint">{}</p>"#, escape_html(&t!("Full history: ~/Library/Logs/neutron-calendar-bridge/bridge.log"))),
        ));
    }
    if account.truthy("signedIn") && account.truthy("invitationsSupported") {
        sections.push(invitation_log_html(account));
    }
    let sign_in_again = if !account.truthy("signedIn") && account.s("health") != "connecting" {
        format!(r#"<div class="button-row"><button type="button" class="primary-button" data-reauth-account="{id}">{}</button></div>"#, escape_html(&t!("Sign In Again")))
    } else {
        String::new()
    };
    let is_error = if account.s("health") == "error" { " is-error" } else { "" };
    let kicker = escape_html(&if several { t!("Account") } else { t!("Status") });
    let name = escape_html(&account_name(Some(account)));
    let pill = pill_of(account);
    let (pill_kind, pill_label) = (escape_html(&pill.kind), escape_html(&pill.label));
    let message = escape_html(&or_text(&account["message"], ""));
    let last_sync = escape_html(&t!("Last Sync"));
    let last_synced = escape_html(&relative_time(&account["lastSuccessfulSyncAt"], false));
    let detail = if detail.is_empty() { String::new() } else { format!("<dt>{}</dt><dd>{}</dd>", escape_html(&t!("Last Sync Detail")), escape_html(&detail)) };
    let sections = sections.concat();
    format!(
        r#"
        <article class="ov-card ov-card-wide account-card{is_error}" data-account="{id}">
            <header class="account-card-header">
                <div class="account-card-title">
                    <p class="ov-label">{kicker}</p>
                    <h3 class="account-card-name">{name}</h3>
                </div>
                <span class="status-pill status-{pill_kind}">{pill_label}</span>
            </header>
            <p class="ov-message">{message}</p>
            <dl class="account-card-meta">
                <dt>{last_sync}</dt><dd>{last_synced}</dd>
                {detail}
            </dl>
            {sign_in_again}
            {sections}
        </article>"#
    )
}

thread_local! {
    static OVERVIEW_HTML: RefCell<String> = const { RefCell::new(String::new()) };
}

pub fn render_overview(app: &Json) {
    let accounts = accounts_of(app);
    let html: String = accounts.iter().map(|account| account_card_html(account, accounts.len() > 1)).collect();
    if OVERVIEW_HTML.with_borrow(|shown| *shown != html) {
        els().overview_accounts.html(&html);
        OVERVIEW_HTML.set(html);
    }
}

/// Every text of the label tables here (the test of the catalogs reads them).
#[cfg(test)]
pub fn labels() -> Vec<&'static str> {
    [EMAIL_MODE_LABELS, ANSWER_LABELS, KIND_LABELS, DELIVERY_LABELS, OUTCOME_LABELS, CALDAV_PHRASES].into_iter().flatten().map(|(_, label)| *label).collect()
}
