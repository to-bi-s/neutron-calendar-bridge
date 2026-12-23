//! The bridge adapter: turns what the app knows into calls on Herbert.
//!
//! The window re-reads the bridge state whenever the app says it changed. Feed each state to `Bridge::update` and
//! the adapter works out what changed since last time: it sets his mood (asleep when the connection is gone, worried
//! on an error, content when it is fine again) and plays at most one reaction per update, the most important first.
//!
//! ```ignore
//! let adapter = Bridge::new(herbert);
//! adapter.update(Bridge::facts_from_bridge_state(&accounts));   // on every state change
//! adapter.update_available();                                    // from the updater
//! adapter.set_today_count(n);                                    // events today, once the app knows
//! ```
//!
//! `Facts` is a small flat record so the app can fill it from wherever it keeps each thing (see
//! `facts_from_bridge_state` for what the state already has, and what it does not). Counters only ever go up; the
//! adapter reacts to the difference.
//!
//! Upstream: src/renderer/herbert/herbert-bridge.js (createHerbertBridge).

use std::cell::{Cell, RefCell};

use serde_json::Value as Json;

use super::{Herbert, ReactOptions, State, StateOptions};
use super::web::{Read, is_truthy};

const DAY: f64 = 24.0 * 60.0 * 60.0 * 1000.0;

/// The calls the adapter makes on Herbert (so that it can be checked with a stand-in that only writes them down).
pub trait Mascot {
    /// `quiet`: he changes his mood without saying anything.
    fn set_state(&self, state: State, quiet: bool);
    fn react(&self, name: &str);
    fn set_pending(&self, count: f64);
    fn set_busy(&self, busy: bool);
}

impl Mascot for Herbert {
    fn set_state(&self, state: State, quiet: bool) {
        Herbert::set_state(self, state, StateOptions { quiet, text: None });
    }
    fn react(&self, name: &str) {
        Herbert::react(self, name, ReactOptions::default());
    }
    fn set_pending(&self, count: f64) {
        Herbert::set_pending(self, count);
    }
    fn set_busy(&self, busy: bool) {
        Herbert::set_busy(self, busy);
    }
}

/// A moment in the day where the person is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Local {
    pub year: i32,
    /// 1 to 12.
    pub month: u32,
    pub day: u32,
    pub hour: u32,
}

/// What time it is (the checks bring their own).
pub trait Clock {
    /// Milliseconds since 1970.
    fn now(&self) -> f64;
    /// That moment on the person's own calendar and clock.
    fn local(&self, at: f64) -> Local;
}

/// The computer's clock and time zone.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> f64 {
        js_sys::Date::now()
    }
    fn local(&self, at: f64) -> Local {
        let date = js_sys::Date::new(&at.into());
        Local { year: date.get_full_year() as i32, month: date.get_month() + 1, day: date.get_date(), hour: date.get_hours() }
    }
}

/// What the app knows, flat. `Default` is an app that knows nothing yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// Proton cannot be reached (for one account at least: then the connection is gone for all).
    pub offline: bool,
    /// A sync has failed, and the bridge is still finding out whether Proton can be reached at all.
    pub checking: bool,
    pub limited: bool,
    pub signed_in: bool,
    pub verification_needed: bool,
    pub sign_in_prompt_needed: bool,
    /// "healthy", "syncing" or "error" (empty counts as healthy).
    pub health: String,
    pub refreshing: bool,
    pub pending_changes: f64,
    pub last_successful_sync_at: f64,
    pub last_direction: Option<String>,
    pub app_connected: bool,
    pub app_was_connected: bool,
    pub app_last_request_at: f64,
    pub incoming: f64,
    pub invitations: f64,
    pub cancellations: f64,
    pub answers_sent: f64,
    pub refusals: f64,
}

/// A count that is no real number is none.
fn count(value: f64) -> f64 {
    if value.is_finite() { value } else { 0.0 }
}

pub struct Bridge<H: Mascot = Herbert> {
    herbert: H,
    clock: Box<dyn Clock>,
    previous: RefCell<Option<Facts>>,
    mood: Cell<State>,
    today_count: Cell<Option<f64>>,
    /// What he said "once a day" last, with its day. (Saying one thing forgets the one before: the JavaScript kept one
    /// key at a time.)
    said_today: RefCell<Option<String>>,
    update_seen: Cell<bool>,
    /// In the trouble that is on, he has said that the bridge is trying again.
    said_trying: Cell<bool>,
}

impl Bridge<Herbert> {
    pub fn new(herbert: Herbert) -> Bridge {
        Bridge::with_clock(herbert, SystemClock)
    }

    /// See [`facts_from_bridge_state`].
    pub fn facts_from_bridge_state(accounts: &Json) -> Facts {
        facts_from_bridge_state(accounts)
    }
}

impl<H: Mascot> Bridge<H> {
    /// The adapter with another clock than the computer's (the checks).
    pub fn with_clock(herbert: H, clock: impl Clock + 'static) -> Bridge<H> {
        Bridge { herbert, clock: Box::new(clock), previous: RefCell::new(None), mood: Cell::new(State::Idle), today_count: Cell::new(None), said_today: RefCell::new(None), said_trying: Cell::new(false), update_seen: Cell::new(false) }
    }

    /// The mood the adapter last gave him: idle, asleep, worried or content.
    pub fn mood(&self) -> State {
        self.mood.get()
    }

    fn day_key(&self) -> String {
        let day = self.clock.local(self.clock.now());
        format!("{}-{}-{}", day.year, day.month, day.day)
    }

    fn once_per_day(&self, key: &str) -> bool {
        let key = format!("{}:{key}", self.day_key());
        let mut said = self.said_today.borrow_mut();
        if said.as_deref() == Some(key.as_str()) {
            return false;
        }
        *said = Some(key);
        true
    }

    /// The mood follows the facts; only a change calls set_state (which also makes him speak).
    fn apply_mood(&self, facts: &Facts) {
        let want = if facts.offline {
            State::Asleep
        } else if facts.health == "error" {
            State::Worried
        } else {
            State::Idle
        };
        let mood = self.mood.get();
        // A sync has failed, and the bridge is still finding out whether Proton can be reached: he does not say
        // "something went wrong" before it is known whether the connection is simply gone.
        if want == State::Worried && mood != State::Worried && facts.checking {
            return;
        }
        // After trouble, a sync that has only started is no good news yet (it may fail like the one before): he
        // stays worried and says, once, that the bridge is trying again. Only a sync that went through is relief.
        // (Tobi, 2026-12-23: offline for a moment, the app tried again, "and Herbert already announced something
        // like 'Everything is fine again!' before I was even back online".)
        if mood == State::Worried && want == State::Idle && facts.health != "healthy" {
            if !self.said_trying.replace(true) {
                self.herbert.react("retrying");
            }
            return;
        }
        if want == mood {
            return;
        }
        self.said_trying.set(false);
        if want == State::Asleep {
            // The connection is gone: he says so, and then dozes until it is back.
            self.mood.set(State::Asleep);
            self.herbert.set_state(State::Asleep, false);
            self.herbert.react("offline");
            return;
        }
        if want == State::Idle && mood == State::Worried {
            self.mood.set(State::Content);
            self.herbert.set_state(State::Content, false);
            return;
        }
        if want == State::Idle && mood == State::Asleep {
            self.mood.set(State::Idle);
            self.herbert.set_state(State::Idle, true);
            self.herbert.react("online");
            return;
        }
        if want == State::Idle {
            self.mood.set(State::Idle);
            self.herbert.set_state(State::Idle, true);
            return;
        }
        self.mood.set(want);
        self.herbert.set_state(want, false);
    }

    /// Reactions on what changed since the last facts, the most important first, one per update.
    fn reaction_for(&self, f: &Facts, p: &Facts) -> Option<&'static str> {
        if f.signed_in && !p.signed_in {
            return Some("signedIn");
        }
        if (f.verification_needed || f.sign_in_prompt_needed) && !(p.verification_needed || p.sign_in_prompt_needed) {
            return Some("signInNeeded");
        }
        if f.limited && !p.limited {
            return Some("slowdown");
        }
        if f.refusals > p.refusals {
            return Some("refused");
        }
        if f.invitations > p.invitations {
            return Some("invitation");
        }
        if f.cancellations > p.cancellations {
            return Some("cancelled");
        }
        if f.answers_sent > p.answers_sent {
            return Some("answered");
        }
        if f.app_connected && !p.app_connected {
            return Some("appConnected");
        }
        if f.refreshing && !p.refreshing {
            return Some("refresh");
        }
        if f.pending_changes < p.pending_changes && f.last_direction.as_deref() == Some("push") {
            return Some("delivered");
        }
        if f.incoming > p.incoming {
            return Some("incoming");
        }
        if f.last_successful_sync_at > p.last_successful_sync_at {
            return Some("synced"); // 1.0.6: a sync finished
        }
        if f.app_was_connected && f.app_last_request_at != 0.0 && self.clock.now() - f.app_last_request_at > DAY && self.once_per_day("appMissing") {
            return Some("appMissing");
        }
        if f.last_successful_sync_at != 0.0 && self.clock.now() - f.last_successful_sync_at > 6.0 * 60.0 * 60.0 * 1000.0 && self.once_per_day("quiet") && !f.offline {
            return Some("quiet");
        }
        None
    }

    /// The app's state, as it is now. Gives back the facts as the adapter took them.
    pub fn update(&self, facts: Facts) -> Facts {
        let facts = self.normalize(facts);
        self.herbert.set_pending(facts.pending_changes);
        self.herbert.set_busy(facts.health == "syncing");
        let mood_before = self.mood.get();
        self.apply_mood(&facts);
        // a mood change already made him speak; otherwise one reaction
        let previous = self.previous.borrow().clone();
        if let Some(previous) = previous
            && self.mood.get() == mood_before
            && let Some(name) = self.reaction_for(&facts, &previous)
            && (!facts.offline || name == "signedIn" || name == "signInNeeded")
        {
            self.herbert.react(name);
        }
        *self.previous.borrow_mut() = Some(facts.clone());
        self.day_talk();
        facts
    }

    fn normalize(&self, f: Facts) -> Facts {
        let was_connected = self.previous.borrow().as_ref().is_some_and(|previous| previous.app_was_connected);
        Facts {
            health: if f.health.is_empty() { "healthy".into() } else { f.health },
            pending_changes: count(f.pending_changes),
            last_successful_sync_at: count(f.last_successful_sync_at),
            last_direction: f.last_direction.filter(|direction| !direction.is_empty()),
            app_was_connected: f.app_was_connected || f.app_connected || was_connected,
            app_last_request_at: count(f.app_last_request_at),
            incoming: count(f.incoming),
            invitations: count(f.invitations),
            cancellations: count(f.cancellations),
            answers_sent: count(f.answers_sent),
            refusals: count(f.refusals),
            ..f
        }
    }

    /// Busy day / free day, once a day, once the app told us how many events today holds.
    pub fn set_today_count(&self, count: u32) -> &Self {
        self.today_count.set(Some(f64::from(count)));
        self.day_talk();
        self
    }

    fn day_talk(&self) {
        let Some(today) = self.today_count.get() else { return };
        if self.previous.borrow().as_ref().is_none_or(|previous| previous.offline) {
            return;
        }
        if self.clock.local(self.clock.now()).hour < 7 {
            return;
        }
        if today >= 6.0 && self.once_per_day("busyDay") {
            self.herbert.react("busyDay");
        } else if today == 0.0 && self.once_per_day("freeDay") {
            self.herbert.react("freeDay");
        }
    }

    /// An update is ready: he says so once per run.
    pub fn update_available(&self) -> &Self {
        if !self.update_seen.replace(true) {
            self.herbert.react("updateAvailable");
        }
        self
    }

    /// The computer woke up.
    pub fn system_resumed(&self) -> &Self {
        self.herbert.react("wake");
        self
    }

    /// The Pro Version was just unlocked.
    pub fn pro_unlocked(&self) -> &Self {
        self.herbert.react("thanks");
        self
    }
}

/// From the bridge state the window already gets (the list of account objects, or `{ accounts: [...] }`). What the
/// account objects have today: health, signedIn, pendingHumanVerification, signInPrompt, pendingChanges,
/// lastSuccessfulSyncAt, syncStats.lastDirection, calendarApp.thisRun / lastRequestAt, and phase ('offline' |
/// 'limited', the tray's). What they do NOT have yet, so the adapter cannot see it from here: the counts of incoming
/// changes, invitations, cancellations, answers sent and refused edits, and whether a full refresh runs. Set those
/// fields on the facts once the app exposes them (the JavaScript took them as `extras`); until then those reactions
/// simply never play.
pub fn facts_from_bridge_state(state: &Json) -> Facts {
    let accounts: &[Json] = match state {
        Json::Array(accounts) => accounts,
        other => other.list("accounts"),
    };
    let any = |test: &dyn Fn(&Json) -> bool| accounts.iter().any(test);
    let latest = |read: &dyn Fn(&Json) -> f64| accounts.iter().fold(0.0, |latest: f64, account| latest.max(read(account)));
    Facts {
        // (one account that cannot reach Proton is enough: the others will find the same; with "all of them" two
        // accounts that found out at different moments left him worried instead, and relieved at the next try)
        offline: any(&|account| account["phase"] == "offline"),
        checking: any(&|account| account.truthy("connectionCheck")),
        limited: any(&|account| account["phase"] == "limited"),
        signed_in: any(&|account| account.truthy("signedIn")),
        verification_needed: any(&|account| account.truthy("pendingHumanVerification")),
        sign_in_prompt_needed: any(&|account| account.truthy("signInPrompt")),
        health: if any(&|account| account["health"] == "error") {
            "error"
        } else if any(&|account| account["health"] == "syncing") {
            "syncing"
        } else {
            "healthy"
        }
        .into(),
        pending_changes: accounts.iter().map(|account| account.n("pendingChanges")).sum(),
        last_successful_sync_at: latest(&|account| account.n("lastSuccessfulSyncAt")),
        // the first account that has one (anything that is not a text can never be 'push')
        last_direction: accounts.iter().map(|account| &account["syncStats"]["lastDirection"]).find(|direction| is_truthy(direction)).map(|direction| match direction {
            Json::String(direction) => direction.clone(),
            other => other.to_string(),
        }),
        app_connected: any(&|account| account["calendarApp"].truthy("thisRun")),
        app_last_request_at: latest(&|account| account["calendarApp"].n("lastRequestAt")),
        ..Facts::default()
    }
}

#[cfg(test)]
mod tests {
    //! The checks of tests/herbert-bridge-adapter.test.mjs: which calls a sequence of bridge states produces, with a
    //! stand-in for Herbert that writes them down.

    use std::rc::Rc;

    use serde_json::json;

    use super::*;

    #[derive(Default)]
    struct Fake {
        calls: RefCell<Vec<String>>,
    }

    impl Fake {
        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
        fn has(&self, call: &str) -> bool {
            self.calls.borrow().iter().any(|made| made == call)
        }
        fn starting(&self, start: &str) -> Vec<String> {
            self.calls.borrow().iter().filter(|call| call.starts_with(start)).cloned().collect()
        }
        fn reactions(&self) -> Vec<String> {
            self.starting("react:")
        }
        fn states(&self) -> Vec<String> {
            self.starting("setState")
        }
    }

    impl Mascot for Rc<Fake> {
        fn set_state(&self, state: State, quiet: bool) {
            self.calls.borrow_mut().push(format!("setState:{}{}", state.name(), if quiet { ":quiet" } else { "" }));
        }
        fn react(&self, name: &str) {
            self.calls.borrow_mut().push(format!("react:{name}"));
        }
        fn set_pending(&self, count: f64) {
            self.calls.borrow_mut().push(format!("pending:{count}"));
        }
        fn set_busy(&self, busy: bool) {
            self.calls.borrow_mut().push(format!("busy:{busy}"));
        }
    }

    /// Noon on 1 November 2026, where the clock of the checks is (it keeps no time zone).
    const NOON: f64 = 1_793_534_400_000.0;
    const HOUR: f64 = 3_600_000.0;

    struct At(f64);

    impl Clock for At {
        fn now(&self) -> f64 {
            self.0
        }
        fn local(&self, at: f64) -> Local {
            // days since 1970 to a date (Howard Hinnant's civil_from_days)
            let seconds = (at / 1000.0).floor() as i64;
            let days = seconds.div_euclid(86_400);
            let shifted = days + 719_468;
            let era = shifted.div_euclid(146_097);
            let day_of_era = shifted.rem_euclid(146_097);
            let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
            let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
            let month_index = (5 * day_of_year + 2) / 153;
            let day = day_of_year - (153 * month_index + 2) / 5 + 1;
            let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
            let year = year_of_era + era * 400 + i64::from(month <= 2);
            Local { year: year as i32, month: month as u32, day: day as u32, hour: (seconds.rem_euclid(86_400) / 3_600) as u32 }
        }
    }

    fn start_at(at: f64) -> (Rc<Fake>, Bridge<Rc<Fake>>) {
        let fake = Rc::new(Fake::default());
        (fake.clone(), Bridge::with_clock(fake, At(at)))
    }

    fn start() -> (Rc<Fake>, Bridge<Rc<Fake>>) {
        start_at(NOON)
    }

    /// One healthy, signed-in account with a calendar app that just asked, and what the check changes about it.
    fn account(patch: Json) -> Json {
        let mut account = json!({
            "health": "healthy", "signedIn": true, "pendingChanges": 0, "lastSuccessfulSyncAt": NOON - 60000.0,
            "syncStats": { "lastDirection": "pull" }, "calendarApp": { "thisRun": true, "lastRequestAt": NOON - 60000.0 },
        });
        for (name, value) in patch.as_object().expect("a patch") {
            account[name] = value.clone();
        }
        account
    }

    fn facts(patch: Json) -> Facts {
        facts_from_bridge_state(&json!([account(patch)]))
    }

    #[test]
    fn the_clock_of_the_checks_knows_its_noon() {
        assert_eq!(At(NOON).local(NOON), Local { year: 2026, month: 11, day: 1, hour: 12 });
        assert_eq!(At(0.0).local(0.0), Local { year: 1970, month: 1, day: 1, hour: 0 });
        assert_eq!(At(0.0).local(951_868_799_000.0), Local { year: 2000, month: 2, day: 29, hour: 23 });
    }

    #[test]
    fn a_delivered_change_pending_drops_after_a_push() {
        let (h, a) = start();
        a.update(facts(json!({ "pendingChanges": 2, "syncStats": { "lastDirection": "push" } })));
        a.update(facts(json!({ "pendingChanges": 0, "syncStats": { "lastDirection": "push" } })));
        assert_eq!(h.reactions(), ["react:delivered"]);
        assert!(h.has("pending:2") && h.has("pending:0"));
    }

    #[test]
    fn a_finished_sync_the_last_successful_sync_moves_on() {
        let (h, a) = start();
        a.update(facts(json!({ "health": "syncing" })));
        a.update(facts(json!({ "lastSuccessfulSyncAt": NOON })));
        a.update(facts(json!({ "lastSuccessfulSyncAt": NOON }))); // the same state again: nothing
        assert_eq!(h.reactions(), ["react:synced"]);
        assert!(h.has("busy:true") && h.has("busy:false"));
    }

    #[test]
    fn an_error_makes_him_worried_the_recovery_content() {
        let (h, a) = start();
        a.update(facts(json!({})));
        a.update(facts(json!({ "health": "error" })));
        assert_eq!(a.mood(), State::Worried);
        a.update(facts(json!({ "health": "healthy" })));
        assert_eq!(h.states(), ["setState:worried", "setState:content"]);
        assert_eq!(a.mood(), State::Content);
    }

    #[test]
    fn offline_puts_him_to_sleep_the_connection_back_wakes_him() {
        let (h, a) = start();
        a.update(facts(json!({ "phase": "offline" })));
        assert_eq!(h.states(), ["setState:asleep"]);
        // (he says that the connection is gone, and dozes)
        assert_eq!(h.reactions(), ["react:offline"]);
        a.update(facts(json!({ "phase": "healthy" })));
        assert_eq!(h.states()[1..], ["setState:idle:quiet"]);
        assert_eq!(h.reactions()[1..], ["react:online"]);
    }

    /// A failed sync is "something went wrong" only once the bridge knows that Proton can be reached; and after
    /// trouble a sync that has only started is no relief: he says that the bridge is trying, once, and is
    /// relieved when a sync went through.
    #[test]
    fn trouble_is_over_only_when_a_sync_went_through() {
        let (h, a) = start();
        a.update(facts(json!({ "health": "error", "connectionCheck": true })));
        assert_eq!(a.mood(), State::Idle, "not known yet what it is");
        a.update(facts(json!({ "health": "error", "phase": "offline" })));
        assert_eq!((a.mood(), h.reactions()), (State::Asleep, vec!["react:offline".to_string()]), "the connection is gone: that is what he says");
        // (the connection is back, but the first try fails)
        a.update(facts(json!({ "health": "error" })));
        assert_eq!(a.mood(), State::Worried);
        a.update(facts(json!({ "health": "syncing" })));
        a.update(facts(json!({ "health": "error" })));
        a.update(facts(json!({ "health": "syncing" })));
        assert_eq!(a.mood(), State::Worried, "a try is no relief");
        assert_eq!(h.reactions()[1..], ["react:retrying"], "and he says it once");
        a.update(facts(json!({ "health": "healthy" })));
        assert_eq!(a.mood(), State::Content);
        assert_eq!(h.states().last().map(String::as_str), Some("setState:content"));
    }

    #[test]
    fn nothing_plays_while_offline_except_sign_in_news() {
        let (h, a) = start();
        a.update(facts(json!({ "phase": "offline", "pendingChanges": 3, "syncStats": { "lastDirection": "push" } })));
        a.update(facts(json!({ "phase": "offline", "pendingChanges": 0, "syncStats": { "lastDirection": "push" } })));
        assert_eq!(h.reactions(), ["react:offline"], "only that the connection is gone");
        // (not in the JavaScript's checks: the sign-in news does play)
        a.update(facts(json!({ "phase": "offline", "signInPrompt": { "x": 1 } })));
        assert_eq!(h.reactions()[1..], ["react:signInNeeded"]);
    }

    #[test]
    fn sign_in_verification_slow_down_app_connected_each_once_on_the_change() {
        let (h, a) = start();
        a.update(facts(json!({ "signedIn": false, "calendarApp": { "thisRun": false } })));
        a.update(facts(json!({ "calendarApp": { "thisRun": false } })));
        a.update(facts(json!({ "pendingHumanVerification": { "x": 1 }, "calendarApp": { "thisRun": false } })));
        a.update(facts(json!({ "pendingHumanVerification": { "x": 1 }, "calendarApp": { "thisRun": false } })));
        a.update(facts(json!({ "phase": "limited", "calendarApp": { "thisRun": false } })));
        a.update(facts(json!({})));
        assert_eq!(h.reactions(), ["react:signedIn", "react:signInNeeded", "react:slowdown", "react:appConnected"]);
    }

    #[test]
    fn busy_syncing_shows_the_spinner() {
        let (h, a) = start();
        a.update(facts(json!({ "health": "syncing" })));
        assert!(h.has("busy:true"));
        assert_eq!(h.states(), [] as [&str; 0]); // syncing is not a mood
    }

    #[test]
    fn what_the_app_will_tell_later_invitations_cancellations_answers_refusals_incoming() {
        let (h, a) = start();
        let base = facts(json!({}));
        a.update(base.clone());
        a.update(Facts { invitations: 1.0, ..base.clone() });
        a.update(Facts { invitations: 1.0, cancellations: 1.0, ..base.clone() });
        a.update(Facts { invitations: 1.0, cancellations: 1.0, answers_sent: 1.0, ..base.clone() });
        a.update(Facts { invitations: 1.0, cancellations: 1.0, answers_sent: 1.0, refusals: 1.0, ..base.clone() });
        a.update(Facts { invitations: 1.0, cancellations: 1.0, answers_sent: 1.0, refusals: 1.0, incoming: 4.0, ..base });
        assert_eq!(h.reactions(), ["react:invitation", "react:cancelled", "react:answered", "react:refused", "react:incoming"]);
    }

    #[test]
    fn busy_day_and_free_day_once_a_day_after_seven() {
        let (h, a) = start();
        a.update(facts(json!({})));
        a.set_today_count(8).set_today_count(8);
        assert_eq!(h.reactions(), ["react:busyDay"]);
        let (h2, a2) = start();
        a2.update(facts(json!({})));
        a2.set_today_count(0);
        assert_eq!(h2.reactions(), ["react:freeDay"]);
        // (not in the JavaScript's checks: before seven he keeps it to himself, and so he does before the first state)
        let (h3, a3) = start_at(NOON - 6.0 * HOUR);
        a3.set_today_count(8);
        a3.update(facts(json!({})));
        assert_eq!(h3.reactions(), [] as [&str; 0]);
    }

    #[test]
    fn update_available_plays_once_resume_and_the_pro_unlock_are_direct() {
        let (h, a) = start();
        a.update_available().update_available().system_resumed().pro_unlocked();
        assert_eq!(h.reactions(), ["react:updateAvailable", "react:wake", "react:thanks"]);
        assert_eq!(h.calls().len(), 3);
    }

    #[test]
    fn a_calendar_app_that_has_not_asked_for_a_day_once_a_day_a_quiet_day_once() {
        let (h, a) = start();
        a.update(facts(json!({})));
        a.update(facts(json!({ "calendarApp": { "thisRun": false, "lastRequestAt": NOON - 2.0 * 24.0 * HOUR } })));
        a.update(facts(json!({ "calendarApp": { "thisRun": false, "lastRequestAt": NOON - 2.0 * 24.0 * HOUR } })));
        assert_eq!(h.reactions(), ["react:appMissing"]);
        let (h2, a2) = start();
        a2.update(facts(json!({ "lastSuccessfulSyncAt": NOON - 7.0 * HOUR })));
        a2.update(facts(json!({ "lastSuccessfulSyncAt": NOON - 7.0 * HOUR })));
        a2.update(facts(json!({ "lastSuccessfulSyncAt": NOON - 7.0 * HOUR })));
        assert_eq!(h2.reactions(), ["react:quiet"]);
    }

    #[test]
    fn the_facts_are_read_as_javascript_read_them() {
        // no accounts: nobody is offline, nothing is known
        assert_eq!(facts_from_bridge_state(&json!([])), Facts { health: "healthy".into(), ..Facts::default() });
        assert_eq!(facts_from_bridge_state(&json!(null)), facts_from_bridge_state(&json!([])));
        // the list, or the state that holds it
        let two = json!([
            account(json!({ "phase": "offline", "pendingChanges": 2, "health": "syncing", "lastSuccessfulSyncAt": 5, "syncStats": null, "calendarApp": null, "signedIn": 0 })),
            account(json!({ "phase": "limited", "pendingChanges": "3", "health": "error", "lastSuccessfulSyncAt": 9, "syncStats": { "lastDirection": "push" }, "calendarApp": { "thisRun": 1, "lastRequestAt": 7 }, "signedIn": "" })),
        ]);
        let read = facts_from_bridge_state(&two);
        assert_eq!(read, facts_from_bridge_state(&json!({ "accounts": two })));
        assert_eq!(
            read,
            Facts { offline: true, limited: true, signed_in: false, health: "error".into(), pending_changes: 2.0, last_successful_sync_at: 9.0, last_direction: Some("push".into()), app_connected: true, app_last_request_at: 7.0, ..Facts::default() }
        );
        // (2.0.0: offline as soon as one account cannot reach Proton; the JavaScript wanted every account to say so)
        assert!(facts_from_bridge_state(&json!([{ "phase": "offline" }, { "phase": "ready" }])).offline);
        assert!(!facts_from_bridge_state(&json!([{ "phase": "ready" }, { "phase": "ready" }])).offline);
        assert!(facts_from_bridge_state(&json!([{ "connectionCheck": true }])).checking);
        // what the adapter makes of facts that leave things out
        let (_, a) = start();
        let taken = a.update(Facts { pending_changes: f64::NAN, last_direction: Some(String::new()), app_connected: true, ..Facts::default() });
        assert_eq!(taken, Facts { health: "healthy".into(), app_connected: true, app_was_connected: true, ..Facts::default() });
        // once a calendar app was there, it was there
        assert!(a.update(Facts::default()).app_was_connected);
    }
}
