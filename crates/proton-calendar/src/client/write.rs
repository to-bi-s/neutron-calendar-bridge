//! Writing: events without other people, reminders, and the calendars themselves.
//!
//! Upstream: client/src/proton-calendar-api.ts (`createEvent`, `updateEvent`, `syncSeries`, `setEventReminders`,
//! `updateCalendarAppearance`, `createCalendar`); @proton/shared/lib/calendar/crypto/keys/helpers.ts `getCreationKeys`.

use std::sync::Arc;

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use serde::Deserialize;
use serde_json::{Map, Value as Json, json};

use super::{Account, Calendar, Client};
use crate::{
    colours::proton_colour,
    crypto::{PrivateKey, SessionKey, new_calendar_key, open_session_key},
    error::{Error, Result},
    events::{DecryptedEvent, Reader},
    ical::{Component, Property},
    people::is_active,
    reminders::{Notification, decide, notifications_in, parse_alarms, same_notifications},
    time::DateTime,
    video::{Conference, conference_of, set_conference},
    writing::{Extras, Keys, has_calendar_secret, payload, prepared},
    zones,
};

/// Changing an event with other people needs emails; that goes through the organizer's functions.
pub const PARTICIPANTS_WRITE_REFUSED: &str = "This event has an organizer or guests. Changing it needs invitation emails, which are not supported yet; change it in Proton Calendar instead.";

/// A plain event, from its fields.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventData {
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub location: String,
    /// Unix seconds.
    pub start_time: i64,
    pub end_time: i64,
    #[serde(default)]
    pub timezone: String,
    #[serde(default)]
    pub is_all_day: bool,
    /// `BEGIN:VALARM … END:VALARM`; absent: the calendar's default reminders.
    #[serde(default)]
    pub alarms: Option<Vec<String>>,
    /// Absent: an event that exists keeps the one it has. `Some(None)`: none.
    #[serde(default, deserialize_with = "some")]
    pub conference: Option<Option<Conference>>,
}

/// `null` in JSON is something else than nothing.
fn some<'de, D: serde::Deserializer<'de>>(value: D) -> std::result::Result<Option<Option<Conference>>, D::Error> {
    Option::deserialize(value).map(Some)
}

/// One event of a series (or a single one), and which of Proton's it is.
pub struct SeriesComponent {
    pub event_id: Option<String>,
    pub event: Component,
}

/// What a calendar looks like.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Appearance {
    pub name: Option<String>,
    pub color: Option<String>,
    pub description: Option<String>,
    /// New calendars only: the address they are for.
    pub address: Option<String>,
}

fn other(message: impl Into<String>) -> Error {
    Error::Other(message.into())
}

/// The event has an organizer with guests, or is an invitation. By the lists Proton sends, so also when it cannot be
/// decrypted; not by IsOrganizer, which imported events carry without reason.
pub(crate) fn has_participants(event: &Json) -> bool {
    let filled = |list: &Json| list.as_array().is_some_and(|list| !list.is_empty());
    filled(&event["AttendeesEvents"]) || filled(&event["AttendeesInfo"]["Attendees"])
}

fn named(appearance: &Appearance, known: &str) -> Result<String> {
    let name = appearance.name.as_deref().unwrap_or(known).trim();
    if name.is_empty() || name.encode_utf16().count() > 100 {
        return Err(other("A calendar name has 1 to 100 characters"));
    }
    Ok(name.into())
}

fn cut(text: &str, length: usize) -> String {
    text.chars().take(length).collect()
}

impl Account {
    /// The key an address signs with.
    pub(super) fn signer(&self, address_id: &str) -> Result<PrivateKey> {
        self.keys.addresses.get(address_id).and_then(|keys| keys.first()).map(|key| key.key.clone()).ok_or_else(|| other("Address primary private key not found"))
    }

    /// The key for writing to a calendar: of the address it belongs to, else of the first address that has one.
    fn signer_for(&self, calendar: &Calendar) -> Result<PrivateKey> {
        let of_member = self.addresses.iter().find(|address| address["Email"].as_str() == calendar.member_email.as_deref());
        of_member.into_iter().chain(&self.addresses).filter_map(|address| address["ID"].as_str()).find_map(|id| self.signer(id).ok()).ok_or_else(|| other("Address primary private key not found"))
    }

    /// The session keys of an event: the shared one, and the one for what only your copy holds.
    pub(super) fn session_keys(&self, event: &Json, calendar: &Calendar) -> Result<(Option<SessionKey>, Option<SessionKey>)> {
        let packet = |field: &str| event[field].as_str().filter(|packet| !packet.is_empty());
        // An invitation Proton added by itself is encrypted to the address, not to the calendar.
        let keys = match (packet("AddressKeyPacket"), event["AddressID"].as_str()) {
            (Some(_), Some(address)) => self.keys.of_address(address),
            _ => calendar.keys.clone(),
        };
        let open = |packet: Option<&str>| packet.map(|packet| open_session_key(packet, &keys)).transpose();
        Ok((open(packet("AddressKeyPacket").or_else(|| packet("SharedKeyPacket")))?, open(packet("CalendarKeyPacket"))?))
    }

    /// What an event is written with: the keys it has, or new ones for a new event.
    pub(super) fn writing_keys(&self, signer: PrivateKey, existing: Option<&Json>, calendar: &Calendar, event: &Component) -> Result<Keys> {
        let primary = || calendar.primary.as_ref().map(PrivateKey::public).ok_or_else(|| other("Calendar primary key not found"));
        let (shared, own) = match existing {
            Some(existing) => self.session_keys(existing, calendar)?,
            None => (None, None),
        };
        let secret = has_calendar_secret(event);
        let packets_for = if existing.is_none() || secret && own.is_none() { Some(primary()?) } else { None };
        let shared = match shared {
            Some(key) => key,
            None if existing.is_none() => SessionKey::generate()?,
            None => return Err(other("Could not read the key of this event")),
        };
        Ok(Keys { signer, shared, calendar: if secret { Some(own.map_or_else(SessionKey::generate, Ok)?) } else { None }, packets_for })
    }

    pub(super) fn read(&self, event: &Json, calendar: &Calendar) -> Result<DecryptedEvent> {
        let address_keys = self.all_address_keys();
        Reader { calendar_keys: &calendar.keys, address_keys: &address_keys, addresses: &self.addresses, settings: &calendar.settings }.read(event).map_err(Error::Other)
    }
}

/// What other people on an event may do with it: guests only see it.
pub(super) const GUESTS_SEE: i64 = 1;
const PLAIN: i64 = 3;

/// An operation of an events/sync request that creates an event.
pub(super) fn create_operation(mut event: Map<String, Json>, permissions: i64) -> Json {
    event.insert("Permissions".into(), json!(permissions));
    event.insert("IsPersonalSingleEdit".into(), json!(false));
    json!({ "Overwrite": 0, "Event": event })
}

pub(super) fn update_operation(id: &str, mut event: Map<String, Json>, permissions: i64, breaking: bool, personal_single_edit: bool) -> Json {
    event.insert("Permissions".into(), json!(permissions));
    event.insert("IsOrganizer".into(), json!(1));
    event.insert("IsBreakingChange".into(), json!(i64::from(breaking)));
    event.insert("IsPersonalSingleEdit".into(), json!(personal_single_edit));
    json!({ "ID": id, "Event": event })
}

pub(super) fn delete_operation(id: &str) -> Json {
    json!({ "ID": id, "DeletionReason": 0 })
}

impl Client {
    /// An event as Proton's API has it; `None` when there is none with this ID.
    pub(super) async fn event(&self, calendar_id: &str, event_id: &str) -> Result<Option<Json>> {
        let mut answer = self.send("GET", &format!("calendar/v1/{calendar_id}/events/{event_id}"), &[], None).await?;
        Ok((answer.status == 200).then(|| answer.data["Event"].take()).filter(Json::is_object))
    }

    /// Forgets what was read of a calendar, after a change.
    pub(super) fn forget(&self, calendar_id: &str) {
        self.state().windows.retain(|(calendar, _, _), _| calendar != calendar_id);
    }

    /// One request with several operations, of which Proton does all or none. What comes back: the event of each
    /// operation (none for a deletion).
    ///
    /// Proton may have done it although it answers with a server error (seen in phase 1 of the rewrite), so then the
    /// events are looked up before this counts as failed: otherwise the next try writes them twice.
    pub(super) async fn sync(&self, calendar_id: &str, operations: &[Json]) -> Result<Vec<Option<Json>>> {
        let calendar = self.calendar(calendar_id).await?;
        let body = json!({ "MemberID": calendar.member_id, "Events": operations });
        let result = match self.api("PUT", &format!("calendar/v1/{calendar_id}/events/sync"), &[], Some(&body)).await {
            Ok(answer) => confirmed(operations, &answer),
            Err(error) if error.is_server_trouble() => match self.done_all_the_same(calendar_id, operations).await {
                Some(events) => {
                    log::warn!("[proton] the change was saved, although Proton answered with an error ({error})");
                    Ok(events)
                }
                None => Err(error),
            },
            Err(error) => Err(error),
        };
        self.forget(calendar_id);
        result
    }

    async fn done_all_the_same(&self, calendar_id: &str, operations: &[Json]) -> Option<Vec<Option<Json>>> {
        let signed = |operation: &Json| operation["Event"]["SharedEventContent"][0]["Data"].as_str().map(str::to_string);
        if operations.iter().any(|operation| signed(operation).is_none()) {
            return None; // (a deletion is safe to do again)
        }
        let uid = signed(&operations[0])?.lines().find_map(|line| line.strip_prefix("UID:").map(str::to_string))?;
        let query = [("UID", uid), ("Page", "0".into()), ("PageSize", "100".into())];
        let answer = self.send("GET", &format!("calendar/v1/{calendar_id}/events"), &query, None).await.ok()?;
        let stored = answer.data["Events"].as_array()?;
        // (the signed part says it all: it has the time of this very writing in it)
        operations.iter().map(|operation| {
            let sent = signed(operation)?;
            let same = |event: &&Json| event["SharedEvents"].as_array().is_some_and(|parts| parts.iter().any(|part| part["Data"].as_str() == Some(sent.as_str())));
            stored.iter().find(same).cloned().map(Some)
        }).collect()
    }

    /// Creates a plain event; its ID at Proton comes back.
    pub async fn create_event(&self, calendar_id: &str, data: &EventData) -> Result<String> {
        let (account, calendar) = (self.account()?, self.calendar(calendar_id).await?);
        let event = self.event_of(data, None, data.conference.clone().flatten().as_ref());
        let keys = account.writing_keys(account.signer_for(&calendar)?, None, &calendar, &event)?;
        let extras = Extras::with_notifications(self.reminders_for(&event, data, &calendar, true));
        let mut fields = payload(&event, &keys, &extras)?;
        let zone = zones::supported_tzid(&data.timezone);
        for (name, value) in [
            ("IsOrganizer", json!(1)), ("StartTime", json!(data.start_time)), ("StartTimezone", json!(zone)), ("EndTime", json!(data.end_time)), ("EndTimezone", json!(zone)),
            ("FullDay", json!(i64::from(data.is_all_day))), ("UID", json!(event.uid())),
        ] {
            fields.insert(name.into(), value);
        }
        let saved = self.sync(calendar_id, &[create_operation(fields, PLAIN)]).await?;
        saved.into_iter().flatten().next().and_then(|event| event["ID"].as_str().map(str::to_string)).ok_or_else(|| other("Failed to create event"))
    }

    /// Writes a plain event anew from its fields.
    pub async fn update_event(&self, calendar_id: &str, event_id: &str, data: &EventData) -> Result<()> {
        let (account, calendar) = (self.account()?, self.calendar(calendar_id).await?);
        let existing = self.event(calendar_id, event_id).await?.ok_or_else(|| other("Event not found"))?;
        if has_participants(&existing) {
            return Err(other(PARTICIPANTS_WRITE_REFUSED)); // (this would wipe the list of guests)
        }
        let known = account.read(&existing, &calendar).ok();
        // Calendar apps never send the meeting room, so it stays unless the caller says otherwise.
        let conference = match &data.conference {
            Some(conference) => conference.clone(),
            None => known.as_ref().and_then(|event| conference_of(&event.vevent)),
        };
        let mut event = self.event_of(data, existing["UID"].as_str(), conference.as_ref());
        event.set_sequence(known.and_then(|event| event.sequence).unwrap_or(0) + 1);
        let keys = account.writing_keys(account.signer_for(&calendar)?, Some(&existing), &calendar, &event)?;
        let extras = Extras::with_notifications(self.reminders_for(&event, data, &calendar, false));
        self.sync(calendar_id, &[update_operation(event_id, payload(&event, &keys, &extras)?, PLAIN, false, false)]).await.map(|_| ())
    }

    pub async fn delete_event(&self, calendar_id: &str, event_id: &str) -> Result<()> {
        // Guests would have to be told, and an organizer.
        if self.event(calendar_id, event_id).await?.is_some_and(|event| has_participants(&event)) {
            return Err(other(PARTICIPANTS_WRITE_REFUSED));
        }
        self.sync(calendar_id, &[delete_operation(event_id)]).await.map(|_| ())
    }

    /// Writes a whole series (its main event and its changed occurrences) or a single event in one request, and removes
    /// what is no longer part of it. The events' IDs at Proton come back, in order.
    pub async fn sync_series(&self, calendar_id: &str, components: Vec<SeriesComponent>, delete: &[String]) -> Result<Vec<String>> {
        if components.is_empty() && delete.is_empty() {
            return Ok(Vec::new());
        }
        if components.windows(2).any(|pair| pair[0].event.uid() != pair[1].event.uid()) {
            return Err(other("All components of a series must share one UID"));
        }
        if components.iter().any(|component| component.event.one("organizer").is_some() || component.event.one("attendee").is_some()) {
            return Err(other(PARTICIPANTS_WRITE_REFUSED));
        }
        let (account, calendar) = (self.account()?, self.calendar(calendar_id).await?);
        let signer = account.signer_for(&calendar)?;
        let mut known = Vec::new();
        for component in &components {
            let existing = match &component.event_id {
                Some(id) => Some(self.event(calendar_id, id).await?.ok_or_else(|| other(format!("Proton event {id} not found")))?),
                None => None,
            };
            if existing.as_ref().is_some_and(has_participants) {
                return Err(other(PARTICIPANTS_WRITE_REFUSED));
            }
            known.push(existing);
        }
        // Proton gives a plain event a UID of its own, and takes no other for it later: one that starts to repeat keeps it,
        // and its changed occurrences get the same. (The calendar app goes on with the UID it made.)
        let uid = known.iter().flatten().find_map(|event| event["UID"].as_str()).map(str::to_string);
        let mut events: Vec<Component> = components.iter().zip(&known).map(|(component, existing)| {
            let current = existing.as_ref().and_then(|event| account.read(event, &calendar).ok()?.sequence);
            let mut event = prepared(component.event.clone(), current, self.control.now());
            if let Some(uid) = &uid {
                event.set_text("uid", uid.as_str());
            }
            event
        }).collect();
        // Proton refuses a changed occurrence with a lower sequence number than the series (an app that has not read the
        // series again since its last save does not know the number Proton gave it).
        let of_series = events.iter().find(|event| event.one("recurrence-id").is_none()).and_then(Component::sequence).unwrap_or(0);
        for event in events.iter_mut().filter(|event| event.one("recurrence-id").is_some() && event.sequence().unwrap_or(0) < of_series) {
            event.set_sequence(of_series);
        }
        let mut operations = Vec::new();
        for ((component, existing), event) in components.iter().zip(known).zip(events) {
            // A changed occurrence carries the alarms its app shows, so none means none; only a new event gets the defaults.
            let is_new = existing.is_none() && component.event.one("recurrence-id").is_none();
            let notifications = decide(&component.event, &calendar.settings, is_new, &zones::local());
            let keys = account.writing_keys(signer.clone(), existing.as_ref(), &calendar, &event)?;
            let mut fields = payload(&event, &keys, &Extras::with_notifications(notifications))?;
            operations.push(match &component.event_id {
                Some(id) => update_operation(id, fields, PLAIN, false, false),
                None => {
                    fields.insert("IsOrganizer".into(), json!(1));
                    create_operation(fields, PLAIN)
                }
            });
        }
        for id in delete {
            if self.event(calendar_id, id).await?.is_some_and(|event| has_participants(&event)) {
                return Err(other(PARTICIPANTS_WRITE_REFUSED));
            }
            operations.push(delete_operation(id));
        }
        let saved = self.sync(calendar_id, &operations).await.map_err(|error| match error {
            Error::Api { status, code, message } => Error::Api { status, code, message: format!("Proton rejected the series update: {message}") },
            error => error,
        })?;
        components.iter().zip(saved).map(|(component, saved)| {
            component.event_id.clone().or_else(|| saved?["ID"].as_str().map(str::to_string)).ok_or_else(|| other("Proton did not return an ID for a created event"))
        }).collect()
    }

    /// Sets an event's reminders alone, through its personal part: nobody is emailed, and the event stays as it is. Works
    /// for invitations as well. False when Proton has the same ones already.
    pub async fn set_event_reminders(&self, calendar_id: &str, event_id: &str, alarms: &[String]) -> Result<bool> {
        let (account, calendar) = (self.account()?, self.calendar(calendar_id).await?);
        let existing = self.event(calendar_id, event_id).await?.ok_or_else(|| other("Event not found"))?;
        let mut event = account.read(&existing, &calendar)?.vevent.pick(&["dtstart"]);
        if event.one("dtstart").is_none() {
            return Err(other("The event could not be read"));
        }
        event.components = parse_alarms(alarms);
        let wanted = decide(&event, &calendar.settings, false, &zones::local());
        let current = notifications_in(&existing["Notifications"]);
        let same = match (&wanted, &current) {
            (None, None) => true,
            (Some(wanted), Some(current)) => same_notifications(wanted, current),
            _ => false,
        };
        if same {
            return Ok(false);
        }
        self.put_personal_part(calendar_id, &existing, json!(wanted)).await?;
        Ok(true)
    }

    /// The reminders and the colour, which only you see.
    pub(super) async fn put_personal_part(&self, calendar_id: &str, event: &Json, notifications: Json) -> Result<()> {
        let colour = event["Color"].as_str().filter(|colour| !colour.is_empty());
        let path = format!("calendar/v1/{calendar_id}/events/{}/personal", event["ID"].as_str().unwrap_or(""));
        self.api("PUT", &path, &[], Some(&json!({ "Notifications": notifications, "Color": colour }))).await?;
        self.forget(calendar_id);
        Ok(())
    }

    fn event_of(&self, data: &EventData, uid: Option<&str>, conference: Option<&Conference>) -> Component {
        let zone = zones::supported_tzid(&data.timezone);
        let zone = if zone.is_empty() { "UTC" } else { &zone };
        let time = |seconds: i64| {
            let utc = DateTime::from_unix_ms(seconds * 1000);
            let wall = zones::from_utc(utc, zone).unwrap_or(utc).to_unix_ms();
            let time = Property::at(wall, data.is_all_day, None);
            if data.is_all_day { time } else { time.with("tzid", zone) }
        };
        let mut event = Component::new("vevent");
        event.set_text("uid", uid.map_or_else(|| format!("{}@proton.me", uuid::Uuid::new_v4()), str::to_string));
        event.set("dtstamp", Property::utc(self.control.now())).set("dtstart", time(data.start_time)).set("dtend", time(data.end_time));
        event.set_text("summary", &data.title).set_text("description", &data.description).set_text("location", &data.location);
        event.set_sequence(0).set_text("status", "CONFIRMED");
        set_conference(&mut event, conference);
        event
    }

    fn reminders_for(&self, event: &Component, data: &EventData, calendar: &Calendar, is_new: bool) -> Option<Vec<Notification>> {
        let mut event = event.pick(&["dtstart"]);
        event.components = parse_alarms(data.alarms.as_ref()?);
        decide(&event, &calendar.settings, is_new, &zones::local())
    }

    /// Renames or recolours a calendar, for you: name, colour and description are your membership's, so this works for
    /// calendars shared with you and subscribed ones as well.
    pub async fn update_calendar(&self, calendar_id: &str, changes: &Appearance) -> Result<()> {
        let calendar = self.list_calendars().await?.into_iter().find(|calendar| calendar.id == calendar_id && !calendar.member_id.is_empty()).ok_or_else(|| other("Calendar not found"))?;
        let name = named(changes, &calendar.name)?;
        let wanted = changes.color.as_deref();
        let colour = proton_colour(wanted.unwrap_or(&calendar.color), wanted.map(|_| calendar.color.as_str())).ok_or_else(|| other(format!("Not a colour: {}", wanted.unwrap_or(&calendar.color))))?;
        // (a calendar hidden in Proton Calendar stays hidden)
        let body = json!({ "Name": name, "Color": colour, "Description": cut(changes.description.as_deref().unwrap_or(&calendar.description), 255), "Display": calendar.display.unwrap_or(1) });
        self.api("PUT", &format!("calendar/v1/{calendar_id}/members/{}", calendar.member_id), &[], Some(&body)).await.map(|_| ())
    }

    /// Creates a personal calendar, and its key. Its ID comes back.
    pub async fn create_calendar(&self, appearance: &Appearance) -> Result<String> {
        let account = self.account()?;
        let name = named(appearance, "")?;
        let wanted = appearance.address.as_deref().unwrap_or("").trim().to_lowercase();
        let own = self.list_addresses();
        let chosen = if wanted.is_empty() { own.iter().find(|address| address.active).or(own.first()) } else { own.iter().find(|address| address.active && address.email.to_lowercase() == wanted) };
        let chosen = chosen.ok_or_else(|| other(if wanted.is_empty() { "No address to own the calendar".into() } else { format!("\"{}\" is not an active address of this account", appearance.address.as_deref().unwrap_or("")) }))?;
        let address_id = account.addresses.iter().find(|address| address["Email"] == chosen.email.as_str()).and_then(|address| address["ID"].as_str()).unwrap_or("");
        let key = account.signer(address_id).map_err(|_| other("Primary address key is not decrypted"))?;
        let colour = appearance.color.as_deref().filter(|colour| !colour.is_empty()).unwrap_or("#5252CC");
        let colour = proton_colour(colour, None).ok_or_else(|| other(format!("Not a colour: {colour}")))?;
        let body = json!({ "Name": name, "Color": colour, "Description": cut(appearance.description.as_deref().unwrap_or(""), 255), "Display": 1, "AddressID": address_id });
        let made = self.api("POST", "calendar/v1", &[], Some(&body)).await?;
        let id = made["Calendar"]["ID"].as_str().filter(|id| !id.is_empty()).ok_or_else(|| other("Proton did not return the new calendar"))?.to_string();
        let setup = async {
            let new = new_calendar_key(&key)?;
            let body = json!({ "AddressID": address_id, "Signature": new.signature, "PrivateKey": new.private_key, "Passphrase": { "DataPacket": BASE64.encode(new.data_packet), "KeyPacket": BASE64.encode(new.key_packet) } });
            self.api("POST", &format!("calendar/v1/{id}/keys"), &[], Some(&body)).await
        };
        if let Err(error) = setup.await {
            // Without its key the calendar is of no use: taken away again.
            let _ = self.delete_calendar(&id).await;
            return Err(error);
        }
        Ok(id)
    }

    /// Removes a calendar (for tidying up after live tests; the bridge never offers it).
    pub async fn delete_calendar(&self, calendar_id: &str) -> Result<()> {
        self.api("DELETE", &format!("calendar/v1/{calendar_id}"), &[], None).await?;
        self.state().calendars.remove(calendar_id);
        Ok(())
    }

    /// The address a calendar's meeting rooms are hosted by.
    pub(super) async fn host_address(&self, calendar_id: Option<&str>) -> Result<(Arc<Account>, Option<Json>)> {
        let account = self.account()?;
        let member = match calendar_id {
            Some(id) => self.calendar(id).await?.member_email.clone(),
            None => None,
        };
        let address = member.and_then(|email| account.addresses.iter().find(|address| address["Email"] == email.as_str())).or_else(|| account.addresses.iter().find(|address| is_active(address))).or(account.addresses.first()).cloned();
        Ok((account, address))
    }
}

/// Proton's answers are matched by their index; deletions get none. Any error fails the request.
fn confirmed(operations: &[Json], answer: &Json) -> Result<Vec<Option<Json>>> {
    let answers: Vec<(usize, &Json)> = answer["Responses"].as_array().into_iter().flatten().enumerate().map(|(position, entry)| (entry["Index"].as_u64().map_or(position, |index| index as usize), &entry["Response"])).collect();
    if let Some((_, refused)) = answers.iter().find(|(_, response)| response["Code"] != 1000 || response.get("Error").is_some()) {
        let code = refused["Code"].as_i64();
        let message = refused["Error"].as_str().filter(|text| !text.is_empty()).map_or_else(|| format!("Proton refused the change (code {})", code.map_or("unknown".into(), |code| code.to_string())), str::to_string);
        return Err(Error::Api { status: 200, code, message });
    }
    operations.iter().enumerate().map(|(index, operation)| {
        let event = answers.iter().find(|(at, _)| *at == index).map(|(_, response)| response["Event"].clone());
        if event.is_none() && operation.get("DeletionReason").is_none() {
            return Err(other(format!("Proton did not confirm the change (no answer for operation {} of {})", index + 1, operations.len())));
        }
        Ok(event.filter(Json::is_object))
    }).collect()
}
