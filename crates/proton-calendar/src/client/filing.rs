//! Emails about meetings, moved out of the Inbox once they are dealt with: to the Bin, the Archive or a folder.
//!
//! Dealt with means that opening the email in Proton Mail would change nothing any more, and that you answered what had to
//! be answered. Nothing counts as dealt with only because its meeting cannot be found. Whatever is unclear stays.
//!
//! Upstream: client/src/calendar-emails.ts, after applications/mail/…/helpers/calendar/{inviteApi,invite}.ts.

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use super::{
    Client,
    invitations::{Acted, Failure, Mode, ReadEvent, is_cancelled},
    mailbox::{Calendars, CalendarFile, EmailInfo, FileMethod, Filing, Found, INBOX, PAGE_SIZE, STARRED, State, TRASH, arrived, info, is_outage, labels, may_have_calendar_file, same_own_address, sequence_of, skip_reason, unix, without_content},
};
use crate::{
    email::has_new_times,
    error::Error,
    ical::{Component, Property, Value},
    people::{ics_partstat, participant_email},
    recurrence::{is_occurrence, rule_of, same_rule},
    time::SECOND,
    writing::supported_uid,
    zones,
};

const ARCHIVE: &str = "6";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Destination {
    #[default]
    Trash,
    Archive,
    Folder,
}

/// A meeting deleted from your calendars, and when (unix seconds).
#[derive(Debug, Clone, Deserialize)]
pub struct GoneMeeting {
    pub uid: String,
    pub at: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EmailsToFile {
    pub move_to: Destination,
    /// A folder at the top level, made when it does not exist; "Calendar" when empty.
    pub folder_name: String,
    /// Meetings that changed since the last time: their emails are looked at now.
    pub changed_uids: Vec<String>,
    pub gone_meetings: Vec<GoneMeeting>,
    pub lookback_days: i64,
    pub max_pages: usize,
    /// At most this many opened …
    pub max_opened: usize,
    /// … and compared with your calendars; the rest next time.
    pub max_checks: usize,
    pub budget_ms: i64,
}

impl Default for EmailsToFile {
    fn default() -> Self {
        EmailsToFile { move_to: Destination::Trash, folder_name: String::new(), changed_uids: Vec::new(), gone_meetings: Vec::new(), lookback_days: 30, max_pages: 3, max_opened: 25, max_checks: 40, budget_ms: 20_000 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "suites", derive(serde::Deserialize))]
#[serde(rename_all = "lowercase")]
pub enum EmailKind {
    Invitation,
    Update,
    Cancellation,
    Answer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "suites", derive(serde::Deserialize))]
#[serde(rename_all = "kebab-case")]
pub enum FilingOutcome {
    Moved,
    DryRun,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "suites", derive(serde::Deserialize))]
#[serde(rename_all = "camelCase")]
pub struct FiledEmail {
    #[serde(flatten)]
    pub email: EmailInfo,
    pub kind: EmailKind,
    #[serde(skip_serializing_if = "String::is_empty")]
    #[cfg_attr(feature = "suites", serde(default))]
    pub event_title: String,
    /// Why it counts as dealt with.
    pub why: String,
    pub destination: String,
    pub outcome: FilingOutcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// An email that stays for you, and why (said once).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "suites", derive(serde::Deserialize))]
#[serde(rename_all = "camelCase")]
pub struct LeftEmail {
    pub message_id: String,
    pub from: String,
    pub subject: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<EmailKind>,
    #[serde(skip_serializing_if = "String::is_empty")]
    #[cfg_attr(feature = "suites", serde(default))]
    pub event_title: String,
    pub why: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "suites", derive(serde::Deserialize), serde(default))]
#[serde(rename_all = "camelCase")]
pub struct FiledEmails {
    pub filed: Vec<FiledEmail>,
    pub left: Vec<LeftEmail>,
    /// In the Inbox now: waiting for you or for Proton, or not looked at yet.
    pub waiting: usize,
    /// … left for you …
    pub left_count: usize,
    /// … and, in a dry run, what would be moved.
    pub would_move: usize,
    pub opened: usize,
    pub checked: usize,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder_created: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder_error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

struct Tracked {
    time: i64,
    email: EmailInfo,
    /// Absent: none of this feature's business, or not readable.
    file: Option<CalendarFile>,
    /// The meeting's, as Proton stores it.
    uid: String,
    filing: Option<Filing>,
    /// Unix seconds.
    next_check: i64,
    tries: usize,
    /// It could not be read: opened again then.
    reopen_at: Option<i64>,
    /// The deletion of its meeting that has been looked at.
    gone_checked: Option<i64>,
    reported: bool,
    listed: bool,
}

impl Tracked {
    fn kind(&self) -> Option<EmailKind> {
        let file = self.file.as_ref()?;
        Some(match file.method {
            FileMethod::Cancel => EmailKind::Cancellation,
            FileMethod::Request if sequence_of(&file.event) > 0 || file.event.one("recurrence-id").is_some() => EmailKind::Update,
            FileMethod::Request => EmailKind::Invitation,
            FileMethod::Reply | FileMethod::Counter => EmailKind::Answer,
        })
    }

    fn filed(&self, destination: &str, outcome: FilingOutcome, error: Option<String>) -> FiledEmail {
        let (title, why) = self.filing.as_ref().map_or(Default::default(), |filing| (filing.title.clone(), filing.why.clone()));
        FiledEmail { email: self.email.clone(), kind: self.kind().unwrap_or(EmailKind::Answer), event_title: title, why, destination: destination.into(), outcome, error }
    }
}

/// Kept while the app runs; after a restart the Inbox is simply looked at again.
#[derive(Default)]
pub(super) struct Memory {
    emails: HashMap<String, Tracked>,
    /// Name and label ID.
    folder: Option<(String, String)>,
    /// Name, when, and why it could not be found or made.
    folder_failure: Option<(String, i64, String)>,
    dry_run: bool,
}

const HOUR: i64 = 3600;
/// Emails that wait are looked at again after ever longer pauses, or as soon as their meeting changes.
const PAUSES: [i64; 6] = [60, 120, 300, 600, 1800, HOUR];
const FOLDER_RETRY: i64 = 1800;
/// As many as Proton Mail moves in one request.
const CHUNK: usize = 10;

struct Place {
    id: String,
    name: String,
    folder: bool,
}

fn title_of(read: &ReadEvent) -> String {
    read.event.text("summary").unwrap_or("").into()
}

fn gone_from_calendar(read: &ReadEvent) -> bool {
    read.event.text("status") == Some("CANCELLED") || is_cancelled(&read.raw)
}

/// A time of the email in a zone Proton knows; a floating one takes the start's.
fn supported(time: &Property, start: Option<&Property>) -> Option<Property> {
    if time.is_all_day() || matches!(time.value, Value::DateTime { utc: true, .. }) {
        return Some(time.clone());
    }
    let tzid = time.param("tzid").filter(|tzid| !tzid.is_empty()).or_else(|| start?.param("tzid"))?;
    let tzid = zones::supported_tzid(tzid);
    zones::exists(&tzid).then(|| time.clone().with("tzid", tzid))
}

fn with_supported_times(event: &Component) -> Option<Component> {
    let mut out = event.clone();
    for name in ["dtstart", "dtend", "recurrence-id"] {
        if let Some(time) = event.one(name) {
            out.set(name, supported(time, event.one("dtstart"))?);
        }
    }
    Some(out)
}

/// Whether other guests than `own` differ between two versions, in who they are, their role or their answer.
fn has_other_guests(new: &Component, stored: &Component, own: &str, answering: &str) -> bool {
    let (new, stored) = (new.many("attendee"), stored.many("attendee"));
    if new.len() != stored.len() {
        return true;
    }
    let others = |guests: &[Property], own: &str| guests.iter().filter(|guest| !participant_email(guest).eq_ignore_ascii_case(own)).cloned().collect::<Vec<_>>();
    let mut stored = others(stored, own);
    others(new, answering).iter().any(|guest| {
        let same = |known: &Property| known.value == guest.value && known.param("partstat") == guest.param("partstat") && known.param("role") == guest.param("role");
        match stored.iter().position(same) {
            Some(at) => {
                stored.swap_remove(at);
                false
            }
            None => true,
        }
    })
}

impl Client {
    /// Looks at the emails about meetings in your Inbox, and moves those that are dealt with. In a dry run they are only
    /// reported, and no folder is made.
    pub async fn file_calendar_emails(&self, wanted: &EmailsToFile) -> crate::error::Result<FiledEmails> {
        self.account()?;
        let memory = &mut *self.filed.lock().await;
        let mut result = FiledEmails::default();
        if let Err(failure) = self.file_emails(memory, wanted, &mut result).await {
            result.error = Some(failure.to_string());
        }
        Ok(result)
    }

    async fn file_emails(&self, memory: &mut Memory, wanted: &EmailsToFile, result: &mut FiledEmails) -> Acted<()> {
        let started = self.control.now();
        let now = started.div_euclid(1000);
        let dry_run = self.mode() == Mode::DryRun;
        if memory.dry_run != dry_run {
            memory.dry_run = dry_run;
            for tracked in memory.emails.values_mut() {
                tracked.next_check = now;
                tracked.listed = false;
            }
        }
        let changed: HashSet<String> = wanted.changed_uids.iter().map(|uid| supported_uid(uid)).collect();
        let gone: HashMap<String, i64> = wanted.gone_meetings.iter().map(|meeting| (supported_uid(&meeting.uid), meeting.at)).collect();
        let out_of_time = |count: usize| count > 0 && self.control.now() - started > wanted.budget_ms;
        if wanted.move_to == Destination::Folder {
            result.folder_error = memory.recent_failure(&folder_name(wanted), now);
        }

        // The Inbox, newest first.
        let mut listed: IndexMap<String, Json> = IndexMap::new();
        let mut complete = true;
        for page in 0..wanted.max_pages {
            let messages = self.list_messages(INBOX, now - wanted.lookback_days * 24 * HOUR, true, page).await?;
            let full = messages.len() >= PAGE_SIZE;
            listed.extend(messages.into_iter().map(|message| (message["ID"].as_str().unwrap_or("").to_string(), message)));
            if !full {
                break;
            }
            if page + 1 == wanted.max_pages {
                result.more = true;
                complete = false;
            }
        }
        // What is no longer there is forgotten, as far as the list goes.
        let oldest = listed.values().map(arrived).min().unwrap_or(i64::MAX);
        memory.emails.retain(|id, tracked| listed.contains_key(id) || !complete && tracked.time < oldest);

        let mut calendars: Option<Calendars> = None;
        let mut meetings: HashMap<String, Vec<Json>> = HashMap::new();
        let mut to_move: Vec<String> = Vec::new();
        let mut outage = None;
        for (id, message) in &listed {
            let labels = labels(message);
            if !labels.contains(&INBOX) || labels.contains(&STARRED) {
                memory.emails.remove(id); // starred: yours to deal with
                continue;
            }
            let known = memory.emails.get(id);
            if known.is_none_or(|tracked| tracked.reopen_at.is_some_and(|at| at <= now)) {
                let skip = if may_have_calendar_file(message) { skip_reason(message, false) } else { Some("") };
                if skip.is_none() && (result.opened >= wanted.max_opened || out_of_time(result.opened)) {
                    result.more = true;
                    continue;
                }
                let before = known.and_then(|tracked| Some((tracked.filing.as_ref()?.why.clone(), tracked.reported)));
                let mut fresh = match self.opened(message, skip, now, &mut result.opened).await {
                    Ok(fresh) => fresh,
                    Err(failure) => {
                        outage = Some(failure);
                        break;
                    }
                };
                if let (Some((why, reported)), Some(filing)) = (before, &fresh.filing) && filing.state == State::Left && filing.why == why {
                    fresh.reported = reported;
                }
                memory.emails.insert(id.clone(), fresh);
            }
            let Some(tracked) = memory.emails.get_mut(id) else { continue };

            let mut checked = false;
            if let Some(file) = &tracked.file {
                let gone_at = gone.get(&tracked.uid).copied();
                let due = tracked.next_check <= now || !tracked.uid.is_empty() && changed.contains(&tracked.uid) || gone_at.is_some() && tracked.gone_checked != gone_at;
                if due && (result.checked >= wanted.max_checks || out_of_time(result.checked)) {
                    result.more = true;
                } else if due {
                    let check = async {
                        if calendars.is_none() {
                            calendars = Some(self.own_calendars().await?);
                        }
                        let none = Calendars::new();
                        let calendars = calendars.as_ref().unwrap_or(&none);
                        if matches!(file.method, FileMethod::Reply | FileMethod::Counter) {
                            return Ok(self.check_reply(calendars, tracked.time, file, &tracked.email, false, &gone).await?.filing);
                        }
                        self.check_invitation_email(calendars, &mut meetings, file, &tracked.email, tracked.time, gone_at).await
                    };
                    let filing = match check.await {
                        Ok(filing) => {
                            result.checked += 1;
                            checked = true;
                            tracked.gone_checked = gone_at;
                            filing
                        }
                        Err(failure) if is_outage(&failure) => {
                            outage = Some(failure);
                            break;
                        }
                        Err(failure) => Filing::new(State::Left, format!("could not be checked ({}); tried again in an hour", without_content(&failure.to_string())), ""),
                    };
                    if filing.state == State::Left {
                        tracked.next_check = now + HOUR; // (things change: the meeting may be cancelled later)
                        if !tracked.filing.as_ref().is_some_and(|before| before.state == State::Left && before.why == filing.why) {
                            tracked.reported = false;
                        }
                    } else {
                        tracked.next_check = now + PAUSES[tracked.tries.min(PAUSES.len() - 1)];
                        tracked.tries += 1;
                    }
                    tracked.filing = Some(filing);
                }
            }
            let Some(filing) = &tracked.filing else {
                result.waiting += usize::from(tracked.file.is_some()); // not looked at yet
                continue;
            };
            match filing.state {
                State::Done if checked => to_move.push(id.clone()),
                State::Done if dry_run => result.would_move += 1,
                State::Done | State::Waiting => result.waiting += 1,
                State::Left => {
                    result.left_count += 1;
                    if !tracked.reported {
                        result.left.push(LeftEmail { message_id: tracked.email.message_id.clone(), from: tracked.email.from.clone(), subject: tracked.email.subject.clone(), kind: tracked.kind(), event_title: filing.title.clone(), why: filing.why.clone(), note: filing.note.clone() });
                        tracked.reported = true;
                    }
                }
            }
        }
        if let Some(failure) = outage {
            // Nothing is moved then; what was found dealt with is moved next time.
            for id in &to_move {
                if let Some(tracked) = memory.emails.get_mut(id) {
                    tracked.next_check = now;
                }
            }
            return Err(failure);
        }
        if to_move.is_empty() {
            return Ok(());
        }
        self.move_emails(memory, wanted, result, &to_move, now, dry_run).await
    }

    /// An email seen for the first time. An error is an outage.
    async fn opened(&self, listed: &Json, skip: Option<&str>, now: i64, opened: &mut usize) -> Acted<Tracked> {
        let mut tracked = Tracked { time: arrived(listed), email: info(listed), file: None, uid: String::new(), filing: None, next_check: now, tries: 0, reopen_at: None, gone_checked: None, reported: false, listed: false };
        if let Some(reason) = skip {
            tracked.filing = (!reason.is_empty()).then(|| Filing::new(State::Left, reason, ""));
            return Ok(tracked);
        }
        let read = async {
            let message = self.message(&tracked.email.message_id).await?;
            *opened += 1;
            let email = info(&message);
            for attachment in Self::calendar_attachments(&message) {
                match self.calendar_file(&message, &attachment, &[FileMethod::Reply, FileMethod::Counter, FileMethod::Request, FileMethod::Cancel], "calendar file").await? {
                    Found::File(file) => return Ok((email, Some(file), None)),
                    Found::Refused(reason) => return Ok((email, None, Some(reason))),
                    Found::Other(_) => {}
                }
            }
            Acted::Ok((email, None, None))
        };
        match read.await {
            Ok((email, file, refused)) => {
                tracked.email = email;
                tracked.uid = file.as_ref().map(|file| supported_uid(file.event.uid())).unwrap_or_default();
                tracked.file = file;
                tracked.filing = refused.map(|reason| Filing::new(State::Left, reason, ""));
            }
            Err(failure) if is_outage(&failure) => return Err(failure),
            Err(failure) => {
                tracked.filing = Some(Filing::new(State::Left, format!("the email could not be read ({}); tried again in an hour", without_content(&failure.to_string())), ""));
                tracked.reopen_at = Some(now + HOUR);
            }
        }
        Ok(tracked)
    }

    /// Of several copies of a meeting (in two of your calendars), the one for the address the email went to.
    async fn own_copy(&self, events: Vec<&Json>, email: &EmailInfo) -> Acted<Option<ReadEvent>> {
        let mut first = None;
        let only = events.len() == 1;
        for event in events {
            let read = self.read_found(event).await?;
            if only || read.own.as_ref().is_some_and(|own| same_own_address(own["Email"].as_str().unwrap_or(""), &email.to)) {
                return Ok(Some(read));
            }
            first = first.or(Some(read));
        }
        Ok(first)
    }

    /// An invitation, an update or a cancellation: would opening it in Proton Mail still change anything?
    async fn check_invitation_email(&self, calendars: &Calendars, meetings: &mut HashMap<String, Vec<Json>>, file: &CalendarFile, email: &EmailInfo, arrived: i64, gone_at: Option<i64>) -> Acted<Filing> {
        let say = |state: State, why: &str, title: &str| Ok(Filing::new(state, why, title));
        use State::{Done, Left, Waiting};
        if file.event.uid().is_empty() {
            return say(Left, "the calendar file has no UID", "");
        }
        let uid = supported_uid(file.event.uid());
        let organizer = file.event.one("organizer").map(participant_email).unwrap_or_default();
        if self.account()?.addresses.iter().any(|address| same_own_address(address["Email"].as_str().unwrap_or(""), &organizer)) {
            return say(Left, "it is about a meeting you organize", "");
        }
        let Some(event) = with_supported_times(&file.event) else { return say(Left, "it uses a time zone Proton does not know", "") };
        let occurrence = event.one("recurrence-id").and_then(unix);
        let sequence = sequence_of(&event);
        let stamp = file.event.one("dtstamp").and_then(|stamp| supported(stamp, file.event.one("dtstart"))).and_then(|stamp| unix(&stamp)).unwrap_or(arrived);
        if !meetings.contains_key(&uid) {
            meetings.insert(uid.clone(), self.events_by_uid(&uid).await?);
        }
        let all = &meetings[&uid];
        let own: Vec<&Json> = all.iter().filter(|event| calendars.contains_key(event["CalendarID"].as_str().unwrap_or(""))).collect();
        if own.is_empty() && !all.is_empty() {
            return say(Left, "the meeting is in a calendar that is not yours", "");
        }
        let at = |event: &Json| event["RecurrenceID"].as_i64().unwrap_or(0);
        let main = self.own_copy(own.iter().copied().filter(|event| at(event) == 0).collect(), email).await?;
        let edit = match occurrence {
            Some(occurrence) => self.own_copy(own.iter().copied().filter(|event| at(event) == occurrence && occurrence != 0).collect(), email).await?,
            None => None,
        };
        let stored_stamp = |read: &ReadEvent| read.event.one("dtstamp").and_then(unix);
        let outdated = |read: &ReadEvent| sequence < sequence_of(&read.event) || stored_stamp(read).is_some_and(|stored| stamp < stored);
        let still_occurs = |main: &ReadEvent| match occurrence {
            Some(at) if rule_of(&main.event).is_some() => is_occurrence(&main.event, at * SECOND).unwrap_or(false),
            _ => false,
        };
        const CANCELLED: &str = "the meeting is cancelled in your calendar";
        const NEWER: &str = "a newer version of the meeting is in your calendar";
        const OFFERED_AGAIN: &str = "a cancelled meeting is offered again: waiting for your answer";
        const ADD_UPDATE: &str = "waiting for Proton to add the update to your calendar";

        if file.method == FileMethod::Cancel {
            let is_edit = edit.is_some();
            let Some(target) = edit.or(main) else {
                if occurrence.is_none() && !own.is_empty() {
                    // Only single occurrences of it are in your calendar.
                    let mut copies = Vec::new();
                    for event in &own {
                        copies.push(self.read_found(event).await?);
                    }
                    let title = title_of(&copies[0]);
                    return if copies.iter().all(gone_from_calendar) { say(Done, CANCELLED, &title) } else { say(Waiting, "waiting for Proton to cancel it in your calendar", &title) };
                }
                return if gone_at.is_some() && all.is_empty() { say(Done, "the meeting was deleted from your calendar", "") } else { say(Left, "the meeting is not in your calendars (nothing to cancel)", "") };
            };
            let title = title_of(&target);
            if occurrence.is_some() && !is_edit {
                return if gone_from_calendar(&target) {
                    say(Done, CANCELLED, &title)
                } else if !still_occurs(&target) {
                    say(Done, "the occurrence is no longer in your calendar", &title)
                } else {
                    say(Waiting, "waiting for Proton to cancel the occurrence in your calendar", &title)
                };
            }
            return if outdated(&target) {
                say(Done, NEWER, &title)
            } else if gone_from_calendar(&target) {
                say(Done, CANCELLED, &title)
            } else {
                say(Waiting, "waiting for Proton to cancel it in your calendar", &title)
            };
        }

        // An invitation or an update.
        if occurrence.is_some() && edit.is_none() && let Some(main) = &main {
            let title = title_of(main);
            return if gone_from_calendar(main) {
                if stored_stamp(main).is_some_and(|stored| stamp < stored) { say(Done, "the meeting was cancelled after this email", &title) } else { say(Waiting, OFFERED_AGAIN, &title) }
            } else if !still_occurs(main) {
                say(Done, "this occurrence is no longer part of the meeting", &title)
            } else {
                say(Waiting, "waiting for Proton to add the change to your calendar", &title)
            };
        }
        let Some(target) = (if occurrence.is_none() { main } else { edit }) else {
            return if gone_at.is_some_and(|at| arrived <= at) && all.is_empty() { say(Done, "you removed the meeting from your calendar", "") } else { say(Waiting, "not in your calendars (yet)", "") };
        };
        let title = title_of(&target);
        if outdated(&target) {
            return say(Done, NEWER, &title);
        }
        if gone_from_calendar(&target) {
            return say(Waiting, OFFERED_AGAIN, &title);
        }
        let yourself = target.participation.self_attendee_index.filter(|_| target.participation.is_attendee).and_then(|index| target.event.many("attendee").get(index));
        let Some(yourself) = yourself else { return say(Left, "you are not on its guest list (e.g. invited through a group address)", &title) };
        if sequence > sequence_of(&target.event) {
            return say(Waiting, ADD_UPDATE, &title);
        }
        if stored_stamp(&target).is_some_and(|stored| stamp > stored) {
            // Newer: Proton Mail applies it when it changes something.
            let own = participant_email(yourself);
            let answering = event.many("attendee").iter().map(participant_email).find(|email| same_own_address(email, &own)).unwrap_or_else(|| own.clone());
            let differs = |name: &str| event.text(name) != target.event.text(name);
            // (what cannot be compared counts as changed)
            let changed = has_new_times(&event, &target.event).unwrap_or(true) || differs("summary") || differs("description") || differs("location") || !same_rule(rule_of(&event), rule_of(&target.event), false) || has_other_guests(&event, &target.event, &own, &answering);
            if changed {
                return say(Waiting, ADD_UPDATE, &title);
            }
        }
        let slot = yourself.param("x-pm-token").and_then(|token| target.raw["AttendeesInfo"]["Attendees"].as_array()?.iter().find(|entry| entry["Token"] == token));
        let answer = match slot {
            Some(slot) => ics_partstat(slot["Status"].as_i64().unwrap_or(0)),
            None => yourself.param("partstat").unwrap_or(""),
        };
        match answer {
            "ACCEPTED" => say(Done, "you answered (yes)", &title),
            "TENTATIVE" => say(Done, "you answered (maybe)", &title),
            "DECLINED" => say(Done, "you answered (no)", &title),
            _ => say(Waiting, "waiting for your answer", &title),
        }
    }

    /// Where to move them. `None`: the folder cannot be had.
    async fn place(&self, memory: &mut Memory, wanted: &EmailsToFile, result: &mut FiledEmails, now: i64, dry_run: bool) -> Acted<Option<Place>> {
        const FOLDERS: i64 = 3;
        let place = |id: &str, name: &str, folder: bool| Ok(Some(Place { id: id.into(), name: name.into(), folder }));
        match wanted.move_to {
            Destination::Trash => return place(TRASH, "Trash", false),
            Destination::Archive => return place(ARCHIVE, "Archive", false),
            Destination::Folder => {}
        }
        let name = folder_name(wanted);
        if let Some((_, id)) = memory.folder.as_ref().filter(|(known, _)| *known == name) {
            return place(id, &name, true);
        }
        if let Some(error) = memory.recent_failure(&name, now) {
            result.folder_error = Some(error);
            return Ok(None);
        }
        let mut created = false;
        let find = async {
            let data = self.api("GET", "core/v4/labels", &[("Type", FOLDERS.to_string())], None).await?;
            let top: Vec<(&str, &str)> = data["Labels"].as_array().into_iter().flatten().filter(|label| label["ParentID"].as_str().is_none_or(str::is_empty)).filter_map(|label| Some((label["Name"].as_str()?, label["ID"].as_str()?))).collect();
            let known = top.iter().find(|(known, _)| *known == name).or_else(|| top.iter().find(|(known, _)| known.to_lowercase() == name.to_lowercase()));
            if let Some((_, id)) = known {
                return Ok(id.to_string());
            }
            if dry_run {
                return Ok(String::new());
            }
            let body = json!({ "Name": name, "Color": "#8080FF", "Type": FOLDERS, "Notify": 0 });
            let made = self.api("POST", "core/v4/labels", &[], Some(&body)).await?;
            created = true;
            made["Label"]["ID"].as_str().map(str::to_string).ok_or_else(|| Failure::Error(Error::Other("Proton did not return the new folder".into())))
        };
        match find.await {
            Ok(id) => {
                if !id.is_empty() {
                    memory.folder = Some((name.clone(), id.clone()));
                }
                result.folder_created = created.then(|| name.clone());
                place(&id, &name, true)
            }
            Err(failure) if is_outage(&failure) => Err(failure),
            Err(failure) => {
                let error = format!("the folder \"{name}\" could not be found or created: {failure}");
                memory.folder_failure = Some((name, now, error.clone()));
                result.folder_error = Some(error);
                Ok(None)
            }
        }
    }

    async fn move_emails(&self, memory: &mut Memory, wanted: &EmailsToFile, result: &mut FiledEmails, ids: &[String], now: i64, dry_run: bool) -> Acted<()> {
        let Some(place) = self.place(memory, wanted, result, now, dry_run).await? else {
            result.waiting += ids.len();
            return Ok(());
        };
        if dry_run {
            result.would_move += ids.len();
            for tracked in ids.iter().filter_map(|id| memory.emails.get_mut(id).filter(|tracked| !tracked.listed).map(|tracked| { tracked.listed = true; &*tracked }).map(|tracked| tracked.filed(&place.name, FilingOutcome::DryRun, None))).collect::<Vec<_>>() {
                result.filed.push(tracked);
            }
            return Ok(());
        }
        for chunk in ids.chunks(CHUNK) {
            // Right before moving: still in the Inbox, and not starred meanwhile.
            let mut there = Vec::new();
            for id in chunk {
                let stays = match self.message(id).await {
                    Ok(message) => labels(&message).contains(&INBOX) && !labels(&message).contains(&STARRED),
                    Err(failure) if is_outage(&failure) => return Err(failure),
                    Err(_) => false,
                };
                if stays {
                    there.push(id);
                } else {
                    memory.emails.remove(id);
                }
            }
            if there.is_empty() {
                continue;
            }
            let answer = match self.api("PUT", "mail/v4/messages/label", &[], Some(&json!({ "LabelID": place.id, "IDs": there }))).await {
                Ok(answer) => answer,
                Err(error) => {
                    const GONE: i64 = 2501;
                    if matches!(error, Error::Api { code: Some(GONE), .. }) {
                        memory.folder = None; // deleted meanwhile: found or made again next time
                    }
                    return Err(error.into());
                }
            };
            for id in there {
                let Some(tracked) = memory.emails.get(id) else { continue };
                let entry = answer["Responses"].as_array().into_iter().flatten().find(|entry| entry["ID"] == id.as_str()).map(|entry| &entry["Response"]);
                if entry.is_some_and(|response| response["Code"] == 1000) {
                    result.filed.push(tracked.filed(&place.name, FilingOutcome::Moved, None));
                    memory.emails.remove(id);
                    continue;
                }
                let error = match entry {
                    Some(response) => response["Error"].as_str().map_or_else(|| format!("Proton answered {}", response["Code"]), str::to_string),
                    None => "Proton did not confirm the move".into(),
                };
                result.filed.push(tracked.filed(&place.name, FilingOutcome::Failed, Some(error)));
                if place.folder {
                    memory.folder = None; // perhaps deleted or renamed meanwhile
                }
            }
        }
        Ok(())
    }
}

impl Memory {
    #[cfg(feature = "suites")]
    pub fn due(&mut self, ids: &[String]) {
        for id in ids {
            if let Some(tracked) = self.emails.get_mut(id) {
                tracked.next_check = 0;
            }
        }
    }

    fn recent_failure(&self, name: &str, now: i64) -> Option<String> {
        self.folder_failure.as_ref().filter(|(known, at, _)| known == name && now - at < FOLDER_RETRY).map(|(_, _, error)| error.clone())
    }
}

fn folder_name(wanted: &EmailsToFile) -> String {
    let name = wanted.folder_name.trim();
    if name.is_empty() { "Calendar".into() } else { name.into() }
}
