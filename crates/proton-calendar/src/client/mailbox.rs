//! Reading emails about meetings: which ones, their calendar file, and what an answer in one means. Only read: nothing is
//! marked, moved or sent here.
//!
//! Stricter than Proton Mail, where a person looks at the email: the sender has to be the guest's own mailbox, and emails
//! that fail DMARC or look like phishing are not used.
//!
//! Upstream: client/src/emailed-answers.ts, after applications/mail/…/extrasHeader/components/ExtraEvents.tsx and
//! helpers/{calendar/invite,calendar/inviteApi,attachment/attachmentLoader}.ts.

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use serde_json::{Value as Json, json};

use super::{Client, invitations::{Acted, Failure, Mode, ReadEvent, Reason, is_cancelled, refuse}};
use crate::{
    crypto::open_session_key,
    email::find_guest,
    error::Error,
    ical::{Component, Property, parse_calendar_file},
    people::{api_partstat, canonical_email, canonical_internal_email, guest_token, participant_email},
    recurrence::instant,
    time::iso_string,
    writing::supported_uid,
    zones,
};

pub(super) const INBOX: &str = "0";
pub(super) const TRASH: &str = "3";
pub(super) const SPAM: &str = "4";
pub(super) const STARRED: &str = "10";
/// All mail but spam and trash.
pub(super) const ALL_MAIL: &str = "15";
pub(super) const PAGE_SIZE: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FileMethod {
    Request,
    Cancel,
    Reply,
    /// Another time is proposed; it may say yes, maybe or no as well.
    Counter,
}

/// The event in an email's calendar file.
#[derive(Debug, Clone)]
pub(super) struct CalendarFile {
    pub method: FileMethod,
    pub event: Component,
}

pub(super) enum Found {
    File(CalendarFile),
    /// Another kind of file, and which.
    Other(String),
    /// Proton would refuse it.
    Refused(String),
}

/// Who an email is from, and so on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "suites", derive(serde::Deserialize), serde(default))]
#[serde(rename_all = "camelCase")]
pub struct EmailInfo {
    pub message_id: String,
    /// When it arrived (ISO).
    pub received_at: String,
    pub from: String,
    /// Your address it was sent to.
    pub to: String,
    pub subject: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "suites", derive(serde::Deserialize))]
#[serde(rename_all = "kebab-case")]
pub enum AnswerOutcome {
    Applied,
    DryRun,
    Skipped,
}

/// An answer that came by email: applied, only reported, or skipped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailedAnswer {
    #[serde(flatten)]
    pub email: EmailInfo,
    pub outcome: AnswerOutcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// ACCEPTED, TENTATIVE, DECLINED or NEEDS-ACTION.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_uid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_title: Option<String>,
    #[serde(rename = "calendarID", skip_serializing_if = "Option::is_none")]
    pub calendar_id: Option<String>,
    #[serde(rename = "eventID", skip_serializing_if = "Option::is_none")]
    pub event_id: Option<String>,
    /// The guest's note with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
}

impl EmailedAnswer {
    pub(super) fn new(email: EmailInfo, outcome: AnswerOutcome, reason: Option<String>) -> Self {
        EmailedAnswer { email, outcome, reason, answer: None, event_uid: None, event_title: None, calendar_id: None, event_id: None, comment: None }
    }
}

/// Whether an email about a meeting is dealt with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum State {
    /// What it says is at Proton, or no longer matters.
    Done,
    /// For Proton, or for you.
    Waiting,
    /// Stays for you to look at: the bridge cannot tell.
    Left,
}

#[derive(Debug, Clone)]
pub(super) struct Filing {
    pub state: State,
    pub why: String,
    pub title: String,
    /// The guest's note, when that is what keeps the email.
    pub note: Option<String>,
}

impl Filing {
    pub fn new(state: State, why: impl Into<String>, title: &str) -> Self {
        Filing { state, why: why.into(), title: title.into(), note: None }
    }
}

/// What an answer came to: for the list of answers (or why it is none of its business), and for the Inbox.
pub(super) struct Checked {
    pub answer: Result<EmailedAnswer, String>,
    pub filing: Filing,
}

/// One of your own calendars.
#[derive(Debug, Clone, Copy)]
pub(super) struct OwnCalendar {
    disabled: bool,
    needs_attention: bool,
}

pub(super) type Calendars = HashMap<String, OwnCalendar>;

fn text<'a>(value: &'a Json, field: &str) -> &'a str {
    value[field].as_str().unwrap_or("")
}

pub(super) fn arrived(message: &Json) -> i64 {
    message["Time"].as_i64().unwrap_or(0)
}

pub(super) fn labels(message: &Json) -> Vec<&str> {
    message["LabelIDs"].as_array().into_iter().flatten().filter_map(Json::as_str).collect()
}

/// By its name only, like Proton Mail.
fn is_calendar_file(attachment: &Json) -> bool {
    let name = text(attachment, "Name").to_lowercase();
    [".ics", ".ical", ".ifb", ".icalendar"].iter().any(|ending| name.ends_with(ending))
}

pub(super) fn may_have_calendar_file(message: &Json) -> bool {
    match message["AttachmentsMetadata"].as_array() {
        Some(list) => list.iter().any(is_calendar_file),
        None => message["NumAttachments"].as_i64().unwrap_or(0) > 0,
    }
}

pub(super) fn same_own_address(a: &str, b: &str) -> bool {
    !a.is_empty() && !b.is_empty() && canonical_internal_email(a) == canonical_internal_email(b)
}

/// Equal but for the case, or by what is known of the provider (dots and "+alias" only where they do not count).
fn same_mailbox(a: &str, b: &str) -> bool {
    let forms = |email: &str| [email.to_lowercase(), canonical_email(email)];
    !a.is_empty() && !b.is_empty() && forms(a).iter().any(|form| forms(b).contains(form))
}

pub(super) fn info(message: &Json) -> EmailInfo {
    let original = &message["ParsedHeaders"]["X-Original-To"];
    EmailInfo {
        message_id: text(message, "ID").into(),
        received_at: iso_string(arrived(message) * 1000),
        from: text(&message["Sender"], "Address").into(),
        to: original.get(0).unwrap_or(original).as_str().unwrap_or("").trim().into(),
        subject: text(message, "Subject").into(),
    }
}

/// Why an email is not looked at; an empty reason is not worth a word.
pub(super) fn skip_reason(message: &Json, spam_allowed: bool) -> Option<&'static str> {
    const RECEIVED: u64 = 1;
    const DMARC_FAILED: u64 = 1 << 26;
    const PHISHING: u64 = 1 << 30;
    const SUSPICIOUS: u64 = 1 << 33;
    let flags = message["Flags"].as_u64().unwrap_or(0);
    let sender = canonical_internal_email(text(&message["Sender"], "Address"));
    let subject = text(message, "Subject").to_lowercase();
    let bounced = sender.split('@').next() == Some("mailerdaemon") && ["delivery", "undelivered", "returned", "failure"].iter().any(|word| subject.contains(word));
    let labels = labels(message);
    if flags & RECEIVED == 0 || bounced || labels.contains(&TRASH) || labels.contains(&SPAM) && !spam_allowed {
        return Some("");
    }
    if flags & DMARC_FAILED != 0 {
        return Some("the sender could not be verified (DMARC failed)");
    }
    if flags & (PHISHING | SUSPICIOUS) != 0 {
        return Some("Proton marked the email as phishing or suspicious");
    }
    (text(message, "MIMEType").eq_ignore_ascii_case("multipart/mixed")).then_some("PGP/MIME-encrypted emails are not read")
}

/// A file's content stays out of reports and logs.
pub(super) fn without_content(message: &str) -> String {
    let mut out = String::new();
    for (index, piece) in message.split('"').enumerate() {
        out.push_str(&if index % 2 == 1 { "\"…\"".to_string() } else { piece.to_string() });
    }
    out.chars().take(160).collect()
}

/// No connection, Proton busy or down, or the session not accepted: not the email's fault.
pub(super) fn is_outage(failure: &Failure) -> bool {
    match failure {
        Failure::Error(Error::Api { status, .. }) => matches!(status, 0 | 401 | 403 | 429 | 500..),
        Failure::Error(error) => error.is_no_answer() || matches!(error, Error::RateLimited { .. } | Error::SessionExpired(_) | Error::AppVersion(_)),
        Failure::Refused(_) => false,
    }
}

/// Trouble with the download is worth another try; anything else about a file is final.
pub(super) fn is_transient(failure: &Failure) -> bool {
    is_outage(failure) || matches!(failure, Failure::Error(Error::Api { .. }))
}

pub(super) fn sequence_of(event: &Component) -> i64 {
    event.sequence().unwrap_or(0).max(0)
}

/// The event of a calendar file, with the checks Proton makes first. `what` names the file in reasons.
fn read_file(ics: &str, wanted: &[FileMethod], what: &str) -> Result<Found, String> {
    let (calendar, incomplete) = parse_calendar_file(ics).map_err(|error| error.0)?;
    let named = calendar.text("method").map(|method| method.trim().to_uppercase());
    let method = match named.as_deref() {
        Some("REQUEST") => Some(FileMethod::Request),
        Some("CANCEL") => Some(FileMethod::Cancel),
        Some("REPLY") => Some(FileMethod::Reply),
        Some("COUNTER") => Some(FileMethod::Counter),
        _ => None,
    };
    let Some(method) = method.filter(|method| wanted.contains(method)) else { return Ok(Found::Other(format!("METHOD:{}", named.filter(|name| !name.is_empty()).unwrap_or("NONE".into())))) };
    if incomplete {
        return Ok(Found::Refused("the calendar file has parts that cannot be read".into()));
    }
    if calendar.text("calscale").is_some_and(|scale| !scale.trim().eq_ignore_ascii_case("GREGORIAN")) {
        return Ok(Found::Refused(format!("the {what} uses a calendar other than the Gregorian one")));
    }
    let Some(mut event) = calendar.components.iter().find(|component| component.is_event()).cloned() else { return Ok(Found::Refused(format!("the {what} has no event"))) };
    if event.one("dtstart").is_none() {
        return Ok(Found::Refused(format!("the {what} has no start time")));
    }
    // (some providers put these outside of the event)
    for name in ["uid", "sequence"] {
        if event.one(name).is_none() && let Some(property) = calendar.one(name) {
            event.set(name, property.clone());
        }
    }
    Ok(Found::File(CalendarFile { method, event }))
}

/// A note with an answer, which Proton does not keep: the event's COMMENT, or Google's parameter. At most 500 characters.
pub(super) fn note_of(event: &Component, guest: Option<&Property>) -> Option<String> {
    let comments = event.many("comment").iter().filter_map(Property::text);
    let guests = guest.map(std::slice::from_ref).unwrap_or(event.many("attendee"));
    let google = guests.iter().filter_map(|guest| guest.param("x-response-comment"));
    let note = comments.chain(google).map(str::trim).filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n");
    if note.is_empty() {
        return None;
    }
    Some(if note.chars().count() > 500 { format!("{}…", note.chars().take(499).collect::<String>()) } else { note })
}

/// The guest's answer. Yahoo writes it into a property of its own.
fn answer_in(guest: &Property, event: &Component) -> &'static str {
    match (crate::people::partstat_of(guest), event.text("x-yahoo-user-status")) {
        ("NEEDS-ACTION", Some("BUSY")) => "ACCEPTED",
        ("NEEDS-ACTION", Some("TENTATIVE")) => "TENTATIVE",
        ("NEEDS-ACTION", Some("FREE")) => "DECLINED",
        (answer, _) => answer,
    }
}

/// When the answer was given (unix seconds): its DTSTAMP, else when the email arrived, and never later than that.
fn answered_at(event: &Component, arrived: i64) -> i64 {
    let yahoo = event.one("x-yahoo-yid").is_some() || event.one("x-yahoo-user-status").is_some();
    let stamp = event.one("dtstamp").filter(|_| !yahoo).and_then(|stamp| {
        let mut stamp = stamp.clone();
        if let Some(tzid) = stamp.param("tzid").map(str::to_string) {
            let supported = zones::supported_tzid(&tzid);
            if !zones::exists(&supported) {
                return None;
            }
            stamp = stamp.with("tzid", supported);
        }
        stamp.instant().map(|at| at.div_euclid(1000)).filter(|&at| at > 0)
    });
    let at = stamp.unwrap_or(arrived);
    if arrived > 0 { at.min(arrived) } else { at }
}

impl Client {
    /// Emails with attachments in a folder, from `begin` (unix seconds).
    pub(super) async fn list_messages(&self, label: &str, begin: i64, newest_first: bool, page: usize) -> Acted<Vec<Json>> {
        let query = [("Page", page.to_string()), ("PageSize", PAGE_SIZE.to_string()), ("LabelID", label.to_string()), ("Sort", "Time".into()), ("Desc", i64::from(newest_first).to_string()), ("Begin", begin.to_string()), ("Attachments", "1".into())];
        let mut data = self.api("GET", "mail/v4/messages", &query, None).await?;
        Ok(if let Json::Array(messages) = data["Messages"].take() { messages } else { Vec::new() })
    }

    pub(super) async fn message(&self, id: &str) -> Acted<Json> {
        Ok(self.api("GET", &format!("mail/v4/messages/{id}"), &[], None).await?["Message"].take())
    }

    /// The calendar files of an email, files marked as such first.
    pub(super) fn calendar_attachments(message: &Json) -> Vec<Json> {
        let mut files: Vec<Json> = message["Attachments"].as_array().into_iter().flatten().filter(|file| is_calendar_file(file)).cloned().collect();
        files.sort_by_key(|file| !text(file, "MIMEType").to_lowercase().starts_with("text/calendar"));
        files
    }

    pub(super) async fn calendar_file(&self, message: &Json, attachment: &Json, wanted: &[FileMethod], what: &str) -> Acted<Found> {
        let keys = self.account()?.keys.of_address(text(message, "AddressID"));
        if keys.is_empty() {
            return Err(refuse(Reason::Failed, "No keys for the address this email was sent to"));
        }
        let key = open_session_key(text(attachment, "KeyPackets"), &keys)?;
        let encrypted = self.download(&format!("mail/v4/attachments/{}", text(attachment, "ID"))).await?;
        Ok(read_file(&String::from_utf8_lossy(&key.decrypt(&encrypted)?), wanted, what)?)
    }

    /// Your own personal calendars, where Proton Mail looks for meetings.
    pub(super) async fn own_calendars(&self) -> Acted<Calendars> {
        const OWNS: i64 = 127;
        const DISABLED: i64 = 32 | 64;
        const NEEDS_ATTENTION: i64 = 2 | 4;
        let data = self.api("GET", "calendar/v1", &[("OrderBy", "1".into()), ("ReturnFlags", "1".into())], None).await?;
        Ok(data["Calendars"].as_array().into_iter().flatten().filter_map(|calendar| {
            let member = &calendar["Members"][0];
            let owned = match calendar["Owner"]["Email"].as_str().filter(|email| !email.is_empty()) {
                Some(owner) => member["Email"] == owner,
                None => member["Permissions"].as_i64().unwrap_or(0) & OWNS == OWNS,
            };
            let flags = member["Flags"].as_i64().or(calendar["Flags"].as_i64()).unwrap_or(0);
            (calendar["Type"] == 0 && owned).then(|| (text(calendar, "ID").to_string(), OwnCalendar { disabled: flags & DISABLED != 0, needs_attention: flags & NEEDS_ATTENTION != 0 }))
        }).collect())
    }

    /// Every event with this UID in the personal calendars you can see.
    pub(super) async fn events_by_uid(&self, uid: &str) -> Acted<Vec<Json>> {
        let mut events = Vec::new();
        for page in 0..20 {
            let query = [("UID", supported_uid(uid)), ("Page", page.to_string()), ("PageSize", "100".into()), ("CalendarType", "0".into())];
            let mut data = self.api("GET", "calendar/v1/events", &query, None).await?;
            let Json::Array(mut batch) = data["Events"].take() else { break };
            let full = batch.len() == 100;
            events.append(&mut batch);
            if !full {
                break;
            }
        }
        Ok(events)
    }

    /// Reads an event found by its UID, with every guest's answer.
    pub(super) async fn read_found(&self, event: &Json) -> Acted<ReadEvent> {
        let calendar_id = text(event, "CalendarID").to_string();
        let event = self.with_all_answers(&calendar_id, vec![event.clone()]).await?.remove(0);
        self.read_raw(&calendar_id, event).await
    }

    /// An answer in an email. With `apply`, one Proton does not have yet is written to the meeting; otherwise nothing is
    /// written, and it waits for Proton. `gone`: meetings known to have been deleted, by UID.
    pub(super) async fn check_reply(&self, calendars: &Calendars, arrived: i64, file: &CalendarFile, email: &EmailInfo, apply: bool, gone: &HashMap<String, i64>) -> Acted<Checked> {
        const COUNTED: [&str; 3] = ["ACCEPTED", "TENTATIVE", "DECLINED"];
        let event = &file.event;
        let (sender, own) = (email.from.as_str(), email.to.as_str());
        let skipped = |reason: &str| EmailedAnswer::new(email.clone(), AnswerOutcome::Skipped, Some(reason.into()));
        let ignored = |why: &str| Checked { answer: Err(why.into()), filing: Filing::new(State::Left, why, "") };
        let left = |answer: EmailedAnswer, title: &str, note: Option<&String>| {
            let why = answer.reason.clone().unwrap_or_default();
            Checked { answer: Ok(answer), filing: Filing { note: note.cloned(), ..Filing::new(State::Left, why, title) } }
        };

        // A meeting organized from the address the email came to.
        let organizer = event.one("organizer").map_or_else(|| own.to_string(), participant_email);
        let is_own = self.account()?.addresses.iter().any(|address| same_own_address(text(address, "Email"), own));
        if !same_own_address(&organizer, own) || !is_own {
            return Ok(ignored(&format!("not addressed to the organizer of a meeting of yours (organizer {}, sent to {own})", if organizer.is_empty() { "?" } else { &organizer })));
        }
        if apply && event.text("x-pm-proton-reply").is_some_and(|value| value.eq_ignore_ascii_case("true")) {
            return Ok(ignored("a Proton guest's answer (Proton records it directly)"));
        }
        let uid = event.uid();
        if uid.is_empty() {
            return Ok(left(skipped("the answer has no UID"), "", None));
        }
        // The sender's own answer.
        let guests = event.many("attendee");
        let Some(guest) = guests.iter().find(|guest| same_mailbox(&participant_email(guest), sender)) else {
            let reason = match find_guest(sender, guests) {
                Some(loose) => format!("the sender only loosely matches the address that answers ({}); open the reply in Proton Mail to apply it", participant_email(loose)),
                None => "it is not the sender's own answer".into(),
            };
            return Ok(left(EmailedAnswer { event_uid: Some(uid.into()), ..skipped(&reason) }, "", None));
        };
        let partstat = answer_in(guest, event);
        // What only this email holds keeps it in the Inbox, even once the answer is at Proton.
        let is_counter = file.method == FileMethod::Counter;
        let note = note_of(event, Some(guest)).filter(|_| !is_counter);
        let only_here = if is_counter { Some("it proposes another time, which Proton does not keep") } else { note.is_some().then_some("the guest added a note, which Proton does not keep") };
        let note = note.as_ref();
        if is_counter && !COUNTED.contains(&partstat) {
            return Ok(ignored("a counter-proposal without an answer (only COUNTER with yes/maybe/no counts)"));
        }
        if !COUNTED.contains(&partstat) && partstat != "NEEDS-ACTION" {
            return Ok(left(EmailedAnswer { event_uid: Some(uid.into()), ..skipped(&format!("the answer is \"{partstat}\", which Proton does not support")) }, "", note));
        }
        let done = |answer: Result<EmailedAnswer, String>, why: &str, title: &str| {
            let filing = match only_here {
                Some(only_here) => Filing { note: note.cloned(), ..Filing::new(State::Left, only_here, title) },
                None => Filing::new(State::Done, why, title),
            };
            Checked { answer, filing }
        };

        let all = self.events_by_uid(uid).await?;
        let is_main = |event: &&Json| event["RecurrenceID"].as_i64().unwrap_or(0) == 0;
        let Some(found) = all.iter().filter(|event| calendars.contains_key(text(event, "CalendarID"))).find(is_main) else {
            // Deleted meanwhile, or not yours. Dealt with only when it is known to have been deleted.
            const NONE: &str = "no meeting with this UID in your calendars (deleted, or not yours)";
            return Ok(if all.is_empty() && gone.contains_key(&supported_uid(uid)) {
                done(Err(NONE.into()), "the meeting was deleted from your calendar", "")
            } else {
                Checked { answer: Err(NONE.into()), filing: Filing { note: note.cloned(), ..Filing::new(State::Left, "the meeting is not in your calendars", "") } }
            });
        };
        let read = self.read_found(found).await?;
        let title = read.event.text("summary").unwrap_or("").to_string();
        let calendar_id = text(found, "CalendarID").to_string();
        let about = |answer: EmailedAnswer| EmailedAnswer { answer: Some(partstat), event_uid: Some(uid.into()), event_title: Some(title.clone()), calendar_id: Some(calendar_id.clone()), event_id: Some(read.id().into()), ..answer };
        let leave = |reason: &str| Ok(left(about(skipped(reason)), &title, note));
        let organizer = read.event.one("organizer").map(participant_email).unwrap_or_default();
        if !read.participation.is_organizer || !same_own_address(&organizer, own) {
            return leave("it is not for a meeting you organize from this address");
        }
        if event.one("recurrence-id").is_some() {
            return leave("answers to a single occurrence are not applied (Proton does not apply them either)");
        }
        let calendar = calendars.get(&calendar_id);
        if calendar.is_some_and(|calendar| calendar.disabled) {
            return leave("the meeting's calendar is disabled");
        }
        if calendar.is_some_and(|calendar| calendar.needs_attention) {
            return leave("the meeting's calendar needs attention in Proton (reset or reactivate its keys); open the reply in Proton Mail once that is done");
        }
        if is_cancelled(&read.raw) || read.event.text("status").is_some_and(|status| status.eq_ignore_ascii_case("CANCELLED")) {
            return Ok(done(Ok(about(skipped("the meeting is cancelled"))), "the meeting is cancelled", &title));
        }

        // The guest with the sender's token: Proton's way to say who somebody is.
        let event_uid = if read.event.uid().is_empty() { text(&read.raw, "UID") } else { read.event.uid() };
        let mut forms: HashSet<String> = HashSet::from([sender.to_lowercase(), canonical_email(sender)]);
        forms.extend(self.canonical_address(sender).await?);
        let tokens: HashSet<String> = forms.iter().map(|form| guest_token(form, event_uid)).collect();
        let stored: Vec<&Json> = read.raw["AttendeesInfo"]["Attendees"].as_array().into_iter().flatten().filter(|entry| tokens.contains(text(entry, "Token"))).collect();
        if stored.len() > 1 {
            return leave("the sender matches more than one guest of this meeting");
        }
        let invited = read.event.many("attendee");
        let is_theirs = |entry: &&Json| invited.iter().find(|guest| guest.param("x-pm-token") == Some(text(entry, "Token"))).is_some_and(|guest| same_mailbox(&participant_email(guest), sender));
        let Some(stored) = stored.first().copied().filter(is_theirs) else {
            return leave(&match find_guest(sender, invited) {
                Some(loose) => format!("the sender only loosely matches the guest {}; open the reply in Proton Mail to apply it", participant_email(loose)),
                None => "the sender is not a guest of this meeting".into(),
            });
        };
        let (answered, current) = (sequence_of(event), sequence_of(&read.event));
        if answered < current {
            const OLDER: &str = "the answer is for an older version of the meeting";
            return Ok(done(Ok(about(skipped(OLDER))), OLDER, &title));
        }
        if answered > current {
            return leave("the answer is for a newer version of the meeting than Proton has");
        }
        let at = answered_at(event, arrived);
        let stored_at = stored["UpdateTime"].as_i64().unwrap_or(0);
        if stored_at != 0 && at <= stored_at {
            const KNOWN: &str = "Proton already has this answer or a newer one (e.g. the reply was opened in Proton Mail)";
            // The email is the only record of what it says: dealt with when Proton has the same answer, or one recorded
            // after it arrived; not when its time merely looks older.
            return Ok(if stored["Status"] == api_partstat(partstat) || stored_at >= arrived {
                done(Err(KNOWN.into()), "Proton has this answer, or a newer one from this guest", &title)
            } else {
                Checked { answer: Err(KNOWN.into()), filing: Filing { note: note.cloned(), ..Filing::new(State::Left, "Proton has another answer from this guest with the same or a later time stamp; check this email", &title) } }
            });
        }
        let waiting = Filing::new(State::Waiting, "waiting for Proton to record the answer", &title);
        if !apply {
            return Ok(Checked { answer: Err("not applied (only checked)".into()), filing: waiting });
        }
        if self.mode() == Mode::DryRun {
            return Ok(Checked { answer: Ok(about(EmailedAnswer::new(email.clone(), AnswerOutcome::DryRun, Some("dry run: not applied".into())))), filing: waiting });
        }
        let path = format!("calendar/v1/{calendar_id}/events/{}/attendees/{}", read.id(), text(stored, "ID"));
        self.api("PUT", &path, &[], Some(&json!({ "Status": api_partstat(partstat), "UpdateTime": at }))).await?;
        self.forget(&calendar_id);
        Ok(done(Ok(about(EmailedAnswer::new(email.clone(), AnswerOutcome::Applied, None))), "the bridge applied this answer", &title))
    }
}

/// The moment of a date or time, in unix seconds.
pub(super) fn unix(property: &Property) -> Option<i64> {
    instant(property).ok().map(|at| at.div_euclid(1000))
}
