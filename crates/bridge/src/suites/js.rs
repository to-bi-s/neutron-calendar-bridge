//! The other side: the tests in Node.js. One JSON object per line.
//!   in:  { "call", "on", "do", "with": […] }        out: { "done", "result" } or { "done", "error" }
//!   out: { "ask", "on", "name", "with", "now" }      in:  { "answer", "result" } or { "answer", "error" }
//!        ("now": Rust waits for the answer on the spot)
//!   out: { "log", "line" }, { "event", "name", "value" }

use std::{collections::HashMap, io::Write, sync::{Mutex, atomic::{AtomicU64, Ordering}, mpsc}};

use neutron_bridge::proton::{Error, Kind};
use serde_json::{Value as Json, json};
use tokio::sync::oneshot;

pub fn say(line: &Json) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}").and_then(|()| out.flush());
}

enum Waiting {
    Now(mpsc::Sender<Json>),
    Later(oneshot::Sender<Json>),
}

static OPEN: Mutex<Option<HashMap<u64, Waiting>>> = Mutex::new(None);
static LAST: AtomicU64 = AtomicU64::new(1);

fn open(waiting: Waiting) -> u64 {
    let n = LAST.fetch_add(1, Ordering::SeqCst);
    OPEN.lock().expect("lock").get_or_insert_default().insert(n, waiting);
    n
}

pub fn answered(line: Json) {
    let waiting = OPEN.lock().expect("lock").get_or_insert_default().remove(&line["answer"].as_u64().unwrap_or(0));
    match waiting {
        Some(Waiting::Now(send)) => drop(send.send(line)),
        Some(Waiting::Later(send)) => drop(send.send(line)),
        None => {}
    }
}

fn result(answer: Json) -> Result<Json, Error> {
    if answer["error"].is_object() { Err(error_of(&answer["error"])) } else { Ok(answer["result"].clone()) }
}

/// Asks and waits on the spot.
pub fn ask_now(on: u64, name: &str, with: Json) -> Result<Json, Error> {
    let (send, receive) = mpsc::channel();
    let n = open(Waiting::Now(send));
    say(&json!({ "ask": n, "on": on, "name": name, "with": with, "now": true }));
    let wait = || receive.recv().unwrap_or(Json::Null);
    let answer = if tokio::runtime::Handle::try_current().is_ok() { tokio::task::block_in_place(wait) } else { wait() };
    result(answer)
}

pub async fn ask(on: u64, name: &str, with: Json) -> Result<Json, Error> {
    let (send, receive) = oneshot::channel();
    let n = open(Waiting::Later(send));
    say(&json!({ "ask": n, "on": on, "name": name, "with": with }));
    result(receive.await.unwrap_or(Json::Null))
}

/// A fake's error, with the kind its name or its text stands for.
pub fn error_of(error: &Json) -> Error {
    let message = error["message"].as_str().unwrap_or("").to_string();
    let retry_at = error["retryAt"].as_i64().unwrap_or(0);
    let kind = match error["name"].as_str().unwrap_or("") {
        "RateLimitedError" => Kind::RateLimited { retry_at, before_write: error["beforeWrite"] == true },
        "SessionExpiredError" => Kind::SessionExpired,
        "AppVersionError" => Kind::AppVersion,
        "TwoFactorRequiredError" => Kind::SecondFactor,
        "MailboxPasswordRequiredError" => Kind::MailboxPassword,
        "SignedOutMeanwhile" => Kind::SignedOutMeanwhile,
        "StaleEventError" => Kind::Stale,
        "InvitationCancelledError" => Kind::InvitationCancelled,
        "InvitationNotSupportedError" => Kind::Invitation { partial: error["partial"] == true },
        "ReadOnlyEventError" => Kind::ReadOnly,
        "CalendarNotFoundError" => Kind::CalendarNotFound,
        _ if error["challenge"].is_object() => Kind::Verification(Box::new(challenge(&error["challenge"]))),
        _ if error["status"].as_u64().is_some_and(|status| status >= 500) => Kind::ServerTrouble,
        _ if error["unreachable"] == true => Kind::NoAnswer,
        _ if error["status"].is_u64() || error["code"].is_i64() => Kind::Refused { status: error["status"].as_u64().unwrap_or(0) as u16, code: error["code"].as_i64() },
        _ => Kind::Other,
    };
    Error::new(kind, message)
}

pub fn challenge(value: &Json) -> proton_calendar::error::HumanVerification {
    let text = |name: &str| value[name].as_str().map(str::to_string);
    proton_calendar::error::HumanVerification {
        token: text("token").unwrap_or_default(),
        methods: value["methods"].as_array().into_iter().flatten().filter_map(|method| method.as_str().map(str::to_string)).collect(),
        token_type: text("tokenType"),
        title: text("title"),
        description: text("description"),
        web_url: text("webUrl"),
        expires_at: value["expiresAt"].as_i64(),
    }
}

/// The bridge's error, for the tests: by the TypeScript names.
pub fn error_json(error: &Error) -> Json {
    let mut out = json!({ "message": error.message });
    let name = match &error.kind {
        Kind::RateLimited { retry_at, before_write } => {
            out["retryAt"] = json!(retry_at);
            out["beforeWrite"] = json!(before_write);
            "RateLimitedError"
        }
        Kind::Invitation { partial } => {
            out["partial"] = json!(partial);
            "InvitationNotSupportedError"
        }
        Kind::SessionExpired => "SessionExpiredError",
        Kind::AppVersion => "AppVersionError",
        Kind::SignedOutMeanwhile => "SignedOutMeanwhile",
        Kind::SecondFactor => "TwoFactorRequiredError",
        Kind::MailboxPassword => "MailboxPasswordRequiredError",
        Kind::ReadOnly => "ReadOnlyEventError",
        Kind::InvitationCancelled => "InvitationCancelledError",
        Kind::Stale => "StaleEventError",
        Kind::CalendarNotFound => "CalendarNotFoundError",
        Kind::Other | Kind::NoAnswer | Kind::ServerTrouble | Kind::Refused { .. } | Kind::Verification(_) => "Error",
    };
    out["name"] = name.into();
    out
}
