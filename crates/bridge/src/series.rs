//! Series. Proton stores one as a main event (with its rule and exceptions) and one more event for each changed
//! occurrence; CalDAV wants all of them in one file. So Proton's events are grouped by UID, each group served as one
//! file, and what a calendar app sends back is compared with that, occurrence by occurrence.
//!
//! Upstream: src/main/recurrence.ts.

use std::{collections::{BTreeMap, HashSet}, sync::LazyLock};

use indexmap::IndexMap;
use proton_calendar::{
    events::SyncedEvent,
    ical::{Component, Param, Property, Recur, Value},
    reminders::supported_notifications,
    time::{Date, DateTime},
    zones,
};
use regex::Regex;

use crate::{
    ics::{alarm_lines, conference_lines, escaped, is_line, is_property, served_description, sha256, unfold, unfolded_lines},
    mirror::EventRecord,
    now_ms,
    vtimezone::{this_year, vtimezone_lines},
};

// ── Times ──────────────────────────────────────────────────────────────────────

/// A date, or a time: in UTC, in a zone, or floating.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Time {
    pub at: DateTime,
    pub is_date: bool,
    pub utc: bool,
    pub tzid: Option<String>,
}

fn is_utc_zone(zone: &str) -> bool {
    matches!(zone, "" | "UTC" | "Etc/UTC" | "Z")
}

impl Time {
    pub fn of(property: Option<&Property>) -> Option<Self> {
        let property = property?;
        let (at, utc) = match &property.value {
            Value::Date(date) => return Some(Time { at: date.midnight(), is_date: true, utc: false, tzid: None }),
            Value::DateTime { at, .. } if property.is_all_day() => return Some(Time { at: at.date.midnight(), is_date: true, utc: false, tzid: None }),
            Value::DateTime { at, utc } => (*at, *utc),
            _ => return None,
        };
        let tzid = property.param("tzid").filter(|tzid| !tzid.is_empty());
        let utc = utc || tzid.is_some_and(is_utc_zone);
        Some(Time { at, is_date: false, utc, tzid: tzid.filter(|_| !utc).map(str::to_string) })
    }

    /// From what Proton keeps unencrypted, when the event itself says nothing.
    fn from_timestamp(seconds: i64, zone: &str, all_day: bool) -> Self {
        let utc = DateTime::from_unix_ms(seconds * 1000);
        if all_day {
            return Time { at: utc.date.midnight(), is_date: true, utc: false, tzid: None };
        }
        match zones::from_utc(utc, zone).filter(|_| !is_utc_zone(zone)) {
            Some(at) => Time { at, is_date: false, utc: false, tzid: Some(zone.into()) },
            None => Time { at: utc, is_date: false, utc: true, tzid: None },
        }
    }

    /// Unix ms; dates and floating times are taken as UTC.
    pub fn instant(&self) -> i64 {
        self.tzid.as_deref().filter(|_| !self.utc && !self.is_date).and_then(|tzid| zones::to_utc(self.at, tzid)).unwrap_or(self.at).to_unix_ms()
    }

    pub fn text(&self) -> String {
        let Date { year, month, day } = self.at.date;
        let date = format!("{year:04}{month:02}{day:02}");
        if self.is_date { date } else { format!("{date}T{:02}{:02}{:02}{}", self.at.hours, self.at.minutes, self.at.seconds, if self.utc { "Z" } else { "" }) }
    }

    fn line(&self, name: &str) -> String {
        match &self.tzid {
            _ if self.is_date => format!("{name};VALUE=DATE:{}", self.text()),
            Some(tzid) => format!("{name};TZID={tzid}:{}", self.text()),
            None => format!("{name}:{}", self.text()),
        }
    }
}

/// Which occurrence an event is: its RECURRENCE-ID as text, "" for the main one.
pub fn occurrence_key(event: &Component) -> String {
    Time::of(event.one("recurrence-id")).map(|time| time.text()).unwrap_or_default()
}

pub fn rule_text(rule: &Recur) -> Option<String> {
    const ORDER: [&str; 9] = ["bysecond", "byminute", "byhour", "byday", "bymonthday", "byyearday", "byweekno", "bymonth", "bysetpos"];
    let value = |value: &Value| match value {
        Value::Text(text) => text.clone(),
        Value::Integer(number) => number.to_string(),
        Value::Float(number) => number.to_string(),
        _ => String::new(),
    };
    let mut out = vec![format!("FREQ={}", rule.freq.as_ref()?.to_uppercase())];
    if let Some(until) = Time::of(rule.until.clone().map(Property::new).as_ref()) {
        out.push(format!("UNTIL={}", until.text()));
    }
    out.extend(rule.count.map(|count| format!("COUNT={count}")));
    out.extend(rule.interval.map(|interval| format!("INTERVAL={interval}")));
    let known = ORDER.iter().filter_map(|name| rule.parts.get_key_value(*name));
    let others = rule.parts.iter().filter(|(name, _)| !ORDER.contains(&name.as_str()));
    out.extend(known.chain(others).filter(|(_, values)| !values.is_empty()).map(|(name, values)| format!("{}={}", name.to_uppercase(), values.iter().map(value).collect::<Vec<_>>().join(","))));
    out.extend(rule.wkst.as_ref().map(|day| format!("WKST={}", day.to_uppercase())));
    Some(out.join(";"))
}

pub fn rule_of(event: &Component) -> Option<String> {
    match &event.one("rrule")?.value {
        Value::Recur(rule) => rule_text(rule),
        _ => None,
    }
}

// ── Grouping Proton's events ───────────────────────────────────────────────────

struct Member<'a> {
    event: &'a SyncedEvent,
    start: Time,
    end: Time,
    rule: Option<String>,
    recurrence_id: Option<Time>,
}

impl<'a> Member<'a> {
    fn of(event: &'a SyncedEvent) -> Self {
        let vevent = &event.decrypted.vevent;
        Member {
            event,
            start: Time::of(vevent.one("dtstart")).unwrap_or_else(|| Time::from_timestamp(event.start_timestamp, &event.timezone, event.is_all_day)),
            end: Time::of(vevent.one("dtend")).unwrap_or_else(|| Time::from_timestamp(event.end_timestamp, event.raw["EndTimezone"].as_str().unwrap_or(&event.timezone), event.is_all_day)),
            rule: rule_of(vevent),
            recurrence_id: Time::of(vevent.one("recurrence-id")),
        }
    }

    fn vevent(&self) -> &'a Component {
        &self.event.decrypted.vevent
    }

    fn key(&self) -> String {
        self.recurrence_id.as_ref().map(Time::text).unwrap_or_default()
    }

    fn has_participants(&self) -> bool {
        self.vevent().many("attendee").iter().chain(self.vevent().one("organizer")).any(|person| !address_of(person).is_empty())
    }
}

/// Proton's events with one UID: a series, or a single event.
pub struct Series<'a> {
    pub uid: String,
    /// The Proton event its row is filed under: the main one, else the first occurrence.
    pub key: String,
    main: Option<Member<'a>>,
    occurrences: Vec<Member<'a>>,
    /// Further events with the same UID that are no occurrences (a calendar imported twice); not served.
    pub duplicates: usize,
}

pub fn group_into_series(events: &[SyncedEvent]) -> Vec<Series<'_>> {
    let mut by_uid: IndexMap<&str, Vec<Member>> = IndexMap::new();
    for event in events {
        by_uid.entry(&event.uid).or_default().push(Member::of(event));
    }
    by_uid.into_iter().map(|(uid, mut members)| {
        // The newest first: of two for the same occurrence, that one counts.
        members.sort_by(|a, b| b.event.modified_timestamp.cmp(&a.event.modified_timestamp).then_with(|| a.event.event_id.cmp(&b.event.event_id)));
        let (occurrences, mains): (Vec<Member>, Vec<Member>) = members.into_iter().partition(|member| member.recurrence_id.is_some());
        let mut by_key: BTreeMap<String, Member> = BTreeMap::new();
        for member in occurrences {
            by_key.entry(member.key()).or_insert(member);
        }
        let mut mains = mains.into_iter();
        let main = mains.next();
        let occurrences: Vec<Member> = by_key.into_values().collect();
        let key = main.as_ref().map(|main| &main.event.event_id).or_else(|| occurrences.iter().map(|member| &member.event.event_id).min()).cloned().unwrap_or_default();
        Series { uid: uid.into(), key, main, occurrences, duplicates: mains.count() }
    }).collect()
}

impl Series<'_> {
    fn members(&self) -> impl Iterator<Item = &Member<'_>> {
        self.main.iter().chain(&self.occurrences)
    }

    /// The event that stands for all of it.
    pub fn first(&self) -> &SyncedEvent {
        self.main.as_ref().unwrap_or_else(|| &self.occurrences[0]).event
    }

    /// Needs a file of its own kind: it repeats, or involves other people.
    pub fn is_more_than_plain(&self) -> bool {
        !self.occurrences.is_empty() || self.main.as_ref().is_some_and(|main| main.rule.is_some()) || self.members().any(Member::has_participants)
    }

    pub fn event_ids(&self) -> IndexMap<String, String> {
        self.members().map(|member| (member.key(), member.event.event_id.clone())).collect()
    }

    /// The file calendar apps get. `uid`: the one they know it by, which may not be Proton's.
    pub fn ics(&self, uid: &str, year: i64) -> String {
        let mut zones: Vec<String> = self.members().flat_map(|member| {
            let excluded = member.vevent().many("exdate").iter().filter_map(|property| Time::of(Some(property)));
            [Some(member.start.clone()), Some(member.end.clone()), member.recurrence_id.clone()].into_iter().flatten().chain(excluded).filter_map(|time| time.tzid).collect::<Vec<_>>()
        }).collect();
        zones.sort();
        zones.dedup();
        let mut lines: Vec<String> = ["BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//Neutron Calendar Bridge//EN", "CALSCALE:GREGORIAN"].map(String::from).into();
        lines.extend(zones.iter().filter_map(|zone| vtimezone_lines(zone, year)).flatten());
        lines.extend(self.members().flat_map(|member| event_lines(uid, member)));
        lines.push("END:VCALENDAR".into());
        lines.iter().map(|line| folded(line) + "\r\n").collect()
    }

    pub fn record(&self, calendar_id: &str, href: &str, uid: &str) -> EventRecord {
        let serialized_ics = self.ics(uid, this_year());
        let content_hash = sha256(&serialized_ics);
        let first = self.first();
        EventRecord {
            proton_event_id: self.key.clone(),
            proton_calendar_id: calendar_id.into(),
            uid: uid.into(),
            href: href.into(),
            etag: format!("\"{content_hash}\""),
            content_hash,
            serialized_ics,
            proton_event_ids: self.event_ids(),
            title: first.title.clone(),
            description: first.description.clone(),
            location: first.location.clone(),
            start_timestamp: first.start_timestamp,
            end_timestamp: first.end_timestamp,
            timezone: first.timezone.clone(),
            is_all_day: first.is_all_day,
            modified_timestamp: self.members().map(|member| member.event.modified_timestamp).max().unwrap_or(0),
            deleted: false,
            last_synced_at: now_ms(),
        }
    }
}

// ── Writing ────────────────────────────────────────────────────────────────────

/// At 75 bytes, never inside a character.
fn folded(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + 8);
    let (mut room, mut used) = (75, 0);
    for c in line.chars() {
        if used + c.len_utf8() > room {
            out.push_str("\r\n ");
            (room, used) = (74, 0);
        }
        out.push(c);
        used += c.len_utf8();
    }
    out
}

/// A parameter's value: no quotes or line ends in it, quoted where it has to be.
fn param_value(text: &str) -> String {
    let text = text.replace(['"', '\r', '\n'], "");
    let text = text.trim();
    if text.contains([':', ';', ',']) { format!("\"{text}\"") } else { text.into() }
}

/// An address without "mailto:".
pub fn address_of(person: &Property) -> String {
    let text = person.text().unwrap_or("").trim();
    let text = if text.get(..7).is_some_and(|start| start.eq_ignore_ascii_case("mailto:")) { &text[7..] } else { text };
    text.trim().into()
}

/// Organizer and guests. Your own entry has the address Proton knows you by, so that a calendar app recognises it as you.
fn people_lines(event: &SyncedEvent) -> Vec<String> {
    let vevent = &event.decrypted.vevent;
    let you = event.decrypted.participation.as_ref();
    let own = |is_you: bool, person: &Property| you.filter(|_| is_you).and_then(|you| you.self_email.clone()).filter(|email| !email.is_empty()).unwrap_or_else(|| address_of(person));
    // (a name that only repeats the address says nothing)
    let name = |person: &Property| person.param("cn").map(str::trim).filter(|name| !name.is_empty() && !name.eq_ignore_ascii_case(&address_of(person))).map(param_value);
    let mut lines = Vec::new();
    if let Some(organizer) = vevent.one("organizer").filter(|organizer| !address_of(organizer).is_empty()) {
        let email = own(you.is_some_and(|you| you.is_organizer), organizer);
        lines.push(format!("ORGANIZER{}:mailto:{email}", name(organizer).map(|name| format!(";CN={name}")).unwrap_or_default()));
    }
    for (index, guest) in vevent.many("attendee").iter().enumerate().filter(|(_, guest)| !address_of(guest).is_empty()) {
        let email = own(you.is_some_and(|you| you.is_attendee && you.self_attendee_index == Some(index)), guest);
        let upper = |param: &str, default: &str| guest.param(param).filter(|value| !value.is_empty()).map_or_else(|| default.to_string(), str::to_uppercase);
        let answer = upper("partstat", "NEEDS-ACTION");
        let answer = if ["NEEDS-ACTION", "ACCEPTED", "TENTATIVE", "DECLINED", "DELEGATED"].contains(&answer.as_str()) { answer } else { "NEEDS-ACTION".into() };
        lines.push(format!(
            "ATTENDEE;{}CUTYPE=INDIVIDUAL;ROLE={};PARTSTAT={answer};RSVP=TRUE:mailto:{email}",
            name(guest).map(|name| format!("CN={name};")).unwrap_or_default(),
            upper("role", "REQ-PARTICIPANT")
        ));
    }
    lines
}

fn event_lines(uid: &str, member: &Member) -> Vec<String> {
    let (event, vevent) = (member.event, member.vevent());
    let stamp = if event.modified_timestamp > 1_000_000_000_000 { event.modified_timestamp } else { event.modified_timestamp * 1000 };
    let stamp = Time { at: DateTime::from_unix_ms(stamp), is_date: false, utc: true, tzid: None };
    let mut lines = vec!["BEGIN:VEVENT".to_string(), format!("UID:{}", escaped(uid)), format!("DTSTAMP:{}", stamp.text())];
    lines.extend(member.recurrence_id.as_ref().map(|time| time.line("RECURRENCE-ID")));
    lines.extend([member.start.line("DTSTART"), member.end.line("DTEND")]);
    if let Some(rule) = member.rule.as_ref().filter(|_| member.recurrence_id.is_none()) {
        lines.push(format!("RRULE:{rule}"));
        lines.extend(vevent.many("exdate").iter().filter_map(|property| Time::of(Some(property))).map(|time| time.line("EXDATE")));
    }
    lines.push(format!("SUMMARY:{}", escaped(&event.title)));
    let description = served_description(&event.description);
    if !description.is_empty() {
        lines.push(format!("DESCRIPTION:{}", escaped(&description)));
    }
    if !event.location.is_empty() {
        lines.push(format!("LOCATION:{}", escaped(&event.location)));
    }
    let status = vevent.text("status").map(str::to_uppercase);
    lines.extend(status.filter(|status| ["TENTATIVE", "CONFIRMED", "CANCELLED"].contains(&status.as_str())).map(|status| format!("STATUS:{status}")));
    lines.extend(vevent.sequence().map(|sequence| format!("SEQUENCE:{}", sequence.max(0))));
    if is_free(vevent) {
        lines.push("TRANSP:TRANSPARENT".into());
    }
    lines.extend(people_lines(event));
    lines.extend(conference_lines(event.decrypted.conference.as_ref()));
    lines.extend(alarm_lines(&event.decrypted.reminders.alarms, Some(&format!("{uid}\0{}", member.key()))));
    lines.push("END:VEVENT".into());
    lines
}

fn is_free(event: &Component) -> bool {
    event.text("transp").is_some_and(|value| value.eq_ignore_ascii_case("TRANSPARENT"))
}

// ── What a text holds, without reading all of it ───────────────────────────────

/// The VEVENTs of a text (unfolded), each without its alarms: an email alarm has ATTENDEE lines of its own.
fn event_blocks(ics: &str) -> Vec<Vec<String>> {
    let mut blocks = Vec::new();
    let mut current: Option<Vec<String>> = None;
    let mut in_alarm = false;
    for line in unfolded_lines(ics) {
        if is_line(&line, "BEGIN:VEVENT") {
            (current, in_alarm) = (Some(Vec::new()), false);
        } else if is_line(&line, "END:VEVENT") {
            blocks.extend(current.take());
        } else if is_line(&line, "BEGIN:VALARM") {
            in_alarm = true;
        } else if is_line(&line, "END:VALARM") {
            in_alarm = false;
        } else if let Some(block) = current.as_mut().filter(|_| !in_alarm) {
            block.push(line);
        }
    }
    blocks
}

/// It describes a series, or one occurrence of one. (Only events count: a zone has rules of its own.)
pub fn has_recurrence(ics: &str) -> bool {
    let blocks = event_blocks(ics);
    blocks.len() > 1 || blocks.iter().flatten().any(|line| ["RRULE", "RDATE", "EXDATE", "RECURRENCE-ID"].iter().any(|name| is_property(line, name)))
}

/// It involves other people.
pub fn has_participants(ics: &str) -> bool {
    event_blocks(ics).iter().flatten().any(|line| is_property(line, "ORGANIZER") || is_property(line, "ATTENDEE"))
}

/// A line's value and what is before it; a colon inside quotes does not count.
fn split_value(line: &str) -> Option<(&str, &str)> {
    let mut quoted = false;
    let at = line.find(|c| {
        quoted ^= c == '"';
        c == ':' && !quoted
    })?;
    Some((&line[..at], &line[at + 1..]))
}

fn block_value<'a>(block: &'a [String], name: &str) -> Option<&'a str> {
    block.iter().find(|line| is_property(line, name)).and_then(|line| split_value(line)).map(|(_, value)| value.trim()).filter(|value| !value.is_empty())
}

/// The organizer's address.
pub fn organizer_of(ics: &str) -> Option<String> {
    let blocks = event_blocks(ics);
    let value = blocks.iter().find_map(|block| block_value(block, "ORGANIZER"))?;
    Some(if value.get(..7).is_some_and(|start| start.eq_ignore_ascii_case("mailto:")) { &value[7..] } else { value }.trim().into())
}

/// The main event's rule.
pub fn rule_in(ics: &str) -> Option<String> {
    let blocks = event_blocks(ics);
    let main = blocks.iter().find(|block| block_value(block, "RECURRENCE-ID").is_none()).or(blocks.first())?;
    block_value(main, "RRULE").map(str::to_string)
}

/// Who the app wants to tell the guests (SCHEDULE-AGENT): itself, or nobody.
pub struct ClientScheduling {
    pub nobody: bool,
    pub description: String,
}

pub fn client_scheduling(ics: &str) -> Vec<ClientScheduling> {
    static AGENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i);SCHEDULE-AGENT=(CLIENT|NONE)\b").expect("pattern"));
    let mut found = Vec::new();
    for block in event_blocks(ics) {
        let occurrence = block_value(&block, "RECURRENCE-ID").map(|id| format!(" (occurrence {id})")).unwrap_or_default();
        for line in block.iter().filter(|line| is_property(line, "ORGANIZER") || is_property(line, "ATTENDEE")) {
            let Some((head, value)) = split_value(line) else { continue };
            if let Some(agent) = AGENT.captures(head).map(|agent| agent[1].to_uppercase()) {
                let name = head.split(';').next().unwrap_or("").to_uppercase();
                let address = address_of(&Property::new(Value::Text(value.into())));
                found.push(ClientScheduling { nobody: agent == "NONE", description: format!("{name} {address} SCHEDULE-AGENT={agent}{occurrence}") });
            }
        }
    }
    found
}

/// What a text is made of, for the log: no titles, no notes.
pub fn describe_shape(ics: &str) -> String {
    static SCHEDULING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i);(SCHEDULE-[A-Z-]+=[^;:\r\n]+)").expect("pattern"));
    let blocks = event_blocks(ics);
    let alarms = unfold(ics).lines().filter(|line| line.get(..12).is_some_and(|start| start.eq_ignore_ascii_case("BEGIN:VALARM"))).count();
    let parts: Vec<String> = blocks.iter().map(|block| {
        let count = |name: &str| block.iter().filter(|line| is_property(line, name)).count();
        let mut scheduling: Vec<String> = Vec::new();
        for found in block.iter().flat_map(|line| SCHEDULING.captures_iter(line)).map(|found| found[1].to_string()) {
            if !scheduling.contains(&found) {
                scheduling.push(found);
            }
        }
        [
            block_value(block, "RECURRENCE-ID").map_or_else(|| "series".into(), |id| format!("occurrence {id}")),
            format!("DTSTART {}", block_value(block, "DTSTART").unwrap_or("?")),
            block_value(block, "RRULE").map(|rule| format!("RRULE {rule}")).unwrap_or_default(),
            Some(count("EXDATE")).filter(|count| *count > 0).map(|count| format!("{count} EXDATE")).unwrap_or_default(),
            block_value(block, "STATUS").map(|status| format!("STATUS {status}")).unwrap_or_default(),
            format!("SEQUENCE {}", block_value(block, "SEQUENCE").unwrap_or("-")),
            format!("{} ATTENDEE", count("ATTENDEE")),
            scheduling.join(" "),
        ].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ")
    }).collect();
    format!("{} VEVENT{}: {}", blocks.len(), if alarms > 0 { format!(", {alarms} VALARM") } else { String::new() }, parts.join(" | "))
}

// ── Comparing what Proton would store ──────────────────────────────────────────

/// What Proton would store of an event, to compare by. Left out: what is not written to Proton anyway (alarms, DTSTAMP,
/// SEQUENCE, other properties, how parameters are spelled), and an organizer listed among the guests.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Print {
    times: [Option<(bool, i64)>; 2],
    /// An event moved to another zone at the same moment is a change, as Proton keeps the zone.
    zones: [Option<String>; 2],
    rule: String,
    excluded: Vec<Option<(bool, i64)>>,
    texts: [String; 3],
    cancelled: bool,
    free: bool,
    organizer: String,
    guests: Vec<(String, String, String)>,
}

fn print(event: &Component) -> Print {
    let time = |name: &str| Time::of(event.one(name));
    let moment = |time: &Option<Time>| time.as_ref().map(|time| (time.is_date, time.instant()));
    let text = |text: Option<&str>| text.unwrap_or("").replace("\r\n", "\n").replace('\r', "\n").trim().to_string();
    let (start, end) = (time("dtstart"), time("dtend"));
    let organizer = event.one("organizer").map(address_of).unwrap_or_default().to_lowercase();
    let mut excluded: Vec<_> = event.many("exdate").iter().map(|property| moment(&Time::of(Some(property)))).collect();
    excluded.sort();
    let mut guests: Vec<(String, String, String)> = event.many("attendee").iter().map(|guest| {
        let upper = |param: &str, default: &str| guest.param(param).filter(|value| !value.is_empty()).map_or_else(|| default.to_string(), str::to_uppercase);
        (address_of(guest).to_lowercase(), upper("partstat", "NEEDS-ACTION"), upper("role", "REQ-PARTICIPANT"))
    }).filter(|(email, ..)| !email.is_empty() && *email != organizer).collect();
    guests.sort();
    Print {
        times: [moment(&start), moment(&end)],
        zones: [start.and_then(|time| time.tzid), end.and_then(|time| time.tzid)],
        rule: rule_of(event).unwrap_or_default(),
        excluded,
        texts: [text(event.text("summary")), text(Some(&served_description(event.text("description").unwrap_or("")))), text(event.text("location"))],
        // (Proton stores no TENTATIVE: such a copy is no change)
        cancelled: event.text("status").is_some_and(|status| status.eq_ignore_ascii_case("CANCELLED")),
        free: is_free(event),
        organizer,
        guests,
    }
}

type Prints = BTreeMap<String, Print>;

fn prints(events: &[Component]) -> Prints {
    events.iter().map(|event| (occurrence_key(event), print(event))).collect()
}

/// Saving one over the other would change nothing in Proton.
pub fn same_for_proton(a: &[Component], b: &[Component]) -> bool {
    prints(a) == prints(b)
}

/// `events` with the answers of these guests (or all) taken back.
fn unanswered(events: &[Component], whose: impl Fn(&Property) -> bool) -> Vec<Component> {
    events.iter().cloned().map(|mut event| {
        let guests = event.many("attendee").iter().cloned().map(|mut guest| {
            if whose(&guest) {
                guest.params.insert("partstat".into(), Param::Text("NEEDS-ACTION".into()));
            }
            guest
        }).collect();
        event.set_many("attendee", guests);
        event
    }).collect()
}

/// They differ at most in guests' answers. For a meeting you organize, a save based on either changes the same things:
/// answers always come from Proton.
pub fn same_except_answers(a: &[Component], b: &[Component]) -> bool {
    same_for_proton(&unanswered(a, |_| true), &unanswered(b, |_| true))
}

/// Your own addresses, in lower case.
pub struct You(HashSet<String>);

impl You {
    pub fn new(addresses: &[String]) -> Self {
        You(addresses.iter().map(|address| address.to_lowercase()).collect())
    }

    fn is(&self, guest: &Property) -> bool {
        self.0.contains(&address_of(guest).to_lowercase())
    }

    /// Your answers in an event, one for each of your addresses in it.
    pub fn answers(&self, event: &Component) -> Vec<String> {
        event.many("attendee").iter().filter(|guest| self.is(guest)).map(|guest| guest.param("partstat").filter(|answer| !answer.is_empty()).unwrap_or("NEEDS-ACTION").to_uppercase()).collect()
    }

    fn only_own_answer_changed(&self, before: &[Component], after: &[Component]) -> bool {
        !same_for_proton(before, after) && same_for_proton(&unanswered(before, |guest| self.is(guest)), &unanswered(after, |guest| self.is(guest)))
    }

    /// The answers you changed, by occurrence; `None` when anything else changed too.
    pub fn changed_answers(&self, before: &[Component], after: &[Component]) -> Option<Vec<(String, String)>> {
        if !self.only_own_answer_changed(before, after) {
            return None;
        }
        let was: BTreeMap<String, Vec<String>> = before.iter().map(|event| (occurrence_key(event), self.answers(event))).collect();
        Some(after.iter().filter_map(|event| {
            let key = occurrence_key(event);
            let old = was.get(&key);
            let changed = self.answers(event).into_iter().enumerate().find(|(index, answer)| old.and_then(|old| old.get(*index)) != Some(answer))?.1;
            Some((key, changed))
        }).collect())
    }

    /// The app added occurrences of its own that list you: how it answers a single occurrence.
    pub fn answers_new_occurrence(&self, before: &[Component], after: &[Component]) -> bool {
        let (existing, added) = split_new(before, after);
        !added.is_empty() && !existing.is_empty() && added.iter().all(|event| !self.answers(event).is_empty())
            && (same_for_proton(before, &existing) || self.only_own_answer_changed(before, &existing))
    }

    /// Thunderbird answers an invitation from the occurrence you opened; its dialog has no "whole series". When the series
    /// is not answered yet and nothing else changed, that is the answer to the series, as in Proton Calendar.
    pub fn series_answer(&self, before: &[Component], after: &[Component]) -> Option<String> {
        if !self.answers_new_occurrence(before, after) {
            return None;
        }
        let (existing, added) = split_new(before, after);
        let main = existing.iter().find(|event| occurrence_key(event).is_empty())?;
        if !same_for_proton(before, &existing) || self.answers(main).iter().any(|answer| answer != "NEEDS-ACTION") {
            return None;
        }
        let answers: HashSet<String> = added.iter().flat_map(|event| self.answers(event)).collect();
        answers.into_iter().reduce(|_, _| String::new()).filter(|answer| is_sendable(answer))
    }

    /// The app's copy is behind: the occurrences it adds only repeat the answer the series has already.
    pub fn repeats_series_answer(&self, before: &[Component], after: &[Component]) -> bool {
        let (existing, added) = split_new(before, after);
        let Some(main) = before.iter().find(|event| occurrence_key(event).is_empty()) else { return false };
        let mut answers = self.answers(main);
        answers.dedup();
        let [answer] = answers.as_slice() else { return false };
        !added.is_empty() && existing.len() == before.len() && is_sendable(answer) && (same_for_proton(before, &existing) || self.only_own_answer_changed(before, &existing))
            && added.iter().all(|event| {
                let own = self.answers(event);
                let quiet = |event: &Component| unanswered(std::slice::from_ref(event), |guest| self.is(guest)).remove(0);
                !own.is_empty() && own.iter().all(|own| own == answer) && is_usual_occurrence(&quiet(event), &quiet(main))
            })
    }
}

/// Only these three can be sent to an organizer.
pub fn is_sendable(answer: &str) -> bool {
    matches!(answer, "ACCEPTED" | "TENTATIVE" | "DECLINED")
}

/// `after` in two: the occurrences `before` has too, and new ones.
fn split_new(before: &[Component], after: &[Component]) -> (Vec<Component>, Vec<Component>) {
    let known: HashSet<String> = before.iter().map(occurrence_key).collect();
    after.iter().cloned().partition(|event| known.contains(&occurrence_key(event)))
}

/// An occurrence at its usual time that is otherwise like the series.
fn is_usual_occurrence(event: &Component, main: &Component) -> bool {
    let at = |event: &Component, name: &str| Time::of(event.one(name)).map(|time| time.instant());
    let Some(occurrence) = at(event, "recurrence-id") else { return false };
    let length = |event: &Component| Some(at(event, "dtend")? - at(event, "dtstart")?);
    let at_its_time = at(event, "dtstart") == Some(occurrence) && (event.one("dtend").is_none() || length(main).is_none() || length(event) == length(main));
    let mut as_main = event.without(&["recurrence-id", "dtstart", "dtend", "rrule", "exdate"]);
    for name in ["dtstart", "dtend", "rrule", "exdate"] {
        if let Some(slot) = main.properties.get(name) {
            as_main.properties.insert(name.into(), slot.clone());
        }
    }
    at_its_time && print(&as_main) == print(main)
}

/// Calendar.app's way of giving one occurrence its own alert: a new event for it, at its usual time and like the series
/// but for the alarm, and nothing else changed. Proton keeps reminders for the whole series.
pub fn only_new_occurrence_alarms(before: &[Component], after: &[Component]) -> bool {
    let (existing, added) = split_new(before, after);
    let Some(main) = before.iter().find(|event| event.one("recurrence-id").is_none() && event.one("rrule").is_some()) else { return false };
    !added.is_empty() && same_for_proton(before, &existing) && added.iter().any(|event| !event.components.is_empty()) && added.iter().all(|event| is_usual_occurrence(event, main))
}

/// The occurrences of a save that are the app's outdated copies, not its changes: as it was served them before the last
/// change (one of `earlier`), not as Proton has them. Thunderbird sends its whole item after a conflict.
pub fn stale_occurrences(saved: &[Component], current: &[Component], earlier: &[Vec<Component>]) -> Vec<String> {
    let now = prints(current);
    let before: Vec<Prints> = earlier.iter().map(|events| prints(events)).collect();
    saved.iter().filter(|event| event.one("recurrence-id").is_some()).map(|event| (occurrence_key(event), print(event)))
        .filter(|(key, print)| now.get(key) != Some(print) && before.iter().any(|old| old.get(key) == Some(print))).map(|(key, _)| key).collect()
}

/// Each occurrence's alarms as Proton would store them: "device:-PT15M".
pub fn alarm_keys(events: &[Component]) -> IndexMap<String, String> {
    let zone = zones::local();
    events.iter().map(|event| {
        let mut keys: Vec<String> = supported_notifications(event, &zone).iter().map(|alarm| format!("{}:{}", if alarm.kind == 0 { "email" } else { "device" }, alarm.trigger)).collect();
        keys.sort();
        (occurrence_key(event), keys.join("|"))
    }).collect()
}

/// The occurrences whose alarms differ, also those new in `after` (one the app just split off has the alarms it shows).
pub fn changed_alarms(before: &[Component], after: &[Component]) -> Vec<String> {
    let was = alarm_keys(before);
    alarm_keys(after).into_iter().filter(|(key, alarms)| was.get(key) != Some(alarms)).map(|(key, _)| key).collect()
}

/// For the rows of a series written here: first and last moment of an event, in unix seconds.
pub fn seconds(time: Option<&Time>) -> i64 {
    time.map_or(0, |time| time.instant().div_euclid(1000))
}
