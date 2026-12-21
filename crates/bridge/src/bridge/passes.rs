//! Syncing from Proton. A pass: the account's change feed, the list of calendars when something about them changed, the
//! mailbox, then the calendars one after the other through a queue. Once a day, at the start, on Refresh and when Proton
//! asks for it everything is listed and compared; otherwise only what the feeds report is read again.

use std::collections::HashSet;

use indexmap::{IndexMap, IndexSet};
use proton_calendar::{
    busy::series_last_end,
    client::CalendarInfo,
    events::SyncedEvent,
    feed::{AccountChanges, CalendarChanges},
    time::DAY,
};

use super::{APPEARANCE_UID, Bridge, Health, Job, PassSummary, Replaced, SyncStats, Text, Timer, connection::{calendar_name, named}};
use crate::{
    config::EmailMode,
    ics::{Plain, event_href, slugify, with_alarm_state_of},
    mirror::{CalendarKind, CalendarRecord, EventRecord},
    now_ms,
    proton::{Error, Feature, Kind, Result},
    schedule::{PassKind, Trouble, has_count, includes_holidays, kind_of, local_day, ms_until_midnight, next_sync_delay, touches_window},
    series::{Series, group_into_series},
    t, tn,
};

/// How long a version replaced by a sync is remembered: a calendar app may still hold it.
pub(super) const REPLACED_MS: i64 = 10 * 60 * 1000;

impl Bridge {
    /// The Refresh button: every ticked calendar but public holidays; clears the yellow dots of what it synced.
    pub async fn refresh(&self) {
        self.note_activity();
        let _ = self.sync_now(PassKind::Refresh, true).await;
    }

    /// Runs a pass, one at a time. `own`: a pass that started earlier does not count.
    pub(super) async fn sync_now(&self, kind: PassKind, own: bool) -> Result<()> {
        #[cfg(feature = "suites")]
        if self.host.suite_sync(kind, own) {
            return Ok(()); // (a test only wants to see that it is called for)
        }
        self.next_pass(kind, own).await
    }

    pub(super) async fn next_pass(&self, kind: PassKind, own: bool) -> Result<()> {
        let session = self.state().session;
        let pass = loop {
            let running = {
                let mut state = self.state();
                match &state.pass {
                    Some(pass) => pass.clone(),
                    None if state.signing_out || state.session != session => return Ok(()),
                    None => {
                        let me = self.me();
                        let pass = self.start(Err(Error::other("the sync was interrupted")), async move {
                            let result = me.perform_sync(kind).await;
                            me.state().pass = None;
                            me.schedule_next_sync(); // one interval after this one, whatever started it
                            me.changed();
                            result
                        });
                        state.pass = Some(pass.clone());
                        break pass;
                    }
                }
            };
            let _ = running.await;
            if !own {
                return Ok(()); // (the one that just ran was as good)
            }
        };
        pass.await
    }

    pub(super) fn follows_feeds(&self) -> bool {
        self.proton.can(Feature::ChangeFeeds)
    }

    pub(super) async fn perform_sync(&self, kind: PassKind) -> Result<()> {
        if !self.proton.is_signed_in() {
            return Ok(());
        }
        let started = now_ms();
        let paused = {
            let state = self.state();
            (started < state.paused_until).then(|| state.paused_for.clone().unwrap_or_else(|| super::connection::slow_down_text(state.paused_until)))
        };
        if let Some(reason) = paused {
            self.set_health(Health::Error, reason); // not one request before Proton's time
            return Ok(());
        }
        let count = || (self.proton.request_stats().map_or(0, |stats| stats.requests), self.proton.decrypt_stats().map_or(0, |stats| stats.decrypted));
        let before = count();
        let today = local_day(started);
        let feeds = self.follows_feeds();
        let full = {
            let mut state = self.state();
            state.last_attempted_sync_at = Some(started);
            state.passes_started += 1;
            state.sync_stats = SyncStats { last_direction: Some("pull"), ..Default::default() };
            state.pass_changes = 0;
            !(feeds && kind == PassKind::Auto && state.full_pass_day.as_ref() == Some(&today) && state.account_cursor.is_some())
        };
        self.set_health(Health::Syncing, Text::new(|| t!("Syncing calendars…")));
        self.changed();

        let generation = self.proton.generation();
        let (calendars, full) = match self.read_account(full, feeds).await {
            Ok(Some(read)) => read,
            Ok(None) => return Ok(()), // signed out meanwhile
            Err(error) => {
                self.state().connection_error = Some(Trouble { message: error.message.clone(), at: now_ms() });
                self.set_health(Health::Error, error.message.clone());
                self.note_listing_error(&error, generation);
                return Err(error);
            }
        };

        // First the answers in the mailbox, so that they are in this pass's copy already.
        let mailbox_due = self.state().mailbox_due;
        let mut mailbox_done = !mailbox_due || self.apply_emailed_answers().await;

        // (In a dry run refusals are expected: a healthy sync clears the yellow dots again.)
        let clears_warnings = kind == PassKind::Refresh || Self::email_mode(&self.config.load()) == EmailMode::DryRun;
        let holidays = includes_holidays(kind, self.state().holidays_synced_on.as_deref(), &today);
        for calendar in calendars.iter().filter(|calendar| !calendar.removed && self.is_calendar_synced(&calendar.proton_calendar_id)) {
            if calendar.kind == CalendarKind::Holidays && !holidays {
                if kind == PassKind::Refresh {
                    self.state().calendar_warnings.shift_remove(&calendar.proton_calendar_id);
                }
                continue;
            }
            self.enqueue(Job { calendar_id: calendar.proton_calendar_id.clone(), manual: false, clears_warnings, full });
        }
        if holidays {
            self.state().holidays_synced_on = Some(today.clone());
            self.schedule_midnight();
        }
        self.drain_queue().await;

        // Emails about meetings come last, so that what changed in this pass counts. Not on a session Proton just ended.
        let file = {
            let state = self.state();
            (mailbox_due || !state.emails_changed.is_empty()) && state.recovery.is_none() && self.proton.is_signed_in()
        };
        if file && !self.file_emails().await {
            mailbox_done = false;
        }
        let after = count();
        let summary = {
            let mut state = self.state();
            if !mailbox_done {
                state.mailbox_due = true; // (stopped early: the next pass goes on)
            } else if mailbox_due {
                state.mailbox_due = false;
            }
            if full && state.connection_error.is_none() {
                state.full_pass_day = Some(today);
                state.last_full_pass_at = Some(started);
            }
            let summary = PassSummary {
                at: started,
                seconds: ((now_ms() - started) as f64 / 100.0).round() / 10.0,
                requests: after.0.saturating_sub(before.0),
                kind: if full { "full" } else { "changes" },
                changes: state.pass_changes,
                decrypted: after.1.saturating_sub(before.1),
            };
            state.pass_history.push(summary.clone());
            state.pass_history.retain(|pass| pass.at >= now_ms() - 3_600_000);
            summary
        };
        if summary.changes > 0 {
            self.note_activity();
        }
        if !full || summary.changes > 0 {
            log::info!(
                "[sync] {} pass: {} change(s), {} request(s), {} decrypted, {} s",
                if full { "full" } else { "changes" }, summary.changes, summary.requests, summary.decrypted, summary.seconds
            );
        }
        Ok(())
    }

    /// The account's feed and, when there is something new about them, the calendars. `None`: signed out meanwhile.
    /// Also whether this has become a full pass.
    async fn read_account(&self, mut full: bool, feeds: bool) -> Result<Option<(Vec<CalendarRecord>, bool)>> {
        self.refresh_addresses();
        let session = self.state().session;
        let is_over = || { let state = self.state(); state.signing_out || state.session != session };
        self.remove_leftovers().await?;
        self.send_waiting_emails().await;
        let mut account: Option<AccountChanges> = None;
        if !full {
            let cursor = self.state().account_cursor.clone();
            let changes = self.proton.account_changes(cursor.as_deref()).await?;
            if changes.refresh {
                log::info!("[sync] Proton asks for a full read of the account: listing everything again");
                full = true;
            }
            account = Some(changes);
        }
        if full && feeds {
            // The cursor from before the listing: what happens during it is reported next time.
            account = Some(self.proton.account_changes(None).await?);
        }
        let calendars = if full || account.as_ref().is_some_and(|account| account.calendars) {
            let _listing = self.listing.lock().await;
            let remote = self.proton.calendars().await?;
            if is_over() {
                return Ok(None);
            }
            self.reconcile_calendars(remote, None)?
        } else {
            self.mirror.calendars(true)?
        };
        if is_over() {
            return Ok(None);
        }
        {
            let mut state = self.state();
            if let Some(account) = account {
                state.account_cursor = Some(account.cursor);
                state.mailbox_due |= account.mail;
            }
            state.mailbox_due |= full;
            state.connection_error = None;
        }
        self.note_listing_worked();
        Ok(Some((calendars, full)))
    }

    /// Brings the local list of calendars in line with Proton's. `new_at`: a calendar an app just made, and the path it
    /// chose for it.
    pub(super) fn reconcile_calendars(&self, remote: Vec<CalendarInfo>, new_at: Option<(&str, &str)>) -> Result<Vec<CalendarRecord>> {
        let known: IndexMap<String, CalendarRecord> = self.mirror.calendars(true)?.into_iter().map(|calendar| (calendar.proton_calendar_id.clone(), calendar)).collect();
        let mut slugs: HashSet<String> = known.values().map(|calendar| calendar.slug.clone()).collect();
        let mut active = Vec::new();
        for calendar in remote {
            let before = known.get(&calendar.id);
            let chosen = new_at.filter(|(id, slug)| *id == calendar.id && !slugs.contains(*slug)).map(|(_, slug)| slug.to_string());
            let slug = before.map(|before| before.slug.clone()).or(chosen).unwrap_or_else(|| free_slug(&calendar.name, &slugs));
            slugs.insert(slug.clone());
            let mut next = CalendarRecord {
                proton_calendar_id: calendar.id.clone(),
                slug,
                display_name: calendar.name.clone(),
                color: calendar.color.clone(),
                description: calendar.description.clone(),
                visible: calendar.visible,
                removed: false,
                ctag: String::new(),
                last_polled_at: before.and_then(|before| before.last_polled_at),
                last_synced_at: before.and_then(|before| before.last_synced_at),
                read_only: !calendar.writable,
                read_only_reason: (!calendar.writable).then(|| calendar.read_only_reason.unwrap_or("read-only calendar").to_string()),
                kind: kind_of(&calendar),
                feed_cursor: None,
                full_synced_at: None,
            };
            if let Some(before) = before.filter(|_| self.is_pending(&calendar.id, APPEARANCE_UID)) {
                // A name or colour from a calendar app waits for Proton: the calendar keeps it meanwhile.
                (next.display_name, next.color, next.description) = (before.display_name.clone(), before.color.clone(), before.description.clone());
            }
            let seen = |calendar: &CalendarRecord| (calendar.display_name.clone(), calendar.color.clone(), calendar.description.clone(), calendar.visible, calendar.read_only, calendar.removed);
            let changed = before.is_none_or(|before| seen(before) != seen(&next));
            next.ctag = before.filter(|_| !changed).map_or_else(|| now_ms().to_string(), |before| before.ctag.clone());
            if before.is_some() {
                self.mirror.update_calendar_details(&next, changed)?; // (a sync of it may be writing its ctag right now)
            } else {
                self.mirror.upsert_calendar(&next)?;
            }
            active.push(calendar.id);
        }
        self.mirror.mark_missing_calendars_removed(&active)?;
        {
            let mut state = self.state();
            let active: HashSet<String> = active.into_iter().collect();
            state.calendar_errors.retain(|id, _| active.contains(id));
            state.calendar_warnings.retain(|id, _| active.contains(id));
            state.active_calendars = Some(active);
        }
        Ok(self.mirror.calendars(true)?)
    }

    // ── The queue ──────────────────────────────────────────────────────────────

    /// Syncs one calendar (its button), behind whatever is queued. A second click while it waits takes it off again.
    pub fn sync_calendar(&self, id: &str) -> Result<()> {
        if !self.proton.is_signed_in() {
            return Err(Error::other(t!("Sign in to Proton first.")));
        }
        {
            let mut state = self.state();
            if let Some(at) = state.queue.iter().position(|job| job.calendar_id == id) {
                if state.queue[at].manual {
                    state.queue.remove(at);
                    drop(state);
                    self.changed();
                }
                return Ok(());
            }
            if state.job.as_ref().is_some_and(|job| job.calendar_id == id) {
                return Ok(());
            }
        }
        if !self.is_calendar_synced(id) || self.mirror.calendar(id)?.is_none_or(|calendar| calendar.removed) {
            return Err(Error::other(t!("This calendar is not synced.")));
        }
        self.enqueue(Job { calendar_id: id.into(), manual: true, clears_warnings: true, full: true });
        self.drain_in_background();
        Ok(())
    }

    /// Syncs the ticked calendars of a group.
    pub fn sync_group(&self, kind: CalendarKind) -> Result<()> {
        if !self.proton.is_signed_in() {
            return Err(Error::other(t!("Sign in to Proton first.")));
        }
        if kind == CalendarKind::Holidays {
            return Err(Error::other(t!("Public holidays are synced one calendar at a time.")));
        }
        for calendar in self.mirror.calendars(false)?.into_iter().filter(|calendar| calendar.kind == kind && self.is_calendar_synced(&calendar.proton_calendar_id)) {
            self.enqueue(Job { calendar_id: calendar.proton_calendar_id, manual: true, clears_warnings: true, full: true });
        }
        self.drain_in_background();
        Ok(())
    }

    /// Puts a calendar at the end of the queue, unless it is there or being synced already.
    pub(super) fn enqueue(&self, job: Job) {
        {
            let mut state = self.state();
            if let Some(queued) = state.queue.iter_mut().find(|queued| queued.calendar_id == job.calendar_id) {
                queued.clears_warnings |= job.clears_warnings;
                queued.full |= job.full;
                queued.manual &= job.manual; // (needed by the regular sync now: no click takes it off any more)
                return;
            }
            // The running one is enough, unless this one does more.
            if state.job.as_ref().is_some_and(|running| running.calendar_id == job.calendar_id && (running.clears_warnings || !job.clears_warnings) && (running.full || !job.full)) {
                return;
            }
            state.queue.push_back(job);
        }
        self.changed();
    }

    /// Works through the queue, also what comes in meanwhile. One failing calendar does not stop the others.
    pub(super) async fn drain_queue(&self) {
        loop {
            let runner = {
                let mut state = self.state();
                match &state.queue_runner {
                    Some(runner) => runner.clone(),
                    None if state.queue.is_empty() => return,
                    None => {
                        let me = self.me();
                        let runner = self.start((), async move {
                            me.run_queue().await;
                            me.state().queue_runner = None;
                            me.changed();
                        });
                        state.queue_runner = Some(runner.clone());
                        runner
                    }
                }
            };
            runner.await;
            if !self.proton.is_signed_in() {
                self.state().queue.clear();
            }
        }
    }

    pub(super) fn drain_in_background(&self) {
        let me = self.me();
        self.in_background(async move { me.drain_queue().await });
    }

    async fn run_queue(&self) {
        if self.state().connection_error.is_none() {
            self.set_health(Health::Syncing, Text::new(|| t!("Syncing calendars…")));
        }
        let mut any_succeeded = false;
        loop {
            if !self.proton.is_signed_in() {
                self.state().queue.clear();
                break;
            }
            let Some(job) = self.state().queue.pop_front() else { break };
            let calendar = match self.mirror.calendar(&job.calendar_id) {
                Ok(calendar) => calendar,
                Err(error) => {
                    log::error!("[sync] queue: {error}");
                    continue;
                }
            };
            // (looked at again here, so that an untick during a pass takes effect at once)
            let Some(calendar) = calendar.filter(|calendar| !calendar.removed && self.is_calendar_synced(&calendar.proton_calendar_id)) else { continue };
            let id = calendar.proton_calendar_id.clone();
            let started = now_ms();
            let generation = self.proton.generation();
            self.state().job = Some(job.clone());
            self.changed();
            let result = {
                let _lock = self.calendar_locks.lock(&id).await;
                self.sync_events(&calendar, job.full).await
            };
            let mut stop = false;
            match result {
                Ok(()) => {
                    any_succeeded = true;
                    let mut state = self.state();
                    state.calendar_errors.shift_remove(&id);
                    state.connection_error = None; // Proton answered
                    // (a refusal during this run stays yellow)
                    if job.clears_warnings && state.calendar_warnings.get(&id).is_some_and(|warning| warning.at < started) {
                        state.calendar_warnings.shift_remove(&id);
                    }
                }
                Err(error) => {
                    if matches!(error.kind, Kind::RateLimited { .. }) {
                        self.note_slow_down(&error); // (which empties the queue)
                    }
                    log::error!("[sync] \"{}\" failed: {error}", calendar_name(&calendar));
                    if error.kind == Kind::SessionExpired && generation == self.proton.generation() {
                        // One line and a new sign-in, not an error for each calendar.
                        self.state().queue.clear();
                        self.recover_session();
                        stop = true;
                    } else if self.proton.is_signed_in() {
                        let mut state = self.state();
                        state.calendar_errors.insert(id, Trouble { message: error.message, at: now_ms() });
                        if calendar.kind == CalendarKind::Holidays {
                            state.holidays_synced_on = None; // tried again by the next regular sync
                        }
                    }
                }
            }
            self.state().job = None;
            self.changed();
            if stop {
                break;
            }
        }
        self.state().own_busy = None;
        if let Err(error) = self.update_health(any_succeeded) {
            log::warn!("[sync] {error}");
        }
    }

    /// The status once the queue is empty: an error only when no calendar could be synced.
    fn update_health(&self, any_succeeded: bool) -> Result<()> {
        if !self.proton.is_signed_in() {
            return Ok(());
        }
        let trouble = self.state().connection_error.clone();
        if let Some(trouble) = trouble {
            self.set_health(Health::Error, trouble.message);
            return Ok(());
        }
        let synced: Vec<CalendarRecord> = self.mirror.calendars(false)?.into_iter().filter(|calendar| self.is_calendar_synced(&calendar.proton_calendar_id)).collect();
        let (failed, failed_events) = {
            let state = self.state();
            let failed: Vec<String> = synced.iter().filter(|calendar| state.calendar_errors.contains_key(&calendar.proton_calendar_id)).map(|calendar| calendar.display_name.clone()).collect();
            (failed, state.sync_stats.failed_events)
        };
        let none_worked = !synced.is_empty() && failed.len() >= synced.len();
        let names = failed.join(", ");
        let suffix = move || {
            let mut notes = Vec::new();
            if failed_events > 0 {
                notes.push(tn!("{count} event could not be decrypted", "{count} events could not be decrypted", failed_events));
            }
            if !names.is_empty() {
                notes.push(t!("sync failed for {calendars}", calendars = names));
            }
            if notes.is_empty() { String::new() } else { format!(" ({})", notes.join("; ")) }
        };
        if none_worked {
            self.set_health(Health::Error, Text::new(move || format!("{}{}", t!("No calendar could be synced"), suffix())));
            return Ok(());
        }
        if any_succeeded {
            self.state().last_successful_sync_at = Some(now_ms());
            if self.pending_changes(None) > 0 {
                self.flush_in_background(); // Proton answers again: what waited can go now
            }
        }
        self.state().verified = true;
        self.set_health(Health::Healthy, Text::new(move || format!("{}{}", t!("Bridge connected"), suffix())));
        Ok(())
    }

    // ── One calendar ───────────────────────────────────────────────────────────

    /// Unix seconds.
    pub(super) fn window(&self) -> (i64, i64) {
        let (config, now) = (self.config.load(), now_ms());
        ((now - config.event_lookback_days * DAY).div_euclid(1000), (now + config.event_lookahead_days * DAY).div_euclid(1000))
    }

    /// Brings a calendar's rows up to date. `full`: lists its window and compares. Otherwise the calendar's feed says what
    /// changed; without a cursor, or when Proton asks for it, it is listed all the same.
    pub(super) async fn sync_events(&self, calendar: &CalendarRecord, full: bool) -> Result<()> {
        let id = &calendar.proton_calendar_id;
        let mut cursor = None;
        if self.follows_feeds() {
            match calendar.feed_cursor.as_deref().filter(|_| !full) {
                Some(known) => {
                    let changes = self.proton.calendar_changes(id, Some(known)).await?;
                    if !changes.refresh {
                        let next = changes.cursor.clone();
                        self.apply_changes(calendar, changes).await?;
                        return Ok(self.mirror.set_calendar_feed(id, Some(&next), None)?);
                    }
                    log::info!("[sync] \"{}\": Proton asks for a full read: listing it again", calendar_name(calendar));
                    cursor = Some(changes.cursor);
                }
                // The cursor from before the listing: what happens during it is reported next time.
                None => cursor = Some(self.proton.calendar_changes(id, None).await?.cursor),
            }
        }
        self.list_in_full(calendar).await?;
        if let Some(cursor) = cursor.filter(|cursor| !cursor.is_empty()) {
            self.mirror.set_calendar_feed(id, Some(&cursor), Some(now_ms()))?;
        }
        Ok(())
    }

    /// Reads again only the series the feed reported something about.
    async fn apply_changes(&self, calendar: &CalendarRecord, changes: CalendarChanges) -> Result<()> {
        let id = &calendar.proton_calendar_id;
        let (from, to) = self.window();
        let mut uids: IndexSet<String> = IndexSet::new();
        for event in changes.changed.values() {
            // Outside the window and unknown here: nothing to do. (Moved out of it: its row goes.)
            if touches_window(event.start_time, event.end_time, event.rrule.as_deref(), from, to, None) || self.mirror.event_with(id, &event.id)?.is_some() {
                uids.insert(event.uid.clone());
            }
        }
        let mut deleted: HashSet<String> = HashSet::new();
        for event_id in &changes.deleted {
            if let Some(row) = self.mirror.event_with(id, event_id)?.filter(EventRecord::is_live) {
                let uid = self.proton_uid(&row);
                deleted.insert(uid.clone());
                uids.insert(uid);
            }
        }
        let mut changed = false;
        for uid in &uids {
            let events = self.proton.events_by_uid(id, uid).await?;
            self.count_events(events.len());
            let found = events.len();
            let events = in_window(events, from, to);
            let all = group_into_series(&events);
            let series = all.first();
            let mut row = match series {
                Some(series) => self.mirror.event_with(id, &series.key)?,
                None => None,
            };
            if row.is_none() {
                row = self.row_of_proton_uid(id, uid)?;
            }
            let Some(series) = series else {
                let Some(row) = row.filter(EventRecord::is_live) else { continue };
                if found == 0 && !deleted.contains(uid) {
                    // The feed says it changed, but the lookup by UID found nothing (it can miss an event just saved): that
                    // is no deletion; the next pass reads it again.
                    log::info!("[sync] \"{}\": Proton reported a change, but listed no event by its UID; kept as it is", named(&row));
                } else if !self.is_pending(id, &row.uid) {
                    self.mirror.mark_event_deleted(&row.proton_event_id)?;
                    self.note_meeting_gone(&row, now_ms());
                    self.state().pass_changes += 1;
                    changed = true;
                }
                continue;
            };
            changed |= self.apply_series(calendar, series, row)?;
        }
        Ok(self.mirror.record_calendar_poll(id, changed)?)
    }

    fn count_events(&self, count: usize) {
        let stats = &mut self.state().sync_stats;
        stats.total_events += count;
        stats.synced_events += count;
    }

    /// By its UID, or (made in a calendar app, which keeps its own UID) by the Proton event it is known by.
    fn row_of_proton_uid(&self, calendar_id: &str, proton_uid: &str) -> Result<Option<EventRecord>> {
        if let Some(row) = self.mirror.event_by_uid(calendar_id, proton_uid)? {
            return Ok(Some(row));
        }
        let ids: Vec<String> = self.state().proton_uids.iter().filter(|(_, uid)| *uid == proton_uid).map(|(id, _)| id.clone()).collect();
        for id in ids {
            if let Some(row) = self.mirror.event_with(calendar_id, &id)? {
                return Ok(Some(row));
            }
        }
        Ok(None)
    }

    pub(super) async fn list_in_full(&self, calendar: &CalendarRecord) -> Result<()> {
        let id = &calendar.proton_calendar_id;
        let (from, to) = self.window();
        let events = without_ended(self.proton.events(id, from, to).await?, from, to);
        self.count_events(events.len());
        let rows = self.mirror.events(id, true)?;
        let last_synced = calendar.last_synced_at.unwrap_or(0);
        let all = group_into_series(&events);
        let mut changed = false;
        let mut active: HashSet<String> = HashSet::new();
        for series in &all {
            active.insert(series.key.clone());
            if series.duplicates > 0 {
                log::warn!("[sync] \"{}\": {} duplicate event(s) with UID {} skipped", calendar_name(calendar), series.duplicates, series.uid);
            }
            // By its Proton event first: one made in a calendar app has another UID in Proton.
            let row = rows.iter().find(|row| row.proton_event_id == series.key).or_else(|| rows.iter().find(|row| row.uid == series.uid));
            changed |= self.apply_series(calendar, series, row.cloned())?;
        }
        // Gone from Proton (or out of the window), and not only filed under another event.
        let uids: HashSet<&str> = all.iter().map(|series| series.uid.as_str()).collect();
        for row in rows.iter().filter(|row| row.is_live() && !active.contains(&row.proton_event_id)) {
            let uid = self.proton_uid(row);
            if uids.contains(uid.as_str()) || uids.contains(row.uid.as_str()) {
                self.state().emails_changed.insert(uid);
            } else {
                self.note_meeting_gone(row, if last_synced > 0 { last_synced } else { now_ms() });
            }
        }
        // A row whose change waits for Proton is not missing there.
        let pending = self.state().pending.get(id).cloned().unwrap_or_default();
        active.extend(rows.iter().filter(|row| pending.contains(&row.uid)).map(|row| row.proton_event_id.clone()));
        let gone = self.mirror.mark_missing_events_deleted(id, &active.into_iter().collect::<Vec<_>>())?;
        if gone > 0 {
            self.state().pass_changes += gone;
            changed = true;
        }
        changed |= rows.iter().any(|row| row.deleted && row.last_synced_at > last_synced);
        Ok(self.mirror.record_calendar_poll(id, changed)?)
    }

    /// One series (or single event) into its row; true when the row is new or changed. `row`: the one it is known by.
    pub(super) fn apply_series(&self, calendar: &CalendarRecord, series: &Series, row: Option<EventRecord>) -> Result<bool> {
        let id = &calendar.proton_calendar_id;
        {
            let mut state = self.state();
            state.proton_uids.insert(series.key.clone(), series.uid.clone());
            // While an app's change to it waits for Proton, the row stays as the app saved it.
            let waits = |uid: &str| state.pending.get(id).is_some_and(|uids| uids.contains(uid)) && !state.replaying.contains(&(id.clone(), uid.to_string()));
            if waits(&series.uid) || row.as_ref().is_some_and(|row| waits(&row.uid)) {
                return Ok(false);
            }
        }
        let uid = row.as_ref().filter(|row| row.proton_event_id == series.key).map_or(&series.uid, |row| &row.uid).clone();
        let href = row.as_ref().map(|row| row.href.clone()).unwrap_or_else(|| event_href(&self.config.load().caldav_username, &calendar.slug, &uid));
        let mut next = served_row(series, id, &href, &uid);
        // Filed under another Proton event until now (an older copy, or the main event changed): replaced.
        let row = match row {
            Some(row) if row.proton_event_id != next.proton_event_id => {
                self.mirror.remove_event_by_uid(id, &row.uid)?;
                None
            }
            row => row,
        };
        if let Some(row) = row.as_ref().filter(|row| row.is_live()) {
            next = with_alarm_state_of(next, &row.serialized_ics);
        }
        let seen = |row: &EventRecord| (row.deleted, row.content_hash.clone(), row.serialized_ics.clone(), row.href.clone());
        if row.as_ref().is_some_and(|row| seen(row) == seen(&next)) {
            return Ok(false);
        }
        if let Some(row) = row.filter(|row| row.is_live() && !row.etag.is_empty() && row.etag != next.etag) {
            self.remember_replaced(&row);
        }
        self.mirror.upsert_event(&next)?;
        let mut state = self.state();
        state.emails_changed.insert(series.uid.clone());
        state.pass_changes += 1;
        Ok(true)
    }

    /// The meeting's UID in Proton; a row keeps the one a calendar app gave it.
    pub(super) fn proton_uid(&self, row: &EventRecord) -> String {
        self.state().proton_uids.get(&row.proton_event_id).cloned().unwrap_or_else(|| row.uid.clone())
    }

    pub(super) fn remember_replaced(&self, row: &EventRecord) {
        let now = now_ms();
        let mut state = self.state();
        state.replaced_versions.retain(|_, versions| {
            versions.retain(|version| now - version.at < REPLACED_MS);
            !versions.is_empty()
        });
        let versions = state.replaced_versions.entry((row.proton_calendar_id.clone(), row.uid.clone())).or_default();
        versions.push(Replaced { etag: row.etag.clone(), ics: row.serialized_ics.clone(), at: now });
        let extra = versions.len().saturating_sub(3);
        versions.drain(..extra);
    }

    // ── When ───────────────────────────────────────────────────────────────────

    pub(super) fn start_polling(&self) {
        self.state().polling = true;
        self.schedule_next_sync();
    }

    /// One interval after the last pass ended: yours while things change, every five minutes when quiet.
    pub(super) fn schedule_next_sync(&self) {
        let interval = self.config.load().poll_interval_ms;
        let feeds = self.follows_feeds();
        let mut state = self.state();
        if !state.polling {
            return;
        }
        let now = now_ms();
        let delay = next_sync_delay(now, state.last_activity_at, interval, feeds);
        state.next_sync_at = Some(now + delay);
        state.sync_timer = self.after(delay, |bridge| async move {
            bridge.state().sync_timer.0 = None;
            if let Err(error) = bridge.sync_now(PassKind::Auto, false).await {
                bridge.set_health(Health::Error, if error.message.is_empty() { t!("Sync failed") } else { error.message });
            }
        });
    }

    pub(super) fn stop_polling(&self) {
        {
            let mut state = self.state();
            state.polling = false;
            state.next_sync_at = None;
            state.sync_timer.stop();
            state.midnight_timer.stop();
            state.resume_timer.stop();
            state.connectivity_timer.stop();
        }
        self.stop_waiting_to_sign_in();
    }

    /// Public holidays once more at the next local midnight, while the app runs.
    fn schedule_midnight(&self) {
        let timer: Timer = self.after(ms_until_midnight(now_ms()), |bridge| async move { bridge.sync_holidays().await });
        self.state().midnight_timer = timer;
    }

    async fn sync_holidays(&self) {
        if !self.proton.is_signed_in() {
            return;
        }
        let today = local_day(now_ms());
        if self.state().holidays_synced_on.as_ref() != Some(&today) {
            let clears_warnings = Self::email_mode(&self.config.load()) == EmailMode::DryRun;
            for calendar in self.mirror.calendars(false).unwrap_or_default() {
                if calendar.kind == CalendarKind::Holidays && self.is_calendar_synced(&calendar.proton_calendar_id) {
                    self.enqueue(Job { calendar_id: calendar.proton_calendar_id, manual: false, clears_warnings, full: true });
                }
            }
            self.state().holidays_synced_on = Some(today);
            self.schedule_midnight();
            self.drain_queue().await;
        } else {
            self.schedule_midnight();
        }
    }
}

fn free_slug(name: &str, taken: &HashSet<String>) -> String {
    let base = slugify(name);
    std::iter::once(base.clone()).chain((2..).map(|number| format!("{base}-{number}"))).find(|slug| !taken.contains(slug)).unwrap_or(base)
}

fn raw_rule(event: &SyncedEvent) -> Option<&str> {
    event.raw["RRule"].as_str().filter(|rule| !rule.is_empty())
}

fn is_occurrence(event: &SyncedEvent) -> bool {
    event.raw["RecurrenceID"].as_i64().is_some_and(|id| id != 0)
}

/// Without the series with a COUNT whose last occurrence is over before the window (Proton's listing takes them for
/// endless). One stays while a changed occurrence of it is in the window, and when its end cannot be worked out.
fn without_ended(events: Vec<SyncedEvent>, from: i64, to: i64) -> Vec<SyncedEvent> {
    let ended: HashSet<String> = events.iter().filter(|event| {
        !is_occurrence(event) && raw_rule(event).is_some_and(has_count)
            && !touches_window(event.start_timestamp, event.end_timestamp, raw_rule(event), from, to, series_last_end(&event.decrypted.vevent))
            && !events.iter().any(|other| other.uid == event.uid && is_occurrence(other) && touches_window(other.start_timestamp, other.end_timestamp, None, from, to, None))
    }).map(|event| event.event_id.clone()).collect();
    events.into_iter().filter(|event| !ended.contains(&event.event_id)).collect()
}

/// What a full listing of the window would have of these events.
pub(super) fn in_window(events: Vec<SyncedEvent>, from: i64, to: i64) -> Vec<SyncedEvent> {
    without_ended(events, from, to).into_iter().filter(|event| {
        let rule = raw_rule(event).filter(|_| !is_occurrence(event));
        touches_window(event.start_timestamp, event.end_timestamp, rule, from, to, None)
    }).collect()
}

/// The row of a series or a single event, as calendar apps get it.
pub(super) fn served_row(series: &Series, calendar_id: &str, href: &str, uid: &str) -> EventRecord {
    if series.is_more_than_plain() {
        return series.record(calendar_id, href, uid);
    }
    let event = series.first();
    Plain {
        proton_event_id: series.key.clone(),
        proton_calendar_id: calendar_id.into(),
        uid: uid.into(),
        href: href.into(),
        title: event.title.clone(),
        description: event.description.clone(),
        location: event.location.clone(),
        start_timestamp: event.start_timestamp,
        end_timestamp: event.end_timestamp,
        timezone: event.timezone.clone(),
        is_all_day: event.is_all_day,
        modified_timestamp: event.modified_timestamp,
        proton_event_ids: IndexMap::new(),
        days: if event.is_all_day { Plain::days_of(&event.decrypted.vevent) } else { None },
        alarms: event.decrypted.reminders.alarms.clone(),
        conference: event.decrypted.conference.clone(),
    }.record(None)
}
