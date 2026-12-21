//! How the library talks to Proton: one place for every request.
//!
//! - "Slow down" (429, or 503 with Retry-After): Proton's wait is honoured for all requests. Short waits are waited out
//!   and the request is sent again (Proton did not process it); one that would wait more than a minute in all ends with
//!   `RateLimited`. Sign-in requests are never sent again after a slow-down (like Proton's apps).
//! - A request budget: at most 10 requests per second on average, bursts up to 30.
//! - Reads that fail without an answer or with 502/503/504 are tried again twice. Writes are not: Proton may have
//!   applied them.
//! - Error 5003: Proton no longer accepts the app version presented.
//!
//! Session renewal (401) is the client's part (client.rs). Upstream: client/src/request-control.ts.

use std::{
    collections::BTreeMap,
    future::Future,
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rand::Rng;
use serde::Serialize;
use tokio::time::Instant;

use crate::{error::{Error, Result}, time::iso_string, transport::Answer};

const PER_SECOND: f64 = 10.0;
const BURST: f64 = 30.0;
const MAX_INLINE_WAIT_MS: i64 = 60_000;
const MAX_RATE_LIMIT_RETRIES: u32 = 5;
const NETWORK_RETRIES: u32 = 2;
const APP_VERSION_BAD: i64 = 5003;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RateLimit {
    pub at: i64,
    pub seconds: f64,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestStats {
    /// Since this client was created (unix ms).
    pub since: i64,
    pub requests: u64,
    /// Requests in the last 60 minutes.
    pub last_hour: u64,
    /// Answers by kind: "2xx", "401", "429", "4xx", "5xx", "network".
    pub answers: BTreeMap<String, u64>,
    pub retries: u64,
    pub rate_limited: u64,
    pub last_rate_limit: Option<RateLimit>,
    pub paused_until: Option<i64>,
    pub sign_ins: u64,
    pub session_renewals: u64,
    /// A saved session was used at start instead of the password.
    pub resumed_session: bool,
}

struct State {
    tokens: f64,
    last_refill: i64,
    pause_until: i64,
    per_minute: BTreeMap<i64, u64>,
    stats: RequestStats,
}

pub struct RequestControl {
    started: (Instant, i64),
    state: Mutex<State>,
}

impl Default for RequestControl {
    fn default() -> Self {
        Self::new()
    }
}

/// Retry-After: seconds, or an HTTP date.
pub fn retry_after_seconds(header: Option<&str>, now: i64) -> Option<f64> {
    let header = header?.trim();
    if let Ok(seconds) = header.parse::<f64>() {
        return (seconds.is_finite() && seconds >= 0.0).then_some(seconds);
    }
    let date = httpdate::parse_http_date(header).ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as i64;
    Some(((date - now) as f64 / 1000.0).ceil().max(0.0))
}

impl RequestControl {
    pub fn new() -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64;
        RequestControl {
            started: (Instant::now(), now),
            state: Mutex::new(State {
                tokens: BURST,
                last_refill: now,
                pause_until: 0,
                per_minute: BTreeMap::new(),
                stats: RequestStats {
                    since: now,
                    requests: 0,
                    last_hour: 0,
                    answers: BTreeMap::new(),
                    retries: 0,
                    rate_limited: 0,
                    last_rate_limit: None,
                    paused_until: None,
                    sign_ins: 0,
                    session_renewals: 0,
                    resumed_session: false,
                },
            }),
        }
    }

    /// Unix milliseconds, on a clock that only goes forward (and that tests can turn). The wall clock is looked at
    /// again when it is ahead: the steady one stands still while the computer sleeps.
    pub fn now(&self) -> i64 {
        let steady = self.started.1 + self.started.0.elapsed().as_millis() as i64;
        if cfg!(test) {
            return steady;
        }
        steady.max(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64)
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn stats(&self) -> RequestStats {
        let now = self.now();
        let state = self.state();
        RequestStats {
            last_hour: state.per_minute.iter().filter(|(minute, _)| now / 60_000 - **minute < 60).map(|(_, count)| count).sum(),
            paused_until: (state.pause_until > now).then_some(state.pause_until),
            ..state.stats.clone()
        }
    }

    pub fn note(&self, change: impl FnOnce(&mut RequestStats)) {
        change(&mut self.state().stats);
    }

    async fn sleep(&self, ms: i64) {
        tokio::time::sleep(Duration::from_millis(ms.max(0) as u64)).await;
    }

    /// Waits for Proton's pause and for a place in the budget.
    async fn wait_turn(&self, mut allowed: i64) -> Result<()> {
        loop {
            let now = self.now();
            let wait = {
                let mut state = self.state();
                if now < state.pause_until {
                    let wait = state.pause_until - now;
                    if wait > allowed {
                        return Err(Error::RateLimited { message: format!("Proton asked to slow down; requests wait until {}", iso_string(state.pause_until)), retry_at: state.pause_until });
                    }
                    allowed -= wait;
                    wait
                } else {
                    state.tokens = BURST.min(state.tokens + (now - state.last_refill) as f64 * PER_SECOND / 1000.0);
                    state.last_refill = now;
                    if state.tokens >= 1.0 {
                        state.tokens -= 1.0;
                        state.stats.requests += 1;
                        let minute = now / 60_000;
                        *state.per_minute.entry(minute).or_default() += 1;
                        state.per_minute.retain(|key, _| minute - key < 60);
                        return Ok(());
                    }
                    ((1.0 - state.tokens) * 1000.0 / PER_SECOND).ceil() as i64
                }
            };
            self.sleep(wait).await;
        }
    }

    /// 1 s, then 3 s (± 25 %).
    async fn back_off(&self, failures: u32) {
        let base = if failures == 1 { 1000.0 } else { 3000.0 };
        let jitter = if cfg!(test) { 0.5 } else { rand::thread_rng().r#gen::<f64>() };
        self.sleep((base * (0.75 + jitter * 0.5)) as i64).await;
    }

    /// Sends one request through the pause, the budget and the retry rules. `attempt` sends it once.
    pub async fn execute<F, Fut>(&self, method: &str, path: &str, retry_slow_down: bool, attempt: F) -> Result<Answer>
    where
        F: Fn() -> Fut,
        Fut: Future<Output = Result<Answer>>,
    {
        if cfg!(feature = "suites") && std::env::var_os("BRIDGE_LIVE").is_none() {
            return attempt().await; // (the suites' fake Proton stands behind these rules; the bridge's live run keeps them)
        }
        let read = method == "GET";
        let started = self.now();
        let (mut failures, mut slow_downs) = (0, 0);
        let count = |kind: &str| self.note(|stats| *stats.answers.entry(kind.into()).or_default() += 1);
        loop {
            self.wait_turn((MAX_INLINE_WAIT_MS - (self.now() - started)).max(0)).await?;
            let answer = match attempt().await {
                Ok(answer) => answer,
                Err(error @ (Error::Network(_) | Error::Unreachable(_))) => {
                    count("network");
                    if !read || failures >= NETWORK_RETRIES {
                        return Err(error);
                    }
                    failures += 1;
                    self.note(|stats| stats.retries += 1);
                    self.back_off(failures).await;
                    continue;
                }
                Err(error) => return Err(error),
            };
            let status = answer.status;
            count(&if status == 401 || status == 429 { status.to_string() } else { format!("{}xx", status / 100) });
            if answer.data["Code"] == APP_VERSION_BAD {
                let reason = answer.data["Error"].as_str().filter(|text| !text.is_empty()).unwrap_or("error 5003");
                return Err(Error::AppVersion(format!("Proton no longer accepts the app version this library presents ({reason}). The library needs an update.")));
            }
            let now = self.now();
            let wait = retry_after_seconds(answer.retry_after.as_deref(), now);
            if status == 429 || (status == 503 && wait.is_some()) {
                let seconds = wait.unwrap_or(10.0);
                let wait_ms = (seconds * 1000.0) as i64;
                let until = {
                    let mut state = self.state();
                    state.pause_until = state.pause_until.max(now + wait_ms);
                    state.stats.rate_limited += 1;
                    state.stats.last_rate_limit = Some(RateLimit { at: now, seconds, path: path.into() });
                    state.pause_until
                };
                if !retry_slow_down || now - started + wait_ms > MAX_INLINE_WAIT_MS || slow_downs >= MAX_RATE_LIMIT_RETRIES {
                    return Err(Error::RateLimited { message: format!("Proton asked to slow down ({status}); requests wait until {}", iso_string(until)), retry_at: until });
                }
                slow_downs += 1;
                self.note(|stats| stats.retries += 1);
                continue; // wait_turn waits for the pause
            }
            if read && matches!(status, 502..=504) && failures < NETWORK_RETRIES {
                failures += 1;
                self.note(|stats| stats.retries += 1);
                self.back_off(failures).await;
                continue;
            }
            return Ok(answer);
        }
    }
}

/// client/scripts/session-test.ts, testRequestControl. The clock is tokio's, stopped: waiting costs no time.
#[cfg(test)]
mod tests {
    use std::sync::{Arc, atomic::{AtomicUsize, Ordering::SeqCst}};

    use serde_json::json;

    use super::*;

    fn answer(status: u16, retry_after: Option<&str>) -> Result<Answer> {
        Ok(Answer { status, retry_after: retry_after.map(Into::into), data: json!({ "Code": 1000 }), ..Default::default() })
    }

    /// Answers in turn (the last one again and again), and how often it was asked.
    async fn run(control: &RequestControl, method: &str, retry_slow_down: bool, answers: &[(u16, Option<&str>)]) -> (Result<Answer>, usize) {
        let calls = AtomicUsize::new(0);
        let result = control.execute(method, "x", retry_slow_down, || {
            let (status, retry_after) = answers[calls.fetch_add(1, SeqCst).min(answers.len() - 1)];
            async move { if status == 0 { Err(Error::Network("connection reset".into())) } else { answer(status, retry_after) } }
        }).await;
        (result, calls.load(SeqCst))
    }

    #[tokio::test(start_paused = true)]
    async fn a_burst_then_an_even_pace() {
        let control = Arc::new(RequestControl::new());
        let started = control.now();
        let sent: Vec<_> = (0..40).map(|_| {
            let control = control.clone();
            tokio::spawn(async move {
                control.execute("GET", "x", true, || answer_now(&control)).await.map(|answer| answer.data.as_i64().unwrap_or(0))
            })
        }).collect();
        let mut at = Vec::new();
        for request in sent {
            at.push(request.await.expect("task").expect("answer") - started);
        }
        assert_eq!(at.iter().filter(|at| **at == 0).count(), 30, "a burst of 30 goes out at once");
        assert!((900..=1100).contains(at.iter().max().expect("some")), "then 10 per second: {at:?}");
        assert_eq!((control.stats().requests, control.stats().last_hour), (40, 40), "counted (40 in the last hour)");
    }

    async fn answer_now(control: &RequestControl) -> Result<Answer> {
        Ok(Answer { status: 200, retry_after: None, data: json!(control.now()), ..Default::default() })
    }

    #[tokio::test(start_paused = true)]
    async fn a_short_slow_down_is_waited_out_by_everybody() {
        let control = Arc::new(RequestControl::new());
        let started = control.now();
        let write = { let control = control.clone(); tokio::spawn(async move { run(&control, "PUT", true, &[(429, Some("3")), (200, None)]).await }) };
        tokio::task::yield_now().await;
        let other = control.execute("GET", "calendar/v1", true, || answer_now(&control)).await.expect("answer").data.as_i64().unwrap_or(0) - started;
        let (result, calls) = write.await.expect("task");
        assert_eq!((result.expect("answer").status, calls), (200, 2), "a write that got 429 (Retry-After 3) is sent again");
        assert!(control.now() - started >= 3000 && other >= 3000, "after 3 s; another request waits for the same pause ({other} ms)");
        let stats = control.stats();
        assert_eq!((stats.rate_limited, stats.retries, stats.answers["429"], stats.last_rate_limit.map(|limit| limit.seconds)), (1, 1, 1, Some(3.0)), "counted: one slow-down, one retry");
    }

    #[tokio::test(start_paused = true)]
    async fn a_long_slow_down_is_passed_on() {
        let control = RequestControl::new();
        let until = control.now() + 600_000;
        let (result, _) = run(&control, "GET", true, &[(429, Some("600"))]).await;
        assert!(matches!(result, Err(Error::RateLimited { retry_at, .. }) if retry_at == until), "requests may go out again in 10 min");
        assert_eq!(control.stats().paused_until, Some(until), "the statistics show the pause");
        let (result, calls) = run(&control, "PUT", true, &[(200, None)]).await;
        assert!(matches!(result, Err(Error::RateLimited { retry_at, .. }) if retry_at == until) && calls == 0, "another request during that pause is not sent and does not wait 10 min");
        tokio::time::advance(Duration::from_secs(600)).await;
        assert_eq!(run(&control, "GET", true, &[(200, None)]).await.0.expect("answer").status, 200, "after the pause, requests go out again");
    }

    #[tokio::test(start_paused = true)]
    async fn at_most_a_minute_of_pauses_and_never_for_a_sign_in() {
        let (result, calls) = run(&RequestControl::new(), "PUT", true, &[(429, Some("25"))]).await;
        assert!(matches!(result, Err(Error::RateLimited { .. })) && calls == 3, "three slow-downs of 25 s: the third would pass a minute in all ({calls} tries)");
        let (result, calls) = run(&RequestControl::new(), "POST", false, &[(429, Some("2"))]).await;
        assert!(matches!(result, Err(Error::RateLimited { .. })) && calls == 1, "a sign-in request that got 429 is not sent again");
    }

    #[tokio::test(start_paused = true)]
    async fn only_reads_are_tried_again() {
        let control = RequestControl::new();
        assert_eq!(run(&control, "POST", true, &[(503, Some("2")), (200, None)]).await.1, 2, "503 with Retry-After: a write is sent again");
        assert_eq!(run(&control, "POST", true, &[(503, None)]).await.1, 1, "503 without: not sent again (Proton may have applied it)");
        let started = control.now();
        assert_eq!(run(&control, "GET", true, &[(502, None)]).await.1, 3, "a read is tried three times in all");
        assert!(control.now() - started >= 3000, "with waits between them");
        assert_eq!(run(&control, "GET", true, &[(0, None)]).await.1, 3, "a read without answer: three tries");
        let (result, calls) = run(&control, "PUT", true, &[(0, None)]).await;
        assert!(matches!(result, Err(Error::Network(_))) && calls == 1, "a write without answer: one try, the error passed on");
        assert_eq!(control.stats().answers["network"], 4, "counted as network errors");
        assert_eq!(run(&control, "GET", true, &[(0, None), (200, None)]).await.0.expect("answer").status, 200, "a read answered on the second try");
    }

    #[tokio::test]
    async fn other_errors_and_a_refused_app_version() {
        let control = RequestControl::new();
        let bug = control.execute("GET", "x", true, || async { Err(Error::Other("a bug".into())) }).await;
        assert!(matches!(bug, Err(Error::Other(message)) if message == "a bug"), "an error that is not the network's is passed on at once");
        let refused = control.execute("GET", "x", true, || async { Ok(Answer { status: 400, retry_after: None, data: json!({ "Code": 5003, "Error": "This version of the app is no longer supported" }), ..Default::default() }) }).await;
        assert!(matches!(refused, Err(Error::AppVersion(message)) if message.contains("no longer accepts the app version") && message.contains("no longer supported")));
    }

    #[test]
    fn retry_after() {
        assert_eq!(retry_after_seconds(Some("Wed, 21 Oct 2026 07:28:00 GMT"), 1_792_567_650_000), Some(30.0), "as an HTTP date");
        assert_eq!((retry_after_seconds(None, 0), retry_after_seconds(Some("5"), 0), retry_after_seconds(Some("x"), 0)), (None, Some(5.0), None));
    }
}
