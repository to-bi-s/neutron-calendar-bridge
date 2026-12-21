//! Changes that wait for Proton. They are in the local copy as if saved (calendar apps see them), and in the outbox with
//! the row as it was before; each is sent as the save it was once Proton answers.

use proton_calendar::time::iso_string;

use super::{APPEARANCE_UID, Bridge, RequestError, Timer, connection::calendar_name, event_lock, saves::{Put, plain_row}};
use crate::{
    ics::{encoded, read_event},
    mirror::{CalendarRecord, EventRecord, OutboxItem, OutboxKind},
    now_ms,
    proton::{Error, Kind, Result},
    schedule::Trouble,
    t, tn,
};

/// While something waits, it is tried again this often. (A pass that works tries at once.)
const RETRY_MS: i64 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Replayed {
    Sent,
    Unreachable,
    Refused,
}

/// Not refused for good: told to wait, or the session ended under way.
fn must_wait(error: &Error) -> bool {
    error.is_unreachable() || matches!(error.kind, Kind::RateLimited { .. } | Kind::SessionExpired | Kind::AppVersion | Kind::SignedOutMeanwhile)
}

impl Bridge {
    pub(super) fn load_pending(&self) {
        let items = self.mirror.outbox().unwrap_or_default();
        {
            let mut state = self.state();
            state.pending.clear();
            for item in items {
                state.pending.entry(item.proton_calendar_id).or_default().insert(item.uid);
            }
        }
        for calendar in self.mirror.calendars(true).unwrap_or_default() {
            self.show_pending(&calendar);
        }
    }

    pub(super) fn note_pending(&self, calendar_id: &str, uid: &str, pending: bool) {
        let mut state = self.state();
        if pending {
            state.pending.entry(calendar_id.into()).or_default().insert(uid.into());
        } else if let Some(uids) = state.pending.get_mut(calendar_id) {
            uids.shift_remove(uid);
            if uids.is_empty() {
                state.pending.remove(calendar_id);
            }
        }
    }

    pub(super) fn is_pending(&self, calendar_id: &str, uid: &str) -> bool {
        !uid.is_empty() && self.state().pending.get(calendar_id).is_some_and(|uids| uids.contains(uid))
    }

    /// How many changes wait, of one calendar or all.
    pub fn pending_changes(&self, calendar_id: Option<&str>) -> usize {
        let state = self.state();
        match calendar_id {
            Some(id) => state.pending.get(id).map_or(0, |uids| uids.len()),
            None => state.pending.values().map(|uids| uids.len()).sum(),
        }
    }

    /// The calendar's yellow dot says how many wait; a refusal's own message says more and stays.
    pub(super) fn show_pending(&self, calendar: &CalendarRecord) {
        let id = &calendar.proton_calendar_id;
        let count = self.pending_changes(Some(id));
        let mut state = self.state();
        if count == 0 {
            if state.outbox_warned.remove(id) {
                state.calendar_warnings.shift_remove(id);
            }
        } else if !state.calendar_warnings.contains_key(id) || state.outbox_warned.contains(id) {
            let message = tn!("{count} change waits for Proton", "{count} changes wait for Proton", count);
            state.calendar_warnings.insert(id.clone(), Trouble { message, at: now_ms() });
            state.outbox_warned.insert(id.clone());
        }
    }

    // ── In ─────────────────────────────────────────────────────────────────────

    /// A save that could not reach Proton. A later one of the same event replaces it; what Proton had stays the first one's.
    /// (The event's lock is held, here and below.)
    pub(super) fn queue_put(&self, put: &Put, why: &str) -> Result<EventRecord> {
        let calendar = self.require_writable(&put.slug)?;
        let id = &calendar.proton_calendar_id;
        let uid = put.uid();
        let existing = self.mirror.event_by_uid(id, &uid)?;
        let queued = self.mirror.outbox_item(id, &uid)?;
        let snapshot = match &queued {
            Some(queued) => queued.snapshot.clone(),
            None => existing.as_ref().filter(|row| row.is_live()).and_then(|row| serde_json::to_value(row).ok()),
        };
        let mut event = read_event(&put.ics, Some(&uid))?;
        event.uid = uid.clone();
        let proton_event_id = existing.as_ref().map_or_else(|| format!("pending:{uid}"), |row| row.proton_event_id.clone());
        let href = existing.as_ref().map_or_else(|| put.href.clone(), |row| row.href.clone());
        let mut row = plain_row(event, id, proton_event_id, href.clone(), Vec::new(), &put.ics);
        if let Some(ids) = existing.map(|row| row.proton_event_ids).filter(|ids| !ids.is_empty()) {
            row.proton_event_ids = ids;
        }
        self.mirror.upsert_event(&row)?;
        self.mirror.put_outbox_item(&OutboxItem {
            id: 0,
            created_at: queued.map_or_else(now_ms, |queued| queued.created_at),
            proton_calendar_id: id.clone(),
            slug: put.slug.clone(),
            uid: uid.clone(),
            kind: OutboxKind::Put,
            resource_name: put.resource.clone(),
            href,
            ics: Some(put.ics.clone()),
            notify_organizer: true,
            snapshot,
            attempts: 0,
            last_error: None,
            last_attempt_at: None,
        })?;
        self.note_pending(id, &uid, true);
        self.bump(&calendar)?;
        log::info!("[outbox] a change to an event in \"{}\" waits for Proton ({why})", calendar_name(&calendar));
        self.now_waiting(&calendar);
        Ok(row)
    }

    pub(super) fn queue_delete(&self, slug: &str, uid: &str, notify: bool, why: &str) -> Result<()> {
        let calendar = self.require_writable(slug)?;
        let id = &calendar.proton_calendar_id;
        let Some(existing) = self.mirror.event_by_uid(id, uid)?.filter(EventRecord::is_live) else { return Ok(()) };
        let queued = self.mirror.outbox_item(id, uid)?;
        if let Some(queued) = queued.as_ref().filter(|queued| queued.kind == OutboxKind::Put && queued.snapshot.is_none()) {
            // Made and deleted while Proton was away: it never needs to hear of it.
            self.mirror.remove_outbox_item(queued.id)?;
            self.mirror.remove_event_by_uid(id, uid)?;
            self.note_pending(id, uid, false);
            self.bump(&calendar)?;
            self.show_pending(&calendar);
            self.changed();
            return Ok(());
        }
        self.mirror.mark_event_deleted(&existing.proton_event_id)?;
        self.mirror.put_outbox_item(&OutboxItem {
            id: 0,
            created_at: queued.as_ref().map_or_else(now_ms, |queued| queued.created_at),
            proton_calendar_id: id.clone(),
            slug: slug.into(),
            uid: uid.into(),
            kind: OutboxKind::Delete,
            resource_name: format!("{}.ics", encoded(uid)),
            href: existing.href.clone(),
            ics: None,
            notify_organizer: notify,
            snapshot: match queued {
                Some(queued) => queued.snapshot,
                None => serde_json::to_value(&existing).ok(),
            },
            attempts: 0,
            last_error: None,
            last_attempt_at: None,
        })?;
        self.note_pending(id, uid, true);
        self.bump(&calendar)?;
        log::info!("[outbox] a deletion in \"{}\" waits for Proton ({why})", calendar_name(&calendar));
        self.now_waiting(&calendar);
        Ok(())
    }

    pub(super) fn now_waiting(&self, calendar: &CalendarRecord) {
        self.show_pending(calendar);
        self.try_again_later();
        self.changed();
    }

    // ── Out ────────────────────────────────────────────────────────────────────

    fn try_again_later(&self) {
        if self.pending_changes(None) == 0 || self.state().outbox_timer.is_set() {
            return;
        }
        let timer: Timer = self.after(RETRY_MS, |bridge| async move {
            bridge.state().outbox_timer.0 = None;
            bridge.flush_outbox().await;
        });
        self.state().outbox_timer = timer;
    }

    pub(super) fn flush_in_background(&self) {
        let me = self.me();
        let sending = tokio::spawn(self.scoped(async move { me.flush_outbox().await }));
        // The old bridge's tests read the local copy right after a save, before its send got anywhere. Here the send
        // runs beside the test, so the suites wait for it (`suite_flushed`).
        #[cfg(feature = "suites")]
        self.suite_flushes.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(sending);
        #[cfg(not(feature = "suites"))]
        drop(sending);
    }

    /// Sends what waits, oldest first. No answer: the rest waits on. Refused: the row goes back to what Proton has, and the
    /// Overview and a notification say why.
    pub async fn flush_outbox(&self) {
        let running = self.state().flush.clone();
        if let Some(running) = running {
            running.await; // ("try again now": one more run follows)
        }
        let waiting = self.pending_changes(None) > 0;
        // Not while Proton is known to be out of reach (2.0.0): the try would only time out, and for that long the
        // local copy would show Proton's older version of the event (a replay starts from it). The next try is due
        // anyway, and a sync that gets through sends what waits.
        let away = self.is_known_unreachable();
        let run = {
            let mut state = self.state();
            if state.flush.is_some() || !waiting || away || state.signing_out || now_ms() < state.paused_until || !self.proton.is_signed_in() {
                None
            } else {
                let me = self.me();
                let run = self.start((), async move {
                    if let Err(error) = me.run_outbox().await {
                        log::warn!("[outbox] stopped: {error}");
                    }
                    me.state().flush = None;
                    me.try_again_later();
                });
                state.flush = Some(run.clone());
                Some(run)
            }
        };
        match run {
            Some(run) => run.await,
            None => self.try_again_later(),
        }
    }

    async fn run_outbox(&self) -> Result<()> {
        let mut changed = false;
        let mut result = Ok(());
        for listed in self.mirror.outbox()? {
            let hold = {
                let state = self.state();
                state.signing_out || now_ms() < state.paused_until
            };
            if hold {
                break;
            }
            let step = async {
                let calendar = self.mirror.calendar(&listed.proton_calendar_id)?.filter(|calendar| !calendar.removed && self.is_calendar_synced(&calendar.proton_calendar_id));
                let Some(calendar) = calendar else {
                    // Gone from Proton, or unticked meanwhile: nowhere to send it.
                    self.mirror.remove_outbox_item(listed.id)?;
                    self.note_pending(&listed.proton_calendar_id, &listed.uid, false);
                    return Ok(None);
                };
                let _lock = self.event_locks.lock(&event_lock(&listed.slug, &listed.uid)).await;
                // (it may have been replaced or withdrawn since the list was read)
                match self.mirror.outbox_item(&listed.proton_calendar_id, &listed.uid)? {
                    Some(item) => self.replay(&item, &calendar).await.map(Some),
                    None => Ok(Some(Replayed::Sent)),
                }
            };
            match step.await {
                Ok(None) => continue,
                Ok(Some(outcome)) => {
                    changed = true;
                    if outcome == Replayed::Unreachable {
                        break;
                    }
                }
                Err(error) => {
                    result = Err(error);
                    break;
                }
            }
        }
        if changed {
            for calendar in self.mirror.calendars(true).unwrap_or_default() {
                self.show_pending(&calendar);
            }
            self.changed();
        }
        result
    }

    async fn replay(&self, item: &OutboxItem, calendar: &CalendarRecord) -> Result<Replayed> {
        if item.kind == OutboxKind::Appearance {
            return self.replay_appearance(item, calendar).await;
        }
        let id = &calendar.proton_calendar_id;
        let what = if item.kind == OutboxKind::Put { "change" } else { "deletion" };
        let local = self.mirror.event_by_uid(id, &item.uid)?;
        // Back to what Proton last had: the save is compared with that, and emails go out if due.
        let before = item.event_before();
        match &before {
            Some(before) => self.mirror.upsert_event(before)?,
            None if local.is_some() => self.mirror.remove_event_by_uid(id, &item.uid)?,
            None => {}
        }
        // It stays pending (a pass must not take the row for missing), but its own re-read may land.
        let key = (id.clone(), item.uid.clone());
        self.state().replaying.insert(key.clone());
        let sent = self.write(async {
            if item.kind == OutboxKind::Put {
                let put = Put { slug: item.slug.clone(), resource: item.resource_name.clone(), href: item.href.clone(), ics: item.ics.clone().unwrap_or_default(), if_match: None, app: None };
                self.save_now(&put).await.map(drop)
            } else {
                self.delete_now(&item.slug, &item.uid, item.notify_organizer).await
            }
        }).await;
        self.state().replaying.remove(&key);
        let Err(error) = sent else {
            self.mirror.remove_outbox_item(item.id)?;
            self.note_pending(id, &item.uid, false);
            log::info!("[outbox] a {what} in \"{}\" reached Proton (waited since {})", calendar_name(calendar), iso_string(item.created_at));
            return Ok(Replayed::Sent);
        };
        if must_wait(&error) {
            // The local change stays in force.
            match &local {
                Some(local) => {
                    if before.as_ref().is_some_and(|before| before.proton_event_id != local.proton_event_id) {
                        self.mirror.remove_event_by_uid(id, &item.uid)?;
                    }
                    self.mirror.upsert_event(local)?;
                }
                None => self.mirror.remove_event_by_uid(id, &item.uid)?,
            }
            self.mirror.note_outbox_attempt(item.id, &error.message)?;
            return Ok(Replayed::Unreachable);
        }
        self.mirror.remove_outbox_item(item.id)?;
        self.note_pending(id, &item.uid, false);
        self.bump(calendar)?;
        log::warn!("[outbox] a {what} in \"{}\" was refused once Proton was back; the local copy shows Proton's version again: {error}", calendar_name(calendar));
        self.refused_later(if item.kind == OutboxKind::Put { "PUT" } else { "DELETE" }, item, &error);
        Ok(Replayed::Refused)
    }

    fn refused_later(&self, method: &str, item: &OutboxItem, error: &Error) {
        self.record_request_error(RequestError {
            at: now_ms(),
            method: method.into(),
            path: item.href.clone(),
            status: 403,
            message: t!("Made while Proton could not be reached, refused now that it is back — the calendar shows Proton's version again: {error}", error = error),
            partial: false,
            app: None,
        });
    }

    async fn replay_appearance(&self, item: &OutboxItem, calendar: &CalendarRecord) -> Result<Replayed> {
        let id = &calendar.proton_calendar_id;
        let late = self.state().late_changes.remove(id);
        if let Some(late) = late {
            late.await; // (it must not land after this one)
        }
        let wanted = super::calendars::wanted_of(item);
        if let Err(error) = self.write(self.proton.update_calendar(id, &wanted)).await {
            if must_wait(&error) {
                self.mirror.note_outbox_attempt(item.id, &error.message)?;
                return Ok(Replayed::Unreachable);
            }
            self.mirror.remove_outbox_item(item.id)?;
            self.note_pending(id, APPEARANCE_UID, false);
            let before = item.snapshot.clone().and_then(|before| serde_json::from_value::<CalendarRecord>(before).ok()).filter(|before| before.proton_calendar_id == *id);
            if let Some(before) = before {
                self.mirror.update_calendar_details(&CalendarRecord { display_name: before.display_name, color: before.color, description: before.description, ..calendar.clone() }, true)?;
            }
            log::warn!("[outbox] a change of the calendar \"{}\" was refused once Proton was back; it shows Proton's version again: {error}", calendar_name(calendar));
            self.refused_later("PROPPATCH", item, &error);
            return Ok(Replayed::Refused);
        }
        self.mirror.remove_outbox_item(item.id)?;
        self.note_pending(id, APPEARANCE_UID, false);
        let now = self.as_in_proton(calendar).await.unwrap_or_else(|| calendar.clone());
        self.mirror.update_calendar_details(&now, true)?;
        log::info!("[outbox] a change of the calendar \"{}\" reached Proton (waited since {})", calendar_name(&now), iso_string(item.created_at));
        Ok(Replayed::Sent)
    }
}
