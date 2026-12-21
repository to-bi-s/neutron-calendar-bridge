//! Only for the old bridge tests (compare/bridge-tests.mjs): the private parts they look at and set, by the names the
//! TypeScript service has for them.

use serde_json::{Value as Json, json};

use super::{Bridge, Health, Outage, RefusedPasses, Text};
use crate::{config::DetailedLogging, mirror::{CalendarRecord, EventRecord}, proton::{Error, Kind, Result}, schedule::{PassKind, Trouble}, secrets::Credentials};

fn text(value: &Json) -> Option<String> {
    value.as_str().map(str::to_string)
}

fn unknown(name: &str) -> Error {
    Error::other(format!("NOT IN THE SUITES: {name}"))
}

impl Bridge {
    pub fn suite_get(&self, name: &str) -> Result<Json> {
        let troubles = |list: &indexmap::IndexMap<String, Trouble>| list.iter().map(|(id, trouble)| (id.clone(), json!({ "message": trouble.message, "at": trouble.at }))).collect::<serde_json::Map<_, _>>();
        let pending = self.pending_changes(None);
        let state = self.state();
        Ok(match name {
            "health" => json!(state.health),
            "message" => json!(state.message.say()),
            "slowDownUntil" => json!(state.paused_until),
            "slowDownText" => json!(state.paused_for),
            "outage" => state.outage.as_ref().map_or(Json::Null, |outage| json!({ "awakeMs": outage.awake_ms, "lastCheckAt": outage.last_check_at, "notified": outage.notified })),
            "refusedPasses" => state.refused_passes.as_ref().map_or(Json::Null, |refused| json!({ "count": refused.count, "since": refused.since, "notified": refused.notified })),
            "outageCheck" => json!(state.outage_check.is_some()),
            "sessionRecovery" => json!(state.recovery.is_some()),
            "queueRunner" => json!(state.queue_runner.is_some()),
            "passInFlight" => json!(state.pass.is_some()),
            "calendarClearing" => json!(state.clearing.is_some()),
            "flushInFlight" => json!(state.flush.is_some()),
            "syncQueue" => state.queue.iter().map(|job| json!({ "calendarId": job.calendar_id, "manual": job.manual, "clearsWarnings": job.clears_warnings, "full": job.full })).collect(),
            "syncingCalendarId" => json!(state.job.as_ref().map(|job| &job.calendar_id)),
            "lastPass" => json!(state.pass_history.last()),
            "passHistory" => json!(state.pass_history),
            "nextSyncAt" => json!(state.next_sync_at),
            "lastActivityAt" => json!(state.last_activity_at),
            "holidaysSyncedOn" => json!(state.holidays_synced_on),
            "fullPassDay" => json!(state.full_pass_day),
            "passesStarted" => json!(state.passes_started),
            "session" => json!(state.session),
            "polling" => json!(state.polling),
            "signInRetryTimer" => json!(state.sign_in_timer.is_set()),
            "connectivityTimer" => json!(state.connectivity_timer.is_set()),
            "syncTimer" => json!(state.sync_timer.is_set()),
            "resumeTimer" => json!(state.resume_timer.is_set()),
            "outboxTimer" => json!(state.outbox_timer.is_set()),
            "midnightTimer" => json!(state.midnight_timer.is_set()),
            "calendarWarnings" => Json::Object(troubles(&state.calendar_warnings)),
            "calendarErrors" => Json::Object(troubles(&state.calendar_errors)),
            "connectionError" => json!(state.connection_error.as_ref().map(|trouble| json!({ "message": trouble.message, "at": trouble.at }))),
            "calendarEmailsGone" => json!(state.emails_gone),
            "calendarEmailsChangedUids" => json!(state.emails_changed),
            "protonUidByEventId" => json!(state.proton_uids),
            "pendingSignIn" => json!(state.waiting_sign_in.as_ref().map(|credentials| json!({ "username": credentials.username, "password": credentials.password }))),
            "pendingHumanVerification" => json!(state.verification),
            "signInPrompt" => json!(state.prompt.as_ref().map(|prompt| &prompt.view)),
            "accountAddresses" => json!(state.addresses),
            "activeAddresses" => json!(state.active_addresses),
            "recentInvitationEmails" => json!(state.recent_emails),
            "recentCalDAVErrors" => json!(state.recent_errors),
            "contacts" => json!(state.contacts.as_ref().map(|(at, list)| json!({ "at": at, "entries": list.iter().map(|(email, name)| json!({ "email": email, "name": name })).collect::<Vec<_>>() }))),
            "busyCache" => json!(state.busy.iter().map(|(key, known)| (key.clone(), known.at)).collect::<std::collections::BTreeMap<_, _>>()),
            "ownBusy" => json!(state.own_busy.is_some()),
            "replacedVersions" => json!(state.replaced_versions.iter().map(|((calendar, uid), versions)| (format!("{calendar}\0{uid}"), versions.iter().map(|version| json!({ "etag": version.etag, "serializedIcs": version.ics, "at": version.at })).collect::<Vec<_>>())).collect::<std::collections::BTreeMap<_, _>>()),
            "verifiedThisRun" => json!(state.verified),
            "localCopyNote" => json!(state.local_copy_note),
            "lastSuccessfulSyncAt" => json!(state.last_successful_sync_at),
            "lastAttemptedSyncAt" => json!(state.last_attempted_sync_at),
            "accountCursor" => json!(state.account_cursor),
            "mailboxDue" => json!(state.mailbox_due),
            "calendarEmailsStatus" => json!(state.emails_status),
            "calendarEmailsMoved" => json!(state.emails_moved),
            "emailedAnswersLookedBackAt" => json!(state.answers_looked_back_at),
            "knownUsername" => json!(state.known_username),
            "pendingCount" => json!(pending),
            "detailedLoggingTimer" => json!(state.logging_timer.is_set()),
            "detailedLogging" => json!(self.config.load().detailed_logging != DetailedLogging::Off),
            other => return Err(unknown(other)),
        })
    }

    pub fn suite_set(&self, name: &str, value: &Json) -> Result<()> {
        let number = value.as_i64().or_else(|| value.as_f64().map(|value| value as i64));
        let strings = || value.as_array().into_iter().flatten().filter_map(text).collect::<Vec<_>>();
        {
            let mut pace = self.pace.write().expect("lock");
            match name {
                "resumeSyncDelayMs" => {
                    pace.resume_delay_ms = number.unwrap_or(0);
                    return Ok(());
                }
                "resumeRetryMs" => {
                    pace.resume_retry_ms = number.unwrap_or(0);
                    return Ok(());
                }
                "appearanceAnswerMs" => {
                    pace.appearance_answer_ms = number.unwrap_or(0);
                    return Ok(());
                }
                _ => {}
            }
        }
        let mut state = self.state();
        match name {
            "health" => state.health = serde_json::from_value(value.clone()).unwrap_or(Health::Error),
            "message" => state.message = Text::from(text(value).unwrap_or_default()),
            "slowDownUntil" => state.paused_until = number.unwrap_or(0),
            "slowDownText" => state.paused_for = text(value),
            "outage" => state.outage = value.is_object().then(|| Outage {
                awake_ms: value["awakeMs"].as_i64().unwrap_or(0),
                last_check_at: value["lastCheckAt"].as_i64().unwrap_or(0),
                notified: value["notified"] == true,
            }),
            "refusedPasses" => state.refused_passes = value.is_object().then(|| RefusedPasses {
                count: value["count"].as_u64().unwrap_or(0) as u32,
                since: value["since"].as_i64().unwrap_or(0),
                notified: value["notified"] == true,
            }),
            "localCaldavPassword" => state.caldav_password = text(value),
            "starting" => state.starting = value == true,
            "holidaysSyncedOn" => state.holidays_synced_on = text(value),
            "fullPassDay" => state.full_pass_day = text(value),
            "lastActivityAt" => state.last_activity_at = number.unwrap_or(0),
            "pendingSignIn" | "pendingCredentials" => {
                let credentials = value.is_object().then(|| Credentials { username: text(&value["username"]).unwrap_or_default(), password: text(&value["password"]).unwrap_or_default() });
                if name == "pendingSignIn" { state.waiting_sign_in = credentials } else { state.verification_for = credentials }
            }
            "pendingHumanVerification" => state.verification = value.is_object().then(|| proton_calendar::error::HumanVerification {
                token: text(&value["token"]).unwrap_or_default(),
                methods: value["methods"].as_array().into_iter().flatten().filter_map(text).collect(),
                token_type: text(&value["tokenType"]),
                title: text(&value["title"]),
                description: text(&value["description"]),
                web_url: text(&value["webUrl"]),
                expires_at: value["expiresAt"].as_i64(),
            }),
            "accountAddresses" => state.addresses = strings(),
            "activeAddresses" => state.active_addresses = strings(),
            "ownBusy" => state.own_busy = None,
            "contacts" => {
                let entry = |entry: &Json| (text(&entry["email"]).unwrap_or_default(), text(&entry["name"]).unwrap_or_default());
                state.contacts = value.is_object().then(|| (value["at"].as_i64().unwrap_or(0), value["entries"].as_array().into_iter().flatten().map(entry).collect()));
            }
            "busyCache" => match value.as_object() {
                None => state.busy.clear(),
                Some(times) => for (key, at) in times {
                    if let Some(known) = state.busy.get_mut(key) {
                        known.at = at.as_i64().unwrap_or(0);
                    }
                },
            },
            "calendarEmailsGone" => state.emails_gone = serde_json::from_value(value.clone()).unwrap_or_default(),
            "passesStarted" => state.passes_started = number.unwrap_or(0) as u64,
            "protonUidByEventId" => state.proton_uids = serde_json::from_value(value.clone()).unwrap_or_default(),
            "accountCursor" => state.account_cursor = text(value),
            "mailboxDue" => state.mailbox_due = value == true,
            "knownUsername" => state.known_username = text(value),
            "verifiedThisRun" => state.verified = value == true,
            "resumeTimer" => state.resume_timer.stop(),
            "emailedAnswersLookedBackAt" => state.answers_looked_back_at = number.unwrap_or(0),
            "session" => state.session = number.unwrap_or(0) as u64,
            other => return Err(unknown(other)),
        }
        Ok(())
    }

    /// Waits for work under way, if there is any.
    pub async fn suite_wait(&self, name: &str) {
        let running = {
            let state = self.state();
            match name {
                "outageCheck" => state.outage_check.clone(),
                "sessionRecovery" => state.recovery.clone(),
                "queueRunner" => state.queue_runner.clone(),
                "calendarClearing" => state.clearing.clone(),
                "flushInFlight" => state.flush.clone(),
                _ => None,
            }
        };
        if let Some(running) = running {
            running.await;
        }
    }

    /// Waits for the sends of waiting changes that were started in the background (not for ever: a test may hold one).
    pub async fn suite_flushed(&self) {
        let started = std::mem::take(&mut *self.suite_flushes.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
        for sending in started {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(5), sending).await;
        }
    }

    pub fn suite_mirror(&self) -> &crate::mirror::Mirror {
        &self.mirror
    }

    pub fn suite_secrets(&self) -> &crate::secrets::SecretStore {
        &self.secrets
    }

    pub fn suite_config(&self) -> &crate::config::ConfigStore {
        &self.config
    }

    pub async fn suite_pass(&self) -> Result<()> {
        self.scoped(self.perform_sync(PassKind::Auto)).await
    }

    pub async fn suite_sync_now(&self, kind: PassKind, own: bool) -> Result<()> {
        self.scoped(self.next_pass(kind, own)).await
    }

    pub async fn suite_sync_events(&self, id: &str, full: bool) -> Result<()> {
        let calendar = self.mirror.calendar(id)?.ok_or("no such calendar".to_string())?;
        self.sync_events(&calendar, full).await
    }

    pub async fn suite_write(&self, change: impl Future<Output = Result<Json>>) -> Result<Json> {
        self.write(change).await
    }

    pub fn suite_reconcile(&self, remote: Vec<proton_calendar::client::CalendarInfo>) -> Result<Vec<CalendarRecord>> {
        self.reconcile_calendars(remote, None)
    }

    pub async fn suite_list_in_full(&self, calendar: &CalendarRecord) -> Result<()> {
        self.list_in_full(calendar).await
    }

    pub fn suite_replaced(&self, row: &EventRecord) {
        self.remember_replaced(row);
    }

    pub fn suite_gone(&self, row: &EventRecord) {
        self.note_meeting_gone(row, crate::now_ms());
    }

    pub fn suite_proton_uid(&self, row: &EventRecord) -> String {
        self.proton_uid(row)
    }

    pub async fn suite_fresh_link(&self, calendar: &CalendarRecord, row: EventRecord) -> Result<()> {
        self.with_fresh_link(calendar, Some(row)).await.map(drop)
    }

    /// Answers to made-up events "suite:0", "suite:1" …: what each comes to is the test's.
    pub async fn suite_steps(&self, calendar: &CalendarRecord, row: &EventRecord, count: usize) -> Result<()> {
        self.suite_run(calendar, row, count).await
    }

    /// Gives up the prompt as if nobody had answered in time.
    pub fn suite_prompt_over(&self) {
        self.prompt_over();
    }

    /// Small private functions, by their TypeScript names.
    pub async fn suite_call(&self, name: &str, args: &[Json]) -> Result<Json> {
        let none = Json::Null;
        let arg = |at: usize| args.get(at).unwrap_or(&none);
        match name {
            "stopPolling" => self.stop_polling(),
            "startPolling" => self.start_polling(),
            "scheduleNextSync" => self.schedule_next_sync(),
            "refreshAccountAddresses" => self.refresh_addresses(),
            "checkConnectivity" => self.check_connectivity().await,
            "recoverSession" => self.recover_session(),
            "noteActivity" => self.note_activity(),
            "notePending" => self.note_pending(arg(0).as_str().unwrap_or(""), arg(1).as_str().unwrap_or(""), *arg(2) == true),
            "loadPendingUids" => self.load_pending(),
            "enqueue" => self.enqueue(super::Job {
                calendar_id: text(arg(0)).unwrap_or_default(),
                manual: arg(1)["manual"] == true,
                clears_warnings: arg(1)["clearsWarnings"] == true,
                full: arg(1)["full"] != false,
            }),
            "drainQueue" => self.drain_queue().await,
            "performSignOut" => self.sign_out().await,
            "runOutbox" => self.flush_outbox().await,
            "notify" => self.notify(serde_json::from_value(arg(0).clone()).map_err(|error| Error::other(error.to_string()))?),
            "noteSlowDown" => self.note_slow_down(&Error::new(Kind::RateLimited { retry_at: arg(0)["retryAt"].as_i64().unwrap_or(0), before_write: false }, "slow")),
            "usesChangeFeed" => return Ok(json!(self.follows_feeds())),
            "setHealth" => self.set_health(serde_json::from_value(arg(0).clone()).unwrap_or(Health::Error), match text(&arg(1)["key"]) {
                Some(key) => Text::new(move || crate::texts::say(&key, &[])),
                None => Text::from(text(arg(1)).unwrap_or_default()),
            }),
            other => return Err(unknown(other)),
        }
        Ok(Json::Null)
    }
}
