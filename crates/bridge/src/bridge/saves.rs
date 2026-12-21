//! Changes from calendar apps: an event saved or deleted, written to Proton and then into the local copy. What cannot
//! reach Proton goes to the outbox.

use indexmap::IndexMap;
use proton_calendar::{
    client::{EventData, SeriesComponent},
    events::incoming,
    ical::Component,
    reminders::alarm_blocks,
};

use super::{Bridge, event_lock, rooms::Link};
use crate::{
    apps::AppKind,
    ics::{Incoming, Plain, carries_alarm_state, decoded, peek_uid, read_event, sha256, with_alarm_state_of, with_served_descriptions},
    logs::secret,
    mirror::{CalendarRecord, EventRecord},
    now_ms,
    proton::{Error, Feature, Kind, Result},
    series::{Time, alarm_keys, changed_alarms, has_participants, has_recurrence, occurrence_key, same_for_proton, seconds},
    t,
};

/// A save that went through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub row: EventRecord,
    /// The app's text is not what is stored now: it gets no ETag, so that it reads the event again.
    pub read_again: bool,
}

impl Saved {
    pub(super) fn as_sent(row: EventRecord) -> Self {
        Saved { row, read_again: false }
    }

    pub(super) fn changed(row: EventRecord) -> Self {
        Saved { row, read_again: true }
    }
}

/// What an app sent, and how.
#[derive(Debug, Clone, Default)]
pub struct Put {
    pub slug: String,
    /// The last part of its address: `<UID>.ics`.
    pub resource: String,
    pub href: String,
    pub ics: String,
    /// "Only if it is still the version I have."
    pub if_match: Option<String>,
    pub app: Option<AppKind>,
}

impl Put {
    fn fallback_uid(&self) -> String {
        let name = self.resource.get(..self.resource.len().saturating_sub(4)).filter(|_| self.resource.to_lowercase().ends_with(".ics")).unwrap_or(&self.resource);
        decoded(name).unwrap_or_else(|| name.into())
    }

    pub(super) fn uid(&self) -> String {
        peek_uid(&self.ics).unwrap_or_else(|| self.fallback_uid())
    }
}

/// Whether the version the app has is this one; without an If-Match it says nothing about that.
pub(super) fn etag_matches(if_match: Option<&str>, etag: &str) -> bool {
    let bare = |value: &str| value.trim().trim_start_matches("W/").replace('"', "");
    if_match.filter(|wanted| !wanted.is_empty()).is_none_or(|wanted| wanted.split(',').map(bare).any(|one| one == "*" || !one.is_empty() && one == bare(etag)))
}

impl Bridge {
    /// For requests: an unknown calendar and an unticked one are told apart.
    pub(super) fn require_calendar(&self, slug: &str) -> Result<CalendarRecord> {
        let calendar = self.mirror.calendar_by_slug(slug)?.ok_or_else(|| Error::other(format!("Unknown calendar collection: {slug}")))?;
        if !self.is_calendar_synced(&calendar.proton_calendar_id) {
            return Err(Error::other(t!("This calendar is not synced (unticked on the Calendars page).")));
        }
        Ok(calendar)
    }

    pub(super) fn require_writable(&self, slug: &str) -> Result<CalendarRecord> {
        let calendar = self.require_calendar(slug)?;
        if calendar.read_only {
            let what = calendar.read_only_reason.as_deref().filter(|reason| !reason.is_empty()).unwrap_or("read-only calendar");
            return Err(Error::new(Kind::ReadOnly, format!("This calendar is a {what} in Proton, so its events cannot be changed here.")));
        }
        Ok(calendar)
    }

    pub(super) fn bump(&self, calendar: &CalendarRecord) -> Result<()> {
        self.note_activity();
        Ok(self.mirror.bump_calendar(&calendar.proton_calendar_id)?)
    }

    pub fn events_of(&self, slug: &str, with_deleted: bool) -> Result<Vec<EventRecord>> {
        Ok(self.mirror.events(&self.require_calendar(slug)?.proton_calendar_id, with_deleted)?)
    }

    // ── Saving ─────────────────────────────────────────────────────────────────

    /// An event from a calendar app, new or changed. Goes on when the app does not wait for it.
    pub async fn save_event(&self, put: Put) -> Result<Saved> {
        self.state().own_busy = None; // and again after it: a look in between would keep the old times
        let saved = self.save_or_queue(&put).await;
        self.state().own_busy = None;
        saved
    }

    async fn save_or_queue(&self, put: &Put) -> Result<Saved> {
        let uid = put.uid();
        let lock = event_lock(&put.slug, &uid);
        // While an earlier change of this event waits for Proton, this one joins it: sent now, it would be overtaken.
        let calendar = if self.pending_changes(None) > 0 { self.mirror.calendar_by_slug(&put.slug).ok().flatten() } else { None };
        if calendar.is_some_and(|calendar| self.is_pending(&calendar.proton_calendar_id, &uid)) {
            self.refuse_outdated(&put.slug, &uid, put.if_match.as_deref())?;
            let row = {
                let _lock = self.event_locks.lock(&lock).await;
                self.queue_put(put, "an earlier change still waits")?
            };
            self.flush_in_background();
            return Ok(Saved::as_sent(row));
        }
        if self.is_known_unreachable() {
            self.refuse_outdated(&put.slug, &uid, put.if_match.as_deref())?;
            let _lock = self.event_locks.lock(&lock).await;
            return Ok(Saved::as_sent(self.queue_put(put, "Proton cannot be reached")?));
        }
        let saved = self.write(async {
            let _lock = self.event_locks.lock(&lock).await;
            self.save_now(put).await
        }).await;
        match saved {
            Ok(saved) => {
                if self.pending_changes(None) > 0 {
                    self.flush_in_background(); // Proton answers: what waited can go now
                }
                Ok(saved)
            }
            Err(error) if self.can_wait(&error) => {
                self.refuse_outdated(&put.slug, &uid, put.if_match.as_deref())?;
                let _lock = self.event_locks.lock(&lock).await;
                Ok(Saved::as_sent(self.queue_put(put, &error.message)?))
            }
            Err(error) => Err(error),
        }
    }

    /// Writes it to Proton. (The event's lock is held.)
    pub(super) async fn save_now(&self, put: &Put) -> Result<Saved> {
        let (mut saved, link) = self.save_steps(put).await?;
        if let Some(room) = &link.made {
            // The room is on the event now: asking for one again later makes a new one.
            self.state().made_rooms.shift_remove(room);
        }
        self.follow_title(&link).await;
        self.keep_alarm_state(put, &mut saved)?;
        // The stored event is not what the app sent (the link is the place, or is gone): it reads it again at once.
        saved.read_again |= link.made.is_some() || link.removed || link.place_restored;
        Ok(saved)
    }

    /// Thunderbird keeps in the event which alerts were dismissed or snoozed: that stays in the local copy, also when the
    /// save wrote nothing to Proton.
    fn keep_alarm_state(&self, put: &Put, saved: &mut Saved) -> Result<()> {
        if saved.row.deleted || saved.row.uid.is_empty() || !carries_alarm_state(&put.ics) {
            return Ok(());
        }
        let Some(stored) = self.mirror.event_by_uid(&saved.row.proton_calendar_id, &saved.row.uid)?.filter(EventRecord::is_live) else { return Ok(()) };
        let kept = with_alarm_state_of(stored.clone(), &put.ics);
        if kept != stored {
            self.mirror.upsert_event(&kept)?;
            self.bump(&self.require_calendar(&put.slug)?)?;
            saved.row = kept;
        }
        Ok(())
    }

    async fn save_steps(&self, put: &Put) -> Result<(Saved, Link)> {
        self.state().sync_stats.last_direction = Some("push");
        let calendar = self.require_writable(&put.slug)?;
        let id = &calendar.proton_calendar_id;
        let uid = put.uid();
        // "If it is still the version I have", of an event that is gone: refused, not taken for a new one (Thunderbird
        // would bring a deleted meeting back, and invite everyone again).
        if put.if_match.as_deref().is_some_and(|wanted| !wanted.is_empty() && wanted.trim() != "*") && !self.events_of(&put.slug, false)?.iter().any(|event| event.href == put.href || event.uid == uid) {
            log::info!("[caldav] save of an event that no longer exists refused (If-Match without a current copy): {}", secret(&uid));
            return Err(Error::new(Kind::Stale, t!("This event was deleted meanwhile; nothing was saved. It disappears after the next refresh.")));
        }
        let before = self.with_fresh_link(&calendar, self.mirror.event_by_uid(id, &uid)?).await?;
        let mut link = self.with_video_links(&calendar, &put.ics, &before).await?;
        let ics = std::mem::take(&mut link.ics);
        let saved = match self.save_with_people(&calendar, before.row.as_ref(), &ics, put).await? {
            Some(saved) => saved,
            None => {
                let was_series = before.row.as_ref().is_some_and(|row| row.is_live() && row.proton_event_ids.len() > 1 || has_recurrence(&row.serialized_ics));
                if has_recurrence(&ics) || was_series {
                    Saved::as_sent(self.save_series(&calendar, &put.href, &ics, before.row).await?)
                } else {
                    self.save_single(&calendar, put, &ics, &link).await?
                }
            }
        };
        link.ics = ics;
        Ok((saved, link))
    }

    async fn save_single(&self, calendar: &CalendarRecord, put: &Put, ics: &str, link: &Link) -> Result<Saved> {
        let id = &calendar.proton_calendar_id;
        let event = read_event(ics, Some(&put.fallback_uid()))?;
        let uid = event.uid.clone();
        // Its alarms travel with it: the calendar's defaults, a list, or none.
        let alarms = self.proton.can(Feature::Reminders).then(|| alarm_blocks(ics));
        let data = EventData {
            title: event.title.clone(),
            description: event.description.clone(),
            location: event.location.clone(),
            start_time: event.start,
            end_time: event.end,
            timezone: event.timezone.clone(),
            is_all_day: event.is_all_day,
            alarms: alarms.clone(),
            // A link only when it is new with this save, or taken off; otherwise Proton keeps what it has.
            conference: if link.removed { Some(None) } else if link.made.is_some() || link.carried { event.conference.clone().map(Some) } else { None },
        };
        let existing = self.mirror.event_by_uid(id, &uid)?;
        let started = now_ms();
        let (proton_event_id, href) = match existing {
            Some(existing) if existing.is_live() => {
                // A save that changes nothing Proton stores (an alert was dismissed) is none.
                if self.is_unchanged(&existing.serialized_ics, ics, &uid) {
                    return Ok(Saved::changed(existing));
                }
                self.proton.update_event(id, &existing.proton_event_id, &data).await.map_err(|error| worded(error, "Failed to update Proton event"))?;
                log::info!("[sync] {uid}: written to Proton (updated, {} ms)", now_ms() - started);
                (existing.proton_event_id, existing.href)
            }
            existing => {
                if existing.is_some() {
                    self.mirror.remove_event_by_uid(id, &uid)?;
                }
                let created = self.proton.create_event(id, &data).await.map_err(|error| worded(error, "Failed to create Proton event"))?;
                log::info!("[sync] {uid}: written to Proton (created, {} ms)", now_ms() - started);
                (created, put.href.clone())
            }
        };
        let row = plain_row(event, id, proton_event_id, href, alarms.unwrap_or_default(), ics);
        self.mirror.upsert_event(&row)?;
        self.bump(calendar)?;
        Ok(Saved::as_sent(row))
    }

    /// A series: each event is matched with the one Proton has (by its RECURRENCE-ID), changed or created, and Proton's
    /// occurrences that are no longer in it are deleted, all in one request.
    async fn save_series(&self, calendar: &CalendarRecord, href: &str, ics: &str, existing: Option<EventRecord>) -> Result<EventRecord> {
        let events = incoming(ics)?;
        let uid = events.first().ok_or("The submitted ICS payload does not contain a VEVENT".to_string())?.uid().to_string();
        if uid.is_empty() || events.iter().any(|event| event.uid() != uid) {
            return Err(Error::other("All VEVENTs of a calendar object must share one UID"));
        }
        let known = existing.as_ref().filter(|row| row.is_live()).map(EventRecord::event_ids).unwrap_or_default();
        let keys: Vec<String> = events.iter().map(occurrence_key).collect();
        let gone: Vec<String> = known.iter().filter(|(key, _)| !keys.contains(key)).map(|(_, id)| id.clone()).collect();
        let components = events.iter().zip(&keys).map(|(event, key)| SeriesComponent { event_id: known.get(key).cloned(), event: event.clone() }).collect();
        let ids = self.proton.sync_series(&calendar.proton_calendar_id, components, &gone).await.map_err(|error| worded(error, "Failed to write the series to Proton"))?;

        let proton_event_ids: IndexMap<String, String> = keys.iter().cloned().zip(ids).collect();
        let main = keys.iter().position(String::is_empty).unwrap_or(0);
        let proton_event_id = proton_event_ids.get(&keys[main]).cloned().unwrap_or_default();
        if let Some(existing) = existing.as_ref().filter(|row| row.proton_event_id != proton_event_id) {
            self.mirror.remove_event_by_uid(&calendar.proton_calendar_id, &existing.uid)?;
        }
        let row = EventRecord {
            href: existing.map(|row| row.href).filter(|href| !href.is_empty()).unwrap_or_else(|| href.into()),
            proton_event_ids,
            ..series_row(&events[main], &calendar.proton_calendar_id, proton_event_id, &uid, ics)
        };
        self.mirror.upsert_event(&row)?;
        self.bump(calendar)?;
        Ok(row)
    }

    /// Whether a plain event's new text differs from the stored one in nothing Proton stores, its reminders included.
    fn is_unchanged(&self, stored: &str, sent: &str, uid: &str) -> bool {
        if !self.proton.can(Feature::Reminders) {
            return false;
        }
        let (Ok(before), Ok(after)) = (incoming(stored), incoming(sent)) else { return false };
        if before.is_empty() || after.is_empty() {
            return false;
        }
        if !same_for_proton(&before, &after) {
            log::info!("[sync] {uid}: the save changes what Proton stores — written");
            return false;
        }
        let changed = changed_alarms(&before, &after);
        if !changed.is_empty() {
            let (was, now) = (alarm_keys(&before), alarm_keys(&after));
            let shown = |keys: &IndexMap<String, String>, key: &str| keys.get(key).filter(|alarms| !alarms.is_empty()).cloned().unwrap_or_else(|| "none".into());
            let list: Vec<String> = changed.iter().map(|key| format!("{}: {} → {}", if key.is_empty() { "event" } else { key }, shown(&was, key), shown(&now, key))).collect();
            log::info!("[sync] {uid}: the save changes the reminders — written ({})", list.join("; "));
            return false;
        }
        true
    }

    // ── Deleting ───────────────────────────────────────────────────────────────

    /// `notify`: tell the organizer, or the guests (an app can ask not to).
    pub async fn delete_event(&self, slug: &str, uid: &str, notify: bool) -> Result<()> {
        self.state().own_busy = None;
        let deleted = self.delete_or_queue(slug, uid, notify).await;
        self.state().own_busy = None;
        deleted
    }

    async fn delete_or_queue(&self, slug: &str, uid: &str, notify: bool) -> Result<()> {
        let lock = event_lock(slug, uid);
        let calendar = if self.pending_changes(None) > 0 { self.mirror.calendar_by_slug(slug).ok().flatten() } else { None };
        if calendar.is_some_and(|calendar| self.is_pending(&calendar.proton_calendar_id, uid)) {
            {
                let _lock = self.event_locks.lock(&lock).await;
                self.queue_delete(slug, uid, notify, "an earlier change still waits")?;
            }
            self.flush_in_background();
            return Ok(());
        }
        if self.is_known_unreachable() {
            let _lock = self.event_locks.lock(&lock).await;
            return self.queue_delete(slug, uid, notify, "Proton cannot be reached");
        }
        let deleted = self.write(async {
            let _lock = self.event_locks.lock(&lock).await;
            self.delete_now(slug, uid, notify).await
        }).await;
        match deleted {
            Ok(()) => {
                if self.pending_changes(None) > 0 {
                    self.flush_in_background();
                }
                Ok(())
            }
            Err(error) if self.can_wait(&error) => {
                let _lock = self.event_locks.lock(&lock).await;
                self.queue_delete(slug, uid, notify, &error.message)
            }
            Err(error) => Err(error),
        }
    }

    pub(super) async fn delete_now(&self, slug: &str, uid: &str, notify: bool) -> Result<()> {
        self.state().sync_stats.last_direction = Some("push");
        let calendar = self.require_writable(slug)?;
        let id = &calendar.proton_calendar_id;
        let Some(row) = self.mirror.event_by_uid(id, uid)?.filter(EventRecord::is_live) else { return Ok(()) };
        if has_participants(&row.serialized_ics) {
            if self.organizes(&row.serialized_ics) {
                self.cancel_meeting(&calendar, &row, notify).await?;
                self.drop_room(&row).await;
            } else {
                self.remove_invitation(&calendar, &row, notify).await?;
            }
            return Ok(());
        }
        let mut ids: Vec<String> = Vec::new();
        for event in row.event_ids().into_values() {
            if !ids.contains(&event) {
                ids.push(event);
            }
        }
        if ids.len() > 1 || has_recurrence(&row.serialized_ics) {
            self.proton.sync_series(id, Vec::new(), &ids).await.map_err(|error| worded(error, "Failed to delete the series in Proton"))?;
        } else {
            self.proton.delete_event(id, &row.proton_event_id).await.map_err(|error| worded(error, "Failed to delete Proton event"))?;
        }
        self.mirror.mark_event_deleted(&row.proton_event_id)?;
        self.bump(&calendar)?;
        self.drop_room(&row).await;
        Ok(())
    }
}

fn worded(error: Error, otherwise: &str) -> Error {
    if error.message.to_lowercase().contains("organizer or guests") {
        // Guests were added in Proton since the last sync: as a plain event it cannot be changed any more.
        return Error::refused(super::meetings::stale_meeting().message);
    }
    if error.message.is_empty() { error.reworded(otherwise) } else { error }
}

/// A single event's row, from what an app sent.
pub(super) fn plain_row(event: Incoming, calendar_id: &str, proton_event_id: String, href: String, alarms: Vec<String>, ics: &str) -> EventRecord {
    Plain {
        proton_event_id,
        proton_calendar_id: calendar_id.into(),
        uid: event.uid,
        href,
        title: event.title,
        description: event.description,
        location: event.location,
        start_timestamp: event.start,
        end_timestamp: event.end,
        timezone: event.timezone,
        is_all_day: event.is_all_day,
        modified_timestamp: now_ms(),
        proton_event_ids: IndexMap::new(),
        days: None,
        alarms,
        conference: event.conference,
    }.record(Some(ics))
}

/// A series' row as the app sent it, until the next sync reads it from Proton. `main`: its main event.
fn series_row(main: &Component, calendar_id: &str, proton_event_id: String, uid: &str, ics: &str) -> EventRecord {
    let served = with_served_descriptions(ics);
    let content_hash = sha256(&served);
    let start = Time::of(main.one("dtstart"));
    let end = Time::of(main.one("dtend")).or_else(|| start.clone());
    let text = |name: &str| main.text(name).unwrap_or("").to_string();
    EventRecord {
        proton_event_id,
        proton_calendar_id: calendar_id.into(),
        uid: uid.into(),
        href: String::new(),
        etag: format!("\"{content_hash}\""),
        content_hash,
        serialized_ics: served,
        title: text("summary"),
        description: text("description"),
        location: text("location"),
        start_timestamp: seconds(start.as_ref()),
        end_timestamp: seconds(end.as_ref()),
        timezone: start.as_ref().filter(|start| !start.is_date).and_then(|start| start.tzid.clone()).unwrap_or_else(|| "UTC".into()),
        is_all_day: start.is_some_and(|start| start.is_date),
        modified_timestamp: now_ms(),
        deleted: false,
        last_synced_at: now_ms(),
        proton_event_ids: IndexMap::new(),
    }
}
