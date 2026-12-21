//! Reading: calendars, events, change feeds, and what else the bridge asks an account.
//!
//! Upstream: client/src/proton-calendar-api.ts; @proton/shared/lib/calendar/crypto/keys/helpers.ts
//! `getAddressesMembersMap` (WebClients 01c27d31ba).

use std::sync::Arc;

use indexmap::IndexMap;
use serde::Serialize;
use serde_json::Value as Json;
use sha2::{Digest, Sha256};

use super::{Account, Calendar, Client, Kept, refusal};
use crate::{
    crypto::{PrivateKey, import_key, open_passphrase},
    error::{Error, Result},
    events::{DecryptedEvent, Reader, SyncedEvent, synced},
    language::Style,
    feed::{AccountChanges, CalendarChanges, MAX_FEED_PAGES, truthy},
    people::{is_active, is_external},
    transport::Answer,
};

const PAGE_SIZE: usize = 100;
/// Proton answers at most about three months at a time.
const MAX_WINDOW_SECONDS: i64 = 90 * 24 * 60 * 60;
/// Proton lists events with a time and all-day ones, single and recurring, apart.
const EVENT_TYPES: [u8; 4] = [0, 1, 2, 3];
const WINDOW_KEPT_MS: i64 = 30_000;
const MAX_DECRYPTED_KEPT: usize = 10_000;
const INVITE_LOCALE_KEPT_MS: i64 = 10 * 60_000;
const INVITE_LOCALE_RETRY_MS: i64 = 60_000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarInfo {
    pub id: String,
    pub name: String,
    pub color: String,
    pub description: String,
    #[serde(rename = "memberID")]
    pub member_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flags: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display: Option<i64>,
    pub visible: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort_order: Option<i64>,
    /// 0 personal, 1 subscribed, 2 holidays.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permissions: Option<i64>,
    /// Yours, not one someone shared with you.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owned: Option<bool>,
    pub writable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read_only_reason: Option<&'static str>,
}

/// Why events in a calendar cannot be changed (Proton's getIsCalendarWritable, and disabled calendars).
pub fn read_only_reason(kind: Option<i64>, permissions: Option<i64>, flags: Option<i64>) -> Option<&'static str> {
    const WRITE: i64 = 16;
    const DISABLED: i64 = 32 | 64;
    match kind {
        Some(1) => return Some("subscribed calendar"),
        Some(2) => return Some("holidays calendar"),
        Some(kind) if kind != 0 => return Some("calendar type the bridge does not know"),
        _ => {}
    }
    if permissions.is_some_and(|permissions| permissions & WRITE == 0) {
        return Some("calendar shared with you to view only");
    }
    flags.is_some_and(|flags| flags & DISABLED != 0).then_some("disabled calendar")
}

/// One of the account's own addresses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountAddress {
    pub email: String,
    pub display_name: String,
    pub active: bool,
    pub order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactAddress {
    pub email: String,
    pub name: String,
    pub contact_id: String,
}

/// A busy period of another Proton user, in unix seconds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BusySlot {
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BusySchedule {
    /// Proton shares this person's busy times with the account.
    pub accessible: bool,
    pub slots: Vec<BusySlot>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvitationIntake {
    /// Proton adds an invitation to the calendar when its email arrives.
    pub auto_add: Option<bool>,
    pub default_calendar_id: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct DecryptStats {
    pub decrypted: u64,
    /// Served from the copy, because nothing about them changed.
    pub reused: u64,
    pub cached: u64,
}

#[derive(Default)]
pub(super) struct InviteLocale {
    code: Option<String>,
    /// The account's "Time format": 12, 24, or as the region has it.
    hours: Option<u8>,
    read_at: Option<i64>,
    failed_at: Option<i64>,
}

/// Answers to a feed request that mean "this cursor is unknown here".
fn lost_cursor(answer: &Answer) -> bool {
    matches!(answer.status, 400 | 404 | 410 | 422)
}

pub(super) fn owned(value: &Json) -> Option<String> {
    value.as_str().filter(|text| !text.is_empty()).map(str::to_string)
}

pub(super) fn segment(text: &str) -> String {
    text.bytes().map(|byte| if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) { (byte as char).to_string() } else { format!("%{byte:02X}") }).collect()
}

impl Client {
    pub async fn list_calendars(&self) -> Result<Vec<CalendarInfo>> {
        let answer = self.send("GET", "calendar/v1", &[("OrderBy", "1".into()), ("ReturnFlags", "1".into())], None).await?;
        if answer.status != 200 {
            return Err(refusal("Failed to retrieve calendars", &answer));
        }
        Ok(answer.data["Calendars"].as_array().into_iter().flatten().map(|calendar| {
            // The name, the colour, whether it is shown and what you may do are your membership's.
            let member = &calendar["Members"][0];
            let display = member["Display"].as_i64().or_else(|| calendar["Display"].as_i64());
            let (kind, permissions) = (calendar["Type"].as_i64(), member["Permissions"].as_i64());
            let reason = read_only_reason(kind, permissions, member["Flags"].as_i64());
            CalendarInfo {
                id: calendar["ID"].as_str().unwrap_or("").into(),
                name: owned(&member["Name"]).unwrap_or_else(|| "Unnamed Calendar".into()),
                color: owned(&member["Color"]).unwrap_or_else(|| "#5865F2".into()),
                description: owned(&member["Description"]).unwrap_or_default(),
                member_id: member["ID"].as_str().unwrap_or("").into(),
                flags: calendar["Flags"].as_i64(),
                display,
                visible: display != Some(0),
                sort_order: calendar["Order"].as_i64(),
                kind,
                permissions,
                owned: owned(&calendar["Owner"]["Email"]).map(|email| member["Email"] == email),
                writable: reason.is_none(),
                read_only_reason: reason,
            }
        }).collect())
    }

    /// A calendar's keys and settings, read once and kept until the feed says that they changed.
    pub(super) async fn calendar(&self, id: &str) -> Result<Arc<Calendar>> {
        let known = self.state().calendars.get(id).cloned();
        if let Some(calendar) = known {
            return Ok(calendar);
        }
        #[cfg(feature = "suites")]
        if self.credentials.username == "suite" {
            return self.suite_calendar(id).await;
        }
        let account = self.account()?;
        let answer = self.send("GET", &format!("calendar/v2/{id}/bootstrap"), &[], None).await?;
        if answer.status != 200 {
            return Err(refusal("Failed to get calendar bootstrap", &answer));
        }
        let boot = answer.data;
        let name = id.to_string();
        let calendar = tokio::task::spawn_blocking(move || open_calendar(&name, &boot, &account)).await.map_err(|error| Error::Other(error.to_string()))??;
        let calendar = Arc::new(calendar);
        self.state().calendars.insert(id.into(), calendar.clone());
        Ok(calendar)
    }

    /// Every event between two moments (unix seconds), decrypted; those that cannot be are left out and logged.
    pub async fn list_events(&self, calendar_id: &str, start: i64, end: i64) -> Result<Vec<SyncedEvent>> {
        let events = self.events_between(calendar_id, start, end).await?;
        self.decrypt(calendar_id, self.with_all_answers(calendar_id, events).await?).await
    }

    /// Every event with this UID: a series and its changed occurrences, or a single event.
    pub async fn list_events_by_uid(&self, calendar_id: &str, uid: &str) -> Result<Vec<SyncedEvent>> {
        let mut events = Vec::new();
        for page in 0..50 {
            let query = [("UID", uid.to_string()), ("Page", page.to_string()), ("PageSize", PAGE_SIZE.to_string())];
            let mut answer = self.send("GET", &format!("calendar/v1/{calendar_id}/events"), &query, None).await?;
            if answer.status != 200 {
                return Err(refusal("Failed to load events by UID", &answer));
            }
            let Json::Array(mut batch) = answer.data["Events"].take() else { break };
            let full = batch.len() == PAGE_SIZE;
            events.append(&mut batch);
            if !full {
                break;
            }
        }
        self.decrypt(calendar_id, self.with_all_answers(calendar_id, events).await?).await
    }

    async fn events_between(&self, calendar_id: &str, start: i64, end: i64) -> Result<Vec<Json>> {
        let key = (calendar_id.to_string(), start, end);
        let now = self.control.now();
        {
            let mut state = self.state();
            state.windows.retain(|_, (kept_at, _)| now - *kept_at <= WINDOW_KEPT_MS);
            if let Some((_, events)) = state.windows.get(&key) {
                return Ok(events.clone());
            }
        }
        let mut events: IndexMap<String, Json> = IndexMap::new();
        let mut from = start;
        while from <= end {
            let to = (from + MAX_WINDOW_SECONDS - 1).min(end);
            let (a, b, c, d) = tokio::try_join!(
                self.events_of_type(calendar_id, from, to, EVENT_TYPES[0]),
                self.events_of_type(calendar_id, from, to, EVENT_TYPES[1]),
                self.events_of_type(calendar_id, from, to, EVENT_TYPES[2]),
                self.events_of_type(calendar_id, from, to, EVENT_TYPES[3])
            )?;
            for event in [a, b, c, d].into_iter().flatten() {
                events.insert(event["ID"].as_str().unwrap_or("").into(), event);
            }
            from += MAX_WINDOW_SECONDS;
        }
        let mut events: Vec<Json> = events.into_values().collect();
        events.sort_by_key(|event| event["StartTime"].as_i64().unwrap_or(0));
        self.state().windows.insert(key, (now, events.clone()));
        Ok(events)
    }

    async fn events_of_type(&self, calendar_id: &str, start: i64, end: i64, kind: u8) -> Result<Vec<Json>> {
        let mut events = Vec::new();
        for page in 0.. {
            let query = [("Start", start.to_string()), ("End", end.to_string()), ("Timezone", "UTC".into()), ("Type", kind.to_string()), ("Page", page.to_string()), ("PageSize", PAGE_SIZE.to_string())];
            let mut answer = self.send("GET", &format!("calendar/v1/{calendar_id}/events"), &query, None).await?;
            if answer.status != 200 {
                return Err(refusal(&format!("Failed to retrieve events for query type {kind}"), &answer));
            }
            let more = truthy(&answer.data["More"]);
            let Json::Array(mut batch) = answer.data["Events"].take() else { break };
            let last = batch.is_empty() || !more;
            events.append(&mut batch);
            if last {
                break;
            }
        }
        Ok(events)
    }

    /// Listings carry only the first page of the guests' answers: the others are fetched, so that every guest shows
    /// the right one.
    pub(super) async fn with_all_answers(&self, calendar_id: &str, mut events: Vec<Json>) -> Result<Vec<Json>> {
        for event in &mut events {
            let mut more = event["AttendeesInfo"]["MoreAttendees"].clone();
            if more != 1 {
                continue;
            }
            let id = event["ID"].as_str().unwrap_or("").to_string();
            let mut answers = event["AttendeesInfo"]["Attendees"].as_array().cloned().unwrap_or_default();
            for page in 1..=50 {
                let mut answer = self.send("GET", &format!("calendar/v1/{calendar_id}/events/{id}/attendees"), &[("Page", page.to_string())], None).await?;
                if answer.status != 200 {
                    log::warn!("[proton] could not load all guests of event {id} ({})", answer.status);
                    break;
                }
                if let Json::Array(mut batch) = answer.data["Attendees"].take() {
                    answers.append(&mut batch);
                }
                more = answer.data["MoreAttendees"].take();
                if more != 1 {
                    break;
                }
            }
            event["AttendeesInfo"]["Attendees"] = answers.into();
            event["AttendeesInfo"]["MoreAttendees"] = more;
        }
        Ok(events)
    }

    pub(super) async fn decrypt(&self, calendar_id: &str, events: Vec<Json>) -> Result<Vec<SyncedEvent>> {
        if events.is_empty() {
            return Ok(Vec::new());
        }
        let calendar = self.calendar(calendar_id).await?;
        let account = self.account()?;
        let count = events.len();
        let mut results: Vec<Option<Arc<DecryptedEvent>>> = vec![None; count];
        let mut todo = Vec::new();
        {
            let mut state = self.state();
            for (index, event) in events.into_iter().enumerate() {
                // Over everything Proton sends about an event, its encrypted parts included.
                let fingerprint: [u8; 32] = Sha256::digest(event.to_string()).into();
                state.decrypt_uses += 1;
                let used = state.decrypt_uses;
                let key = (calendar_id.to_string(), event["ID"].as_str().unwrap_or("").to_string());
                match state.decrypted.get_mut(&key).filter(|kept| kept.fingerprint == fingerprint) {
                    Some(kept) => {
                        kept.used = used;
                        results[index] = Some(kept.value.clone());
                        state.decrypt_stats.reused += 1;
                        todo.push((index, event, None));
                    }
                    None => {
                        state.decrypt_stats.decrypted += 1;
                        todo.push((index, event, Some(fingerprint)));
                    }
                }
            }
        }
        let (events, read) = tokio::task::spawn_blocking(move || {
            let address_keys = account.all_address_keys();
            let reader = Reader { calendar_keys: &calendar.keys, address_keys: &address_keys, addresses: &account.addresses, settings: &calendar.settings };
            let fresh: Vec<(usize, [u8; 32], &Json)> = todo.iter().filter_map(|(index, event, fingerprint)| Some((*index, (*fingerprint)?, event))).collect();
            let workers = std::thread::available_parallelism().map_or(4, |cores| cores.get().min(8));
            let read: Vec<(usize, [u8; 32], std::result::Result<DecryptedEvent, String>)> = std::thread::scope(|scope| {
                let threads: Vec<_> = fresh.chunks(fresh.len().div_ceil(workers).max(1)).map(|chunk| {
                    let reader = &reader;
                    scope.spawn(move || chunk.iter().map(|(index, fingerprint, event)| (*index, *fingerprint, reader.read(event))).collect::<Vec<_>>())
                }).collect();
                threads.into_iter().flat_map(|thread| thread.join().unwrap_or_default()).collect()
            });
            (todo.into_iter().map(|(_, event, _)| event).collect::<Vec<Json>>(), read)
        }).await.map_err(|error| Error::Other(error.to_string()))?;

        let mut failed = Vec::new();
        {
            let mut state = self.state();
            for (index, fingerprint, result) in read {
                let id = events[index]["ID"].as_str().unwrap_or("").to_string();
                let key = (calendar_id.to_string(), id.clone());
                match result {
                    Ok(event) => {
                        let value = Arc::new(event);
                        results[index] = Some(value.clone());
                        state.decrypt_uses += 1;
                        let used = state.decrypt_uses;
                        state.decrypted.insert(key, Kept { fingerprint, value, used });
                    }
                    Err(error) => {
                        state.decrypted.remove(&key);
                        failed.push(format!("{id} ({error})"));
                    }
                }
            }
            let excess = state.decrypted.len().saturating_sub(MAX_DECRYPTED_KEPT);
            if excess > 0 {
                let mut uses: Vec<u64> = state.decrypted.values().map(|kept| kept.used).collect();
                let oldest_kept = *uses.select_nth_unstable(excess).1;
                state.decrypted.retain(|_, kept| kept.used >= oldest_kept);
            }
        }
        if !failed.is_empty() {
            failed.truncate(10);
            log::warn!("[proton] {}/{count} event(s) in calendar {calendar_id} failed to decrypt. First: {}", results.iter().filter(|result| result.is_none()).count(), failed.join(", "));
        }
        Ok(events.into_iter().zip(results).filter_map(|(raw, decrypted)| Some(synced(calendar_id, raw, decrypted?))).collect())
    }

    pub fn decrypt_stats(&self) -> DecryptStats {
        let state = self.state();
        DecryptStats { cached: state.decrypted.len() as u64, ..state.decrypt_stats }
    }

    /// What changed in a calendar since `cursor`. With `None`, only the current cursor: list the calendar in full once
    /// and pass that one from then on. A cursor Proton no longer knows comes back as `refresh` with a fresh one.
    pub async fn calendar_changes(&self, calendar_id: &str, cursor: Option<&str>) -> Result<CalendarChanges> {
        let what = format!("Failed to read the change feed of calendar {calendar_id}");
        let Some(cursor) = cursor.filter(|cursor| !cursor.is_empty()) else {
            let latest = self.send("GET", &format!("calendar/v1/{calendar_id}/modelevents/latest"), &[], None).await?;
            let cursor = owned(&latest.data["CalendarModelEventID"]).filter(|_| latest.status == 200).ok_or_else(|| refusal(&what, &latest))?;
            return Ok(CalendarChanges { requests: 1, ..CalendarChanges::new(calendar_id, &cursor) });
        };
        let mut changes = CalendarChanges { started: true, ..CalendarChanges::new(calendar_id, cursor) };
        for _ in 0..MAX_FEED_PAGES {
            let before = changes.cursor.clone();
            let answer = self.send("GET", &format!("calendar/v1/{calendar_id}/modelevents/{}", segment(&before)), &[], None).await?;
            if lost_cursor(&answer) {
                log::warn!("[feed] calendar {}…: the cursor was refused ({}); reading everything again", calendar_id.chars().take(8).collect::<String>(), answer.status);
                let fresh = Box::pin(self.calendar_changes(calendar_id, None)).await?;
                return Ok(CalendarChanges { started: true, refresh: true, requests: changes.requests + 1 + fresh.requests, ..fresh });
            }
            if answer.status != 200 {
                return Err(refusal(&what, &answer));
            }
            if !changes.apply(&answer.data)? || changes.cursor == before {
                break;
            }
        }
        let mut state = self.state();
        if changes.keys_changed {
            // Read again on the next use; and events that show the old default reminders are decrypted again.
            state.calendars.remove(calendar_id);
            state.decrypted.retain(|(calendar, _), _| calendar != calendar_id);
        }
        if !changes.changed.is_empty() || !changes.deleted.is_empty() || changes.refresh {
            state.windows.retain(|(calendar, _, _), _| calendar != calendar_id);
        }
        Ok(changes)
    }

    /// What changed in the account since `cursor`, with the same rules. New addresses are taken over right away.
    pub async fn account_changes(&self, cursor: Option<&str>) -> Result<AccountChanges> {
        const WHAT: &str = "Failed to read the account feed";
        let Some(cursor) = cursor.filter(|cursor| !cursor.is_empty()) else {
            let latest = self.send("GET", "core/v4/events/latest", &[], None).await?;
            let cursor = owned(&latest.data["EventID"]).filter(|_| latest.status == 200).ok_or_else(|| refusal(WHAT, &latest))?;
            return Ok(AccountChanges { requests: 1, ..AccountChanges::new(&cursor) });
        };
        let mut changes = AccountChanges { started: true, ..AccountChanges::new(cursor) };
        for _ in 0..MAX_FEED_PAGES {
            let before = changes.cursor.clone();
            let answer = self.send("GET", &format!("core/v5/events/{}", segment(&before)), &[], None).await?;
            if lost_cursor(&answer) {
                log::warn!("[feed] account: the cursor was refused ({}); reading everything again", answer.status);
                let fresh = Box::pin(self.account_changes(None)).await?;
                self.refresh_addresses().await;
                return Ok(AccountChanges { started: true, refresh: true, calendars: true, addresses: true, mail: true, settings: true, requests: changes.requests + 1 + fresh.requests, cursor: fresh.cursor });
            }
            if answer.status != 200 {
                return Err(refusal(WHAT, &answer));
            }
            if !changes.apply(&answer.data)? || changes.cursor == before {
                break;
            }
        }
        if changes.addresses || changes.refresh {
            self.refresh_addresses().await;
        }
        Ok(changes)
    }

    /// The account's own addresses, active ones first. Without "external" ones: those cannot receive invitations.
    pub fn list_addresses(&self) -> Vec<AccountAddress> {
        let Ok(account) = self.account() else { return Vec::new() };
        let mut addresses: Vec<AccountAddress> = account.addresses.iter().filter(|address| address["Email"].is_string() && !is_external(address)).map(|address| AccountAddress {
            email: address["Email"].as_str().unwrap_or("").into(),
            display_name: address["DisplayName"].as_str().unwrap_or("").into(),
            active: is_active(address),
            // (JavaScript's largest exact number, as the TypeScript library has it)
            order: address["Order"].as_i64().unwrap_or((1 << 53) - 1),
        }).collect();
        addresses.sort_by_key(|address| (!address.active, address.order));
        addresses
    }

    /// The addresses in the account's contacts, for completing guests (Proton keeps them in clear).
    pub async fn list_contact_emails(&self) -> Result<Vec<ContactAddress>> {
        const PAGE: usize = 1000;
        let mut result = Vec::new();
        for page in 0..50 {
            let data = self.api("GET", "contacts/v4/contacts/emails", &[("Page", page.to_string()), ("PageSize", PAGE.to_string())], None).await?;
            let entries = data["ContactEmails"].as_array().cloned().unwrap_or_default();
            for entry in &entries {
                let email = entry["Email"].as_str().unwrap_or("").trim();
                if !email.is_empty() {
                    result.push(ContactAddress { email: email.into(), name: entry["Name"].as_str().unwrap_or("").trim().into(), contact_id: entry["ContactID"].as_str().unwrap_or("").into() });
                }
            }
            if entries.len() < PAGE {
                break;
            }
        }
        Ok(result)
    }

    /// The busy times of another Proton user, where Proton shares them (the same organisation, on some plans).
    /// `time_zone` decides which all-day events fall between `start` and `end` (unix seconds).
    pub async fn busy_schedule(&self, email: &str, start: i64, end: i64, time_zone: &str) -> Result<BusySchedule> {
        let mut slots = Vec::new();
        let mut accessible = None;
        for kind in EVENT_TYPES {
            for page in 0..20 {
                let query = [("Type", kind.to_string()), ("Start", start.to_string()), ("End", end.to_string()), ("Timezone", time_zone.to_string()), ("Page", page.to_string()), ("PageSize", PAGE_SIZE.to_string())];
                let data = match self.api("GET", &format!("calendar/v1/{email}/busy-schedule"), &query, None).await {
                    Ok(data) => data,
                    Err(Error::Api { status: 400..500, .. }) => return Ok(BusySchedule { accessible: false, slots: Vec::new() }),
                    Err(error) => return Err(error),
                };
                let schedule = &data["BusySchedule"];
                accessible.get_or_insert(truthy(&schedule["IsDataAccessible"]));
                for slot in schedule["BusyTimeSlots"].as_array().into_iter().flatten() {
                    if let (Some(start), Some(end)) = (slot["Start"].as_i64(), slot["End"].as_i64()) && end > start {
                        slots.push(BusySlot { start, end, all_day: kind >= 2 });
                    }
                }
                if !truthy(&schedule["More"]) {
                    break;
                }
            }
        }
        slots.sort_by_key(|slot| slot.start);
        Ok(BusySchedule { accessible: accessible.unwrap_or(false), slots })
    }

    /// Where Proton files an arriving invitation, and whether it does so by itself.
    pub async fn invitation_intake(&self) -> Result<InvitationIntake> {
        let data = self.api("GET", "settings/calendar", &[], None).await?;
        let settings = &data["CalendarUserSettings"];
        Ok(InvitationIntake { auto_add: settings["AutoImportInvite"].as_i64().map(|value| value == 1), default_calendar_id: owned(&settings["DefaultCalendarID"]) })
    }

    /// Proton Calendar's "Invitation language", else the account's language. Asked again after ten minutes; when
    /// Proton cannot be asked, the last known one.
    pub async fn proton_invite_locale(&self) -> Option<String> {
        let now = self.control.now();
        {
            let known = &self.state().invite_locale;
            if known.read_at.is_some_and(|at| now - at < INVITE_LOCALE_KEPT_MS) || known.failed_at.is_some_and(|at| now - at < INVITE_LOCALE_RETRY_MS) {
                return known.code.clone();
            }
        }
        let read = async {
            let calendar = self.api("GET", "settings/calendar", &[], None).await?;
            let account = self.api("GET", "core/v4/settings", &[], None).await?;
            let hours = match account["UserSettings"]["TimeFormat"].as_i64() {
                Some(1) => Some(12),
                Some(2) => Some(24),
                _ => None,
            };
            Ok::<_, Error>((owned(&calendar["CalendarUserSettings"]["InviteLocale"]).or_else(|| owned(&account["UserSettings"]["Locale"])), hours))
        };
        let read = read.await;
        let now = self.control.now();
        let known = &mut self.state().invite_locale;
        match read {
            Ok((code, hours)) => *known = InviteLocale { code, hours, read_at: Some(now), failed_at: None },
            Err(error) => {
                log::warn!("[proton] could not read Proton's invitation language: {error}");
                known.failed_at = Some(now);
            }
        }
        known.code.clone()
    }

    /// What this action's emails are written in: the language chosen for them (or Proton's setting), with the dates of
    /// this computer's region and the account's hours.
    pub(super) async fn email_style(&self) -> Style {
        let choice = self.state().policy.language.clone();
        let proton = self.proton_invite_locale().await;
        let language = if choice == "proton" { proton } else { Some(choice) };
        let hours = self.state().invite_locale.hours;
        Style::new(language.as_deref(), sys_locale::get_locale().as_deref(), hours)
    }

    /// The last known one, without asking Proton (for a status page).
    pub fn proton_invite_locale_known(&self) -> Option<String> {
        self.state().invite_locale.code.clone()
    }
}

/// The calendar's passphrase (encrypted to one of the account's addresses, and signed), and with it its keys.
fn open_calendar(id: &str, boot: &Json, account: &Account) -> Result<Calendar> {
    let members = boot["Members"].as_array().map(Vec::as_slice).unwrap_or_default();
    let mut reasons = Vec::new();
    let mut passphrase = None;
    for entry in boot["Passphrase"]["MemberPassphrases"].as_array().into_iter().flatten() {
        let address = members.iter().find(|member| member["ID"] == entry["MemberID"]).and_then(|member| account.addresses.iter().find(|address| address["Email"] == member["Email"]));
        let Some(address) = address else {
            reasons.push("no matching address found".to_string());
            continue;
        };
        let keys = account.keys.of_address(address["ID"].as_str().unwrap_or(""));
        match open_passphrase(entry["Passphrase"].as_str().unwrap_or(""), entry["Signature"].as_str().unwrap_or(""), &keys) {
            Ok(opened) => {
                passphrase = Some(opened);
                break;
            }
            Err(error) => reasons.push(error.0),
        }
    }
    let passphrase = passphrase.ok_or_else(|| {
        let tried = if reasons.is_empty() { "there was none to try".into() } else { reasons.join("; ") };
        Error::Other(format!("Could not decrypt calendar passphrase for calendar {id}: {tried}"))
    })?;
    let id = &boot["Passphrase"]["ID"];
    const PRIMARY: i64 = 2;
    let opened: Vec<(bool, PrivateKey)> = boot["Keys"].as_array().into_iter().flatten().filter(|key| key["PassphraseID"] == *id).filter_map(|key| {
        let opened = import_key(key["PrivateKey"].as_str().unwrap_or(""), &passphrase).inspect_err(|error| log::warn!("[keys] a calendar key could not be opened: {error}")).ok()?;
        Some((key["Flags"].as_i64().unwrap_or(0) & PRIMARY != 0, opened))
    }).collect();
    Ok(Calendar {
        primary: opened.iter().find(|(primary, _)| *primary).map(|(_, key)| key.clone()),
        keys: opened.into_iter().map(|(_, key)| key).collect(),
        settings: boot["CalendarSettings"].clone(),
        member_id: members.first().and_then(|member| member["ID"].as_str()).unwrap_or("").into(),
        member_email: members.first().and_then(|member| owned(&member["Email"])),
    })
}

#[cfg(test)]
mod tests {
    use super::read_only_reason;

    /// tests/read-only-calendars.test.ts, the rule behind it
    #[test]
    fn which_calendars_can_be_written() {
        assert_eq!(read_only_reason(Some(0), Some(127), Some(1)), None);
        assert_eq!(read_only_reason(None, None, None), None);
        assert_eq!(read_only_reason(Some(1), Some(127), None), Some("subscribed calendar"));
        assert_eq!(read_only_reason(Some(2), Some(127), None), Some("holidays calendar"));
        assert_eq!(read_only_reason(Some(7), None, None), Some("calendar type the bridge does not know"));
        assert_eq!(read_only_reason(Some(0), Some(96), None), Some("calendar shared with you to view only"));
        assert_eq!(read_only_reason(Some(0), Some(112), Some(32)), Some("disabled calendar"));
    }
}
