//! Small rules of syncing: which group a calendar belongs to, when public holidays are synced, how often Proton is asked,
//! and what the coloured dots show.
//!
//! Upstream: src/main/sync-schedule.ts and bridge-service.ts `touchesWindow`.

use std::sync::LazyLock;

use proton_calendar::{client::CalendarInfo, time::{DAY, DateTime, MINUTE}, zones};
use regex::Regex;
use serde::Serialize;

use crate::{mirror::CalendarKind, t};

pub fn kind_of(calendar: &CalendarInfo) -> CalendarKind {
    const OWNS: i64 = 127;
    match calendar.kind {
        Some(2) => CalendarKind::Holidays,
        Some(1) => CalendarKind::Subscribed,
        _ if calendar.owned == Some(false) => CalendarKind::Shared,
        _ if calendar.owned.is_none() && calendar.permissions.is_some_and(|permissions| permissions & OWNS != OWNS) => CalendarKind::Shared,
        _ => CalendarKind::Own,
    }
}

/// This computer's wall-clock time.
pub fn local_time(now: i64) -> DateTime {
    let utc = DateTime::from_unix_ms(now);
    zones::from_utc(utc, &zones::local()).unwrap_or(utc)
}

/// The local day, for "once a day".
pub fn local_day(now: i64) -> String {
    let date = local_time(now).date;
    format!("{}-{:02}-{:02}", date.year, date.month, date.day)
}

/// Until the next local midnight, at least a second.
pub fn ms_until_midnight(now: i64) -> i64 {
    let mut next = local_time(now).date;
    next.day += 1;
    (zones::to_utc(next.midnight(), &zones::local()).unwrap_or(next.midnight()).to_unix_ms() - now).max(1000)
}

/// What started a sync pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassKind {
    Auto,
    Refresh,
    Login,
}

/// Without a change for this long, Proton is asked less often …
pub const QUIET_AFTER_MS: i64 = 10 * MINUTE;
/// … namely this often (or at your interval, if that is longer).
pub const QUIET_INTERVAL_MS: i64 = 5 * MINUTE;

/// Until the next automatic pass. `follows_feeds`: passes are cheap, so the pace can follow what happens.
pub fn next_sync_delay(now: i64, last_activity: i64, interval: i64, follows_feeds: bool) -> i64 {
    if !follows_feeds || now - last_activity < QUIET_AFTER_MS { interval } else { interval.max(QUIET_INTERVAL_MS) }
}

/// Public holidays do not change: synced after signing in, once a day, and by hand one calendar at a time.
pub fn includes_holidays(kind: PassKind, synced_on: Option<&str>, today: &str) -> bool {
    kind == PassKind::Login || kind == PassKind::Auto && synced_on != Some(today)
}

/// A problem, and when it came up (unix ms).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trouble {
    pub message: String,
    pub at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CalendarStatus {
    Ok,
    Warning,
    Error,
    Off,
}

/// A calendar's dot, and what it says: off when not synced; red for trouble with the connection or the sync; yellow for a
/// refused change.
pub fn calendar_status(removed: bool, synced: bool, connection: Option<&Trouble>, error: Option<&Trouble>, warning: Option<&Trouble>) -> (CalendarStatus, Option<String>, Option<i64>) {
    if removed {
        return (CalendarStatus::Off, Some(t!("Removed in Proton")), None);
    }
    if !synced {
        return (CalendarStatus::Off, Some(t!("Not synced (unticked)")), None);
    }
    if let Some(trouble) = connection {
        return (CalendarStatus::Error, Some(t!("No connection to Proton: {message}", message = trouble.message)), Some(trouble.at));
    }
    if let Some(trouble) = error {
        return (CalendarStatus::Error, Some(t!("Sync failed: {message}", message = trouble.message)), Some(trouble.at));
    }
    warning.map_or((CalendarStatus::Ok, None, None), |trouble| (CalendarStatus::Warning, Some(trouble.message.clone()), Some(trouble.at)))
}

/// The dot of an account in the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AccountDot {
    Ok,
    Syncing,
    Warning,
    /// Something needs attention while a sync runs.
    WarningSyncing,
    Error,
}

pub fn account_dot(errors: bool, warnings: bool, syncing: bool) -> AccountDot {
    match (errors, warnings, syncing) {
        (true, ..) => AccountDot::Error,
        (_, true, true) => AccountDot::WarningSyncing,
        (_, true, false) => AccountDot::Warning,
        (_, _, true) => AccountDot::Syncing,
        _ => AccountDot::Ok,
    }
}

/// A refused or failed change raises the yellow dot; an outdated copy (412) is read again silently.
pub fn is_warning_worthy(method: &str, status: u16) -> bool {
    matches!(method, "PUT" | "DELETE") && (status == 403 || status >= 500)
}

/// Whether an event, or a series with this rule, can have an occurrence in the window, as Proton's own listing decides:
/// a series counts from its start to its UNTIL; one with a COUNT has no end there, unless it is known (unix ms). All
/// other times in unix seconds.
pub fn touches_window(start: i64, end: i64, rule: Option<&str>, from: i64, to: i64, series_end: Option<i64>) -> bool {
    static UNTIL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(?:^|;)UNTIL=(\d{4})(\d{2})(\d{2})(?:T(\d{2})(\d{2})(\d{2}))?").expect("pattern"));
    const SLACK: i64 = DAY / 1000; // UNTIL may be in the event's zone, and the last occurrence may run on
    if start > to {
        return false;
    }
    let Some(rule) = rule.filter(|rule| !rule.is_empty()) else { return end >= from };
    if let Some(until) = UNTIL.captures(rule) {
        let part = |index: usize, default: i64| until.get(index).and_then(|digits| digits.as_str().parse().ok()).unwrap_or(default);
        return DateTime::new(part(1, 0), part(2, 1), part(3, 1), part(4, 23), part(5, 59), part(6, 59)).to_unix_ms() / 1000 + SLACK >= from;
    }
    has_count(rule).then_some(series_end).flatten().is_none_or(|end| end / 1000 + SLACK >= from)
}

pub fn has_count(rule: &str) -> bool {
    rule.split(';').any(|part| part.get(..6).is_some_and(|name| name.eq_ignore_ascii_case("COUNT=")) && part[6..].starts_with(|c: char| c.is_ascii_digit()))
}
