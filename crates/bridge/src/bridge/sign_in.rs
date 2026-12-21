//! Signing in and out: the saved session at the start, a CAPTCHA, an authenticator code or the mailbox password, and
//! signing in again when Proton ended the session.

use std::sync::atomic::{AtomicU64, Ordering};

use proton_calendar::{error::HumanVerification, time::MINUTE};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use super::{Bridge, Health, SignInOwner, Text};
use crate::{
    mirror::Keep,
    notices::Page,
    now_ms,
    proton::{Error, Kind, Result, SignIn},
    schedule::PassKind,
    secrets::{Credentials, SavedSession},
    t, tn,
};

/// A sign-in waits this long for an answer.
const PROMPT_MS: i64 = 10 * MINUTE;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PromptKind {
    SecondFactor,
    MailboxPassword,
}

/// What Proton asks for during a sign-in, for the Setup page.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignInPrompt {
    pub kind: PromptKind,
    /// An authenticator code is accepted; a security key is registered.
    pub totp: bool,
    pub security_key: bool,
    /// The answer before was refused.
    pub wrong: bool,
    /// Not from the form: at the start, or when Proton ended the session.
    pub background: bool,
    pub expires_at: i64,
}

#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PromptAnswer {
    Code(String),
    MailboxPassword(String),
}

pub(super) struct Prompt {
    pub view: SignInPrompt,
    answer: oneshot::Sender<Option<PromptAnswer>>,
    /// The sign-in it belongs to.
    owner: u64,
}

/// Why a prompt ended without an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ending {
    Cancelled,
    TimedOut,
}

pub(super) fn signed_out_meanwhile() -> Error {
    Error::new(Kind::SignedOutMeanwhile, "Signed out meanwhile.")
}

impl Bridge {
    /// Opens the local copy and signs in with what was saved.
    pub async fn initialize(&self) {
        self.scoped(async {
            self.restore().await;
            self.state().starting = false;
            self.changed();
        }).await;
    }

    async fn restore(&self) {
        let old = self.config.take_old_password();
        let password = self.secrets.ensure_caldav_password(old);
        self.state().caldav_password = Some(password);
        self.open_mirror();

        let Some(credentials) = self.secrets.credentials() else {
            if self.secrets.is_unreadable() {
                self.set_health(Health::Error, Text::new(|| t!("macOS did not let the app read your saved login (Keychain). Quit and reopen the app and choose \"Always Allow\" when macOS asks.")));
            }
            return;
        };
        self.state().known_username = Some(credentials.username.clone()).filter(|name| !name.is_empty());
        let saved = self.secrets.session();
        if saved.as_ref().is_some_and(|saved| saved.identity.as_deref() != Some("own")) {
            log::info!("[proton] the saved session was opened under a former identity; it is not resumed");
        }
        let saved = saved.filter(|saved| saved.username == credentials.username && saved.identity.as_deref() == Some("own"));
        let Err(error) = self.sign_in(credentials.clone(), false, None, saved).await else { return };
        if error.kind == Kind::SignedOutMeanwhile {
            return;
        }
        if error.kind == Kind::AppVersion {
            self.note_app_version_refused(&error.message);
        }
        if self.wait_to_sign_in(&error, &credentials).await {
            return;
        }
        // (A CAPTCHA: the status says so already.)
        if self.state().verification.is_none() {
            self.set_health(Health::Error, error.message);
        }
    }

    /// Whether this sign-in is to be tried again by itself: once a slow-down is over, or once Proton can be reached (no
    /// network yet at login, a VPN, trouble at Proton's end).
    pub(super) async fn wait_to_sign_in(&self, error: &Error, credentials: &Credentials) -> bool {
        if self.proton.is_signed_in() {
            return false;
        }
        if error.retry_at().is_some() {
            self.note_slow_down(error);
            let until = self.state().paused_until;
            self.sign_in_when_reachable(credentials.clone(), super::connection::slow_down_text(until).into());
            return true;
        }
        if error.kind == Kind::ServerTrouble || self.failed_for_lack_of_connection(error).await {
            self.sign_in_when_reachable(credentials.clone(), Text::new(|| t!("No connection to Proton. Signing in as soon as it can be reached.")));
            return true;
        }
        false
    }

    async fn failed_for_lack_of_connection(&self, error: &Error) -> bool {
        {
            let state = self.state();
            if state.verification.is_some() || state.signing_out {
                return false;
            }
        }
        error.kind == Kind::NoAnswer || !self.ping.reachable().await
    }

    /// The local copy, encrypted with a key kept with the saved login. When that cannot be read, the file is left as it is
    /// ("Always Allow" brings it back), and this run works on a copy in memory that the first sync fills.
    fn open_mirror(&self) {
        let in_memory = |why: &str, notify: bool| {
            log::warn!("[mirror] {why}: the local copy on disk is left as it is; this run keeps one in memory");
            if let Err(error) = self.mirror.open(Keep::InMemory) {
                log::error!("[mirror] {error}");
            }
            self.state().local_copy_note = Some(t!("The local copy of your calendars is kept in memory this run ({why}). Everything works, but the copy is rebuilt from Proton at every start until this is solved.", why = why));
            if notify {
                let mut sentence = why.to_string();
                sentence[..1].make_ascii_uppercase();
                self.notify_about("mirror:memory", t!("Local copy in memory only"), t!("{why}. The bridge works, and tries again at the next start.", why = sentence), Page::Overview);
            }
        };
        if self.secrets.is_unreadable() {
            return in_memory("the saved login (with the key of the local copy) cannot be read", false);
        }
        let (key, saved) = self.secrets.ensure_mirror_key();
        if !saved {
            return in_memory("the key of the local copy cannot be saved (Keychain refused)", true);
        }
        match self.mirror.open(Keep::Encrypted(&key)) {
            Err(error) => {
                // (e.g. the disk is full while converting: the old file is still there for the next start)
                self.mirror.close();
                return in_memory(&format!("the local copy could not be opened ({error})"), true);
            }
            Ok(opened) => {
                if opened.converted {
                    log::info!("[mirror] the local copy of the calendars is encrypted now (converted in place)");
                }
                if opened.discarded_damaged {
                    log::warn!("[mirror] the unencrypted local copy from before was damaged: deleted, a new encrypted one is filled by the next sync");
                }
                if let Some(aside) = opened.replaced_by {
                    log::warn!("[mirror] the local copy could not be opened with its key, or is damaged; set aside as {aside}, a new one is filled by the next sync");
                }
            }
        }
        self.load_pending();
        let waiting = self.pending_changes(None);
        if waiting > 0 {
            log::info!("[outbox] {waiting} change(s) from Calendar.app still wait for Proton");
        }
    }

    pub fn shutdown(&self) {
        self.stop_polling();
        self.mirror.close();
    }

    /// Signs in and syncs everything. `by_you`: from the form, not with the saved login in the background.
    pub async fn sign_in(&self, credentials: Credentials, by_you: bool, solved: Option<(String, String)>, saved: Option<SavedSession>) -> Result<()> {
        static NUMBER: AtomicU64 = AtomicU64::new(1);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let session_at_start = self.state().session;
        if credentials.password.is_empty() && saved.is_none() {
            let message = || t!("Proton ended the session. Sign in again on the Setup page.");
            self.set_health(Health::Error, Text::new(message));
            return Err(Error::new(Kind::SessionExpired, message()));
        }
        if by_you {
            self.stop_waiting_to_sign_in();
        }
        self.state().verified = false;
        self.set_health(Health::Connecting, Text::new(|| t!("Connecting to Proton…")));
        let verification = solved.or_else(|| {
            let state = self.state();
            let challenge = state.verification.as_ref().filter(|_| state.verification_for.as_ref() == Some(&credentials))?;
            Some((challenge.token.clone(), challenge.token_type.clone()?))
        });
        // Since 0.45 a password is not kept: Proton asks for a CAPTCHA with it anyway.
        let with_password = !credentials.password.is_empty() && saved.is_none();
        let owner = SignInOwner { bridge: self.me.clone(), session_at_start, number, username: credentials.username.clone(), background: !by_you };
        let wanted = SignIn {
            credentials: credentials.clone(),
            session: saved.map(|saved| saved.session).filter(|_| verification.is_none()),
            verification,
            owner: std::sync::Arc::new(owner),
            app_version: if self.app_version.is_empty() { "0".into() } else { self.app_version.clone() },
        };
        let signed_in = self.proton.sign_in(wanted).await;
        self.end_prompt(None, Some(number));
        let signed_in = match signed_in {
            Ok(generation) if { let state = self.state(); state.session != session_at_start || state.signing_out } => {
                // You signed out while this ran: only this sign-in is ended, never one of yours since.
                self.proton.sign_out(true, Some(generation)).await;
                Err(signed_out_meanwhile())
            }
            other => other,
        };
        if let Err(error) = signed_in {
            return Err(self.failed_sign_in(error, credentials));
        }
        {
            let mut state = self.state();
            (state.paused_until, state.paused_for) = (0, None);
            (state.verification, state.verification_for) = (None, None);
        }
        if let Some(stats) = self.proton.request_stats() {
            log::info!("[proton] {}", if stats.resumed_session { "resumed the saved session (no password sign-in)" } else { "signed in with the password" });
        }
        self.stop_waiting_to_sign_in();
        let username = Some(credentials.username.clone()).filter(|name| !name.is_empty()).or_else(|| self.proton.username());
        if username.is_some() {
            self.state().known_username = username;
        }
        if by_you {
            self.secrets.set_credentials(Some(if with_password { Credentials { password: String::new(), ..credentials } } else { credentials }));
        }
        if let Some(account) = &self.account {
            account.siblings.signed_in();
        }
        self.refresh_addresses();
        let session = {
            let mut state = self.state();
            state.busy.clear(); // (what Proton would not share before may be shared now)
            state.session
        };
        let synced = self.sync_now(PassKind::Login, true).await;
        // Also when that first pass fails, the regular syncs go on. Not if you signed out meanwhile.
        let health = {
            let state = self.state();
            (state.session == session && !state.signing_out).then_some(state.health)
        };
        if health.is_some() {
            self.start_polling();
        }
        synced?;
        // The pass's own verdict ("sync failed for …") stays.
        if health.is_some_and(|health| !matches!(health, Health::Healthy | Health::Error)) {
            self.set_health(Health::Healthy, Text::new(|| t!("Bridge connected")));
        }
        Ok(())
    }

    fn failed_sign_in(&self, error: Error, credentials: Credentials) -> Error {
        if let Kind::Verification(challenge) = error.kind {
            {
                let mut state = self.state();
                (state.verification, state.verification_for) = (Some(*challenge), Some(credentials));
            }
            self.set_health(Health::Connecting, Text::new(|| t!("Additional verification required to finish signing in.")));
            return Error::other(t!("Proton requested additional verification for this sign-in attempt."));
        }
        if error.kind == Kind::SignedOutMeanwhile {
            return error;
        }
        // A prompt given up or not answered: that is what to say.
        let ending = self.state().prompt_ending.take();
        let error = match (ending, &error.kind) {
            (Some(Ending::TimedOut), Kind::SecondFactor) => error.reworded(t!("Signing in was not finished in time (Proton asked for your authenticator code).")),
            (Some(Ending::TimedOut), Kind::MailboxPassword) => error.reworded(t!("Signing in was not finished in time (Proton asked for your mailbox password).")),
            (Some(Ending::Cancelled), Kind::SecondFactor) => error.reworded(t!("Signing in was cancelled (Proton asked for your authenticator code).")),
            (Some(Ending::Cancelled), Kind::MailboxPassword) => error.reworded(t!("Signing in was cancelled (Proton asked for your mailbox password).")),
            _ => error,
        };
        self.set_health(Health::Error, error.message.clone());
        error
    }

    /// Ends the session, and forgets the saved login, the local copy and the changes that wait.
    pub async fn sign_out(&self) {
        let waiting = self.pending_changes(None);
        if waiting > 0 {
            log::warn!("[outbox] signing out: {waiting} change(s) that waited for Proton are dropped");
            let body = tn!("{count} change made while Proton could not be reached was dropped at sign-out.", "{count} changes made while Proton could not be reached were dropped at sign-out.", waiting);
            self.notify_about("outbox-dropped", t!("Changes not sent"), body, Page::Overview);
        }
        {
            let mut state = self.state();
            state.session += 1;
            state.signing_out = true;
        }
        self.stop_polling();
        // Nothing may write to the local copy once it is cleared: the queue stops, and running work ends first.
        let running = {
            let mut state = self.state();
            state.queue.clear();
            state.outbox_timer.stop();
            (state.pass.clone(), state.queue_runner.clone(), state.flush.clone())
        };
        if let Some(pass) = running.0 {
            let _ = pass.await;
        }
        for work in [running.1, running.2].into_iter().flatten() {
            work.await;
        }
        self.end_prompt(None, None);
        self.proton.sign_out(true, None).await;
        self.secrets.set_credentials(None);
        if let Err(error) = self.mirror.clear() {
            log::warn!("[mirror] the local copy could not be cleared: {error}");
        }
        {
            // (What an account keeps when signed out: its CalDAV password, what apps were seen, the last messages.)
            let mut state = self.state();
            let old = std::mem::take(&mut *state);
            *state = super::State {
                message: old.message,
                health: old.health,
                caldav_password: old.caldav_password,
                local_copy_note: old.local_copy_note,
                login_trouble: old.login_trouble,
                apps_seen: old.apps_seen,
                other_app_name: old.other_app_name,
                session: old.session,
                recovery: old.recovery,
                outage_check: old.outage_check,
                known_username: old.known_username,
                passes_started: old.passes_started,
                listing_successes: old.listing_successes,
                last_activity_at: old.last_activity_at,
                recent_errors: old.recent_errors,
                recent_emails: old.recent_emails,
                logging_timer: old.logging_timer,
                change_timer: old.change_timer,
                mailbox_due: true,
                ..Default::default()
            };
        }
        self.set_health(Health::Disconnected, Text::default());
    }

    // ── A CAPTCHA ──────────────────────────────────────────────────────────────

    pub fn pending_verification(&self) -> Option<HumanVerification> {
        self.state().verification.clone()
    }

    /// Goes on with the sign-in Proton wanted to see a person for. `solved`: the CAPTCHA's token and kind.
    pub async fn complete_verification(&self, solved: Option<(String, String)>) -> Result<()> {
        let (challenge, credentials) = {
            let state = self.state();
            state.verification.clone().zip(state.verification_for.clone())
        }.ok_or_else(|| Error::other(t!("There is no pending verification challenge to complete.")))?;
        let solved = solved.unwrap_or_else(|| (challenge.token, challenge.token_type.unwrap_or_else(|| "captcha".into())));
        match self.sign_in(credentials, true, Some(solved), None).await {
            Err(error) if error.kind == Kind::SignedOutMeanwhile => Ok(()),
            result => result,
        }
    }

    pub fn cancel_verification(&self) {
        {
            let mut state = self.state();
            (state.verification, state.verification_for) = (None, None);
        }
        if !self.proton.is_signed_in() {
            self.set_health(Health::Disconnected, Text::default());
        }
    }

    // ── A code, or the mailbox password ────────────────────────────────────────

    /// Shows a prompt on the Setup page and waits for its answer. `None`: cancelled, or nobody answered in time.
    pub(super) async fn prompt(&self, owner: u64, kind: PromptKind, totp: bool, security_key: bool, wrong: bool, background: bool) -> Option<PromptAnswer> {
        self.end_prompt(None, None);
        let (answer, answered) = oneshot::channel();
        {
            let mut state = self.state();
            state.prompt_ending = None;
            state.prompt = Some(Prompt { view: SignInPrompt { kind, totp, security_key, wrong, background, expires_at: now_ms() + PROMPT_MS }, answer, owner });
        }
        let asks = move || match kind {
            PromptKind::SecondFactor => t!("Proton asks for your authenticator code."),
            PromptKind::MailboxPassword => t!("Proton asks for your mailbox password."),
        };
        self.set_health(Health::Connecting, Text::new(asks));
        if background && !wrong {
            let (key, title) = match kind {
                PromptKind::SecondFactor => ("sign-in:second-factor", t!("Proton asks for your authenticator code")),
                PromptKind::MailboxPassword => ("sign-in:mailbox-password", t!("Proton asks for your mailbox password")),
            };
            self.notify_about(key, title, t!("Open the bridge to finish signing in. Syncing waits until then."), Page::Setup);
        }
        self.changed();
        match tokio::time::timeout(std::time::Duration::from_millis(PROMPT_MS as u64), answered).await {
            Ok(answer) => answer.ok().flatten(),
            Err(_) => {
                if self.state().prompt.as_ref().is_some_and(|prompt| prompt.owner == owner) {
                    self.prompt_over();
                }
                None
            }
        }
    }

    /// Nobody answered in time.
    pub(super) fn prompt_over(&self) {
        log::info!("[proton] the sign-in prompt was not answered in time");
        self.state().prompt_ending = Some(Ending::TimedOut);
        self.end_prompt(None, None);
    }

    /// Ends the prompt with an answer, or without. `owner`: only that sign-in's.
    fn end_prompt(&self, answer: Option<PromptAnswer>, owner: Option<u64>) {
        let prompt = {
            let mut state = self.state();
            if owner.is_some_and(|owner| state.prompt.as_ref().is_some_and(|prompt| prompt.owner != owner)) {
                return;
            }
            state.prompt.take()
        };
        if let Some(prompt) = prompt {
            let _ = prompt.answer.send(answer);
            self.changed();
        }
    }

    pub fn answer_prompt(&self, answer: PromptAnswer) -> Result<()> {
        if self.state().prompt.is_none() {
            return Err(Error::other(t!("Proton is not asking for anything right now.")));
        }
        let answer = match answer {
            PromptAnswer::Code(code) => {
                // Six digits, or one of Proton's recovery codes.
                let code: String = code.split_whitespace().collect();
                if !(6..=8).contains(&code.len()) || !code.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
                    return Err(Error::other(t!("Enter the 6-digit code from your authenticator app (or an 8-character recovery code).")));
                }
                PromptAnswer::Code(code)
            }
            PromptAnswer::MailboxPassword(password) if password.is_empty() => return Err(Error::other(t!("Enter your mailbox password."))),
            password => password,
        };
        self.end_prompt(Some(answer), None);
        Ok(())
    }

    pub fn cancel_prompt(&self) {
        {
            let mut state = self.state();
            if state.prompt.is_some() {
                state.prompt_ending = Some(Ending::Cancelled);
            }
        }
        self.end_prompt(None, None);
    }
}
