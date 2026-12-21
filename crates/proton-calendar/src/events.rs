//! Events: decrypted, put together from their parts, and in the shape the bridge syncs.
//!
//! Upstream: client/src/proton-calendar-api.ts (`decryptCalendarEvent`, `toSyncedEvents`); @proton/shared/lib/calendar/
//! {deserialize,attendees,helper}.ts (WebClients 01c27d31ba).

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use serde::Serialize;
use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};

use crate::{
    crypto::{PrivateKey, SessionKey, open_session_key},
    ical::{Component, Param, Property, Slot, Value, parse_with_folding_recovery},
    people::{Participation, ics_partstat, participation},
    reminders::{Reminders, reminders_of},
    time::iso_string,
    video::{Conference, conference_of},
};

/// What reading a calendar's events takes.
pub struct Reader<'a> {
    pub calendar_keys: &'a [PrivateKey],
    /// All address keys: an invitation Proton added by itself is encrypted to the address, not to the calendar.
    pub address_keys: &'a [PrivateKey],
    /// The account's addresses and the calendar's settings, as Proton's API gives them.
    pub addresses: &'a [Json],
    pub settings: &'a Json,
}

/// The times, the recurrence and the people of an event, as decrypted.
pub const TIME_PROPERTIES: [&str; 12] =
    ["dtstart", "dtend", "rrule", "exdate", "recurrence-id", "status", "transp", "sequence", "organizer", "attendee", "x-pm-conference-id", "x-pm-conference-url"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DecryptedEvent {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sequence: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_time: Option<String>,
    pub start_timestamp: i64,
    pub end_timestamp: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    pub is_all_day: bool,
    pub uid: String,
    pub id: String,
    #[serde(serialize_with = "time_properties")]
    pub vevent: Component,
    /// Absent for an event without other people.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub participation: Option<Participation>,
    pub reminders: Reminders,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conference: Option<Conference>,
}

fn time_properties<S: serde::Serializer>(event: &Component, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_map(TIME_PROPERTIES.iter().filter_map(|name| Some((*name, event.properties.get(*name)?.to_json()))))
}

/// An event as the bridge syncs it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncedEvent {
    pub calendar_id: String,
    pub event_id: String,
    pub uid: String,
    pub title: String,
    pub description: String,
    pub location: String,
    pub start_timestamp: i64,
    pub end_timestamp: i64,
    pub timezone: String,
    pub is_all_day: bool,
    pub modified_timestamp: i64,
    /// Over the fields above: a calendar app loads an event again when this changes, so it must stay what it was.
    pub content_hash: String,
    /// What Proton's API sent.
    pub raw: Json,
    pub decrypted: std::sync::Arc<DecryptedEvent>,
}

fn text<'a>(event: &'a Json, field: &str) -> Option<&'a str> {
    event[field].as_str().filter(|text| !text.is_empty())
}

/// `{ Type: 0 clear | 1 encrypted | 2 signed | 3 encrypted and signed, Data, Signature }` → its iCalendar text.
/// The signatures are not checked, as in the TypeScript library (it gives Proton's code no keys to check them with).
fn part_text(part: &Json, key: Option<&SessionKey>) -> Result<String, String> {
    let data = part["Data"].as_str().unwrap_or("");
    let kind = part["Type"].as_i64().unwrap_or(-1);
    if matches!(kind, 2 | 3) && text(part, "Signature").is_none() {
        return Err(if kind == 2 { "Signed card is missing signature" } else { "Encrypted and signed card is missing signature" }.into());
    }
    match kind {
        0 | 2 => Ok(data.into()),
        1 | 3 => {
            let key = key.ok_or("Cannot decrypt without session key")?;
            let data = BASE64.decode(data).map_err(|error| error.to_string())?;
            let plain = key.decrypt(&data).map_err(|error| error.to_string())?;
            Ok(String::from_utf8_lossy(&plain).into_owned())
        }
        _ => Err("Unknow event card type".into()),
    }
}

/// What is inside BEGIN:VCALENDAR … END:VCALENDAR.
fn unwrapped(text: &str) -> &str {
    if !text.starts_with("BEGIN:VCALENDAR") {
        return text;
    }
    let Some(start) = text[1..].find("BEGIN:").map(|at| at + 1) else { return "" };
    let end = text.rfind("END:VCALENDAR").unwrap_or(text.len() - 1);
    text.get(start..end.max(start)).unwrap_or("").trim()
}

fn parse_part(text: &str) -> Result<Option<Component>, String> {
    if text.is_empty() {
        return Ok(None);
    }
    let inner = unwrapped(text);
    if inner.is_empty() {
        return Ok(None);
    }
    let component = parse_with_folding_recovery(inner).map_err(|error| error.0)?;
    Ok(Some(component).filter(Component::is_event))
}

/// A guest with the answer and the comment Proton keeps apart from the (encrypted) list of guests.
fn with_answer(mut guest: Property, answers: &Json, key: Option<&SessionKey>) -> Property {
    let Some(token) = guest.param("x-pm-token").filter(|token| !token.is_empty()) else { return guest };
    let Some(answer) = answers.as_array().into_iter().flatten().find(|answer| answer["Token"] == token) else { return guest };
    let mut comment = text(&answer["Comment"], "Message").map(str::to_string);
    if let (Some(message), Some(key), true) = (&comment, key, answer["Comment"]["Type"] == 1) {
        if guest.param("cn").is_none_or(str::is_empty) {
            return guest;
        }
        comment = BASE64.decode(message).ok().and_then(|data| key.decrypt(&data).ok()).map(|plain| String::from_utf8_lossy(&plain).replace("\r\n", "\n"));
    }
    guest.params.insert("partstat".into(), Param::Text(ics_partstat(answer["Status"].as_i64().unwrap_or(0)).into()));
    if let Some(comment) = comment.filter(|comment| !comment.is_empty()) {
        guest.params.insert("x-pm-comment".into(), Param::Text(comment));
    }
    guest
}

impl Reader<'_> {
    /// Decrypts an event as Proton's API sends it.
    pub fn read(&self, event: &Json) -> Result<DecryptedEvent, String> {
        let auto_added = text(event, "AddressKeyPacket").filter(|_| text(event, "AddressID").is_some());
        let keys = if auto_added.is_some() { self.address_keys } else { self.calendar_keys };
        let open = |packet: Option<&str>| packet.map(|packet| open_session_key(packet, keys)).transpose().map_err(|error| error.0);
        let shared_key = open(text(event, "AddressKeyPacket").or_else(|| text(event, "SharedKeyPacket")))?;
        let calendar_key = open(text(event, "CalendarKeyPacket"))?;
        let parts = |field: &str, key: Option<&SessionKey>| event[field].as_array().into_iter().flatten().map(|part| part_text(part, key)).collect::<Result<Vec<_>, _>>();
        let shared = parts("SharedEvents", shared_key.as_ref())?;
        let personal = parts("CalendarEvents", calendar_key.as_ref())?;
        let guests = parts("AttendeesEvents", shared_key.as_ref())?;

        let mut vevent = Component::new("vevent");
        for part in shared.iter().chain(&personal) {
            if let Some(component) = parse_part(part)? {
                vevent.properties.extend(component.properties);
            }
        }
        let mut attendees = Vec::new();
        for part in &guests {
            if let Some(component) = parse_part(part)? {
                attendees.extend(component.many("attendee").iter().cloned().map(|guest| with_answer(guest, &event["AttendeesInfo"]["Attendees"], shared_key.as_ref())));
            }
        }
        // (The guests are in a part of their own; an event without one has none, whatever another part says.)
        let own = participation(vevent.one("organizer"), &attendees, self.addresses);
        if !attendees.is_empty() {
            vevent.properties.insert("attendee".into(), Slot::Many(attendees));
        }
        if let Some(colour) = text(event, "Color") {
            vevent.set("color", Property::new(Value::Text(colour.into())));
        }

        let full_day = event["FullDay"] == 1;
        let is_all_day = vevent.one("dtstart").and_then(|start| start.param("type")).is_some_and(|kind| kind.eq_ignore_ascii_case("date")) || full_day;
        let own_email = own.self_email.as_deref().or_else(|| self.addresses.first().and_then(|address| address["Email"].as_str()));
        let reminders = reminders_of(&event["Notifications"], full_day, self.settings, vevent.text("summary"), own_email).map_err(|error| error.0)?;
        let (start, end) = (event["StartTime"].as_i64().unwrap_or(0), event["EndTime"].as_i64().unwrap_or(0));
        let time = |name: &str, at: i64| vevent.one(name).map(|property| match &property.value {
            _ if !is_all_day => iso_string(at * 1000),
            Value::Date(date) => format!("{}-{:02}-{:02}", date.year, date.month, date.day),
            Value::DateTime { at, .. } => format!("{}-{:02}-{:02}", at.date.year, at.date.month, at.date.day),
            _ => String::new(),
        });
        let owned = |name: &str| vevent.text(name).map(str::to_string);
        Ok(DecryptedEvent {
            title: owned("summary"),
            summary: owned("summary"),
            description: owned("description"),
            location: owned("location"),
            status: owned("status"),
            sequence: vevent.one("sequence").and_then(|sequence| if let Value::Integer(number) = sequence.value { Some(number) } else { None }),
            start_time: time("dtstart", start),
            end_time: time("dtend", end),
            start_timestamp: start,
            end_timestamp: end,
            timezone: vevent.one("dtstart").and_then(|start| start.param("tzid")).filter(|tzid| !tzid.is_empty()).or_else(|| event["StartTimezone"].as_str()).map(str::to_string),
            is_all_day,
            uid: event["UID"].as_str().unwrap_or("").into(),
            id: event["ID"].as_str().unwrap_or("").into(),
            participation: (vevent.one("organizer").is_some() || !vevent.many("attendee").is_empty()).then_some(own),
            reminders,
            conference: conference_of(&vevent),
            vevent,
        })
    }
}

pub fn synced(calendar_id: &str, raw: Json, decrypted: std::sync::Arc<DecryptedEvent>) -> SyncedEvent {
    let filled = |text: &Option<String>| text.clone().unwrap_or_default();
    let number = |field: &str| raw[field].as_i64().filter(|&number| number != 0);
    let (start, end) = (raw["StartTime"].as_i64().unwrap_or(0), raw["EndTime"].as_i64().unwrap_or(0));
    let mut event = SyncedEvent {
        calendar_id: calendar_id.into(),
        event_id: decrypted.id.clone(),
        uid: decrypted.uid.clone(),
        title: filled(&decrypted.summary),
        description: filled(&decrypted.description),
        location: filled(&decrypted.location),
        start_timestamp: start,
        end_timestamp: end,
        timezone: decrypted.timezone.clone().filter(|zone| !zone.is_empty()).unwrap_or_else(|| "UTC".into()),
        is_all_day: decrypted.is_all_day,
        modified_timestamp: number("ModifyTime").or_else(|| number("CreateTime")).or_else(|| number("EndTime")).unwrap_or(start),
        content_hash: String::new(),
        raw,
        decrypted,
    };
    // The same JSON text, field by field, as JavaScript's JSON.stringify in the TypeScript library.
    let hashed = json!({
        "calendarId": event.calendar_id, "eventId": event.event_id, "uid": event.uid, "title": event.title, "description": event.description, "location": event.location,
        "startTimestamp": event.start_timestamp, "endTimestamp": event.end_timestamp, "timezone": event.timezone, "isAllDay": event.is_all_day, "modifiedTimestamp": event.modified_timestamp
    });
    event.content_hash = hex::encode(Sha256::digest(hashed.to_string()));
    event
}

/// The events in an iCalendar text a calendar app sent, as the library works with them: with an end instead of a
/// DURATION (Proton only stores ends), and with the names Proton accepts for time zones.
pub fn incoming(text: &str) -> Result<Vec<Component>, String> {
    Ok(crate::busy::events_in(text)?.into_iter().map(crate::zones::with_supported_zones).collect())
}
