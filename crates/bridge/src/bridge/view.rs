//! What the window and the menu show of an account, and its settings as the window changes them. Field names as the
//! window's code knows them (src/shared/types.ts, BridgeState).

use serde::Serialize;
use serde_json::{Map, Value as Json, json};

use super::{Bridge, Health};
use crate::{
    apps::AppKind,
    config::{Config, DetailedLogging, EmailsAfter},
    menu::{AccountState, Phase},
    mirror::CalendarRecord,
    now_ms,
    profile::Profile,
    proton::{Error, Feature, Result},
    schedule::{AccountDot, CalendarStatus, QUIET_AFTER_MS, account_dot, calendar_status, next_sync_delay},
    t,
    texts::{APP_LANGUAGES, current_language, is_app_language},
};

/// The settings the window may change (not, say, where reading the mailbox got to).
const SETTINGS: [&str; 19] = [
    "pollIntervalMs", "eventLookbackDays", "eventLookaheadDays", "theme", "interface", "appLanguage", "invitationEmailMode", "invitationEmailAllowlist", "invitationEmailLanguage", "applyEmailedAnswers",
    "developerMode", "calendarEmailsAfter", "calendarEmailsFolder", "newCalendarAddress", "notifications", "notificationTitles", "autoUpdate", "proUnlocked", "detailedLogging",
];
/// Proton's own folders: emails about meetings go to another one, or are moved by the choices above it.
const PROTONS_FOLDERS: [&str; 15] =
    ["inbox", "drafts", "sent", "starred", "archive", "spam", "trash", "bin", "all mail", "almost all mail", "all drafts", "all sent", "outbox", "scheduled", "snoozed"];
const DETAILED_LOGGING_MS: i64 = 24 * 3600 * 1000;

/// The account as Calendar.app lists it, and its profile's identity, when there are no accounts around it.
const ACCOUNT_NAME: &str = "Proton";
pub const PROFILE_IDENTIFIER: &str = "io.github.to-bi-s.neutron-calendar-bridge.calendar-app";
const APP_NAME: &str = "Neutron Calendar Bridge";
pub const HOST: &str = "127.0.0.1";

/// A calendar, for the Calendars page.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CalendarView {
    #[serde(flatten)]
    calendar: CalendarRecord,
    sync_enabled: bool,
    last_error: Option<String>,
    status: CalendarStatus,
    status_message: Option<String>,
    status_at: Option<i64>,
    sync_state: &'static str,
    queued_manually: bool,
}

fn onoff(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

impl Bridge {
    pub fn account_name(&self) -> String {
        self.account.as_ref().map_or_else(|| ACCOUNT_NAME.into(), |account| account.siblings.account_name())
    }

    // ── The menu ───────────────────────────────────────────────────────────────

    pub fn menu_state(&self) -> AccountState {
        let username = self.account_label();
        let calendars = self.account_dot();
        let phase = self.phase();
        let state = self.state();
        AccountState { id: self.account_id().map(str::to_string), health: state.health, message: state.message.say(), signed_in: self.proton.is_signed_in(), username, calendars, phase }
    }

    fn phase(&self) -> Phase {
        let signed_in = self.proton.is_signed_in();
        let state = self.state();
        let limited = state.paused_until > now_ms();
        if limited && state.paused_for.is_some() {
            return Phase::Error; // Proton no longer takes this version: no pause
        }
        if state.verification.is_some() {
            return Phase::Verification;
        }
        if !signed_in {
            return match state.health {
                _ if limited => Phase::Limited,
                _ if state.waiting_sign_in.is_some() => Phase::Offline,
                Health::Connecting => Phase::Connecting,
                Health::Disconnected if state.starting => Phase::Connecting,
                Health::Error => Phase::Error,
                _ => Phase::SignedOut,
            };
        }
        if state.outage.is_some() {
            Phase::Offline
        } else if limited {
            Phase::Limited
        } else if state.refused_passes.is_some() || state.health == Health::Error {
            Phase::Error
        } else if state.verified {
            Phase::Ready
        } else {
            Phase::FirstSync
        }
    }

    fn account_dot(&self) -> AccountDot {
        if !self.proton.is_signed_in() {
            return AccountDot::Error;
        }
        let excluded = self.config.load().excluded_calendar_ids;
        let state = self.state();
        let counts = |id: &String| !excluded.contains(id) && state.active_calendars.as_ref().is_none_or(|active| active.contains(id));
        let errors = state.connection_error.is_some() || state.calendar_errors.keys().any(counts);
        account_dot(errors, state.calendar_warnings.keys().any(counts), state.queue_runner.is_some() || state.pass.is_some())
    }

    // ── The window ─────────────────────────────────────────────────────────────

    fn calendar_views(&self, calendars: Vec<CalendarRecord>) -> Vec<CalendarView> {
        let excluded = self.config.load().excluded_calendar_ids;
        let state = self.state();
        calendars.into_iter().map(|calendar| {
            let id = &calendar.proton_calendar_id;
            let sync_enabled = !excluded.contains(id);
            let error = state.calendar_errors.get(id);
            let (status, status_message, status_at) = calendar_status(calendar.removed, sync_enabled, state.connection_error.as_ref(), error, state.calendar_warnings.get(id));
            let queued = state.queue.iter().find(|job| job.calendar_id == *id);
            CalendarView {
                sync_enabled,
                last_error: error.map(|error| error.message.clone()),
                status,
                status_message,
                status_at,
                sync_state: if state.job.as_ref().is_some_and(|job| job.calendar_id == *id) { "syncing" } else if queued.is_some() { "queued" } else { "idle" },
                queued_manually: queued.is_some_and(|job| job.manual),
                calendar,
            }
        }).collect()
    }

    /// When an app last signed in, in this run or before.
    pub fn app_status(&self, kind: AppKind) -> Json {
        let config = self.config.load();
        let (seen, name) = {
            let state = self.state();
            (state.apps_seen.get(&kind).map(|(at, _)| *at), state.other_app_name.clone())
        };
        let saved = match kind {
            AppKind::CalendarApp => config.calendar_app_last_seen_at,
            AppKind::Thunderbird => config.thunderbird_last_seen_at,
            AppKind::Other => config.other_client_last_seen.as_ref().map(|app| app.at),
        };
        let mut status = json!({ "lastRequestAt": seen.or(saved), "thisRun": seen.is_some() });
        if kind == AppKind::Other {
            status["name"] = json!(name.filter(|_| seen.is_some()).or_else(|| config.other_client_last_seen?.name));
        }
        status
    }

    /// What an app needs to connect; the password only with `with_password`.
    pub fn caldav_settings(&self, with_password: bool) -> Result<Json> {
        let (username, password) = self.caldav_login().ok_or_else(|| Error::other("Local CalDAV password is not initialized"))?;
        let port = self.config.load().caldav_port;
        let mut settings = json!({ "host": HOST, "port": port, "username": username, "security": "HTTP", "baseUrl": format!("http://{HOST}:{port}"), "serverPath": format!("/principals/{username}/") });
        if with_password {
            settings["password"] = password.into();
        }
        Ok(settings)
    }

    /// The profile that adds the account to Calendar.app.
    pub fn caldav_profile(&self) -> Result<String> {
        let (username, password) = self.caldav_login().ok_or_else(|| Error::other("Local CalDAV password is not initialized"))?;
        let account = self.account_name();
        let description = t!(
            "Adds the \"{account}\" account (your Proton calendars, served on this Mac by {app}) to Calendar.app. Made by the bridge on this Mac; remove it to remove the account.",
            account = account,
            app = APP_NAME
        );
        Ok(Profile {
            account_name: &account,
            identifier: self.account.as_ref().map_or(PROFILE_IDENTIFIER, |account| &account.profile_identifier),
            description: &description,
            host: HOST,
            port: self.config.load().caldav_port,
            username: &username,
            password: &password,
            principal_path: &format!("/principals/{username}/"),
        }.text()?)
    }

    /// Everything the window shows of this account.
    pub fn view(&self) -> Result<Json> {
        let calendars = self.mirror.calendars(false)?;
        let config = self.config.load();
        let statistics = if config.developer_mode { self.statistics(&calendars, &config) } else { Json::Null };
        let views = self.calendar_views(calendars);
        let caldav = self.caldav_settings(false)?;
        let (label, account_name) = (self.account_label(), self.account_name());
        let [calendar_app, thunderbird, other] = [AppKind::CalendarApp, AppKind::Thunderbird, AppKind::Other].map(|kind| self.app_status(kind));
        let languages: Json = if self.proton.can(Feature::InvitationLanguages) { proton_calendar::language::languages().iter().map(|language| json!({ "code": language.code, "name": language.name })).collect() } else { json!([]) };
        let (pending, waiting_emails) = (self.pending_changes(None), self.proton.waiting_emails());
        let invite_language = self.invite_language();
        let unreadable = self.secrets.is_unreadable();
        let state = self.state();
        let mut view = json!({
            "accountId": self.account_id(),
            "accountLabel": label,
            "health": state.health,
            "signedIn": self.proton.is_signed_in(),
            "username": self.proton.username(),
            "calendars": views,
            "calendarApp": calendar_app,
            "thunderbird": thunderbird,
            "otherClient": other,
            "calendarAppAccountName": account_name,
            "caldav": caldav,
            "openAtLogin": config.open_at_login,
            "openAtLoginNote": config.open_at_login.then(|| self.host.login_item_note()).flatten(),
            "pollIntervalMs": config.poll_interval_ms,
            "eventLookbackDays": config.event_lookback_days,
            "eventLookaheadDays": config.event_lookahead_days,
            "theme": config.theme,
            "interface": config.interface,
            "appLanguage": config.app_language,
            "language": current_language(),
            "appLanguages": APP_LANGUAGES,
            "lastSuccessfulSyncAt": state.last_successful_sync_at,
            "verifiedThisRun": state.verified,
            "lastAttemptedSyncAt": state.last_attempted_sync_at,
            "message": state.message.say(),
            "pendingHumanVerification": state.verification,
            "pendingChanges": pending,
            // (a pass has failed and the bridge is finding out whether Proton can be reached at all: until it
            // knows, nobody can say whether something went wrong or the connection is gone)
            "connectionCheck": state.outage_check.is_some(),
            "waitingEmails": waiting_emails,
            "signInPrompt": state.prompt.as_ref().map(|prompt| &prompt.view),
        });
        let more = json!({
            "syncStats": state.sync_stats,
            "recentCalDAVErrors": state.recent_errors,
            "localCopyNote": state.local_copy_note,
            "caldavLogin": state.login_trouble,
            "appVersion": self.app_version,
            "invitationEmailMode": Self::email_mode(&config),
            "invitationEmailModeSetting": config.invitation_email_mode,
            "invitationEmailAllowlist": config.invitation_email_allowlist,
            "invitationEmailLanguage": config.invitation_email_language,
            "invitationEmailLanguages": languages,
            "protonInviteLanguage": invite_language,
            "invitationsSupported": self.proton.can(Feature::Invitations),
            "developerMode": config.developer_mode,
            "applyEmailedAnswers": config.apply_emailed_answers,
            "emailedAnswersSupported": self.proton.can(Feature::EmailedAnswers),
            "recentInvitationEmails": state.recent_emails,
            "calendarEmailsAfter": config.calendar_emails_after,
            "calendarEmailsFolder": config.calendar_emails_folder,
            "addresses": state.active_addresses,
            "newCalendarAddress": config.new_calendar_address,
            "calendarEmailsSupported": self.proton.can(Feature::CalendarEmails),
            "calendarEmailsStatus": state.emails_status.as_ref().filter(|_| config.calendar_emails_after != EmailsAfter::Leave),
            "notifications": config.notifications,
            "autoUpdate": config.auto_update,
            "proUnlocked": config.pro_unlocked,
            "notificationTitles": config.notification_titles,
            "detailedLogging": config.detailed_logging,
            "detailedLoggingUntil": config.detailed_logging_until.filter(|_| config.detailed_logging == DetailedLogging::Day),
            "requestStats": statistics,
        });
        if let (Some(view), Json::Object(more)) = (view.as_object_mut(), more) {
            view.extend(more);
        }
        if state.login_trouble.is_some() {
            view["caldavLogin"]["savedPasswordUnreadable"] = unreadable.into();
        }
        Ok(view)
    }

    /// Proton Calendar's "Invitation language" as last read; asked for in the background when that is a while ago.
    fn invite_language(&self) -> Option<String> {
        if !self.proton.is_signed_in() || !self.proton.can(Feature::InvitationLanguages) {
            return None;
        }
        let known = self.proton.known_invite_language();
        if tokio::runtime::Handle::try_current().is_ok() {
            let (me, known) = (self.me(), known.clone());
            self.in_background(async move {
                if me.proton.invite_language().await != known {
                    me.changed();
                }
            });
        }
        known
    }

    /// For the developer settings.
    fn statistics(&self, calendars: &[CalendarRecord], config: &Config) -> Json {
        let Some(stats) = self.proton.request_stats() else { return Json::Null };
        let Ok(mut view) = serde_json::to_value(stats) else { return Json::Null };
        let calendars: Vec<&CalendarRecord> = calendars.iter().filter(|calendar| !config.excluded_calendar_ids.contains(&calendar.proton_calendar_id)).collect();
        let (now, feeds, interval) = (now_ms(), self.follows_feeds(), config.poll_interval_ms);
        let state = self.state();
        let recent: Vec<_> = state.pass_history.iter().filter(|pass| pass.at >= now - 3_600_000).collect();
        view["lastPass"] = json!(state.pass_history.last());
        view["lastHourPasses"] = json!({
            "passes": recent.len(),
            "full": recent.iter().filter(|pass| pass.kind == "full").count(),
            "requests": recent.iter().map(|pass| pass.requests).sum::<u64>(),
            "decrypted": recent.iter().map(|pass| pass.decrypted).sum::<u64>(),
            "changes": recent.iter().map(|pass| pass.changes).sum::<usize>(),
        });
        view["decrypt"] = json!(self.proton.decrypt_stats());
        view["cadence"] = json!({
            "mode": if !feeds { "fixed" } else if now - state.last_activity_at < QUIET_AFTER_MS { "active" } else { "quiet" },
            "intervalMs": next_sync_delay(now, state.last_activity_at, interval, feeds),
            "nextAt": state.next_sync_at,
        });
        view["feed"] = json!({
            "enabled": feeds,
            "lastFullAt": state.last_full_pass_at,
            "calendars": calendars.len(),
            "following": calendars.iter().filter(|calendar| calendar.feed_cursor.is_some()).count(),
        });
        view
    }

    /// How each calendar fares, the removed ones too.
    pub fn sync_status(&self) -> Result<Json> {
        let calendars = self.calendar_views(self.mirror.calendars(true)?);
        let state = self.state();
        let per_calendar: Vec<Json> = calendars.into_iter().map(|view| json!({
            "protonCalendarId": view.calendar.proton_calendar_id, "displayName": view.calendar.display_name, "lastPolledAt": view.calendar.last_polled_at, "lastSyncedAt": view.calendar.last_synced_at,
            "removed": view.calendar.removed, "syncEnabled": view.sync_enabled, "lastError": view.last_error
        })).collect();
        Ok(json!({
            "health": state.health, "message": state.message.say(), "lastSuccessfulSyncAt": state.last_successful_sync_at, "lastAttemptedSyncAt": state.last_attempted_sync_at, "perCalendar": per_calendar
        }))
    }

    // ── Settings ───────────────────────────────────────────────────────────────

    pub fn set_open_at_login(&self, on: bool) -> Result<()> {
        self.host.set_open_at_login(on)?;
        self.config.update(|config| config.open_at_login = on);
        self.changed();
        Ok(())
    }

    /// The window changed settings: `wanted` has the changed ones by their names in config.json; others are ignored.
    pub fn change_settings(&self, wanted: &Json) -> Result<()> {
        let mut patch: Map<String, Json> = wanted.as_object().into_iter().flatten().filter(|(key, _)| SETTINGS.contains(&key.as_str())).map(|(key, value)| (key.clone(), value.clone())).collect();
        self.check_settings(&mut patch)?;
        let has = |key: &str| patch.contains_key(key);
        let before = self.config.load();
        let after = self.config.update(|config| {
            if let Ok(Json::Object(mut all)) = serde_json::to_value(&*config) {
                all.extend(patch.clone());
                *config = Config::read(&Json::Object(all));
            }
            if has("detailedLogging") {
                config.detailed_logging_until = (config.detailed_logging == DetailedLogging::Day).then(|| now_ms() + DETAILED_LOGGING_MS);
            }
            if has("developerMode") && !config.developer_mode {
                // Switched off with the developer options, so that it never comes back on unnoticed.
                (config.detailed_logging, config.detailed_logging_until) = (DetailedLogging::Off, None);
            }
        });
        if has("detailedLogging") || has("developerMode") {
            self.apply_detailed_logging();
            if (after.detailed_logging, after.detailed_logging_until) != (before.detailed_logging, before.detailed_logging_until) {
                const WHAT: &str = "(titles, addresses, subjects and email text in bridge.log)";
                log::info!("[settings] detailed logging: {}", match after.detailed_logging {
                    DetailedLogging::Off => "off".into(),
                    DetailedLogging::On => format!("on until switched off {WHAT}"),
                    DetailedLogging::Day => format!("on until {} {WHAT}", proton_calendar::time::iso_string(after.detailed_logging_until.unwrap_or(0))),
                });
            }
        }
        if has("notificationTitles") {
            log::info!("[settings] event titles in notifications: {}", if after.notification_titles { "shown" } else { "left out" });
        }
        if has("invitationEmailLanguage") {
            log::info!("[settings] invitation emails in: {}", if after.invitation_email_language == "proton" { "Proton Calendar's language" } else { &after.invitation_email_language });
        }
        if has("pollIntervalMs") {
            self.schedule_next_sync();
        }
        if has("eventLookbackDays") || has("eventLookaheadDays") {
            self.state().full_pass_day = None; // the next pass lists the new window
        }
        if ["invitationEmailMode", "invitationEmailAllowlist", "invitationEmailLanguage", "developerMode"].iter().any(|key| has(key)) {
            self.apply_invitation_policy();
            let word = |mode| serde_json::to_value(mode).ok().and_then(|mode| mode.as_str().map(str::to_string)).unwrap_or_default();
            log::info!(
                "[invitations] email mode: {}{}; allowlist: {}",
                word(Self::email_mode(&after)),
                if after.developer_mode { String::new() } else { format!(" (developer options off; setting: {})", word(after.invitation_email_mode)) },
                if after.invitation_email_allowlist.is_empty() { "(empty)".into() } else { after.invitation_email_allowlist.join(", ") }
            );
        }
        for (key, what, on) in [("developerMode", "developer options", after.developer_mode), ("autoUpdate", "automatic update checks", after.auto_update), ("notifications", "notifications", after.notifications)] {
            if has(key) {
                log::info!("[settings] {what}: {}", onoff(on));
            }
        }
        if has("applyEmailedAnswers") || has("developerMode") {
            log::info!("[invitations] answers emailed by guests outside Proton: {}", if after.developer_mode && after.apply_emailed_answers { "applied by the bridge too" } else { "left to Proton" });
        }
        if has("calendarEmailsAfter") || has("calendarEmailsFolder") {
            log::info!("[mail] emails about meetings, once dealt with: {}", match after.calendar_emails_after {
                EmailsAfter::Leave => "left in the Inbox".into(),
                EmailsAfter::Trash => "moved to the Bin".into(),
                EmailsAfter::Archive => "moved to the Archive".into(),
                EmailsAfter::Folder => format!("moved to the folder \"{}\"", after.calendar_emails_folder),
            });
            let mut state = self.state();
            state.emails_problem = None;
            if let Some(status) = &mut state.emails_status {
                status.problem = None;
            }
        }
        self.changed();
        Ok(())
    }

    fn check_settings(&self, patch: &mut Map<String, Json>) -> Result<()> {
        let shown = |value: &Json| value.as_str().map_or_else(|| value.to_string(), str::to_string);
        let one_of = |value: Option<&Json>, known: &[&str], what: &str| match value {
            Some(value) if !value.as_str().is_some_and(|value| known.contains(&value)) => Err(Error::other(format!("Unknown {what}: {}", shown(value)))),
            _ => Ok(()),
        };
        one_of(patch.get("invitationEmailMode"), &["test", "dry-run", "live"], "invitation email mode")?;
        if let Some(value) = patch.get("appLanguage").filter(|value| !value.as_str().is_some_and(|code| code == "system" || is_app_language(code))) {
            return Err(Error::other(format!("Unknown app language: {}", shown(value))));
        }
        if let Some(value) = patch.get("invitationEmailLanguage") {
            let offered = |code: &str| code == "proton" || self.proton.can(Feature::InvitationLanguages) && proton_calendar::language::languages().iter().any(|language| language.code == code);
            if !value.as_str().is_some_and(offered) {
                return Err(Error::other(format!("Unknown invitation email language: {}", shown(value))));
            }
        }
        one_of(patch.get("detailedLogging"), &["off", "24h", "on"], "choice for detailed logging")?;
        for key in ["applyEmailedAnswers", "developerMode", "notifications", "notificationTitles", "autoUpdate", "proUnlocked"] {
            if patch.get(key).is_some_and(|value| !value.is_boolean()) {
                return Err(Error::other(format!("{key} must be true or false")));
            }
        }
        one_of(patch.get("calendarEmailsAfter"), &["leave", "trash", "archive", "folder"], "choice for emails about meetings")?;
        if let Some(value) = patch.get_mut("calendarEmailsFolder") {
            let name = value.as_str().unwrap_or("").trim().to_string();
            let problem = if name.is_empty() {
                Some(t!("The folder needs a name"))
            } else if name.encode_utf16().count() > 100 {
                Some(t!("A folder name can have at most 100 characters"))
            } else if name.contains('/') {
                Some(t!("Use a folder name without \"/\" (only folders at the top level)"))
            } else if PROTONS_FOLDERS.contains(&name.to_lowercase().as_str()) {
                Some(t!("\"{name}\" is one of Proton's own folders: choose Bin or Archive instead, or another name", name = name))
            } else {
                None
            };
            if let Some(problem) = problem {
                return Err(Error::other(problem));
            }
            *value = name.into();
        }
        if let Some(value) = patch.get_mut("newCalendarAddress") {
            // (empty: the first active address)
            let wanted = value.as_str().unwrap_or("").trim().to_string();
            let known = self.state().active_addresses.iter().find(|address| address.eq_ignore_ascii_case(&wanted)).cloned();
            if !wanted.is_empty() && known.is_none() {
                return Err(Error::other(t!("\"{address}\" is not one of this account's addresses", address = wanted)));
            }
            *value = known.unwrap_or_default().into();
        }
        Ok(())
    }

    pub fn set_caldav_username(&self, name: &str) {
        self.config.update(|config| config.caldav_username = name.into());
    }
}
