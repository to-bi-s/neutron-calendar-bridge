//! The tests' made-up Proton, system storage and bridge, as Rust sees them.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use neutron_bridge::{
    apps::CalendarApp,
    bridge::{Busy, BusyTimes, Host, Login, Put, RequestError, Saved},
    keychain::SafeStorage,
    logs::AccountContext,
    mirror::{CalendarRecord, EventRecord},
    notices::Notice,
    principals::Contact,
    proton::{Account, Error, Feature, Ping, Proton, Result, SignIn},
    schedule::PassKind,
    server::{self, Calendars},
};
use proton_calendar::{
    Owner,
    busy::BusyPeriod,
    client::{
        AccountAddress, AnswersToLookFor, Appearance, BusySchedule, BusySlot, CalendarInfo, ContactAddress, DecryptStats, Destination, EmailPolicy, EmailsToFile, EventData, FiledEmails,
        FoundAnswers, InvitationAnswer, Outcome, Reason, SaveMeeting, SeriesComponent,
    },
    control::RequestStats,
    events::{DecryptedEvent, SyncedEvent},
    feed::{AccountChanges, CalendarChanges, ChangedEvent},
    ical::{Component, Property, Value, parse_recur},
    people::Participation,
    reminders::Reminders,
    time::DateTime,
    video::Conference,
    zones,
};
use serde_json::{Value as Json, json};

use crate::js::{ask, ask_now, say};

fn text(value: &Json) -> String {
    value.as_str().unwrap_or("").into()
}

fn maybe(value: &Json) -> Option<String> {
    value.as_str().map(str::to_string)
}

fn number(value: &Json) -> i64 {
    value.as_i64().or_else(|| value.as_f64().map(|value| value as i64)).unwrap_or(0)
}

fn list(value: &Json) -> impl Iterator<Item = &Json> {
    value.as_array().into_iter().flatten()
}

fn texts(value: &Json) -> Vec<String> {
    list(value).filter_map(maybe).collect()
}

fn leaked(value: &Json) -> Option<&'static str> {
    maybe(value).map(|text| &*text.leak())
}

fn take<T: serde::de::DeserializeOwned>(value: &Json) -> Result<T> {
    serde_json::from_value(value.clone()).map_err(|error| Error::other(format!("the fake's answer makes no sense: {error}: {value}")))
}

/// Its calendar text. The library always has one; a fake that has none, or half of one, has Proton's own fields.
fn vevent(value: &Json) -> Component {
    let mut event = Component::from_json(&value["decrypted"]["vevent"]).unwrap_or_else(|| Component::new("vevent"));
    let raw = &value["raw"];
    let all_day = value["isAllDay"] == true;
    let zone = maybe(&raw["StartTimezone"]).or_else(|| maybe(&value["timezone"])).filter(|zone| !all_day && !zone.is_empty());
    let at = |seconds: &Json| {
        let utc = DateTime::from_unix_ms(number(seconds) * 1000);
        let wall = zone.as_deref().filter(|zone| *zone != "UTC").and_then(|zone| zones::from_utc(utc, zone));
        Property::at(wall.unwrap_or(utc).to_unix_ms(), all_day, Some(if wall.is_some() { zone.as_deref().unwrap_or("UTC") } else { "UTC" }))
    };
    for (name, seconds) in [("dtstart", &value["startTimestamp"]), ("dtend", &value["endTimestamp"]), ("recurrence-id", &raw["RecurrenceID"])] {
        if event.one(name).is_none() && seconds.as_i64().is_some_and(|at| at != 0) {
            event.set(name, at(seconds));
        }
    }
    if event.one("rrule").is_none() && let Some(rule) = raw["RRule"].as_str().and_then(|rule| parse_recur(rule).ok()) {
        event.set("rrule", Property::new(Value::Recur(Box::new(rule))));
    }
    if event.many("exdate").is_empty() {
        event.set_many("exdate", list(&raw["Exdates"]).map(at).collect());
    }
    event
}

/// An event as the TypeScript library gives it.
pub fn event(value: &Json) -> SyncedEvent {
    let decrypted = &value["decrypted"];
    SyncedEvent {
        calendar_id: text(&value["calendarId"]),
        event_id: text(&value["eventId"]),
        uid: text(&value["uid"]),
        title: text(&value["title"]),
        description: text(&value["description"]),
        location: text(&value["location"]),
        start_timestamp: number(&value["startTimestamp"]),
        end_timestamp: number(&value["endTimestamp"]),
        timezone: text(&value["timezone"]),
        is_all_day: value["isAllDay"] == true,
        modified_timestamp: number(&value["modifiedTimestamp"]),
        content_hash: text(&value["contentHash"]),
        raw: value["raw"].clone(),
        decrypted: Arc::new(DecryptedEvent {
            title: maybe(&decrypted["title"]),
            summary: maybe(&decrypted["summary"]),
            description: maybe(&decrypted["description"]),
            location: maybe(&decrypted["location"]),
            status: maybe(&decrypted["status"]),
            sequence: None,
            start_time: None,
            end_time: None,
            start_timestamp: number(&value["startTimestamp"]),
            end_timestamp: number(&value["endTimestamp"]),
            timezone: maybe(&decrypted["timezone"]),
            is_all_day: value["isAllDay"] == true,
            uid: text(&value["uid"]),
            id: text(&value["eventId"]),
            vevent: vevent(value),
            participation: decrypted["participation"].is_object().then(|| Participation {
                is_organizer: decrypted["participation"]["isOrganizer"] == true,
                is_attendee: decrypted["participation"]["isAttendee"] == true,
                self_email: maybe(&decrypted["participation"]["selfEmail"]),
                self_attendee_index: decrypted["participation"]["selfAttendeeIndex"].as_u64().map(|index| index as usize),
            }),
            reminders: Reminders { has_defaults: decrypted["reminders"]["hasDefaults"] == true, alarms: texts(&decrypted["reminders"]["alarms"]) },
            conference: serde_json::from_value(decrypted["conference"].clone()).ok(),
        }),
    }
}

fn events(value: &Json) -> Vec<SyncedEvent> {
    list(value).map(event).collect()
}

/// `{ success: false, error }` is how the TypeScript library's writes say it.
fn written(value: Json) -> Result<Json> {
    if value["success"] == false { Err(crate::js::error_of(&value["failure"])) } else { Ok(value) }
}

pub fn data_json(data: &EventData) -> Json {
    let mut out = json!({
        "title": data.title, "description": data.description, "location": data.location, "startTime": data.start_time, "endTime": data.end_time, "timezone": data.timezone, "isAllDay": data.is_all_day
    });
    if let Some(alarms) = &data.alarms {
        out["alarms"] = json!(alarms);
    }
    if let Some(conference) = &data.conference {
        out["conference"] = json!(conference);
    }
    out
}

fn appearance_json(appearance: &Appearance) -> Json {
    let mut out = json!({});
    for (name, value) in [("name", &appearance.name), ("color", &appearance.color), ("description", &appearance.description), ("address", &appearance.address)] {
        if let Some(value) = value {
            out[name] = json!(value);
        }
    }
    out
}

fn outcome(value: &Json) -> Result<Outcome> {
    let reason: Option<Reason> = if value["reason"].is_string() { Some(take(&value["reason"])?) } else { None };
    Ok(Outcome {
        success: value["success"] == true,
        error: maybe(&value["error"]),
        unreachable: matches!(reason, None | Some(Reason::Failed)) && value["failure"]["unreachable"] == true,
        reason,
        retry_at: value["retryAt"].as_i64(),
        leftover: if value["leftover"].is_object() { Some(take(&value["leftover"])?) } else { None },
        emails: if value["emails"].is_array() { take(&value["emails"])? } else { Vec::new() },
        changed_event_ids: texts(&value["changedEventIds"]),
        deleted_event_ids: texts(&value["deletedEventIds"]),
        warnings: texts(&value["warnings"]),
        event_id: maybe(&value["eventId"]),
        proton_uid: maybe(&value["protonUid"]),
        dropped_guests: if value["droppedGuests"].is_array() { take(&value["droppedGuests"])? } else { Vec::new() },
    })
}

pub fn calendars(value: &Json) -> Vec<CalendarInfo> {
    list(value).map(|calendar| CalendarInfo {
        id: text(&calendar["id"]),
        name: text(&calendar["name"]),
        color: text(&calendar["color"]),
        description: text(&calendar["description"]),
        member_id: text(&calendar["memberID"]),
        flags: calendar["flags"].as_i64(),
        display: calendar["display"].as_i64(),
        visible: calendar["visible"] == true,
        sort_order: calendar["sortOrder"].as_i64(),
        kind: calendar["type"].as_i64(),
        permissions: calendar["permissions"].as_i64(),
        owned: calendar["owned"].as_bool(),
        writable: calendar["writable"] != false,
        read_only_reason: leaked(&calendar["readOnlyReason"]),
    }).collect()
}

pub struct FakeProton {
    pub on: u64,
    /// Who the last sign-in belongs to: the fake hands it sessions, and asks it for a code.
    pub owner: Arc<Mutex<Option<Arc<dyn Owner>>>>,
}

#[async_trait]
impl Proton for FakeProton {
    fn can(&self, feature: Feature) -> bool {
        ask_now(self.on, "can", json!([format!("{feature:?}")])).is_ok_and(|answer| answer == true)
    }

    async fn sign_in(&self, wanted: SignIn) -> Result<u64> {
        *self.owner.lock().expect("lock") = Some(wanted.owner);
        let credentials = json!({ "username": wanted.credentials.username, "password": wanted.credentials.password });
        let verification = wanted.verification.map(|(token, kind)| json!({ "token": token, "tokenType": kind }));
        let session = wanted.session.map(|session| {
            let mut session = json!(session);
            session["username"] = credentials["username"].clone();
            session["identity"] = "own".into();
            session
        });
        let answer = ask(self.on, "signIn", json!([credentials, verification, session])).await?;
        Ok(answer.as_u64().unwrap_or_else(|| self.generation()))
    }

    async fn sign_out(&self, end: bool, only: Option<u64>) {
        let _ = ask(self.on, "signOut", json!([end, only])).await;
    }

    fn is_signed_in(&self) -> bool {
        ask_now(self.on, "isSignedIn", json!([])).is_ok_and(|answer| answer == true)
    }

    fn username(&self) -> Option<String> {
        maybe(&ask_now(self.on, "getSignedInUsername", json!([])).ok()?)
    }

    fn generation(&self) -> u64 {
        ask_now(self.on, "currentGeneration", json!([])).ok().and_then(|answer| answer.as_u64()).unwrap_or(0)
    }

    fn request_stats(&self) -> Option<RequestStats> {
        let stats = ask_now(self.on, "getRequestStats", json!([])).ok().filter(Json::is_object)?;
        let count = |name: &str| stats[name].as_u64().unwrap_or(0);
        Some(RequestStats {
            since: number(&stats["since"]),
            requests: count("requests"),
            last_hour: count("lastHour"),
            answers: serde_json::from_value(stats["answers"].clone()).unwrap_or_default(),
            retries: count("retries"),
            rate_limited: count("rateLimited"),
            last_rate_limit: None,
            paused_until: stats["pausedUntil"].as_i64(),
            sign_ins: count("signIns"),
            session_renewals: count("sessionRenewals"),
            resumed_session: stats["resumedSession"] == true,
        })
    }

    fn decrypt_stats(&self) -> Option<DecryptStats> {
        let stats = ask_now(self.on, "getDecryptStats", json!([])).ok().filter(Json::is_object)?;
        let count = |name: &str| stats[name].as_u64().unwrap_or(0);
        Some(DecryptStats { decrypted: count("decrypted"), reused: count("reused"), cached: count("cached") })
    }

    fn addresses(&self) -> Vec<AccountAddress> {
        let answer = ask_now(self.on, "listAddresses", json!([])).unwrap_or_default();
        list(&answer).map(|address| AccountAddress { email: text(&address["email"]), display_name: text(&address["displayName"]), active: address["active"] != false, order: number(&address["order"]) }).collect()
    }

    async fn calendars(&self) -> Result<Vec<CalendarInfo>> {
        Ok(calendars(&ask(self.on, "listCalendars", json!([])).await?))
    }

    async fn events(&self, calendar: &str, from: i64, to: i64) -> Result<Vec<SyncedEvent>> {
        Ok(events(&ask(self.on, "listEvents", json!([calendar, from, to])).await?))
    }

    async fn events_by_uid(&self, calendar: &str, uid: &str) -> Result<Vec<SyncedEvent>> {
        Ok(events(&ask(self.on, "listEventsByUid", json!([calendar, uid])).await?))
    }

    async fn calendar_changes(&self, calendar: &str, cursor: Option<&str>) -> Result<CalendarChanges> {
        let changes = ask(self.on, "getCalendarChanges", json!([calendar, cursor])).await?;
        Ok(CalendarChanges {
            calendar_id: calendar.into(),
            cursor: text(&changes["cursor"]),
            started: changes["started"] == true,
            refresh: changes["refresh"] == true,
            changed: list(&changes["changed"]).map(|event| (text(&event["id"]), ChangedEvent {
                id: text(&event["id"]),
                uid: text(&event["uid"]),
                calendar_id: calendar.into(),
                start_time: number(&event["startTime"]),
                end_time: number(&event["endTime"]),
                rrule: maybe(&event["rrule"]),
                recurrence_id: event["recurrenceId"].as_i64(),
                modify_time: number(&event["modifyTime"]),
            })).collect(),
            deleted: texts(&changes["deleted"]).into_iter().collect(),
            keys_changed: changes["keysChanged"] == true,
            requests: 1,
        })
    }

    async fn account_changes(&self, cursor: Option<&str>) -> Result<AccountChanges> {
        let changes = ask(self.on, "getAccountChanges", json!([cursor])).await?;
        Ok(AccountChanges {
            cursor: text(&changes["cursor"]),
            started: changes["started"] == true,
            refresh: changes["refresh"] == true,
            calendars: changes["calendars"] == true,
            addresses: changes["addresses"] == true,
            mail: changes["mail"] == true,
            settings: changes["settings"] == true,
            requests: 1,
        })
    }

    async fn create_event(&self, calendar: &str, event: &EventData) -> Result<String> {
        Ok(text(&written(ask(self.on, "createEvent", json!([calendar, data_json(event)])).await?)?["id"]))
    }

    async fn update_event(&self, calendar: &str, id: &str, event: &EventData) -> Result<()> {
        written(ask(self.on, "updateEvent", json!([calendar, id, data_json(event)])).await?).map(drop)
    }

    async fn delete_event(&self, calendar: &str, id: &str) -> Result<()> {
        written(ask(self.on, "deleteEvent", json!([calendar, id])).await?).map(drop)
    }

    async fn sync_series(&self, calendar: &str, components: Vec<SeriesComponent>, delete: &[String]) -> Result<Vec<String>> {
        let components: Vec<Json> = components.iter().map(|component| json!({ "vevent": component.event.to_json(), "protonEventId": component.event_id })).collect();
        Ok(texts(&written(ask(self.on, "syncSeries", json!([{ "calendarId": calendar, "components": components, "deleteEventIds": delete }])).await?)?["eventIds"]))
    }

    async fn set_reminders(&self, calendar: &str, id: &str, alarms: &[String]) -> Result<bool> {
        Ok(written(ask(self.on, "setEventReminders", json!([calendar, id, alarms])).await?)?["changed"] == true)
    }

    async fn update_calendar(&self, calendar: &str, changes: &Appearance) -> Result<()> {
        ask(self.on, "updateCalendarAppearance", json!([calendar, appearance_json(changes)])).await.map(drop)
    }

    async fn create_calendar(&self, appearance: &Appearance) -> Result<String> {
        Ok(text(&ask(self.on, "createCalendar", json!([appearance_json(appearance)])).await?["id"]))
    }

    async fn create_room(&self, provider: u8, title: &str, calendar: &str) -> Result<Conference> {
        take(&ask(self.on, "createVideoConference", json!([provider, { "title": title, "calendarId": calendar }])).await?)
    }

    async fn rename_room(&self, url: &str, title: &str) -> Result<bool> {
        Ok(ask(self.on, "renameProtonMeet", json!([url, title])).await? == true)
    }

    async fn delete_room(&self, url: &str) -> Result<bool> {
        Ok(ask(self.on, "deleteProtonMeet", json!([url])).await? == true)
    }

    async fn contacts(&self) -> Result<Vec<ContactAddress>> {
        Ok(list(&ask(self.on, "listContactEmails", json!([])).await?).map(|contact| ContactAddress { email: text(&contact["email"]), name: text(&contact["name"]), contact_id: text(&contact["contactId"]) }).collect())
    }

    async fn busy_schedule(&self, email: &str, from: i64, to: i64, zone: &str) -> Result<BusySchedule> {
        let schedule = ask(self.on, "getBusySchedule", json!([email, from, to, zone])).await?;
        Ok(BusySchedule {
            accessible: schedule["accessible"] == true,
            slots: list(&schedule["slots"]).map(|slot| BusySlot { start: number(&slot["start"]), end: number(&slot["end"]), all_day: slot["allDay"] == true }).collect(),
        })
    }

    fn configure_invitations(&self, policy: EmailPolicy) {
        let policy = json!({ "mode": serde_json::to_value(policy.mode).unwrap_or_default(), "allowlist": policy.allowlist, "language": policy.language });
        say(&json!({ "event": self.on, "name": "policy", "value": policy }));
    }

    fn known_invite_language(&self) -> Option<String> {
        maybe(&ask_now(self.on, "peekProtonInviteLocale", json!([])).ok()?)
    }

    async fn invite_language(&self) -> Option<String> {
        maybe(&ask(self.on, "getProtonInviteLocale", json!([])).await.ok()?)
    }

    async fn save_meeting(&self, meeting: &SaveMeeting) -> Result<Outcome> {
        let events = |events: &[Component]| events.iter().map(Component::to_json).collect::<Vec<_>>();
        let input = json!({
            "calendarID": meeting.calendar_id, "eventID": meeting.event_id, "vevents": events(&meeting.events), "basedOn": events(&meeting.based_on), "withoutRefusedGuests": meeting.without_refused_guests
        });
        outcome(&ask(self.on, "saveMeeting", json!([input])).await?)
    }

    async fn cancel_meeting(&self, calendar: &str, id: &str, notify: bool) -> Result<Outcome> {
        outcome(&ask(self.on, "cancelOrganizedEvent", json!([{ "calendarID": calendar, "eventID": id, "notifyAttendees": notify }])).await?)
    }

    async fn answer_invitation(&self, calendar: &str, id: &str, answer: InvitationAnswer, aligned: &[String]) -> Result<Outcome> {
        outcome(&ask(self.on, "answerInvitation", json!([{ "calendarID": calendar, "eventID": id, "answer": answer, "alignSingleEditIDs": aligned }])).await?)
    }

    async fn remove_invitation(&self, calendar: &str, id: &str, notify: bool) -> Result<Outcome> {
        outcome(&ask(self.on, "removeInvitation", json!([{ "calendarID": calendar, "eventID": id, "notifyOrganizer": notify }])).await?)
    }

    fn waiting_emails(&self) -> usize {
        ask_now(self.on, "deferredEmailCount", json!([])).ok().and_then(|count| count.as_u64()).unwrap_or(0) as usize
    }

    async fn send_waiting_emails(&self) -> Result<(usize, usize, usize)> {
        let sent = ask(self.on, "sendDeferredEmails", json!([])).await?;
        let count = |name: &str| sent[name].as_u64().unwrap_or(0) as usize;
        Ok((count("sent"), count("waiting"), count("givenUp")))
    }

    async fn apply_emailed_answers(&self, wanted: &AnswersToLookFor) -> Result<FoundAnswers> {
        let mut input = json!({ "since": wanted.since });
        if !wanted.replies_to.is_empty() {
            input["repliesTo"] = json!(wanted.replies_to);
        }
        if let Some(from) = wanted.look_back_from {
            input["lookBackFrom"] = json!(from);
        }
        let found = ask(self.on, "applyEmailedAnswers", json!([input])).await?;
        Ok(FoundAnswers {
            answers: list(&found["answers"]).map(emailed_answer).collect::<Result<_>>()?,
            ignored: if found["ignored"].is_array() { take(&found["ignored"])? } else { Vec::new() },
            cursor: number(&found["cursor"]),
            opened: number(&found["opened"]) as u32,
            more: found["more"] == true,
            error: maybe(&found["error"]),
        })
    }

    async fn file_emails(&self, wanted: &EmailsToFile) -> Result<FiledEmails> {
        let move_to = match wanted.move_to {
            Destination::Trash => "trash",
            Destination::Archive => "archive",
            Destination::Folder => "folder",
        };
        let gone: Vec<Json> = wanted.gone_meetings.iter().map(|gone| json!({ "uid": gone.uid, "at": gone.at })).collect();
        take(&ask(self.on, "fileCalendarEmails", json!([{ "moveTo": move_to, "folderName": wanted.folder_name, "changedUids": wanted.changed_uids, "goneMeetings": gone }])).await?)
    }
}

pub fn emailed_answer(value: &Json) -> Result<proton_calendar::client::EmailedAnswer> {
    Ok(proton_calendar::client::EmailedAnswer {
        email: take(value)?,
        outcome: take(&value["outcome"])?,
        reason: maybe(&value["reason"]),
        answer: leaked(&value["answer"]),
        event_uid: maybe(&value["eventUid"]),
        event_title: maybe(&value["eventTitle"]),
        calendar_id: maybe(&value["calendarID"]),
        event_id: maybe(&value["eventID"]),
        comment: maybe(&value["comment"]),
    })
}

pub struct FakePing(pub u64);

#[async_trait]
impl Ping for FakePing {
    async fn reachable(&self) -> bool {
        ask(self.0, "probeConnection", json!([])).await.is_ok_and(|answer| answer == true)
    }
}

pub struct FakeHost(pub u64);

impl Host for FakeHost {
    fn changed(&self) {
        say(&json!({ "event": self.0, "name": "changed" }));
    }
    fn notify(&self, notice: Notice) {
        say(&json!({ "event": self.0, "name": "notify", "value": notice }));
    }
    fn suite_sync(&self, kind: PassKind, own: bool) -> bool {
        let kind = match kind {
            PassKind::Auto => "auto",
            PassKind::Refresh => "refresh",
            PassKind::Login => "login",
        };
        ask_now(self.0, "syncNow", json!([kind, own])).is_ok_and(|taken| taken == true)
    }
    fn set_open_at_login(&self, on: bool) -> std::result::Result<(), String> {
        ask_now(self.0, "setOpenAtLogin", json!([on])).map(drop).map_err(|error| error.message)
    }
    fn login_item_note(&self) -> Option<String> {
        maybe(&ask_now(self.0, "loginItemNote", json!([])).ok()?)
    }
}

/// Electron's safeStorage, as the tests make it up.
pub struct FakeStorage;

impl SafeStorage for FakeStorage {
    fn available(&self) -> bool {
        ask_now(0, "isEncryptionAvailable", json!([])).is_ok_and(|answer| answer == true)
    }
    fn encrypt(&self, text: &str) -> std::result::Result<Vec<u8>, String> {
        let data = ask_now(0, "encryptString", json!([text])).map_err(|error| error.message)?;
        Ok(hex::decode(text_of(&data)).unwrap_or_default())
    }
    fn decrypt(&self, data: &[u8]) -> std::result::Result<String, String> {
        ask_now(0, "decryptString", json!([hex::encode(data)])).map(|text| text_of(&text)).map_err(|error| error.message)
    }
}

fn text_of(value: &Json) -> String {
    text(value)
}

/// A made-up bridge behind the real server.
pub struct FakeBridge(pub u64);

impl FakeBridge {
    async fn ask(&self, name: &str, with: Json) -> Result<Json> {
        ask(self.0, name, with).await
    }
}

#[async_trait]
impl Calendars for FakeBridge {
    fn context(&self) -> Option<AccountContext> {
        None
    }
    fn login(&self) -> Option<(String, String)> {
        let config = ask_now(self.0, "getCalDAVConfig", json!([])).ok()?;
        Some((text(&config["username"]), text(&config["password"])))
    }
    fn check_login(&self, login: &Login, app: &CalendarApp) -> bool {
        let login = match login {
            Login::Password { username, password } => json!({ "username": username, "password": password }),
            Login::Checked { username, right } => json!({ "username": username, "verified": right }),
        };
        ask_now(self.0, "checkCalDAVLogin", json!([login, app])).is_ok_and(|answer| answer == "ok")
    }
    fn is_signed_in(&self) -> bool {
        ask_now(self.0, "isSignedIn", json!([])).is_ok_and(|answer| answer == true)
    }
    fn principal_name(&self) -> Option<String> {
        maybe(&ask_now(self.0, "principalDisplayName", json!([])).ok()?)
    }
    fn addresses(&self) -> Vec<String> {
        ask_now(self.0, "getAccountAddresses", json!([])).map(|list| texts(&list)).unwrap_or_default()
    }
    fn proton_username(&self) -> Option<String> {
        maybe(&ask_now(self.0, "getSignedInUsername", json!([])).ok()?)
    }
    fn is_opaque(&self, calendar: &CalendarRecord) -> bool {
        ask_now(self.0, "isCalendarOpaque", json!([calendar])).is_ok_and(|answer| answer != false)
    }
    fn record_error(&self, entry: RequestError) {
        let _ = ask_now(self.0, "recordCalDAVError", json!([entry]));
    }
    async fn view(&self) -> Result<Json> {
        self.ask("getBridgeState", json!([])).await
    }
    async fn calendars(&self) -> Result<Vec<CalendarRecord>> {
        list(&self.ask("getCalendars", json!([])).await?).map(crate::calendar_record).collect()
    }
    async fn calendar(&self, slug: &str) -> Result<Option<CalendarRecord>> {
        let calendar = self.ask("getCalendarBySlug", json!([slug])).await?;
        if calendar.is_object() { crate::calendar_record(&calendar).map(Some) } else { Ok(None) }
    }
    async fn events(&self, slug: &str, with_deleted: bool) -> Result<Vec<EventRecord>> {
        list(&self.ask("listEventsForSlug", json!([slug, with_deleted])).await?).map(crate::event_record).collect()
    }
    async fn save(&self, put: Put) -> Result<Saved> {
        let row = self.ask("upsertLocalEvent", json!([put.slug, put.resource, put.href, put.ics, { "ifMatch": put.if_match, "client": put.app }])).await?;
        Ok(Saved { read_again: text(&row["etag"]).is_empty(), row: crate::event_record(&row)? })
    }
    async fn delete(&self, slug: &str, uid: &str, notify: bool) -> Result<()> {
        self.ask("deleteLocalEvent", json!([slug, uid, { "notifyOrganizer": notify }])).await.map(drop)
    }
    async fn create_calendar(&self, slug: &str, appearance: Appearance) -> Result<()> {
        self.ask("createCalendarFromCalendarApp", json!([slug, appearance_json(&appearance)])).await.map(drop)
    }
    async fn change_calendar(&self, slug: &str, changes: Appearance) -> Result<()> {
        self.ask("updateCalendarAppearance", json!([slug, appearance_json(&changes)])).await.map(drop)
    }
    async fn untick(&self, slug: &str) -> Result<()> {
        self.ask("untickFromCalendarApp", json!([slug])).await.map(drop)
    }
    async fn set_availability(&self, slug: &str, opaque: bool) -> Result<()> {
        self.ask("setCalendarAvailability", json!([slug, opaque])).await.map(drop)
    }
    async fn contacts(&self) -> Vec<Contact> {
        let contacts = self.ask("listContactsForSearch", json!([])).await.unwrap_or_default();
        list(&contacts).map(|contact| Contact { email: text(&contact["email"]), name: text(&contact["name"]), is_you: contact["self"] == true }).collect()
    }
    async fn busy_times(&self, email: &str, from: i64, to: i64) -> Busy {
        let answer = self.ask("freeBusyOf", json!([email, from, to])).await.ok()?;
        (answer["known"] == true).then(|| BusyTimes { periods: list(&answer["periods"]).filter_map(|period| serde_json::from_value::<BusyPeriod>(period.clone()).ok()).collect(), end: number(&answer["end"]) })
    }
}

/// The accounts a test serves: real bridges by their number, or one made up.
pub struct Served {
    pub accounts: Vec<server::Account>,
}

impl server::Accounts for Served {
    fn list(&self) -> Vec<server::Account> {
        self.accounts.clone()
    }
    fn by_username(&self, username: &str) -> Option<server::Account> {
        self.accounts.iter().find(|account| account.login().is_some_and(|(name, _)| name == username)).cloned()
    }
    fn any(&self) -> Option<server::Account> {
        self.accounts.first().cloned()
    }
}

/// The real Proton, for the live run. Signing out leaves the session alone there: the next run goes on with it.
#[derive(Default)]
pub struct RealProton(Account);

#[async_trait]
impl Proton for RealProton {
    fn can(&self, _feature: Feature) -> bool {
        true
    }
    async fn sign_in(&self, wanted: SignIn) -> Result<u64> {
        self.0.sign_in(wanted).await
    }
    async fn sign_out(&self, _end: bool, only: Option<u64>) {
        self.0.sign_out(false, only).await;
    }
    fn is_signed_in(&self) -> bool {
        self.0.is_signed_in()
    }
    fn username(&self) -> Option<String> {
        self.0.username()
    }
    fn generation(&self) -> u64 {
        self.0.generation()
    }
    fn request_stats(&self) -> Option<RequestStats> {
        self.0.request_stats()
    }
    fn decrypt_stats(&self) -> Option<DecryptStats> {
        self.0.decrypt_stats()
    }
    fn addresses(&self) -> Vec<AccountAddress> {
        self.0.addresses()
    }
    async fn calendars(&self) -> Result<Vec<CalendarInfo>> {
        self.0.calendars().await
    }
    async fn events(&self, calendar: &str, from: i64, to: i64) -> Result<Vec<SyncedEvent>> {
        self.0.events(calendar, from, to).await
    }
    async fn events_by_uid(&self, calendar: &str, uid: &str) -> Result<Vec<SyncedEvent>> {
        self.0.events_by_uid(calendar, uid).await
    }
    async fn calendar_changes(&self, calendar: &str, cursor: Option<&str>) -> Result<CalendarChanges> {
        self.0.calendar_changes(calendar, cursor).await
    }
    async fn account_changes(&self, cursor: Option<&str>) -> Result<AccountChanges> {
        self.0.account_changes(cursor).await
    }
    async fn create_event(&self, calendar: &str, event: &EventData) -> Result<String> {
        self.0.create_event(calendar, event).await
    }
    async fn update_event(&self, calendar: &str, id: &str, event: &EventData) -> Result<()> {
        self.0.update_event(calendar, id, event).await
    }
    async fn delete_event(&self, calendar: &str, id: &str) -> Result<()> {
        self.0.delete_event(calendar, id).await
    }
    async fn sync_series(&self, calendar: &str, components: Vec<SeriesComponent>, delete: &[String]) -> Result<Vec<String>> {
        self.0.sync_series(calendar, components, delete).await
    }
    async fn set_reminders(&self, calendar: &str, id: &str, alarms: &[String]) -> Result<bool> {
        self.0.set_reminders(calendar, id, alarms).await
    }
    async fn update_calendar(&self, calendar: &str, changes: &Appearance) -> Result<()> {
        self.0.update_calendar(calendar, changes).await
    }
    async fn create_calendar(&self, appearance: &Appearance) -> Result<String> {
        self.0.create_calendar(appearance).await
    }
    async fn create_room(&self, provider: u8, title: &str, calendar: &str) -> Result<Conference> {
        self.0.create_room(provider, title, calendar).await
    }
    async fn rename_room(&self, url: &str, title: &str) -> Result<bool> {
        self.0.rename_room(url, title).await
    }
    async fn delete_room(&self, url: &str) -> Result<bool> {
        self.0.delete_room(url).await
    }
    async fn contacts(&self) -> Result<Vec<ContactAddress>> {
        self.0.contacts().await
    }
    async fn busy_schedule(&self, email: &str, from: i64, to: i64, zone: &str) -> Result<BusySchedule> {
        self.0.busy_schedule(email, from, to, zone).await
    }
    fn configure_invitations(&self, policy: EmailPolicy) {
        self.0.configure_invitations(policy);
    }
    fn known_invite_language(&self) -> Option<String> {
        self.0.known_invite_language()
    }
    async fn invite_language(&self) -> Option<String> {
        self.0.invite_language().await
    }
    async fn save_meeting(&self, meeting: &SaveMeeting) -> Result<Outcome> {
        self.0.save_meeting(meeting).await
    }
    async fn cancel_meeting(&self, calendar: &str, id: &str, notify: bool) -> Result<Outcome> {
        self.0.cancel_meeting(calendar, id, notify).await
    }
    async fn answer_invitation(&self, calendar: &str, id: &str, answer: InvitationAnswer, aligned: &[String]) -> Result<Outcome> {
        self.0.answer_invitation(calendar, id, answer, aligned).await
    }
    async fn remove_invitation(&self, calendar: &str, id: &str, notify: bool) -> Result<Outcome> {
        self.0.remove_invitation(calendar, id, notify).await
    }
    fn waiting_emails(&self) -> usize {
        self.0.waiting_emails()
    }
    async fn send_waiting_emails(&self) -> Result<(usize, usize, usize)> {
        self.0.send_waiting_emails().await
    }
    async fn apply_emailed_answers(&self, wanted: &AnswersToLookFor) -> Result<FoundAnswers> {
        self.0.apply_emailed_answers(wanted).await
    }
    async fn file_emails(&self, wanted: &EmailsToFile) -> Result<FiledEmails> {
        self.0.file_emails(wanted).await
    }
}
