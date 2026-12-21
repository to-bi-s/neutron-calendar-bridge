//! When Proton is gone, busy or refusing: watching for it to come back, waiting out a slow-down, signing in again when
//! the session ended, and syncing right after the computer woke up.

use proton_calendar::time::{DateTime, MINUTE, SECOND};

use super::{Bridge, Health, Outage, RefusedPasses, Text};
use crate::{
    mirror::{CalendarRecord, EventRecord},
    notices::{Notice, Page},
    now_ms,
    proton::{Error, Kind, Result},
    schedule::{PassKind, Trouble, local_day, local_time},
    secrets::Credentials,
    t,
};

/// Gone for longer than this (awake), a return syncs at once.
const RESYNC_AFTER_MS: i64 = 2 * MINUTE;
/// Gone, or refusing, for this long: a notification.
const NOTIFY_AFTER_MS: i64 = 5 * MINUTE;
/// While it is gone, its ping is tried this often.
const PROBE_MS: i64 = 15 * SECOND;
const REFUSED_PASSES: u32 = 5;
/// After waking up, the ping is tried for about a minute before syncing anyway.
const RESUME_ATTEMPTS: u32 = 12;

/// When it goes on, as a time on this computer's clock (with the day when that is not today).
pub(super) fn slow_down_text(until: i64) -> String {
    let DateTime { hours, minutes, .. } = local_time(until);
    let time = format!("{hours:02}:{minutes:02}");
    let when = if local_day(until) == local_day(now_ms()) { time } else { format!("{} {time}", local_day(until)) };
    t!("Proton asked to slow down. Syncing again at {when}.", when = when)
}

impl Bridge {
    // ── No connection ──────────────────────────────────────────────────────────

    /// Listing Proton's calendars failed for no reason with a name of its own. The ping tells two cases apart: no
    /// connection (watched), or Proton refusing (the regular sync tries again). Nothing more is asked of Proton's API.
    fn note_listing_failed(&self, message: String) {
        let mut state = self.state();
        if state.outage.is_some() || state.outage_check.is_some() {
            return;
        }
        let (successes, session, me) = (state.listing_successes, state.session, self.me());
        state.outage_check = Some(self.start((), async move {
            let reachable = me.ping.reachable().await;
            me.after_outage_check(reachable, successes, session, &message);
            me.state().outage_check = None;
        }));
    }

    fn after_outage_check(&self, reachable: bool, successes: u64, session: u64, message: &str) {
        let now = now_ms();
        let notify = {
            let mut state = self.state();
            if !self.proton.is_signed_in() || state.outage.is_some() || state.signing_out || state.session != session || state.listing_successes != successes {
                return; // signed out, or a later pass got through
            }
            if reachable {
                let refused = state.refused_passes.get_or_insert(RefusedPasses { count: 0, since: now, notified: false });
                refused.count += 1;
                let notify = !refused.notified && refused.count >= REFUSED_PASSES && now - refused.since >= NOTIFY_AFTER_MS;
                refused.notified |= notify;
                notify
            } else {
                state.outage = Some(Outage { awake_ms: 0, last_check_at: now, notified: false });
                state.connectivity_timer = self.every(PROBE_MS, |bridge| async move { bridge.check_connectivity().await });
                false
            }
        };
        if !reachable {
            log::info!("[sync] Proton cannot be reached: checking every 15 s until it answers");
        }
        if notify {
            let body = t!("Proton answers, but refused the calendar list: {message}. The bridge keeps trying with every sync.", message = message);
            self.notify_about("sync:failing", t!("Syncing keeps failing"), body, Page::Overview);
        }
    }

    /// The calendar list came through: whatever it was is over, and that is said where the trouble was.
    pub(super) fn note_listing_worked(&self) {
        let refused = {
            let mut state = self.state();
            state.listing_successes += 1;
            state.refused_passes.take()
        };
        if refused.is_some_and(|refused| refused.notified) {
            let notice = Notice::new("sync:works", t!("Syncing works again"), t!("Proton sent the calendar list again."), Page::Overview);
            self.notify(Notice { replaces: Some("sync:failing".into()), ..notice });
        }
        self.end_outage(false);
    }

    /// Proton answers again. `resync`: sync at once if it was gone for a while.
    fn end_outage(&self, resync: bool) {
        let (outage, quiet) = {
            let mut state = self.state();
            state.connectivity_timer.stop();
            let outage = state.outage.take();
            // (after waking up, a sync is on its way already)
            (outage, state.resume_timer.is_set() || state.syncing_after_wake || state.signing_out)
        };
        let Some(outage) = outage else { return };
        if outage.notified {
            let body = if resync { t!("Syncing now.") } else { t!("Syncing has resumed.") };
            self.notify(Notice { replaces: Some("connection:lost".into()), ..Notice::new("connection:back", t!("Connected to Proton again"), body, Page::Overview) });
        }
        if resync && outage.awake_ms >= RESYNC_AFTER_MS && !quiet {
            log::info!("[sync] connection back after {} min: syncing now", (outage.awake_ms + MINUTE / 2) / MINUTE);
            self.note_activity();
            let me = self.me();
            self.in_background(async move { drop(me.sync_now(PassKind::Auto, true).await) });
        }
    }

    /// Every 15 s while Proton cannot be reached.
    pub(super) async fn check_connectivity(&self) {
        if self.state().outage.is_none() || !self.proton.is_signed_in() {
            let mut state = self.state();
            state.outage = None;
            state.connectivity_timer.stop();
            return;
        }
        let reachable = self.ping.reachable().await;
        let now = now_ms();
        let notify = {
            let mut state = self.state();
            let reason = state.connection_error.as_ref().map(|trouble| trouble.message.clone());
            let Some(outage) = state.outage.as_mut() else { return }; // a sync got through meanwhile
            // (a longer gap was sleep)
            outage.awake_ms += (now - outage.last_check_at).clamp(0, 2 * PROBE_MS);
            outage.last_check_at = now;
            let notify = !reachable && outage.awake_ms >= NOTIFY_AFTER_MS && !outage.notified;
            outage.notified |= notify;
            notify.then_some((outage.awake_ms, reason))
        };
        if reachable {
            self.end_outage(true);
        } else if let Some((awake, reason)) = notify {
            let reason = reason.filter(|reason| !reason.is_empty()).unwrap_or_else(|| t!("no connection"));
            let body = t!("No answer for {minutes} minutes ({reason}). Syncing waits until it is back.", minutes = (awake + MINUTE / 2) / MINUTE, reason = reason);
            self.notify_about("connection:lost", t!("Proton cannot be reached"), body, Page::Overview);
        }
    }

    /// Known to be out of reach: a change goes straight to the outbox instead of waiting for a timeout (the app gives up
    /// first).
    pub(super) fn is_known_unreachable(&self) -> bool {
        let state = self.state();
        state.outage.is_some() && !state.signing_out && self.proton.is_signed_in()
    }

    // ── Waking up ──────────────────────────────────────────────────────────────

    /// The computer woke up: syncs in a moment instead of at the next regular time.
    pub fn woke_up(&self) {
        {
            let mut state = self.state();
            state.passes_at_wake = state.passes_started;
            if let Some(outage) = &mut state.outage {
                outage.last_check_at = now_ms();
            }
        }
        if !self.proton.is_signed_in() {
            return;
        }
        log::info!("[sync] the Mac woke up: syncing in a moment");
        self.note_activity();
        self.sync_after_wake_in(self.pace().resume_delay_ms, 1);
    }

    fn sync_after_wake_in(&self, ms: i64, attempt: u32) {
        let timer = self.after(ms, move |bridge| async move { bridge.sync_after_wake(attempt).await });
        self.state().resume_timer = timer;
    }

    async fn sync_after_wake(&self, attempt: u32) {
        let session = {
            let mut state = self.state();
            state.resume_timer.0 = None;
            state.syncing_after_wake = true;
            state.session
        };
        let reachable = self.ping.reachable().await;
        let go_on = {
            let state = self.state();
            self.proton.is_signed_in() && !state.resume_timer.is_set() && !state.signing_out && state.session == session
        };
        if go_on {
            let no_pass_since = {
                let state = self.state();
                state.passes_started <= state.passes_at_wake
            };
            if !reachable && attempt < RESUME_ATTEMPTS {
                self.sync_after_wake_in(self.pace().resume_retry_ms, attempt + 1);
            } else if no_pass_since {
                // A pass of its own, even if one from before the sleep still runs. If Proton is still not there, it fails
                // and the watch takes over.
                let _ = self.sync_now(PassKind::Auto, true).await;
            }
        }
        self.state().syncing_after_wake = false;
    }

    // ── Signing in once Proton answers ─────────────────────────────────────────

    pub(super) fn sign_in_when_reachable(&self, credentials: Credentials, message: Text) {
        self.set_health(Health::Error, message);
        log::info!("[proton] Proton cannot be reached at start: signing in once it answers");
        let mut state = self.state();
        state.waiting_sign_in = Some(credentials);
        if !state.sign_in_timer.is_set() {
            state.sign_in_timer = self.every(PROBE_MS, |bridge| async move { bridge.retry_sign_in().await });
        }
    }

    pub(super) fn stop_waiting_to_sign_in(&self) {
        let mut state = self.state();
        state.waiting_sign_in = None;
        state.sign_in_timer.stop();
    }

    pub async fn retry_sign_in(&self) {
        if self.proton.is_signed_in() {
            return self.stop_waiting_to_sign_in();
        }
        let credentials = {
            let mut state = self.state();
            if state.sign_in_retrying || now_ms() < state.paused_until {
                return;
            }
            let Some(credentials) = state.waiting_sign_in.clone() else { return };
            state.sign_in_retrying = true;
            credentials
        };
        if self.ping.reachable().await && self.state().waiting_sign_in.as_ref() == Some(&credentials) {
            self.stop_waiting_to_sign_in();
            log::info!("[proton] Proton answers again: signing in");
            let saved = self.secrets.session().filter(|saved| saved.username == credentials.username);
            if let Err(error) = self.sign_in(credentials.clone(), false, None, saved).await && error.kind != Kind::SignedOutMeanwhile {
                // (Anything else, such as a CAPTCHA, is shown as usual.)
                self.wait_to_sign_in(&error, &credentials).await;
            }
        }
        self.state().sign_in_retrying = false;
    }

    // ── Three cases with a name ────────────────────────────────────────────────

    /// What a failed listing means. `generation`: the sign-in it ran under.
    pub(super) fn note_listing_error(&self, error: &Error, generation: u64) {
        match error.kind {
            // (not for a pass that ran on a session replaced meanwhile)
            Kind::SessionExpired => if generation == self.proton.generation() { self.recover_session() },
            Kind::RateLimited { .. } => self.note_slow_down(error),
            Kind::AppVersion => self.note_app_version_refused(&error.message),
            _ => self.note_listing_failed(error.message.clone()),
        }
    }

    /// Proton asked to slow down: no pass, no sign-in, no change before its time.
    pub(super) fn note_slow_down(&self, error: &Error) {
        let now = now_ms();
        let until = {
            let mut state = self.state();
            let refused_version = state.paused_for.is_some() && now < state.paused_until;
            state.paused_until = state.paused_until.max(error.retry_at().filter(|at| *at > 0).unwrap_or(now + MINUTE));
            if !refused_version {
                state.paused_for = None;
            }
            state.queue.clear(); // (every request would be refused until then)
            state.paused_until
        };
        let text = slow_down_text(until);
        self.state().connection_error = Some(Trouble { message: text.clone(), at: now });
        self.set_health(Health::Error, text.clone());
        log::warn!("[sync] {text}");
        if until - now >= NOTIFY_AFTER_MS {
            self.notify_about("slow-down", t!("Proton asked to slow down"), format!("{text} {}", t!("Nothing is lost: changes wait until then.")), Page::Overview);
        }
    }

    /// Proton no longer takes this version of the app: said once, and asked again only every hour.
    pub(super) fn note_app_version_refused(&self, message: &str) {
        let now = now_ms();
        let first = {
            let mut state = self.state();
            state.paused_until = state.paused_until.max(now + 60 * MINUTE);
            state.paused_for = Some(message.into());
            state.connection_error = Some(Trouble { message: message.into(), at: now });
            !std::mem::replace(&mut state.app_version_notified, true)
        };
        self.set_health(Health::Error, message.to_string());
        if first {
            self.notify_about("app-version", t!("Proton no longer accepts this version"), message.into(), Page::Overview);
        }
    }

    /// Proton ended the session (signed out from another device, a new password): one attempt with the saved login, if
    /// there is a password in it; otherwise you are asked to sign in.
    pub(super) fn recover_session(&self) {
        let mut state = self.state();
        if state.recovery.is_some() || state.signing_out || state.verification.is_some() {
            return;
        }
        let (session, me) = (state.session, self.me());
        state.recovery = Some(self.start((), async move {
            me.sign_in_again(session).await;
            me.state().recovery = None;
        }));
    }

    async fn sign_in_again(&self, session: u64) {
        let is_over = || { let state = self.state(); state.session != session || state.signing_out };
        let credentials = self.secrets.credentials();
        if is_over() {
            return;
        }
        let Some(credentials) = credentials else {
            self.set_health(Health::Error, Text::new(|| t!("Proton ended the session. Sign in again.")));
            return;
        };
        // The old session is dead: dropped first, so that nothing goes on using it.
        self.proton.sign_out(false, None).await;
        if credentials.password.is_empty() {
            log::info!("[proton] Proton ended the session: sign in again on the Setup page");
            self.set_health(Health::Error, Text::new(|| t!("Proton ended the session. Sign in again on the Setup page.")));
            self.notify_about("session", t!("Signed out by Proton"), t!("Open the bridge and sign in again. Syncing waits until then."), Page::Setup);
            return;
        }
        log::info!("[proton] Proton ended the session: signing in again with the saved login");
        let Err(error) = self.sign_in(credentials.clone(), false, None, None).await else { return };
        if self.proton.is_signed_in() || is_over() || error.kind == Kind::SignedOutMeanwhile || self.wait_to_sign_in(&error, &credentials).await {
            return;
        }
        if self.state().verification.is_some() {
            self.notify_about("verification", t!("Proton asks you to verify it is you"), t!("Open the bridge to finish signing in. Syncing waits until then."), Page::Overview);
        } else {
            self.notify_about("session", t!("Signed out by Proton"), t!("Signing in again failed: {error}", error = error), Page::Overview);
        }
    }

    // ── Changes from calendar apps ─────────────────────────────────────────────

    /// Runs a change that goes to Proton. During a slow-down it is refused before anything is sent (it can wait in the
    /// outbox then); Proton's slow-downs, ended sessions and refused versions are taken note of.
    pub(super) async fn write<T>(&self, change: impl Future<Output = Result<T>>) -> Result<T> {
        let paused = {
            let state = self.state();
            (now_ms() < state.paused_until).then(|| (state.paused_until, state.paused_for.clone()))
        };
        if let Some((retry_at, reason)) = paused {
            return Err(Error::new(Kind::RateLimited { retry_at, before_write: reason.is_none() }, reason.unwrap_or_else(|| slow_down_text(retry_at))));
        }
        let generation = self.proton.generation();
        let result = change.await;
        if let Err(error) = &result {
            match error.kind {
                Kind::RateLimited { .. } => self.note_slow_down(error),
                Kind::SessionExpired => if generation == self.proton.generation() { self.recover_session() },
                Kind::AppVersion => self.note_app_version_refused(&error.message),
                _ => {}
            }
        }
        result
    }

    /// Whether a failed change is one to keep for later: Proton could not be reached, or asked to slow down before
    /// anything was sent. Not a refusal, nor a slow-down in the middle (the app is told to wait then).
    pub(super) fn can_wait(&self, error: &Error) -> bool {
        (error.is_unreachable() || matches!(error.kind, Kind::RateLimited { before_write: true, .. })) && self.proton.is_signed_in() && !self.state().signing_out
    }
}

/// For the log: an event by its title (private), or its UID.
pub(super) fn named(event: &EventRecord) -> String {
    if event.title.is_empty() { event.uid.clone() } else { crate::logs::secret(&event.title) }
}

pub(super) fn calendar_name(calendar: &CalendarRecord) -> String {
    crate::logs::secret(&calendar.display_name)
}
