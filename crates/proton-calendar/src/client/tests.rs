//! The offline suites of the TypeScript library for these parts: client/scripts/{session,sign-in,app-identity,
//! change-feed}-test.ts. No network, no account. Unlike there, the password sign-in itself (SRP) is real too: Proton's
//! crate has the server's side, and a modulus with Proton's signature is public in its examples.

use std::{sync::atomic::{AtomicU64, Ordering::SeqCst}, time::Duration};

use proton_srp::{RPGPVerifier, SRPAuth, SRPVerifierB64, ServerClientProof, ServerClientVerifier, ServerInteraction};

use super::*;

const MODULUS: &str = "-----BEGIN PGP SIGNED MESSAGE-----\nHash: SHA256\n\nW2z5HBi8RvsfYzZTS7qBaUxxPhsfHJFZpu3Kd6s1JafNrCCH9rfvPLrfuqocxWPgWDH2R8neK7PkNvjxto9TStuY5z7jAzWRvFWN9cQhAKkdWgy0JY6ywVn22+HFpF4cYesHrqFIKUPDMSSIlWjBVmEJZ/MusD44ZT29xcPrOqeZvwtCffKtGAIjLYPZIEbZKnDM1Dm3q2K/xS5h+xdhjnndhsrkwm9U9oyA2wxzSXFL+pdfj2fOdRwuR5nW0J2NFrq3kJjkRmpO/Genq1UW+TEknIWAb6VzJJJA244K/H8cnSx2+nSNZO3bbo6Ys228ruV9A8m6DhxmS+bihN3ttQ==\n-----BEGIN PGP SIGNATURE-----\nVersion: ProtonMail\nComment: https://protonmail.com\n\nwl4EARYIABAFAlwB1j0JEDUFhcTpUY8mAAD8CgEAnsFnF4cF0uSHKkXa1GIa\nGO86yMV4zDZEZcDSJo0fgr8A/AlupGN9EdHlsrZLmTA1vhIx+rOgxdEff28N\nkvNM7qIK\n=q6vu\n-----END PGP SIGNATURE-----";
const LOGIN_PASSWORD: &str = "login-secret";
const MAILBOX_PASSWORD: &str = "mailbox-secret";

/// Proton, as far as these tests go: sessions, a second factor, two accounts' keys, and whatever `routes` adds.
struct FakeProton {
    inner: Mutex<Inner>,
    /// What the keys are locked with, and the account's key, calendar key and their passphrase (tests/recorded/account.json).
    account: Json,
}

type Route = Box<dyn Fn(&str, &Request) -> Option<(u16, Json)> + Send>;

struct Inner {
    log: Vec<Request>,
    valid: String,
    refresh: String,
    renewals: u64,
    refuse_renewal: bool,
    renewal_takes: Duration,
    two_factor: i64,
    password_mode: i64,
    captcha: bool,
    server: Option<ServerInteraction>,
    routes: Route,
}

fn fixture() -> Json {
    serde_json::from_str(include_str!("../../tests/recorded/account.json")).expect("recorded account")
}

impl FakeProton {
    fn new() -> Arc<Self> {
        Arc::new(FakeProton {
            account: fixture(),
            inner: Mutex::new(Inner {
                log: vec![], valid: "access-1".into(), refresh: "refresh-1".into(), renewals: 0, refuse_renewal: false, renewal_takes: Duration::ZERO, two_factor: 0, password_mode: 1, captcha: false, server: None,
                routes: Box::new(|_, _| None),
            }),
        })
    }

    fn set(&self, change: impl FnOnce(&mut Inner)) {
        change(&mut self.inner.lock().expect("lock"));
    }

    fn log(&self) -> Vec<Request> {
        self.inner.lock().expect("lock").log.clone()
    }

    fn asked(&self, path: &str) -> Vec<Request> {
        self.log().into_iter().filter(|request| path_of(request).ends_with(path)).collect()
    }

    fn verifier() -> SRPVerifierB64 {
        static VERIFIER: std::sync::LazyLock<SRPVerifierB64> = std::sync::LazyLock::new(|| SRPAuth::generate_verifier(&RPGPVerifier::default(), LOGIN_PASSWORD, None, MODULUS).expect("verifier").into());
        VERIFIER.clone()
    }

    fn answer(&self, request: &Request) -> (u16, Json) {
        let mut inner = self.inner.lock().expect("lock");
        let path = path_of(request);
        let body = request.body.clone().unwrap_or_default();
        let auth = request.header("Authorization").unwrap_or("").to_string();
        match path.as_str() {
            "/core/v4/auth/info" => {
                let verifier = Self::verifier();
                let known = ServerClientVerifier::try_from(&verifier).expect("verifier");
                let mut server = ServerInteraction::new_with_modulus_extractor(&RPGPVerifier::default(), MODULUS, &known).expect("server");
                let ephemeral = server.generate_challenge().encode_b64();
                inner.server = Some(server);
                return (200, json!({ "Code": 1000, "Modulus": MODULUS, "ServerEphemeral": ephemeral, "Version": 4, "Salt": verifier.salt, "SRPSession": "srp-1" }));
            }
            "/auth/v4" => {
                if inner.captcha && request.header("x-pm-human-verification-token").is_none() {
                    return (422, json!({ "Code": 9001, "Error": "For security reasons, please complete CAPTCHA.", "Details": { "HumanVerificationToken": "hv-1", "HumanVerificationMethods": ["captcha"], "Title": "Human Verification" } }));
                }
                let text = |field: &str| body[field].as_str().unwrap_or("").to_string();
                let proof = ServerClientProof::new(&text("ClientEphemeral"), &text("ClientProof")).expect("proof");
                let Ok(server_proof) = inner.server.take().expect("info first").verify_proof(&proof) else {
                    return (422, json!({ "Code": 8002, "Error": "Incorrect login credentials. Please try again" }));
                };
                inner.valid = "access-1".into();
                inner.refresh = "refresh-1".into();
                return (200, json!({ "Code": 1000, "UID": "uid-1", "AccessToken": inner.valid, "RefreshToken": inner.refresh, "ServerProof": server_proof.encode_b64(), "PasswordMode": inner.password_mode, "2FA": { "Enabled": inner.two_factor } }));
            }
            "/core/v4/auth/2fa" => {
                return if auth == "Bearer access-1" && body["TwoFactorCode"] == "123456" { (200, json!({ "Code": 1000 })) } else { (422, json!({ "Code": 8002, "Error": "Incorrect login credentials. Please try again." })) };
            }
            "/auth/v4/refresh" => {
                inner.renewals += 1;
                if inner.refuse_renewal || body["RefreshToken"] != inner.refresh.as_str() || request.header("x-pm-uid") != Some("uid-1") {
                    return (400, json!({ "Code": 10013, "Error": "Invalid refresh token" }));
                }
                inner.valid = format!("access-{}", inner.renewals + 1);
                inner.refresh = format!("refresh-{}", inner.renewals + 1);
                return (200, json!({ "Code": 1000, "AccessToken": inner.valid, "RefreshToken": inner.refresh, "UID": "uid-1" }));
            }
            _ if auth != format!("Bearer {}", inner.valid) => return (401, json!({ "Code": 401, "Error": "Invalid access token" })),
            _ => {}
        }
        if let Some(answer) = (inner.routes)(&path, request) {
            return answer;
        }
        let locked = &self.account[if inner.password_mode == 2 { "mailbox" } else { "login" }];
        match path.as_str() {
            "/core/v4/auth" if request.method == "DELETE" => {
                inner.valid = "revoked".into();
                inner.refuse_renewal = true;
                (200, json!({ "Code": 1000 }))
            }
            "/core/v4/users" => (200, json!({ "Code": 1000, "User": locked["user"] })),
            "/core/v4/addresses" => (200, json!({ "Code": 1000, "Addresses": locked["addresses"] })),
            "/core/v4/keys/salts" => (200, json!({ "Code": 1000, "KeySalts": locked["salts"] })),
            "/calendar/v1" => (200, json!({ "Code": 1000, "Calendars": [{ "ID": "cal-1", "Type": 0, "Owner": { "Email": "tobi@proton.test" }, "Members": [{ "ID": "m", "Name": "Cal", "Email": "tobi@proton.test", "Permissions": 127, "Display": 1 }] }] })),
            "/calendar/v2/cal-1/bootstrap" => (200, self.account["bootstrap"].clone()),
            _ => (404, json!({ "Code": 2501, "Error": "Not found" })),
        }
    }
}

fn path_of(request: &Request) -> String {
    url::Url::parse(&request.url).expect("url").path().to_string()
}

impl Transport for FakeProton {
    fn send(&self, request: Request) -> Pending<'_, Result<Answer>> {
        Box::pin(async move {
            self.set(|inner| inner.log.push(request.clone()));
            if path_of(&request).ends_with("/refresh") {
                let takes = self.inner.lock().expect("lock").renewal_takes;
                tokio::time::sleep(takes).await;
            }
            tokio::task::yield_now().await;
            let (status, data) = self.answer(&request);
            Ok(Answer { status, data, ..Default::default() })
        })
    }
}

/// Keeps every session and answers Proton's questions in turn.
#[derive(Default)]
struct Bridge {
    sessions: Mutex<Vec<Session>>,
    codes: Mutex<Vec<&'static str>>,
    mailbox: Mutex<Vec<&'static str>>,
    asked: Mutex<Vec<SecondFactorRequest>>,
    asked_mailbox: Mutex<Vec<bool>>,
}

impl Owner for Bridge {
    fn session(&self, session: &Session) {
        self.sessions.lock().expect("lock").push(session.clone());
    }
    fn second_factor(&self, request: SecondFactorRequest) -> Pending<'_, Option<String>> {
        self.asked.lock().expect("lock").push(request);
        let mut codes = self.codes.lock().expect("lock");
        let code = (!codes.is_empty()).then(|| codes.remove(0).to_string());
        Box::pin(async { code })
    }
    fn mailbox_password(&self, wrong: bool) -> Pending<'_, Option<String>> {
        self.asked_mailbox.lock().expect("lock").push(wrong);
        let mut answers = self.mailbox.lock().expect("lock");
        let answer = (!answers.is_empty()).then(|| answers.remove(0).to_string());
        Box::pin(async { answer })
    }
}

fn session() -> Session {
    Session { uid: "uid-1".into(), access_token: "access-1".into(), refresh_token: "refresh-1".into(), key_password: None, password_mode: None }
}

fn credentials() -> Credentials {
    Credentials { username: "tobi@proton.test".into(), password: LOGIN_PASSWORD.into(), ..Default::default() }
}

fn client(proton: &Arc<FakeProton>, credentials: Credentials) -> (Arc<Client>, Arc<Bridge>) {
    let bridge = Arc::new(Bridge::default());
    (Arc::new(Client::new(credentials, proton.clone(), bridge.clone())), bridge)
}

/// A client in the middle of its work: with a session, nothing read yet.
fn signed_in(proton: &Arc<FakeProton>) -> (Arc<Client>, Arc<Bridge>) {
    let (client, bridge) = client(proton, credentials());
    client.set_session(Some(session()));
    (client, bridge)
}

async fn get(client: &Client, path: &str) -> Result<Answer> {
    client.send("GET", path, &[], None).await
}

// --- session-test.ts: renewal, resuming, signing out

#[tokio::test(start_paused = true)]
async fn an_expired_access_is_renewed_once() {
    let proton = FakeProton::new();
    let (client, bridge) = signed_in(&proton);
    assert_eq!(get(&client, "core/v4/users").await.expect("answer").status, 200);
    assert!(proton.asked("/refresh").is_empty(), "a valid access token: no renewal");
    proton.set(|inner| inner.valid = "another".into());
    assert_eq!(get(&client, "core/v4/users").await.expect("answer").status, 200, "401: renewed and sent again");
    let renewal = proton.asked("/refresh").remove(0).body.expect("body");
    assert_eq!((&renewal["GrantType"], &renewal["ResponseType"], &renewal["RefreshToken"], &renewal["UID"]), (&json!("refresh_token"), &json!("token"), &json!("refresh-1"), &json!("uid-1")), "as Proton's apps send it");
    assert_eq!(proton.log().last().expect("request").header("Authorization"), Some("Bearer access-2"), "sent again with the new access token");
    let handed = bridge.sessions.lock().expect("lock").last().cloned().expect("a session");
    assert_eq!((handed.access_token.as_str(), handed.refresh_token.as_str()), ("access-2", "refresh-2"), "the new (single-use) refresh token is handed over");
    assert_eq!((client.request_stats().session_renewals, client.request_stats().answers["401"]), (1, 1), "counted");
}

#[tokio::test(start_paused = true)]
async fn several_at_once_renew_once() {
    let proton = FakeProton::new();
    let (client, _) = signed_in(&proton);
    proton.set(|inner| (inner.valid, inner.renewal_takes) = ("another".into(), Duration::from_secs(2)));
    let (a, b, c) = tokio::join!(get(&client, "calendar/v1"), get(&client, "calendar/v1"), get(&client, "calendar/v1"));
    assert!([a, b, c].into_iter().all(|answer| answer.is_ok_and(|answer| answer.status == 200)));
    assert_eq!(proton.asked("/refresh").len(), 1, "three requests get 401 at once: one renewal");
}

#[tokio::test(start_paused = true)]
async fn a_refused_renewal_ends_the_session() {
    let proton = FakeProton::new();
    let (client, _) = signed_in(&proton);
    proton.set(|inner| (inner.valid, inner.refuse_renewal) = ("another".into(), true));
    let (a, b) = tokio::join!(get(&client, "core/v4/users"), get(&client, "core/v4/users"));
    assert!(matches!((a, b), (Err(Error::SessionExpired(_)), Err(Error::SessionExpired(_)))));
    assert_eq!(proton.asked("/refresh").len(), 1, "and Proton is asked once, not by every request that was waiting");
}

#[tokio::test(start_paused = true)]
async fn signing_out() {
    let proton = FakeProton::new();
    let (client, _) = signed_in(&proton);
    client.sign_out().await;
    assert!(proton.log().iter().any(|request| request.method == "DELETE" && path_of(request) == "/core/v4/auth"), "ends the session at Proton");
    assert!(client.session().is_none(), "and forgets it");

    // A renewal that finishes after signing out is nobody's.
    let proton = FakeProton::new();
    let (client, bridge) = signed_in(&proton);
    proton.set(|inner| (inner.valid, inner.renewal_takes) = ("another".into(), Duration::from_secs(2)));
    let request = { let client = client.clone(); tokio::spawn(async move { get(&client, "core/v4/users").await }) };
    tokio::time::sleep(Duration::from_secs(1)).await;
    client.set_session(None);
    assert!(request.await.expect("task").is_err());
    assert!(bridge.sessions.lock().expect("lock").is_empty() && client.session().is_none(), "not handed over, not kept");
}

// --- sign-in-test.ts, and starting with a saved session

#[tokio::test(start_paused = true)]
async fn the_password_sign_in() {
    let proton = FakeProton::new();
    let (client, bridge) = client(&proton, credentials());
    client.connect().await.expect("signed in");
    let key_password = proton.account["login"]["keyPassword"].as_str().expect("recorded").to_string();
    let saved = bridge.sessions.lock().expect("lock").last().cloned().expect("a session");
    assert_eq!((saved.key_password, saved.password_mode, saved.refresh_token.as_str()), (Some(key_password), Some(1), "refresh-1"), "handed over with the key password Proton derives");
    assert_eq!(client.account().expect("account").keys.user.len(), 1, "the keys are unlocked");
    assert_eq!((client.request_stats().sign_ins, client.request_stats().resumed_session), (1, false));
    assert!(proton.asked("/auth/2fa").is_empty(), "no second factor asked");

    let (wrong, _) = self::client(&proton, Credentials { password: "wrong".into(), ..credentials() });
    let error = wrong.connect().await.expect_err("refused");
    assert!(error.to_string().contains("Incorrect login credentials"), "{error}");
}

#[tokio::test(start_paused = true)]
async fn a_captcha_first() {
    let proton = FakeProton::new();
    proton.set(|inner| inner.captcha = true);
    let (first, _) = client(&proton, credentials());
    let Err(Error::HumanVerification(challenge)) = first.connect().await else { panic!("Proton wants a CAPTCHA") };
    assert_eq!((challenge.token.as_str(), challenge.token_type.as_deref()), ("hv-1", Some("captcha")));
    let (second, _) = client(&proton, Credentials { human_verification: Some(("solved".into(), "captcha".into())), ..credentials() });
    second.connect().await.expect("signed in");
    let request = proton.asked("/auth/v4").pop().expect("request");
    assert_eq!((request.header("x-pm-human-verification-token"), request.header("x-pm-human-verification-token-type")), (Some("solved"), Some("captcha")));
}

#[tokio::test(start_paused = true)]
async fn the_second_factor() {
    let proton = FakeProton::new();
    proton.set(|inner| inner.two_factor = 1);
    let (client, bridge) = self::client(&proton, credentials());
    *bridge.codes.lock().expect("lock") = vec!["000000", "123 456"];
    client.connect().await.expect("signed in after the right code");
    let asked = bridge.asked.lock().expect("lock").clone();
    assert_eq!(asked.iter().map(|request| (request.totp, request.security_key, request.wrong)).collect::<Vec<_>>(), [(true, false, false), (true, false, true)], "a refused code is asked again as wrong");
    let sent = proton.asked("/auth/2fa");
    assert_eq!(sent.iter().map(|request| request.body.clone().expect("body")["TwoFactorCode"].clone()).collect::<Vec<_>>(), [json!("000000"), json!("123456")], "both sent, spaces removed");
    assert!(sent.iter().all(|request| request.header("Authorization") == Some("Bearer access-1")), "with the new session");

    for (codes, enabled, says) in [(vec![], 1, "asks for a second factor"), (vec![], 2, "security key only"), (vec!["999999"], 1, "not accepted")] {
        proton.set(|inner| inner.two_factor = enabled);
        let (client, bridge) = self::client(&proton, credentials());
        *bridge.codes.lock().expect("lock") = codes;
        let Err(Error::TwoFactorRequired { totp, security_key, message }) = client.connect().await else { panic!("{says}") };
        assert!(message.contains(says) && totp == (enabled == 1) && security_key == (enabled == 2), "{message}");
    }
}

#[tokio::test(start_paused = true)]
async fn two_passwords() {
    let proton = FakeProton::new();
    proton.set(|inner| inner.password_mode = 2);
    let (client, bridge) = self::client(&proton, credentials());
    *bridge.mailbox.lock().expect("lock") = vec!["wrong-mailbox", MAILBOX_PASSWORD];
    client.connect().await.expect("signed in");
    assert_eq!(*bridge.asked_mailbox.lock().expect("lock"), [false, true], "asked for; a wrong one asked again");
    assert_eq!(client.session().expect("session").key_password.as_deref(), proton.account["mailbox"]["keyPassword"].as_str(), "unlocked with the mailbox password");
    assert_eq!(proton.asked("/keys/salts").len(), 1, "the salts read once");

    let (client, _) = self::client(&proton, credentials());
    let error = client.connect().await.expect_err("gave up");
    assert!(matches!(&error, Error::MailboxPasswordRequired(message) if message.contains("mailbox password")), "{error}");
}

#[tokio::test(start_paused = true)]
async fn resuming() {
    let proton = FakeProton::new();
    let key_password = proton.account["login"]["keyPassword"].as_str().map(str::to_string);
    let with = |session: Session, password: &str| Credentials { session: Some(session), password: password.into(), ..credentials() };
    let saved = Session { key_password: key_password.clone(), password_mode: Some(1), ..session() };

    let (client, bridge) = self::client(&proton, with(saved.clone(), ""));
    client.connect().await.expect("resumed without a password");
    assert!(proton.asked("/keys/salts").is_empty() && proton.asked("/auth/info").is_empty(), "no salts read (a renewed token lacks the scope), no sign-in");
    assert!(client.request_stats().resumed_session && bridge.sessions.lock().expect("lock").len() == 1, "noted, and the session handed over");

    let (older, _) = self::client(&proton, with(session(), LOGIN_PASSWORD));
    older.connect().await.expect("resumed");
    assert!(proton.asked("/keys/salts").len() == 1 && older.request_stats().sign_ins == 0, "saved by an older version: salts and the password, still no sign-in");

    let (changed, _) = self::client(&proton, with(Session { key_password: Some("stale".into()), ..saved.clone() }, LOGIN_PASSWORD));
    changed.connect().await.expect("signed in");
    assert_eq!((changed.request_stats().sign_ins, changed.request_stats().resumed_session), (1, false), "a stale key password: signed in with the password");

    proton.set(|inner| (inner.valid, inner.refuse_renewal) = ("another".into(), true));
    let (ended, _) = self::client(&proton, with(saved.clone(), LOGIN_PASSWORD));
    ended.connect().await.expect("signed in");
    assert_eq!(ended.request_stats().sign_ins, 1, "a saved session that has ended: the password sign-in instead");
    proton.set(|inner| inner.valid = "another".into());
    let (no_password, _) = self::client(&proton, with(saved.clone(), ""));
    assert!(matches!(no_password.connect().await, Err(Error::SessionExpired(_))), "and without a password: sign in again");
}

#[tokio::test(start_paused = true)]
async fn a_saved_session_is_not_given_up_lightly() {
    let saved = |proton: &FakeProton| Credentials { session: Some(Session { key_password: proton.account["login"]["keyPassword"].as_str().map(str::to_string), ..session() }), ..credentials() };
    let proton = FakeProton::new();
    proton.set(|inner| inner.routes = Box::new(|path, _| (path == "/core/v4/users").then(|| (502, json!({ "Code": 502 })))));
    let (client, _) = self::client(&proton, saved(&proton));
    let error = client.connect().await.expect_err("server trouble");
    assert!(error.is_server_trouble() && proton.asked("/auth/info").is_empty(), "server trouble while resuming: an error, not a password sign-in that would abandon the session ({error})");

    let proton = FakeProton::new();
    let (client, _) = self::client(&proton, Credentials { username: "someone@proton.test".into(), ..saved(&proton) });
    client.connect().await.expect("signed in");
    assert_eq!(client.request_stats().sign_ins, 1, "a saved session of another account: the password sign-in instead");
}

// --- app-identity-test.ts

#[tokio::test(start_paused = true)]
async fn every_request_carries_the_apps_own_name() {
    let proton = FakeProton::new();
    let own = Identity { app_version: "Other".into(), user_agent: "NeutronCalendarBridge/0.50.0 (macOS; +https://example.test)".into() };
    let (client, _) = self::client(&proton, Credentials { identity: own.clone(), ..credentials() });
    client.connect().await.expect("signed in");
    proton.set(|inner| inner.valid = "another".into());
    get(&client, "core/v4/users").await.expect("answer");
    let log = proton.log();
    assert_eq!(path_of(&log[0]), "/core/v4/auth/info", "the sign-in starts with the auth info, no anonymous session first");
    assert!(log[0].header("Authorization").is_none() && log[0].header("x-pm-uid").is_none());
    assert!(log[0].body.as_ref().is_some_and(|body| body.get("Payload").is_none()), "no device fingerprint");
    assert!(log.iter().any(|request| path_of(request).ends_with("/refresh")));
    for request in &log {
        assert_eq!((request.header("x-pm-appversion"), request.header("User-Agent")), (Some("Other"), Some(own.user_agent.as_str())), "{}", path_of(request));
        assert!(["Origin", "Referer", "Cookie"].iter().all(|name| request.header(name).is_none()), "no browser-like headers");
        let all = format!("{:?}", request.headers).to_lowercase();
        assert!(!["ios", "iphone", "protonmail/", "web-account"].iter().any(|name| all.contains(name)), "nothing of a Proton app: {all}");
    }
    let (library, _) = self::client(&FakeProton::new(), credentials());
    assert!(library.headers(None, false).iter().any(|(name, value)| *name == "User-Agent" && value.starts_with(concat!("proton-calendar-client/", env!("CARGO_PKG_VERSION")))), "without an app's name: the library's own");
}

#[test]
fn locales() {
    for (given, sent) in [("de-DE", "de_DE"), ("en", "en_US"), ("zh-Hans-CN", "zh_CN"), ("es-419", "es_419"), ("nl_NL.UTF-8", "nl_NL"), ("", "en_US"), ("C", "en_US")] {
        assert_eq!(locale_of(given), sent, "{given}");
    }
}

// --- change-feed-test.ts

fn event(id: &str, uid: &str) -> Json {
    json!({ "ID": id, "UID": uid, "CalendarID": "cal-1", "StartTime": 1_800_000_000, "EndTime": 1_800_003_600, "RRule": null, "RecurrenceID": null, "ModifyTime": 1_799_999_000 })
}

#[test]
fn feed_pages_are_folded() {
    let mut changes = crate::feed::CalendarChanges::new("cal-1", "c0");
    let more = changes.apply(&json!({ "CalendarModelEventID": "c1", "More": 1, "CalendarEvents": [{ "ID": "e1", "Action": 1, "Event": event("e1", "uid-1") }, { "ID": "e2", "Action": 2, "Event": event("e2", "uid-2") }, { "ID": "e3", "Action": 0 }] })).expect("page");
    assert!(more && changes.cursor == "c1", "first page: cursor moved on, More noted");
    let (mut series, mut later) = (event("e3", "uid-3"), event("e2", "uid-2"));
    series["RRule"] = json!("FREQ=WEEKLY");
    later["ModifyTime"] = json!(1_800_000_500);
    let more = changes.apply(&json!({ "CalendarModelEventID": "c2", "More": 0, "CalendarKeys": [{ "ID": "k" }], "CalendarEvents": [{ "ID": "e1", "Action": 0 }, { "ID": "e3", "Action": 1, "Event": series }, { "ID": "e2", "Action": 2, "Event": later }] })).expect("page");
    assert!(!more && changes.cursor == "c2" && changes.requests == 2);
    assert_eq!(changes.deleted.iter().collect::<Vec<_>>(), ["e1"], "created then deleted = deleted");
    assert_eq!(changes.changed.keys().collect::<Vec<_>>(), ["e2", "e3"], "deleted then created again = changed");
    assert_eq!((changes.changed["e2"].modify_time, changes.changed["e3"].rrule.as_deref()), (1_800_000_500, Some("FREQ=WEEKLY")), "the later word counts; the series rule comes along");
    assert!(changes.keys_changed && !changes.refresh);
    changes.apply(&json!({ "CalendarModelEventID": "c3", "More": 0, "CalendarEvents": [{ "ID": "e9", "Action": 1 }] })).expect("page");
    assert!(changes.refresh, "an item without metadata asks for a full read");
    assert!(changes.apply(&json!("x")).is_err(), "no body: an error");

    let mut account = crate::feed::AccountChanges::new("a0");
    account.apply(&json!({ "EventID": "a1", "CalendarMembers": [{ "ID": "m" }], "Messages": [{ "ID": "msg" }] })).expect("page");
    assert!(account.calendars && account.mail && !account.addresses && !account.settings && account.cursor == "a1", "members count as calendars, messages as mail");
}

#[tokio::test(start_paused = true)]
async fn calendar_changes() {
    let proton = FakeProton::new();
    let keys_changed = Arc::new(AtomicU64::new(0));
    let changed = keys_changed.clone();
    proton.set(|inner| inner.routes = Box::new(move |path, _| {
        let page = match path.strip_prefix("/calendar/v1/cal-1/modelevents/")? {
            "latest" | "c2" => json!({ "CalendarModelEventID": "c2" }),
            "c0" => json!({ "CalendarModelEventID": "c1", "More": 1, "CalendarEvents": [{ "ID": "e1", "Action": 1, "Event": event("e1", "uid-1") }] }),
            "c1" if changed.load(SeqCst) == 1 => json!({ "CalendarModelEventID": "c2", "CalendarKeys": [{ "ID": "k" }] }),
            "c1" => json!({ "CalendarModelEventID": "c2", "CalendarEvents": [{ "ID": "e2", "Action": 0 }] }),
            "stuck" => json!({ "CalendarModelEventID": "stuck", "More": 1, "CalendarEvents": [] }),
            "trouble" => return Some((500, json!({ "Code": 500 }))),
            _ => return Some((422, json!({ "Code": 2001, "Error": "Invalid event ID" }))),
        };
        Some((200, page))
    }));
    let (client, _) = self::client(&proton, credentials());
    client.connect().await.expect("signed in");
    let start = client.calendar_changes("cal-1", None).await.expect("changes");
    assert!(!start.started && start.cursor == "c2" && start.requests == 1, "no cursor: the current one, nothing listed");
    let changes = client.calendar_changes("cal-1", Some("c0")).await.expect("changes");
    assert_eq!((changes.started, changes.cursor.as_str(), changes.requests, changes.changed.len(), changes.deleted.len()), (true, "c2", 2, 1, 1), "pages followed to the last cursor");
    assert!(client.state().calendars.contains_key("cal-1"), "the keys are kept while they did not change");
    let quiet = client.calendar_changes("cal-1", Some("c2")).await.expect("changes");
    assert!(quiet.started && quiet.changed.is_empty() && quiet.deleted.is_empty() && quiet.requests == 1, "nothing new: one request");
    let lost = client.calendar_changes("cal-1", Some("gone")).await.expect("changes");
    assert!(lost.started && lost.refresh && lost.cursor == "c2" && lost.requests == 2, "a refused cursor: a fresh one and a full read asked");
    assert_eq!(client.calendar_changes("cal-1", Some("stuck")).await.expect("changes").requests, 1, "More set but the cursor not moving: stopped after one page");
    keys_changed.store(1, SeqCst);
    client.calendar_changes("cal-1", Some("c0")).await.expect("changes");
    assert!(!client.state().calendars.contains_key("cal-1"), "keys changed: read again on the next use");
    assert!(matches!(client.calendar_changes("cal-1", Some("trouble")).await, Err(Error::Api { status: 500, .. })), "a server error is passed on, the cursor kept by the caller");
}

#[tokio::test(start_paused = true)]
async fn account_changes() {
    let proton = FakeProton::new();
    proton.set(|inner| inner.routes = Box::new(|path, _| {
        if path == "/core/v4/events/latest" {
            return Some((200, json!({ "EventID": "a3" })));
        }
        Some(match path.strip_prefix("/core/v5/events/")? {
            "a0" => (200, json!({ "EventID": "a1", "More": 1, "Calendars": [{ "ID": "cal-2" }] })),
            "a1" => (200, json!({ "EventID": "a2", "More": 1, "Addresses": [{ "ID": "ad-1" }] })),
            "a2" => (200, json!({ "EventID": "a3", "Messages": [{ "ID": "msg" }] })),
            "a3" => (200, json!({ "EventID": "a3" })),
            _ => (400, json!({ "Code": 2000 })),
        })
    }));
    let (client, _) = self::client(&proton, credentials());
    client.connect().await.expect("signed in");
    let reads = || proton.asked("/core/v4/addresses").len();
    assert!(!client.account_changes(None).await.expect("changes").started);
    let changes = client.account_changes(Some("a0")).await.expect("changes");
    assert!(changes.started && changes.cursor == "a3" && changes.requests == 3 && changes.calendars && changes.addresses && changes.mail && !changes.settings && !changes.refresh);
    assert_eq!(reads(), 2, "the addresses are read again right away");
    assert!(client.list_addresses().iter().map(|address| address.email.as_str()).eq(["tobi@proton.test", "tobi@pm.test"]), "active ones first, in Proton's order");
    let quiet = client.account_changes(Some("a3")).await.expect("changes");
    assert!(!quiet.calendars && !quiet.mail && quiet.requests == 1 && reads() == 2, "nothing new: nothing read again");
    let lost = client.account_changes(Some("old")).await.expect("changes");
    assert!(lost.refresh && lost.calendars && lost.mail && lost.cursor == "a3" && reads() == 3, "a refused cursor: everything marked changed, a fresh cursor");
}

/// A part Proton keeps in clear, so that no key is needed here (encrypted ones: tests/recorded.rs).
fn readable(id: &str, title: &str) -> Json {
    let mut event = event(id, id);
    event["SharedEvents"] = json!([{ "Type": 0, "Data": format!("BEGIN:VEVENT\r\nUID:{id}\r\nDTSTART:20270115T080000Z\r\nSUMMARY:{title}\r\nEND:VEVENT") }]);
    event
}

#[tokio::test(start_paused = true)]
async fn unchanged_events_are_decrypted_once() {
    let proton = FakeProton::new();
    let (client, _) = self::client(&proton, credentials());
    client.connect().await.expect("signed in");
    let mut broken = event("broken", "uid-b");
    broken["SharedEvents"] = json!([{ "Type": 3, "Data": "AAAA", "Signature": "x" }]);
    let (e1, e2) = (readable("e1", "eins"), readable("e2", "zwei"));
    let decrypt = |events: Vec<Json>| client.decrypt("cal-1", events);
    let first = decrypt(vec![e1.clone(), e2.clone(), broken.clone()]).await.expect("events");
    assert_eq!(first.iter().map(|event| event.title.as_str()).collect::<Vec<_>>(), ["eins", "zwei"], "the broken one is left out");
    let second = decrypt(vec![e1.clone(), e2.clone()]).await.expect("events");
    assert!(Arc::ptr_eq(&first[0].decrypted, &second[0].decrypted) && client.decrypt_stats().decrypted == 3, "unchanged: the same objects");
    let mut moved = e2.clone();
    moved["StartTime"] = json!(1_800_000_100);
    let mut answered = e2.clone();
    answered["AttendeesInfo"] = json!({ "Attendees": [{ "Token": "t", "Status": 1 }], "MoreAttendees": 0 });
    for (changed, why) in [(readable("e1", "anders"), "a changed part"), (answered, "a guest's answer"), (moved, "moved"), (broken, "a failed one is tried again")] {
        let before = client.decrypt_stats().decrypted;
        decrypt(vec![changed]).await.expect("events");
        assert_eq!(client.decrypt_stats().decrypted, before + 1, "{why}: decrypted again");
    }
    assert_eq!(client.decrypt_stats(), DecryptStats { decrypted: 7, reused: 2, cached: 2 });
}

#[tokio::test(start_paused = true)]
async fn listing_events() {
    let proton = FakeProton::new();
    proton.set(|inner| inner.routes = Box::new(|path, request| {
        let query: HashMap<String, String> = url::Url::parse(&request.url).ok()?.query_pairs().into_owned().collect();
        if path.ends_with("/events/series/attendees") {
            return Some((200, json!({ "Attendees": [{ "Token": format!("page-{}", query["Page"]), "Status": 3 }], "MoreAttendees": i32::from(query["Page"] == "1") })));
        }
        if path != "/calendar/v1/cal-1/events" {
            return None;
        }
        let mut series = readable("series", "Serie");
        series["StartTime"] = json!(1_700_000_000);
        series["AttendeesInfo"] = json!({ "Attendees": [{ "Token": "page-0", "Status": 0 }], "MoreAttendees": 1 });
        Some((200, match query.get("Type").map(String::as_str) {
            Some("0") if query["Page"] == "0" => json!({ "Events": [readable("a", "A")], "More": 1 }),
            Some("0") => json!({ "Events": [readable("b", "B")], "More": 0 }),
            Some("2") => json!({ "Events": [series], "More": 0 }),
            Some(_) => json!({ "Events": [], "More": 0 }),
            None => json!({ "Events": [readable(&query["UID"], "by UID")] }),
        }))
    }));
    let (client, _) = self::client(&proton, credentials());
    client.connect().await.expect("signed in");
    let events = client.list_events("cal-1", 1_700_000_000, 1_700_000_000 + 100 * 86_400).await.expect("events");
    assert_eq!(events.iter().map(|event| event.event_id.as_str()).collect::<Vec<_>>(), ["series", "a", "b"], "every type and page, each event once, by start");
    assert_eq!(proton.asked("/cal-1/events").len(), 10, "four types (one of two pages) for each of two windows of at most 90 days");
    let answers = &events[0].raw["AttendeesInfo"];
    assert!(answers["Attendees"].as_array().is_some_and(|list| list.len() == 3) && answers["MoreAttendees"] == 0, "the other pages of the guests' answers: {answers}");
    client.list_events("cal-1", 1_700_000_000, 1_700_000_000 + 100 * 86_400).await.expect("events");
    assert_eq!(proton.asked("/cal-1/events").len(), 10, "asked again right away: not fetched again");
    assert_eq!(client.list_events_by_uid("cal-1", "x+y@z").await.expect("events")[0].title, "by UID");
}

/// client/scripts/invitation-language-test.ts, "the API policy" (its texts are compared in tests/recorded.rs).
#[tokio::test]
async fn the_language_of_invitations() {
    use super::{EmailPolicy, Mode};
    let (client, _) = signed_in(&FakeProton::new());
    let policy = |language: &str| EmailPolicy { mode: Mode::Test, allowlist: vec![" a@example.org ".into(), " ".into()], language: language.into() };
    assert_eq!(client.email_policy(), EmailPolicy { mode: Mode::Test, allowlist: vec![], language: "proton".into() }, "at first: nobody is emailed, Proton Calendar's language");
    client.configure_invitations(Some(policy("nl_NL")), None).expect("a known language");
    assert_eq!((client.email_policy().language.as_str(), client.email_policy().allowlist), ("nl_NL", vec!["a@example.org".to_string()]), "a fixed language is kept");
    let refused = client.configure_invitations(Some(policy("klingon")), None).expect_err("an unknown language").to_string();
    assert!(refused.contains("Unknown invitation email language: klingon") && client.email_policy().language == "nl_NL", "refused, the one before stays");
    client.configure_invitations(Some(policy("")), None).expect("no language");
    assert_eq!(client.email_policy().language, "proton", "left out: Proton Calendar's setting again");
}

/// Proton can save an event and answer with an error all the same (seen live): then it counts as saved, so that the next
/// try does not write it twice. What was not saved stays an error.
#[tokio::test(start_paused = true)]
async fn a_write_answered_with_an_error_is_looked_up() {
    for (saved, status) in [(true, 500), (false, 500), (true, 422)] {
        let proton = FakeProton::new();
        let stored = Arc::new(Mutex::new(Vec::<Json>::new()));
        let calendar = stored.clone();
        proton.set(|inner| inner.routes = Box::new(move |path, request| {
            let mut stored = calendar.lock().expect("lock");
            match path {
                "/calendar/v1/cal-1/events/sync" => {
                    let event = &request.body.as_ref()?["Events"][0]["Event"];
                    if saved {
                        stored.push(json!({ "ID": "made", "SharedEvents": event["SharedEventContent"] }));
                    }
                    Some((status, json!({ "Code": 2000, "Error": "Something went wrong" })))
                }
                "/calendar/v1/cal-1/events" => Some((200, json!({ "Code": 1000, "Events": *stored }))),
                _ => None,
            }
        }));
        let (client, _) = self::client(&proton, credentials());
        client.connect().await.expect("signed in");
        let event = super::EventData { title: "Zahnarzt".into(), start_time: 1_800_000_000, end_time: 1_800_003_600, timezone: "Europe/Amsterdam".into(), ..Default::default() };
        let made = client.create_event("cal-1", &event).await;
        assert_eq!(proton.asked("/events/sync").len(), 1, "written once");
        match (saved, status) {
            (true, 500) => assert_eq!(made.expect("saved"), "made", "found: saved"),
            _ => assert!(made.expect_err("an error").to_string().contains("Something went wrong"), "not there, or refused: an error"),
        }
        assert_eq!(proton.asked("/cal-1/events").len(), usize::from(status == 500), "a refusal is not looked up");
    }
}

/// Proton gives a plain event a UID of its own; the calendar app goes on with the one it made. When the event starts to
/// repeat, Proton refuses any UID but its own, and a changed occurrence with a lower sequence number than the series has
/// (both seen live; 1.0.x sends them).
#[tokio::test(start_paused = true)]
async fn an_event_that_starts_to_repeat_keeps_protons_uid() {
    let proton = FakeProton::new();
    let stored = Arc::new(Mutex::new(Json::Null));
    let calendar = stored.clone();
    proton.set(|inner| inner.routes = Box::new(move |path, request| {
        let mut stored = calendar.lock().expect("lock");
        match path {
            "/calendar/v1/cal-1/events/e1" => Some((200, json!({ "Code": 1000, "Event": *stored }))),
            "/calendar/v1/cal-1/events/sync" => {
                let events = request.body.as_ref()?["Events"].as_array()?.clone();
                if stored.is_null() {
                    let event = &events[0]["Event"];
                    *stored = json!({ "ID": "e1", "CalendarID": "cal-1", "SharedEvents": event["SharedEventContent"], "SharedKeyPacket": event["SharedKeyPacket"], "CalendarEvents": [] });
                    let clear = stored["SharedEvents"].to_string();
                    let uid = clear.split("UID:").nth(1)?.split("\\r").next()?.to_string();
                    stored["UID"] = uid.into();
                }
                Some((200, json!({ "Code": 1001, "Responses": vec![json!({ "Response": { "Code": 1000, "Event": { "ID": "x" } } }); events.len()] })))
            }
            _ => None,
        }
    }));
    let (client, _) = self::client(&proton, credentials());
    client.connect().await.expect("signed in");
    let plain = super::EventData { title: "Einmal".into(), start_time: 1_800_000_000, end_time: 1_800_003_600, timezone: "UTC".into(), ..Default::default() };
    client.create_event("cal-1", &plain).await.expect("made");
    let uid = stored.lock().expect("lock")["UID"].as_str().expect("a UID").to_string();
    let events = crate::events::incoming(
        "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:from-the-app\r\nDTSTART:20270115T080000Z\r\nDTEND:20270115T090000Z\r\nRRULE:FREQ=DAILY;COUNT=4\r\nEND:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:from-the-app\r\nRECURRENCE-ID:20270116T080000Z\r\nDTSTART:20270116T100000Z\r\nDTEND:20270116T110000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
    ).expect("events");
    let components = events.into_iter().zip([Some("e1".to_string()), None]).map(|(event, event_id)| super::SeriesComponent { event_id, event }).collect();
    assert_eq!(client.sync_series("cal-1", components, &[]).await.expect("written"), ["e1", "x"]);
    let body = proton.asked("/events/sync")[1].body.clone().expect("a body");
    let contents: Vec<String> = body["Events"].as_array().expect("events").iter().map(|event| event["Event"]["SharedEventContent"].to_string()).collect();
    assert_eq!(contents.len(), 2);
    let numbers: Vec<i64> = contents.iter().map(|clear| clear.split("SEQUENCE:").nth(1).and_then(|rest| rest.split("\\r").next()?.parse().ok()).expect("a sequence")).collect();
    assert!(numbers[1] >= numbers[0] && numbers[0] > 0, "{numbers:?}");
    assert!(contents.iter().all(|clear| clear.contains(&format!("UID:{uid}")) && !clear.contains("from-the-app")), "{uid}: {contents:?}");
}
