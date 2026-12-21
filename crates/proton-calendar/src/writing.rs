//! An event as Proton's API takes it: split into the parts it stores, signed with your address's key and encrypted.
//!
//! Upstream: @proton/shared/lib/calendar/{serialize,formatData,veventHelper}.ts, crypto/encrypt.ts, constants.ts (WebClients
//! 01c27d31ba); client/src/proton-calendar-api.ts.

use std::collections::HashMap;

use base64::{Engine, engine::general_purpose::{STANDARD as BASE64, URL_SAFE_NO_PAD}};
use indexmap::IndexMap;
use serde_json::{Map, Value as Json, json};

use crate::{
    crypto::{CryptoError, PrivateKey, PublicKey, SessionKey},
    ical::{Component, Property, Slot, Value, serialize},
    people::{api_partstat, token_of},
    recurrence::{end_instant, instant},
    reminders::Notification,
    time::DAY,
};

const SHARED_SIGNED: [&str; 10] = ["uid", "dtstamp", "dtstart", "dtend", "recurrence-id", "rrule", "exdate", "organizer", "sequence", "x-pm-conference-id"];
const SHARED_ENCRYPTED: [&str; 7] = ["uid", "dtstamp", "created", "description", "summary", "location", "x-pm-conference-url"];
const CALENDAR_SIGNED: [&str; 5] = ["uid", "dtstamp", "exdate", "status", "transp"];
const CALENDAR_ENCRYPTED: [&str; 3] = ["uid", "dtstamp", "comment"];
/// Not for the part with "everything else".
const ELSEWHERE: [&str; 3] = ["attendee", "encryptedTitle", "color"];

fn wrapped(event: &Component) -> String {
    format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{}\r\nEND:VCALENDAR", serialize(event))
}

/// `None` when there is nothing in it beyond what says which event it is.
fn part(event: &Component, names: &[&str]) -> Option<String> {
    let part = event.pick(names);
    part.properties.keys().any(|name| name != "uid" && name != "dtstamp").then(|| wrapped(&part))
}

/// A one-day or zero-length end says nothing: Proton stores none.
pub fn without_redundant_end(event: &Component) -> Result<Component, String> {
    let Some(start) = event.one("dtstart") else { return Ok(event.clone()) };
    if event.one("dtend").is_none() {
        return Ok(event.clone());
    }
    let (from, to) = (instant(start)?, end_instant(event)?);
    let redundant = if start.is_all_day() { (to - from).div_euclid(DAY) <= 1 } else { from == to };
    Ok(if redundant { event.without(&["dtend"]) } else { event.clone() })
}

/// The keys an event is written with.
pub struct Keys {
    /// Yours, of the calendar's address: signs.
    pub signer: PrivateKey,
    pub shared: SessionKey,
    pub calendar: Option<SessionKey>,
    /// The calendar's key, when the packets are to go along (a new event).
    pub packets_for: Option<PublicKey>,
}

#[derive(Default)]
pub struct Extras<'a> {
    /// `None`: the calendar's default reminders.
    pub notifications: Option<Json>,
    /// New guests with a Proton account: the event's key for each, so that it shows up in their calendar.
    pub added: Vec<(String, PublicKey)>,
    pub removed: Vec<String>,
    /// An occurrence that is cancelled together with this change.
    pub cancelled_occurrence: Option<&'a Component>,
    /// Guests' notes with their answers, by token, as Proton stores them.
    pub comments: HashMap<String, Json>,
}

impl Extras<'_> {
    pub fn with_notifications(notifications: Option<Vec<Notification>>) -> Self {
        Extras { notifications: notifications.map(|list| json!(list)), ..Default::default() }
    }
}

/// The fields of an event in an events/sync request.
pub fn payload(event: &Component, keys: &Keys, extras: &Extras) -> Result<Map<String, Json>, CryptoError> {
    const SIGNED: i64 = 2;
    const ENCRYPTED_AND_SIGNED: i64 = 3;
    let signed = |text: &str| Ok::<_, CryptoError>(json!({ "Type": SIGNED, "Data": text, "Signature": keys.signer.sign(text.as_bytes())? }));
    let encrypted = |text: &str, key: &SessionKey| Ok::<_, CryptoError>(json!({ "Type": ENCRYPTED_AND_SIGNED, "Data": BASE64.encode(key.encrypt(text.as_bytes())?), "Signature": keys.signer.sign(text.as_bytes())? }));
    let mut out = Map::new();
    out.insert("Notifications".into(), extras.notifications.clone().unwrap_or(Json::Null));
    out.insert("Color".into(), event.text("color").filter(|colour| !colour.is_empty()).map_or(Json::Null, |colour| json!(colour)));

    let mut shared_secret = event.pick(&SHARED_ENCRYPTED);
    let known = |name: &str| SHARED_SIGNED.contains(&name) || SHARED_ENCRYPTED.contains(&name) || CALENDAR_SIGNED.contains(&name) || CALENDAR_ENCRYPTED.contains(&name) || ELSEWHERE.contains(&name);
    shared_secret.properties.extend(event.properties.iter().filter(|(name, _)| !known(name)).map(|(name, slot)| (name.clone(), slot.clone())));
    out.insert("SharedEventContent".into(), json!([signed(&wrapped(&event.pick(&SHARED_SIGNED)))?, encrypted(&wrapped(&shared_secret), &keys.shared)?]));
    if let Some(cancelled) = extras.cancelled_occurrence {
        out.insert("CancelledOccurrenceContent".into(), json!([signed(&wrapped(&cancelled.pick(&SHARED_SIGNED)))?]));
    }
    if let Some(calendar) = &keys.packets_for {
        out.insert("SharedKeyPacket".into(), json!(BASE64.encode(calendar.packet(&keys.shared)?)));
    }

    let mut calendar_parts = Vec::new();
    if let Some(text) = part(event, &CALENDAR_SIGNED) {
        calendar_parts.push(signed(&text)?);
    }
    if let (Some(text), Some(key)) = (part(event, &CALENDAR_ENCRYPTED), &keys.calendar) {
        calendar_parts.push(encrypted(&text, key)?);
        if let Some(calendar) = &keys.packets_for {
            out.insert("CalendarKeyPacket".into(), json!(BASE64.encode(calendar.packet(key)?)));
        }
    }
    if !calendar_parts.is_empty() {
        out.insert("CalendarEventContent".into(), calendar_parts.into());
    }

    // Guests: who they are is encrypted, their answers are not.
    let guests = event.many("attendee");
    let token = |guest: &Property| token_of(guest).unwrap_or("").to_string();
    if !guests.is_empty() {
        let mut list = event.pick(&["uid"]);
        list.properties.insert("attendee".into(), Slot::Many(guests.iter().map(|guest| {
            let mut guest = guest.clone();
            guest.params.shift_remove("partstat");
            let token = token(&guest);
            guest.params.shift_remove("x-pm-token");
            guest.with("x-pm-token", token)
        }).collect()));
        out.insert("AttendeesEventContent".into(), json!([encrypted(&wrapped(&list), &keys.shared)?]));
    }
    out.insert("Attendees".into(), guests.iter().map(|guest| {
        let token = token(guest);
        json!({ "Status": api_partstat(guest.param("partstat").unwrap_or("")), "Comment": extras.comments.get(&token).cloned().unwrap_or(Json::Null), "Token": token })
    }).collect());
    if !extras.removed.is_empty() {
        out.insert("RemovedAttendeeAddresses".into(), json!(extras.removed));
    }
    if !extras.added.is_empty() {
        let added: IndexMap<&str, &PublicKey> = extras.added.iter().map(|(email, key)| (email.as_str(), key)).collect();
        let added = added.into_iter().map(|(email, key)| Ok(json!({ "Email": email, "AddressKeyPacket": BASE64.encode(key.packet(&keys.shared)?) }))).collect::<Result<Vec<_>, CryptoError>>()?;
        out.insert("AddedProtonAttendees".into(), added.into());
    }
    Ok(out)
}

/// Whether the event has something only your copy of it holds (a note): that takes a key of its own.
pub fn has_calendar_secret(event: &Component) -> bool {
    part(event, &CALENDAR_ENCRYPTED).is_some()
}

/// A UID the way Proton Calendar makes them.
pub fn new_uid() -> String {
    format!("{}@proton.me", URL_SAFE_NO_PAD.encode(rand::random::<[u8; 21]>()))
}

/// Proton keeps the last 191 characters of a UID.
pub fn supported_uid(uid: &str) -> String {
    const LENGTH: usize = 191;
    let units: Vec<u16> = uid.encode_utf16().collect();
    String::from_utf16_lossy(&units[units.len().saturating_sub(LENGTH)..])
}

/// What of an event a calendar app sends goes to Proton, and what Proton wants besides. `current`: the SEQUENCE Proton
/// has, for an event that exists: the new one must be greater, or a change of the time is refused.
pub fn prepared(mut event: Component, current: Option<i64>, now: i64) -> Component {
    event.components.clear(); // (alarms are decided apart, see reminders.rs)
    event.set("dtstamp", Property::utc(now));
    if event.uid().is_empty() {
        event.set_text("uid", format!("{}@proton.me", uuid::Uuid::new_v4()));
    }
    if event.one("dtend").is_none() && event.one("duration").is_none() && let Some(start) = event.one("dtstart").cloned() {
        event.set("dtend", end_for(&start));
    }
    let sent = event.sequence().unwrap_or(0);
    event.set_sequence(current.map_or(sent.max(0), |current| current.max(sent) + 1));
    // Proton knows CONFIRMED and CANCELLED only (0.49.12).
    if event.text("status").is_none_or(|status| status.is_empty() || status.eq_ignore_ascii_case("TENTATIVE")) {
        event.set_text("status", "CONFIRMED");
    }
    event.remove(&["created", "last-modified", "x-apple-structured-location", "x-apple-travel-advisory-behavior", "url", "class"]);
    keep_free(&mut event);
    // Empty conference properties are the bridge's "link removed" (0.34.2).
    for name in ["x-pm-conference-id", "x-pm-conference-url"] {
        if event.one(name).is_some() && event.trimmed(name).is_none() {
            event.remove(&[name]);
        }
    }
    event
}

/// "Show time as free" is stored, busy is what goes without saying (0.49.7).
pub fn keep_free(event: &mut Component) {
    if event.text("transp").is_some_and(|transp| transp.eq_ignore_ascii_case("TRANSPARENT")) {
        event.set_text("transp", "TRANSPARENT");
    } else {
        event.remove(&["transp"]);
    }
}

/// The end of an event that names none: a day after a day, no length otherwise (RFC 5545).
pub fn end_for(start: &Property) -> Property {
    match start.value {
        Value::Date(date) => Property { value: Value::Date(crate::time::DateTime::from_unix_ms(date.midnight().to_unix_ms() + DAY).date), params: start.params.clone() },
        _ => start.clone(),
    }
}
