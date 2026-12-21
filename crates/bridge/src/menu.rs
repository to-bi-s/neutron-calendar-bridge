//! The menu-bar menu: the connection to Proton, then each account with Refresh Now and Web Calendar, then Setup, Settings,
//! Info and Quit. Only what it says; the app turns it into a native menu.
//!
//! Upstream: src/main/tray-menu.ts.

use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::{bridge::Health, schedule::AccountDot, t};

/// The connection line: green when an account reaches Proton, blue while nothing is known yet, yellow when Proton asked to
/// slow down, red without a connection or a signed-in account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MenuStatus {
    // (the best one counts)
    Connected,
    Connecting,
    Warning,
    Error,
}

impl MenuStatus {
    fn name(self) -> &'static str {
        match self {
            MenuStatus::Connected => "connected",
            MenuStatus::Connecting => "connecting",
            MenuStatus::Warning => "warning",
            MenuStatus::Error => "error",
        }
    }
}

/// What an account is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    Connecting,
    Verification,
    /// Signed in, its first pass of this run not through yet.
    FirstSync,
    Ready,
    Offline,
    Limited,
    SignedOut,
    Error,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub health: Health,
    pub message: String,
    pub signed_in: bool,
    pub username: Option<String>,
    pub calendars: AccountDot,
    pub phase: Phase,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuState {
    pub accounts: Vec<AccountState>,
    /// The account being signed in.
    pub signing_in: Option<AccountState>,
    pub update: Option<Update>,
}

/// A newer version on its way, or ready.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Update {
    pub status: String,
    pub version: Option<String>,
}

/// `null` is a separator. `action` as the window's and the app's code knows it: { open, account }, { sync }, { web }, "quit" …
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum MenuItem {
    Separator,
    Item {
        label: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        accelerator: Option<&'static str>,
        action: Json,
        #[serde(skip_serializing_if = "Option::is_none")]
        enabled: Option<bool>,
    },
}

const WEB_CALENDAR: &str = "https://calendar.proton.me";

/// Proton Calendar in the browser; with an address, Proton opens it in the session of that account (or asks which).
pub fn web_calendar_url(address: Option<&str>) -> String {
    let address = address.filter(|address| address.split('@').count() == 2 && !address.contains(char::is_whitespace) && !address.starts_with('@') && !address.ends_with('@'));
    address.map_or_else(|| WEB_CALENDAR.into(), |address| format!("https://account.proton.me/calendar?email={}", url::form_urlencoded::byte_serialize(address.to_lowercase().as_bytes()).collect::<String>()))
}

fn status_of(state: Option<&AccountState>) -> (MenuStatus, String) {
    let Some(state) = state else { return (MenuStatus::Connecting, t!("Connecting…")) };
    match state.phase {
        Phase::FirstSync | Phase::Ready | Phase::Error if state.signed_in => (MenuStatus::Connected, t!("Connected")),
        Phase::Connecting | Phase::Verification | Phase::FirstSync => (MenuStatus::Connecting, t!("Connecting…")),
        Phase::Limited => (MenuStatus::Warning, t!("Connection Limited")),
        Phase::Offline => (MenuStatus::Error, t!("No Connection")),
        Phase::SignedOut => (MenuStatus::Error, t!("Signed out")),
        Phase::Ready | Phase::Error => (MenuStatus::Error, t!("Not Connected")),
    }
}

/// Over all accounts: the best of them. `None`: the bridge is still starting.
pub fn overall_status(state: Option<&MenuState>) -> (MenuStatus, String) {
    let Some(state) = state else { return status_of(None) };
    let best = state.accounts.iter().map(|account| status_of(Some(account))).reduce(|best, next| if next.0 < best.0 { next } else { best });
    best.or_else(|| state.signing_in.as_ref().map(|account| status_of(Some(account)))).unwrap_or_else(|| (MenuStatus::Error, t!("Signed out")))
}

fn is_syncing(account: &AccountState) -> bool {
    account.health == Health::Syncing || matches!(account.calendars, AccountDot::Syncing | AccountDot::WarningSyncing)
}

pub fn account_icon(account: &AccountState) -> &'static str {
    let syncing = is_syncing(account);
    match (account.phase, account.calendars) {
        (Phase::Connecting | Phase::Verification, _) => "account-connecting",
        _ if !account.signed_in => "account-error",
        (Phase::Offline | Phase::SignedOut | Phase::Error, _) | (_, AccountDot::Error) => "account-error",
        (Phase::Limited, _) => "account-warning",
        (_, AccountDot::Warning | AccountDot::WarningSyncing) => if syncing { "account-syncing-warning" } else { "account-warning" },
        (Phase::FirstSync, _) => if syncing { "account-syncing-initial" } else { "account-connecting" },
        _ => if syncing { "account-syncing" } else { "account-connected" },
    }
}

/// What is going on, when that is not plain sailing, and the page that shows it.
fn note_of(account: &AccountState) -> Option<(String, &'static str)> {
    Some(match (account.phase, account.calendars) {
        (Phase::Connecting, _) => (t!("Connecting to Proton…"), "overview"),
        (Phase::Verification, _) => (t!("Verification Needed — Open the Bridge"), "overview"),
        (Phase::Offline, _) => (t!("No Connection — Trying Again"), "overview"),
        (Phase::Limited, _) => (t!("Proton Asked to Slow Down"), "overview"),
        (Phase::SignedOut, _) => (t!("Signed Out — Sign In on the Setup Page"), "setup"),
        (Phase::Error, _) => (t!("Not Working — See Overview"), "overview"),
        (_, AccountDot::Error) => (t!("A Calendar Fails — See Calendars"), "calendars"),
        (_, AccountDot::Warning | AccountDot::WarningSyncing) => (t!("Needs Attention — See Calendars"), "calendars"),
        _ => return None,
    })
}

fn item(label: String, icon: Option<&str>, accelerator: Option<&'static str>, action: Json) -> MenuItem {
    MenuItem::Item { label, icon: icon.map(str::to_string), accelerator, action, enabled: None }
}

pub fn menu_items(state: Option<&MenuState>) -> Vec<MenuItem> {
    let (status, label) = overall_status(state);
    let none = MenuState::default();
    let state = state.unwrap_or(&none);
    let mut items = vec![item(label, Some(&format!("status-{}", status.name())), Some("CommandOrControl+F1"), json!({ "open": "overview" })), MenuItem::Separator];
    if state.accounts.is_empty() {
        items.extend([item(t!("Not Signed In"), Some(&format!("account-{}", status.name())), None, json!({ "open": "overview" })), MenuItem::Separator]);
    }
    let only_one = state.accounts.len() == 1; // (shortcuts would not say which account they mean)
    for account in &state.accounts {
        let syncing = is_syncing(account);
        items.push(item(account.username.clone().unwrap_or_else(|| t!("Proton Account")), Some(account_icon(account)), None, json!({ "open": "calendars", "account": account.id })));
        items.extend(note_of(account).map(|(label, page)| item(label, Some("blank"), None, json!({ "open": page, "account": account.id }))));
        let refresh = if syncing { t!("Refreshing…") } else { t!("Refresh Now") };
        items.push(MenuItem::Item { label: refresh, icon: Some("blank".into()), accelerator: only_one.then_some("CommandOrControl+R"), action: json!({ "sync": account.id }), enabled: Some(!syncing) });
        items.push(item(t!("Web Calendar"), Some("blank"), only_one.then_some("CommandOrControl+W"), json!({ "web": account.id })));
        items.push(MenuItem::Separator);
    }
    match state.update.as_ref().and_then(|update| Some((update.status.as_str(), update.version.as_ref()?))) {
        Some(("downloaded", version)) => items.extend([item(t!("Update to {version} — Restart to Update", version = version), None, None, json!("install-update")), MenuItem::Separator]),
        Some(("downloading", version)) => items.extend([
            MenuItem::Item { label: t!("Downloading update {version}…", version = version), icon: None, accelerator: None, action: json!({ "open": "info" }), enabled: Some(false) },
            MenuItem::Separator,
        ]),
        _ => {}
    }
    items.extend([
        item(t!("Setup"), None, Some("CommandOrControl+U"), json!({ "open": "setup" })),
        item(t!("Settings"), None, Some("CommandOrControl+,"), json!({ "open": "settings" })),
        item(t!("Info"), None, Some("CommandOrControl+I"), json!({ "open": "info" })),
        MenuItem::Separator,
    ]);
    if state.accounts.is_empty() {
        items.extend([item(t!("Web Calendar"), None, Some("CommandOrControl+W"), json!("web")), MenuItem::Separator]);
    }
    items.push(item(t!("Quit Bridge"), None, Some("CommandOrControl+Q"), json!("quit")));
    items
}
