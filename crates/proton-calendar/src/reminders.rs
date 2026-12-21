//! Reminders both ways (0.33): Proton's notifications (or the calendar's defaults) as alarms in iCalendar text, and a
//! calendar app's alarms as Proton's notifications.
//!
//! Proton keeps an event's reminders as `Notifications`: null means the calendar's defaults, a list exactly these. Each
//! is `{ Type: 0 email | 1 device, Trigger }` with a trigger like "-PT15M"; for all-day events it counts from midnight.
//!
//! Upstream: client/src/reminders.ts; @proton/shared/lib/calendar/alarms/{notificationsToModel,notificationModel,
//! getValarmTrigger,modelToValarm,trigger}.ts, icsSurgery/valarm.ts (WebClients 01c27d31ba).

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;
use serde_json::Value as Json;

use crate::{
    ical::{Component, Duration, Property, Value, parse, parse_duration, serialize},
    time::DateTime,
    zones,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminders {
    /// The event follows the calendar's default reminders (the alarms below are those).
    pub has_defaults: bool,
    /// `BEGIN:VALARM … END:VALARM`, for the served event.
    pub alarms: Vec<String>,
}

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
const WEEK: i64 = 7 * DAY;

/// A trigger as Proton's event form can show it: one unit for an event with a time, weeks or days and a time of day
/// for an all-day one.
fn normalized(trigger: Duration, all_day: bool) -> Duration {
    let Duration { weeks, days, hours, minutes, negative, .. } = trigger;
    if all_day {
        let midnight = hours == 0 && minutes == 0;
        let keep_weeks = if !negative || midnight { days == 0 } else { days == 6 };
        return if keep_weeks { Duration { seconds: 0, ..trigger } } else { Duration { weeks: 0, days: days + 7 * weeks, seconds: 0, ..trigger } };
    }
    if [minutes, hours, weeks, days].iter().filter(|&&part| part != 0).count() <= 1 {
        return Duration { seconds: 0, ..trigger };
    }
    let unit = Duration { negative, ..Default::default() };
    let total = weeks * WEEK / MINUTE + days * DAY / MINUTE + hours * HOUR / MINUTE + minutes + trigger.seconds.div_euclid(MINUTE);
    match total {
        _ if total % 60 != 0 => Duration { minutes: total, ..unit },
        _ if total / 60 % 24 != 0 => Duration { hours: total / 60, ..unit },
        _ if total / 1440 % 7 != 0 => Duration { days: total / 1440, ..unit },
        _ => Duration { weeks: total / 10_080, ..unit },
    }
}

/// The time of day counted back from midnight (15 hours before is 9:00), and the other way round.
fn before_midnight(hours: i64, minutes: i64) -> (i64, i64) {
    let to = if minutes == 0 { 0 } else { 60 - minutes };
    ((24 - if hours == 0 { 24 } else { hours }) - i64::from(to > 0), to)
}

/// What remains of a trigger after Proton's event form has read and written it; `None`: an alarm after the event,
/// which Proton does not have.
fn through_the_form(trigger: Duration, all_day: bool) -> Option<Duration> {
    let Duration { weeks, days, hours, minutes, negative, .. } = normalized(trigger, all_day);
    if !all_day {
        let (value, shown) = if weeks != 0 {
            (weeks, Duration { weeks, ..Default::default() })
        } else if days != 0 {
            (days, Duration { days, ..Default::default() })
        } else if hours != 0 {
            (hours, Duration { hours, ..Default::default() })
        } else {
            (minutes, Duration { minutes, ..Default::default() })
        };
        return (negative || value == 0).then_some(Duration { negative, ..shown });
    }
    // JavaScript's Date(2000, 0, 1, hours, minutes): more than a day rolls over, only the time of day is kept
    let day_minutes = (hours * 60 + minutes).rem_euclid(1440);
    let (mut hours, mut minutes) = (day_minutes / 60, day_minutes % 60);
    if negative {
        let (h, m) = before_midnight(hours, minutes);
        (hours, minutes) = (h.rem_euclid(24), m);
    }
    let day_before = negative && (hours > 0 || minutes > 0);
    let (value, in_weeks) = if weeks >= 0 && days == 6 && day_before {
        (weeks + 1, true)
    } else if weeks > 0 {
        (weeks, true)
    } else {
        (days + i64::from(day_before), false)
    };
    if !negative && value != 0 {
        return None;
    }
    // and back
    if negative {
        let (h, m) = before_midnight(hours, minutes);
        (hours, minutes) = (h.rem_euclid(24), m);
    }
    let day_before = negative && (hours > 0 || minutes > 0);
    let (weeks, days) = match (day_before, in_weeks) {
        (true, true) if value >= 1 => (value - 1, 6),
        (true, false) => (0, value - 1),
        (true, true) => (0, -1),
        (false, true) => (value, 0),
        (false, false) => (0, value),
    };
    Some(Duration { weeks: weeks.max(0), days: days.max(0), hours, minutes, seconds: 0, negative })
}

/// A notification as Proton's API stores it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Notification {
    #[serde(rename = "Type")]
    pub kind: i64,
    pub trigger: String,
}

const EMAIL: i64 = 0;
const DEVICE: i64 = 1;
/// Proton's limit for an event.
const MAX_NOTIFICATIONS: usize = 10;
const MAX_MINUTES: i64 = 9999;
const MAX_HOURS: i64 = 999;
const MAX_DAYS: i64 = 6999;
const MAX_WEEKS: i64 = 999;

impl Notification {
    /// By its meaning: another app may have written "-PT1H30M" for "-PT90M".
    fn key(&self) -> (i64, Result<i64, &str>) {
        (self.kind, parse_duration(&self.trigger).map(Duration::total_seconds).map_err(|_| self.trigger.as_str()))
    }
}

/// The same notifications, whatever their order, repetition and spelling.
pub fn same_notifications(a: &[Notification], b: &[Notification]) -> bool {
    let keys = |list: &[Notification]| list.iter().map(|entry| format!("{:?}", entry.key())).collect::<std::collections::BTreeSet<_>>();
    keys(a) == keys(b)
}

/// A list as Proton's API gives it; `None` where it stands for the calendar's defaults.
pub fn notifications_in(list: &Json) -> Option<Vec<Notification>> {
    Some(list.as_array()?.iter().map(|entry| Notification { kind: entry["Type"].as_i64().unwrap_or(DEVICE), trigger: entry["Trigger"].as_str().unwrap_or("").into() }).collect())
}

pub fn default_notifications(settings: &Json, all_day: bool) -> Vec<Notification> {
    notifications_in(&settings[if all_day { "DefaultFullDayNotifications" } else { "DefaultPartDayNotifications" }]).unwrap_or_default()
}

/// Minutes before the event (negative: after it), as a trigger.
fn before(minutes: i64) -> Duration {
    let total = minutes.abs() * MINUTE;
    Duration { weeks: total / WEEK, days: total % WEEK / DAY, hours: total % DAY / HOUR, minutes: total % HOUR / MINUTE, seconds: 0, negative: minutes >= 0 }
}

/// When an alarm goes off, relative to the start; `None` for one Proton cannot have.
///
/// Calendar.app writes an all-day event's alarm as a moment (9:00 the day before, in UTC). Proton counts it from the
/// event's midnight on the wall clock, so it is read in the local zone and subtracted there: not as instants, which
/// would be an hour off across a clock change.
fn relative_trigger(alarm: &Component, start: &Property, zone: &str) -> Option<Duration> {
    let trigger = alarm.one("trigger")?;
    let all_day = start.is_all_day();
    if trigger.param("type") != Some("date-time") {
        let Value::Duration(duration) = trigger.value else { return None };
        return (!trigger.param("related").is_some_and(|related| related.eq_ignore_ascii_case("end"))).then(|| normalized(duration, all_day));
    }
    if !matches!(trigger.value, Value::DateTime { .. }) {
        return None;
    }
    let at = trigger.instant()?;
    let minutes = if all_day {
        let wall = zones::from_utc(DateTime::from_unix_ms(at), zone)?.to_unix_ms();
        (start.instant()? - wall + 30_000).div_euclid(60_000)
    } else {
        (start.instant()? - at) / 60_000
    };
    Some(normalized(before(minutes), all_day))
}

/// An event's alarms as Proton can store them: relative, before the start, each once, at most ten.
pub fn supported_notifications(event: &Component, zone: &str) -> Vec<Notification> {
    let Some(start) = event.one("dtstart") else { return Vec::new() };
    let mut out: Vec<Notification> = Vec::new();
    let supported = event.components.iter().filter(|component| component.name == "valarm").filter_map(|alarm| {
        let action = alarm.text("action").filter(|action| matches!(*action, "DISPLAY" | "EMAIL" | "AUDIO"))?;
        if alarm.one("duration").is_some() != alarm.one("repeat").is_some() {
            return None;
        }
        let trigger = relative_trigger(alarm, start, zone)?;
        let length = trigger.total_seconds().abs();
        let after = !trigger.negative && if start.is_all_day() { length >= DAY } else { length != 0 };
        let too_long = trigger.minutes > MAX_MINUTES || trigger.hours > MAX_HOURS || trigger.days > MAX_DAYS || trigger.weeks > MAX_WEEKS;
        (!after && !too_long).then(|| Notification { kind: if action == "EMAIL" { EMAIL } else { DEVICE }, trigger: trigger.to_string() })
    });
    for notification in supported.take(MAX_NOTIFICATIONS) {
        if !out.iter().any(|known| known.key() == notification.key()) {
            out.push(notification);
        }
    }
    out
}

/// What to store for the alarms of an event a calendar app sent; `None`: the calendar's defaults. A new event without
/// alarms gets those, an existing one has had its alarms removed.
pub fn decide(event: &Component, settings: &Json, is_new: bool, zone: &str) -> Option<Vec<Notification>> {
    let notifications = supported_notifications(event, zone);
    let all_day = event.one("dtstart").is_some_and(Property::is_all_day);
    if notifications.is_empty() && is_new || same_notifications(&notifications, &default_notifications(settings, all_day)) {
        return None;
    }
    Some(notifications)
}

/// Alarms given as texts (`BEGIN:VALARM … END:VALARM`); one that cannot be read is left out.
pub fn parse_alarms(blocks: &[String]) -> Vec<Component> {
    blocks.iter().filter_map(|block| parse(block.trim()).ok()).filter(|component| component.name == "valarm").collect()
}

/// The alarms in an iCalendar text, as they are written there.
pub fn alarm_blocks(text: &str) -> Vec<String> {
    static FOLD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\r?\n[ \t]").expect("pattern"));
    static BLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?im)^BEGIN:VALARM[ \t]*\r?$(?s:.*?)^END:VALARM[ \t]*\r?$").expect("pattern"));
    let unfolded = FOLD.replace_all(text, "");
    BLOCK.find_iter(&unfolded).map(|block| block.as_str().trim_end_matches('\r').replace("\r\n", "\n").replace('\n', "\r\n")).collect()
}

/// `notifications`: the event's `Notifications` as Proton's API gives them; `settings`: the calendar's. An unreadable
/// trigger is an error, as in Proton's code.
pub fn reminders_of(notifications: &Json, all_day: bool, settings: &Json, title: Option<&str>, own_email: Option<&str>) -> Result<Reminders, crate::ical::IcalError> {
    let has_defaults = !notifications.is_array();
    let list = if has_defaults { &settings[if all_day { "DefaultFullDayNotifications" } else { "DefaultPartDayNotifications" }] } else { notifications };
    let mut alarms = Vec::new();
    for entry in list.as_array().into_iter().flatten() {
        let trigger = parse_duration(entry["Trigger"].as_str().unwrap_or(""))?;
        if let Some(trigger) = through_the_form(trigger, all_day) {
            alarms.push(alarm(trigger, entry["Type"] == 0, title, own_email));
        }
    }
    Ok(Reminders { has_defaults, alarms })
}

/// RFC 5545 wants a DESCRIPTION, and for an email a SUMMARY and an ATTENDEE, which Proton does not store.
fn alarm(trigger: Duration, email: bool, title: Option<&str>, own_email: Option<&str>) -> String {
    let text = || Property::new(Value::Text(title.map(str::trim).filter(|title| !title.is_empty()).unwrap_or("Reminder").into()));
    let mut alarm = Component::new("valarm");
    alarm.set("trigger", Property::new(Value::Duration(trigger)));
    alarm.set("action", Property::new(Value::Text(if email { "EMAIL" } else { "DISPLAY" }.into())));
    alarm.set("description", text());
    if email {
        alarm.set("summary", text());
        if let Some(own) = own_email.filter(|own| !own.is_empty()) {
            alarm.set("attendee", Property::new(Value::Text(format!("mailto:{own}"))));
        }
    }
    serialize(&alarm)
}
