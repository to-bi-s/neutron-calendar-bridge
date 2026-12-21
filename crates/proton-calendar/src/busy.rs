//! Availability (0.33.2): when an event keeps you busy. Not when it says it does not (TRANSP:TRANSPARENT), is cancelled,
//! or you declined it. The changed occurrences of a series stand in for the ones they replace.
//!
//! Upstream: client/src/busy.ts.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::{
    duration::with_end_from_duration,
    ical::{Component, Property, parse},
    recurrence::{end_instant, first_occurrences, instant, occurrences_between, rule_of},
    time::DAY,
};

/// In unix milliseconds. An all-day period runs from the UTC midnight of its first day to the one after its last day:
/// the dates as written, which the caller puts into the user's zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BusyPeriod {
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    /// Only perhaps busy: you answered Maybe, or the event itself is tentative.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tentative: bool,
}

fn says(event: &Component, property: &str, word: &str) -> bool {
    event.text(property).is_some_and(|text| text.eq_ignore_ascii_case(word))
}

fn answered(event: &Component, own: &HashSet<String>, answer: &str) -> bool {
    event.many("attendee").iter().any(|guest| {
        let email = guest.text().unwrap_or("").to_lowercase();
        own.contains(email.strip_prefix("mailto:").unwrap_or(&email)) && guest.param("partstat").is_some_and(|partstat| partstat.eq_ignore_ascii_case(answer))
    })
}

fn is_busy(event: &Component, own: &HashSet<String>) -> bool {
    event.one("dtstart").is_some() && !says(event, "transp", "TRANSPARENT") && !says(event, "status", "CANCELLED") && !answered(event, own, "DECLINED")
}

fn is_tentative(event: &Component, own: &HashSet<String>) -> bool {
    says(event, "status", "TENTATIVE") || answered(event, own, "TENTATIVE")
}

/// The events in an iCalendar text (one, or a calendar with several), each with an end.
pub(crate) fn events_in(text: &str) -> Result<Vec<Component>, String> {
    let calendar = parse(&text.replace("\r\n", "\n").replace('\n', "\r\n")).map_err(|error| error.0)?;
    if calendar.is_event() {
        return Ok(vec![with_end_from_duration(calendar)]);
    }
    Ok(calendar.components.into_iter().filter(Component::is_event).map(with_end_from_duration).collect())
}

/// The busy periods of an event or a series (with its changed occurrences) between `from` and `to` (unix ms).
pub fn busy_periods(text: &str, from: i64, to: i64, own_emails: &[String]) -> Result<Vec<BusyPeriod>, String> {
    let own: HashSet<String> = own_emails.iter().map(|email| email.to_lowercase()).collect();
    let (exceptions, masters): (Vec<Component>, Vec<Component>) = events_in(text)?.into_iter().partition(|event| event.one("recurrence-id").is_some());
    let replaced: HashSet<i64> = exceptions.iter().filter_map(|event| event.one("recurrence-id").and_then(Property::instant)).collect();
    let in_window = |period: &BusyPeriod| period.start < to && period.end > from;
    let mut periods = Vec::new();
    for event in exceptions.iter().chain(&masters).filter(|event| is_busy(event, &own)) {
        let Some(dtstart) = event.one("dtstart") else { continue };
        let all_day = dtstart.is_all_day();
        let tentative = is_tentative(event, &own);
        if event.one("recurrence-id").is_some() || rule_of(event).is_none() {
            let start = instant(dtstart)?;
            let end = if event.one("dtend").is_some() { end_instant(event)? } else { start };
            periods.push(BusyPeriod { start, end: end.max(if all_day { start + DAY } else { start }), all_day, tentative });
            continue;
        }
        periods.extend(occurrences_between(event, from, to)?.into_iter().filter(|occurrence| !replaced.contains(&occurrence.start)).map(|occurrence| BusyPeriod {
            start: occurrence.start,
            end: if all_day { occurrence.end + DAY } else { occurrence.end.max(occurrence.start) },
            all_day,
            tentative,
        }));
    }
    periods.retain(in_window);
    Ok(periods)
}

fn merged(periods: impl Iterator<Item = BusyPeriod>, from: i64, to: i64) -> Vec<BusyPeriod> {
    let mut periods: Vec<BusyPeriod> = periods.map(|period| BusyPeriod { start: period.start.max(from), end: period.end.min(to), ..period }).filter(|period| period.end > period.start).collect();
    periods.sort_by_key(|period| (period.start, period.end));
    let mut out: Vec<BusyPeriod> = Vec::new();
    for period in periods {
        match out.last_mut().filter(|last| period.start <= last.end) {
            Some(last) => {
                last.end = last.end.max(period.end);
                last.all_day &= period.all_day;
            }
            None => out.push(period),
        }
    }
    out
}

/// Sorted, cut to the window, overlapping and touching periods made one. Busy and perhaps busy stay apart, and busy
/// wins where they overlap.
pub fn merge_busy_periods(periods: &[BusyPeriod], from: i64, to: i64) -> Vec<BusyPeriod> {
    let of = |tentative: bool| merged(periods.iter().copied().filter(move |period| period.tentative == tentative), from, to);
    let mut busy = of(false);
    let mut pieces = of(true);
    for block in &busy {
        pieces = pieces.into_iter().flat_map(|piece| {
            if block.end <= piece.start || block.start >= piece.end {
                return vec![piece];
            }
            let before = (block.start > piece.start).then_some(BusyPeriod { end: block.start, ..piece });
            let after = (block.end < piece.end).then_some(BusyPeriod { start: block.end, ..piece });
            before.into_iter().chain(after).collect()
        }).collect();
    }
    busy.append(&mut pieces);
    busy.sort_by_key(|period| (period.start, period.end));
    busy
}

/// When the last occurrence of a series with a COUNT ends, in wall-clock time written as UTC (callers leave a day's
/// room). `None` without a COUNT, with one too large to go through, or for a rule that cannot be followed.
pub fn series_last_end(event: &Component) -> Option<i64> {
    let start = event.one("dtstart")?;
    let count = rule_of(event)?.count.filter(|&count| count <= 5000)?;
    if count == 0 {
        return start.instant();
    }
    first_occurrences(event, usize::try_from(count).ok()?).ok()?.last().map(|last| last.local_end)
}
