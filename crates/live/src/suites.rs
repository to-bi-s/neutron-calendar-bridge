//! The library for compare/suites.mjs: the TypeScript library's test suites call it, and answer its requests themselves.
//! One JSON object per line:
//!   in:  { "id", "call", "with" }                 out: { "id", "result" } or { "id", "error" }
//!   out: { "request": { "n", "method", "url", "body", "file" } }   in: { "answer": { "n", "status", "data" | "file" | "error" } }
//!   out: { "email": … } for each email sent or refused
//! With one argument, a pure function's name: its input on stdin, its result on stdout.

mod calls;

use std::{collections::HashMap, io::{BufRead, Read, Write}, sync::{Arc, Mutex, atomic::{AtomicU64, Ordering}}};

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use proton_calendar::{
    Client, Credentials, Error, Owner, client,
    transport::{Answer, Pending, Request, Transport},
};
use serde_json::{Value, json};
use tokio::sync::oneshot;

fn say(line: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}").and_then(|()| out.flush());
}

#[derive(Default)]
struct Suite {
    last: AtomicU64,
    open: Mutex<HashMap<u64, oneshot::Sender<Value>>>,
}

impl Transport for Suite {
    fn send(&self, request: Request) -> Pending<'_, Result<Answer, Error>> {
        Box::pin(async move {
            let n = self.last.fetch_add(1, Ordering::SeqCst);
            let (send, answer) = oneshot::channel();
            self.open.lock().expect("lock").insert(n, send);
            say(&json!({ "request": { "n": n, "method": request.method, "url": request.url, "body": request.body, "file": request.file } }));
            let answer = answer.await.map_err(|_| Error::Other("the suite ended".into()))?;
            if let Some(error) = answer["error"].as_object() {
                let message = error["message"].as_str().unwrap_or("").to_string();
                return Err(match error["name"].as_str() {
                    Some("RateLimitedError") => Error::RateLimited { message, retry_at: error["retryAt"].as_i64().unwrap_or(0) },
                    Some("SessionExpiredError") => Error::SessionExpired(message),
                    Some("AppVersionError") => Error::AppVersion(message),
                    Some("Unreachable") => Error::Unreachable(message),
                    Some("TypeError") => Error::Network(message),
                    _ => Error::Other(message),
                });
            }
            Ok(Answer {
                status: answer["status"].as_u64().unwrap_or(0) as u16,
                data: answer["data"].clone(),
                file: BASE64.decode(answer["file"].as_str().unwrap_or("")).unwrap_or_default(),
                ..Default::default()
            })
        })
    }
}

struct Listener;
impl Owner for Listener {
    fn email(&self, record: &client::EmailRecord) {
        say(&json!({ "email": record }));
    }
}

async fn run(client: &Client, call: &str, with: &Value) -> Result<Value, Error> {
    client.suite_account(&with["account"])?;
    client.suite_set_waiting(&with["waiting"]);
    for forget in with["forget"].as_array().into_iter().flatten() {
        match forget.as_str() {
            Some("sent") => client.suite_forget_sent(),
            Some("answers") => client.suite_forget_answers().await,
            _ => client.suite_forget_filed().await,
        }
    }
    client.suite_due(&calls::take::<Vec<String>>(&with["due"])?).await;
    let input = &with["input"];
    calls::write(client, call, input).await
}

#[tokio::main]
async fn main() {
    if let Some(function) = std::env::args().nth(1) {
        let mut input = String::new();
        let _ = std::io::stdin().read_to_string(&mut input);
        say(&pure::call(&function, &serde_json::from_str(&input).unwrap_or(Value::Null)));
        return;
    }
    let suite = Arc::new(Suite::default());
    let client = Client::new(Credentials { username: "suite".into(), ..Default::default() }, suite.clone(), Arc::new(Listener));
    let (send, mut calls) = tokio::sync::mpsc::unbounded_channel::<Value>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let Ok(mut line) = serde_json::from_str::<Value>(&line) else { continue };
            if line["answer"].is_object() {
                let answer = line["answer"].take();
                let open = suite.open.lock().expect("lock").remove(&answer["n"].as_u64().unwrap_or(u64::MAX));
                if let Some(open) = open {
                    let _ = open.send(answer);
                }
            } else if send.send(line).is_err() {
                break;
            }
        }
    });
    while let Some(request) = calls.recv().await {
        let result = run(&client, request["call"].as_str().unwrap_or(""), &request["with"]).await;
        let waiting = client.suite_waiting();
        say(&match result {
            Ok(result) => json!({ "id": request["id"], "result": result, "waiting": waiting }),
            Err(error) => {
                let mut about = json!({ "name": error.name(), "message": error.to_string() });
                if let Error::RateLimited { retry_at, .. } = &error {
                    about["retryAt"] = json!(retry_at);
                }
                json!({ "id": request["id"], "error": about, "waiting": waiting })
            }
        });
    }
}

/// Functions without a client.
mod pure {
    use proton_calendar::{busy, colours, ical::Component, reminders, video, zones};
    use serde_json::{Value, json};

    pub fn call(function: &str, with: &Value) -> Value {
        let text = |at: usize| with[at].as_str().unwrap_or("");
        let number = |at: usize| with[at].as_i64().unwrap_or(0);
        let event = |at: usize| Component::from_json(&with[at]).expect("an event");
        let texts = |at: usize| serde_json::from_value::<Vec<String>>(with[at].clone()).expect("texts");
        let conference = |at: usize| serde_json::from_value::<Option<video::Conference>>(with[at].clone()).expect("a conference");
        let notifications = |at: usize| reminders::notifications_in(&with[at]).unwrap_or_default();
        match function {
            "supported_notifications" => json!(reminders::supported_notifications(&event(0), text(1))),
            "decide" => json!(reminders::decide(&event(0), &with[1], with[2] == true, text(3))),
            "same_notifications" => json!(reminders::same_notifications(&notifications(0), &notifications(1))),
            "default_notifications" => json!(reminders::default_notifications(&with[0], with[1] == true)),
            "alarm_blocks" => json!(reminders::alarm_blocks(text(0))),
            "parse_alarms" => reminders::parse_alarms(&texts(0)).iter().map(Component::to_json).collect(),
            "reminders_of" => json!(reminders::reminders_of(&with[0], with[1] == true, &with[2], with[3].as_str(), with[4].as_str()).expect("reminders")),
            "busy_periods" => json!(busy::busy_periods(text(0), number(1), number(2), &texts(3)).expect("busy")),
            "merge_busy_periods" => json!(busy::merge_busy_periods(&serde_json::from_value::<Vec<_>>(with[0].clone()).expect("periods"), number(1), number(2))),
            "series_last_end" => json!(busy::series_last_end(&event(0))),
            "conference_of" => json!(video::conference_of(&event(0))),
            "set_conference" => {
                let mut event = event(0);
                video::set_conference(&mut event, conference(1).as_ref());
                event.to_json()
            }
            "conference_lines" => json!(video::conference_lines(conference(0).as_ref())),
            "conference_removal_lines" => json!(video::conference_removal_lines()),
            "conference_in_text" => json!(video::conference_in_text(text(0))),
            "description_without_conference" => json!(video::description_without_conference(text(0))),
            "description_with_conference" => json!(video::description_with_conference(text(0), conference(1).as_ref())),
            "provider_of_location" => json!(video::provider_of_location(text(0))),
            "meet_url" => json!(video::meet_url(text(0), text(1))),
            "parse_meet_url" => video::parse_meet_url(text(0)).map_or(Value::Null, |(name, password)| json!({ "linkName": name, "password": password })),
            "supported_tzid" => json!(zones::supported_tzid(text(0))),
            "with_supported_zones" => zones::with_supported_zones(event(0)).to_json(),
            "proton_colour" => json!(colours::proton_colour(text(0), with[1].as_str())),
            _ => panic!("unknown function: {function}"),
        }
    }
}
