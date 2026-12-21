//! Time zones as iCalendar describes them (VTIMEZONE), with the rules in force in a year: "last Sunday of March".
//!
//! Upstream: src/main/vtimezone.ts.

use std::{collections::HashMap, sync::{LazyLock, Mutex}};

use proton_calendar::{time::{DAY, Date, DateTime, MINUTE, days_in_month}, zones};

const WEEKDAYS: [&str; 7] = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"];

/// The zone's distance from UTC at a moment, in minutes.
fn offset(zone: &str, at: i64) -> Option<i64> {
    let at = at.div_euclid(1000) * 1000;
    Some((zones::from_utc(DateTime::from_unix_ms(at), zone)?.to_unix_ms() - at) / MINUTE)
}

struct Change {
    /// The first moment of the new offset.
    at: i64,
    from: i64,
    to: i64,
}

fn changes_in(zone: &str, year: i64) -> Option<Vec<Change>> {
    let (start, end) = (DateTime::new(year, 1, 1, 0, 0, 0).to_unix_ms(), DateTime::new(year + 1, 1, 1, 0, 0, 0).to_unix_ms());
    let mut changes = Vec::new();
    let (mut before, mut known) = (start, offset(zone, start)?);
    while before < end {
        let day = before + DAY;
        let now = offset(zone, day)?;
        if now != known {
            let (mut low, mut high) = (before, day);
            while high - low > MINUTE {
                let middle = low + (high - low) / (2 * MINUTE) * MINUTE;
                if offset(zone, middle)? == known { low = middle } else { high = middle }
            }
            changes.push(Change { at: high, from: known, to: now });
            known = now;
        }
        before = day;
    }
    Some(changes)
}

fn offset_text(minutes: i64) -> String {
    format!("{}{:02}{:02}", if minutes < 0 { '-' } else { '+' }, minutes.abs() / 60, minutes.abs() % 60)
}

fn weekday(date: Date) -> i64 {
    (date.midnight().to_unix_ms().div_euclid(DAY) + 4).rem_euclid(7)
}

/// The day of a month that is its `nth` such weekday (-1: the last one).
fn nth_weekday(year: i64, month: i64, nth: i64, wanted: i64) -> i64 {
    if nth < 0 {
        let last = days_in_month(month, year);
        return last - (weekday(Date::new(year, month, last)) - wanted + 7) % 7;
    }
    1 + (wanted - weekday(Date::new(year, month, 1)) + 7) % 7 + (nth - 1) * 7
}

/// One side of a change. `yearly`: as a rule since 1970; otherwise from that moment on.
fn observance(change: &Change, yearly: bool) -> Vec<String> {
    // It starts at the wall-clock time just before the switch.
    let local = DateTime::from_unix_ms(change.at + change.from * MINUTE);
    let Date { year, month, day } = local.date;
    let kind = if change.to > change.from { "DAYLIGHT" } else { "STANDARD" };
    let mut lines = vec![format!("BEGIN:{kind}")];
    let start = |year: i64, day: i64| format!("DTSTART:{year:04}{month:02}{day:02}T{:02}{:02}00", local.hours, local.minutes);
    if yearly {
        let on = weekday(local.date);
        let nth = if day + 7 > days_in_month(month, year) { -1 } else { (day + 6) / 7 };
        lines.push(start(1970, nth_weekday(1970, month, nth, on)));
        lines.push(format!("RRULE:FREQ=YEARLY;BYMONTH={month};BYDAY={nth}{}", WEEKDAYS[on as usize]));
    } else {
        lines.push(start(year, day));
    }
    lines.extend([format!("TZOFFSETFROM:{}", offset_text(change.from)), format!("TZOFFSETTO:{}", offset_text(change.to)), format!("END:{kind}")]);
    lines
}

/// The zone's lines with the rules of `year`; `None` for UTC and a zone nobody knows.
pub fn vtimezone_lines(zone: &str, year: i64) -> Option<Vec<String>> {
    type Known = HashMap<(String, i64), Option<Vec<String>>>;
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    if matches!(zone, "" | "UTC" | "Etc/UTC") || !zones::exists(zone) {
        return None;
    }
    let key = (zone.to_string(), year);
    if let Some(lines) = KNOWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(&key) {
        return lines.clone();
    }
    let lines = built(zone, year);
    KNOWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(key, lines.clone());
    lines
}

fn built(zone: &str, year: i64) -> Option<Vec<String>> {
    let changes = changes_in(zone, year)?;
    let fixed = |minutes: i64| ["BEGIN:STANDARD".into(), "DTSTART:19700101T000000".into(), format!("TZOFFSETFROM:{}", offset_text(minutes)), format!("TZOFFSETTO:{}", offset_text(minutes)), "END:STANDARD".into()];
    let mut lines = vec!["BEGIN:VTIMEZONE".to_string(), format!("TZID:{zone}")];
    let (daylight, standard): (Vec<&Change>, Vec<&Change>) = changes.iter().partition(|change| change.to > change.from);
    match (daylight.as_slice(), standard.as_slice()) {
        ([], []) => lines.extend(fixed(offset(zone, DateTime::new(year, 1, 1, 0, 0, 0).to_unix_ms())?)),
        ([to_daylight], [to_standard]) => {
            lines.extend(observance(to_standard, true));
            lines.extend(observance(to_daylight, true));
        }
        // An unusual year (the rules changed in it): the offsets seen are pinned from then on.
        _ => {
            lines.extend(fixed(changes[0].from));
            changes.iter().for_each(|change| lines.extend(observance(change, false)));
        }
    }
    lines.push("END:VTIMEZONE".into());
    Some(lines)
}

/// The current year, in UTC.
pub fn this_year() -> i64 {
    DateTime::from_unix_ms(crate::now_ms()).date.year
}
