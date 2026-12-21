//! Notifications: the same one at most once a minute, more than three within ten seconds summed up in one, and "connected
//! again" takes "cannot be reached" away.
//!
//! Upstream: src/main/notification-center.ts.

use std::{collections::HashMap, sync::{Arc, Mutex}, time::Duration};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::now_ms;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Page {
    Overview,
    Calendars,
    Setup,
    Settings,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    /// The same key within a minute is shown once.
    pub key: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    pub body: String,
    /// What a click opens, and for which account.
    pub page: Page,
    /// Takes away the one with this key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
}

impl Notice {
    pub fn new(key: impl Into<String>, title: String, body: String, page: Page) -> Self {
        Notice { key: key.into(), title, subtitle: None, body, page, replaces: None, account_id: None }
    }
}

/// How the system shows them. `show` gives a number to close it by.
pub trait Display: Send + Sync {
    fn show(&self, notice: &Notice) -> u64;
    fn close(&self, shown: u64);
}

const SAME_KEY_MS: i64 = 60_000;
const ONE_BY_ONE: usize = 3;
const BURST_MS: i64 = 10_000;
/// A long stream gives one summary in this time.
const QUIET_AFTER_SUMMARY_MS: i64 = 30_000;
const MAX_LIVE: usize = 50;

#[derive(Default)]
struct State {
    recent: HashMap<String, i64>,
    live: IndexMap<String, u64>,
    one_by_one: Vec<i64>,
    held: Vec<Notice>,
    summing_up: bool,
    quiet_until: i64,
}

pub struct NotificationCenter {
    app_name: &'static str,
    display: Arc<dyn Display>,
    now: fn() -> i64,
    state: Mutex<State>,
}

impl NotificationCenter {
    pub fn new(app_name: &'static str, display: Arc<dyn Display>) -> Arc<Self> {
        Self::with_clock(app_name, display, now_ms)
    }

    fn with_clock(app_name: &'static str, display: Arc<dyn Display>, now: fn() -> i64) -> Arc<Self> {
        Arc::new(NotificationCenter { app_name, display, now, state: Mutex::default() })
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn present(&self, state: &mut State, notice: &Notice) {
        if let Some(old) = state.live.shift_remove(&notice.key) {
            self.display.close(old);
        }
        state.live.insert(notice.key.clone(), self.display.show(notice));
        let extra = state.live.len().saturating_sub(MAX_LIVE);
        state.live.drain(..extra);
    }

    /// `None` when it is shown (or left out); otherwise after how long `sum_up` is due.
    fn take(&self, notice: Notice) -> Option<i64> {
        let mut state = self.state();
        let state = &mut *state;
        if let Some(replaced) = &notice.replaces {
            if let Some(old) = state.live.shift_remove(replaced) {
                self.display.close(old);
            }
            state.recent.remove(replaced); // (it may be shown again later)
            state.held.retain(|held| held.key != *replaced);
        }
        let now = (self.now)();
        state.recent.retain(|_, at| now - *at < SAME_KEY_MS);
        if state.recent.contains_key(&notice.key) {
            return None;
        }
        state.recent.insert(notice.key.clone(), now);
        state.one_by_one.retain(|at| now - at < BURST_MS);
        if !state.summing_up && now >= state.quiet_until && state.one_by_one.len() < ONE_BY_ONE {
            state.one_by_one.push(now);
            self.present(state, &notice);
            return None;
        }
        state.held.push(notice);
        (!std::mem::replace(&mut state.summing_up, true)).then(|| BURST_MS.max(state.quiet_until - now))
    }

    fn sum_up(&self) {
        let mut state = self.state();
        let state = &mut *state;
        state.summing_up = false;
        let held = std::mem::take(&mut state.held);
        match held.as_slice() {
            [] => {}
            [one] => self.present(state, one),
            [first, ..] => {
                let page = if held.iter().all(|notice| notice.page == first.page) { first.page } else { Page::Overview };
                let body = if page == Page::Calendars {
                    format!("{} more changes need your attention. The Calendars page shows the reasons.", held.len())
                } else {
                    format!("{} more notifications. The app shows the details.", held.len())
                };
                self.present(state, &Notice::new("summary", self.app_name.into(), body, page));
                state.quiet_until = (self.now)() + QUIET_AFTER_SUMMARY_MS;
            }
        }
    }

    /// Needs a Tokio runtime around it.
    pub fn show(self: &Arc<Self>, notice: Notice) {
        if let Some(wait) = self.take(notice) {
            let center = self.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(wait.max(0) as u64)).await;
                center.sum_up();
            });
        }
    }
}

/// tests/notification-center.test.ts.
#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicI64, Ordering::SeqCst};

    use super::*;

    static NOW: AtomicI64 = AtomicI64::new(1_000_000);

    #[derive(Default)]
    struct Screen(Mutex<(Vec<String>, Vec<u64>)>);
    impl Display for Screen {
        fn show(&self, notice: &Notice) -> u64 {
            let mut screen = self.0.lock().expect("lock");
            screen.0.push(format!("{}|{}|{:?}", notice.title, notice.body, notice.page));
            screen.0.len() as u64
        }
        fn close(&self, shown: u64) {
            self.0.lock().expect("lock").1.push(shown);
        }
    }

    fn notice(key: &str, page: Page) -> Notice {
        Notice::new(key, key.into(), "b".into(), page)
    }

    #[test]
    fn once_a_minute_bursts_summed_up_and_replaced() {
        let screen = Arc::new(Screen::default());
        let center = NotificationCenter::with_clock("App", screen.clone(), || NOW.load(SeqCst));
        let shown = || screen.0.lock().expect("lock").0.clone();
        let later = |ms: i64| NOW.fetch_add(ms, SeqCst);
        assert_eq!(center.take(notice("a", Page::Calendars)), None);
        assert_eq!(center.take(notice("a", Page::Calendars)), None);
        assert_eq!(shown().len(), 1, "the same key once a minute");
        center.take(notice("b", Page::Calendars));
        center.take(notice("c", Page::Calendars));
        assert_eq!(center.take(notice("d", Page::Calendars)), Some(BURST_MS), "the fourth within ten seconds waits");
        assert_eq!(center.take(notice("e", Page::Calendars)), None, "for the same summary");
        later(BURST_MS);
        center.sum_up();
        assert!(shown()[3].starts_with("App|2 more changes need your attention") && shown()[3].ends_with("Calendars"), "{:?}", shown());
        assert_eq!(center.take(notice("f", Page::Setup)), Some(QUIET_AFTER_SUMMARY_MS), "quiet for a while after a summary");
        later(QUIET_AFTER_SUMMARY_MS);
        center.sum_up();
        assert!(shown()[4].starts_with("f|"), "a single one is shown as it is");
        later(SAME_KEY_MS);
        center.take(notice("lost", Page::Overview));
        center.take(Notice { replaces: Some("lost".into()), ..notice("back", Page::Overview) });
        assert_eq!(screen.0.lock().expect("lock").1, [6], "\"connected again\" closes \"cannot be reached\"");
        center.take(notice("lost", Page::Overview));
        assert_eq!(shown().len(), 8, "which may be shown again at once");
    }
}
