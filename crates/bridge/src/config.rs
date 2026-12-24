//! The settings, in config.json. With accounts there are two kinds of file: the app's (shared by all) and each account's
//! own; a store reads both as one and writes each key to the file that holds it. The format is 1.0.x's, both ways.
//!
//! Upstream: src/main/config-store.ts.

use std::{fs, path::{Path, PathBuf}, sync::{Arc, LazyLock, Mutex}};

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};

use crate::{files::{restrict, write_private}, now_ms, texts::is_app_language};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    System,
    Light,
    Dark,
}

/// How Herbert's card is drawn (2.0.0; Settings → Pro Version → "Herbert in Liquid Glass"): by rust-glass on the
/// graphics card where that works ("automatic", as it comes, and "glass"), or his simple card that every computer
/// can show ("simple"). The setting's name and its three values are from the days when the whole window could be
/// drawn in glass (up to 2026-12-24); the switch writes "automatic" and "simple".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Interface {
    Automatic,
    Glass,
    Simple,
}

/// Invitation emails: only to the allowlist, none at all (reported only), or as from Proton's apps.
pub use proton_calendar::client::Mode as EmailMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EmailsAfter {
    Leave,
    Trash,
    Archive,
    Folder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DetailedLogging {
    #[serde(rename = "off")]
    Off,
    #[serde(rename = "24h")]
    Day,
    #[serde(rename = "on")]
    On,
}

/// Where reading guests' emailed answers got to, for one account (unix seconds).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnswersCursor {
    pub account: String,
    pub cursor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SentInvitation {
    pub id: String,
    pub at: i64,
}

/// An event a slow-down left in Proton without guests (a new meeting's first step), removed once Proton allows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeftoverEvent {
    #[serde(rename = "calendarID")]
    pub calendar_id: String,
    #[serde(rename = "eventID")]
    pub event_id: String,
    pub account: String,
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtherApp {
    pub at: i64,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub open_at_login: bool,
    pub poll_interval_ms: i64,
    pub event_lookback_days: i64,
    pub event_lookahead_days: i64,
    pub caldav_port: u16,
    pub caldav_username: String,
    /// Unticked calendars: neither synced nor served.
    pub excluded_calendar_ids: Vec<String>,
    /// Calendars that do not count towards your availability.
    pub transparent_calendar_ids: Vec<String>,
    pub theme: Theme,
    pub interface: Interface,
    /// "system" or a code.
    pub app_language: String,
    pub invitation_email_mode: EmailMode,
    /// "proton" (Proton Calendar's setting) or a code like de_DE.
    pub invitation_email_language: String,
    pub invitation_email_allowlist: Vec<String>,
    pub developer_mode: bool,
    pub apply_emailed_answers: bool,
    pub emailed_answers_cursor: Option<AnswersCursor>,
    pub sent_invitation_ids: Vec<SentInvitation>,
    pub leftover_events: Vec<LeftoverEvent>,
    pub calendar_emails_after: EmailsAfter,
    pub calendar_emails_folder: String,
    /// The address that owns calendars made in a calendar app; empty: the first active one.
    pub new_calendar_address: String,
    pub notifications: bool,
    pub auto_update: bool,
    /// Notifications name events, calendars and addresses.
    pub notification_titles: bool,
    pub pro_unlocked: bool,
    pub detailed_logging: DetailedLogging,
    pub detailed_logging_until: Option<i64>,
    /// The app the login item was last registered for.
    pub login_item_app_path: Option<String>,
    pub calendar_app_last_seen_at: Option<i64>,
    pub thunderbird_last_seen_at: Option<i64>,
    pub other_client_last_seen: Option<OtherApp>,
}

pub const SENT_INVITATION_IDS_MAX: usize = 500;
const DAY_MS: i64 = 24 * 3600 * 1000;

/// What belongs to one account; everything else is the app's.
pub const ACCOUNT_KEYS: [&str; 13] = [
    "caldavUsername", "excludedCalendarIds", "transparentCalendarIds", "invitationEmailLanguage", "emailedAnswersCursor", "sentInvitationIds", "leftoverEvents", "calendarEmailsAfter",
    "calendarEmailsFolder", "newCalendarAddress", "calendarAppLastSeenAt", "thunderbirdLastSeenAt", "otherClientLastSeen",
];

fn is_address(text: &str) -> bool {
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^[^\s@<>"]+@[^\s@<>"]+\.[^\s@<>"]+$"#).expect("pattern"));
    ADDRESS.is_match(text)
}

/// Plausible addresses, each once, in the order given; also from one text with commas.
pub fn email_list(value: &Json) -> Vec<String> {
    let entries: Vec<&str> = match value {
        Json::Array(list) => list.iter().filter_map(Json::as_str).collect(),
        Json::String(text) => text.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';')).collect(),
        _ => Vec::new(),
    };
    let mut out: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.trim();
        let email = if entry.get(..7).is_some_and(|start| start.eq_ignore_ascii_case("mailto:")) { &entry[7..] } else { entry };
        if is_address(email) && !out.iter().any(|known| known.eq_ignore_ascii_case(email)) {
            out.push(email.into());
        }
    }
    out
}

/// A top-level folder's name; "Calendar" for anything else.
pub fn folder_name(value: &Json) -> String {
    let name = value.as_str().unwrap_or("").trim();
    if name.is_empty() || name.chars().count() > 100 || name.contains('/') { "Calendar".into() } else { name.into() }
}

fn ids(value: &Json) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in value.as_array().into_iter().flatten().filter_map(Json::as_str).filter(|id| !id.is_empty()) {
        if !out.iter().any(|known| known == id) {
            out.push(id.into());
        }
    }
    out
}

fn chosen<T: serde::de::DeserializeOwned>(value: &Json, default: T) -> T {
    serde_json::from_value(value.clone()).unwrap_or(default)
}

fn timestamp(value: &Json) -> Option<i64> {
    value.as_f64().filter(|at| at.is_finite() && *at > 0.0).map(|at| at as i64)
}

fn language(value: &Json) -> String {
    static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new("^[a-z]{2,3}_[A-Z]{2}$").expect("pattern"));
    value.as_str().filter(|code| CODE.is_match(code)).unwrap_or("proton").into()
}

impl Config {
    /// From what a file holds; whatever is missing or makes no sense gets its default.
    pub fn read(file: &Json) -> Self {
        let on = |name: &str| file[name] == true;
        let not_off = |name: &str| file[name] != false;
        let number = |name: &str, default: i64| file[name].as_i64().unwrap_or(default);
        let text = |name: &str| file[name].as_str().unwrap_or("").to_string();
        let mut sent: Vec<SentInvitation> = file["sentInvitationIds"].as_array().into_iter().flatten().filter_map(|entry| serde_json::from_value(entry.clone()).ok())
            .filter(|entry: &SentInvitation| !entry.id.is_empty() && entry.id.len() < 1000 && entry.at >= now_ms() - 90 * DAY_MS).collect();
        sent.drain(..sent.len().saturating_sub(SENT_INVITATION_IDS_MAX));
        let mut leftovers: Vec<LeftoverEvent> = file["leftoverEvents"].as_array().into_iter().flatten().filter_map(|entry| serde_json::from_value(entry.clone()).ok())
            .filter(|entry: &LeftoverEvent| !entry.calendar_id.is_empty() && !entry.event_id.is_empty() && entry.at >= now_ms() - 31 * DAY_MS).collect();
        leftovers.drain(..leftovers.len().saturating_sub(50));
        let address = text("newCalendarAddress").trim().to_string();
        Config {
            open_at_login: on("openAtLogin"),
            poll_interval_ms: number("pollIntervalMs", 60_000),
            event_lookback_days: number("eventLookbackDays", 365),
            event_lookahead_days: number("eventLookaheadDays", 730),
            caldav_port: u16::try_from(number("caldavPort", 31876)).unwrap_or(31876),
            caldav_username: file["caldavUsername"].as_str().unwrap_or("neutron-calendar-bridge").into(),
            excluded_calendar_ids: ids(&file["excludedCalendarIds"]),
            transparent_calendar_ids: ids(&file["transparentCalendarIds"]),
            theme: chosen(&file["theme"], Theme::System),
            interface: chosen(&file["interface"], Interface::Automatic),
            app_language: file["appLanguage"].as_str().filter(|code| is_app_language(code)).unwrap_or("system").into(),
            // Live since 0.32.3; test and dry run are developer options.
            invitation_email_mode: chosen(&file["invitationEmailMode"], EmailMode::Live),
            invitation_email_language: language(&file["invitationEmailLanguage"]),
            invitation_email_allowlist: email_list(&file["invitationEmailAllowlist"]),
            developer_mode: on("developerMode"),
            // Before 0.19 this was on by default and saved as such: a file from then has no developerMode yet.
            apply_emailed_answers: !file["developerMode"].is_null() && on("applyEmailedAnswers"),
            emailed_answers_cursor: file["emailedAnswersCursor"]["account"].as_str().zip(timestamp(&file["emailedAnswersCursor"]["cursor"])).map(|(account, cursor)| AnswersCursor { account: account.into(), cursor }),
            sent_invitation_ids: sent,
            leftover_events: leftovers,
            calendar_emails_after: chosen(&file["calendarEmailsAfter"], EmailsAfter::Leave),
            calendar_emails_folder: folder_name(&file["calendarEmailsFolder"]),
            new_calendar_address: if is_address(&address) { address } else { String::new() },
            notifications: not_off("notifications"),
            auto_update: not_off("autoUpdate"),
            notification_titles: not_off("notificationTitles"),
            pro_unlocked: on("proUnlocked"),
            detailed_logging: chosen(&file["detailedLogging"], DetailedLogging::Off),
            detailed_logging_until: timestamp(&file["detailedLoggingUntil"]),
            login_item_app_path: file["loginItemAppPath"].as_str().filter(|path| !path.is_empty()).map(Into::into),
            calendar_app_last_seen_at: timestamp(&file["calendarAppLastSeenAt"]),
            thunderbird_last_seen_at: timestamp(&file["thunderbirdLastSeenAt"]),
            other_client_last_seen: timestamp(&file["otherClientLastSeen"]["at"]).map(|at| OtherApp {
                at,
                name: file["otherClientLastSeen"]["name"].as_str().map(str::trim).filter(|name| !name.is_empty()).map(|name| name.chars().take(40).collect()),
            }),
        }
    }

    fn write(&self) -> Map<String, Json> {
        let Ok(Json::Object(fields)) = serde_json::to_value(self) else { return Map::new() };
        // (read once more, so that nothing is saved that would not be read)
        match serde_json::to_value(Config::read(&Json::Object(fields))) {
            Ok(Json::Object(fields)) => fields,
            _ => Map::new(),
        }
    }
}

/// Which keys a file holds: all (one account, as before 0.36), the app's, or an account's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    All,
    Shared,
    Account,
}

pub struct ConfigFile {
    path: PathBuf,
    scope: Scope,
    writing: Mutex<()>,
}

impl ConfigFile {
    pub fn new(dir: &Path, scope: Scope) -> Self {
        let _ = fs::create_dir_all(dir);
        let path = dir.join("config.json");
        restrict(&path, 0o600); // also one saved before 0.24, before anything changes
        ConfigFile { path, scope, writing: Mutex::new(()) }
    }

    fn holds(&self, key: &str) -> bool {
        self.scope == Scope::All || (self.scope == Scope::Account) == ACCOUNT_KEYS.contains(&key)
    }

    fn raw(&self) -> Map<String, Json> {
        fs::read_to_string(&self.path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    pub fn load(&self) -> Config {
        Config::read(&Json::Object(self.raw()))
    }

    /// Writes this file's keys; those of the other kind that are in it already stay as they are.
    fn save(&self, config: &Config) {
        let mut kept = self.raw();
        kept.shift_remove("localCaldavPassword");
        kept.retain(|key, _| !self.holds(key));
        kept.extend(config.write().into_iter().filter(|(key, _)| self.holds(key)));
        let text = serde_json::to_string_pretty(&kept).unwrap_or_default() + "\n";
        // Yours only: it lists addresses.
        if let Err(error) = write_private(&self.path, &text) {
            log::warn!("[settings] could not save the settings: {error}");
        }
    }

    pub fn update(&self, change: impl FnOnce(&mut Config)) -> Config {
        let _one_at_a_time = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut config = self.load();
        change(&mut config);
        self.save(&config);
        self.load()
    }

    /// The password a file from before 0.24 carried: taken out of it.
    fn take_old_password(&self) -> Option<String> {
        let password = self.raw().get("localCaldavPassword")?.as_str().filter(|password| !password.is_empty())?.to_string();
        self.update(|_| {});
        Some(password)
    }
}

/// An account's settings as one: the app's file and its own. (Or one file for everything.)
#[derive(Clone)]
pub struct ConfigStore {
    shared: Arc<ConfigFile>,
    own: Option<Arc<ConfigFile>>,
}

impl ConfigStore {
    pub fn single(dir: &Path) -> Self {
        ConfigStore { shared: Arc::new(ConfigFile::new(dir, Scope::All)), own: None }
    }

    pub fn of_account(shared: Arc<ConfigFile>, dir: &Path) -> Self {
        ConfigStore { shared, own: Some(Arc::new(ConfigFile::new(dir, Scope::Account))) }
    }

    pub fn load(&self) -> Config {
        let Some(own) = &self.own else { return self.shared.load() };
        let mut all = self.shared.raw();
        all.retain(|key, _| self.shared.holds(key));
        all.extend(own.raw().into_iter().filter(|(key, _)| own.holds(key)));
        Config::read(&Json::Object(all))
    }

    /// Changes the settings; only a file whose keys changed is written.
    pub fn update(&self, change: impl FnOnce(&mut Config)) -> Config {
        let Some(own) = &self.own else { return self.shared.update(change) };
        let before = self.load();
        let mut after = before.clone();
        change(&mut after);
        let (old, new) = (before.write(), after.write());
        for file in [&self.shared, own] {
            let changed: Vec<(&String, &Json)> = new.iter().filter(|(key, value)| file.holds(key) && old.get(*key) != Some(value)).collect();
            if !changed.is_empty() {
                file.update(|config| {
                    let mut fields = config.write();
                    fields.extend(changed.into_iter().map(|(key, value)| (key.clone(), value.clone())));
                    *config = Config::read(&Json::Object(fields));
                });
            }
        }
        self.load()
    }

    pub fn take_old_password(&self) -> Option<String> {
        self.shared.take_old_password().or_else(|| self.own.as_ref()?.take_old_password())
    }
}
