//! Invitations you received: answered, and declined by deleting them, in the order and with the emails of Proton
//! Calendar's web app. What all actions with emails share is here as well: the policy, the records, the refusals.
//!
//! Every email goes through a policy first (test, dry run, live), before anything changes at Proton, so that a refused
//! action leaves everything as it was.
//!
//! Upstream: client/src/invitations.ts, a port of applications/calendar/…/eventActions/{getChangePartstatActions,
//! inviteActions,getSaveRecurringEventActions,getDelete*EventActions}.ts and packages/components/hooks/useSendIcs.ts.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use super::{Account, Client, calendars::segment, mail::{Mail, sealed}, recipients::{Delivery, SendPreferences}, write::delete_operation};
use crate::{
    email::{About, Method, body, invite_ics, subject, zones_of},
    error::Error,
    ical::{Component, Param, Property, Value, parse},
    language,
    people::{Participation, api_partstat, ics_partstat, is_active, participant_email, token_of, with_alias_of},
    recurrence::rule_of,
    time::iso_string,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Answer {
    Accepted,
    Tentative,
    Declined,
}

impl Answer {
    pub fn partstat(self) -> &'static str {
        match self {
            Answer::Accepted => "ACCEPTED",
            Answer::Tentative => "TENTATIVE",
            Answer::Declined => "DECLINED",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Emails only to the allowlist; an action that would email anybody else is refused as a whole.
    #[default]
    Test,
    /// Nothing is sent and nothing changes; what would have been sent is reported.
    DryRun,
    /// As from Proton's own apps.
    Live,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EmailPolicy {
    pub mode: Mode,
    pub allowlist: Vec<String>,
    /// `proton`: Proton Calendar's "Invitation language"; else a code from `language::languages`.
    pub language: String,
}

impl Default for EmailPolicy {
    /// Nothing is emailed until somebody says so.
    fn default() -> Self {
        EmailPolicy { mode: Mode::Test, allowlist: Vec::new(), language: "proton".into() }
    }
}

impl EmailPolicy {
    fn allows(&self, email: &str) -> bool {
        self.mode == Mode::Live || self.allowlist.iter().any(|entry| !entry.trim().is_empty() && entry.trim().to_lowercase() == email.trim().to_lowercase())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "suites", derive(serde::Deserialize))]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Answer,
    Invitation,
    Update,
    Cancellation,
}

impl Kind {
    fn purpose(self) -> &'static str {
        match self {
            Kind::Answer => "your answer",
            Kind::Invitation => "the invitation",
            Kind::Update => "the update",
            Kind::Cancellation => "the cancellation",
        }
    }

    /// At the start of a sentence.
    pub(super) fn named(self) -> &'static str {
        match self {
            Kind::Answer => "Your answer",
            Kind::Invitation => "The invitation",
            Kind::Update => "The update",
            Kind::Cancellation => "The cancellation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "suites", derive(serde::Deserialize))]
#[serde(rename_all = "kebab-case")]
pub enum Sending {
    Sent,
    Blocked,
    DryRun,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "suites", derive(serde::Deserialize))]
pub struct Recipient {
    pub email: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery: Option<Delivery>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "suites", derive(serde::Deserialize))]
pub struct Preview {
    pub body: String,
    pub ics: String,
}

/// An email about a meeting, and what became of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "suites", derive(serde::Deserialize))]
#[serde(rename_all = "camelCase")]
pub struct EmailRecord {
    pub at: String,
    pub method: Method,
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer: Option<Answer>,
    pub from: String,
    pub to: Vec<Recipient>,
    pub subject: String,
    pub event_title: String,
    pub event_uid: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recurrence_id: Option<String>,
    pub outcome: Sending,
    /// Its Message-ID, the same in the recipients' copies.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_id: Option<String>,
    /// It waits for Proton's slow-down to end, and is sent then.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deferred: Option<bool>,
    /// With `deferred`: when Proton takes requests again (unix ms).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Dry runs: what would have been sent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<Preview>,
}

/// Why nothing (or not everything) was done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "suites", derive(serde::Deserialize))]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// Test mode: somebody is not on the allowlist.
    Blocked,
    DryRun,
    /// Not possible from here.
    Unsupported,
    /// Emailed, but Proton did not take the change: the same action within a few minutes finishes it without a second
    /// email.
    Incomplete,
    /// The meeting changed at Proton since the caller's copy; nothing was sent.
    Stale,
    Failed,
    RateLimited,
    /// The organizer cancelled it: nothing to answer.
    Cancelled,
}

/// A new guest who cannot be invited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "suites", derive(serde::Deserialize))]
pub struct RefusedGuest {
    pub email: String,
    pub reason: String,
}

/// An event left at Proton without guests when a slow-down came: for the caller to remove once it is over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "suites", derive(serde::Deserialize))]
pub struct Leftover {
    #[serde(rename = "calendarID")]
    pub calendar_id: String,
    #[serde(rename = "eventID")]
    pub event_id: String,
}

#[derive(Debug, Clone)]
pub(super) struct Refusal {
    pub message: String,
    pub reason: Reason,
    pub emails: Vec<EmailRecord>,
    pub retry_at: Option<i64>,
    pub leftover: Option<Leftover>,
    /// The event as far as it got: (ID, UID).
    pub event: Option<(String, String)>,
    pub refused_guests: Vec<RefusedGuest>,
    pub unreachable: bool,
}

#[derive(Debug, Clone)]
pub(super) enum Failure {
    Refused(Box<Refusal>),
    Error(Error),
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Failure::Error(error)
    }
}
impl From<crate::crypto::CryptoError> for Failure {
    fn from(error: crate::crypto::CryptoError) -> Self {
        Failure::Error(error.into())
    }
}
/// What the calendar code says about an event it cannot work with.
impl From<String> for Failure {
    fn from(message: String) -> Self {
        Failure::Error(Error::Other(message))
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Refused(refusal) => f.write_str(&refusal.message),
            Failure::Error(error) => error.fmt(f),
        }
    }
}

pub(super) type Acted<T> = Result<T, Failure>;

pub(super) fn refuse(reason: Reason, message: impl Into<String>) -> Failure {
    Failure::Refused(Box::new(Refusal { message: message.into(), reason, emails: Vec::new(), retry_at: None, leftover: None, event: None, refused_guests: Vec::new(), unreachable: false }))
}

impl Failure {
    pub fn with(mut self, change: impl FnOnce(&mut Refusal)) -> Self {
        if let Failure::Refused(refusal) = &mut self {
            change(refusal);
        }
        self
    }

    pub fn reason(&self) -> Option<Reason> {
        match self {
            Failure::Refused(refusal) => Some(refusal.reason),
            Failure::Error(_) => None,
        }
    }

    /// Proton asked to slow down: when it takes requests again.
    pub fn retry_at(&self) -> Option<i64> {
        match self {
            Failure::Error(Error::RateLimited { retry_at, .. }) => Some(*retry_at),
            Failure::Refused(refusal) if refusal.reason == Reason::RateLimited => refusal.retry_at,
            _ => None,
        }
    }

    /// An email was refused, so it certainly did not go out. Anything else (no answer, a server error) may have.
    pub fn is_refused(&self) -> bool {
        matches!(self, Failure::Refused(_) | Failure::Error(Error::RateLimited { .. } | Error::AppVersion(_) | Error::Api { status: 400..500, code: Some(_), .. }))
    }
}

pub(super) fn slowed_down(message: &str, failure: &Failure) -> Failure {
    refuse(Reason::RateLimited, message).with(|refusal| refusal.retry_at = failure.retry_at())
}

/// What an action did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<Reason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leftover: Option<Leftover>,
    pub emails: Vec<EmailRecord>,
    pub changed_event_ids: Vec<String>,
    pub deleted_event_ids: Vec<String>,
    /// What went wrong after Proton was changed already; the action itself stands.
    pub warnings: Vec<String>,
    /// Meetings you organize: the event at Proton, and its UID there (a new one gets a UID of Proton's).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proton_uid: Option<String>,
    /// New guests left out because they could not be invited.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dropped_guests: Vec<RefusedGuest>,
    /// It failed because Proton gave no answer (or a server error), and nobody was emailed: worth trying again later.
    #[serde(skip)]
    pub unreachable: bool,
}

/// What an action has done so far.
#[derive(Default)]
pub(super) struct Done {
    pub outcome: Outcome,
    /// Emails that wait for a slow-down to end; they count only when the action succeeds.
    pub deferred: Vec<Deferred>,
}

/// Remembered across actions, while the app runs.
#[derive(Default)]
pub(super) struct Mails {
    /// Answers sent lately, by event: trying the same one again does not email the organizer again.
    answers: HashMap<String, (Answer, i64)>,
    /// Emails sent for a change Proton did not take, by event: see organizer.rs.
    pub pending: HashMap<String, Pending>,
    pub deferred: Vec<Deferred>,
}

pub(super) struct Pending {
    pub fingerprints: Vec<String>,
    pub at: i64,
    pub stamp: String,
}

#[derive(Clone)]
pub(super) struct Deferred {
    pub email: Prepared,
    pub retry_at: i64,
    pub since: i64,
}

/// How long a sent email counts for trying the same change again.
pub(super) const REMEMBERED_MS: i64 = 15 * 60 * 1000;
/// A waiting email older than this is given up.
const DEFERRED_MAX_AGE_MS: i64 = 24 * 3600 * 1000;

/// An email as it will go out.
#[derive(Clone)]
pub(super) struct Prepared {
    pub record: EmailRecord,
    pub address_id: String,
    pub ics: String,
    pub body: String,
    /// Address and name.
    pub from: (String, String),
    pub to: Vec<(String, String)>,
    pub preferences: Arc<IndexMap<String, SendPreferences>>,
    pub settings: Arc<Json>,
    /// The DTSTAMP in it (unix ms).
    pub at: i64,
}

impl Prepared {
    pub fn recipients(&self) -> String {
        self.to.iter().map(|(email, _)| email.as_str()).collect::<Vec<_>>().join(", ")
    }

    pub fn failed(&self, detail: impl Into<String>) -> EmailRecord {
        EmailRecord { outcome: Sending::Failed, detail: Some(detail.into()), ..self.record.clone() }
    }
}

/// An event of yours or an invitation, read.
#[derive(Clone)]
pub(super) struct ReadEvent {
    pub raw: Json,
    pub event: Component,
    pub participation: Participation,
    /// Your address in it.
    pub own: Option<Json>,
}

impl ReadEvent {
    pub fn id(&self) -> &str {
        self.raw["ID"].as_str().unwrap_or("")
    }

    pub fn shared_id(&self) -> &str {
        self.raw["SharedEventID"].as_str().unwrap_or("")
    }

    pub fn is_personal_edit(&self) -> bool {
        self.raw["IsPersonalSingleEdit"] == true || self.raw["IsPersonalSingleEdit"] == 1
    }
}

pub(super) fn title_of(event: &Component) -> String {
    event.text("summary").filter(|title| !title.is_empty()).unwrap_or("(no title)").into()
}

/// `20261005T100000`, `20261005`: which occurrence an event is.
pub(super) fn occurrence_of(event: &Component) -> Option<String> {
    Some(match event.one("recurrence-id")?.value {
        Value::Date(date) => format!("{}{:02}{:02}", date.year, date.month, date.day),
        Value::DateTime { at, utc } => format!("{}{:02}{:02}T{:02}{:02}{:02}{}", at.date.year, at.date.month, at.date.day, at.hours, at.minutes, at.seconds, if utc { "Z" } else { "" }),
        _ => return None,
    })
}

/// STATUS:CANCELLED in the part of an event that is not encrypted.
pub(super) fn is_cancelled(event: &Json) -> bool {
    let readable = event["CalendarEvents"].as_array().into_iter().flatten().find(|part| matches!(part["Type"].as_i64(), Some(0 | 2)));
    let text = readable.and_then(|part| part["Data"].as_str()).unwrap_or("");
    parse(text).is_ok_and(|calendar| calendar.components.iter().find(|component| component.is_event()).is_some_and(|event| event.text("status") == Some("CANCELLED")))
}

/// Your entry in the list of answers.
fn answer_slot<'a>(event: &'a Json, token: &str) -> Option<&'a Json> {
    event["AttendeesInfo"]["Attendees"].as_array()?.iter().find(|entry| entry["Token"] == token)
}

/// An invitation that can be answered.
struct Invitation {
    read: ReadEvent,
    own: Json,
    index: usize,
    token: String,
    slot: String,
    old: &'static str,
}

/// A changed occurrence whose answer follows the series'.
struct EditUpdate {
    event: Json,
    slot: String,
    old: &'static str,
    new: &'static str,
}

const NO_ANSWER: &str = "NEEDS-ACTION";

/// Answers that differ from the series' new one are taken back, unless the caller says they were given together with it.
fn edit_updates(edits: &[Json], token: &str, answer: &'static str, aligned: &HashSet<String>) -> Vec<EditUpdate> {
    edits.iter().filter(|event| !is_cancelled(event)).filter_map(|event| {
        let slot = answer_slot(event, token)?;
        let old = ics_partstat(slot["Status"].as_i64().unwrap_or(0));
        let new = if aligned.contains(event["ID"].as_str().unwrap_or("")) { answer } else { NO_ANSWER };
        (old != answer && old != new).then(|| EditUpdate { event: event.clone(), slot: slot["ID"].as_str().unwrap_or("").into(), old, new })
    }).collect()
}

fn is_coming(answer: &str) -> bool {
    matches!(answer, "ACCEPTED" | "TENTATIVE")
}

/// Proton saves your reminders anew when you start or stop coming: none when you do not, the calendar's defaults when you
/// do and had none.
fn reminders_after(event: &Json, old: &str, new: &str) -> Option<Json> {
    if old == new || is_coming(old) && is_coming(new) {
        return None;
    }
    let current = &event["Notifications"];
    Some(if !is_coming(new) { json!([]) } else if current.as_array().is_some_and(Vec::is_empty) { Json::Null } else { current.clone() })
}

/// Tries again a write that has to follow an email already sent.
pub(super) async fn persistently<T, F: Future<Output = Acted<T>>>(tries: u32, action: impl Fn() -> F) -> Acted<T> {
    let mut tried = 0;
    loop {
        tried += 1;
        match action().await {
            Err(_) if tried < tries => tokio::time::sleep(Duration::from_millis(1000 * u64::from(tried))).await,
            result => return result,
        }
    }
}

impl Client {
    /// Who may be emailed, in which language, and what the calendar files name as their author.
    pub fn configure_invitations(&self, policy: Option<EmailPolicy>, app: Option<&str>) -> crate::error::Result<()> {
        if let Some(mut policy) = policy {
            if policy.language.is_empty() {
                policy.language = "proton".into();
            }
            if policy.language != "proton" && language::find(&policy.language).is_none() {
                return Err(Error::Other(format!("Unknown invitation email language: {}", policy.language)));
            }
            policy.allowlist = policy.allowlist.iter().map(|entry| entry.trim().to_string()).filter(|entry| !entry.is_empty()).collect();
            self.state().policy = policy;
        }
        if let Some(app) = app.filter(|app| !app.is_empty()) {
            self.state().app = app.into();
        }
        Ok(())
    }

    pub fn email_policy(&self) -> EmailPolicy {
        self.state().policy.clone()
    }

    pub(super) fn mode(&self) -> Mode {
        self.state().policy.mode
    }

    pub(super) fn allows(&self, email: &str) -> bool {
        self.state().policy.allows(email)
    }

    pub(super) fn app_name(&self) -> String {
        let app = self.state().app.clone();
        if app.is_empty() { "-//proton-calendar-client//EN".into() } else { app }
    }

    pub(super) fn report(&self, record: &EmailRecord) {
        self.owner.email(record);
    }

    pub(super) fn now_text(&self) -> String {
        iso_string(self.control.now())
    }

    /// Turns what an action came to into its outcome. An error is only what the caller has to handle itself: the session
    /// ended, or Proton no longer takes this version.
    pub(super) fn concluded(&self, calendar_id: &str, done: Done, result: Acted<()>) -> crate::error::Result<Outcome> {
        self.forget(calendar_id);
        let failure = match result {
            Ok(()) => {
                self.keep_deferred(done.deferred, &done.outcome.emails);
                return Ok(Outcome { success: true, ..done.outcome });
            }
            Err(failure) => failure,
        };
        // The change was not saved, so the emails that were to wait for it are not sent either.
        for waiting in &done.deferred {
            self.report(&EmailRecord { deferred: Some(false), at: self.now_text(), ..waiting.email.failed("not sent: the change was not saved in Proton") });
        }
        let retry_at = failure.retry_at();
        Ok(match failure {
            Failure::Error(error @ (Error::SessionExpired(_) | Error::AppVersion(_))) => return Err(error),
            Failure::Error(error) => Outcome {
                error: Some(error.to_string()),
                reason: Some(if retry_at.is_some() { Reason::RateLimited } else { Reason::Failed }),
                retry_at,
                unreachable: error.is_no_answer() || error.is_server_trouble(),
                ..Default::default()
            },
            Failure::Refused(refusal) => {
                let (event_id, proton_uid) = refusal.event.unzip();
                Outcome { error: Some(refusal.message), reason: Some(refusal.reason), retry_at, leftover: refusal.leftover, emails: refusal.emails, event_id, proton_uid, unreachable: refusal.unreachable, ..Default::default() }
            }
        })
    }

    pub(super) async fn read_raw(&self, calendar_id: &str, raw: Json) -> Acted<ReadEvent> {
        let (account, calendar) = (self.account()?, self.calendar(calendar_id).await?);
        let decrypted = account.read(&raw, &calendar)?;
        let participation = decrypted.participation.unwrap_or_default();
        let own = participation.self_email.as_ref().and_then(|email| account.addresses.iter().find(|address| address["Email"] == email.as_str())).cloned();
        Ok(ReadEvent { raw, event: decrypted.vevent, participation, own })
    }

    /// One event, with every guest's answer.
    pub(super) async fn fetch_event(&self, calendar_id: &str, event_id: &str) -> Acted<Json> {
        let event = self.api("GET", &format!("calendar/v1/{calendar_id}/events/{event_id}"), &[], None).await?["Event"].take();
        Ok(self.with_all_answers(calendar_id, vec![event]).await?.remove(0))
    }

    /// A series: its main event and its changed occurrences.
    pub(super) async fn fetch_by_uid(&self, calendar_id: &str, uid: &str) -> Acted<Vec<Json>> {
        let mut events = Vec::new();
        for page in 0..50 {
            let query = [("UID", uid.to_string()), ("Page", page.to_string()), ("PageSize", "100".into())];
            let mut data = self.api("GET", &format!("calendar/v1/{calendar_id}/events"), &query, None).await?;
            let Json::Array(mut batch) = data["Events"].take() else { break };
            let full = batch.len() == 100;
            events.append(&mut batch);
            if !full {
                break;
            }
        }
        Ok(self.with_all_answers(calendar_id, events).await?)
    }

    /// The zones of an event, as Proton describes them, for the calendar file of an email.
    pub(super) async fn zone_components(&self, event: &Component) -> Acted<Vec<Component>> {
        let zones = zones_of(event);
        if zones.is_empty() {
            return Ok(Vec::new());
        }
        let query = zones.iter().map(|zone| format!("Timezones[]={}", segment(zone))).collect::<Vec<_>>().join("&");
        let data = self.api("GET", &format!("calendar/v1/vtimezones?{query}"), &[], None).await?;
        Ok(zones.iter().filter_map(|zone| parse(data["Timezones"][zone].as_str()?).ok()).collect())
    }

    pub(super) async fn mail_settings(&self) -> Acted<Json> {
        Ok(self.api("GET", "mail/v4/settings", &[], None).await?["MailSettings"].take())
    }

    /// Refuses, before anything changes, what the policy does not allow. `doing` names the action: "answering".
    pub(super) fn enforce_policy(&self, emails: &[Prepared], doing: &str) -> Acted<()> {
        if emails.is_empty() {
            return Ok(());
        }
        let mut recipients: Vec<&str> = Vec::new();
        for (email, _) in emails.iter().flat_map(|email| &email.to) {
            if !recipients.contains(&email.as_str()) {
                recipients.push(email);
            }
        }
        if self.mode() == Mode::DryRun {
            let account = self.account()?;
            let mut records = Vec::new();
            let mut purposes: Vec<&str> = Vec::new();
            for email in emails {
                // (sealed all the same, so that a dry run tries everything but the sending)
                seal(&account, email)?;
                if !purposes.contains(&email.record.kind.purpose()) {
                    purposes.push(email.record.kind.purpose());
                }
                let record = EmailRecord {
                    outcome: Sending::DryRun,
                    detail: Some("Dry run: nothing was sent and nothing changed in Proton.".into()),
                    preview: Some(Preview { body: email.body.clone(), ics: without_session_key(&email.ics) }),
                    ..email.record.clone()
                };
                self.report(&record);
                records.push(record);
            }
            let message = format!("Dry run: would have emailed {} to {}; nothing was changed.", purposes.join(" and "), recipients.join(", "));
            return Err(refuse(Reason::DryRun, message).with(|refusal| refusal.emails = records));
        }
        let blocked: Vec<&str> = recipients.into_iter().filter(|email| !self.allows(email)).collect();
        if blocked.is_empty() {
            return Ok(());
        }
        let (list, are) = (blocked.join(", "), if blocked.len() == 1 { "is" } else { "are" });
        let records: Vec<EmailRecord> = emails.iter().map(|email| EmailRecord { outcome: Sending::Blocked, detail: Some(format!("Test mode: {list} {are} not on the allowlist.")), ..email.record.clone() }).collect();
        records.iter().for_each(|record| self.report(record));
        Err(refuse(Reason::Blocked, format!("Test mode: {doing} would email {list}, which {are} not on the allowlist. Nothing was changed.")).with(|refusal| refusal.emails = records))
    }

    pub(super) async fn send_email(&self, email: &Prepared) -> Acted<EmailRecord> {
        // Checked before any change, and once more right before sending.
        if self.mode() == Mode::DryRun || !email.to.iter().all(|(email, _)| self.allows(email)) {
            return Err(refuse(Reason::Blocked, "The email policy changed in the meantime; this email was not sent."));
        }
        let account = self.account()?;
        let request = seal(&account, email)?;
        let answer = self.api("POST", "mail/v4/messages/send/direct", &[], Some(&request)).await?;
        let external_id = answer["Sent"]["ExternalID"].as_str().filter(|id| !id.is_empty()).map(str::to_string);
        let record = EmailRecord { outcome: Sending::Sent, at: self.now_text(), external_id, ..email.record.clone() };
        self.report(&record);
        Ok(record)
    }

    /// How many emails wait for Proton's slow-down to end.
    pub fn deferred_emails(&self) -> usize {
        self.state().mails.deferred.len()
    }

    /// Those of an action that succeeded. One already waiting for the same meeting is dropped when all it was for have
    /// the newer version now.
    fn keep_deferred(&self, staged: Vec<Deferred>, sent: &[EmailRecord]) {
        let mut reached: HashMap<(&str, Option<&str>), HashSet<String>> = HashMap::new();
        for record in sent.iter().filter(|record| record.outcome == Sending::Sent) {
            reached.entry((&record.event_uid, record.recurrence_id.as_deref())).or_default().extend(record.to.iter().map(|to| to.email.to_lowercase()));
        }
        let outdated: Vec<Deferred> = {
            let queue = &mut self.state().mails.deferred;
            let (outdated, waiting) = std::mem::take(queue).into_iter().partition(|entry: &Deferred| {
                let record = &entry.email.record;
                reached.get(&(record.event_uid.as_str(), record.recurrence_id.as_deref())).is_some_and(|got| entry.email.to.iter().all(|(email, _)| got.contains(&email.to_lowercase())))
            });
            *queue = waiting;
            queue.extend(staged);
            outdated
        };
        for entry in outdated {
            self.report(&EmailRecord { deferred: Some(false), at: self.now_text(), ..entry.email.failed("not sent: a newer change of the meeting was emailed instead") });
        }
    }

    pub(super) fn defer(&self, done: &mut Done, email: &Prepared, retry_at: i64) {
        done.deferred.push(Deferred { email: email.clone(), retry_at, since: self.control.now() });
    }

    /// Sends the emails whose pause is over, in order: how many were sent, wait on, and are given up.
    pub async fn send_deferred_emails(&self) -> crate::error::Result<(usize, usize, usize)> {
        let (mut sent, mut given_up) = (0, 0);
        let now = self.control.now();
        loop {
            // Off the list while it is sent, so that a newer change of the meeting cannot drop it halfway.
            let next = {
                let queue = &mut self.state().mails.deferred;
                queue.iter().position(|entry| entry.retry_at <= now).map(|at| queue.remove(at))
            };
            let Some(entry) = next else { break };
            let give_up = |detail: String| self.report(&EmailRecord { deferred: Some(false), at: iso_string(now), ..entry.email.failed(detail) });
            if now - entry.since > DEFERRED_MAX_AGE_MS {
                give_up("not sent: Proton kept asking to slow down for a day".into());
                given_up += 1;
                continue;
            }
            let Err(failure) = self.send_email(&entry.email).await else {
                sent += 1;
                continue;
            };
            let until = failure.retry_at();
            let for_the_caller = match &failure {
                Failure::Error(error @ (Error::SessionExpired(_) | Error::AppVersion(_))) => Some(error.clone()),
                _ => None,
            };
            if until.is_some() || for_the_caller.is_some() || matches!(failure, Failure::Error(Error::Unreachable(_))) {
                // Certainly not sent: it waits on, first in line, and so does the rest.
                self.state().mails.deferred.insert(0, Deferred { retry_at: until.unwrap_or(entry.retry_at), ..entry });
                match for_the_caller {
                    Some(error) => return Err(error),
                    None => break,
                }
            }
            // No second try after a server error or no answer: the guest could get it twice.
            let perhaps = matches!(&failure, Failure::Error(error) if error.is_no_answer() || error.is_server_trouble());
            give_up(if perhaps { format!("{failure} (it may have been sent anyway)") } else { failure.to_string() });
            given_up += 1;
        }
        Ok((sent, self.deferred_emails(), given_up))
    }

    fn just_emailed(&self, key: &str, answer: Answer) -> bool {
        self.state().mails.answers.get(key).is_some_and(|(sent, at)| *sent == answer && self.control.now() - at < REMEMBERED_MS)
    }

    fn remember_answer(&self, key: &str, answer: Answer) {
        let now = self.control.now();
        let answers = &mut self.state().mails.answers;
        answers.retain(|_, (_, at)| now - *at < REMEMBERED_MS);
        answers.insert(key.into(), (answer, now));
    }

    async fn put_answer(&self, calendar_id: &str, event_id: &str, slot: &str, partstat: &str, at: i64) -> Acted<()> {
        let body = json!({ "Status": api_partstat(partstat), "UpdateTime": at.div_euclid(1000) });
        self.api("PUT", &format!("calendar/v1/{calendar_id}/events/{event_id}/attendees/{slot}"), &[], Some(&body)).await?;
        Ok(())
    }

    fn check_invitation(read: ReadEvent, for_sending: bool) -> Acted<Invitation> {
        let guests = read.event.many("attendee");
        if read.participation.is_organizer || !read.participation.is_attendee || read.event.one("organizer").is_none() || guests.is_empty() {
            return Err(refuse(Reason::Unsupported, "This event is not an invitation you received"));
        }
        let (Some(own), Some(index)) = (read.own.clone(), read.participation.self_attendee_index) else {
            return Err(refuse(Reason::Unsupported, "None of your addresses is invited to this event"));
        };
        if for_sending && !is_active(&own) {
            return Err(refuse(Reason::Unsupported, format!("Your address {} cannot send emails, so the organizer cannot be told your answer. Answer in Proton Calendar instead.", own["Email"].as_str().unwrap_or(""))));
        }
        let token = token_of(&guests[index]).map(str::to_string);
        let found = token.as_ref().and_then(|token| answer_slot(&read.raw, token)).map(|slot| (slot["ID"].as_str().unwrap_or("").to_string(), ics_partstat(slot["Status"].as_i64().unwrap_or(0))));
        let (Some(token), Some((slot, old))) = (token, found) else {
            return Err(refuse(Reason::Unsupported, "Proton has no answer slot for you on this invitation"));
        };
        Ok(Invitation { own, index, token, slot, old, read })
    }

    /// The answer to the organizer.
    async fn prepare_reply(&self, invitation: &Invitation, answer: Answer) -> Acted<Prepared> {
        let account = self.account()?;
        let at = self.control.now();
        let mut event = invitation.read.event.clone();
        event.set("dtstamp", Property::utc(at));
        let zones = self.zone_components(&event).await?;
        let mut yourself = event.many("attendee")[invitation.index].clone();
        let invited_as = participant_email(&yourself);
        yourself.params.insert("partstat".into(), Param::Text(answer.partstat().into()));
        let organizer = event.one("organizer").cloned().ok_or_else(|| refuse(Reason::Unsupported, "The invitation has no organizer or does not list you"))?;
        let organizer_email = participant_email(&organizer);
        let own_email = invitation.own["Email"].as_str().unwrap_or("");
        let from = with_alias_of(own_email, &invited_as);
        let mut file_event = event.clone();
        if is_set(&invitation.read.raw["IsProtonProtonInvite"]) {
            file_event.set("x-pm-proton-reply", Property::new(Value::Text("true".into())).with("type", "boolean"));
        }
        let ics = invite_ics(Method::Reply, &self.app_name(), &file_event, zones, &[yourself])?;
        let style = self.email_style().await;
        let subject = subject(Method::Reply, &event, false, &style)?;
        let body = body(Method::Reply, &event, &About { answer: Some((&invited_as, answer.partstat())), ..Default::default() }, &style)?;

        let settings = self.mail_settings().await?;
        let preferences = self.send_preferences(&account, &organizer_email, &settings, true).await?;
        if let Some(error) = &preferences.error {
            return Err(refuse(Reason::Failed, format!("Cannot send your answer to {organizer_email}: {error}")));
        }
        let name = organizer.param("cn").filter(|name| !name.is_empty()).unwrap_or(&organizer_email).to_string();
        let record = EmailRecord {
            at: iso_string(at), method: Method::Reply, kind: Kind::Answer, answer: Some(answer), from: from.clone(),
            to: vec![Recipient { email: organizer_email.clone(), name: name.clone(), delivery: Some(preferences.delivery()) }],
            subject, event_title: title_of(&event), event_uid: event.uid().into(), recurrence_id: occurrence_of(&event), outcome: Sending::Sent,
            external_id: None, deferred: None, retry_at: None, detail: None, preview: None,
        };
        Ok(Prepared {
            record, ics, body, at,
            address_id: invitation.own["ID"].as_str().unwrap_or("").into(),
            from: (from, display_name(&invitation.own)),
            to: vec![(organizer_email.clone(), name)],
            preferences: Arc::new(IndexMap::from_iter([(organizer_email, preferences)])),
            settings: Arc::new(settings),
        })
    }

    /// Yes, maybe or no to an invitation: your answer at Proton, and an email to the organizer. For a series
    /// (`event_id`: its main event), `aligned` are the changed occurrences you answered the same way; the others follow
    /// Proton's rule (an answer that differs is taken back).
    pub async fn answer_invitation(&self, calendar_id: &str, event_id: &str, answer: Answer, aligned: &[String]) -> crate::error::Result<Outcome> {
        let mut done = Done::default();
        let result = self.answer(&mut done, calendar_id, event_id, answer, aligned.iter().cloned().collect()).await;
        self.concluded(calendar_id, done, result)
    }

    async fn answer(&self, done: &mut Done, calendar_id: &str, event_id: &str, answer: Answer, aligned: HashSet<String>) -> Acted<()> {
        let raw = self.fetch_event(calendar_id, event_id).await?;
        let invitation = Self::check_invitation(self.read_raw(calendar_id, raw).await?, true)?;
        if is_cancelled(&invitation.read.raw) {
            return Err(refuse(Reason::Cancelled, "The organizer cancelled this event; there is nothing to answer"));
        }
        let raw = &invitation.read.raw;
        let edits = self.edits_of(calendar_id, &invitation.read).await?;
        let partstat = answer.partstat();
        let mut updates = edit_updates(&edits, &invitation.token, partstat, &aligned);
        if invitation.old == partstat {
            // Proton has this answer (a retry): only occurrences answered the same way may still need it. No email.
            updates.retain(|update| aligned.contains(update.event["ID"].as_str().unwrap_or("")));
            if !updates.is_empty() && self.mode() == Mode::DryRun {
                return Err(refuse(Reason::DryRun, "Dry run: would update the answers of changed occurrences; nothing was changed."));
            }
            self.update_edits(done, calendar_id, &updates).await;
            return Ok(());
        }

        // 1. The email, and whether it may go out. Nothing has changed yet.
        let key = format!("{calendar_id}/{event_id}");
        let email = if self.just_emailed(&key, answer) {
            if self.mode() == Mode::DryRun {
                return Err(refuse(Reason::DryRun, "Dry run: would save the answer already emailed; nothing was changed."));
            }
            done.outcome.warnings.push("This answer had already been emailed to the organizer; it was only saved in Proton now.".into());
            None
        } else {
            let email = self.prepare_reply(&invitation, answer).await?;
            self.enforce_policy(std::slice::from_ref(&email), "answering")?;
            Some(email)
        };

        // 2. An invitation Proton Mail added by itself gets the calendar's key first.
        self.upgrade_auto_added(calendar_id, raw).await?;
        // (not later than the DTSTAMP of the email: Proton Mail shows an older reply as out of date)
        let at = email.as_ref().map_or_else(|| self.control.now(), |email| email.at);
        let put = || self.put_answer(calendar_id, event_id, &invitation.slot, partstat, at);

        // 3. From Proton to Proton the answer comes first, otherwise the email.
        match email {
            Some(email) if !is_set(&raw["IsProtonProtonInvite"]) => {
                match self.send_email(&email).await {
                    Ok(record) => done.outcome.emails.push(record),
                    Err(failure) => {
                        let record = email.failed(failure.to_string());
                        self.report(&record);
                        let with_record = |failure: Failure| failure.with(|refusal| refusal.emails = vec![record.clone()]);
                        if !failure.is_refused() {
                            // Perhaps sent. Remembered, so that answering again saves it without a second email.
                            self.remember_answer(&key, answer);
                            return Err(with_record(refuse(Reason::Incomplete, format!("Your answer may have been emailed (no answer from Proton: {failure}), but it is not saved yet. Answer again in a few minutes to save it without a second email."))));
                        }
                        if failure.retry_at().is_some() {
                            return Err(with_record(slowed_down("Proton asked to slow down: your answer was not sent or saved yet.", &failure)));
                        }
                        return Err(with_record(refuse(Reason::Failed, format!("Your answer could not be sent: {failure}"))));
                    }
                }
                self.remember_answer(&key, answer);
                if let Err(failure) = persistently(3, put).await {
                    let message = format!("Your answer was emailed to the organizer, but Proton did not save it ({failure}). Answer again in a few minutes to save it without a second email, or answer in Proton Calendar.");
                    return Err(refuse(Reason::Incomplete, message).with(|refusal| refusal.emails = done.outcome.emails.clone()));
                }
            }
            email => {
                put().await?;
                if let Some(email) = email {
                    match self.send_email(&email).await {
                        Ok(record) => {
                            done.outcome.emails.push(record);
                            self.remember_answer(&key, answer);
                        }
                        Err(failure) => {
                            let record = email.failed(failure.to_string());
                            self.report(&record);
                            done.outcome.emails.push(record);
                            done.outcome.warnings.push(format!("Your answer was saved in Proton (the organizer sees it there), but the notification email failed: {failure}"));
                        }
                    }
                }
            }
        }
        done.outcome.changed_event_ids.push(event_id.into());

        // 4. Your reminders. 5. Changed occurrences, without emails.
        if let Some(reminders) = reminders_after(raw, invitation.old, partstat) && let Err(error) = self.put_personal_part(calendar_id, raw, reminders).await {
            done.outcome.warnings.push(format!("Could not update your notifications for this event: {error}"));
        }
        self.update_edits(done, calendar_id, &updates).await;
        Ok(())
    }

    /// The changed occurrences, when this is a series' main event.
    async fn edits_of(&self, calendar_id: &str, read: &ReadEvent) -> Acted<Vec<Json>> {
        if read.event.one("recurrence-id").is_some() || rule_of(&read.event).is_none() {
            return Ok(Vec::new());
        }
        let mut events = self.fetch_by_uid(calendar_id, read.raw["UID"].as_str().unwrap_or("")).await?;
        events.retain(|event| event["ID"] != read.raw["ID"]);
        Ok(events)
    }

    async fn upgrade_auto_added(&self, calendar_id: &str, raw: &Json) -> Acted<()> {
        let filled = |field: &str| raw[field].as_str().is_some_and(|text| !text.is_empty());
        if !filled("AddressKeyPacket") || !filled("AddressID") {
            return Ok(());
        }
        let calendar = self.calendar(calendar_id).await?;
        let (shared, _) = self.account()?.session_keys(raw, &calendar)?;
        let (Some(shared), Some(primary)) = (shared, &calendar.primary) else { return Err(refuse(Reason::Failed, "Failed to retrieve the shared session key of the invitation")) };
        let body = json!({ "SharedKeyPacket": BASE64.encode(primary.public().packet(&shared)?) });
        self.api("PUT", &format!("calendar/v1/{calendar_id}/events/{}/upgrade", raw["ID"].as_str().unwrap_or("")), &[], Some(&body)).await?;
        Ok(())
    }

    async fn update_edits(&self, done: &mut Done, calendar_id: &str, updates: &[EditUpdate]) {
        for update in updates {
            let id = update.event["ID"].as_str().unwrap_or("");
            let result = async {
                self.put_answer(calendar_id, id, &update.slot, update.new, self.control.now()).await?;
                if let Some(reminders) = reminders_after(&update.event, update.old, update.new) {
                    self.put_personal_part(calendar_id, &update.event, reminders).await?;
                }
                Acted::Ok(())
            };
            match result.await {
                Ok(()) => done.outcome.changed_event_ids.push(id.into()),
                Err(failure) => done.outcome.warnings.push(format!("Could not update the answer of a changed occurrence: {failure}")),
            }
        }
    }

    pub(super) async fn delete_events(&self, calendar_id: &str, ids: &[String]) -> Acted<()> {
        if ids.is_empty() {
            return Ok(());
        }
        let operations: Vec<Json> = ids.iter().map(|id| delete_operation(id)).collect();
        self.sync(calendar_id, &operations).await.map(|_| ()).map_err(|error| match error {
            Error::Api { status: 200, message, .. } => refuse(Reason::Failed, format!("Proton refused to delete the event: {message}")),
            error => error.into(),
        })
    }

    /// Takes an invitation out of your calendar (a series with all its occurrences). The organizer is told when you had
    /// said yes or maybe, unless `notify` is false.
    pub async fn remove_invitation(&self, calendar_id: &str, event_id: &str, notify: bool) -> crate::error::Result<Outcome> {
        let mut done = Done::default();
        let result = self.remove(&mut done, calendar_id, event_id, notify).await;
        self.concluded(calendar_id, done, result)
    }

    async fn remove(&self, done: &mut Done, calendar_id: &str, event_id: &str, notify: bool) -> Acted<()> {
        const DECLINED: &str = "DECLINED";
        let raw = self.fetch_event(calendar_id, event_id).await?;
        let invitation = Self::check_invitation(self.read_raw(calendar_id, raw).await?, false)?;
        let edits = self.edits_of(calendar_id, &invitation.read).await?;
        let mut tell = notify && !is_cancelled(&invitation.read.raw) && is_coming(invitation.old);
        if tell && !is_active(&invitation.own) {
            done.outcome.warnings.push(format!("The organizer was not told you declined: your address {} cannot send emails.", invitation.own["Email"].as_str().unwrap_or("")));
            tell = false;
        }
        let key = format!("{calendar_id}/{event_id}");
        let already = tell && self.just_emailed(&key, Answer::Declined);
        let email = if tell && !already {
            let email = self.prepare_reply(&invitation, Answer::Declined).await?;
            self.enforce_policy(std::slice::from_ref(&email), "answering")?;
            Some(email)
        } else if self.mode() == Mode::DryRun {
            return Err(refuse(Reason::DryRun, "Dry run: would remove the invitation without emailing the organizer; nothing was changed."));
        } else {
            None
        };

        if let Some(email) = &email {
            match self.send_email(email).await {
                Ok(record) => done.outcome.emails.push(record),
                Err(failure) => {
                    let record = email.failed(failure.to_string());
                    self.report(&record);
                    let with_record = |failure: Failure| failure.with(|refusal| refusal.emails = vec![record.clone()]);
                    if !failure.is_refused() {
                        self.remember_answer(&key, Answer::Declined);
                        return Err(with_record(refuse(Reason::Incomplete, format!("Your decline may have been emailed (no answer from Proton: {failure}), but the invitation is still here. Delete it again in a few minutes to finish without a second email."))));
                    }
                    if failure.retry_at().is_some() {
                        return Err(with_record(slowed_down("Proton asked to slow down: your decline was not sent, the invitation stays for now.", &failure)));
                    }
                    return Err(with_record(refuse(Reason::Failed, format!("Your decline could not be sent: {failure}"))));
                }
            }
            self.remember_answer(&key, Answer::Declined);
        }
        let told = email.is_some() || already;
        if told {
            // So that an organizer at Proton sees it.
            let at = email.as_ref().map_or_else(|| self.control.now(), |email| email.at);
            if let Err(failure) = self.put_answer(calendar_id, event_id, &invitation.slot, DECLINED, at).await {
                done.outcome.warnings.push(format!("Could not record the decline in Proton before deleting: {failure}"));
            }
        }
        for update in edit_updates(&edits, &invitation.token, DECLINED, &HashSet::new()) {
            if let Err(failure) = self.put_answer(calendar_id, update.event["ID"].as_str().unwrap_or(""), &update.slot, update.new, self.control.now()).await {
                done.outcome.warnings.push(format!("Could not reset the answer of a changed occurrence: {failure}"));
            }
        }
        let ids: Vec<String> = std::iter::once(event_id.to_string()).chain(edits.iter().filter_map(|event| event["ID"].as_str().map(str::to_string))).collect();
        if let Err(failure) = persistently(if told { 3 } else { 1 }, || self.delete_events(calendar_id, &ids)).await {
            if !told {
                return Err(failure);
            }
            let message = format!("The organizer was told you decline, but Proton did not remove the invitation ({failure}). Delete it again in a few minutes (no second email), or remove it in Proton Calendar.");
            return Err(refuse(Reason::Incomplete, message).with(|refusal| refusal.emails = done.outcome.emails.clone()));
        }
        done.outcome.deleted_event_ids = ids;
        Ok(())
    }
}

/// 1 or true, as Proton's API has it.
pub(super) fn is_set(flag: &Json) -> bool {
    flag == &json!(1) || flag == &json!(true)
}

/// The name your emails carry.
pub(super) fn display_name(address: &Json) -> String {
    address["DisplayName"].as_str().filter(|name| !name.is_empty()).or_else(|| address["Email"].as_str()).unwrap_or("").into()
}

fn seal(account: &Account, email: &Prepared) -> Acted<Json> {
    Ok(sealed(account, &Mail {
        method: email.record.method,
        address_id: &email.address_id,
        from: (&email.from.0, &email.from.1),
        to: email.to.iter().map(|(email, name)| (email.as_str(), name.as_str())).collect(),
        subject: &email.record.subject,
        body: &email.body,
        ics: &email.ics,
        preferences: &email.preferences,
        settings: &email.settings,
    })?)
}

/// A preview ends up in logs: without the event's key.
fn without_session_key(ics: &str) -> String {
    ics.replace("\r\n ", "").split("\r\n").map(|line| {
        if line.get(..16).is_some_and(|start| start.eq_ignore_ascii_case("X-PM-SESSION-KEY")) { line.split_once(':').map_or(line.to_string(), |(name, _)| format!("{name}:(not shown)")) } else { line.to_string() }
    }).collect::<Vec<_>>().join("\r\n")
}
