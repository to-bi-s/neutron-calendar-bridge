//! The bridge for the TypeScript bridge's tests (compare/bridge-tests.mjs), which run unchanged: they make bridges, local
//! copies, servers … here by number, call them by the old names, and play Proton themselves.

mod fakes;
mod functions;
mod js;

use std::{collections::HashMap, future::Future, io::BufRead, path::PathBuf, pin::Pin, sync::{Arc, Mutex}, task::Poll};

use fakes::{FakeBridge, FakeHost, FakePing, FakeProton, FakeStorage, Served};
use js::{error_json, say};
use neutron_bridge::{
    accounts::{AccountManager, Parts},
    apps::{AppKind, CalendarApp, with_app},
    bridge::{AccountOptions, Bridge, Login, Options, PROFILE_IDENTIFIER, PromptAnswer, Put, RequestError, Saved, Siblings},
    config::{Config, ConfigFile, ConfigStore, Scope},
    keychain::SafeStorage,
    logs,
    mirror::{CalendarRecord, EventRecord, Keep, Mirror, OutboxItem},
    proton::{Error, Ping, Proton, ProtonPing, Result},
    schedule::PassKind,
    secrets::{Credentials, SavedSession, SecretStore},
    server::{self, Server},
};
use proton_calendar::{Owner, SecondFactorRequest, client::Appearance};
use serde_json::{Value as Json, json};

#[derive(Clone)]
enum Thing {
    Bridge(Arc<Bridge>, Arc<Mutex<Option<Arc<dyn Owner>>>>),
    Mirror(Arc<Mirror>),
    Secrets(Arc<SecretStore>),
    Config(Arc<ConfigStore>),
    Manager(Arc<AccountManager>),
    Server(Arc<Server>),
}

static THINGS: Mutex<Option<HashMap<u64, Thing>>> = Mutex::new(None);

fn keep(on: u64, thing: Thing) {
    THINGS.lock().expect("lock").get_or_insert_default().insert(on, thing);
}

fn thing(on: u64) -> Option<Thing> {
    kept(on).or_else(|| of_manager(on))
}

fn kept(on: u64) -> Option<Thing> {
    THINGS.lock().expect("lock").get_or_insert_default().get(&on).cloned()
}

fn text(value: &Json) -> String {
    value.as_str().unwrap_or("").into()
}

fn maybe(value: &Json) -> Option<String> {
    value.as_str().map(str::to_string)
}

fn take<T: serde::de::DeserializeOwned>(value: &Json) -> Result<T> {
    serde_json::from_value(value.clone()).map_err(|error| Error::other(format!("not understood: {error}: {value}")))
}

fn filled(default: Json, value: &Json) -> Json {
    let mut all = default;
    if let (Some(all), Some(given)) = (all.as_object_mut(), value.as_object()) {
        for (key, value) in given.iter().filter(|(_, value)| !value.is_null()) {
            all.insert(key.clone(), value.clone());
        }
    }
    all
}

pub fn calendar_record(value: &Json) -> Result<CalendarRecord> {
    let id = value["protonCalendarId"].clone();
    take(&filled(json!({ "protonCalendarId": id, "slug": "", "displayName": "", "color": "", "description": "", "visible": true, "removed": false, "ctag": "" }), value))
}

pub fn event_record(value: &Json) -> Result<EventRecord> {
    take(&filled(json!({
        "protonEventId": "", "protonCalendarId": "", "uid": "", "href": "", "etag": "", "contentHash": "", "serializedIcs": "", "title": "", "description": "", "location": "", "startTimestamp": 0,
        "endTimestamp": 0, "timezone": "UTC", "isAllDay": false, "modifiedTimestamp": 0, "deleted": false, "lastSyncedAt": 0
    }), value))
}

/// A saved event as the TypeScript service returns it: no ETag when the app is to read it again.
fn saved_json(saved: &Saved) -> Json {
    let mut row = json!(saved.row);
    if saved.read_again {
        row["etag"] = "".into();
    }
    row
}

fn appearance(value: &Json) -> Appearance {
    Appearance { name: maybe(&value["name"]), color: maybe(&value["color"]), description: maybe(&value["description"]), address: maybe(&value["address"]) }
}

fn pass_kind(value: &Json) -> PassKind {
    match value.as_str() {
        Some("refresh") => PassKind::Refresh,
        Some("login") => PassKind::Login,
        _ => PassKind::Auto,
    }
}

// ── Making things ──────────────────────────────────────────────────────────────

/// What the JavaScript side says about the accounts around a bridge.
struct FakeSiblings(u64);

impl Siblings for FakeSiblings {
    fn account_name(&self) -> String {
        js::ask_now(self.0, "accountName", json!([])).map(|name| text(&name)).unwrap_or_default()
    }
    fn label_for_notifications(&self) -> Option<String> {
        maybe(&js::ask_now(self.0, "labelForNotifications", json!([])).ok()?)
    }
    fn signed_in(&self) {
        let _ = js::ask_now(self.0, "onSignedIn", json!([]));
    }
}

/// The live run (compare/live-bridge.mjs): the test accounts at the real Proton.
fn is_live() -> bool {
    std::env::var_os("BRIDGE_LIVE").is_some()
}

type Asked = Arc<Mutex<Option<Arc<dyn Owner>>>>;

/// Each account of a manager gets a Proton of its own from the tests: they make a service for it.
struct FakeParts {
    on: u64,
    /// The accounts and the numbers of their services.
    made: Mutex<Vec<(String, u64, Asked)>>,
}

impl Parts for FakeParts {
    fn storage(&self) -> Box<dyn SafeStorage> {
        Box::new(FakeStorage)
    }
    fn proton(&self, id: &str, dir: &std::path::Path) -> Arc<dyn Proton> {
        let on = js::ask_now(self.on, "newService", json!([id, dir])).ok().and_then(|on| on.as_u64()).unwrap_or(0);
        let owner = Arc::new(Mutex::new(None));
        self.made.lock().expect("lock").push((id.into(), on, owner.clone()));
        if is_live() { Arc::new(fakes::RealProton::default()) } else { Arc::new(FakeProton { on, owner }) }
    }
    fn ping(&self, id: &str) -> Arc<dyn Ping> {
        if is_live() {
            return Arc::new(ProtonPing);
        }
        Arc::new(FakePing(self.made.lock().expect("lock").iter().rfind(|(known, ..)| known == id).map_or(0, |(_, on, _)| *on)))
    }
}

/// A bridge the manager made, under the number its service has on the JavaScript side.
fn of_manager(on: u64) -> Option<Thing> {
    let parts = PARTS.lock().expect("lock").get_or_insert_default().clone();
    for (manager, parts) in parts {
        let found = parts.made.lock().expect("lock").iter().find(|(_, number, _)| *number == on).cloned();
        let (Some((id, _, owner)), Some(Thing::Manager(manager))) = (found, kept(manager)) else { continue };
        let bridge = manager.by_id(&id).or_else(|| manager.pending().filter(|pending| pending.account_id() == Some(&id)))?;
        let thing = Thing::Bridge(bridge, owner);
        keep(on, thing.clone());
        return Some(thing);
    }
    None
}

static PARTS: Mutex<Option<HashMap<u64, Arc<FakeParts>>>> = Mutex::new(None);

fn make(on: u64, what: &str, with: &[Json]) -> Result<()> {
    let none = Json::Null;
    let arg = |at: usize| with.get(at).unwrap_or(&none);
    let dir = PathBuf::from(text(arg(0)));
    keep(on, match what {
        "bridge" => {
            let about = arg(1);
            let owner = Arc::new(Mutex::new(None));
            let config = match about["sharedDir"].as_str() {
                Some(shared) => ConfigStore::of_account(Arc::new(ConfigFile::new(&PathBuf::from(shared), Scope::Shared)), &dir),
                None => ConfigStore::single(&dir),
            };
            let bridge = Bridge::new(&dir, Options {
                config,
                storage: Box::new(FakeStorage),
                proton: Arc::new(FakeProton { on, owner: owner.clone() }),
                ping: Arc::new(FakePing(on)),
                host: Arc::new(FakeHost(on)),
                account: about["account"].as_object().map(|account| AccountOptions {
                    id: text(&account["id"]),
                    profile_identifier: account.get("profileIdentifier").and_then(maybe).unwrap_or_else(|| PROFILE_IDENTIFIER.into()),
                    siblings: Arc::new(FakeSiblings(on)),
                }),
                app_version: text(&about["appVersion"]),
            });
            Thing::Bridge(bridge, owner)
        }
        "mirror" => Thing::Mirror(Arc::new(Mirror::new(&dir))),
        "secrets" => Thing::Secrets(Arc::new(match arg(1).as_bool() {
            Some(plain) => SecretStore::with_plain_text(&dir, Box::new(FakeStorage), plain),
            None => SecretStore::new(&dir, Box::new(FakeStorage)),
        })),
        "config" => Thing::Config(Arc::new(match arg(1).as_str() {
            Some(shared) => ConfigStore::of_account(Arc::new(ConfigFile::new(&PathBuf::from(shared), Scope::Shared)), &dir),
            None => ConfigStore::single(&dir),
        })),
        "manager" => {
            let parts = Arc::new(FakeParts { on, made: Mutex::default() });
            PARTS.lock().expect("lock").get_or_insert_default().insert(on, parts.clone());
            Thing::Manager(AccountManager::new(&dir, parts, Arc::new(FakeHost(on)), &text(arg(1))))
        }
        "server" => Thing::Server(Arc::new(Server::new(match arg(1).as_u64().and_then(thing) {
            Some(Thing::Manager(manager)) => manager,
            Some(Thing::Bridge(bridge, _)) => Arc::new(Served { accounts: vec![bridge as server::Account] }),
            _ => Arc::new(Served { accounts: vec![Arc::new(FakeBridge(arg(1).as_u64().unwrap_or(0)))] }),
        }))),
        other => panic!("the suites make no \"{other}\""),
    });
    Ok(())
}

// ── Calling them ───────────────────────────────────────────────────────────────

fn mirror(mirror: &Mirror, what: &str, with: &[Json]) -> Result<Json> {
    let none = Json::Null;
    let arg = |at: usize| with.get(at).unwrap_or(&none);
    let id = || text(arg(0));
    Ok(match what {
        "initialize" => {
            let key = maybe(&arg(0)["key"]);
            let keep = if arg(0)["memory"] == true { Keep::InMemory } else { key.as_deref().map_or(Keep::Plain, Keep::Encrypted) };
            let opened = mirror.open(keep)?;
            json!(opened)
        }
        "close" => {
            mirror.close();
            Json::Null
        }
        "exec" => json!(mirror.exec(&id())?),
        "upsertCalendar" => json!(mirror.upsert_calendar(&calendar_record(arg(0))?)?),
        "listCalendars" => json!(mirror.calendars(*arg(0) == true)?),
        "getCalendarById" => json!(mirror.calendar(&id())?),
        "getCalendarBySlug" => json!(mirror.calendar_by_slug(&id())?),
        "markMissingCalendarsRemoved" => json!(mirror.mark_missing_calendars_removed(&take::<Vec<String>>(arg(0))?)?),
        "updateCalendarMetadata" => json!(mirror.update_calendar_details(&calendar_record(arg(0))?, *arg(1) == true)?),
        "setCalendarFeed" => json!(mirror.set_calendar_feed(&id(), arg(1)["cursor"].as_str(), arg(1)["fullSyncedAt"].as_i64())?),
        "findEventByProtonId" => json!(mirror.event_with(&id(), &text(arg(1)))?),
        "recordCalendarPoll" => json!(mirror.record_calendar_poll(&id(), *arg(1) == true)?),
        "bumpCalendarCtag" => json!(mirror.bump_calendar(&id())?),
        "upsertEvent" => json!(mirror.upsert_event(&event_record(arg(0))?)?),
        "listEventsForCalendar" => json!(mirror.events(&id(), *arg(1) == true)?),
        "getEventByProtonId" => json!(mirror.event(&id())?),
        "getEventByUid" => json!(mirror.event_by_uid(&id(), &text(arg(1)))?),
        "findLiveEventsByUid" => json!(mirror.live_events_by_uid(&id())?),
        "markEventDeleted" => json!(mirror.mark_event_deleted(&id())?),
        "removeEventByUid" => json!(mirror.remove_event_by_uid(&id(), &text(arg(1)))?),
        "markMissingEventsDeleted" => json!(mirror.mark_missing_events_deleted(&id(), &take::<Vec<String>>(arg(1))?)?),
        "deleteEventsForCalendar" => json!(mirror.delete_events_of(&id())?),
        "clearAll" => json!(mirror.clear()?),
        "listOutbox" => json!(mirror.outbox()?),
        "getOutboxItem" => json!(mirror.outbox_item(&id(), &text(arg(1)))?),
        "putOutboxItem" => json!(mirror.put_outbox_item(&take::<OutboxItem>(arg(0))?)?),
        "noteOutboxAttempt" => json!(mirror.note_outbox_attempt(arg(0).as_i64().unwrap_or(0), &text(arg(1)))?),
        "removeOutboxItem" => json!(mirror.remove_outbox_item(arg(0).as_i64().unwrap_or(0))?),
        other => return Err(Error::other(format!("NOT IN THE SUITES: {other} of the local copy"))),
    })
}

fn secrets(secrets: &SecretStore, what: &str, with: &[Json]) -> Result<Json> {
    let none = Json::Null;
    let value = with.first().unwrap_or(&none);
    Ok(match what {
        "isUnreadable" => json!(secrets.is_unreadable()),
        "getProtonCredentials" => json!(secrets.credentials()),
        "setProtonCredentials" => json!(secrets.set_credentials(if value.is_null() { None } else { Some(take::<Credentials>(value)?) })),
        "getProtonSession" => json!(secrets.session()),
        "setProtonSession" => json!(secrets.set_session(if value.is_null() { None } else { Some(take::<SavedSession>(value)?) })),
        "getLocalCaldavPassword" => json!(secrets.caldav_password()),
        "ensureLocalCaldavPassword" => json!(secrets.ensure_caldav_password(maybe(value))),
        "ensureMirrorKey" => {
            let (key, saved) = secrets.ensure_mirror_key();
            json!({ "key": key, "saved": saved })
        }
        other => return Err(Error::other(format!("NOT IN THE SUITES: {other} of the saved login"))),
    })
}

fn patched(config: &mut Config, with: &Json) {
    let mut all = json!(config);
    if let (Some(all), Some(given)) = (all.as_object_mut(), with.as_object()) {
        all.extend(given.clone());
    }
    *config = Config::read(&all);
}

fn config(config: &ConfigStore, what: &str, with: &[Json]) -> Result<Json> {
    Ok(match what {
        "load" => json!(config.load()),
        "update" => json!(config.update(|config| patched(config, &with[0]))),
        "takeOldPassword" => json!(config.take_old_password()),
        other => return Err(Error::other(format!("NOT IN THE SUITES: {other} of the settings"))),
    })
}

fn app_of(value: &Json) -> CalendarApp {
    serde_json::from_value(value.clone()).unwrap_or(CalendarApp { kind: AppKind::CalendarApp, name: None })
}

async fn bridge(bridge: &Arc<Bridge>, owner: &Arc<Mutex<Option<Arc<dyn Owner>>>>, what: &str, with: &[Json]) -> Result<Json> {
    let none = Json::Null;
    let arg = |at: usize| with.get(at).unwrap_or(&none);
    let owner = || owner.lock().expect("lock").clone();
    Ok(match what {
        "get" => bridge.suite_get(&text(arg(0)))?,
        "set" => {
            bridge.suite_set(&text(arg(0)), arg(1))?;
            Json::Null
        }
        "wait" => {
            bridge.suite_wait(&text(arg(0))).await;
            Json::Null
        }
        "mirror" => mirror(bridge.suite_mirror(), &text(arg(0)), &take::<Vec<Json>>(arg(1))?)?,
        "secrets" => secrets(bridge.suite_secrets(), &text(arg(0)), &take::<Vec<Json>>(arg(1))?)?,
        "config" => config(bridge.suite_config(), &text(arg(0)), &take::<Vec<Json>>(arg(1))?)?,
        "owner.session" => {
            if let Some(owner) = owner() {
                owner.session(&take(arg(0))?);
            }
            Json::Null
        }
        "owner.secondFactor" => match owner() {
            Some(owner) => json!(owner.second_factor(SecondFactorRequest { totp: arg(0)["totp"] == true, security_key: arg(0)["securityKey"] == true, wrong: arg(0)["wrong"] == true }).await),
            None => Json::Null,
        },
        "owner.mailboxPassword" => match owner() {
            Some(owner) => json!(owner.mailbox_password(arg(0)["wrong"] == true).await),
            None => Json::Null,
        },
        "initialize" => {
            bridge.initialize().await;
            Json::Null
        }
        "shutdown" => {
            bridge.shutdown();
            Json::Null
        }
        "signIn" => {
            let solved = arg(2).is_object().then(|| (text(&arg(2)["token"]), maybe(&arg(2)["tokenType"]).unwrap_or_else(|| "captcha".into())));
            let saved = if arg(3).is_object() { Some(take::<SavedSession>(arg(3))?) } else { None };
            bridge.scoped(bridge.sign_in(take(arg(0))?, *arg(1) != false, solved, saved)).await?;
            bridge.view()?
        }
        "signOut" => {
            bridge.scoped(bridge.sign_out()).await;
            if bridge.caldav_login().is_some() { bridge.view()? } else { Json::Null }
        }
        "completeHumanVerification" => {
            let solved = arg(0).is_object().then(|| (text(&arg(0)["token"]), text(&arg(0)["tokenType"])));
            bridge.complete_verification(solved).await?;
            bridge.view()?
        }
        "cancelHumanVerification" => {
            bridge.cancel_verification();
            bridge.view()?
        }
        "getPendingHumanVerification" => json!(bridge.pending_verification()),
        "answerSignInPrompt" => {
            bridge.answer_prompt(take::<PromptAnswer>(arg(0))?)?;
            bridge.view()?
        }
        "cancelSignInPrompt" => {
            bridge.cancel_prompt();
            bridge.view()?
        }
        "performSync" => json!(bridge.suite_pass().await?),
        "syncNow" => json!(bridge.suite_sync_now(pass_kind(arg(0)), arg(1).as_bool().unwrap_or(pass_kind(arg(0)) != PassKind::Auto)).await?),
        "refreshNow" => {
            bridge.refresh().await;
            bridge.sync_status()?
        }
        "syncEventsForCalendar" => json!(bridge.suite_sync_events(&text(&arg(0)["protonCalendarId"]), *arg(1) != false).await?),
        "syncCalendar" => json!(bridge.sync_calendar(&text(arg(0)))?),
        "syncCategory" => json!(bridge.sync_group(take(arg(0))?)?),
        "getBridgeState" => bridge.view()?,
        "getTrayState" => json!(bridge.menu_state()),
        "getSyncStatus" => bridge.sync_status()?,
        "updateConfig" => {
            bridge.change_settings(arg(0))?;
            if bridge.caldav_login().is_some() { bridge.view()? } else { Json::Null }
        }
        "setOpenAtLogin" => {
            bridge.set_open_at_login(*arg(0) == true)?;
            bridge.view()?
        }
        "setCalendarSyncEnabled" => {
            bridge.set_calendar_synced(&text(arg(0)), *arg(1) == true)?;
            bridge.view()?
        }
        "untickFromCalendarApp" => json!(bridge.untick_from_app(&text(arg(0)))?),
        "isCalendarSyncEnabled" => json!(bridge.is_calendar_synced(&text(arg(0)))),
        "isCalendarOpaque" => json!(bridge.is_opaque(&calendar_record(arg(0))?)),
        "setCalendarAvailability" => json!(bridge.set_availability(&text(arg(0)), *arg(1) == true)?),
        "upsertLocalEvent" => {
            let put = Put {
                slug: text(arg(0)),
                resource: text(arg(1)),
                href: text(arg(2)),
                ics: text(arg(3)),
                if_match: maybe(&arg(4)["ifMatch"]),
                app: serde_json::from_value(arg(4)["client"].clone()).ok(),
            };
            let saved = bridge.save_event(put).await;
            bridge.suite_flushed().await;
            saved_json(&saved?)
        }
        "deleteLocalEvent" => {
            let deleted = bridge.delete_event(&text(arg(0)), &text(arg(1)), arg(2)["notifyOrganizer"] != false).await;
            bridge.suite_flushed().await;
            json!(deleted?)
        }
        "updateCalendarAppearance" => json!(bridge.change_calendar(&text(arg(0)), appearance(arg(1))).await?),
        "createCalendarFromCalendarApp" => json!(bridge.create_calendar(&text(arg(0)), appearance(arg(1))).await?),
        "listEventsForSlug" => json!(bridge.events_of(&text(arg(0)), *arg(1) == true)?),
        "getCalendarBySlug" => json!(bridge.served_calendar(&text(arg(0)))?),
        "getCalendars" => json!(bridge.served_calendars()?),
        "listContactsForSearch" => bridge.contacts().await.iter().map(|contact| json!({ "email": contact.email, "name": contact.name, "self": contact.is_you })).collect(),
        "freeBusyOf" => match (arg(1).as_f64(), arg(2).as_f64()) {
            (Some(from), Some(to)) => match bridge.busy_times(&text(arg(0)), from as i64, to as i64).await {
                Some(busy) => json!({ "known": true, "periods": busy.periods, "end": busy.end }),
                None => json!({ "known": false }),
            },
            _ => json!({ "known": false }),
        },
        "pendingChangeCount" => json!(bridge.pending_changes(arg(0).as_str())),
        "flushOutbox" => {
            bridge.flush_outbox().await;
            Json::Null
        }
        "getCalDAVConfig" => bridge.caldav_settings(true)?,
        "getCalDAVProfile" => json!(bridge.caldav_profile()?),
        "getClientStatus" => bridge.app_status(take(arg(0))?),
        "getCalendarAppStatus" => bridge.app_status(AppKind::CalendarApp),
        "checkCalDAVLogin" => {
            let login = arg(0);
            if login.is_null() {
                json!("missing")
            } else {
                let login = match login["verified"].as_bool() {
                    Some(right) => Login::Checked { username: text(&login["username"]), right },
                    None => Login::Password { username: text(&login["username"]), password: text(&login["password"]) },
                };
                json!(if bridge.check_login(&login, &app_of(arg(1))) { "ok" } else { "wrong" })
            }
        }
        "recordCalDAVError" => {
            bridge.record_request_error(take::<RequestError>(arg(0))?);
            Json::Null
        }
        "recordInvitationEmail" => {
            bridge.record_email(&take(arg(0))?);
            Json::Null
        }
        "recordEmailedAnswer" => {
            bridge.record_emailed_answer(&fakes::emailed_answer(arg(0))?);
            Json::Null
        }
        "handleSystemResume" => {
            bridge.woke_up();
            Json::Null
        }
        "retryPendingSignIn" => {
            bridge.retry_sign_in().await;
            Json::Null
        }
        "isSignedIn" => json!(bridge.is_signed_in()),
        "getSignedInUsername" => json!(bridge.signed_in_username()),
        "getAccountAddresses" => json!(bridge.addresses()),
        "accountLabel" => json!(bridge.account_label()),
        "principalDisplayName" => json!(bridge.principal_name()),
        "accountId" => json!(bridge.account_id()),
        "reconcileCalendars" => json!(bridge.suite_reconcile(fakes::calendars(arg(0)))?),
        "listCalendarInFull" => json!(bridge.suite_list_in_full(&calendar_record(arg(0))?).await?),
        "rememberReplacedVersion" => json!(bridge.suite_replaced(&event_record(arg(1))?)),
        "noteMeetingGone" => json!(bridge.suite_gone(&event_record(arg(0))?)),
        "protonUidOf" => json!(bridge.suite_proton_uid(&event_record(arg(0))?)),
        "withFreshConference" => json!(bridge.suite_fresh_link(&calendar_record(arg(0))?, event_record(arg(1))?).await?),
        "clearSignInPrompt" => json!(bridge.suite_prompt_over()),
        "runInvitationSteps" => json!(bridge.suite_steps(&calendar_record(arg(0))?, &event_record(arg(1))?, arg(2).as_u64().unwrap_or(0) as usize).await?),
        "calendarAppWrite" => bridge.suite_write(js::ask(arg(1).as_u64().unwrap_or(0), "write", json!([arg(0)]))).await?,
        other => bridge.suite_call(other, with).await?,
    })
}

async fn manager(manager: &Arc<AccountManager>, what: &str, with: &[Json]) -> Result<Json> {
    let none = Json::Null;
    let arg = |at: usize| with.get(at).unwrap_or(&none);
    let id = || maybe(arg(0));
    let of = |bridge: Option<Arc<Bridge>>| json!(bridge.and_then(|bridge| bridge.account_id().map(str::to_string)));
    Ok(match what {
        "initialize" => {
            manager.initialize().await;
            Json::Null
        }
        "shutdown" => {
            manager.shutdown();
            Json::Null
        }
        "isLoaded" => json!(manager.is_loaded()),
        "ids" => manager.list().iter().map(|bridge| json!(bridge.account_id())).collect(),
        "count" => json!(manager.count()),
        "byUsername" => of(manager.by_username(&text(arg(0)))),
        "pendingId" => of(manager.pending()),
        "serviceOf" => of(Some(manager.account(id().as_deref())?)),
        "signingIn" => of(Some(manager.signing_in(id().as_deref()).await?)),
        "listenOn" => {
            let (host, port) = manager.listen_on();
            json!({ "host": host, "port": port })
        }
        "isAddingAccount" => json!(manager.is_adding()),
        "addAccount" => {
            manager.add_account();
            Json::Null
        }
        "cancelAddAccount" => {
            manager.cancel_add().await;
            Json::Null
        }
        "signOutAccount" => json!(manager.sign_out(&text(arg(0))).await?),
        "removeAccount" => json!(manager.remove(&text(arg(0))).await?),
        "setOrder" => json!(manager.set_order(&take::<Vec<String>>(arg(0))?)?),
        "updateConfig" => {
            manager.change_settings(arg(0), arg(1).as_str())?;
            manager.view().await?
        }
        "refreshNow" => json!(manager.refresh(id().as_deref()).await?),
        "handleSystemResume" => {
            manager.woke_up();
            Json::Null
        }
        "getAppState" => manager.view().await?,
        "getTrayState" => json!(manager.menu_state()),
        "config" => json!(manager.settings.load()),
        "changeConfig" => json!(manager.settings.update(|config| patched(config, arg(0)))),
        other => return Err(Error::other(format!("NOT IN THE SUITES: {other} of the accounts"))),
    })
}

async fn call(on: u64, what: &str, with: Vec<Json>) -> Result<Json> {
    if let Some(what) = what.strip_prefix("new ") {
        return make(on, what, &with).map(|()| Json::Null);
    }
    if on == 0 {
        return functions::call(what, &with);
    }
    match thing(on).ok_or_else(|| Error::other(format!("no thing number {on} for \"{what}\"")))? {
        Thing::Bridge(it, owner) => {
            let running = it.scoped(bridge(&it, &owner, what, &with));
            running.await
        }
        Thing::Mirror(it) => mirror(&it, what, &with),
        Thing::Secrets(it) => secrets(&it, what, &with),
        Thing::Config(it) => config(&it, what, &with),
        Thing::Manager(it) => manager(&it, what, &with).await,
        Thing::Server(it) => match what {
            "start" => Ok(json!(it.start(with[0].as_str().unwrap_or("127.0.0.1"), with[1].as_u64().unwrap_or(0) as u16).await.map_err(|error| Error::other(error.to_string()))?.port())),
            _ => {
                it.stop();
                Ok(Json::Null)
            }
        },
    }
}

struct Logger;

impl log::Log for Logger {
    fn enabled(&self, about: &log::Metadata) -> bool {
        about.level() <= log::Level::Info && (about.target().starts_with("neutron") || about.target().starts_with("proton_calendar"))
    }
    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            let level = match record.level() {
                log::Level::Error => "error",
                log::Level::Warn => "warn",
                _ => "log",
            };
            say(&json!({ "log": level, "line": record.args().to_string(), "prefix": logs::log_prefix() }));
        }
    }
    fn flush(&self) {}
}

async fn run(line: Json) {
    let app = line["app"].clone();
    let work = call(line["on"].as_u64().unwrap_or(0), line["do"].as_str().unwrap_or(""), line["with"].as_array().cloned().unwrap_or_default());
    let result = if app.is_object() { with_app(app_of(&app), work).await } else { work.await };
    say(&match result {
        Ok(result) => json!({ "done": line["call"], "result": result }),
        Err(error) => json!({ "done": line["call"], "error": error_json(&error) }),
    });
}

#[tokio::main(flavor = "multi_thread", worker_threads = 8)]
async fn main() {
    let mut given = std::env::args().skip(1);
    if given.next().as_deref() == Some("function") {
        // One pure function in a program of its own (with another TZ, say).
        let with: Vec<Json> = serde_json::from_reader(std::io::stdin()).unwrap_or_default();
        say(&match functions::call(&given.next().unwrap_or_default(), &with) {
            Ok(result) => json!({ "result": result }),
            Err(error) => json!({ "error": error_json(&error) }),
        });
        return;
    }
    let _ = log::set_logger(&Logger);
    log::set_max_level(log::LevelFilter::Info);
    std::panic::set_hook(Box::new(|panic| {
        eprintln!("{panic}");
        std::process::exit(3);
    }));
    let (send, mut calls) = tokio::sync::mpsc::unbounded_channel::<Json>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(std::result::Result::ok) {
            let Ok(line) = serde_json::from_str::<Json>(&line) else { continue };
            if line["answer"].is_u64() {
                js::answered(line);
            } else if send.send(line).is_err() {
                break;
            }
        }
        std::process::exit(0);
    });
    while let Some(line) = calls.recv().await {
        // Up to where it waits, a call runs at once, as in JavaScript: two in a row begin in their order.
        let mut work: Pin<Box<dyn Future<Output = ()> + Send>> = Box::pin(run(line));
        if futures_util::poll!(&mut work) == Poll::Pending {
            tokio::spawn(work);
        }
    }
}
