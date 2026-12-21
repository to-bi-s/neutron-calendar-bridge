//! Events written with DURATION instead of DTEND (0.40): Proton stores only DTEND, and its own code takes a missing one
//! for no length at all. So every event a calendar app sends gets its DTEND here.
//!
//! RFC 5545 3.3.6: weeks and days are nominal (the same wall-clock time on a later day, also across a clock change),
//! hours, minutes and seconds are elapsed time. An all-day event counts whole days only.
//!
//! Upstream: client/src/duration.ts.

use crate::{ical::{Component, Property, Value}, time::{DAY, DateTime, SECOND}, zones};

pub fn with_end_from_duration(mut event: Component) -> Component {
    if event.one("dtend").is_some() {
        return event;
    }
    let (Some(start), Some(Value::Duration(duration))) = (event.one("dtstart").cloned(), event.one("duration").map(|property| property.value.clone())) else { return event };
    let sign = if duration.negative { -1 } else { 1 };
    let days = sign * (duration.weeks * 7 + duration.days);
    let exact = sign * ((duration.hours * 60 + duration.minutes) * 60 + duration.seconds) * SECOND;
    let end = match start.value {
        Value::Date(date) => {
            let end = DateTime::from_unix_ms(date.midnight().to_unix_ms() + days.max(1) * DAY);
            Property::new(Value::Date(end.date)).with("type", "date")
        }
        Value::DateTime { at, utc } => {
            let after_days = at.to_unix_ms() + days * DAY;
            let zone = start.param("tzid").filter(|zone| !utc && !matches!(*zone, "" | "UTC" | "Etc/UTC" | "Z"));
            let in_zone = zone.and_then(|zone| {
                let end = zones::to_utc(DateTime::from_unix_ms(after_days), zone)?.to_unix_ms() + exact;
                let wall = zones::from_utc(DateTime::from_unix_ms(end), zone)?;
                // Read back as another instant (the hour that occurs twice): written in UTC, which is never ambiguous.
                Some((wall.to_unix_ms(), (zones::to_utc(wall, zone)?.to_unix_ms() != end).then_some(end)))
            });
            match in_zone {
                Some((_, Some(end))) => Property::new(Value::DateTime { at: DateTime::from_unix_ms(end), utc: true }),
                other => {
                    let end = other.map_or(after_days + exact, |(wall, _)| wall);
                    // (a negative length: none)
                    Property { value: Value::DateTime { at: DateTime::from_unix_ms(end.max(at.to_unix_ms())), utc }, params: start.params }
                }
            }
        }
        _ => return event,
    };
    event.properties.shift_remove("duration");
    event.set("dtend", end);
    event
}
