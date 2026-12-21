//! Repeating events: their occurrences, and whether two rules mean the same.
//!
//! Upstream: @proton/shared/lib/calendar/recurrence/{recurring,rruleEqual,rruleSubset,rruleWkst}.ts, exdate.ts
//! (WebClients 01c27d31ba).

mod iterator;

use std::collections::HashSet;

use crate::{
    ical::{Component, Property, Recur, Value},
    time::{DAY, DateTime},
    zones,
};
use iterator::Occurrences;

/// One occurrence. The "local" times are wall-clock times, written as if they were UTC (unix ms).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Occurrence {
    pub local_start: i64,
    pub local_end: i64,
    pub start: i64,
    /// The last day's start for an all-day event.
    pub end: i64,
    pub number: i64,
}

type R<T> = Result<T, String>;

pub(crate) fn instant(property: &Property) -> R<i64> {
    property.instant().ok_or_else(|| format!("Unknown timezone {}", property.param("tzid").unwrap_or("")))
}

/// The fields of a date or time as if they were UTC.
fn wall(property: &Property) -> Option<i64> {
    fields(&property.value).map(DateTime::to_unix_ms)
}

fn fields(value: &Value) -> Option<DateTime> {
    match value {
        Value::Date(date) => Some(date.midnight()),
        Value::DateTime { at, .. } => Some(*at),
        _ => None,
    }
}

/// When an event ends (exclusive): its DTEND, a day after an all-day start, else its start.
pub(crate) fn end_instant(event: &Component) -> R<i64> {
    let start = event.one("dtstart").ok_or("no start")?;
    match event.one("dtend") {
        Some(end) => instant(end),
        None if start.is_all_day() => Ok(instant(start)? + DAY),
        None => instant(start),
    }
}

struct Series {
    rule: Recur,
    wall_start: DateTime,
    start: i64,
    all_day: bool,
    /// Days for an all-day event, else milliseconds.
    duration: i64,
    excluded: HashSet<i64>,
    start_zone: Option<String>,
    end_zone: Option<String>,
}

fn zone_of(property: &Property) -> Option<String> {
    property.zone().map(str::to_string)
}

pub(crate) fn rule_of(event: &Component) -> Option<&Recur> {
    match &event.one("rrule")?.value {
        Value::Recur(rule) => Some(rule),
        _ => None,
    }
}

impl Series {
    fn new(event: &Component) -> R<Self> {
        let dtstart = event.one("dtstart").ok_or("no start")?;
        let all_day = dtstart.is_all_day();
        let start = instant(dtstart)?;
        let end = end_instant(event)?;
        // Without a rule there is one occurrence.
        let mut rule = rule_of(event).cloned().unwrap_or(Recur { freq: Some("DAILY".into()), count: Some(1), ..Default::default() });
        let start_zone = zone_of(dtstart);
        // The iterator runs on wall-clock time, so the rule's end (in UTC) is turned into that as well.
        if let (Some(until), Some(zone)) = (rule.until.as_ref().and_then(fields), &start_zone) {
            let at = zones::from_utc(DateTime::from_unix_ms(until.to_unix_ms()), zone).ok_or_else(|| format!("Unknown timezone {zone}"))?;
            rule.until = Some(Value::DateTime { at, utc: true });
        }
        Ok(Series {
            rule,
            wall_start: fields(&dtstart.value).ok_or("no start")?,
            start,
            all_day,
            duration: if all_day { ((end - DAY).max(start) - start).div_euclid(DAY) } else { (end - start).max(0) },
            excluded: event.many("exdate").iter().filter_map(wall).collect(),
            end_zone: event.one("dtend").map_or_else(|| start_zone.clone(), zone_of),
            start_zone,
        })
    }

    fn occurrence(&self, local_start: i64, number: i64) -> R<Occurrence> {
        if self.all_day {
            let end = local_start + self.duration * DAY;
            return Ok(Occurrence { local_start, local_end: end, start: local_start, end, number });
        }
        let end_on_start_clock = local_start + self.duration;
        let (Some(start_zone), Some(end_zone)) = (&self.start_zone, &self.end_zone) else {
            return Ok(Occurrence { local_start, local_end: end_on_start_clock, start: local_start, end: end_on_start_clock, number });
        };
        let unknown = || "Unknown timezone".to_string();
        let to_utc = |wall: i64| zones::to_utc(DateTime::from_unix_ms(wall), start_zone).ok_or_else(unknown);
        let end = to_utc(end_on_start_clock)?;
        Ok(Occurrence { local_start, local_end: zones::from_utc(end, end_zone).ok_or_else(unknown)?.to_unix_ms(), start: to_utc(local_start)?.to_unix_ms(), end: end.to_unix_ms(), number })
    }

    /// Goes through the occurrences until `each` has enough. A rule that cannot be followed has none (Proton's app
    /// shows such an event once, or not at all).
    fn walk(&self, mut each: impl FnMut(Occurrence) -> bool) -> R<bool> {
        let mut iterator = match Occurrences::new(&self.rule, self.wall_start, self.all_day) {
            Ok(iterator) => iterator,
            Err(error) => {
                log::debug!("[recurrence] {error}");
                return Ok(false);
            }
        };
        loop {
            let next = match iterator.next() {
                Ok(Some(next)) => next.to_unix_ms(),
                Ok(None) => return Ok(true),
                Err(error) => {
                    log::debug!("[recurrence] {error}");
                    return Ok(false);
                }
            };
            if !self.excluded.contains(&next) && !each(self.occurrence(next, iterator.number)?) {
                return Ok(true);
            }
        }
    }
}

/// How far around the asked time the occurrences are followed (a long event may reach into it).
const YEAR: i64 = 365 * DAY;

/// The occurrences that overlap or touch a span of time (unix ms, both ends included).
pub fn occurrences_between(event: &Component, from: i64, to: i64) -> R<Vec<Occurrence>> {
    if rule_of(event).is_some_and(|rule| rule.count == Some(0)) {
        return Ok(Vec::new());
    }
    let series = Series::new(event)?;
    if series.start > to {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    let followed = series.walk(|occurrence| {
        if occurrence.start > to + YEAR {
            return false;
        }
        if occurrence.start <= to && occurrence.end >= from {
            found.push(occurrence);
        }
        true
    })?;
    Ok(if followed { found } else { Vec::new() })
}

/// The first occurrences, at most `count`.
pub fn first_occurrences(event: &Component, count: usize) -> R<Vec<Occurrence>> {
    if count == 0 || rule_of(event).is_some_and(|rule| rule.count == Some(0)) {
        return Ok(Vec::new());
    }
    let series = Series::new(event)?;
    let mut found: Vec<Occurrence> = Vec::new();
    // (only the wall-clock times count here: an hour that does not exist is no reason to fail)
    series.walk(|occurrence| {
        let local_end = if series.all_day { occurrence.local_end } else { occurrence.local_start + series.duration };
        found.push(Occurrence { local_end, ..occurrence });
        found.len() < count
    })?;
    Ok(found)
}

/// Whether `at` (unix ms) is when an occurrence starts.
pub fn is_occurrence(event: &Component, at: i64) -> R<bool> {
    Ok(occurrences_between(event, at, at)?.len() == 1)
}

/// A rule without what says nothing: an interval of 1, the weekday a weekly rule starts on anyway …
fn normalized(rule: &Recur, ignore_week_start: bool) -> Recur {
    let mut rule = rule.clone();
    let single = |rule: &Recur, part: &str| rule.parts.get(part).is_some_and(|values| values.len() == 1);
    rule.count = rule.count.filter(|&count| count != 1);
    rule.interval = rule.interval.filter(|&interval| interval > 1);
    match rule.freq.as_deref() {
        Some("WEEKLY") if single(&rule, "byday") => drop(rule.parts.shift_remove("byday")),
        Some("MONTHLY") if single(&rule, "bymonthday") => drop(rule.parts.shift_remove("bymonthday")),
        Some("YEARLY") if single(&rule, "byday") && single(&rule, "bymonth") => {
            rule.parts.shift_remove("byday");
            rule.parts.shift_remove("bymonth");
        }
        _ => {}
    }
    let matters = rule.freq.as_deref() == Some("WEEKLY") && rule.interval.is_some() && rule.parts.contains_key("byday") || rule.freq.as_deref() == Some("YEARLY") && rule.parts.contains_key("byweekno");
    rule.wkst = rule.wkst.filter(|day| matters && !ignore_week_start && day != "MO");
    rule
}

/// Two rules that mean the same, however they are written.
pub fn same_rule(old: Option<&Recur>, new: Option<&Recur>, ignore_week_start: bool) -> bool {
    let (Some(old_rule), Some(new_rule)) = (old, new) else { return old.is_none() && new.is_none() };
    let (old, new) = (normalized(old_rule, ignore_week_start), normalized(new_rule, ignore_week_start));
    let day = |rule: &Recur| rule.until.as_ref().and_then(fields).map(|until| until.to_unix_ms().div_euclid(DAY));
    let positions = |rule: &Recur| rule.parts.get("bysetpos").cloned();
    let parts = |rule: &Recur| {
        let mut parts: Vec<(String, Vec<String>)> = rule.parts.iter().filter(|(name, _)| *name != "bysetpos").map(|(name, values)| {
            let mut values: Vec<String> = values.iter().map(|value| format!("{value:?}")).collect();
            values.sort();
            (name.clone(), values)
        }).collect();
        parts.sort();
        parts
    };
    old.freq == new.freq && old.count == new.count && old.interval == new.interval && old.wkst == new.wkst && day(old_rule) == day(new_rule) && positions(&old) == positions(&new) && parts(&old) == parts(&new)
}

/// Every occurrence of the new event's rule is one of the old event's (checked on the first ten, as Proton does).
pub fn is_rule_subset(new: &Component, old: &Component) -> R<bool> {
    let (new_rule, old_rule) = (rule_of(new), rule_of(old));
    let same = same_rule(new_rule, old_rule, false);
    let (Some(new_rule), Some(old_rule)) = (new_rule, old_rule) else { return Ok(same) };
    if same {
        return Ok(true);
    }
    let ends = |rule: &Recur| rule.count.is_some_and(|count| count != 0) || rule.until.is_some();
    if !ends(new_rule) && ends(old_rule) {
        return Ok(false);
    }
    let first = if let Some(until) = new_rule.until.as_ref().and_then(fields) {
        let start = instant(new.one("dtstart").ok_or("no start")?)?;
        occurrences_between(new, start, until.to_unix_ms())?.into_iter().take(10).collect()
    } else {
        first_occurrences(new, new_rule.count.filter(|&count| count != 0).map_or(10, |count| count.clamp(0, 10) as usize))?
    };
    let old_start = old.one("dtstart").ok_or("no start")?;
    for occurrence in first {
        let start = match old_start.zone() {
            Some(zone) if !old_start.is_all_day() => zones::to_utc(DateTime::from_unix_ms(occurrence.local_start), zone).ok_or("Unknown timezone")?.to_unix_ms(),
            _ => occurrence.local_start,
        };
        if occurrences_between(old, start, start)?.is_empty() {
            return Ok(false);
        }
    }
    Ok(true)
}
