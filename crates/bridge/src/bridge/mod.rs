//! One account's bridge: its session, local copy, queue of syncs, outbox and status. Split by what it does:
//! `sign_in`, `passes` (syncing from Proton), `connection` (Proton gone, busy or refusing), `saves` and `meetings` (changes
//! from calendar apps), `rooms` (video links), `outbox` (changes that wait), `calendars`, `people` (contacts,
//! availability), `mailbox` (emails about meetings), `view` (what the window shows).
//!
//! Nothing here holds the state's lock across an await, and nothing a calendar app waits for depends on its connection:
//! work that must finish runs in tasks of its own.
//!
//! Upstream: src/main/bridge-service.ts.

mod calendars;
mod connection;
mod mailbox;
mod meetings;
mod outbox;
mod passes;
mod people;
mod rooms;
mod saves;
mod sign_in;
#[cfg(feature = "suites")]
pub mod suites;
mod view;

use std::{
    collections::{HashMap, HashSet, VecDeque},
    future::Future,
    path::Path,
    sync::{Arc, Mutex, MutexGuard, RwLock, Weak},
    time::Duration,
};

use futures_util::{FutureExt, future::{BoxFuture, Shared}};
use indexmap::{IndexMap, IndexSet};
use proton_calendar::{Owner, client::EmailPolicy, error::HumanVerification, video::Conference};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use tokio::task::AbortHandle;

pub use people::{Busy, BusyTimes};
pub use saves::{Put, Saved};
pub use sign_in::{PromptAnswer, SignInPrompt};
pub use view::{HOST, PROFILE_IDENTIFIER};

use crate::{
    apps::{AppKind, CalendarApp},
    config::{Config, ConfigStore, DetailedLogging, EmailMode},
    digest::same,
    ics::sha256,
    keychain::SafeStorage,
    logs::{self, AccountContext, in_account, in_account_sync, set_detailed_logging, without_addresses},
    mirror::Mirror,
    notices::{Notice, Page},
    now_ms,
    proton::{Ping, Proton, Result},
    schedule::Trouble,
    secrets::{Credentials, SecretStore},
    t,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Health {
    #[default]
    Disconnected,
    Connecting,
    Syncing,
    Healthy,
    Error,
}

/// A status text that follows the language when that changes.
#[derive(Clone)]
pub struct Text(Arc<dyn Fn() -> String + Send + Sync>);

impl Text {
    pub fn new(text: impl Fn() -> String + Send + Sync + 'static) -> Self {
        Text(Arc::new(text))
    }

    pub fn say(&self) -> String {
        (self.0)()
    }
}
impl From<String> for Text {
    fn from(text: String) -> Self {
        Text::new(move || text.clone())
    }
}
impl Default for Text {
    fn default() -> Self {
        Text::new(|| t!("Signed out"))
    }
}

/// What the bridge needs of the app around it.
pub trait Host: Send + Sync {
    /// Something the window or the menu shows changed.
    fn changed(&self) {}
    fn notify(&self, _notice: Notice) {}
    /// Starts the app with the system, or not any more.
    fn set_open_at_login(&self, _on: bool) -> std::result::Result<(), String> {
        Ok(())
    }
    #[cfg(feature = "suites")]
    fn suite_sync(&self, _kind: crate::schedule::PassKind, _own: bool) -> bool {
        false
    }
    /// What to say under that switch when the system disagrees.
    fn login_item_note(&self) -> Option<String> {
        None
    }
}

/// An app without a window.
pub struct NoHost;
impl Host for NoHost {}

/// How a calendar app signs in to the bridge.
#[derive(Debug, Clone)]
pub enum Login {
    Password { username: String, password: String },
    /// A Digest answer, which the server compared with the password already.
    Checked { username: String, right: bool },
}

/// What the accounts around it say about this one.
pub trait Siblings: Send + Sync {
    /// Its name in Calendar.app.
    fn account_name(&self) -> String;
    /// The address to show with notifications, while there are several accounts.
    fn label_for_notifications(&self) -> Option<String>;
    /// Proton accepted the login, before the first sync: a new account joins the list here.
    fn signed_in(&self);
}

#[derive(Clone)]
pub struct AccountOptions {
    pub id: String,
    /// The identity of its Calendar.app profile.
    pub profile_identifier: String,
    pub siblings: Arc<dyn Siblings>,
}

pub struct Options {
    pub config: ConfigStore,
    pub storage: Box<dyn SafeStorage>,
    pub proton: Arc<dyn Proton>,
    pub ping: Arc<dyn Ping>,
    pub host: Arc<dyn Host>,
    pub account: Option<AccountOptions>,
    pub app_version: String,
}

/// A task that others can wait for; it goes on when nobody does.
type Running<T> = Shared<BoxFuture<'static, T>>;

/// A timer, gone with whoever forgets it.
#[derive(Default)]
struct Timer(Option<AbortHandle>);

impl Timer {
    fn stop(&mut self) {
        if let Some(task) = self.0.take() {
            task.abort();
        }
    }

    fn is_set(&self) -> bool {
        self.0.is_some()
    }
}
impl Drop for Timer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// One at a time for each key, in the order they come.
#[derive(Default)]
struct Locks(Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>);

impl Locks {
    async fn lock(&self, key: &str) -> tokio::sync::OwnedMutexGuard<()> {
        let lock = {
            let mut locks = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            locks.retain(|_, lock| Arc::strong_count(lock) > 1);
            locks.entry(key.into()).or_default().clone()
        };
        lock.lock_owned().await
    }
}

#[derive(Debug, Clone)]
struct Job {
    calendar_id: String,
    /// Asked for by a click in the window (which can take it back).
    manual: bool,
    clears_warnings: bool,
    /// List the calendar and compare; otherwise only what its feed reports.
    full: bool,
}

/// Proton cannot be reached. Time asleep does not count.
#[derive(Debug, Clone)]
struct Outage {
    awake_ms: i64,
    last_check_at: i64,
    notified: bool,
}

/// Proton answers, but refuses the list of calendars.
#[derive(Debug, Clone)]
struct RefusedPasses {
    count: u32,
    since: i64,
    notified: bool,
}

/// A calendar app signs in with a wrong password.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LoginTrouble {
    since: i64,
    last_at: i64,
    attempts: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    app: Option<String>,
}

/// A calendar app's request that could not be served.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestError {
    pub at: i64,
    pub method: String,
    pub path: String,
    pub status: u16,
    pub message: String,
    /// Saved all the same, only not for everyone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub partial: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct SyncStats {
    total_events: usize,
    synced_events: usize,
    failed_events: usize,
    last_direction: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PassSummary {
    pub at: i64,
    pub seconds: f64,
    pub requests: u64,
    /// "full": every calendar listed and compared; "changes": only what Proton's feeds reported.
    pub kind: &'static str,
    /// Rows created, changed or deleted.
    pub changes: usize,
    pub decrypted: u64,
}

/// A version a sync replaced: a calendar app may still hold it.
#[derive(Debug, Clone)]
struct Replaced {
    etag: String,
    ics: String,
    at: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct EmailsStatus {
    at: i64,
    moved: usize,
    would_move: usize,
    waiting: usize,
    left: usize,
    destination: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    problem: Option<String>,
}

#[derive(Default)]
struct State {
    health: Health,
    message: Text,
    /// Restoring the saved login; blue in the menu, not "signed out".
    starting: bool,
    /// A pass went through since this run's sign-in.
    verified: bool,
    last_successful_sync_at: Option<i64>,
    last_attempted_sync_at: Option<i64>,
    caldav_password: Option<String>,
    /// Why the local copy is only in memory in this run.
    local_copy_note: Option<String>,
    login_trouble: Option<LoginTrouble>,
    /// When each kind of app last signed in during this run, and when that was saved.
    apps_seen: HashMap<AppKind, (i64, i64)>,
    other_app_name: Option<String>,

    /// Counts sign-outs: work begun before one must not go on after it.
    session: u64,
    signing_out: bool,
    known_username: Option<String>,
    verification: Option<HumanVerification>,
    verification_for: Option<Credentials>,
    prompt: Option<sign_in::Prompt>,
    prompt_ending: Option<sign_in::Ending>,
    /// Proton could not be reached at the start: signing in once it answers.
    waiting_sign_in: Option<Credentials>,
    sign_in_retrying: bool,
    sign_in_timer: Timer,
    recovery: Option<Running<()>>,

    addresses: Vec<String>,
    active_addresses: Vec<String>,
    /// Uid of the Proton event → its UID there (the local copy keeps the UID an app gave it).
    proton_uids: IndexMap<String, String>,

    pass: Option<Running<Result<()>>>,
    passes_started: u64,
    passes_at_wake: u64,
    syncing_after_wake: bool,
    queue: VecDeque<Job>,
    job: Option<Job>,
    queue_runner: Option<Running<()>>,
    polling: bool,
    sync_timer: Timer,
    midnight_timer: Timer,
    resume_timer: Timer,
    next_sync_at: Option<i64>,
    /// Passes stay frequent for a while after something happened.
    last_activity_at: i64,
    holidays_synced_on: Option<String>,
    /// The day of the last complete full pass, and when it was.
    full_pass_day: Option<String>,
    last_full_pass_at: Option<i64>,
    account_cursor: Option<String>,
    sync_stats: SyncStats,
    pass_changes: usize,
    pass_history: Vec<PassSummary>,
    /// Calendars Proton listed last.
    active_calendars: Option<HashSet<String>>,
    /// Red and yellow dots.
    calendar_errors: IndexMap<String, Trouble>,
    calendar_warnings: IndexMap<String, Trouble>,
    connection_error: Option<Trouble>,

    outage: Option<Outage>,
    outage_check: Option<Running<()>>,
    connectivity_timer: Timer,
    refused_passes: Option<RefusedPasses>,
    listing_successes: u64,
    /// No pass, no change before this time; `paused_for`: why, when it is not a slow-down.
    paused_until: i64,
    paused_for: Option<String>,
    app_version_notified: bool,

    recent_errors: VecDeque<RequestError>,
    failed_change_notified_at: HashMap<String, i64>,
    /// Meetings an app just tried to move to another calendar.
    refused_moves: HashMap<String, i64>,
    replaced_versions: HashMap<(String, String), Vec<Replaced>>,
    /// Rooms made for saves that may come again, by (calendar, UID, provider).
    made_rooms: IndexMap<(String, String, u8), (i64, Conference)>,

    /// Calendars → UIDs whose change waits for Proton.
    pending: HashMap<String, IndexSet<String>>,
    /// Those being sent right now: a re-read of Proton's version may land meanwhile.
    replaying: HashSet<(String, String)>,
    /// Calendars whose yellow dot is the outbox's.
    outbox_warned: HashSet<String>,
    flush: Option<Running<()>>,
    outbox_timer: Timer,
    /// A calendar's change still on its way after it went to the outbox.
    late_changes: HashMap<String, Running<()>>,

    contacts: Option<(i64, Vec<(String, String)>)>,
    contacts_refresh: Option<Running<()>>,
    busy: IndexMap<String, people::Known>,
    busy_lookups: HashMap<String, Running<()>>,
    own_busy: Option<people::OwnBusy>,

    recent_emails: VecDeque<Json>,
    mailbox_due: bool,
    answers_dry_run: Option<(String, i64)>,
    answers_looked_back_at: i64,
    answers_look_back_from: Option<i64>,
    /// Meetings (Proton UIDs) changed since the last look at the Inbox, and those deleted from your calendars (when).
    emails_changed: IndexSet<String>,
    emails_gone: IndexMap<String, i64>,
    emails_status: Option<EmailsStatus>,
    emails_moved: usize,
    emails_problem: Option<String>,

    change_timer: Timer,
    logging_timer: Timer,
    /// A calendar unticked just now: its copy is being cleared.
    clearing: Option<Running<()>>,
}

/// How long things take; tests make them shorter.
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    /// After waking up the network needs a moment; then Proton's ping is tried every so often.
    pub resume_delay_ms: i64,
    pub resume_retry_ms: i64,
    /// A calendar's new name waits this long for Proton's answer: Calendar.app gives up on a slow one.
    pub appearance_answer_ms: i64,
}

impl Default for Pace {
    fn default() -> Self {
        Pace { resume_delay_ms: 5000, resume_retry_ms: 5000, appearance_answer_ms: 5000 }
    }
}

pub struct Bridge {
    me: Weak<Bridge>,
    config: ConfigStore,
    secrets: SecretStore,
    mirror: Mirror,
    proton: Arc<dyn Proton>,
    ping: Arc<dyn Ping>,
    host: Arc<dyn Host>,
    account: Option<AccountOptions>,
    app_version: String,
    pace: RwLock<Pace>,
    state: Mutex<State>,
    /// Saves of one event, syncs of one calendar, and listing the calendars: one at a time.
    event_locks: Locks,
    /// The sends started in the background, for the suites to wait for.
    #[cfg(feature = "suites")]
    suite_flushes: Mutex<Vec<tokio::task::JoinHandle<()>>>,
    calendar_locks: Locks,
    listing: tokio::sync::Mutex<()>,
}

/// One calendar's change of name or colour, among the events of the outbox.
const APPEARANCE_UID: &str = "\0calendar-appearance";

fn event_lock(slug: &str, uid: &str) -> String {
    format!("{slug}\0{uid}")
}

impl Bridge {
    pub fn new(dir: &Path, options: Options) -> Arc<Self> {
        let bridge = Arc::new_cyclic(|me| Bridge {
            me: me.clone(),
            config: options.config,
            secrets: SecretStore::new(dir, options.storage),
            mirror: Mirror::new(dir),
            proton: options.proton,
            ping: options.ping,
            host: options.host,
            account: options.account,
            app_version: options.app_version,
            pace: RwLock::default(),
            state: Mutex::new(State { starting: true, last_activity_at: now_ms(), mailbox_due: true, ..Default::default() }),
            event_locks: Locks::default(),
            #[cfg(feature = "suites")]
            suite_flushes: Mutex::default(),
            calendar_locks: Locks::default(),
            listing: tokio::sync::Mutex::default(),
        });
        bridge.apply_invitation_policy();
        bridge.apply_detailed_logging();
        bridge
    }

    #[cfg_attr(feature = "suites", track_caller)]
    fn state(&self) -> MutexGuard<'_, State> {
        #[cfg(feature = "suites")]
        {
            // (a lock taken twice would hang without a word)
            let since = std::time::Instant::now();
            while matches!(self.state.try_lock(), Err(std::sync::TryLockError::WouldBlock)) {
                assert!(since.elapsed() < Duration::from_secs(5), "the state is locked for too long");
                std::thread::sleep(Duration::from_micros(50));
            }
        }
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn pace(&self) -> Pace {
        *self.pace.read().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn account_id(&self) -> Option<&str> {
        self.account.as_ref().map(|account| account.id.as_str())
    }

    /// Whose lines these are, for the log.
    pub fn context(&self) -> Option<AccountContext> {
        let me = self.me.clone();
        self.account.as_ref().map(|account| AccountContext { id: account.id.clone(), label: Arc::new(move || me.upgrade()?.label_for_log()) })
    }

    /// Runs something as this account's: its log lines carry the account's tag.
    pub fn scoped<F: Future>(&self, run: F) -> impl Future<Output = F::Output> + use<F> {
        in_account(self.context(), run)
    }

    pub fn scoped_sync<T>(&self, run: impl FnOnce() -> T) -> T {
        in_account_sync(self.context(), run)
    }

    /// Starts work that goes on whoever waits for it.
    fn start<T: Clone + Send + Sync + 'static>(&self, or_else: T, run: impl Future<Output = T> + Send + 'static) -> Running<T> {
        let task = tokio::spawn(self.scoped(run));
        async move { task.await.unwrap_or(or_else) }.boxed().shared()
    }

    fn in_background(&self, run: impl Future<Output = ()> + Send + 'static) {
        tokio::spawn(self.scoped(run));
    }

    /// `run` gets the bridge, if it still exists then.
    fn after<F: Future<Output = ()> + Send + 'static>(&self, ms: i64, run: impl FnOnce(Arc<Bridge>) -> F + Send + 'static) -> Timer {
        let me = self.me.clone();
        Timer(Some(tokio::spawn(self.scoped(async move {
            tokio::time::sleep(Duration::from_millis(ms.max(0) as u64)).await;
            if let Some(bridge) = me.upgrade() {
                // (in a task of its own: stopping the timer must not stop what it started)
                let run = run(bridge.clone());
                bridge.in_background(run);
            }
        })).abort_handle()))
    }

    fn every<F: Future<Output = ()> + Send + 'static>(&self, ms: i64, run: impl Fn(Arc<Bridge>) -> F + Send + 'static) -> Timer {
        let me = self.me.clone();
        Timer(Some(tokio::spawn(self.scoped(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(ms.max(1) as u64)).await;
                let Some(bridge) = me.upgrade() else { return };
                let run = run(bridge.clone());
                bridge.in_background(run);
            }
        })).abort_handle()))
    }

    fn me(&self) -> Arc<Bridge> {
        self.me.upgrade().expect("a bridge in use exists")
    }

    // ── Status ─────────────────────────────────────────────────────────────────

    fn set_health(&self, health: Health, message: impl Into<Text>) {
        let message = message.into();
        let changed = {
            let mut state = self.state();
            let changed = state.health != health || state.message.say() != message.say();
            (state.health, state.message) = (health, message);
            changed
        };
        if changed {
            self.changed();
        }
    }

    /// Tells the app that something it shows changed, at most every 150 ms.
    fn changed(&self) {
        let mut state = self.state();
        if state.change_timer.is_set() || tokio::runtime::Handle::try_current().is_err() {
            return;
        }
        state.change_timer = self.after(150, |bridge| async move {
            bridge.state().change_timer.0 = None;
            bridge.host.changed();
        });
    }

    /// Something happened: Proton's answer, and others' changes, are wanted soon.
    fn note_activity(&self) {
        self.state().last_activity_at = now_ms();
    }

    fn notify(&self, notice: Notice) {
        let config = self.config.load();
        if !config.notifications {
            return;
        }
        // Without titles: only what happened (no event or calendar name, no address).
        let mut notice = if config.notification_titles { notice } else { Notice { subtitle: None, body: without_addresses(&notice.body), ..notice } };
        if let Some(account) = &self.account {
            notice.key = format!("{}:{}", account.id, notice.key);
            notice.replaces = notice.replaces.map(|key| format!("{}:{key}", account.id));
            notice.account_id = Some(account.id.clone());
            if let Some(label) = account.siblings.label_for_notifications() {
                notice.subtitle = Some(notice.subtitle.map_or_else(|| label.clone(), |subtitle| format!("{label} — {subtitle}")));
            }
        }
        self.host.notify(notice);
    }

    fn notify_about(&self, key: impl Into<String>, title: String, body: String, page: Page) {
        self.notify(Notice::new(key, title, body, page));
    }

    /// The account's address once known, else the user name.
    pub fn account_label(&self) -> Option<String> {
        let (address, known) = {
            let state = self.state();
            (state.addresses.first().cloned(), state.known_username.clone())
        };
        address.or_else(|| self.proton.username()).or(known).filter(|label| !label.is_empty())
    }

    /// How Calendar.app names the account where it meets one of its addresses (as a guest, say): the display name of the
    /// first address, else the address.
    pub fn principal_name(&self) -> Option<String> {
        let first = self.proton.addresses().into_iter().min_by_key(|address| address.order);
        first.map(|first| if first.display_name.trim().is_empty() { first.email } else { first.display_name.trim().into() }).filter(|name| !name.is_empty()).or_else(|| self.account_label())
    }

    /// (Never waits: a line may be written while the state is in use.)
    fn label_for_log(&self) -> Option<String> {
        self.state.try_lock().ok()?.addresses.first().cloned()
    }

    pub fn is_signed_in(&self) -> bool {
        self.proton.is_signed_in()
    }

    pub fn signed_in_username(&self) -> Option<String> {
        self.proton.username()
    }

    pub fn addresses(&self) -> Vec<String> {
        self.state().addresses.clone()
    }

    fn is_own_address(&self, email: &str) -> bool {
        !email.is_empty() && self.state().addresses.iter().any(|own| own.eq_ignore_ascii_case(email))
    }

    fn refresh_addresses(&self) {
        let addresses = self.proton.addresses();
        if !addresses.is_empty() {
            let mut state = self.state();
            state.addresses = addresses.iter().map(|address| address.email.clone()).collect();
            // (only an active one can own a new calendar; a disabled one still counts as you)
            state.active_addresses = addresses.into_iter().filter(|address| address.active).map(|address| address.email).collect();
        }
    }

    // ── Settings ───────────────────────────────────────────────────────────────

    pub fn config(&self) -> Config {
        self.config.load()
    }

    /// The mode in force: test and dry run count only with developer options.
    fn email_mode(config: &Config) -> EmailMode {
        if config.developer_mode { config.invitation_email_mode } else { EmailMode::Live }
    }

    fn apply_invitation_policy(&self) {
        let config = self.config.load();
        self.proton.configure_invitations(EmailPolicy { mode: Self::email_mode(&config), allowlist: config.invitation_email_allowlist, language: config.invitation_email_language });
    }

    /// Detailed logging only counts with developer options; "for 24 hours" ends by itself.
    fn apply_detailed_logging(&self) {
        self.state().logging_timer.stop();
        let config = self.config.load();
        let until = config.detailed_logging_until.unwrap_or(0);
        if config.detailed_logging == DetailedLogging::Day && until <= now_ms() {
            self.config.update(|config| (config.detailed_logging, config.detailed_logging_until) = (DetailedLogging::Off, None));
            set_detailed_logging(0);
            log::info!("[settings] detailed logging: off (its 24 hours are up)");
            self.changed();
            return;
        }
        let until = match config.detailed_logging {
            _ if !config.developer_mode => 0,
            DetailedLogging::Off => 0,
            DetailedLogging::On => logs::FOREVER,
            DetailedLogging::Day => until,
        };
        set_detailed_logging(until);
        if until > 0 && until < logs::FOREVER && tokio::runtime::Handle::try_current().is_ok() {
            let timer = self.after(until - now_ms() + 1000, |bridge| async move { bridge.apply_detailed_logging() });
            self.state().logging_timer = timer;
        }
    }

    pub fn is_calendar_synced(&self, id: &str) -> bool {
        !self.config.load().excluded_calendar_ids.iter().any(|excluded| excluded == id)
    }

    // ── The local server's side ────────────────────────────────────────────────

    /// The CalDAV user name and password; `None` while the account still starts.
    pub fn caldav_login(&self) -> Option<(String, String)> {
        let password = self.state().caldav_password.clone()?;
        Some((self.config.load().caldav_username, password))
    }

    /// Notes that an app signed in, for the Setup page; saved at most once a minute.
    fn note_app(&self, app: &CalendarApp) {
        let now = now_ms();
        let (first, save, name) = {
            let mut state = self.state();
            if app.kind == AppKind::Other && app.name.is_some() {
                state.other_app_name = app.name.clone();
            }
            let before = state.apps_seen.get(&app.kind).copied();
            let save = before.is_none_or(|(_, saved)| now - saved > 60_000);
            state.apps_seen.insert(app.kind, (now, if save { now } else { before.map_or(now, |(_, saved)| saved) }));
            (before.is_none(), save, state.other_app_name.clone())
        };
        if save {
            self.config.update(|config| match app.kind {
                AppKind::CalendarApp => config.calendar_app_last_seen_at = Some(now),
                AppKind::Thunderbird => config.thunderbird_last_seen_at = Some(now),
                AppKind::Other => {
                    let name = name.or_else(|| config.other_client_last_seen.as_ref()?.name.clone());
                    config.other_client_last_seen = Some(crate::config::OtherApp { at: now, name });
                }
            });
        }
        if first {
            log::info!("[caldav] {} signed in to the bridge", app.display_name().unwrap_or("another CalDAV app"));
            self.changed();
        }
    }

    /// An app's sign-in. Wrong passwords are counted until the next right one, with one notification. (The user name is
    /// no secret and not checked: an account set up before 0.24 may have any.)
    pub fn check_login(&self, login: &Login, app: &CalendarApp) -> bool {
        let right = match login {
            Login::Checked { right, .. } => *right,
            Login::Password { password, .. } => self.caldav_login().is_some_and(|(_, expected)| same(sha256(password).as_bytes(), sha256(&expected).as_bytes())),
        };
        let name = app.display_name().map(str::to_string);
        if right {
            self.note_app(app);
            let trouble = self.state().login_trouble.take();
            if let Some(trouble) = trouble {
                let name = name.or(trouble.app).unwrap_or_else(|| t!("A calendar app"));
                log::info!("[caldav] {name} signs in to the bridge with the right password again");
                let body = t!("{app} signs in to the bridge with the right password.", app = name);
                self.notify(Notice { replaces: Some("caldav:login".into()), ..Notice::new("caldav:login-ok", t!("{app} connects again", app = name), body, Page::Setup) });
                self.changed();
            }
            return true;
        }
        let now = now_ms();
        let first = {
            let mut state = self.state();
            let before = state.login_trouble.take();
            let first = before.is_none();
            state.login_trouble = Some(LoginTrouble {
                since: before.as_ref().map_or(now, |trouble| trouble.since),
                last_at: now,
                attempts: before.as_ref().map_or(0, |trouble| trouble.attempts) + 1,
                app: name.clone().or_else(|| before?.app),
            });
            first
        };
        if first {
            let unreadable = self.secrets.is_unreadable();
            let shown = name.clone().unwrap_or_else(|| t!("A calendar app"));
            log::warn!(
                "[caldav] {} sent a wrong password for the bridge{}",
                name.as_deref().unwrap_or("a calendar app"),
                if unreadable { " (the saved login cannot be read: the bridge runs with a temporary password)" } else { " (an old one?)" }
            );
            let (title, body) = if unreadable {
                (
                    t!("{app} cannot sign in to the bridge", app = shown),
                    t!("macOS did not let the app read its saved login (Keychain), which holds the password {app} knows. Quit and reopen the app and choose \"Always Allow\".", app = shown),
                )
            } else {
                (t!("{app} uses an old password", app = shown), t!("{app} cannot sign in to the bridge. The Setup page shows the password to enter in {app}.", app = shown))
            };
            self.notify_about("caldav:login", title, body, Page::Setup);
            self.changed();
        }
        false
    }

    /// A request an app made in vain: for the Overview, and for a refused change the calendar's yellow dot and a
    /// notification with the reason (the app only says "not permitted").
    pub fn record_request_error(&self, entry: RequestError) {
        {
            let mut state = self.state();
            state.recent_errors.push_front(entry.clone());
            state.recent_errors.truncate(10);
        }
        if !crate::schedule::is_warning_worthy(&entry.method, entry.status) {
            return;
        }
        let notifies = entry.status < 500 || self.notifies_failed_change(&entry.path);
        // /calendars/<user>/<slug>/<resource>
        let parts: Vec<&str> = entry.path.split('/').collect();
        let slug = parts.get(3).filter(|_| parts.get(1) == Some(&"calendars")).and_then(|slug| crate::ics::decoded(slug));
        let calendar = slug.and_then(|slug| self.mirror.calendar_by_slug(&slug).ok().flatten());
        if let Some(calendar) = &calendar {
            let mut state = self.state();
            state.calendar_warnings.insert(calendar.proton_calendar_id.clone(), Trouble { message: entry.message.clone(), at: entry.at });
            state.outbox_warned.remove(&calendar.proton_calendar_id);
        }
        self.changed();
        if !notifies {
            return;
        }
        let uid = parts.last().and_then(|resource| resource.strip_suffix(".ics")).map(|uid| crate::ics::decoded(uid).unwrap_or_else(|| uid.into()));
        let title = calendar.as_ref().zip(uid).and_then(|(calendar, uid)| self.mirror.event_by_uid(&calendar.proton_calendar_id, &uid).ok().flatten()).map(|event| event.title);
        let subtitle: Vec<String> = [title, calendar.map(|calendar| calendar.display_name)].into_iter().flatten().filter(|part| !part.is_empty()).collect();
        let heading = if entry.partial { t!("Saved, with changes") } else if entry.status == 403 { t!("Change not saved") } else { t!("Change failed") };
        self.notify(Notice {
            subtitle: (!subtitle.is_empty()).then(|| subtitle.join(" — ")),
            ..Notice::new(format!("caldav:{}:{}:{}", entry.method, entry.path, entry.message), heading, entry.message, Page::Calendars)
        });
    }

    /// A change that failed on Proton's side comes again and again: notified once in half an hour, and not while Proton
    /// cannot be reached (that has its own notification).
    fn notifies_failed_change(&self, path: &str) -> bool {
        const AGAIN_AFTER_MS: i64 = 30 * 60 * 1000;
        let now = now_ms();
        let mut state = self.state();
        if state.outage.is_some() || state.outage_check.is_some() || state.connection_error.is_some() || now < state.paused_until {
            return false;
        }
        state.failed_change_notified_at.retain(|_, at| now - *at < AGAIN_AFTER_MS);
        if state.failed_change_notified_at.contains_key(path) {
            return false;
        }
        state.failed_change_notified_at.insert(path.into(), now);
        true
    }
}

/// The library's questions and news, for one sign-in.
struct SignInOwner {
    bridge: Weak<Bridge>,
    session_at_start: u64,
    /// Which sign-in a prompt belongs to.
    number: u64,
    username: String,
    background: bool,
}

impl SignInOwner {
    /// The bridge, unless you signed out meanwhile.
    fn bridge(&self) -> Option<Arc<Bridge>> {
        self.bridge.upgrade().filter(|bridge| {
            let state = bridge.state();
            state.session == self.session_at_start && !state.signing_out
        })
    }
}

impl Owner for SignInOwner {
    fn session(&self, session: &proton_calendar::Session) {
        if let Some(bridge) = self.bridge() {
            let username = Some(self.username.clone()).filter(|name| !name.is_empty()).or_else(|| bridge.proton.username()).unwrap_or_default();
            bridge.secrets.set_session(Some(crate::secrets::SavedSession { username, session: session.clone(), identity: Some("own".into()) }));
        }
    }

    fn email(&self, record: &proton_calendar::client::EmailRecord) {
        if let Some(bridge) = self.bridge.upgrade() {
            bridge.scoped_sync(|| bridge.record_email(record));
        }
    }

    fn second_factor(&self, request: proton_calendar::SecondFactorRequest) -> proton_calendar::transport::Pending<'_, Option<String>> {
        Box::pin(async move {
            // (a security key only: the library says what to do)
            let bridge = self.bridge().filter(|_| request.totp)?;
            match bridge.prompt(self.number, sign_in::PromptKind::SecondFactor, request.totp, request.security_key, request.wrong, self.background).await? {
                PromptAnswer::Code(code) => Some(code),
                PromptAnswer::MailboxPassword(_) => None,
            }
        })
    }

    fn mailbox_password(&self, wrong: bool) -> proton_calendar::transport::Pending<'_, Option<String>> {
        Box::pin(async move {
            match self.bridge()?.prompt(self.number, sign_in::PromptKind::MailboxPassword, false, false, wrong, self.background).await? {
                PromptAnswer::MailboxPassword(password) => Some(password),
                PromptAnswer::Code(_) => None,
            }
        })
    }
}
