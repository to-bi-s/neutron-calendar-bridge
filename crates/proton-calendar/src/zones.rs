//! Time zones, with the rules and the data Proton's code uses (so that every time means the same instant as in
//! Proton's own apps), and the zone names Proton's API accepts.
//!
//! Upstream: @proton/shared/lib/date/timezone.ts, date/timezoneDatabase.ts; @protontech/timezone-support
//! (WebClients 01c27d31ba); client/src/zones.ts. The data comes from `node compare/zones.mjs`.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, LazyLock, Mutex},
};

use regex::Regex;
use serde::Deserialize;

use crate::{
    ical::{Component, Param, Slot, Value},
    time::{DateTime, MINUTE},
};

struct Zone {
    /// Minutes to add to the wall clock to get UTC (the opposite of the usual sign), per period.
    offsets: Vec<f64>,
    /// Where each period ends (unix ms); the last one has no end.
    untils: Vec<f64>,
}

struct Names {
    /// Zone name → its packed line.
    packed: HashMap<&'static str, &'static str>,
    /// Other name → zone name.
    links: HashMap<&'static str, &'static str>,
    /// Other names, the longest first (in the data's order where equal).
    aliases: Vec<&'static str>,
}

static NAMES: LazyLock<Names> = LazyLock::new(|| {
    let packed = include_str!("../data/zones.txt").lines().filter(|line| !line.starts_with('#')).filter_map(|line| Some((line.split_once('|')?.0, line))).collect();
    let mut links = HashMap::new();
    let mut aliases = Vec::new();
    for (name, alias) in include_str!("../data/zone-links.txt").lines().filter_map(|line| line.split_once('|')) {
        if links.insert(alias, name).is_none() {
            aliases.push(alias);
        }
    }
    aliases.sort_by_key(|alias| std::cmp::Reverse(alias.len()));
    Names { packed, links, aliases }
});

#[derive(Deserialize)]
struct ProtonNames {
    allowed: Vec<String>,
    unsupported: HashMap<String, String>,
    manual: HashMap<String, String>,
}

static PROTON: LazyLock<ProtonNames> = LazyLock::new(|| serde_json::from_str(include_str!("../data/zone-names.json")).expect("zone-names.json"));
static ALLOWED: LazyLock<HashSet<&'static str>> = LazyLock::new(|| PROTON.allowed.iter().map(String::as_str).collect());
static UNPACKED: LazyLock<Mutex<HashMap<&'static str, Arc<Zone>>>> = LazyLock::new(Default::default);

/// The base-60 numbers of the packed data.
fn unpack_number(text: &str) -> f64 {
    let (negative, text) = text.strip_prefix('-').map_or((false, text), |rest| (true, rest));
    let digit = |c: u8| f64::from(match c { b'a'.. => c - 87, b'A'.. => c - 29, _ => c - 48 });
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    let mut out = whole.bytes().fold(0.0, |sum, c| sum * 60.0 + digit(c));
    let mut unit = 1.0;
    for c in fraction.bytes() {
        unit /= 60.0;
        out += digit(c) * unit;
    }
    if negative { -out } else { out }
}

fn canonical(tzid: &str) -> Option<&'static str> {
    let name = NAMES.links.get(tzid).copied().unwrap_or(tzid);
    NAMES.packed.get_key_value(name).map(|(name, _)| *name)
}

fn find(tzid: &str) -> Option<Arc<Zone>> {
    let name = canonical(tzid)?;
    let mut unpacked = UNPACKED.lock().unwrap_or_else(|e| e.into_inner());
    Some(unpacked.entry(name).or_insert_with(|| {
        let fields: Vec<&str> = NAMES.packed[name].split('|').collect();
        let offsets: Vec<f64> = fields[2].split(' ').map(unpack_number).collect();
        let indices: Vec<usize> = fields[3].bytes().map(|c| unpack_number(std::str::from_utf8(&[c]).unwrap_or("0")) as usize).collect();
        let mut until = 0.0;
        let mut untils: Vec<f64> = fields[4].split(' ').take(indices.len()).map(|text| {
            until = (until + unpack_number(text) * 60_000.0 + 0.5).floor();
            until
        }).collect();
        untils.resize(indices.len(), f64::INFINITY);
        if let Some(last) = untils.last_mut() {
            *last = f64::INFINITY;
        }
        Arc::new(Zone { offsets: indices.iter().map(|&index| offsets[index]).collect(), untils })
    }).clone())
}

pub fn exists(tzid: &str) -> bool {
    canonical(tzid).is_some()
}

/// The period a wall-clock time falls in. An hour that occurs twice (clocks going back) is the later one, an
/// hour that does not exist (clocks going forward) moves forward, as in Proton's apps.
fn zoned_index(wall: f64, zone: &Zone) -> usize {
    let last = zone.untils.len() - 1;
    for index in 0..last {
        let next = zone.offsets[index + 1];
        let previous = zone.offsets[index.saturating_sub(1)];
        let mut offset = zone.offsets[index];
        if offset < next {
            offset = next;
        } else if offset > previous {
            offset = previous;
        }
        if wall < zone.untils[index] - offset * MINUTE as f64 {
            return index;
        }
    }
    last
}

/// The instant of a wall-clock time in a zone, as UTC fields; `None` for an unknown zone.
pub fn to_utc(wall: DateTime, tzid: &str) -> Option<DateTime> {
    let zone = find(tzid)?;
    let ms = wall.to_unix_ms();
    Some(DateTime::from_unix_ms((ms as f64 + zone.offsets[zoned_index(ms as f64, &zone)] * MINUTE as f64).trunc() as i64))
}

/// The wall-clock time in a zone of an instant given as UTC fields; `None` for an unknown zone.
pub fn from_utc(utc: DateTime, tzid: &str) -> Option<DateTime> {
    let zone = find(tzid)?;
    let ms = utc.to_unix_ms() as f64;
    let index = zone.untils[..zone.untils.len() - 1].iter().position(|&until| ms < until).unwrap_or(zone.untils.len() - 1);
    Some(DateTime::from_unix_ms((ms - zone.offsets[index] * MINUTE as f64).trunc() as i64))
}

/// Proton's `getSupportedTimezone`: a zone, another name for one, or the strange names Outlook and others write.
fn supported_by_proton(tzid: &str) -> Option<String> {
    if let Some(name) = canonical(tzid) {
        return Some(PROTON.unsupported.get(name).map_or(name, String::as_str).to_string());
    }
    static OFFSET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\((?:UTC|GMT).*\) (.*)$|^(.*) \((?:UTC|GMT).*\)").expect("pattern"));
    let stripped = match OFFSET.captures(tzid) {
        Some(found) => [1, 2].iter().filter_map(|&group| found.get(group)).map(|m| m.as_str()).find(|text| !text.is_empty()).unwrap_or(""),
        None => tzid,
    };
    let lower = stripped.to_lowercase();
    if let Some(zone) = PROTON.manual.get(&lower.replace('.', "")) {
        return Some(zone.clone());
    }
    if let Some(zone) = PROTON.allowed.iter().find(|zone| lower.contains(&zone.to_lowercase())) {
        return Some(zone.clone());
    }
    NAMES.aliases.iter().find(|alias| lower.contains(&alias.to_lowercase())).map(|alias| NAMES.links[alias].to_string())
}

/// The name Proton's API accepts for a zone (0.40.1): a listed one stays as it is, macOS's old names and others are
/// mapped, an unknown one is returned unchanged.
pub fn supported_tzid(tzid: &str) -> String {
    if tzid.is_empty() || ALLOWED.contains(tzid) {
        return tzid.to_string();
    }
    supported_by_proton(tzid).filter(|name| !name.is_empty()).unwrap_or_else(|| tzid.to_string())
}

/// An event with every time (start, end, occurrence, excluded and added dates) in a zone Proton accepts.
pub fn with_supported_zones(mut event: Component) -> Component {
    for name in ["dtstart", "dtend", "recurrence-id", "exdate", "rdate"] {
        let times = match event.properties.get_mut(name) {
            Some(Slot::One(time)) => std::slice::from_mut(time),
            Some(Slot::Many(times)) => times.as_mut_slice(),
            None => continue,
        };
        for time in times {
            if matches!(time.value, Value::DateTime { utc: true, .. }) {
                continue;
            }
            if let Some(tzid) = time.param("tzid").map(supported_tzid) {
                time.params.insert("tzid".into(), Param::Text(tzid));
            }
        }
    }
    event
}

/// This computer's time zone (or the one this program was started with).
pub fn local() -> String {
    if let Some(zone) = std::env::var("TZ").ok().filter(|zone| exists(zone)) {
        return zone;
    }
    iana_time_zone::get_timezone().unwrap_or_else(|_| "UTC".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// client/scripts/zones-test.ts
    #[test]
    fn names_proton_accepts() {
        for (given, accepted, why) in [
            ("Asia/Calcutta", "Asia/Kolkata", "macOS's Asia/Calcutta becomes Asia/Kolkata"),
            ("Asia/Saigon", "Asia/Ho_Chi_Minh", "Asia/Saigon becomes Asia/Ho_Chi_Minh"),
            ("America/Buenos_Aires", "America/Argentina/Buenos_Aires", "America/Buenos_Aires becomes America/Argentina/Buenos_Aires"),
            ("Europe/Kyiv", "Europe/Kiev", "Europe/Kyiv (not on Proton's list yet) becomes Europe/Kiev"),
            ("Europe/Amsterdam", "Europe/Amsterdam", "Europe/Amsterdam is on the list and stays (not Europe/Brussels)"),
            ("America/New_York", "America/New_York", "a listed zone stays"),
            ("Not/A_Zone", "Not/A_Zone", "an unknown zone is left as it is"),
            ("", "", "no zone: nothing to map"),
        ] {
            assert_eq!(supported_tzid(given), accepted, "{why}");
        }
    }

    #[test]
    fn clock_changes() {
        let at = |h, m| DateTime::new(2026, 3, 29, h, m, 0);
        assert_eq!(to_utc(at(2, 30), "Europe/Amsterdam"), Some(DateTime::new(2026, 3, 29, 1, 30, 0)), "an hour that does not exist moves forward");
        assert_eq!(to_utc(DateTime::new(2026, 10, 25, 2, 30, 0), "Europe/Amsterdam"), Some(DateTime::new(2026, 10, 25, 1, 30, 0)), "an hour that occurs twice: the later one");
        assert_eq!(from_utc(DateTime::new(2026, 10, 20, 4, 30, 0), "Asia/Calcutta"), Some(DateTime::new(2026, 10, 20, 10, 0, 0)));
        assert_eq!(to_utc(at(1, 0), "Not/A_Zone"), None);
    }
}
