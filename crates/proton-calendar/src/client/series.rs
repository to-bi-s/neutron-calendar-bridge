//! Recurring meetings you organize.
//!
//! Proton's app is told what is meant ("this occurrence", "all occurrences"); a calendar app just sends its new version of
//! the whole series. So the change is read from the difference with Proton's series, and then carried out the way Proton's
//! app carries out that change: the main event changed → all occurrences; an occurrence changed → that one; an
//! occurrence excluded (EXDATE) → that one is cancelled.
//!
//! Refused, with nothing sent: other guests for one occurrence only, an excluded or changed occurrence brought back,
//! several occurrences changed in one save, the series and an occurrence changed at once. Unlike Proton's form, which
//! drops them, the excluded occurrences of a moved series stay excluded.
//!
//! Upstream: client/src/organizer-series.ts, a port of applications/calendar/…/eventActions/{getSaveRecurringEventActions,
//! getSaveEventActionsHelpers,getDeleteRecurringEventActions,getRecurringUpdateAllPossibilities,recurringHelper}.ts and
//! recurrence/{createSingleRecurrence,createSingleCancelledRecurrence,deleteSingleRecurrence}.ts.

use std::{collections::HashSet, sync::Arc};

use indexmap::IndexMap;
use serde_json::{Value as Json, json};

use super::{
    Client,
    invitations::{Acted, Done, Failure, Mode, Outcome, Prepared, ReadEvent, Reason, persistently, refuse},
    organizer::{Actions, Change, Emailing, Membership, STALE, SaveMeeting, Send, Shared, actions_for, dropped, email_of, emails_of, guests_diff, id_of, incomplete, not_told, stamp_of, with_answers_reset, with_end, with_sequence, with_stamp},
    write::delete_operation,
};
use crate::{
    crypto::PublicKey,
    email::{has_new_times, has_news_for_guests},
    ical::{Component, Property, Slot, Value},
    people::{is_active, participant_email},
    recurrence::{Occurrence, instant, occurrences_between, rule_of, same_rule},
    time::DAY,
};

const ONE_OCCURRENCE_GUESTS: &str = "Guests can only be changed for the whole series (like in Proton Calendar). Change the guests for all events, or change this occurrence in Proton Calendar.";
const FLOATING: &str = "This series has no time zone (floating time), so single occurrences cannot be changed or deleted from here. Change the whole series, or use Proton Calendar.";
const THIS_CHANGE: &str = "this change";
const THIS_OCCURRENCE: &str = "changing this occurrence";

/// A series at Proton: its main event, and its changed occurrences by the moment they stand for.
struct Series {
    main: ReadEvent,
    edits: IndexMap<i64, ReadEvent>,
    events: Vec<Json>,
}

impl Series {
    fn uid(&self) -> &str {
        self.main.event.uid()
    }

    fn key(&self, calendar_id: &str) -> String {
        format!("{calendar_id}/{}", self.uid())
    }

    /// A changed occurrence an interrupted save left without its guests.
    fn is_unfinished(&self, edit: &ReadEvent) -> bool {
        edit.event.many("attendee").is_empty() && !self.main.event.many("attendee").is_empty()
    }
}

/// What every change of a series needs.
struct Job {
    calendar_id: String,
    series: Series,
    membership: Membership,
    /// The address the series is organized from.
    own: Json,
    settings: Arc<Json>,
    at: i64,
}

fn unsupported(message: impl Into<String>) -> Failure {
    refuse(Reason::Unsupported, message)
}

fn start_of(event: &Component) -> Acted<&Property> {
    event.one("dtstart").ok_or_else(|| unsupported("The event has no start date"))
}

/// Which occurrence an event is, as a moment.
fn key_of(event: &Component) -> Acted<i64> {
    Ok(instant(event.one("recurrence-id").ok_or_else(|| unsupported("This is not a changed occurrence."))?)?)
}

fn is_occurrence(event: &Component) -> bool {
    event.one("recurrence-id").is_some()
}

fn is_cancelled(event: &Component) -> bool {
    event.text("status").is_some_and(|status| status.eq_ignore_ascii_case("CANCELLED"))
}

fn is_floating(event: &Component) -> bool {
    event.one("dtstart").is_some_and(|start| !start.is_all_day() && start.zone().is_none())
}

/// The moments excluded from a series.
fn excluded(event: &Component) -> Acted<HashSet<i64>> {
    Ok(event.many("exdate").iter().map(instant).collect::<Result<_, _>>()?)
}

/// `2026-10-12 10:00`
fn shown(time: &Property) -> String {
    match time.value {
        Value::Date(date) => format!("{}-{:02}-{:02}", date.year, date.month, date.day),
        Value::DateTime { at, .. } => format!("{}-{:02}-{:02} {:02}:{:02}", at.date.year, at.date.month, at.date.day, at.hours, at.minutes),
        _ => String::new(),
    }
}

fn shown_occurrence(event: &Component) -> String {
    event.one("recurrence-id").map(shown).unwrap_or_default()
}

/// A time of the series (wall clock), written like its start; without a zone in UTC, as Proton does.
fn like(time: &Property, wall: i64) -> Property {
    Property::at(wall, time.is_all_day(), Some(time.zone().unwrap_or("UTC")))
}

/// The occurrence a series has at this moment, whether it is excluded or not.
fn occurrence_at(main: &Component, at: i64) -> Acted<Option<Occurrence>> {
    let mut main = main.clone();
    let mut others = Vec::new();
    for time in main.many("exdate") {
        if instant(time)? != at {
            others.push(time.clone());
        }
    }
    main.set_many("exdate", others);
    // (a long one before may reach into it, so the start has to fit)
    Ok(occurrences_between(&main, at, at)?.into_iter().find(|occurrence| occurrence.start == at))
}

/// The series as it is on one occurrence.
fn as_occurrence(main: &Component, occurrence: &Occurrence) -> Acted<Component> {
    let start = start_of(main)?;
    let end = if start.is_all_day() { occurrence.local_end + DAY } else { occurrence.local_end };
    let mut event = main.without(&["rrule", "exdate", "recurrence-id"]);
    event.set("dtstart", like(start, occurrence.local_start)).set("dtend", like(main.one("dtend").unwrap_or(start), end));
    Ok(event)
}

/// A rule an app only spelled differently is no change.
fn with_stored_rule(mut event: Component, stored: &Component) -> Component {
    if let Some(rule) = stored.one("rrule").filter(|_| rule_of(&event).is_some() && same_rule(rule_of(stored), rule_of(&event), true)) {
        event.set("rrule", rule.clone());
    }
    event
}

/// A new time or rule: changed occurrences do not survive that.
fn is_breaking(new: &Component, old: &Component) -> Acted<bool> {
    Ok(has_new_times(new, old)? || !same_rule(rule_of(old), rule_of(new), true))
}

/// The times did not change, so the series keeps them as they are stored: the app may have written them in another zone,
/// which would then be copied into every changed occurrence.
fn with_stored_times(mut event: Component, stored: &Component) -> Component {
    event.properties.extend(stored.pick(&["dtstart", "dtend"]).properties);
    event.set_many("exdate", stored.many("exdate").to_vec());
    event
}

/// A moved series keeps the excluded occurrences the app moved along, in the series' zone; those that fit no occurrence
/// go.
fn with_fitting_exclusions(mut event: Component) -> Acted<Component> {
    if event.one("exdate").is_none() || is_floating(&event) {
        return Ok(event);
    }
    let start = start_of(&event)?.clone();
    let mut kept = IndexMap::new();
    for time in event.many("exdate") {
        if let Some(occurrence) = occurrence_at(&event, instant(time)?)? {
            let time = like(&start, occurrence.local_start);
            kept.insert(instant(&time)?, time);
        }
    }
    kept.sort_keys();
    event.set_many("exdate", kept.into_values().collect());
    Ok(event)
}

/// What a change of the series carries into its changed occurrences. `None`: the property goes.
type Merge = IndexMap<&'static str, Option<Slot>>;

const TEXTS: [&str; 3] = ["summary", "location", "description"];
const CONFERENCE: [&str; 2] = ["x-pm-conference-id", "x-pm-conference-url"];

fn same_organizer(a: &Property, b: &Property) -> bool {
    a.value == b.value && a.param("cn") == b.param("cn")
}

fn merge_of(new: &Component, old: &Component) -> Acted<Merge> {
    let mut merge = Merge::new();
    let slot = |event: &Component, name: &str| event.properties.get(name).cloned();
    if let (Some(new), Some(old)) = (new.one("organizer"), old.one("organizer")) && !same_organizer(new, old) {
        return Err(unsupported("The organizer of this series cannot change."));
    }
    let empty = || Slot::One(Property::new(Value::Text(String::new())));
    for name in TEXTS {
        if new.trimmed(name) != old.trimmed(name) {
            merge.insert(name, Some(slot(new, name).unwrap_or_else(empty)));
        }
    }
    if old.one("organizer").is_none() && let Some(organizer) = slot(new, "organizer") {
        merge.insert("organizer", Some(organizer));
    }
    let (added, removed, roles) = guests_diff(new, old);
    if !added.is_empty() || !removed.is_empty() || roles {
        merge.insert("attendee", slot(new, "attendee"));
    }
    if new.trimmed("color") != old.trimmed("color") {
        merge.insert("color", slot(new, "color"));
    }
    for name in ["dtstart", "dtend"] {
        if let (Some(a), Some(b)) = (new.one(name), old.one(name)) && a.zone() != b.zone() {
            merge.insert(name, slot(new, name));
        }
    }
    for name in CONFERENCE {
        if new.trimmed(name) != old.trimmed(name) {
            merge.insert(name, slot(new, name));
        }
    }
    Ok(merge)
}

fn merged(event: &Component, merge: &Merge) -> Component {
    let mut event = event.clone();
    for (name, slot) in merge {
        match slot {
            Some(slot) => drop(event.properties.insert((*name).into(), slot.clone())),
            None => drop(event.remove(&[name])),
        }
    }
    event
}

/// Whether a changed occurrence has to change for this.
fn is_changed_by(event: &Component, merge: &Merge) -> bool {
    let result = merged(event, merge);
    let differs = |name: &str| merge.contains_key(name) && result.trimmed(name) != event.trimmed(name);
    let (added, removed, roles) = guests_diff(event, &result);
    let organizer = merge.contains_key("organizer") && match (event.one("organizer"), result.one("organizer")) {
        (Some(a), Some(b)) => !same_organizer(a, b),
        (a, b) => a.is_some() != b.is_some(),
    };
    let zone = |name: &str| merge.contains_key(name) && event.one(name).is_some() && event.one(name).and_then(Property::zone) != result.one(name).and_then(Property::zone);
    TEXTS.into_iter().chain(CONFERENCE).chain(["color"]).any(differs) || merge.contains_key("attendee") && (!added.is_empty() || !removed.is_empty() || roles) || organizer || zone("dtstart") || zone("dtend")
}

/// A series' events: its main one, and the changed occurrences.
fn split(events: &[Component]) -> Acted<(&Component, Vec<&Component>)> {
    let (occurrences, mains): (Vec<_>, Vec<_>) = events.iter().partition(|event| is_occurrence(event));
    match mains.as_slice() {
        [main] => Ok((main, occurrences)),
        [] => Err(unsupported("The series has no main event (only changed occurrences).")),
        _ => Err(unsupported("A series can only have one main event.")),
    }
}

impl Client {
    async fn series(&self, calendar_id: &str, event_id: &str) -> Acted<Series> {
        let first = self.fetch_event(calendar_id, event_id).await?;
        let mut events = self.fetch_by_uid(calendar_id, first["UID"].as_str().unwrap_or("")).await?;
        if !events.iter().any(|event| event["ID"] == first["ID"]) {
            events.insert(0, first);
        }
        let mut main = None;
        let mut edits = IndexMap::new();
        for raw in &events {
            let read = self.read_raw(calendar_id, raw.clone()).await?;
            if is_occurrence(&read.event) {
                edits.insert(key_of(&read.event)?, read);
            } else if main.is_none() {
                main = Some(read);
            }
        }
        let main = main.ok_or_else(|| unsupported("Proton has only changed occurrences of this series, without the series itself; change it in Proton Calendar."))?;
        Ok(Series { main: Self::check_organized(main)?, edits, events })
    }

    async fn job(&self, calendar_id: &str, series: Series) -> Acted<Job> {
        let membership = self.membership(calendar_id).await?;
        let own = series.main.own.clone().filter(|_| series.main.participation.is_organizer).unwrap_or_else(|| membership.address.clone());
        if !series.main.event.many("attendee").is_empty() && !membership.owned {
            return Err(unsupported(super::organizer::SHARED_CALENDAR));
        }
        Ok(Job { calendar_id: calendar_id.into(), series, membership, own, settings: Arc::new(self.mail_settings().await?), at: self.control.now() })
    }

    /// What guests are told about, or other guests.
    fn matters_to_guests(&self, new: &Component, old: &Component) -> Acted<bool> {
        Ok(has_news_for_guests(new, old)? || self.guests_of(new)? != self.guests_of(old)?)
    }

    /// Proton's series is not the one the app's copy was made from.
    fn changed_since(&self, based_on: &[Component], series: &Series) -> Acted<bool> {
        let (main, stored) = (based_on.iter().find(|event| !is_occurrence(event)), &series.main.event);
        if let Some(main) = main
            && (!self.same_guests(main, stored)? || has_new_times(&with_end(main.clone()), stored)? || !same_rule(rule_of(main), rule_of(stored), true) || excluded(main)? != excluded(stored)?)
        {
            return Ok(true);
        }
        for occurrence in based_on.iter().filter(|event| is_occurrence(event)) {
            let Some(current) = series.edits.get(&key_of(occurrence)?) else { return Ok(true) };
            if !self.same_guests(occurrence, &current.event)? || has_new_times(&with_end(occurrence.clone()), &current.event)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Everything for the emails of a change; new guests who cannot be invited refuse it.
    async fn emailing(&self, done: &mut Done, job: &Job, recipients: &[String], new_guests: &[String], event: &Component, doing: &str) -> Acted<Emailing> {
        if !is_active(&job.own) {
            return Err(unsupported(format!("Your address {} cannot send emails, so guests cannot be updated from it.", email_of(&job.own))));
        }
        let preferences = self.preferences_for(recipients, &job.settings).await?;
        let emailing = Emailing { own: job.own.clone(), preferences, settings: job.settings.clone(), at: job.at, style: self.email_style().await };
        self.refuse_new_guests(new_guests, &emailing, event, doing)?;
        let errors = emailing.errors(new_guests);
        if !errors.is_empty() {
            done.outcome.warnings.push(format!("Not emailed (Proton cannot send to them): {}", errors.join(", ")));
        }
        Ok(emailing)
    }

    async fn update(&self, job: &Job, raw: &Json, event: &Component, change: Change<'_>) -> Acted<Json> {
        self.update_for(&job.calendar_id, &job.membership.address, raw, event, change).await
    }

    /// The emails first, checked against the policy before anything changes, then one request with all operations.
    async fn send_then_sync(&self, done: &mut Done, job_calendar: &str, series: &Series, emails: Vec<Prepared>, operations: &[Json], doing: &str, deleting: bool) -> Acted<()> {
        let key = series.key(job_calendar);
        let stamp = stamp_of(&series.events);
        let (to_send, some_sent_before) = self.not_sent_yet(done, &key, emails, &stamp);
        if self.mode() == Mode::DryRun && to_send.is_empty() {
            return Err(refuse(Reason::DryRun, format!("Dry run: would {} without emailing anyone; nothing was changed.", if deleting { "delete it" } else { "save the change" })));
        }
        self.enforce_policy(&to_send, doing)?;
        let sent = self.send_all(done, &to_send).await?;
        let emailed = !sent.is_empty() || some_sent_before;
        let saved = match persistently(if emailed { 3 } else { 1 }, || self.update_in_proton(job_calendar, operations)).await {
            Ok(saved) => saved,
            Err(failure) => {
                if !sent.is_empty() {
                    self.remember_pending(&key, &sent, &stamp);
                }
                if !emailed {
                    return Err(failure);
                }
                let message = if deleting {
                    format!("Your guests were told it is cancelled, but Proton did not delete it ({failure}). Delete it again in a few minutes (no second email), or delete it in Proton Calendar.")
                } else {
                    format!("Your guests were emailed, but Proton did not save the change ({failure}). Save it again in a few minutes (no second email), or make the change in Proton Calendar.")
                };
                return Err(incomplete(done, message, series.main.id(), series.uid()));
            }
        };
        self.forget_pending(&key);
        for (operation, saved) in operations.iter().zip(saved) {
            if operation.get("DeletionReason").is_some() {
                done.outcome.deleted_event_ids.push(id_of(operation).into());
            } else if let Some(event) = saved {
                done.outcome.changed_event_ids.push(id_of(&event).into());
            }
        }
        Ok(())
    }

    /// All occurrences.
    async fn update_all(&self, done: &mut Done, job: &Job, wanted: &Component) -> Acted<()> {
        let (series, calendar_id) = (&job.series, job.calendar_id.as_str());
        let stored = &series.main.event;
        let built = self.built(wanted, Some((stored, series.main.participation.is_organizer)), &job.own, job.at, false).await?;
        let mut event = with_stored_rule(built, stored);
        let breaking = is_breaking(&event, stored)?;
        event = if breaking { with_fitting_exclusions(event)? } else { with_stored_times(event, stored) };
        event = with_sequence(with_stamp(event, stored, job.at)?, stored)?;
        let actions = Actions { whole_series: true, ..actions_for(&event, Some(stored))? };
        event = with_answers_reset(event, stored, actions.send);
        actions.refuse_same_people(&event)?;

        let merge = if breaking { Merge::new() } else { merge_of(&event, stored)? };
        let (mut emails, mut edit_operations, mut added) = (Vec::new(), Vec::new(), Vec::new());
        let mut emailing = None;
        if actions.send != Send::Nothing {
            let mut recipients = actions.recipients(&event);
            recipients.extend(series.edits.values().flat_map(|edit| emails_of(edit.event.many("attendee"))));
            let new_guests = actions.new_guests(&event);
            let about = self.emailing(done, job, &recipients, &new_guests, &event, THIS_CHANGE).await?;
            added = self.keys_for_new_guests(&new_guests, &about).await?;
            emails.extend(self.save_emails(&about, &actions, &event, Some(stored), &self.shared_of(calendar_id, &series.main.raw).await?).await?);
            emailing = Some(about);
        }
        for edit in series.edits.values() {
            if breaking {
                // Changed occurrences are cancelled for their guests, and go.
                if let Some(about) = emailing.as_ref().filter(|_| !edit.is_personal_edit()) {
                    emails.extend(self.cancel_email(about, &edit.event, edit.shared_id()).await?);
                }
                continue;
            }
            // The change is carried into them, with an email for each.
            if !is_changed_by(&edit.event, &merge) {
                continue;
            }
            let updated = merged(&edit.event, &merge);
            let mut change = Change { personal: Some(edit.is_personal_edit()), keep_comments: true, ..Default::default() };
            if let Some(about) = &emailing {
                change.removed = actions.removed_emails();
                if !edit.is_personal_edit() {
                    emails.extend(self.save_emails(about, &actions, &updated, Some(&edit.event), &self.shared_of(calendar_id, &edit.raw).await?).await?);
                    change.added = self.keys_for_new_guests(&actions.new_guests(&updated), about).await?;
                }
            }
            edit_operations.push(self.update(job, &edit.raw, &updated, change).await?);
        }
        let mut operations: Vec<Json> = if breaking { series.edits.values().map(|edit| delete_operation(edit.id())).collect() } else { Vec::new() };
        operations.push(self.update(job, &series.main.raw, &event, Change { removed: actions.removed_emails(), added, breaking, keep_comments: !breaking, ..Default::default() }).await?);
        operations.append(&mut edit_operations);
        self.send_then_sync(done, calendar_id, series, emails, &operations, THIS_CHANGE, false).await
    }

    /// One occurrence is deleted: cancelled for the guests, and excluded from the series.
    async fn cancel_occurrence(&self, done: &mut Done, job: &Job, time: &Property) -> Acted<()> {
        let (series, calendar_id) = (&job.series, job.calendar_id.as_str());
        let stored = &series.main.event;
        let at = instant(time)?;
        let occurrence = occurrence_at(stored, at)?.ok_or_else(|| unsupported(format!("{} is not an occurrence of this series.", shown(time))))?;
        let edit = series.edits.get(&at);
        let cancelled = match edit {
            Some(edit) => edit.event.clone(),
            None => {
                let mut event = as_occurrence(stored, &occurrence)?;
                let start = start_of(&event)?.clone();
                event.set("recurrence-id", start).set_text("status", "CANCELLED");
                event.set_sequence(stored.sequence().map_or(0, |sequence| sequence.max(0) + 1));
                event
            }
        };
        let guests = cancelled.many("attendee");
        let mut emails = Vec::new();
        let mut proton_guests = false;
        if !guests.is_empty() && is_active(&job.own) {
            let about = self.emailing(done, job, &emails_of(guests), &[], &cancelled, THIS_CHANGE).await?;
            let shared_id = edit.unwrap_or(&series.main).shared_id();
            emails.extend(self.cancel_email(&about, &cancelled, shared_id).await?);
            let at_proton = |guest: &Property| about.preferences.get(&participant_email(guest)).is_some_and(|preferences| preferences.is_internal || preferences.encryption_disabled);
            proton_guests = edit.is_none_or(ReadEvent::is_personal_edit) && guests.iter().any(at_proton);
        } else if !guests.is_empty() {
            done.outcome.warnings.push(not_told(Some(&job.own)));
        }
        let mut operations: Vec<Json> = edit.map(|edit| delete_operation(edit.id())).into_iter().collect();
        if !excluded(stored)?.contains(&at) {
            let mut event = stored.clone();
            let mut times = stored.many("exdate").to_vec();
            times.push(like(start_of(stored)?, occurrence.local_start));
            times.sort_by_key(|time| instant(time).unwrap_or(0));
            event.set_many("exdate", times);
            operations.push(self.update(job, &series.main.raw, &event, Change { cancelled_occurrence: proton_guests.then_some(&cancelled), keep_comments: true, ..Default::default() }).await?);
        }
        self.send_then_sync(done, calendar_id, series, emails, &operations, "cancelling this occurrence", false).await
    }

    /// The occurrence as the app wants it, and as the series has it. `None`: nothing guests would see.
    async fn wanted_occurrence(&self, job: &Job, wanted: &Component, occurrence: &Occurrence) -> Acted<(Component, Component, Actions)> {
        let stored = &job.series.main.event;
        let mut as_is = as_occurrence(stored, occurrence)?;
        as_is.set_sequence(stored.sequence().unwrap_or(0));
        let mut event = self.built(wanted, Some((&as_is, true)), &job.own, job.at, true).await?;
        if self.guests_of(&event)? != self.guests_of(&as_is)? {
            return Err(unsupported(ONE_OCCURRENCE_GUESTS));
        }
        event.set("recurrence-id", like(start_of(stored)?, occurrence.local_start)).remove(&["rrule", "exdate"]);
        event = with_sequence(with_stamp(event, &as_is, job.at)?, &as_is)?;
        let actions = actions_for(&event, Some(&as_is))?;
        event = with_answers_reset(event, &as_is, Send::Invitation);
        Ok((event, as_is, actions))
    }

    /// Proton wants a SEQUENCE on the series before one of its occurrences has one.
    async fn parent_sequence(&self, job: &Job) -> Acted<Vec<Json>> {
        let main = &job.series.main;
        if main.event.one("sequence").is_some() {
            return Ok(Vec::new());
        }
        let mut event = main.event.clone();
        event.set_sequence(0);
        Ok(vec![self.update(job, &main.raw, &event, Change { keep_comments: true, ..Default::default() }).await?])
    }

    /// One occurrence is changed for the first time: an event of its own, first without guests, then the emails, then the
    /// guests. False when guests would see no change.
    async fn create_edit(&self, done: &mut Done, job: &Job, wanted: &Component, occurrence: &Occurrence) -> Acted<bool> {
        let (series, calendar_id) = (&job.series, job.calendar_id.as_str());
        let (event, as_is, actions) = self.wanted_occurrence(job, wanted, occurrence).await?;
        if actions.send == Send::Nothing {
            return Ok(false);
        }
        let actions = Actions { send: Send::Invitation, ..actions };
        let about = self.emailing(done, job, &actions.recipients(&event), &[], &event, THIS_CHANGE).await?;
        let added = self.keys_for_new_guests(&actions.new_guests(&event), &about).await?;
        let planned = self.save_emails(&about, &actions, &event, Some(&as_is), &Shared::not_yet()).await?;
        if planned.is_empty() && self.mode() == Mode::DryRun {
            return Err(refuse(Reason::DryRun, "Dry run: would save the change without emailing anyone; nothing was changed."));
        }
        self.enforce_policy(&planned, THIS_OCCURRENCE)?;

        let parent = self.parent_sequence(job).await?;
        let made = self.create_in_proton(calendar_id, &job.membership.address, &event.without(&["attendee"])).await?;
        let stamp = stamp_of(&[series.events.as_slice(), std::slice::from_ref(&made)].concat());
        let about_series = (series.main.id().to_string(), series.uid().to_string());
        let invite = async {
            let emails = self.save_emails(&about, &actions, &event, Some(&as_is), &self.shared_of(calendar_id, &made).await?).await?;
            self.send_all(done, &emails).await
        };
        let sent = match invite.await {
            Ok(sent) => sent,
            Err(failure) => return Err(self.roll_back(calendar_id, id_of(&made), failure, "The changed occurrence", about_series).await),
        };
        let key = series.key(calendar_id);
        let write = async || {
            let change = Change { added: added.clone(), default_reminders: true, ..Default::default() };
            let operations = [parent.as_slice(), &[self.update(job, &made, &event, change).await?]].concat();
            self.update_in_proton(calendar_id, &operations).await
        };
        if let Err(failure) = persistently(3, write).await {
            self.remember_pending(&key, &sent, &stamp);
            let message = format!("Your guests were told about the change to {}, but Proton did not save it ({failure}). Save it again in a few minutes (no second email), or change it in Proton Calendar.", shown_occurrence(&event));
            return Err(incomplete(done, message, series.main.id(), series.uid()));
        }
        self.forget_pending(&key);
        done.outcome.changed_event_ids.push(id_of(&made).into());
        Ok(true)
    }

    /// Finishes a changed occurrence an interrupted save left without guests: worked out as when it was first made, so
    /// that answers are kept and the same change is recognized (no second email), then the guests are saved.
    async fn finish_edit(&self, done: &mut Done, job: &Job, wanted: &Component, edit: &ReadEvent) -> Acted<()> {
        let stored = &job.series.main.event;
        let occurrence = occurrence_at(stored, key_of(&edit.event)?)?.ok_or_else(|| unsupported(format!("{} is no longer an occurrence of this series; change it in Proton Calendar.", shown_occurrence(&edit.event))))?;
        let mut wanted = wanted.clone();
        if self.guests_of(&wanted)?.is_empty() {
            wanted.set_many("attendee", stored.many("attendee").to_vec());
        }
        let (event, as_is, actions) = self.wanted_occurrence(job, &wanted, &occurrence).await?;
        let actions = Actions { send: Send::Invitation, ..actions };
        let about = self.emailing(done, job, &actions.recipients(&event), &[], &event, THIS_CHANGE).await?;
        let added = self.keys_for_new_guests(&actions.new_guests(&event), &about).await?;
        let emails = self.save_emails(&about, &actions, &event, Some(&as_is), &self.shared_of(&job.calendar_id, &edit.raw).await?).await?;
        self.save_edit(done, job, edit, &event, emails, Change { added, ..Default::default() }).await
    }

    async fn save_edit(&self, done: &mut Done, job: &Job, edit: &ReadEvent, event: &Component, emails: Vec<Prepared>, change: Change<'_>) -> Acted<()> {
        let mut operations = self.parent_sequence(job).await?;
        operations.push(self.update(job, &edit.raw, event, change).await?);
        self.send_then_sync(done, &job.calendar_id, &job.series, emails, &operations, THIS_OCCURRENCE, false).await
    }

    /// One occurrence that has been changed before is changed again.
    async fn update_edit(&self, done: &mut Done, job: &Job, wanted: &Component, edit: &ReadEvent) -> Acted<()> {
        if job.series.is_unfinished(edit) {
            return self.finish_edit(done, job, wanted, edit).await;
        }
        let mut old = edit.event.clone();
        old.set_sequence(job.series.main.event.sequence().unwrap_or(0).max(old.sequence().unwrap_or(0)).max(0));
        let mut event = self.built(wanted, Some((&edit.event, true)), &job.own, job.at, true).await?;
        if self.guests_of(&event)? != self.guests_of(&edit.event)? {
            return Err(unsupported(ONE_OCCURRENCE_GUESTS));
        }
        event = with_sequence(with_stamp(event, &old, job.at)?, &old)?;
        let mut actions = actions_for(&event, Some(&old))?;
        event = with_answers_reset(event, &old, actions.send);
        if actions.send != Send::Nothing && edit.is_personal_edit() {
            actions.send = Send::Invitation;
        }
        let mut emails = Vec::new();
        let mut added: Vec<(String, PublicKey)> = Vec::new();
        if actions.send != Send::Nothing {
            let new_guests = emails_of(&actions.added);
            let about = self.emailing(done, job, &actions.recipients(&event), &new_guests, &event, THIS_OCCURRENCE).await?;
            added = self.keys_for_new_guests(&actions.new_guests(&event), &about).await?;
            emails = self.save_emails(&about, &actions, &event, Some(&edit.event), &self.shared_of(&job.calendar_id, &edit.raw).await?).await?;
        }
        let personal = (edit.is_personal_edit() && has_news_for_guests(&event, &old)?).then_some(false);
        let change = Change { added, removed: actions.removed_emails(), personal, keep_comments: !has_new_times(&event, &old)?, ..Default::default() };
        self.save_edit(done, job, edit, &event, emails, change).await
    }

    /// A new series: like a single meeting, then each changed occurrence.
    async fn create_series(&self, done: &mut Done, meeting: &SaveMeeting, main: &Component, occurrences: &[&Component]) -> Acted<()> {
        if !occurrences.is_empty() && rule_of(main).is_none() {
            return Err(unsupported("Changed occurrences need a repeating event."));
        }
        // Whatever would refuse an occurrence is checked before the series exists.
        let mut first = main.clone();
        let mut times = main.many("exdate").to_vec();
        for occurrence in occurrences {
            if occurrence_at(main, key_of(occurrence)?)?.is_none() {
                return Err(unsupported(format!("{} is not an occurrence of this series.", shown_occurrence(occurrence))));
            }
            if is_cancelled(occurrence) {
                times.extend(occurrence.one("recurrence-id").cloned());
            } else if self.guests_of(occurrence)? != self.guests_of(main)? {
                return Err(unsupported(ONE_OCCURRENCE_GUESTS));
            }
            if is_floating(main) {
                return Err(unsupported(FLOATING));
            }
        }
        first.set_many("exdate", times);
        let calendar_id = meeting.calendar_id.as_str();
        // (who cannot be invited is left out of every event one level up)
        self.save_single(done, &SaveMeeting { calendar_id: calendar_id.into(), ..Default::default() }, &first).await?;
        let id = done.outcome.event_id.clone().unwrap_or_default();
        for wanted in occurrences.iter().filter(|event| !is_cancelled(event)) {
            let mut more = Done::default();
            let change = async {
                let series = self.series(calendar_id, &id).await?;
                let job = self.job(calendar_id, series).await?;
                match occurrence_at(&job.series.main.event, key_of(wanted)?)? {
                    Some(occurrence) => self.create_edit(&mut more, &job, wanted, &occurrence).await,
                    None => Ok(false),
                }
            };
            match change.await {
                Ok(true) => {
                    done.outcome.emails.append(&mut more.outcome.emails);
                    done.outcome.changed_event_ids.append(&mut more.outcome.changed_event_ids);
                    done.outcome.warnings.append(&mut more.outcome.warnings);
                    done.deferred.append(&mut more.deferred);
                }
                Ok(false) => {}
                Err(failure) => {
                    let message = format!("The meeting was created and your guests invited, but the change to {} could not be saved ({failure}). Save the event again to finish.", shown_occurrence(wanted));
                    let uid = done.outcome.proton_uid.clone().unwrap_or_default();
                    return Err(incomplete(done, message, &id, &uid));
                }
            }
        }
        Ok(())
    }

    /// A change of the series is carried into its changed occurrences, so the app's versions of those are not used. One
    /// that is neither as Proton has it nor as it will be is a second change in the same save: refused, not lost.
    async fn refuse_second_change(&self, job: &Job, new: &Component, occurrences: &[&Component]) -> Acted<()> {
        let stored = &job.series.main.event;
        let merge = merge_of(new, stored)?;
        let known = excluded(stored)?;
        for wanted in occurrences {
            let refused = || unsupported(format!("This save changes the whole series and {} at the same time. Make one change at a time.", shown_occurrence(wanted)));
            let key = key_of(wanted)?;
            let edit = job.series.edits.get(&key);
            if is_cancelled(wanted) {
                if !known.contains(&key) && !edit.is_some_and(|edit| is_cancelled(&edit.event)) {
                    return Err(refused());
                }
                continue;
            }
            let as_is = match edit {
                Some(edit) => edit.event.clone(),
                None => as_occurrence(stored, &occurrence_at(stored, key)?.ok_or_else(refused)?)?,
            };
            let built = self.built(wanted, Some((&as_is, true)), &job.own, job.at, true).await?;
            if self.matters_to_guests(&built, &as_is)? && self.matters_to_guests(&built, &merged(&as_is, &merge))? {
                return Err(refused());
            }
        }
        Ok(())
    }

    /// Saves a meeting you organize, from a calendar app's version of it: a single event, or a series with its changed
    /// occurrences. Guests get Proton's emails for what changed.
    pub async fn save_meeting(&self, meeting: &SaveMeeting) -> crate::error::Result<Outcome> {
        let mut done = Done::default();
        let result = self.save(&mut done, meeting).await;
        self.concluded(&meeting.calendar_id, done, result)
    }

    async fn save(&self, done: &mut Done, meeting: &SaveMeeting) -> Acted<()> {
        let refusal = match self.save_once(done, meeting).await {
            Err(Failure::Refused(refusal)) if meeting.without_refused_guests && !refusal.refused_guests.is_empty() => refusal,
            result => return result,
        };
        let events = meeting.events.iter().map(|event| self.without_guests(event, &refusal.refused_guests)).collect::<Acted<Vec<_>>>()?;
        let nobody_left = events.iter().find(|event| !is_occurrence(event)).is_none_or(|main| main.many("attendee").is_empty());
        if nobody_left && events.iter().any(is_occurrence) {
            // Changed occurrences are saved as part of a meeting only; they would be lost.
            return Err(Failure::Refused(refusal));
        }
        *done = Done::default();
        self.save_once(done, &SaveMeeting { events, without_refused_guests: false, ..meeting.clone() }).await?;
        dropped(done, *refusal);
        Ok(())
    }

    async fn save_once(&self, done: &mut Done, meeting: &SaveMeeting) -> Acted<()> {
        let (wanted, occurrences) = split(&meeting.events)?;
        let calendar_id = meeting.calendar_id.as_str();
        let single = SaveMeeting { without_refused_guests: false, ..meeting.clone() };
        let Some(event_id) = &meeting.event_id else { return self.create_series(done, &single, wanted, &occurrences).await };
        let series = self.series(calendar_id, event_id).await?;
        if rule_of(&series.main.event).is_none() && series.edits.is_empty() {
            if !occurrences.is_empty() {
                return Err(unsupported("Make the event repeat first, then change single occurrences."));
            }
            // A single event, which may start to repeat.
            return self.save_single(done, &SaveMeeting { event_id: Some(series.main.id().into()), ..single }, wanted).await;
        }
        if !meeting.based_on.is_empty() && self.changed_since(&meeting.based_on, &series)? {
            return Err(refuse(Reason::Stale, STALE));
        }
        done.outcome.event_id = Some(series.main.id().into());
        done.outcome.proton_uid = Some(series.uid().into());
        let job = self.job(calendar_id, series).await?;
        let stored = &job.series.main.event;

        // The main event: did anything guests see change?
        let candidate = with_stored_rule(self.built(wanted, Some((stored, job.series.main.participation.is_organizer)), &job.own, job.at, false).await?, stored);
        let (before, after) = (excluded(stored)?, excluded(&candidate)?);
        if self.matters_to_guests(&candidate, stored)? {
            let breaking = is_breaking(&candidate, stored)?;
            if !breaking && before != after {
                return Err(unsupported("This save changes the whole series and deletes or restores occurrences at the same time. Make one change at a time."));
            }
            self.check_guests(&candidate, &job.membership, &job.settings)?;
            if !breaking {
                self.refuse_second_change(&job, &with_stored_times(candidate, stored), &occurrences).await?;
            }
            return self.update_all(done, &job, wanted).await;
        }
        if let Some(time) = stored.many("exdate").iter().find(|time| time.instant().is_some_and(|at| !after.contains(&at))) {
            return Err(unsupported(format!("A deleted occurrence ({}) cannot be brought back from here. Add it as a separate event, or change the series in Proton Calendar.", shown(time))));
        }

        // Then each occurrence.
        enum Task<'a> {
            Cancel(Property),
            Create(&'a Component, Occurrence),
            Update(&'a Component, &'a ReadEvent),
        }
        let served: HashSet<i64> = meeting.based_on.iter().filter(|event| is_occurrence(event)).map(key_of).collect::<Acted<_>>()?;
        let cancelling: HashSet<i64> = after.difference(&before).copied().collect();
        let mut tasks: Vec<Task> = candidate.many("exdate").iter().filter(|time| time.instant().is_some_and(|at| cancelling.contains(&at))).cloned().map(Task::Cancel).collect();
        let mut unfinished = None;
        let mut seen = HashSet::new();
        for wanted in &occurrences {
            let key = key_of(wanted)?;
            seen.insert(key);
            if cancelling.contains(&key) {
                continue;
            }
            let edit = job.series.edits.get(&key);
            if is_cancelled(wanted) {
                // Some apps cancel an occurrence with a copy that says so, instead of excluding it.
                if !before.contains(&key) && !edit.is_some_and(|edit| is_cancelled(&edit.event)) {
                    tasks.extend(wanted.one("recurrence-id").cloned().map(Task::Cancel));
                }
                continue;
            }
            if let Some(edit) = edit {
                if !meeting.based_on.is_empty() && !served.contains(&key) {
                    return Err(unsupported(format!("{} was changed in Proton Calendar, and your calendar app does not have that version. Nothing was sent. If it was changed just now, try again after the next sync; if it lies far in the past or future (outside the range the bridge syncs), change it in Proton Calendar.", shown_occurrence(wanted))));
                }
                let built = self.built(wanted, Some((&edit.event, true)), &job.own, job.at, true).await?;
                if self.matters_to_guests(&built, &edit.event)? {
                    tasks.push(Task::Update(wanted, edit));
                } else if job.series.is_unfinished(edit) && unfinished.is_none() {
                    unfinished = Some((*wanted, edit));
                }
                continue;
            }
            if before.contains(&key) {
                return Err(unsupported(format!("{} was deleted from this series; it cannot be changed.", shown_occurrence(wanted))));
            }
            let occurrence = occurrence_at(stored, key)?.ok_or_else(|| unsupported(format!("{} is not an occurrence of this series.", shown_occurrence(wanted))))?;
            let as_is = as_occurrence(stored, &occurrence)?;
            let built = self.built(wanted, Some((&as_is, true)), &job.own, job.at, true).await?;
            if self.matters_to_guests(&built, &as_is)? {
                tasks.push(Task::Create(wanted, occurrence));
            }
        }
        if let Some((_, edit)) = job.series.edits.iter().find(|(key, _)| !seen.contains(*key) && !cancelling.contains(*key) && served.contains(*key)) {
            return Err(unsupported(format!("The change to {} cannot be undone from here. Change that occurrence back, or delete it.", shown_occurrence(&edit.event))));
        }
        if tasks.is_empty() && let Some((wanted, edit)) = unfinished {
            // Finished only while its emails are remembered, so that none goes out again as a side effect of an alarm.
            if self.has_pending(&job.series.key(calendar_id), &stamp_of(&job.series.events)) {
                tasks.push(Task::Update(wanted, edit));
            } else {
                done.outcome.warnings.push(format!("The change to {} is not finished: its guests are not saved in Proton. Change that occurrence again to finish it (its guests are emailed the change), or check it in Proton Calendar.", shown_occurrence(&edit.event)));
            }
        }
        if tasks.len() > 1 {
            return Err(unsupported("This save changes several occurrences at once. Change one occurrence at a time."));
        }
        let Some(task) = tasks.pop() else { return Ok(()) }; // nothing guests would see (an alarm, say)
        if is_floating(stored) {
            return Err(unsupported(FLOATING));
        }
        match task {
            Task::Cancel(time) => self.cancel_occurrence(done, &job, &time).await,
            Task::Create(wanted, occurrence) => self.create_edit(done, &job, wanted, &occurrence).await.map(|_| ()),
            Task::Update(wanted, edit) => self.update_edit(done, &job, wanted, edit).await,
        }
    }

    /// Deletes a meeting you organize, a series with all its occurrences. The guests get a cancellation, unless `notify`
    /// is false.
    pub async fn cancel_meeting(&self, calendar_id: &str, event_id: &str, notify: bool) -> crate::error::Result<Outcome> {
        let mut done = Done::default();
        let result = async {
            let event = self.fetch_event(calendar_id, event_id).await?;
            let filled = |value: &Json| !value.is_null() && value != &json!("") && value != &json!(0);
            let is_series = filled(&event["RRule"]) || filled(&event["RecurrenceID"]) || self.fetch_by_uid(calendar_id, event["UID"].as_str().unwrap_or("")).await?.len() > 1;
            if is_series { self.cancel_series(&mut done, calendar_id, event_id, notify).await } else { self.cancel_single(&mut done, calendar_id, event_id, notify).await }
        }.await;
        self.concluded(calendar_id, done, result)
    }

    async fn cancel_series(&self, done: &mut Done, calendar_id: &str, event_id: &str, notify: bool) -> Acted<()> {
        let series = self.series(calendar_id, event_id).await?;
        done.outcome.event_id = Some(series.main.id().into());
        done.outcome.proton_uid = Some(series.uid().into());
        let to_cancel: Vec<&ReadEvent> = std::iter::once(&series.main).chain(series.edits.values().filter(|edit| !edit.is_personal_edit())).filter(|event| !event.event.many("attendee").is_empty()).collect();
        let mut emails = Vec::new();
        if notify && !to_cancel.is_empty() {
            if let Some(own) = series.main.own.clone().filter(is_active) {
                let settings = self.mail_settings().await?;
                let guests: Vec<String> = to_cancel.iter().flat_map(|event| emails_of(event.event.many("attendee"))).collect();
                let about = Emailing { own, preferences: self.preferences_for(&guests, &settings).await?, settings: Arc::new(settings), at: self.control.now(), style: self.email_style().await };
                let errors = about.errors(&[]);
                if !errors.is_empty() {
                    done.outcome.warnings.push(format!("Not emailed (Proton cannot send to them): {}", errors.join(", ")));
                }
                for event in to_cancel {
                    emails.extend(self.cancel_email(&about, &event.event, event.shared_id()).await?);
                }
            } else {
                done.outcome.warnings.push(not_told(series.main.own.as_ref()));
            }
        }
        let operations: Vec<Json> = series.events.iter().map(|event| delete_operation(id_of(event))).collect();
        self.send_then_sync(done, calendar_id, &series, emails, &operations, "cancelling this series", true).await
    }
}
