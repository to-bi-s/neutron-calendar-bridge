//! Accounts (0.36): an account's name, pill and dot, and the places that list every account: the side panel's tabs
//! and footer, the chips on the Setup page and the Emails card, Settings → Accounts.
//!
//! Upstream: src/renderer/renderer.js (accountName; healthLabel to setStatusPills; Accounts).

use std::cell::RefCell;

use serde_json::Value as Json;
use web_sys::HtmlElement;

use super::{
    calendars::SYNC_ICON,
    elements::els,
    nav::mark_active_nav_item,
    state::{accounts_of, selected_account},
    util::{content, field, labelled, or_text, slice, text},
};
use crate::{
    dom::{Short, escape_html},
    json::{Read, is_truthy},
    t,
};

pub fn account_name(account: Option<&Json>) -> String {
    account.and_then(|account| [&account["accountLabel"], &account["username"]].into_iter().find(|name| is_truthy(name))).map_or_else(|| t!("Proton Account"), text)
}

pub const HEALTH_LABELS: &[(&str, &str)] = &[("healthy", "Healthy"), ("syncing", "Syncing"), ("connecting", "Connecting"), ("error", "Error"), ("disconnected", "Disconnected")];

fn health_label(health: &str) -> String {
    labelled(HEALTH_LABELS, health)
}

/// 0.46: signed in, its first pass of this run not through yet, nothing wrong either: shown in blue.
pub fn starting_up(account: &Json) -> bool {
    account.truthy("signedIn") && account.get("verifiedThisRun") == Some(&Json::Bool(false)) && matches!(account.s("health"), "syncing" | "connecting")
}

/// A status pill: the class it gets ("status-…") and what it says.
#[derive(Debug, PartialEq)]
pub struct Pill {
    pub kind: String,
    pub label: String,
}

/// 0.45: an account not signed in yet that is connecting is signing in (perhaps waiting for a CAPTCHA or a code):
/// shown in light blue as "Signing In", not in the warning colour, until it is in or refused.
pub fn pill_of(account: &Json) -> Pill {
    let health = field(account, "health");
    if is_truthy(account) && !account.truthy("signedIn") && account.s("health") == "connecting" {
        Pill { kind: "signing-in".into(), label: t!("Signing In") }
    } else if starting_up(account) {
        Pill { kind: "signing-in".into(), label: health_label(&health) } // 0.46: the first pass after starting, in blue
    } else {
        Pill { label: health_label(&health), kind: health }
    }
}

/// The sign-in page's status card (the account being signed in).
pub fn set_status_pills(account: &Json) {
    let elements = els();
    let pill = pill_of(account);
    // (a state without a health has no label: the pill says nothing then)
    elements.status_pill.text(if account["health"].is_null() { "" } else { &pill.label });
    elements.status_pill.set_class_name(&format!("status-pill status-{}", pill.kind));
    elements.status_message.text(&content(&account["message"]));
}

// ─── Accounts (0.36) ─────────────────────────────────────────────────────────

/// An account's dot: red (no connection, a calendar failing), yellow (a refusal), the sync symbol, green; grey when
/// signed out.
pub fn account_dot_status(account: &Json) -> &'static str {
    if !account.truthy("signedIn") {
        return if account.s("health") == "connecting" { "syncing-initial" } else { "off" }; // 0.46: signing in: blue
    }
    let calendars: Vec<&Json> = account.list("calendars").iter().filter(|calendar| calendar["syncEnabled"] != false && !calendar.truthy("removed")).collect();
    if account.s("health") == "error" || calendars.iter().any(|calendar| calendar.s("status") == "error") {
        return "error";
    }
    let warning = calendars.iter().any(|calendar| calendar.s("status") == "warning");
    if account.s("health") == "syncing" || calendars.iter().any(|calendar| calendar.s("syncState") == "syncing") {
        return if warning {
            "syncing-warning"
        } else if starting_up(account) {
            "syncing-initial"
        } else {
            "syncing"
        };
    }
    if warning {
        return "warning";
    }
    "ok"
}

pub const ACCOUNT_DOT_LABELS: &[(&str, &str)] = &[
    ("ok", "In Sync"),
    ("syncing", "Syncing"),
    ("syncing-warning", "Syncing — Needs Attention"),
    ("syncing-initial", "Connecting"),
    ("warning", "Needs Attention"),
    ("error", "Problem"),
    ("off", "Signed Out"),
];

pub fn account_dot_html(account: &Json) -> String {
    let status = account_dot_status(account);
    let label = escape_html(&labelled(ACCOUNT_DOT_LABELS, status));
    if matches!(status, "syncing" | "syncing-warning" | "syncing-initial") {
        // 0.45.2: yellow while something needs attention (instead of the yellow ring until the sync ends);
        // 0.46: blue while signing in and during the first pass after starting.
        let tone = match status {
            "syncing-warning" => " is-warning",
            "syncing-initial" => " is-initial",
            _ => "",
        };
        return format!(r#"<span class="sync-control sync-spinning account-dot-sync{tone}" aria-label="{label}">{SYNC_ICON}</span>"#);
    }
    let mark = if status == "error" { r#"<span aria-hidden="true">!</span>"# } else { "" };
    format!(r#"<span class="status-dot status-{status} account-dot" role="img" aria-label="{label}">{mark}</span>"#)
}

thread_local! {
    static NAV_TABS_KEY: RefCell<String> = const { RefCell::new(String::new()) };
    static NAV_ACCOUNTS_HTML: RefCell<String> = const { RefCell::new(String::new()) };
    static SETTINGS_ACCOUNTS_HTML: RefCell<String> = const { RefCell::new(String::new()) };
}

/// What the tabs are built from: they are built again only when it changes.
fn nav_tabs_key(accounts: &[Json]) -> String {
    Json::from(accounts.iter().map(|account| Json::from(vec![account["accountId"].clone(), Json::from(account_name(Some(account)))])).collect::<Vec<_>>()).to_string()
}

/// A Calendars row's icon (2.0.0): a calendar page, and where there are several accounts the account's number in a
/// rounded square on its corner, cut out of the square and set off from the page by a gap (`number` 0: the page
/// alone, a little larger). The same markup as the old window's `calendarIcon` (renderer.js).
pub fn calendar_icon(number: usize) -> String {
    if number == 0 {
        return r##"<svg class="nav-icon nav-icon-calendar" viewBox="0 0 24 24" aria-hidden="true"><rect x="3.73" y="5.53" width="16.54" height="15.34" rx="2.75"/><path d="M3.36 9.72H20.64M7.92 2.28V6.6M16.08 2.28V6.6"/></svg>"##.to_string();
    }
    let (size, y) = if number < 10 { ("10", "21.3") } else { ("7.8", "20.5") };
    format!(
        r##"<svg class="nav-icon nav-icon-calendar" viewBox="0 0 24 24" aria-hidden="true"><mask id="nav-calendar-page-{number}" maskUnits="userSpaceOnUse" x="0" y="0" width="26" height="26"><rect width="26" height="26" fill="#fff" stroke="none"/><rect x="10.6" y="10.8" width="13.8" height="13.8" rx="4.2" fill="#000" stroke="none"/></mask><mask id="nav-calendar-number-{number}" maskUnits="userSpaceOnUse" x="0" y="0" width="26" height="26"><rect width="26" height="26" fill="#fff" stroke="none"/><text x="17.5" y="{y}" font-size="{size}" font-weight="700" text-anchor="middle" fill="#000" stroke="none">{number}</text></mask><g mask="url(#nav-calendar-page-{number})"><rect x="3.25" y="5.25" width="13.5" height="12.5" rx="2.15"/><path d="M2.8 8.6H17.2M6.6 2.4V6M13.4 2.4V6"/></g><rect class="solid" x="12.1" y="12.3" width="10.8" height="10.8" rx="3" mask="url(#nav-calendar-number-{number})"/></svg>"##
    )
}

pub fn nav_tabs_html(accounts: &[Json]) -> String {
    let nobody = [Json::Null];
    let tabs = if accounts.is_empty() { &nobody[..] } else { accounts };
    tabs.iter()
        .enumerate()
        .map(|(index, account)| {
            let calendars = escape_html(&t!("Calendars"));
            if is_truthy(account) && accounts.len() > 1 {
                let (id, name, icon) = (escape_html(&field(account, "accountId")), escape_html(&account_name(Some(account))), calendar_icon(index + 1));
                format!(r#"<button class="nav-item nav-item-account" data-page="calendars" data-account="{id}">{icon}<span class="nav-item-text"><span>{calendars}</span><span class="nav-item-sub">{name}</span></span></button>"#)
            } else {
                let (for_account, icon) = (if is_truthy(account) { format!(r#" data-account="{}""#, escape_html(&field(account, "accountId"))) } else { String::new() }, calendar_icon(0));
                format!(r#"<button class="nav-item" data-page="calendars"{for_account}>{icon}<span>{calendars}</span></button>"#)
            }
        })
        .collect()
}

/// The side panel: one Calendars tab per account (the address under it while there are several).
pub fn render_nav_tabs(app: &Json) {
    let accounts = accounts_of(app);
    let key = nav_tabs_key(accounts);
    if NAV_TABS_KEY.with_borrow(|shown| *shown != key) {
        NAV_TABS_KEY.set(key);
        els().nav_calendar_tabs.html(&nav_tabs_html(accounts));
    }
    mark_active_nav_item();
}

pub fn nav_accounts_html(accounts: &[Json]) -> String {
    accounts
        .iter()
        .map(|account| {
            let id = escape_html(&field(account, "accountId"));
            let message = escape_html(&or_text(&account["message"], ""));
            let dot = account_dot_html(account);
            let name = escape_html(&account_name(Some(account)));
            format!(
                r#"
            <li class="nav-account-row" data-account="{id}" title="{message}">
                <span class="nav-account-dot">{dot}</span>
                <span class="nav-account-text">
                    <span class="nav-username">{name}</span>
                    <span class="nav-meta">{message}</span>
                </span>
            </li>"#
            )
        })
        .collect()
}

/// The side panel's footer: every account with its dot and its status line.
pub fn render_nav_accounts(app: &Json) {
    let html = nav_accounts_html(accounts_of(app));
    if NAV_ACCOUNTS_HTML.with_borrow(|shown| *shown != html) {
        els().nav_account_list.html(&html);
        NAV_ACCOUNTS_HTML.set(html);
    }
}

pub fn account_switcher_html(accounts: &[Json], selected: Option<&Json>) -> String {
    accounts
        .iter()
        .map(|account| {
            let active = if selected.is_some_and(|selected| account.get("accountId") == selected.get("accountId")) { " is-active" } else { "" };
            let id = escape_html(&field(account, "accountId"));
            let dot = account_dot_html(account);
            let name = escape_html(&account_name(Some(account)));
            format!(r#"<button type="button" class="account-chip{active}" data-select-account="{id}">{dot}<span>{name}</span></button>"#)
        })
        .collect()
}

/// Setup page and Emails card: which account they show, while there are several.
pub fn render_account_switcher(container: &HtmlElement, app: &Json) {
    let accounts = accounts_of(app);
    container.hide(accounts.len() < 2);
    if accounts.len() < 2 {
        container.html("");
        return;
    }
    let html = account_switcher_html(accounts, selected_account(app));
    if container.inner_html() != html {
        container.html(&html);
    }
}

pub fn settings_accounts_html(accounts: &[Json]) -> String {
    accounts
        .iter()
        .enumerate()
        .map(|(index, account)| {
            let id = escape_html(&field(account, "accountId"));
            let dot = account_dot_html(account);
            let name = escape_html(&account_name(Some(account)));
            let tag_title = escape_html(&t!("Tag of this account in bridge.log"));
            let tag = escape_html(&format!("a:{}", slice(&or_text(&account["accountId"], ""), 4)));
            let message = escape_html(&or_text(&account["message"], ""));
            let first = if index == 0 { "disabled" } else { "" };
            let last = if index + 1 == accounts.len() { "disabled" } else { "" };
            let (up, down) = (escape_html(&t!("Move Up")), escape_html(&t!("Move Down")));
            let sign = if account.truthy("signedIn") || account.s("health") == "connecting" {
                format!(r#"<button type="button" class="secondary-button" data-sign-out-account="{id}">{}</button>"#, escape_html(&t!("Sign Out")))
            } else {
                format!(r#"<button type="button" class="secondary-button" data-reauth-account="{id}">{}</button>"#, escape_html(&t!("Sign In")))
            };
            let remove_title = escape_html(&t!("Remove the account from the bridge (nothing changes in Proton)"));
            let remove = escape_html(&t!("Remove"));
            format!(
                r#"
            <li class="account-row" data-account="{id}">
                <span class="account-row-dot">{dot}</span>
                <span class="account-row-text">
                    <span class="account-row-name">{name} <span class="account-tag" title="{tag_title}">{tag}</span></span>
                    <span class="account-row-meta">{message}</span>
                </span>
                <span class="account-row-actions">
                    <button type="button" class="icon-button" data-move-account="up" {first} title="{up}" aria-label="{up}">▲</button>
                    <button type="button" class="icon-button" data-move-account="down" {last} title="{down}" aria-label="{down}">▼</button>
                    {sign}
                    <button type="button" class="secondary-button danger-button" data-remove-account="{id}" title="{remove_title}">{remove}</button>
                </span>
            </li>"#
            )
        })
        .collect()
}

/// Settings → Accounts: the order (▲ ▼), Sign Out per account.
pub fn render_settings_accounts(app: &Json) {
    let html = settings_accounts_html(accounts_of(app));
    if SETTINGS_ACCOUNTS_HTML.with_borrow(|shown| *shown != html) {
        els().settings_account_list.html(&html);
        SETTINGS_ACCOUNTS_HTML.set(html);
    }
}

/// Every text of the label tables here (the test of the catalogs reads them).
#[cfg(test)]
pub fn labels() -> Vec<&'static str> {
    HEALTH_LABELS.iter().chain(ACCOUNT_DOT_LABELS).map(|(_, label)| *label).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_account_is_named_by_its_address() {
        assert_eq!(account_name(Some(&json!({"accountLabel": "ada@example.org", "username": "ada"}))), "ada@example.org");
        assert_eq!(account_name(Some(&json!({"accountLabel": null, "username": "ada"}))), "ada");
        assert_eq!(account_name(Some(&json!({"accountLabel": "", "username": ""}))), "Proton Account");
        assert_eq!(account_name(None), "Proton Account");
    }

    #[test]
    fn the_pill_tells_signing_in_and_starting_up_apart() {
        let pill = |account: Json| pill_of(&account);
        assert_eq!(pill(json!({"signedIn": false, "health": "connecting"})), Pill { kind: "signing-in".into(), label: "Signing In".into() });
        assert_eq!(pill(json!({"signedIn": true, "verifiedThisRun": false, "health": "connecting"})), Pill { kind: "signing-in".into(), label: "Connecting".into() });
        assert_eq!(pill(json!({"signedIn": true, "verifiedThisRun": false, "health": "syncing"})), Pill { kind: "signing-in".into(), label: "Syncing".into() });
        assert_eq!(pill(json!({"signedIn": true, "verifiedThisRun": true, "health": "syncing"})), Pill { kind: "syncing".into(), label: "Syncing".into() });
        assert_eq!(pill(json!({"signedIn": true, "health": "syncing"})), Pill { kind: "syncing".into(), label: "Syncing".into() });
        assert_eq!(pill(json!({"signedIn": true, "verifiedThisRun": false, "health": "error"})), Pill { kind: "error".into(), label: "Error".into() });
        assert_eq!(pill(json!({"signedIn": false, "health": "disconnected"})), Pill { kind: "disconnected".into(), label: "Disconnected".into() });
        assert_eq!(pill(json!({"signedIn": true, "health": "healthy"})), Pill { kind: "healthy".into(), label: "Healthy".into() });
        assert_eq!(pill(json!({"signedIn": true, "health": "odd"})), Pill { kind: "odd".into(), label: "odd".into() });
    }

    #[test]
    fn the_dot_follows_the_account_and_its_synced_calendars() {
        let dot = |account: Json| account_dot_status(&account);
        assert_eq!(dot(json!({"signedIn": false, "health": "connecting"})), "syncing-initial");
        assert_eq!(dot(json!({"signedIn": false, "health": "error"})), "off");
        assert_eq!(dot(json!({"signedIn": true, "health": "error"})), "error");
        assert_eq!(dot(json!({"signedIn": true, "health": "healthy", "calendars": [{"status": "error"}]})), "error");
        // An unticked or removed calendar does not count.
        assert_eq!(dot(json!({"signedIn": true, "health": "healthy", "calendars": [{"status": "error", "syncEnabled": false}, {"status": "warning", "removed": true}]})), "ok");
        assert_eq!(dot(json!({"signedIn": true, "health": "healthy", "calendars": [{"status": "warning"}]})), "warning");
        assert_eq!(dot(json!({"signedIn": true, "health": "syncing", "calendars": [{"status": "warning"}]})), "syncing-warning");
        assert_eq!(dot(json!({"signedIn": true, "health": "healthy", "calendars": [{"status": "ok", "syncState": "syncing"}]})), "syncing");
        assert_eq!(dot(json!({"signedIn": true, "health": "syncing", "verifiedThisRun": false})), "syncing-initial");
        assert_eq!(dot(json!({"signedIn": true, "health": "syncing", "verifiedThisRun": true})), "syncing");
        assert_eq!(dot(json!({"signedIn": true, "health": "healthy"})), "ok");
    }

    #[test]
    fn the_dot_is_a_dot_or_the_sync_symbol() {
        assert_eq!(account_dot_html(&json!({"signedIn": true, "health": "healthy"})), r#"<span class="status-dot status-ok account-dot" role="img" aria-label="In Sync"></span>"#);
        assert_eq!(
            account_dot_html(&json!({"signedIn": true, "health": "error"})),
            r#"<span class="status-dot status-error account-dot" role="img" aria-label="Problem"><span aria-hidden="true">!</span></span>"#
        );
        assert_eq!(
            account_dot_html(&json!({"signedIn": false, "health": "connecting"})),
            format!(r#"<span class="sync-control sync-spinning account-dot-sync is-initial" aria-label="Connecting">{SYNC_ICON}</span>"#)
        );
    }

    #[test]
    fn the_tabs_name_the_accounts_while_there_are_several() {
        let alone = calendar_icon(0);
        assert_eq!(nav_tabs_html(&[]), format!(r#"<button class="nav-item" data-page="calendars">{alone}<span>Calendars</span></button>"#));
        assert_eq!(nav_tabs_html(&[json!({"accountId": "a<1", "username": "ada"})]), format!(r#"<button class="nav-item" data-page="calendars" data-account="a&lt;1">{alone}<span>Calendars</span></button>"#));
        let (first, second) = (calendar_icon(1), calendar_icon(2));
        assert_eq!(
            nav_tabs_html(&[json!({"accountId": "a1", "username": "ada"}), json!({"accountId": "b2", "accountLabel": "bob@example.org"})]),
            format!(
                concat!(
                    r#"<button class="nav-item nav-item-account" data-page="calendars" data-account="a1">{}<span class="nav-item-text"><span>Calendars</span><span class="nav-item-sub">ada</span></span></button>"#,
                    r#"<button class="nav-item nav-item-account" data-page="calendars" data-account="b2">{}<span class="nav-item-text"><span>Calendars</span><span class="nav-item-sub">bob@example.org</span></span></button>"#
                ),
                first, second
            )
        );
        // (the number is in its square and in the names of its two cut-outs; a number of two digits is written smaller)
        assert!(second.contains(r##"url(#nav-calendar-number-2)"##) && second.contains(">2</text>") && !alone.contains("<mask"));
        assert!(calendar_icon(12).contains(r#"font-size="7.8""#));
        assert_eq!(nav_tabs_key(&[json!({"accountId": "a1", "username": "ada"})]), r#"[["a1","ada"]]"#);
    }
}
