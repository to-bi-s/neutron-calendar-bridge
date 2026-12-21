//! The library behind a small command interface, so that the existing live tests (JavaScript) and the comparison with
//! the TypeScript library (compare/live.mjs) can drive it. One JSON object per line:
//!   in:  { "id": 1, "call": "listEvents", "with": { … } }
//!   out: { "id": 1, "result": … } or { "id": 1, "error": { "name", "message", "status"?, "retryAt"? } }
//!        { "session": { … } } whenever the session is new: whoever started this must keep it (refresh tokens are single-use)
//! With the argument `events`: an iCalendar text on stdin, its events on stdout, as the library takes them in.
//! The log goes to stderr. Secrets only travel through stdin and stdout, never through arguments.

mod calls;

use std::{io::{BufRead, Read, Write}, sync::{Arc, Mutex}};

use proton_calendar::{Client, Credentials, Error, Identity, Owner, SecondFactorRequest, Session, transport::{Http, Pending}};
use serde_json::{Value, json};

struct Log;
impl log::Log for Log {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.target().starts_with("proton_calendar")
    }
    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            eprintln!("{}", record.args());
        }
    }
    fn flush(&self) {}
}

fn say(line: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}").and_then(|()| out.flush());
}

/// Hands sessions over, and answers with the authenticator code it was given, once.
struct Keeper(Mutex<Option<String>>);
impl Owner for Keeper {
    fn session(&self, session: &Session) {
        say(&json!({ "session": session }));
    }
    fn second_factor(&self, _request: SecondFactorRequest) -> Pending<'_, Option<String>> {
        let code = self.0.lock().ok().and_then(|mut code| code.take());
        Box::pin(async { code })
    }
}

fn unknown(what: &str) -> Error {
    Error::Other(format!("unknown call: {what}"))
}

async fn connect(with: &Value) -> Result<Client, Error> {
    let text = |field: &str| with[field].as_str().map(str::to_string);
    let credentials = Credentials {
        username: text("username").unwrap_or_default(),
        password: text("password").unwrap_or_default(),
        session: serde_json::from_value(with["session"].clone()).ok(),
        human_verification: text("captcha").map(|token| (token, "captcha".into())),
        identity: text("userAgent").map_or_else(Identity::default, |user_agent| Identity { app_version: "Other".into(), user_agent }),
    };
    let client = Client::new(credentials, Arc::new(Http::new()?), Arc::new(Keeper(Mutex::new(text("twoFactorCode")))));
    client.connect().await?;
    Ok(client)
}

async fn run(client: &Client, call: &str, with: &Value) -> Result<Value, Error> {
    let text = |field: &str| with[field].as_str().unwrap_or("");
    let number = |field: &str| with[field].as_i64().unwrap_or(0);
    let json = |value: Result<Value, serde_json::Error>| value.map_err(|error| Error::Other(error.to_string()));
    match call {
        "listCalendars" => json(serde_json::to_value(client.list_calendars().await?)),
        "listAddresses" => json(serde_json::to_value(client.list_addresses())),
        "listEvents" => json(serde_json::to_value(client.list_events(text("calendarId"), number("start"), number("end")).await?)),
        "listEventsByUid" => json(serde_json::to_value(client.list_events_by_uid(text("calendarId"), text("uid")).await?)),
        "getCalendarChanges" => json(serde_json::to_value(client.calendar_changes(text("calendarId"), with["cursor"].as_str()).await?)),
        "getAccountChanges" => json(serde_json::to_value(client.account_changes(with["cursor"].as_str()).await?)),
        "listContactEmails" => json(serde_json::to_value(client.list_contact_emails().await?)),
        "getBusySchedule" => json(serde_json::to_value(client.busy_schedule(text("email"), number("start"), number("end"), text("timeZone")).await?)),
        "getInvitationIntake" => json(serde_json::to_value(client.invitation_intake().await?)),
        "getProtonInviteLocale" => Ok(json!(client.proton_invite_locale().await)),
        "getDecryptStats" => json(serde_json::to_value(client.decrypt_stats())),
        "getRequestStats" => json(serde_json::to_value(client.request_stats())),
        "configureInvitations" => {
            let policy = with["policy"].is_object().then(|| calls::take(&with["policy"])).transpose()?;
            client.configure_invitations(policy, with["prodId"].as_str())?;
            calls::give(client.email_policy())
        }
        "deferredEmailCount" => Ok(json!(client.deferred_emails())),
        // Any request, for what a test looks at itself.
        "request" => {
            let query: Vec<(&str, String)> = with["query"].as_object().into_iter().flatten().map(|(name, value)| (name.as_str(), value.as_str().map_or_else(|| value.to_string(), str::to_string))).collect();
            let method = ["GET", "POST", "PUT", "DELETE"].into_iter().find(|known| *known == text("method")).ok_or_else(|| unknown("this method"))?;
            client.api(method, text("path"), &query, with.get("body").filter(|body| !body.is_null())).await
        }
        "signOut" => {
            client.sign_out().await;
            Ok(Value::Null)
        }
        _ => calls::write(client, call, with).await,
    }
}

#[tokio::main]
async fn main() {
    if std::env::args().nth(1).as_deref() == Some("events") {
        let mut text = String::new();
        let _ = std::io::stdin().read_to_string(&mut text);
        say(&proton_calendar::events::incoming(&text).map_or_else(|error| json!({ "error": error }), |events| events.iter().map(proton_calendar::ical::Component::to_json).collect()));
        return;
    }
    let _ = log::set_logger(&Log).map(|()| log::set_max_level(log::LevelFilter::Info));
    let (send, mut lines) = tokio::sync::mpsc::unbounded_channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    let mut client: Option<Client> = None;
    while let Some(line) = lines.recv().await {
        let Ok(request) = serde_json::from_str::<Value>(&line) else {
            say(&json!({ "error": { "name": "Error", "message": "not a JSON line" } }));
            continue;
        };
        let (call, with) = (request["call"].as_str().unwrap_or(""), &request["with"]);
        let result = match (call, &client) {
            ("connect", _) => connect(with).await.map(|connected| {
                client = Some(connected);
                Value::Null
            }),
            (_, Some(client)) => run(client, call, with).await,
            (_, None) => Err(Error::Other("connect first".into())),
        };
        say(&match result {
            Ok(result) => json!({ "id": request["id"], "result": result }),
            Err(error) => {
                let mut about = json!({ "name": error.name(), "message": error.to_string() });
                match &error {
                    Error::Api { status, code, .. } => {
                        about["status"] = json!(status);
                        about["code"] = json!(code);
                    }
                    Error::RateLimited { retry_at, .. } => about["retryAt"] = json!(retry_at),
                    Error::HumanVerification(challenge) => about["challenge"] = json!(challenge),
                    _ => {}
                }
                json!({ "id": request["id"], "error": about })
            }
        });
    }
}
