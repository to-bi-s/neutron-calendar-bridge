//! Events as iCalendar text, worked on line by line: what calendar apps are served, and what is put back into (or taken
//! out of) what they send. Byte for byte as 1.0.x writes it: a different text would make every calendar app load every
//! event again.
//!
//! - Video links: typing "Proton Meet" or "Zoom" as the place asks for a room. The link becomes the place, Proton's join
//!   block goes into the description (guests see it in Proton's emails) and Proton's two conference properties are added.
//!   Calendar apps drop properties they do not know, so those are put back into every save.
//! - Thunderbird's alert state (dismissed, snoozed), which it keeps in the event itself and Proton does not store.
//!
//! Upstream: src/main/{sync-utils,video-links,alarm-state}.ts.

use std::sync::LazyLock;

use indexmap::IndexMap;
use proton_calendar::{
    events::incoming,
    ical::{Component, Property, Value},
    time::{Date, DateTime},
    video::{Conference, PROVIDER_PROTON_MEET, conference_in_text, description_without_conference},
    zones,
};
use regex::Regex;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::{mirror::EventRecord, now_ms};

pub fn sha256(text: &str) -> String {
    hex::encode(Sha256::digest(text))
}

/// The text's lines without their ends, folded ones joined.
pub fn unfolded_lines(ics: &str) -> Vec<String> {
    unfold(ics).split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line).to_string()).collect()
}

pub fn unfold(ics: &str) -> String {
    ics.replace("\r\n ", "").replace("\r\n\t", "").replace("\n ", "").replace("\n\t", "")
}

/// Cuts a long line: `first` characters, then `next` in each further piece. 1.0.x counts as JavaScript does, in UTF-16
/// units (and tears an emoji apart that lies on the cut; here it goes to the next line whole).
fn folded(line: &str, first: usize, next: usize) -> String {
    let mut out = String::with_capacity(line.len() + 8);
    let (mut room, mut used) = (first, 0);
    for c in line.chars() {
        if used + c.len_utf16() > room {
            out.push_str("\r\n ");
            (room, used) = (next, 0);
        }
        out.push(c);
        used += c.len_utf16();
    }
    out
}

pub fn escaped(text: &str) -> String {
    text.replace('\\', r"\\").replace("\r\n", r"\n").replace('\n', r"\n").replace(',', r"\,").replace(';', r"\;")
}

fn unescaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        match (c, rest.peek()) {
            ('\\', Some('n' | 'N')) => {
                rest.next();
                out.push('\n');
            }
            ('\\', Some(&next @ (',' | ';' | '\\'))) => {
                rest.next();
                out.push(next);
            }
            _ => out.push(c),
        }
    }
    out
}

/// `line` is the property `name` (any case, with or without parameters).
pub fn is_property(line: &str, name: &str) -> bool {
    line.get(..name.len()).is_some_and(|start| start.eq_ignore_ascii_case(name)) && line[name.len()..].starts_with([';', ':'])
}

pub fn is_line(line: &str, text: &str) -> bool {
    line.trim_end().eq_ignore_ascii_case(text)
}

/// What follows the first ":".
fn after_colon(line: &str) -> &str {
    line.split_once(':').map_or("", |(_, value)| value)
}

// ── An event in parts ──────────────────────────────────────────────────────────

/// A VEVENT's lines, unfolded.
struct Block {
    /// Its RECURRENCE-ID as written; "" for the main event.
    key: String,
    lines: Vec<String>,
}

struct Parts {
    head: Vec<String>,
    blocks: Vec<Block>,
    tail: Vec<String>,
}

/// Goes through a VEVENT's lines and says of each whether it is the event's own, not an alarm's inside it.
fn with_own(lines: &[String]) -> impl Iterator<Item = (&String, bool)> {
    let mut depth = 0;
    lines.iter().map(move |line| {
        if is_line(line, "BEGIN:VALARM") {
            depth += 1;
        }
        let own = depth == 0;
        if is_line(line, "END:VALARM") {
            depth -= 1;
        }
        (line, own)
    })
}

impl Block {
    fn own(&self) -> impl Iterator<Item = &String> {
        with_own(&self.lines).filter(|(_, own)| *own).map(|(line, _)| line)
    }

    fn value(&self, name: &str) -> Option<String> {
        self.own().find(|line| is_property(line, name)).map(|line| unescaped(after_colon(line)))
    }

    /// Its conference lines that say something (the empty ones that mark a removed link do not count).
    fn conference_lines(&self) -> Vec<String> {
        self.own().filter(|line| is_conference_line(line) && !after_colon(line).trim().is_empty()).cloned().collect()
    }

    /// Rewrites the event's own lines: `change` gives a line's replacement, or `None` to keep it. `added` go before its end.
    fn rewrite(&mut self, mut change: impl FnMut(&str) -> Option<Vec<String>>, added: impl FnOnce() -> Vec<String>) {
        let mut next = Vec::with_capacity(self.lines.len() + 2);
        let end = self.lines.pop();
        for (line, own) in with_own(&self.lines) {
            match if own { change(line) } else { None } {
                Some(lines) => next.extend(lines),
                None => next.push(line.clone()),
            }
        }
        next.extend(added());
        next.extend(end);
        self.lines = next;
    }

    /// Gives the event one `name` line with this value, in the place of the one(s) it has.
    fn set(&mut self, name: &str, value: &str) {
        let done = std::cell::Cell::new(false);
        let line = format!("{name}:{}", escaped(value));
        self.rewrite(
            |known| is_property(known, name).then(|| if done.replace(true) { Vec::new() } else { vec![line.clone()] }),
            || if done.get() { Vec::new() } else { vec![line.clone()] },
        );
    }
}

impl Parts {
    fn of(ics: &str) -> Self {
        let mut parts = Parts { head: Vec::new(), blocks: Vec::new(), tail: Vec::new() };
        let mut current: Option<Vec<String>> = None;
        let mut seen = false;
        for line in unfolded_lines(ics) {
            if is_line(&line, "BEGIN:VEVENT") {
                current = Some(vec![line]);
                seen = true;
            } else if let Some(lines) = &mut current {
                let ends = is_line(&line, "END:VEVENT");
                lines.push(line);
                if ends {
                    let mut block = Block { key: String::new(), lines: current.take().unwrap_or_default() };
                    let key = block.own().find(|line| is_property(line, "RECURRENCE-ID")).map(|line| after_colon(line).trim().to_string());
                    block.key = key.unwrap_or_default();
                    parts.blocks.push(block);
                }
            } else if seen {
                parts.tail.push(line);
            } else {
                parts.head.push(line);
            }
        }
        parts
    }

    fn text(&self) -> String {
        let lines = self.head.iter().chain(self.blocks.iter().flat_map(|block| &block.lines)).chain(&self.tail);
        let mut out = String::new();
        for line in lines.filter(|line| !line.is_empty()) {
            out.push_str(&folded(line, 75, 74));
            out.push_str("\r\n");
        }
        if out.is_empty() { "\r\n".into() } else { out }
    }
}

// ── Video links ────────────────────────────────────────────────────────────────

fn is_conference_line(line: &str) -> bool {
    is_property(line, "X-PM-CONFERENCE-ID") || is_property(line, "X-PM-CONFERENCE-URL")
}

pub fn provider_name(provider: u8) -> &'static str {
    if provider == PROVIDER_PROTON_MEET { "Proton Meet" } else { "Zoom" }
}

/// Proton's two conference properties, as served (not folded).
pub fn conference_lines(conference: Option<&Conference>) -> Vec<String> {
    conference.map(|conference| {
        let param = |name: &str, value: &Option<String>| value.as_deref().filter(|value| !value.is_empty()).map_or(String::new(), |value| format!(";{name}=\"{}\"", value.replace('"', "")));
        vec![
            format!("X-PM-CONFERENCE-ID;X-PM-PROVIDER={}:{}", conference.provider, conference.id),
            format!("X-PM-CONFERENCE-URL{}{}:{}", param("X-PM-PASSWORD", &conference.password), param("X-PM-HOST", &conference.host), conference.url),
        ]
    }).unwrap_or_default()
}

/// The conference written in the first event.
pub fn conference_of_ics(ics: &str) -> Option<Conference> {
    let block = Parts::of(ics).blocks.into_iter().next()?;
    conference_in_text(&block.own().cloned().collect::<Vec<_>>().join("\r\n"))
}

pub struct Summary {
    pub location: String,
    pub title: String,
    pub has_conference: bool,
}

fn summary(block: &Block) -> Summary {
    Summary { location: block.value("LOCATION").unwrap_or_default(), title: block.value("SUMMARY").unwrap_or_default(), has_conference: block.conference_lines().len() == 2 }
}

/// The first event's place and title: what a request for a room is read from.
pub fn first_event(ics: &str) -> Option<Summary> {
    Parts::of(ics).blocks.first().map(summary)
}

/// The main event (else the first): its title names a series' room.
pub fn main_event(ics: &str) -> Option<Summary> {
    let parts = Parts::of(ics);
    parts.blocks.iter().find(|block| block.key.is_empty()).or(parts.blocks.first()).map(summary)
}

/// The room in every event that has none yet: its link as the place, its block in the description, its properties.
pub fn with_video_link(ics: &str, conference: &Conference, describe: impl Fn(&str) -> String) -> String {
    let mut parts = Parts::of(ics);
    for block in parts.blocks.iter_mut().filter(|block| block.conference_lines().is_empty()) {
        let description = describe(&block.value("DESCRIPTION").unwrap_or_default());
        block.rewrite(|line| is_conference_line(line).then(Vec::new), Vec::new); // (the mark of a removed one)
        block.set("LOCATION", &conference.url);
        block.set("DESCRIPTION", &description);
        block.rewrite(|_| None, || conference_lines(Some(conference)));
    }
    parts.text()
}

/// Puts the conference lines of the stored version back into every event that lacks them. An occurrence the stored version
/// knows keeps what it had there; a new one takes the main event's.
pub fn restore_conference_lines(ics: &str, stored: Option<&str>) -> String {
    let Some(stored) = stored.map(Parts::of) else { return ics.into() };
    let known: IndexMap<String, Vec<String>> = stored.blocks.iter().map(|block| (block.key.clone(), block.conference_lines())).collect();
    let of_main = known.get("").cloned().unwrap_or_default();
    let mut parts = Parts::of(ics);
    let mut changed = false;
    for block in parts.blocks.iter_mut().filter(|block| block.conference_lines().is_empty()) {
        let lines = known.get(&block.key).unwrap_or(&of_main);
        if lines.len() == 2 {
            block.rewrite(|_| None, || lines.clone());
            changed = true;
        }
    }
    if changed { parts.text() } else { ics.into() }
}

/// The first event says "the link was taken off": conference properties, all empty.
pub fn has_conference_removal(ics: &str) -> bool {
    let parts = Parts::of(ics);
    let lines: Vec<&String> = parts.blocks.first().map(|block| block.own().filter(|line| is_conference_line(line)).collect()).unwrap_or_default();
    !lines.is_empty() && lines.iter().all(|line| after_colon(line).trim().is_empty())
}

/// Takes the link off every event: the mark instead of its conference lines, and Proton's block out of the description.
pub fn with_conference_removed(ics: &str) -> String {
    let mut parts = Parts::of(ics);
    for block in &mut parts.blocks {
        block.rewrite(
            |line| {
                if is_conference_line(line) {
                    return Some(Vec::new());
                }
                is_property(line, "DESCRIPTION").then(|| {
                    let description = description_without_conference(&unescaped(after_colon(line)));
                    if description.trim().is_empty() { Vec::new() } else { vec![format!("DESCRIPTION:{}", escaped(&description))] }
                })
            },
            || vec!["X-PM-CONFERENCE-ID:".into(), "X-PM-CONFERENCE-URL:".into()],
        );
    }
    parts.text()
}

/// Without the places that are exactly this link (one taken off in Proton that an app's older copy still shows).
pub fn without_location(ics: &str, url: &str) -> String {
    let mut parts = Parts::of(ics);
    for block in &mut parts.blocks {
        block.rewrite(|line| (is_property(line, "LOCATION") && unescaped(after_colon(line)).trim() == url.trim()).then(Vec::new), Vec::new);
    }
    parts.text()
}

pub fn with_location(ics: &str, place: &str) -> String {
    let mut parts = Parts::of(ics);
    parts.blocks.iter_mut().for_each(|block| block.set("LOCATION", place));
    parts.text()
}

/// Every event's description with Proton's join block, whatever the app's copy holds.
pub fn with_conference_described(ics: &str, describe: impl Fn(&str) -> String) -> String {
    let mut parts = Parts::of(ics);
    for block in &mut parts.blocks {
        let description = describe(&block.value("DESCRIPTION").unwrap_or_default());
        block.set("DESCRIPTION", &description);
    }
    parts.text()
}

/// A description as calendar apps see it: without Proton's join block (the place is the link there).
pub fn served_description(description: &str) -> String {
    const SEPARATOR: &str = proton_calendar::video::SEPARATOR;
    static BLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?s)\r?\n?{0}.*?{0}", regex::escape(SEPARATOR))).expect("pattern"));
    let without = BLOCK.replace_all(description, "");
    if without == description { description.into() } else { without.trim_end().into() }
}

/// The same for a whole text: what was just written to Proton (block included), kept as the served copy until the next
/// sync.
pub fn with_served_descriptions(ics: &str) -> String {
    let mut parts = Parts::of(ics);
    let mut changed = false;
    for block in &mut parts.blocks {
        block.rewrite(
            |line| {
                let value = is_property(line, "DESCRIPTION").then(|| unescaped(after_colon(line)))?;
                let served = served_description(&value);
                (served != value).then(|| {
                    changed = true;
                    if served.is_empty() { Vec::new() } else { vec![format!("DESCRIPTION:{}", escaped(&served))] }
                })
            },
            Vec::new,
        );
    }
    if changed { parts.text() } else { ics.into() }
}

fn is_web_address(text: &str) -> bool {
    let text = text.replace('\\', "");
    let text = text.trim().to_lowercase();
    (text.starts_with("https://") || text.starts_with("http://")) && !text.contains(char::is_whitespace) && !text.ends_with("//")
}

/// A link without its spelling: no query, no "#pwd-…", no slash at the end, lower case.
fn link_key(text: &str) -> String {
    let raw = text.replace('\\', "");
    let raw = raw.trim();
    match url::Url::parse(raw) {
        Ok(url) => format!("{}{}", url.host_str().map(|host| url.port().map_or_else(|| host.to_string(), |port| format!("{host}:{port}"))).unwrap_or_default(), url.path().trim_end_matches('/')).to_lowercase(),
        Err(_) => raw.split(['#', '?']).next().unwrap_or("").trim_end_matches('/').to_lowercase(),
    }
}

/// Whether a place names the conference's room: the same link in any spelling, or a web address with the room's ID in it.
pub fn same_room(place: &str, conference: &Conference) -> bool {
    static MEET: LazyLock<Regex> = LazyLock::new(|| Regex::new("/join/id-([A-Za-z0-9]+)").expect("pattern"));
    let place = place.trim();
    if !is_web_address(place) {
        return false;
    }
    let name = MEET.captures(&conference.url).map(|found| found[1].to_string());
    link_key(place) == link_key(&conference.url) || [Some(conference.id.clone()), name].into_iter().flatten().any(|token| token.len() >= 6 && place.contains(&token))
}

/// A place for the log, without its content.
pub fn place_kind(place: &str, conference: &Conference, is_request: bool) -> &'static str {
    let place = place.trim();
    if place.is_empty() {
        "empty"
    } else if same_room(place, conference) {
        if place.replace('\\', "") == conference.url.replace('\\', "").trim() { "the link" } else { "the link (other spelling)" }
    } else if is_request {
        "a request for a room"
    } else if is_web_address(place) {
        "another web address"
    } else {
        "text"
    }
}

// ── Alarms ─────────────────────────────────────────────────────────────────────

/// Alarm blocks as lines. With an `owner` (the event and which occurrence) each gets a lasting UID, from its place, kind
/// and time: Calendar.app tells alarms apart by it, and without one it kept its own copy beside each served again.
pub fn alarm_lines(alarms: &[String], owner: Option<&str>) -> Vec<String> {
    alarms.iter().enumerate().flat_map(|(index, block)| {
        let mut lines: Vec<String> = unfolded_lines(block).into_iter().filter(|line| !line.is_empty()).collect();
        let Some(owner) = owner.filter(|_| !lines.iter().any(|line| is_property(line, "UID") || is_property(line, "X-WR-ALARMUID"))) else { return lines };
        let of = |name: &str| lines.iter().find(|line| is_property(line, name)).map(|line| line.to_uppercase()).unwrap_or_default();
        let hash = sha256(&format!("{owner}\0{index}\0{}\0{}", of("ACTION"), of("TRIGGER"))).to_uppercase();
        let uid = format!("{}-{}-{}-{}-{}", &hash[..8], &hash[8..12], &hash[12..16], &hash[16..20], &hash[20..32]);
        if let Some(at) = lines.iter().position(|line| is_line(line, "BEGIN:VALARM")) {
            lines.splice(at + 1..at + 1, [format!("UID:{uid}"), format!("X-WR-ALARMUID:{uid}")]);
        }
        lines
    }).collect()
}

fn is_alarm_state(line: &str) -> bool {
    let name = line.split([';', ':']).next().unwrap_or("").to_uppercase();
    line.len() > name.len() && (name == "X-MOZ-LASTACK" || name == "X-MOZ-SNOOZE-TIME" || name.starts_with("X-MOZ-SNOOZE-TIME-"))
}

/// The app that wrote this keeps its alert state in the event (Thunderbird and its relatives).
pub fn carries_alarm_state(ics: &str) -> bool {
    ics.lines().any(|line| line.get(..6).is_some_and(|start| start.eq_ignore_ascii_case("X-MOZ-")))
}

/// Goes through a text's events: for each line, whether it lies directly in an event, and which occurrence that is.
/// (The lines are taken as they come: folded ones are no state lines.)
fn in_events(lines: &[String]) -> Vec<(bool, String)> {
    let mut out: Vec<(bool, String)> = Vec::with_capacity(lines.len());
    let (mut start, mut depth) = (None::<usize>, 0);
    for (at, line) in lines.iter().enumerate() {
        let upper = line.to_uppercase();
        if is_line(line, "BEGIN:VEVENT") {
            (start, depth) = (Some(at), 0);
            out.push((false, String::new()));
            continue;
        }
        let mut own = false;
        if let Some(from) = start {
            if is_line(line, "END:VEVENT") {
                // (the end carries the occurrence, for what is to be added before it)
                let key = out[from..].iter().map(|(_, key)| key).find(|key| !key.is_empty()).cloned().unwrap_or_default();
                start = None;
                out.push((false, key));
                continue;
            }
            if upper.starts_with("BEGIN:") {
                depth += 1;
            } else if upper.starts_with("END:") {
                depth -= 1;
            } else {
                own = depth == 0;
            }
        }
        let key = if own && is_property(line, "RECURRENCE-ID") { after_colon(line).trim().to_string() } else { String::new() };
        out.push((own, key));
    }
    out
}

/// `target` with the alert state of `source` in each of its events (its own state replaced). The same row when nothing
/// changes; otherwise its ETag follows.
pub fn with_alarm_state_of(target: EventRecord, source: &str) -> EventRecord {
    let mut state: IndexMap<String, Vec<String>> = IndexMap::new();
    let lines = unfolded_lines(source);
    let mut waiting = Vec::new();
    for (line, (own, key)) in lines.iter().zip(in_events(&lines)) {
        if is_line(line, "END:VEVENT") {
            if !waiting.is_empty() {
                state.insert(key, std::mem::take(&mut waiting));
            }
        } else if own && is_alarm_state(line) {
            waiting.push(line.clone());
        }
    }
    let end = if target.serialized_ics.contains("\r\n") { "\r\n" } else { "\n" };
    let lines: Vec<String> = target.serialized_ics.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line).to_string()).collect();
    let mut out: Vec<&str> = Vec::with_capacity(lines.len());
    for (line, (own, key)) in lines.iter().zip(in_events(&lines)) {
        if is_line(line, "END:VEVENT") {
            out.extend(state.get(&key).into_iter().flatten().map(String::as_str));
        } else if own && is_alarm_state(line) {
            continue;
        }
        out.push(line);
    }
    let text = out.join(end);
    if text == target.serialized_ics {
        return target;
    }
    // Hashed as text, so that a sync that builds the same copy gives it the same ETag.
    let content_hash = sha256(&text);
    EventRecord { serialized_ics: text, etag: format!("\"{content_hash}\""), content_hash, ..target }
}

// ── A plain event, served ──────────────────────────────────────────────────────

pub fn date_text(date: Date) -> String {
    format!("{}{:02}{:02}", date.year, date.month, date.day)
}

fn next_day(date: Date) -> Date {
    DateTime { date: Date { day: date.day + 1, ..date }, hours: 0, minutes: 0, seconds: 0 }.to_unix_ms().pipe(DateTime::from_unix_ms).date
}

trait Pipe: Sized {
    fn pipe<T>(self, to: impl FnOnce(Self) -> T) -> T {
        to(self)
    }
}
impl Pipe for i64 {}

fn date_of(property: Option<&Property>) -> Option<Date> {
    match &property?.value {
        Value::Date(date) => Some(*date),
        Value::DateTime { at, .. } => Some(at.date),
        _ => None,
    }
}

/// What a served event is made of.
#[derive(Debug, Clone, Default)]
pub struct Plain {
    pub proton_event_id: String,
    pub proton_calendar_id: String,
    pub uid: String,
    pub href: String,
    pub title: String,
    pub description: String,
    pub location: String,
    pub start_timestamp: i64,
    pub end_timestamp: i64,
    pub timezone: String,
    pub is_all_day: bool,
    pub modified_timestamp: i64,
    pub proton_event_ids: IndexMap<String, String>,
    /// An all-day event's days; its time stamps otherwise (Proton's are midnight in UTC).
    pub days: Option<(Date, Option<Date>)>,
    pub alarms: Vec<String>,
    pub conference: Option<Conference>,
}

impl Plain {
    /// An all-day event's days from its DTSTART and DTEND.
    pub fn days_of(event: &Component) -> Option<(Date, Option<Date>)> {
        Some((date_of(event.one("dtstart"))?, date_of(event.one("dtend"))))
    }

    /// First day, and the day after the last one. Proton drops an end that says no more than "one day".
    fn all_day_range(&self) -> (Date, Date) {
        let day = |seconds: i64| DateTime::from_unix_ms(seconds * 1000).date;
        let start = self.days.map_or_else(|| day(self.start_timestamp), |(start, _)| start);
        let end = self.days.and_then(|(_, end)| end).or_else(|| (self.end_timestamp > self.start_timestamp).then(|| day(self.end_timestamp)));
        (start, end.filter(|end| date_text(*end) > date_text(start)).unwrap_or_else(|| next_day(start)))
    }

    fn zone(&self) -> &str {
        if self.timezone.is_empty() { "UTC" } else { &self.timezone }
    }

    pub fn ics(&self) -> String {
        let zone = self.zone();
        let local = |seconds: i64| {
            let utc = DateTime::from_unix_ms(seconds * 1000);
            let at = zones::from_utc(utc, zone).unwrap_or(utc);
            format!("{}T{:02}{:02}{:02}", date_text(at.date), at.hours, at.minutes, at.seconds)
        };
        let stamp = match self.modified_timestamp {
            at if at > 1_000_000_000_000 => at / 1000,
            at if at > 0 => at,
            _ => now_ms() / 1000,
        };
        let stamp = DateTime::from_unix_ms(stamp * 1000);
        let mut lines: Vec<String> = ["BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//Neutron Calendar Bridge//EN", "CALSCALE:GREGORIAN", "METHOD:PUBLISH"].map(String::from).into();
        if !self.is_all_day {
            lines.extend(simple_zone(zone, self.start_timestamp));
        }
        lines.push("BEGIN:VEVENT".into());
        lines.push(format!("UID:{}", escaped(&self.uid)));
        lines.push(format!("DTSTAMP:{}T{:02}{:02}{:02}Z", date_text(stamp.date), stamp.hours, stamp.minutes, stamp.seconds));
        if self.is_all_day {
            let (start, end) = self.all_day_range();
            lines.push(format!("DTSTART;VALUE=DATE:{}", date_text(start)));
            lines.push(format!("DTEND;VALUE=DATE:{}", date_text(end)));
        } else {
            lines.push(format!("DTSTART;TZID={zone}:{}", local(self.start_timestamp)));
            lines.push(format!("DTEND;TZID={zone}:{}", local(self.end_timestamp)));
        }
        lines.push(format!("SUMMARY:{}", escaped(&self.title)));
        lines.push(format!("DESCRIPTION:{}", escaped(&served_description(&self.description))));
        lines.push(format!("LOCATION:{}", escaped(&self.location)));
        lines.extend(conference_lines(self.conference.as_ref()));
        lines.extend(alarm_lines(&self.alarms, Some(&self.uid)));
        lines.extend(["END:VEVENT".into(), "END:VCALENDAR".into()]);
        lines.iter().map(|line| folded(line, 75, 75) + "\r\n").collect()
    }

    /// Its row in the local copy; `ics`: the text a calendar app sent, instead of one made here.
    pub fn record(self, ics: Option<&str>) -> EventRecord {
        let serialized_ics = ics.map_or_else(|| self.ics(), with_served_descriptions);
        // The JSON text 1.0.x hashes, field by field: an ETag must not change because of the rewrite.
        let mut hashed = json!({
            "protonCalendarId": self.proton_calendar_id, "uid": self.uid, "title": self.title, "description": self.description, "location": self.location, "startTimestamp": self.start_timestamp,
            "endTimestamp": self.end_timestamp, "timezone": self.timezone, "isAllDay": self.is_all_day, "modifiedTimestamp": self.modified_timestamp
        });
        if self.is_all_day {
            let (start, end) = self.all_day_range();
            hashed["allDayKey"] = format!("{}/{}", date_text(start), date_text(end)).into();
        }
        if !self.alarms.is_empty() {
            hashed["alarmsKey"] = sha256(&self.alarms.join("\n"))[..16].into();
        }
        if let Some(conference) = &self.conference {
            hashed["conferenceKey"] = format!("{}:{}:{}", conference.provider, conference.id, conference.url).into();
        }
        let content_hash = sha256(&hashed.to_string());
        EventRecord {
            etag: format!("\"{content_hash}\""),
            content_hash,
            serialized_ics,
            proton_event_ids: if self.proton_event_ids.is_empty() { IndexMap::from([(String::new(), self.proton_event_id.clone())]) } else { self.proton_event_ids },
            proton_event_id: self.proton_event_id,
            proton_calendar_id: self.proton_calendar_id,
            uid: self.uid,
            href: self.href,
            title: self.title,
            description: self.description,
            location: self.location,
            start_timestamp: self.start_timestamp,
            end_timestamp: self.end_timestamp,
            timezone: self.timezone,
            is_all_day: self.is_all_day,
            modified_timestamp: self.modified_timestamp,
            deleted: false,
            last_synced_at: now_ms(),
        }
    }
}

/// The zone of a plain event as it has been served since the start: its two offsets of that year, without rules. (Series
/// get a proper one, see zones.rs. Kept, because the ETag of a plain event does not cover its text: apps keep their copy.)
fn simple_zone(zone: &str, reference: i64) -> Vec<String> {
    if zone == "UTC" {
        return Vec::new();
    }
    let local = zones::local();
    let year = zones::from_utc(DateTime::from_unix_ms(reference * 1000), &local).unwrap_or(DateTime::from_unix_ms(reference * 1000)).date.year;
    let offset = |month: i64| {
        let middle = DateTime::new(year, month, 15, 0, 0, 0);
        let at = zones::to_utc(middle, &local).unwrap_or(middle);
        Some((zones::from_utc(at, zone)?.to_unix_ms() - at.to_unix_ms()) / 60_000)
    };
    let (Some(january), Some(july)) = (offset(1), offset(7)) else { return Vec::new() };
    let text = |minutes: i64| format!("{}{:02}{:02}", if minutes >= 0 { '+' } else { '-' }, minutes.abs() / 60, minutes.abs() % 60);
    let mut lines = vec!["BEGIN:VTIMEZONE".to_string(), format!("TZID:{zone}")];
    let mut part = |kind: &str, start: &str, from: i64, to: i64, name: String| {
        lines.extend([format!("BEGIN:{kind}"), format!("DTSTART:{start}"), format!("TZOFFSETFROM:{}", text(from)), format!("TZOFFSETTO:{}", text(to)), format!("TZNAME:{name}"), format!("END:{kind}")]);
    };
    if january == july {
        part("STANDARD", "19700101T000000", january, january, zone.into());
    } else {
        let (standard, daylight) = (january.min(july), january.max(july));
        part("STANDARD", "19701101T020000", daylight, standard, format!("{zone} (Standard)"));
        part("DAYLIGHT", "19700308T020000", standard, daylight, format!("{zone} (Daylight)"));
    }
    lines.push("END:VTIMEZONE".into());
    // (folded by 1.0.x as one long line: the whole block is one piece there)
    vec![lines.join("\r\n")]
}

// ── A plain event, sent by a calendar app ──────────────────────────────────────

/// A single event's fields from the text a calendar app sent. Times in unix seconds; an all-day event's are midnight on
/// this computer, which the library turns back into days.
pub struct Incoming {
    pub uid: String,
    pub title: String,
    pub description: String,
    pub location: String,
    pub start: i64,
    pub end: i64,
    pub timezone: String,
    pub is_all_day: bool,
    pub conference: Option<Conference>,
}

pub fn read_event(ics: &str, fallback_uid: Option<&str>) -> Result<Incoming, String> {
    let event = incoming(ics)?.into_iter().next().ok_or("The submitted ICS payload does not contain a VEVENT")?;
    let uid = Some(event.uid()).filter(|uid| !uid.is_empty()).or(fallback_uid).ok_or("The submitted ICS payload is missing a UID")?.to_string();
    let start = event.one("dtstart").ok_or("The submitted event has no start")?;
    let is_all_day = start.is_all_day();
    let local = zones::local();
    let (start_at, end_at, timezone);
    if is_all_day {
        let (first, last) = Plain::days_of(&event).ok_or("The submitted event has no start")?;
        let last = last.filter(|last| date_text(*last) > date_text(first)).unwrap_or_else(|| next_day(first));
        let midnight = |day: Date| zones::to_utc(day.midnight(), &local).unwrap_or(day.midnight()).to_unix_ms() / 1000;
        (start_at, end_at, timezone) = (midnight(first), midnight(last), local);
    } else {
        // (a time without a zone is this computer's)
        let instant = |property: &Property| match (&property.value, property.zone()) {
            (Value::DateTime { at, .. }, None) => zones::to_utc(*at, &local).map(DateTime::to_unix_ms),
            _ => property.instant(),
        };
        let from = instant(start).ok_or_else(|| format!("The submitted event's time zone is not known: {}", start.zone().unwrap_or("?")))?;
        let to = event.one("dtend").and_then(instant).unwrap_or(from + 3_600_000);
        (start_at, end_at, timezone) = (from.div_euclid(1000), to.div_euclid(1000), start.zone().unwrap_or("UTC").to_string());
    }
    let text = |name: &str| event.text(name).unwrap_or("").to_string();
    Ok(Incoming {
        uid,
        title: Some(text("summary")).filter(|title| !title.is_empty()).unwrap_or_else(|| "Untitled Event".into()),
        description: text("description"),
        location: text("location"),
        start: start_at,
        end: end_at,
        timezone,
        is_all_day,
        conference: conference_of_ics(ics),
    })
}

/// Drops the time zone from plain dates (`DTSTART;TZID=…;VALUE=DATE:20261021`, as Thunderbird writes them): it means
/// nothing there, and Proton refuses the event. Nothing else is touched.
pub fn without_zone_on_dates(ics: &str) -> String {
    static DATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)^((?:DTSTART|DTEND|DUE|RECURRENCE-ID|EXDATE|RDATE)(?:;[^:]*)?);TZID=(?:"[^"]*"|[^;:]*)((?:;[^:]*)?:)(\d{8}(?:,\d{8})*)$"#).expect("pattern")
    });
    static IS_DATE: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?i);VALUE=DATE(?:[;:]|$)").expect("pattern"));
    let mut changed = false;
    let unfolded = unfold(ics);
    let lines: Vec<String> = unfolded.split('\n').map(|line| {
        let (text, end) = line.strip_suffix('\r').map_or((line, ""), |text| (text, "\r"));
        match DATE.captures(text).filter(|found| IS_DATE.is_match(&format!("{}{}", &found[1], &found[2]))) {
            Some(found) => {
                changed = true;
                format!("{}{}{}{end}", &found[1], &found[2], &found[3])
            }
            None => line.to_string(),
        }
    }).collect();
    if changed { lines.join("\n") } else { ics.into() }
}

/// The UID of the first event without reading all of it.
pub fn peek_uid(ics: &str) -> Option<String> {
    unfolded_lines(ics).iter().find_map(|line| line.strip_prefix("UID:").filter(|uid| !uid.is_empty())).map(|uid| uid.trim().to_string())
}

pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-');
    if out.is_empty() { "calendar".into() } else { out.into() }
}

/// As JavaScript's encodeURIComponent: the addresses of events are known to calendar apps in this spelling.
pub fn encoded(text: &str) -> String {
    const KEPT: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'!').remove(b'~').remove(b'*').remove(b'\'').remove(b'(').remove(b')');
    percent_encoding::utf8_percent_encode(text, KEPT).to_string()
}

/// `None` when it is not valid percent-encoding.
pub fn decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let well_formed = bytes.iter().enumerate().all(|(at, &byte)| byte != b'%' || bytes.get(at + 1..at + 3).is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit)));
    well_formed.then(|| percent_encoding::percent_decode_str(text).decode_utf8().ok().map(|text| text.into_owned())).flatten()
}

pub fn collection_path(username: &str, slug: &str) -> String {
    format!("/calendars/{username}/{slug}/")
}

pub fn event_href(username: &str, slug: &str, uid: &str) -> String {
    format!("{}{}.ics", collection_path(username, slug), encoded(uid))
}
