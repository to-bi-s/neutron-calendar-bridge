//! The client: one account at Proton. Every request goes through here.
//!
//! Upstream: client/src/proton-calendar-api.ts.

mod calendars;
mod emailed_answers;
mod filing;
mod invitations;
mod mail;
mod mailbox;
mod meet;
mod organizer;
mod recipients;
mod series;
mod sign_in;
#[cfg(feature = "suites")]
mod suites;
#[cfg(test)]
mod tests;
mod write;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

pub use emailed_answers::{AnswersToLookFor, FoundAnswers, IgnoredEmail};
pub use filing::{Destination, EmailKind, EmailsToFile, FiledEmail, FiledEmails, FilingOutcome, GoneMeeting, LeftEmail};
pub use mailbox::{AnswerOutcome, EmailInfo, EmailedAnswer};
pub use invitations::{Answer as InvitationAnswer, EmailPolicy, EmailRecord, Leftover, Mode, Outcome, Reason, RefusedGuest, Sending};
pub use organizer::SaveMeeting;
pub use recipients::Delivery;
pub use write::{Appearance, EventData, SeriesComponent};

pub use calendars::{AccountAddress, BusySchedule, BusySlot, CalendarInfo, ContactAddress, DecryptStats, InvitationIntake};

use crate::{
    control::{RequestControl, RequestStats},
    crypto::{AccountKeys, PrivateKey},
    error::{Error, HumanVerification, Result},
    events::DecryptedEvent,
    transport::{Answer, Pending, Request, Transport},
};

const MAIL_API: &str = "https://mail-api.proton.me";
const CALENDAR_API: &str = "https://calendar-api.proton.me";
/// Proton Meet's own: rooms are made on the mail host, but read, renamed and removed here.
const MEET_API: &str = "https://meet-api.proton.me";

/// The app's own name towards Proton; never another app's (CLAUDE.md).
#[derive(Debug, Clone)]
pub struct Identity {
    /// x-pm-appversion
    pub app_version: String,
    pub user_agent: String,
}

impl Default for Identity {
    /// The library's own, when the app gives none. "Other" is what Proton accepts from a client without a product name.
    fn default() -> Self {
        Identity { app_version: "Other".into(), user_agent: format!("proton-calendar-client/{} (+https://github.com/to-bi-s/neutron-calendar-bridge)", env!("CARGO_PKG_VERSION")) }
    }
}

/// What is needed to resume a session later. As secret as the password.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    #[serde(rename = "UID")]
    pub uid: String,
    #[serde(rename = "AccessToken")]
    pub access_token: String,
    /// Single-use: the newest one counts.
    #[serde(rename = "RefreshToken")]
    pub refresh_token: String,
    /// What the keys are unlocked with; absent in a session saved by a version before 0.27.
    #[serde(rename = "keyPassword", default, skip_serializing_if = "Option::is_none")]
    pub key_password: Option<String>,
    /// 1 one password, 2 a separate mailbox password.
    #[serde(rename = "passwordMode", default, skip_serializing_if = "Option::is_none")]
    pub password_mode: Option<i64>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Session(…)")
    }
}

/// What Proton asks for after the password.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SecondFactorRequest {
    /// An authenticator code is accepted.
    pub totp: bool,
    /// A security key is registered (the bridge cannot use one).
    pub security_key: bool,
    /// The code given before was refused.
    pub wrong: bool,
}

/// Who answers Proton's questions and keeps the session: the bridge.
pub trait Owner: Send + Sync {
    /// After signing in and after each renewal: keep it, the one before is used up.
    fn session(&self, _session: &Session) {}
    /// An email about a meeting went out, or did not, and why.
    fn email(&self, _record: &EmailRecord) {}
    /// An authenticator code; `None` gives up.
    fn second_factor(&self, _request: SecondFactorRequest) -> Pending<'_, Option<String>> {
        Box::pin(async { None })
    }
    /// The mailbox password of an account with two; `None` gives up.
    fn mailbox_password(&self, _wrong: bool) -> Pending<'_, Option<String>> {
        Box::pin(async { None })
    }
}

/// Nobody to ask.
pub struct Nobody;
impl Owner for Nobody {}

#[derive(Default, Clone)]
pub struct Credentials {
    pub username: String,
    /// Empty: only the saved session is used.
    pub password: String,
    pub session: Option<Session>,
    /// A solved CAPTCHA: its token and the kind of it.
    pub human_verification: Option<(String, String)>,
    pub identity: Identity,
}

/// An account's data as Proton's API gave it, with its keys unlocked.
struct Account {
    user: Json,
    addresses: Vec<Json>,
    keys: AccountKeys,
}

impl Account {
    fn all_address_keys(&self) -> Vec<PrivateKey> {
        self.addresses.iter().flat_map(|address| self.keys.of_address(address["ID"].as_str().unwrap_or(""))).collect()
    }
}

pub(crate) struct Calendar {
    pub(crate) keys: Vec<PrivateKey>,
    /// Which of them new events are encrypted to.
    pub(crate) primary: Option<PrivateKey>,
    pub(crate) settings: Json,
    /// Your membership, and the address it is for.
    pub(crate) member_id: String,
    pub(crate) member_email: Option<String>,
}

struct Kept {
    fingerprint: [u8; 32],
    value: Arc<DecryptedEvent>,
    used: u64,
}

#[derive(Default)]
struct State {
    session: Option<Session>,
    /// Goes up when the session is renewed, replaced or ended: a 401 for an older one just tries again.
    generation: u64,
    /// The generation whose renewal Proton refused.
    refused: Option<u64>,
    key_password: Option<String>,
    password_mode: Option<i64>,
    account: Option<Arc<Account>>,
    calendars: HashMap<String, Arc<Calendar>>,
    windows: HashMap<(String, i64, i64), (i64, Vec<Json>)>,
    decrypted: HashMap<(String, String), Kept>,
    decrypt_uses: u64,
    decrypt_stats: DecryptStats,
    invite_locale: calendars::InviteLocale,
    policy: EmailPolicy,
    /// What the emails' calendar files name as their author.
    app: String,
    mails: invitations::Mails,
    #[cfg(feature = "suites")]
    suite_emails: Vec<invitations::Prepared>,
}

pub struct Client {
    credentials: Credentials,
    transport: Arc<dyn Transport>,
    owner: Arc<dyn Owner>,
    control: RequestControl,
    state: Mutex<State>,
    /// Held while the session is being renewed: one renewal at a time.
    renewing: tokio::sync::Mutex<()>,
    /// What is remembered about emails between two looks at the mailbox; held while one runs.
    answers: tokio::sync::Mutex<emailed_answers::Memory>,
    filed: tokio::sync::Mutex<filing::Memory>,
}

/// x-pm-locale as Proton's clients send it: language_REGION of this computer.
fn locale_header() -> &'static str {
    static LOCALE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| locale_of(&sys_locale::get_locale().unwrap_or_default()));
    &LOCALE
}

fn locale_of(locale: &str) -> String {
    let locale = locale.split(['.', '@']).next().unwrap_or("");
    let mut pieces = locale.split(['-', '_']);
    let language = pieces.next().filter(|language| matches!(language.len(), 2 | 3) && language.bytes().all(|byte| byte.is_ascii_alphabetic())).unwrap_or("en").to_lowercase();
    let region = pieces.find(|piece| piece.len() == 2 && piece.bytes().all(|byte| byte.is_ascii_alphabetic()) || piece.len() == 3 && piece.bytes().all(|byte| byte.is_ascii_digit()));
    format!("{language}_{}", region.unwrap_or("US").to_uppercase())
}

pub(crate) fn refusal(what: &str, answer: &Answer) -> Error {
    let code = answer.data["Code"].as_i64();
    let reason = answer.data["Error"].as_str().unwrap_or("");
    Error::Api { status: answer.status, code, message: format!("{what} ({}): {reason}", answer.status).trim_end_matches([':', ' ']).to_string() }
}

impl Client {
    pub fn new(credentials: Credentials, transport: Arc<dyn Transport>, owner: Arc<dyn Owner>) -> Self {
        Client { credentials, transport, owner, control: RequestControl::new(), state: Mutex::default(), renewing: tokio::sync::Mutex::new(()), answers: Default::default(), filed: Default::default() }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn request_stats(&self) -> RequestStats {
        self.control.stats()
    }

    /// The current session, to resume it later.
    pub fn session(&self) -> Option<Session> {
        let state = self.state();
        let session = state.session.clone()?;
        Some(Session { key_password: state.key_password.clone(), password_mode: state.password_mode, ..session })
    }

    fn set_session(&self, session: Option<Session>) {
        let mut state = self.state();
        state.session = session;
        state.generation += 1;
    }

    fn account(&self) -> Result<Arc<Account>> {
        self.state().account.clone().ok_or_else(not_signed_in)
    }

    fn hand_over_session(&self) {
        if let Some(session) = self.session().filter(|session| !session.access_token.is_empty() && !session.refresh_token.is_empty()) {
            self.owner.session(&session);
        }
    }

    /// The headers of every request: the app's own name, and who is asking.
    fn headers(&self, session: Option<&Session>, with_body: bool) -> Vec<(&'static str, String)> {
        let mut headers = vec![
            ("User-Agent", self.credentials.identity.user_agent.clone()),
            ("Accept", "application/vnd.protonmail.v1+json".into()),
            ("x-pm-appversion", self.credentials.identity.app_version.clone()),
            ("x-pm-locale", locale_header().into()),
        ];
        if let Some(session) = session {
            headers.push(("x-pm-uid", session.uid.clone()));
            headers.push(("Authorization", format!("Bearer {}", session.access_token)));
        }
        if with_body {
            headers.push(("Content-Type", "application/json".into()));
        }
        headers
    }

    /// A request of the sign-in: never renewed, and never sent again after a slow-down (as in Proton's apps).
    async fn login_request(&self, path: &str, extra: Vec<(&'static str, String)>, body: Json) -> Result<Answer> {
        let mut headers = self.headers(None, true);
        headers.push(("X-Accept-ExtAcc", "true".into()));
        headers.extend(extra);
        let request = Request { method: "POST", url: format!("{MAIL_API}/{path}"), headers, body: Some(body), file: false };
        self.control.execute("POST", path, false, || self.transport.send(request.clone())).await
    }

    /// Every other request: a 401 renews the session once and the request is sent again.
    pub(crate) async fn send(&self, method: &'static str, path: &str, query: &[(&str, String)], body: Option<&Json>) -> Result<Answer> {
        // (The calendar settings answer on the calendar host only since 2026-12; the mail host says "Path not found".)
        let calendar = path.starts_with("calendar/") || path.starts_with("settings/calendar");
        self.send_to(if calendar { CALENDAR_API } else { MAIL_API }, method, path, query, body, false).await
    }

    async fn send_to(&self, host: &str, method: &'static str, path: &str, query: &[(&str, String)], body: Option<&Json>, file: bool) -> Result<Answer> {
        let mut url = format!("{host}/{path}");
        if !query.is_empty() {
            let query = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(query).finish();
            url = format!("{url}?{query}");
        }
        let mut renewed = false;
        loop {
            let generation = self.state().generation;
            let attempt = || {
                // (the session of this moment: a renewal may have happened while the request waited its turn)
                let session = self.state().session.clone();
                let url = url.clone();
                async move {
                    let session = session.ok_or_else(not_signed_in)?;
                    self.transport.send(Request { method, url, headers: self.headers(Some(&session), body.is_some()), body: body.cloned(), file }).await
                }
            };
            let answer = self.control.execute(method, path, true, attempt).await?;
            let renewable = self.state().session.as_ref().is_some_and(|session| !session.refresh_token.is_empty() && !session.access_token.is_empty());
            if answer.status != 401 || renewed || !renewable {
                return Ok(answer);
            }
            renewed = true;
            if !self.renew(generation).await? {
                return Err(Error::SessionExpired("Proton ended the session (its renewal was refused): sign in again.".into()));
            }
            self.control.note(|stats| stats.retries += 1);
        }
    }

    /// Proton's `api()`: the body of a good answer, an error for any other.
    pub async fn api(&self, method: &'static str, path: &str, query: &[(&str, String)], body: Option<&Json>) -> Result<Json> {
        good(method, self.send(method, path, query, body).await?)
    }

    /// The same on Proton Meet's host.
    pub(crate) async fn meet_api(&self, method: &'static str, path: &str, body: Option<&Json>) -> Result<Json> {
        good(method, self.send_to(MEET_API, method, path, &[], body, false).await?)
    }

    /// A file (an email's attachment, encrypted).
    pub(crate) async fn download(&self, path: &str) -> Result<Vec<u8>> {
        let answer = self.send_to(MAIL_API, "GET", path, &[], None, true).await?;
        let file = answer.file.clone();
        good("GET", answer).map(|_| file)
    }

    /// Renews the session that was current at `generation`, unless somebody else has by now. False when Proton
    /// refuses: the session has ended.
    async fn renew(&self, generation: u64) -> Result<bool> {
        let _one_at_a_time = self.renewing.lock().await;
        let session = {
            let state = self.state();
            if state.refused == Some(generation) {
                return Ok(false);
            }
            if state.generation != generation {
                return Ok(state.session.is_some());
            }
            let Some(session) = state.session.clone() else { return Ok(false) };
            session
        };
        let mut headers = self.headers(None, true);
        headers.push(("x-pm-uid", session.uid.clone()));
        let body = json!({
            "UID": session.uid, "RefreshToken": session.refresh_token, "ResponseType": "token", "GrantType": "refresh_token",
            "RedirectURI": "https://protonmail.ch", "State": uuid::Uuid::new_v4().to_string()
        });
        let request = Request { method: "POST", url: format!("{MAIL_API}/auth/v4/refresh"), headers, body: Some(body), file: false };
        let answer = self.control.execute("POST", "auth/v4/refresh", true, || self.transport.send(request.clone())).await?;
        let text = |field: &str| answer.data[field].as_str().filter(|text| !text.is_empty()).map(str::to_string);
        let access_token = text("AccessToken").filter(|_| answer.status == 200);
        {
            let mut state = self.state();
            let Some(access_token) = access_token else {
                log::warn!("[session] renewal refused ({}{})", answer.status, answer.data["Code"].as_i64().map(|code| format!(", code {code}")).unwrap_or_default());
                state.refused = Some(generation);
                return Ok(false);
            };
            if state.generation != generation {
                return Ok(false); // signed out (or signed in anew) meanwhile: this renewal is nobody's
            }
            state.session = Some(Session { access_token, refresh_token: text("RefreshToken").unwrap_or(session.refresh_token), uid: text("UID").unwrap_or(session.uid), ..session });
            state.generation += 1;
        }
        self.control.note(|stats| stats.session_renewals += 1);
        log::info!("[session] access renewed");
        self.hand_over_session();
        Ok(true)
    }

    /// Ends the session at Proton, so that a saved copy of it is of no use any more. As well as possible: a failure
    /// (no connection) is only logged.
    pub async fn sign_out(&self) {
        if self.state().session.is_some() {
            match self.send("DELETE", "core/v4/auth", &[], None).await {
                Ok(answer) if answer.status == 200 => {}
                Ok(answer) => log::warn!("[session] ending the session at Proton was refused ({})", answer.status),
                Err(error) => log::warn!("[session] could not end the session at Proton: {error}"),
            }
        }
        self.set_session(None);
    }
}

/// The body of a good answer.
fn good(method: &str, answer: Answer) -> Result<Json> {
    let code = answer.data["Code"].as_i64();
    if !(200..300).contains(&answer.status) || code.is_some_and(|code| code != 1000 && code != 1001) {
        let message = answer.data["Error"].as_str().filter(|text| !text.is_empty()).map_or_else(|| format!("Proton API {method} failed ({})", answer.status), str::to_string);
        return Err(Error::Api { status: answer.status, code, message });
    }
    Ok(answer.data)
}

fn not_signed_in() -> Error {
    Error::Other("Not signed in to Proton.".into())
}

/// Proton's wish to see a person, when that is what its answer says.
fn human_verification(data: &Json) -> Option<Error> {
    let details = &data["Details"];
    let text = |field: &str| details[field].as_str().map(str::to_string);
    let token = text("HumanVerificationToken").filter(|token| !token.is_empty())?;
    let methods: Vec<String> = details["HumanVerificationMethods"].as_array().into_iter().flatten().filter_map(|method| Some(method.as_str()?.to_string())).collect();
    Some(Error::HumanVerification(Box::new(HumanVerification {
        token,
        token_type: methods.first().cloned(),
        methods,
        title: text("Title"),
        description: text("Description"),
        web_url: text("WebUrl"),
        expires_at: details["ExpiresAt"].as_i64(),
    })))
}
