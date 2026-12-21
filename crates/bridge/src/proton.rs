//! Proton, as the bridge needs it: one signed-in account at a time. Behind a trait, so that tests can put a made-up
//! Proton in its place.
//!
//! Upstream: src/main/proton-adapter.ts.

use std::{sync::{Arc, Mutex, MutexGuard, atomic::{AtomicU64, Ordering}}, time::Duration};

use async_trait::async_trait;
use proton_calendar::{
    Client, Identity, Owner, SecondFactorRequest, Session,
    client::{
        AccountAddress, AnswersToLookFor, Appearance, BusySchedule, CalendarInfo, ContactAddress, DecryptStats, EmailPolicy, EmailRecord, EmailsToFile, EventData, FiledEmails, FoundAnswers,
        InvitationAnswer, Outcome, SaveMeeting, SeriesComponent,
    },
    control::RequestStats,
    error::HumanVerification,
    events::SyncedEvent,
    feed::{AccountChanges, CalendarChanges},
    transport::{Http, Pending},
    video::Conference,
};

use crate::secrets::Credentials;

/// What went wrong, told apart where the bridge does something different about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Other,
    /// No answer from Proton: no connection, a timeout.
    NoAnswer,
    /// Proton answered with a server error.
    ServerTrouble,
    /// Proton refused.
    Refused { status: u16, code: Option<i64> },
    /// Proton asked to slow down. `before_write`: the pause was on already, so nothing was sent.
    RateLimited { retry_at: i64, before_write: bool },
    SessionExpired,
    AppVersion,
    /// A sign-in overtaken by a sign-out, or by a newer one: it is nobody's.
    SignedOutMeanwhile,
    Verification(Box<HumanVerification>),
    SecondFactor,
    MailboxPassword,
    /// The calendar, or this kind of event, cannot be changed from here.
    ReadOnly,
    /// A change to a meeting or an invitation that was refused; `partial`: saved after all, only not for everyone.
    Invitation { partial: bool },
    /// The organizer cancelled it meanwhile.
    InvitationCancelled,
    /// The app's copy is older than what it was based on.
    Stale,
    CalendarNotFound,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub kind: Kind,
    pub message: String,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        Error { kind, message: message.into() }
    }

    pub fn other(message: impl Into<String>) -> Self {
        Error::new(Kind::Other, message)
    }

    pub fn refused(message: impl Into<String>) -> Self {
        Error::new(Kind::Invitation { partial: false }, message)
    }

    /// The same trouble in other words.
    pub fn reworded(self, message: impl Into<String>) -> Self {
        Error { message: message.into(), ..self }
    }

    /// Proton could not be reached, or had a server error: worth another try later.
    pub fn is_unreachable(&self) -> bool {
        matches!(self.kind, Kind::NoAnswer | Kind::ServerTrouble)
    }

    /// For calendar apps: 403, the change is not possible. (Others: 412 for an outdated copy, 500.)
    pub fn is_refusal(&self) -> bool {
        matches!(self.kind, Kind::ReadOnly | Kind::Invitation { .. } | Kind::InvitationCancelled)
    }

    pub fn retry_at(&self) -> Option<i64> {
        match self.kind {
            Kind::RateLimited { retry_at, .. } => Some(retry_at),
            _ => None,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for Error {}

impl From<proton_calendar::Error> for Error {
    fn from(error: proton_calendar::Error) -> Self {
        use proton_calendar::Error as E;
        let message = error.to_string();
        Error::new(
            match error {
                E::RateLimited { retry_at, .. } => Kind::RateLimited { retry_at, before_write: false },
                E::SessionExpired(_) => Kind::SessionExpired,
                E::AppVersion(_) => Kind::AppVersion,
                E::HumanVerification(challenge) => Kind::Verification(challenge),
                E::TwoFactorRequired { .. } => Kind::SecondFactor,
                E::MailboxPasswordRequired(_) => Kind::MailboxPassword,
                E::Network(_) | E::Unreachable(_) => Kind::NoAnswer,
                E::Api { status: 500.., .. } => Kind::ServerTrouble,
                E::Api { status, code, .. } => Kind::Refused { status, code },
                E::Other(_) => Kind::Other,
            },
            message,
        )
    }
}
impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Error::other(error.to_string())
    }
}
impl From<String> for Error {
    fn from(message: String) -> Self {
        Error::other(message)
    }
}

pub struct SignIn {
    pub credentials: Credentials,
    /// A solved CAPTCHA: its token and kind.
    pub verification: Option<(String, String)>,
    /// One saved earlier: gone on with instead of signing in, while Proton accepts it.
    pub session: Option<Session>,
    /// Who keeps the session, and is asked for a code or the mailbox password.
    pub owner: Arc<dyn Owner>,
    pub app_version: String,
}

/// Only for tests: their made-up Proton lacks some of what the library can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Feature {
    ChangeFeeds,
    Reminders,
    /// Reading one series by its UID.
    SingleSeries,
    VideoLinks,
    InvitationLanguages,
    Organizing,
    Invitations,
    EmailedAnswers,
    CalendarEmails,
}

#[async_trait]
pub trait Proton: Send + Sync {
    #[cfg(feature = "suites")]
    fn can(&self, feature: Feature) -> bool;
    #[cfg(not(feature = "suites"))]
    fn can(&self, _feature: Feature) -> bool {
        true
    }

    /// Which sign-in this is: goes up with each sign-in and sign-out.
    async fn sign_in(&self, wanted: SignIn) -> Result<u64>;
    /// `end`: also at Proton, so that a saved copy of the session is of no use. `only`: only if that sign-in is still the
    /// current one.
    async fn sign_out(&self, end: bool, only: Option<u64>);
    fn is_signed_in(&self) -> bool;
    fn username(&self) -> Option<String>;
    fn generation(&self) -> u64;
    fn request_stats(&self) -> Option<RequestStats>;
    fn decrypt_stats(&self) -> Option<DecryptStats>;
    fn addresses(&self) -> Vec<AccountAddress>;

    async fn calendars(&self) -> Result<Vec<CalendarInfo>>;
    async fn events(&self, calendar: &str, from: i64, to: i64) -> Result<Vec<SyncedEvent>>;
    async fn events_by_uid(&self, calendar: &str, uid: &str) -> Result<Vec<SyncedEvent>>;
    /// What changed since a cursor; without one, only the cursor to start from.
    async fn calendar_changes(&self, calendar: &str, cursor: Option<&str>) -> Result<CalendarChanges>;
    async fn account_changes(&self, cursor: Option<&str>) -> Result<AccountChanges>;

    async fn create_event(&self, calendar: &str, event: &EventData) -> Result<String>;
    async fn update_event(&self, calendar: &str, id: &str, event: &EventData) -> Result<()>;
    async fn delete_event(&self, calendar: &str, id: &str) -> Result<()>;
    async fn sync_series(&self, calendar: &str, components: Vec<SeriesComponent>, delete: &[String]) -> Result<Vec<String>>;
    async fn set_reminders(&self, calendar: &str, id: &str, alarms: &[String]) -> Result<bool>;

    async fn update_calendar(&self, calendar: &str, changes: &Appearance) -> Result<()>;
    async fn create_calendar(&self, appearance: &Appearance) -> Result<String>;

    async fn create_room(&self, provider: u8, title: &str, calendar: &str) -> Result<Conference>;
    async fn rename_room(&self, url: &str, title: &str) -> Result<bool>;
    async fn delete_room(&self, url: &str) -> Result<bool>;

    async fn contacts(&self) -> Result<Vec<ContactAddress>>;
    async fn busy_schedule(&self, email: &str, from: i64, to: i64, zone: &str) -> Result<BusySchedule>;

    /// Kept for later sign-ins too.
    fn configure_invitations(&self, policy: EmailPolicy);
    /// Proton Calendar's "Invitation language": as last read, and asked for anew when that is a while ago.
    fn known_invite_language(&self) -> Option<String>;
    async fn invite_language(&self) -> Option<String>;
    async fn save_meeting(&self, meeting: &SaveMeeting) -> Result<Outcome>;
    async fn cancel_meeting(&self, calendar: &str, id: &str, notify: bool) -> Result<Outcome>;
    async fn answer_invitation(&self, calendar: &str, id: &str, answer: InvitationAnswer, aligned: &[String]) -> Result<Outcome>;
    async fn remove_invitation(&self, calendar: &str, id: &str, notify: bool) -> Result<Outcome>;
    /// Emails that wait for a slow-down to end.
    fn waiting_emails(&self) -> usize;
    /// Sends them: how many were sent, wait on, and are given up.
    async fn send_waiting_emails(&self) -> Result<(usize, usize, usize)>;
    async fn apply_emailed_answers(&self, wanted: &AnswersToLookFor) -> Result<FoundAnswers>;
    async fn file_emails(&self, wanted: &EmailsToFile) -> Result<FiledEmails>;
}

/// What the emails' calendar files name as their author.
pub const PRODUCT_ID: &str = "-//Neutron Calendar Bridge//EN";

/// The app's own name towards Proton, never another app's. "Other" is what Proton takes from a client without a product
/// name of its own there.
pub fn own_identity(app_version: &str) -> Identity {
    let system = match std::env::consts::OS {
        "macos" => "macOS",
        "linux" => "Linux",
        "windows" => "Windows",
        other => other,
    };
    Identity { app_version: "Other".into(), user_agent: format!("NeutronCalendarBridge/{app_version} ({system}; +https://github.com/to-bi-s/neutron-calendar-bridge)") }
}

#[derive(Default)]
struct State {
    client: Option<Arc<Client>>,
    username: Option<String>,
    policy: Option<EmailPolicy>,
}

/// The real one.
#[derive(Default)]
pub struct Account {
    state: Mutex<State>,
    generation: Arc<AtomicU64>,
}

/// Hands on only what belongs to the sign-in that is still the current one.
struct Guard {
    owner: Arc<dyn Owner>,
    mine: u64,
    current: Arc<AtomicU64>,
}

impl Guard {
    fn is_current(&self) -> bool {
        self.current.load(Ordering::SeqCst) == self.mine
    }
}

impl Owner for Guard {
    fn session(&self, session: &Session) {
        if self.is_current() {
            self.owner.session(session);
        }
    }
    fn email(&self, record: &EmailRecord) {
        self.owner.email(record);
    }
    fn second_factor(&self, request: SecondFactorRequest) -> Pending<'_, Option<String>> {
        if self.is_current() { self.owner.second_factor(request) } else { Box::pin(async { None }) }
    }
    fn mailbox_password(&self, wrong: bool) -> Pending<'_, Option<String>> {
        if self.is_current() { self.owner.mailbox_password(wrong) } else { Box::pin(async { None }) }
    }
}

/// As well as possible, and never holding anything up for long (no connection).
async fn end_session(client: &Client) {
    let _ = tokio::time::timeout(Duration::from_secs(5), client.sign_out()).await;
}

impl Account {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn client(&self) -> Result<Arc<Client>> {
        self.state().client.clone().ok_or_else(|| Error::other("Not signed in to Proton"))
    }

    fn overtaken() -> Error {
        Error::new(Kind::SignedOutMeanwhile, "Signed out meanwhile.")
    }

    /// Proton refused the sign-in: nothing of it is kept; what was set for the invitations stays for the next one.
    /// (Under one lock. Until 2.0.0's first test build the old value was read under a second lock while the first
    /// was still held: the thread waited for itself, and with it everything that asks for the account's name, the
    /// window and the menu. A sign-in that Proton refused, a wrong password for one, froze the app.)
    fn forget_sign_in(&self) {
        let mut state = self.state();
        let policy = state.policy.take();
        *state = State { policy, ..Default::default() };
    }
}

#[async_trait]
impl Proton for Account {
    #[cfg(feature = "suites")]
    fn can(&self, _feature: Feature) -> bool {
        true
    }

    async fn sign_in(&self, wanted: SignIn) -> Result<u64> {
        let mine = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let is_current = || self.generation.load(Ordering::SeqCst) == mine;
        let credentials = proton_calendar::Credentials {
            username: wanted.credentials.username.clone(),
            password: wanted.credentials.password,
            session: wanted.session,
            human_verification: wanted.verification,
            identity: own_identity(&wanted.app_version),
        };
        let client = Arc::new(Client::new(credentials, Arc::new(Http::new()?), Arc::new(Guard { owner: wanted.owner, mine, current: self.generation.clone() })));
        if let Err(error) = client.connect().await {
            if !is_current() {
                return Err(Self::overtaken()); // (whatever came of it is nobody's)
            }
            if !matches!(error, proton_calendar::Error::HumanVerification(_)) {
                self.forget_sign_in();
            }
            return Err(error.into());
        }
        {
            let mut state = self.state();
            if is_current() {
                if let Some(policy) = &state.policy {
                    client.configure_invitations(Some(policy.clone()), Some(PRODUCT_ID))?;
                }
                state.client = Some(client);
                state.username = Some(wanted.credentials.username);
                log::info!("[proton] signed in under the app's own identity (Other)");
                return Ok(mine);
            }
        }
        end_session(&client).await;
        Err(Self::overtaken())
    }

    async fn sign_out(&self, end: bool, only: Option<u64>) {
        let client = {
            let mut state = self.state();
            if only.is_some_and(|only| only != self.generation.load(Ordering::SeqCst)) {
                return;
            }
            self.generation.fetch_add(1, Ordering::SeqCst); // a late renewal of the old session is nobody's
            state.username = None;
            state.client.take()
        };
        if let Some(client) = client.filter(|_| end) {
            end_session(&client).await;
        }
    }

    fn is_signed_in(&self) -> bool {
        self.state().client.is_some()
    }

    fn username(&self) -> Option<String> {
        self.state().username.clone()
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    fn request_stats(&self) -> Option<RequestStats> {
        Some(self.client().ok()?.request_stats())
    }

    fn decrypt_stats(&self) -> Option<DecryptStats> {
        Some(self.client().ok()?.decrypt_stats())
    }

    fn addresses(&self) -> Vec<AccountAddress> {
        self.client().map(|client| client.list_addresses()).unwrap_or_default()
    }

    async fn calendars(&self) -> Result<Vec<CalendarInfo>> {
        Ok(self.client()?.list_calendars().await?)
    }

    async fn events(&self, calendar: &str, from: i64, to: i64) -> Result<Vec<SyncedEvent>> {
        Ok(self.client()?.list_events(calendar, from, to).await?)
    }

    async fn events_by_uid(&self, calendar: &str, uid: &str) -> Result<Vec<SyncedEvent>> {
        Ok(self.client()?.list_events_by_uid(calendar, uid).await?)
    }

    async fn calendar_changes(&self, calendar: &str, cursor: Option<&str>) -> Result<CalendarChanges> {
        Ok(self.client()?.calendar_changes(calendar, cursor).await?)
    }

    async fn account_changes(&self, cursor: Option<&str>) -> Result<AccountChanges> {
        Ok(self.client()?.account_changes(cursor).await?)
    }

    async fn create_event(&self, calendar: &str, event: &EventData) -> Result<String> {
        Ok(self.client()?.create_event(calendar, event).await?)
    }

    async fn update_event(&self, calendar: &str, id: &str, event: &EventData) -> Result<()> {
        Ok(self.client()?.update_event(calendar, id, event).await?)
    }

    async fn delete_event(&self, calendar: &str, id: &str) -> Result<()> {
        Ok(self.client()?.delete_event(calendar, id).await?)
    }

    async fn sync_series(&self, calendar: &str, components: Vec<SeriesComponent>, delete: &[String]) -> Result<Vec<String>> {
        Ok(self.client()?.sync_series(calendar, components, delete).await?)
    }

    async fn set_reminders(&self, calendar: &str, id: &str, alarms: &[String]) -> Result<bool> {
        Ok(self.client()?.set_event_reminders(calendar, id, alarms).await?)
    }

    async fn update_calendar(&self, calendar: &str, changes: &Appearance) -> Result<()> {
        Ok(self.client()?.update_calendar(calendar, changes).await?)
    }

    async fn create_calendar(&self, appearance: &Appearance) -> Result<String> {
        Ok(self.client()?.create_calendar(appearance).await?)
    }

    async fn create_room(&self, provider: u8, title: &str, calendar: &str) -> Result<Conference> {
        Ok(self.client()?.create_video_conference(provider, title, Some(calendar)).await?)
    }

    async fn rename_room(&self, url: &str, title: &str) -> Result<bool> {
        Ok(self.client()?.rename_meet_room(url, title).await?)
    }

    async fn delete_room(&self, url: &str) -> Result<bool> {
        Ok(self.client()?.delete_meet_room(url).await?)
    }

    async fn contacts(&self) -> Result<Vec<ContactAddress>> {
        Ok(self.client()?.list_contact_emails().await?)
    }

    async fn busy_schedule(&self, email: &str, from: i64, to: i64, zone: &str) -> Result<BusySchedule> {
        Ok(self.client()?.busy_schedule(email, from, to, zone).await?)
    }

    fn configure_invitations(&self, policy: EmailPolicy) {
        let client = {
            let mut state = self.state();
            state.policy = Some(policy.clone());
            state.client.clone()
        };
        if let Some(Err(error)) = client.map(|client| client.configure_invitations(Some(policy), Some(PRODUCT_ID))) {
            log::warn!("[invitations] {error}");
        }
    }

    fn known_invite_language(&self) -> Option<String> {
        self.client().ok()?.proton_invite_locale_known()
    }

    async fn invite_language(&self) -> Option<String> {
        self.client().ok()?.proton_invite_locale().await
    }

    async fn save_meeting(&self, meeting: &SaveMeeting) -> Result<Outcome> {
        Ok(self.client()?.save_meeting(meeting).await?)
    }

    async fn cancel_meeting(&self, calendar: &str, id: &str, notify: bool) -> Result<Outcome> {
        Ok(self.client()?.cancel_meeting(calendar, id, notify).await?)
    }

    async fn answer_invitation(&self, calendar: &str, id: &str, answer: InvitationAnswer, aligned: &[String]) -> Result<Outcome> {
        Ok(self.client()?.answer_invitation(calendar, id, answer, aligned).await?)
    }

    async fn remove_invitation(&self, calendar: &str, id: &str, notify: bool) -> Result<Outcome> {
        Ok(self.client()?.remove_invitation(calendar, id, notify).await?)
    }

    fn waiting_emails(&self) -> usize {
        self.client().map_or(0, |client| client.deferred_emails())
    }

    async fn send_waiting_emails(&self) -> Result<(usize, usize, usize)> {
        Ok(self.client()?.send_deferred_emails().await?)
    }

    async fn apply_emailed_answers(&self, wanted: &AnswersToLookFor) -> Result<FoundAnswers> {
        Ok(self.client()?.apply_emailed_answers(wanted).await?)
    }

    async fn file_emails(&self, wanted: &EmailsToFile) -> Result<FiledEmails> {
        Ok(self.client()?.file_calendar_emails(wanted).await?)
    }
}

/// Whether Proton can be reached at all: its ping needs no sign-in, and any answer below 500 counts.
#[async_trait]
pub trait Ping: Send + Sync {
    async fn reachable(&self) -> bool;
}

pub struct ProtonPing;

#[async_trait]
impl Ping for ProtonPing {
    async fn reachable(&self) -> bool {
        let Ok(client) = reqwest::Client::builder().timeout(Duration::from_secs(5)).build() else { return false };
        client.get("https://mail-api.proton.me/core/v4/tests/ping").send().await.is_ok_and(|answer| answer.status().as_u16() < 500)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A refused sign-in is forgotten, the invitation settings stay, and the call comes back. (It did not: see
    /// `forget_sign_in`. On a thread of its own, so that a wait without end fails the test instead of holding it up.)
    #[test]
    fn a_refused_sign_in_is_forgotten_without_waiting_for_itself() {
        let account = Arc::new(Account::default());
        {
            let mut state = account.state();
            state.username = Some("ada".into());
            state.policy = Some(EmailPolicy::default());
        }
        let (done, waiting) = std::sync::mpsc::channel();
        let forgetting = account.clone();
        std::thread::spawn(move || {
            forgetting.forget_sign_in();
            let _ = done.send(());
        });
        assert!(waiting.recv_timeout(Duration::from_secs(5)).is_ok(), "forgetting the sign-in never came back");
        let state = account.state();
        assert!(state.client.is_none() && state.username.is_none() && state.policy.is_some());
    }
}
