//! Events with other people: your answers to invitations, the meetings you organize, and reading again what Proton made of
//! them. Anything Proton Calendar could not do either is refused with the reason.

use proton_calendar::{
    client::{InvitationAnswer, Outcome, Reason, RefusedGuest, SaveMeeting},
    events::incoming,
    ical::Component,
    reminders::alarm_blocks,
    time::MINUTE,
};

use super::{Bridge, connection::named, passes::{REPLACED_MS, served_row}, saves::{Put, Saved, etag_matches}};
use crate::{
    apps::{AppKind, current_app, current_app_name},
    config::LeftoverEvent,
    logs::secret,
    mirror::{CalendarRecord, EventRecord},
    notices::{Notice, Page},
    now_ms,
    proton::{Error, Feature, Kind, Result},
    series::{
        You, alarm_keys, changed_alarms, client_scheduling, describe_shape, group_into_series, has_participants, has_recurrence, is_sendable, occurrence_key, only_new_occurrence_alarms,
        organizer_of, same_except_answers, same_for_proton, stale_occurrences,
    },
    t,
};

/// How long the deletion that follows a refused move is refused too.
const MOVE_REFUSAL_MS: i64 = 5 * MINUTE;

pub(super) fn stale() -> Error {
    Error::new(Kind::Stale, t!("This invitation changed since {app} last read it; nothing was sent. {app} shows the current version after its next refresh.", app = current_app_name()))
}

pub(super) fn stale_meeting() -> Error {
    Error::new(Kind::Stale, t!("This meeting changed since {app} last read it; nothing was sent. {app} shows the current version after its next refresh, then make your change again.", app = current_app_name()))
}

fn change_of_invitation() -> Error {
    Error::refused(t!("You were invited to this event, so only its organizer can change it."))
}

fn reminder_of_occurrence() -> Error {
    Error::refused(t!("Proton keeps the reminders of this series for all its events: an occurrence that was not changed on its own has no reminders of its own. Set the reminder on all events instead."))
}

fn answer_of_occurrence() -> Error {
    Error::refused(if current_app().is_some_and(|app| app.kind == AppKind::Thunderbird) {
        t!("Proton takes one answer for the whole series (or for occurrences the organizer changed). In Thunderbird, right-click the event → Attendance → Complete Series; or answer this occurrence in Proton Calendar.")
    } else {
        t!("Proton takes one answer for the whole series (or for occurrences the organizer changed). Answer the whole series, or answer this occurrence in Proton Calendar.")
    })
}

fn parsed(ics: &str) -> Vec<Component> {
    incoming(ics).unwrap_or_default()
}

/// What reading one series again came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reread {
    Done,
    /// Proton lists nothing under its UID: no proof that it is gone.
    Unconfirmed,
    NotPossible,
}

/// Something asked of Proton about a meeting.
enum Step<'a> {
    Answer { event: String, answer: InvitationAnswer, aligned: Vec<String> },
    Remove { event: String, notify: bool },
    Cancel { event: String, notify: bool },
    Save(&'a SaveMeeting),
}

impl Bridge {
    /// Whether you organize it.
    pub(super) fn organizes(&self, ics: &str) -> bool {
        organizer_of(ics).is_some_and(|organizer| self.is_own_address(&organizer))
    }

    // ── Saving ─────────────────────────────────────────────────────────────────

    /// A save of an event with an organizer or guests, before or after it: an answer, a change of a meeting of yours, only
    /// reminders, or nothing Proton stores. `None`: nobody else is involved.
    pub(super) async fn save_with_people(&self, calendar: &CalendarRecord, existing: Option<&EventRecord>, ics: &str, put: &Put) -> Result<Option<Saved>> {
        let live = existing.filter(|row| row.is_live());
        let Some(row) = live.filter(|row| has_participants(&row.serialized_ics)) else {
            if !has_participants(ics) {
                return Ok(None);
            }
            // Guests added: a new meeting, or an event of yours that becomes one. The reminders of a meeting are personal in
            // Proton: they are set on their own after the change, so that guests hear nothing of them.
            let saved = self.save_meeting(calendar, live, ics, put).await?;
            let after = parsed(ics);
            let alarms = match live {
                _ if !self.proton.can(Feature::Reminders) => Vec::new(),
                Some(live) => changed_alarms(&parsed(&live.serialized_ics), &after),
                // (one made without any gets the calendar's defaults, like a plain event)
                None => alarm_keys(&after).into_iter().filter(|(key, alarms)| !alarms.is_empty() || !key.is_empty()).map(|(key, _)| key).collect(),
            };
            return self.set_reminders(calendar, saved, ics, &alarms, false).await.map(Some);
        };
        let unchanged = || Ok(Some(Saved::changed(row.clone())));
        let mine = self.organizes(&row.serialized_ics);
        let (before, after) = (parsed(&row.serialized_ics), parsed(ics));
        let comparable = !before.is_empty() && !after.is_empty();
        let alarms = if comparable && self.proton.can(Feature::Reminders) { changed_alarms(&before, &after) } else { Vec::new() };
        if comparable && same_for_proton(&before, &after) {
            if !alarms.is_empty() {
                return self.set_reminders(calendar, Saved::changed(row.clone()), ics, &alarms, true).await.map(Some);
            }
            if !mine {
                let you = You::new(&self.addresses());
                let answers: Vec<String> = after.iter().flat_map(|event| you.answers(event)).collect();
                let answers = if answers.is_empty() { "none — no guest with one of your addresses".to_string() } else { answers.join(", ") };
                log::info!("[invitations] {}: save of an invitation that changes nothing in Proton (your answer in it: {answers}) — {}", row.uid, describe_shape(ics));
            }
            return unchanged();
        }
        if mine {
            // An alert on one occurrence only: Proton has no place for it, so it would be dropped without a word.
            if comparable && only_new_occurrence_alarms(&before, &after) {
                return Err(reminder_of_occurrence());
            }
            let saved = self.save_meeting(calendar, live, ics, put).await?;
            return self.set_reminders(calendar, saved, ics, &alarms, false).await.map(Some);
        }
        if comparable {
            if before.iter().all(|event| event.text("status").is_some_and(|status| status.eq_ignore_ascii_case("CANCELLED"))) {
                // Calendar.app saves a changed copy before it sends the delete: refusing that stopped the delete.
                log::info!("[invitations] {}: save of a cancelled invitation taken as it is (nothing written) — {}", row.uid, describe_shape(ics));
                return unchanged();
            }
            if let Some(saved) = self.save_answer(calendar, row, &before, &after, put).await? {
                return self.set_reminders(calendar, saved, ics, &alarms, false).await.map(Some);
            }
        }
        // (what the app sent, without its texts, for the next case that should not be refused)
        log::info!("[invitations] {}: change of an invitation refused — before {}; sent {}", row.uid, describe_shape(&row.serialized_ics), describe_shape(ics));
        Err(change_of_invitation())
    }

    /// Accept, Maybe or Decline, as calendar apps save them. `None`: it is something else.
    async fn save_answer(&self, calendar: &CalendarRecord, row: &EventRecord, before: &[Component], after: &[Component], put: &Put) -> Result<Option<Saved>> {
        let you = You::new(&self.addresses());
        let mut answers = you.changed_answers(before, after).unwrap_or_default();
        if answers.is_empty() {
            // (first, as the occurrence Calendar.app adds for an alert repeats your answer to the series)
            if only_new_occurrence_alarms(before, after) {
                return Err(reminder_of_occurrence());
            }
            if you.repeats_series_answer(before, after) {
                log::info!("[invitations] {}: the occurrences answered in this save repeat the answer the series already has — nothing to do (the app's copy is behind; it fetches the current one)", row.uid);
                return Ok(Some(Saved::changed(row.clone())));
            }
            if !you.answers_new_occurrence(before, after) {
                return Ok(None);
            }
            // Other apps answer from the occurrence you opened: for a series not answered yet that is the answer. In
            // Calendar.app you chose "only this event".
            let answer = put.app.filter(|app| *app != AppKind::CalendarApp).and_then(|_| you.series_answer(before, after)).ok_or_else(answer_of_occurrence)?;
            self.require_current(calendar, row, put)?;
            log::info!(
                "[invitations] {}: {} answered one occurrence of a series not answered yet ({answer}) — taken as your answer for the whole series, as Proton Calendar does",
                row.uid,
                if put.app == Some(AppKind::Thunderbird) { "Thunderbird" } else { "the app" }
            );
            answers = vec![(String::new(), answer)];
        } else {
            self.require_current(calendar, row, put)?;
        }
        match self.answer(calendar, row, &answers).await {
            Err(error) if error.kind == Kind::InvitationCancelled => {
                log::info!("[invitations] {}: answer to an invitation the organizer cancelled meanwhile — taken as it is (nothing sent or written)", row.uid);
                Ok(Some(Saved::changed(row.clone())))
            }
            result => result.map(Some),
        }
    }

    /// An answer that "changed" from an outdated copy may be one you never gave.
    fn require_current(&self, calendar: &CalendarRecord, row: &EventRecord, put: &Put) -> Result<()> {
        let if_match = put.if_match.as_deref();
        if etag_matches(if_match, &row.etag) || self.differs_in_nothing_stored(calendar, row, if_match) { Ok(()) } else { Err(stale()) }
    }

    async fn answer(&self, calendar: &CalendarRecord, row: &EventRecord, answers: &[(String, String)]) -> Result<Saved> {
        if answers.iter().any(|(_, answer)| !is_sendable(answer)) {
            return Err(Error::refused(t!("Only Accept, Maybe and Decline can be sent to the organizer. Answer in Proton Calendar instead.")));
        }
        let ids = row.event_ids();
        if answers.iter().any(|(key, _)| !ids.contains_key(key)) {
            return Err(answer_of_occurrence());
        }
        let parsed = |answer: &str| match answer {
            "ACCEPTED" => InvitationAnswer::Accepted,
            "DECLINED" => InvitationAnswer::Declined,
            _ => InvitationAnswer::Tentative,
        };
        // The answer to the series first; occurrences answered the same follow it silently, others get their own.
        let series = answers.iter().find(|(key, _)| key.is_empty()).map(|(_, answer)| answer);
        let mut steps = Vec::new();
        if let Some(answer) = series {
            let aligned = answers.iter().filter(|(key, own)| !key.is_empty() && own == answer).map(|(key, _)| ids[key].clone()).collect();
            steps.push(Step::Answer { event: ids[""].clone(), answer: parsed(answer), aligned });
        }
        steps.extend(answers.iter().filter(|(key, own)| !key.is_empty() && Some(own) != series).map(|(key, own)| Step::Answer { event: ids[key].clone(), answer: parsed(own), aligned: Vec::new() }));
        self.run_steps(calendar, row, steps).await?;
        let uid = self.proton_uid(row);
        self.state().emails_changed.insert(uid);
        Ok(Saved::changed(self.mirror.event_by_uid(&calendar.proton_calendar_id, &row.uid)?.unwrap_or_else(|| row.clone())))
    }

    /// A meeting you organize: Proton saves it and the guests are emailed, as from Proton Calendar.
    async fn save_meeting(&self, calendar: &CalendarRecord, existing: Option<&EventRecord>, ics: &str, put: &Put) -> Result<Saved> {
        let id = &calendar.proton_calendar_id;
        let had_guests = existing.is_some_and(|row| has_participants(&row.serialized_ics));
        // RFC 6638: the app sends the invitations itself, or nobody does.
        let scheduling = client_scheduling(ics);
        if !scheduling.is_empty() {
            let list: Vec<&str> = scheduling.iter().map(|entry| entry.description.as_str()).collect();
            log::warn!("[invitations] refused {}: {} — {}", crate::ics::peek_uid(ics).unwrap_or_else(|| "(no UID)".into()), list.join("; "), describe_shape(ics));
            let app = current_app_name();
            return Err(Error::refused(if scheduling.iter().all(|entry| entry.nobody) {
                t!("{app} asked for this change to be saved without telling your guests (SCHEDULE-AGENT=NONE). Proton Calendar always tells guests about a change, so nothing was saved or sent. Make the change again, or change it in Proton Calendar.", app = app)
            } else {
                t!("{app} wants to send the invitations for this event itself, which the bridge does not support. Invite your guests from the event in {app} again, or in Proton Calendar.", app = app)
            }));
        }
        if organizer_of(ics).is_some_and(|organizer| !self.is_own_address(&organizer)) {
            return Err(if had_guests { change_of_invitation() } else { Error::refused(t!("Invitations can only be sent from your own addresses. This event names someone else as its organizer.")) });
        }
        // From an outdated copy, a save could take guests off again that were added meanwhile.
        if let Some(row) = existing && !etag_matches(put.if_match.as_deref(), &row.etag) && !self.differs_in_answers(calendar, row, put.if_match.as_deref()) {
            return Err(stale_meeting());
        }
        let recurring = has_recurrence(ics) || existing.is_some_and(|row| row.event_ids().len() > 1 || has_recurrence(&row.serialized_ics));
        let mut events = incoming(ics)?;
        if let Some(row) = existing.filter(|_| recurring) {
            self.drop_stale_occurrences(calendar, row, &mut events);
        }
        let first = events.first().ok_or("The submitted ICS payload does not contain a VEVENT".to_string())?;
        let uid = Some(first.uid()).filter(|uid| !uid.is_empty()).map(str::to_string).or_else(|| existing.map(|row| row.uid.clone())).unwrap_or_default();
        let title = first.text("summary").unwrap_or("").to_string();
        if events.iter().any(|event| !event.uid().is_empty() && event.uid() != uid) {
            return Err(Error::other("All VEVENTs of a calendar object must share one UID"));
        }
        if existing.is_none() && self.mirror.live_events_by_uid(&uid)?.iter().any(|row| row.proton_calendar_id != *id) {
            // Calendar.app deletes the original after this: refused too.
            self.state().refused_moves.insert(uid, now_ms());
            return Err(Error::refused(t!("This meeting is already in another of your calendars. {app} moves events by copying and deleting them, which would send your guests a new invitation and then a cancellation. Move it in Proton Calendar instead.", app = current_app_name())));
        }
        // A new meeting has no row yet: it is served under the address the app chose.
        let row = existing.cloned().unwrap_or_else(|| EventRecord {
            proton_event_id: String::new(),
            proton_calendar_id: id.clone(),
            uid: uid.clone(),
            href: put.href.clone(),
            etag: String::new(),
            content_hash: String::new(),
            serialized_ics: ics.into(),
            title: title.clone(),
            description: String::new(),
            location: String::new(),
            start_timestamp: 0,
            end_timestamp: 0,
            timezone: "UTC".into(),
            is_all_day: false,
            modified_timestamp: now_ms(),
            deleted: false,
            last_synced_at: now_ms(),
            proton_event_ids: Default::default(),
        });
        let meeting = SaveMeeting {
            calendar_id: id.clone(),
            event_id: existing.map(|row| row.event_ids().get("").cloned().unwrap_or_else(|| row.proton_event_id.clone())),
            events,
            // What the app's copy was based on: if Proton has other guests or times by now, it is refused.
            based_on: existing.map(|row| incoming(&row.serialized_ics)).transpose()?.unwrap_or_default(),
            // Who cannot be invited is left out and the rest saved, so that the meeting is not lost; the app is told.
            without_refused_guests: true,
        };
        let dropped = self.run_steps(calendar, &row, vec![Step::Save(&meeting)]).await?;
        if !dropped.is_empty() {
            let guests: Vec<String> = dropped.iter().map(|guest| format!("{} ({})", guest.email, guest.reason)).collect();
            let message = t!("Saved without {guests}; the other changes went through. Fix the address or the allowlist and add them again.", guests = guests.join(", "));
            log::warn!("[invitations] \"{}\": {message}", if title.is_empty() { uid } else { secret(&title) });
            return Err(Error::new(Kind::Invitation { partial: true }, message));
        }
        Ok(Saved::changed(self.mirror.event_by_uid(id, &uid)?.unwrap_or(row)))
    }

    /// A save after a conflict carries the app's whole item, also the occurrences it did not change, as they were before
    /// Proton's last change: those are left as Proton has them.
    fn drop_stale_occurrences(&self, calendar: &CalendarRecord, row: &EventRecord, events: &mut Vec<Component>) {
        let earlier: Vec<Vec<Component>> = self.replaced_versions(calendar, row).into_iter().map(|(_, ics)| parsed(&ics)).collect();
        if earlier.is_empty() {
            return;
        }
        let stale = stale_occurrences(events, &parsed(&row.serialized_ics), &earlier);
        if !stale.is_empty() {
            log::info!(
                "[invitations] {}: the save's {} match the version served before the last change, not Proton's — the app's copy is behind there, those occurrences are left as Proton has them",
                row.uid,
                stale.join(", ")
            );
            events.retain(|event| !stale.contains(&occurrence_key(event)));
        }
    }

    // ── Versions a sync replaced ───────────────────────────────────────────────

    fn replaced_versions(&self, calendar: &CalendarRecord, row: &EventRecord) -> Vec<(String, String)> {
        let now = now_ms();
        let versions = self.state().replaced_versions.get(&(calendar.proton_calendar_id.clone(), row.uid.clone())).cloned().unwrap_or_default();
        versions.into_iter().filter(|version| now - version.at < REPLACED_MS).map(|version| (version.etag, version.ics)).collect()
    }

    /// The app's copy, when it is one a sync replaced in the last minutes.
    fn version_of(&self, calendar: &CalendarRecord, row: &EventRecord, if_match: Option<&str>) -> Option<Vec<Component>> {
        let (_, ics) = self.replaced_versions(calendar, row).into_iter().find(|(etag, _)| etag_matches(if_match, etag))?;
        incoming(&ics).ok()
    }

    /// The app's copy is older, but only in what Proton does not store: as good as the current one.
    pub(super) fn differs_in_nothing_stored(&self, calendar: &CalendarRecord, row: &EventRecord, if_match: Option<&str>) -> bool {
        self.version_of(calendar, row, if_match).zip(incoming(&row.serialized_ics).ok()).is_some_and(|(theirs, ours)| same_for_proton(&theirs, &ours))
    }

    /// The app's copy is older, but only in guests' answers, which always come from Proton.
    pub(super) fn differs_in_answers(&self, calendar: &CalendarRecord, row: &EventRecord, if_match: Option<&str>) -> bool {
        let only_answers = self.version_of(calendar, row, if_match).zip(incoming(&row.serialized_ics).ok()).is_some_and(|(theirs, ours)| same_except_answers(&theirs, &ours));
        if only_answers {
            log::info!("[invitations] {}: Calendar.app's copy predates the last sync, but only answers differ; going ahead", row.uid);
        }
        only_answers
    }

    /// A change that will wait for Proton is sent without an If-Match later, so an outdated one is refused before.
    pub(super) fn refuse_outdated(&self, slug: &str, uid: &str, if_match: Option<&str>) -> Result<()> {
        if if_match.is_none_or(str::is_empty) {
            return Ok(());
        }
        let Some(calendar) = self.mirror.calendar_by_slug(slug).ok().flatten() else { return Ok(()) };
        let Some(row) = self.mirror.event_by_uid(&calendar.proton_calendar_id, uid)?.filter(EventRecord::is_live) else { return Ok(()) };
        if etag_matches(if_match, &row.etag) || self.differs_in_nothing_stored(&calendar, &row, if_match) {
            return Ok(());
        }
        let mine = has_participants(&row.serialized_ics) && self.organizes(&row.serialized_ics);
        if mine && self.differs_in_answers(&calendar, &row, if_match) {
            return Ok(());
        }
        Err(if mine { stale_meeting() } else { stale() })
    }

    // ── Reminders ──────────────────────────────────────────────────────────────

    /// Sets the reminders of these occurrences ("": the main event) through Proton's personal part, which tells nobody.
    /// `required`: they are all this save is about, so a failure is one.
    async fn set_reminders(&self, calendar: &CalendarRecord, saved: Saved, ics: &str, occurrences: &[String], required: bool) -> Result<Saved> {
        if occurrences.is_empty() || !self.proton.can(Feature::Reminders) {
            return Ok(saved);
        }
        let id = &calendar.proton_calendar_id;
        let row = self.mirror.event_by_uid(id, &saved.row.uid)?.unwrap_or_else(|| saved.row.clone());
        let ids = row.event_ids();
        let (mut changed, mut failures) = (false, Vec::new());
        let mut without_own_event = 0; // (Proton keeps their reminders with the series)
        for key in occurrences {
            let event = ids.get(key).filter(|event| !event.is_empty()).cloned().or_else(|| key.is_empty().then(|| row.proton_event_id.clone()));
            let Some(event) = event else {
                without_own_event += 1;
                continue;
            };
            match self.proton.set_reminders(id, &event, &alarms_of_occurrence(ics, key)).await {
                Ok(set) => changed |= set,
                Err(error) => failures.push(error),
            }
        }
        for failure in &failures {
            log::warn!("[reminders] \"{}\": reminders not saved: {failure}", named(&row));
        }
        if required && !changed && let Some(failure) = failures.first() {
            return Err(Error::other(t!("The reminders could not be saved in Proton: {error}", error = failure)));
        }
        if without_own_event > 0 {
            if required && !changed && failures.is_empty() {
                return Err(reminder_of_occurrence());
            }
            log::warn!(
                "[reminders] \"{}\": {without_own_event} occurrence(s) without an event of their own keep the series' reminders ({}{})",
                named(&row),
                if required { "reminders only" } else { "saved with another change" },
                if changed { ", other reminders set" } else { "" }
            );
        }
        if changed {
            let uid = self.proton_uid(&row);
            self.refresh_after_write(calendar, &row, &uid, false).await;
        }
        Ok(Saved { read_again: true, ..saved })
    }

    // ── Deleting ───────────────────────────────────────────────────────────────

    /// Deletes a meeting you organize, with all its occurrences; the guests get a cancellation.
    pub(super) async fn cancel_meeting(&self, calendar: &CalendarRecord, row: &EventRecord, notify: bool) -> Result<()> {
        let moved = self.state().refused_moves.get(&row.uid).copied();
        if moved.is_some_and(|at| now_ms() - at < MOVE_REFUSAL_MS) {
            return Err(Error::refused(t!("{app} just tried to move this meeting to another calendar; that was refused, so the meeting stays here. Deleting it now would cancel it for all guests. Move it in Proton Calendar, or delete it again in a few minutes.", app = current_app_name())));
        }
        let event = row.event_ids().get("").cloned().unwrap_or_else(|| row.proton_event_id.clone());
        self.run_steps(calendar, row, vec![Step::Cancel { event, notify }]).await?;
        self.gone(calendar, row)
    }

    /// Removes an invitation, the whole series; the organizer is told you decline, if you had said yes or maybe.
    pub(super) async fn remove_invitation(&self, calendar: &CalendarRecord, row: &EventRecord, notify: bool) -> Result<()> {
        let ids = row.event_ids();
        // Without a main event these are single occurrences: each is removed on its own.
        let mut targets: Vec<String> = Vec::new();
        for event in ids.get("").into_iter().cloned().chain(ids.values().filter(|_| !ids.contains_key("")).cloned()) {
            if !targets.contains(&event) {
                targets.push(event);
            }
        }
        self.run_steps(calendar, row, targets.into_iter().map(|event| Step::Remove { event, notify }).collect()).await?;
        self.gone(calendar, row)
    }

    fn gone(&self, calendar: &CalendarRecord, row: &EventRecord) -> Result<()> {
        self.mirror.mark_event_deleted(&row.proton_event_id)?;
        self.bump(calendar)?;
        self.note_meeting_gone(row, now_ms());
        Ok(())
    }

    /// It left your calendars (at the latest at `at`): emails about it are dealt with.
    pub(super) fn note_meeting_gone(&self, row: &EventRecord, at: i64) {
        let uid = self.proton_uid(row);
        let mut state = self.state();
        state.emails_gone.insert(uid.clone(), at);
        state.emails_changed.insert(uid);
    }

    // ── Asking Proton ──────────────────────────────────────────────────────────

    async fn run_step(&self, calendar_id: &str, step: &Step<'_>) -> Result<Outcome> {
        match step {
            Step::Answer { event, answer, aligned } => self.proton.answer_invitation(calendar_id, event, *answer, aligned).await,
            Step::Remove { event, notify } => self.proton.remove_invitation(calendar_id, event, *notify).await,
            Step::Cancel { event, notify } => self.proton.cancel_meeting(calendar_id, event, *notify).await,
            Step::Save(meeting) => self.proton.save_meeting(meeting).await,
        }
    }

    /// Does these one after the other, up to the first that does not go through. Afterwards the event is read again if
    /// anything may have changed. Returns the new guests who could not be invited.
    async fn run_steps(&self, calendar: &CalendarRecord, row: &EventRecord, steps: Vec<Step<'_>>) -> Result<Vec<RefusedGuest>> {
        let mut changed = false;
        let mut target: (Option<String>, Option<String>) = (None, None); // the event, its UID at Proton
        let mut deleted_itself = false;
        let mut dropped = Vec::new();
        let mut result = Ok(());
        for step in &steps {
            let mut outcome = match self.run_step(&calendar.proton_calendar_id, step).await {
                Ok(outcome) => outcome,
                Err(error) => {
                    result = Err(error);
                    break;
                }
            };
            dropped.append(&mut outcome.dropped_guests);
            if outcome.event_id.is_some() || outcome.proton_uid.is_some() {
                target = (outcome.event_id.clone(), outcome.proton_uid.clone());
            }
            // (a series' save may delete changed occurrences only)
            let itself = |id: &String| *id == row.proton_event_id || Some(id) == outcome.event_id.as_ref() || row.event_ids().values().any(|own| own == id);
            deleted_itself |= outcome.success && outcome.deleted_event_ids.iter().any(itself);
            for warning in &outcome.warnings {
                log::warn!("[invitations] {warning}");
            }
            if !outcome.success {
                changed |= matches!(outcome.reason, None | Some(Reason::Incomplete | Reason::Failed | Reason::Cancelled | Reason::Stale));
                result = Err(self.failure_of(outcome));
                break;
            }
            changed = true;
            self.note_emails(row, &outcome);
        }
        // Proton's UID of a meeting made in a calendar app is known from now on.
        let event_id = target.0.clone().unwrap_or_else(|| row.proton_event_id.clone());
        if let Some(uid) = target.1.clone().filter(|_| !event_id.is_empty()) {
            self.state().proton_uids.insert(event_id.clone(), uid);
        }
        if changed {
            let row = if row.proton_event_id.is_empty() { EventRecord { proton_event_id: event_id, ..row.clone() } } else { row.clone() };
            let uid = target.1.unwrap_or_else(|| self.proton_uid(&row));
            self.refresh_after_write(calendar, &row, &uid, deleted_itself).await;
        }
        result.map(|()| dropped)
    }

    #[cfg(feature = "suites")]
    pub(super) async fn suite_run(&self, calendar: &CalendarRecord, row: &EventRecord, count: usize) -> Result<()> {
        let steps = (0..count).map(|number| Step::Answer { event: format!("suite:{number}"), answer: InvitationAnswer::Accepted, aligned: Vec::new() }).collect();
        self.run_steps(calendar, row, steps).await.map(drop)
    }

    fn failure_of(&self, outcome: Outcome) -> Error {
        let message = outcome.error.unwrap_or_else(|| "The invitation could not be answered".into());
        match outcome.reason {
            None | Some(Reason::Failed) => Error::new(if outcome.unreachable { Kind::NoAnswer } else { Kind::Other }, message),
            // (Emailed but not saved: refused, so that the app does not try again by itself; when you do, it is finished
            // without a second email.)
            Some(Reason::Incomplete | Reason::Blocked | Reason::DryRun | Reason::Unsupported) => Error::refused(message),
            Some(Reason::Cancelled) => Error::new(Kind::InvitationCancelled, message),
            Some(Reason::Stale) => Error::new(Kind::Stale, message),
            Some(Reason::RateLimited) => {
                // Nothing was sent; an event Proton has without guests (a new meeting's first step) goes with the next pass.
                if let Some(leftover) = outcome.leftover {
                    self.remember_leftover(leftover.calendar_id, leftover.event_id);
                }
                Error::new(Kind::RateLimited { retry_at: outcome.retry_at.filter(|at| *at > 0).unwrap_or(now_ms() + MINUTE), before_write: false }, message)
            }
        }
    }

    /// Emails that were not sent, although the change was saved: some wait for a slow-down to end.
    fn note_emails(&self, row: &EventRecord, outcome: &Outcome) {
        use proton_calendar::client::Sending;
        let failed = || outcome.emails.iter().filter(|email| email.outcome == Sending::Failed);
        if let Some(waiting) = failed().find(|email| email.deferred == Some(true)) {
            let retry_at = waiting.retry_at.filter(|at| *at > 0).unwrap_or(now_ms() + MINUTE);
            self.note_slow_down(&Error::new(Kind::RateLimited { retry_at, before_write: false }, "Proton asked to slow down"));
        }
        let unsent: Vec<_> = failed().filter(|email| email.deferred != Some(true)).collect();
        if let Some(first) = unsent.first() {
            let body: Vec<String> = unsent.iter().map(|email| {
                let to: Vec<&str> = email.to.iter().map(|to| to.email.as_str()).collect();
                format!("{}: {}", to.join(", "), email.detail.clone().filter(|detail| !detail.is_empty()).unwrap_or_else(|| t!("not sent")))
            }).collect();
            let notice = Notice::new(format!("unsent:{}", row.uid), t!("Saved, but not every guest was emailed"), body.join("; "), Page::Overview);
            self.notify(Notice { subtitle: Some(first.event_title.clone()), ..notice });
        }
    }

    // ── Reading again ──────────────────────────────────────────────────────────

    /// Reads again what was just changed: that event or series only, so that the app's request stays short.
    async fn refresh_after_write(&self, calendar: &CalendarRecord, row: &EventRecord, proton_uid: &str, gone_expected: bool) {
        let _lock = self.calendar_locks.lock(&calendar.proton_calendar_id).await;
        let reread = async {
            let reread = self.refresh_series(calendar, row, proton_uid, gone_expected).await?;
            if reread == Reread::Done {
                return Ok(());
            }
            let current = self.mirror.calendar_by_slug(&calendar.slug)?.unwrap_or_else(|| calendar.clone());
            // Not found by its UID: the calendar's changes decide.
            self.sync_events(&current, reread == Reread::NotPossible).await
        };
        if let Err(error) = reread.await {
            log::warn!("[invitations] could not re-read \"{}\" after the change: {error}", named(row));
        }
    }

    /// Makes a row anew from Proton; it keeps the UID the calendar app knows. `gone_expected`: the change itself removed it.
    /// (The calendar's lock is held.)
    pub(super) async fn refresh_series(&self, calendar: &CalendarRecord, row: &EventRecord, proton_uid: &str, gone_expected: bool) -> Result<Reread> {
        if !self.proton.can(Feature::SingleSeries) {
            return Ok(Reread::NotPossible);
        }
        let id = &calendar.proton_calendar_id;
        let events = self.proton.events_by_uid(id, proton_uid).await?;
        let listed = events.len();
        // Changed occurrences outside the window are not served; the main event stays, wherever it is.
        let (from, to) = self.window();
        let events: Vec<_> = events.into_iter().filter(|event| event.raw["RecurrenceID"].as_i64().is_none_or(|at| at == 0) || event.end_timestamp >= from && event.start_timestamp <= to).collect();
        let all = group_into_series(&events);
        let Some(series) = all.first() else {
            if gone_expected {
                if !row.proton_event_id.is_empty() {
                    self.mirror.mark_event_deleted(&row.proton_event_id)?;
                }
                self.bump(calendar)?;
                return Ok(Reread::Done);
            }
            // No proof that it is gone: the lookup can miss an event just saved, and one made in a calendar app has another
            // UID in Proton.
            let known = if proton_uid != row.uid { "Proton UID" } else if self.state().proton_uids.contains_key(&row.proton_event_id) { "confirmed UID" } else { "Calendar.app UID" };
            log::info!(
                "[sync] re-read of \"{}\" after a change: Proton listed {listed} event(s) by its {known} ({} in the sync window); the calendar's changes decide instead",
                if row.title.is_empty() { "…".into() } else { secret(&row.title) },
                events.len()
            );
            return Ok(Reread::Unconfirmed);
        };
        let next = served_row(series, id, &row.href, &row.uid);
        if self.mirror.event_by_uid(id, &row.uid)?.is_some_and(|current| current.deleted || current.proton_event_id != next.proton_event_id) {
            self.mirror.remove_event_by_uid(id, &row.uid)?;
        }
        self.mirror.upsert_event(&next)?;
        self.bump(calendar)?;
        Ok(Reread::Done)
    }

    // ── Events left without guests ─────────────────────────────────────────────

    fn account_name_for_files(&self) -> String {
        self.proton.username().or_else(|| self.state().known_username.clone()).unwrap_or_default()
    }

    /// Kept with the settings: quitting during the pause must not leave it in Proton for good.
    fn remember_leftover(&self, calendar_id: String, event_id: String) {
        let account = self.account_name_for_files();
        self.config.update(|config| {
            config.leftover_events.retain(|entry| entry.event_id != event_id);
            config.leftover_events.push(LeftoverEvent { calendar_id, event_id, account, at: now_ms() });
        });
    }

    /// Removes them before the calendars are read, so that they never reach a calendar app. Only the account's own.
    pub(super) async fn remove_leftovers(&self) -> Result<()> {
        let account = self.account_name_for_files();
        let mine = self.config.load().leftover_events.into_iter().filter(|entry| entry.account.is_empty() || account.is_empty() || entry.account.eq_ignore_ascii_case(&account));
        for LeftoverEvent { calendar_id, event_id, .. } in mine {
            match self.proton.delete_event(&calendar_id, &event_id).await {
                Ok(()) => log::info!("[invitations] removed the event a slow-down left without guests ({event_id})"),
                Err(error) if matches!(error.kind, Kind::RateLimited { .. } | Kind::SessionExpired) => return Err(error),
                Err(error) if error.is_unreachable() => {
                    log::warn!("[invitations] the event a slow-down left without guests waits to be removed ({event_id}): {error}");
                    return Ok(());
                }
                Err(error) => log::warn!("[invitations] could not remove the event a slow-down left without guests ({event_id}): {error}"),
            }
            self.config.update(|config| config.leftover_events.retain(|entry| entry.event_id != event_id));
        }
        Ok(())
    }
}

/// The alarms of one occurrence in an app's text.
fn alarms_of_occurrence(ics: &str, key: &str) -> Vec<String> {
    let unfolded = crate::ics::unfold(ics);
    let mut rest = unfolded.as_str();
    while let Some(start) = rest.find("BEGIN:VEVENT") {
        let Some(end) = rest[start..].find("END:VEVENT").map(|end| start + end + "END:VEVENT".len()) else { break };
        let block = &rest[start..end];
        let event = parsed(&format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{block}\r\nEND:VCALENDAR\r\n"));
        if event.first().is_some_and(|event| occurrence_key(event) == key) {
            return alarm_blocks(block);
        }
        rest = &rest[end..];
    }
    Vec::new()
}
