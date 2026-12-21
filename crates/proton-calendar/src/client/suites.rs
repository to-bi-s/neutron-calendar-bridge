//! Only for compare/suites.mjs, which runs the TypeScript library's own test suites against this library: an account as a
//! suite made it up, without a sign-in, and a look into what the client remembers. Never part of the app.

use std::sync::Arc;

use serde_json::{Value as Json, json};

use super::{Account, Calendar, Client, Session, calendars::owned, invitations::{Deferred, EmailRecord, Prepared}};
use crate::{
    crypto::{AccountKeys, AddressKey, PrivateKey, import_key},
    error::{Error, Result},
    transport::Request,
};

fn key(json: &Json) -> Result<PrivateKey> {
    Ok(import_key(json["armored"].as_str().unwrap_or(""), b"suite")?)
}

fn keys(json: &Json) -> Result<Vec<PrivateKey>> {
    json.as_array().into_iter().flatten().map(key).collect()
}

impl Client {
    /// The account of this moment: suites change it between two calls.
    pub fn suite_account(&self, with: &Json) -> Result<()> {
        let mut account = AccountKeys { user: keys(&with["userKeys"])?, ..Default::default() };
        for (id, list) in with["addressKeys"].as_object().into_iter().flatten() {
            let of_address = list.as_array().into_iter().flatten().map(|json| Ok(AddressKey { key: key(json)?, flags: json["flags"].as_i64().unwrap_or(3), primary: json["primary"] == 1 })).collect::<Result<_>>()?;
            account.addresses.insert(id.clone(), of_address);
        }
        let addresses = with["addresses"].as_array().cloned().unwrap_or_default();
        let policy = serde_json::from_value(with["policy"].clone()).map_err(|error| Error::Other(error.to_string()))?;
        self.configure_invitations(Some(policy), with["app"].as_str())?;
        let mut state = self.state();
        // (without tokens, so that a 401 is passed on)
        state.session = Some(Session { uid: "suite".into(), access_token: String::new(), refresh_token: String::new(), key_password: None, password_mode: None });
        state.account = Some(Arc::new(Account { user: json!({}), addresses, keys: account }));
        state.calendars.clear();
        state.windows.clear();
        Ok(())
    }

    /// A calendar with its keys, as the suite gives them.
    pub(super) async fn suite_calendar(&self, id: &str) -> Result<Arc<Calendar>> {
        let answer = self.transport.send(Request { method: "CALENDAR", url: id.into(), headers: Vec::new(), body: None, file: false }).await?.data;
        let keys = keys(&answer["keys"])?;
        let calendar = Arc::new(Calendar { primary: keys.first().cloned(), keys, settings: answer["settings"].clone(), member_id: answer["memberId"].as_str().unwrap_or("").into(), member_email: owned(&answer["memberEmail"]) });
        self.state().calendars.insert(id.into(), calendar.clone());
        Ok(calendar)
    }

    /// The emails that wait, each with the number its content is kept under.
    pub fn suite_waiting(&self) -> Json {
        let state = &mut *self.state();
        let kept = &mut state.suite_emails;
        state.mails.deferred.iter().map(|entry| {
            let number = kept.iter().position(|email| Arc::ptr_eq(&email.preferences, &entry.email.preferences) && email.ics == entry.email.ics).unwrap_or_else(|| {
                kept.push(entry.email.clone());
                kept.len() - 1
            });
            let to: Vec<Json> = entry.email.to.iter().map(|(email, name)| json!({ "Address": email, "Name": name })).collect();
            json!({ "email": { "number": number, "record": entry.email.record, "to": to }, "retryAt": entry.retry_at, "since": entry.since })
        }).collect()
    }

    /// Puts back what the suite made of that list. An entry without a number is one the suite made up: only a record.
    pub fn suite_set_waiting(&self, list: &Json) {
        let state = &mut *self.state();
        state.mails.deferred = list.as_array().into_iter().flatten().filter_map(|entry| {
            let known = entry["email"]["number"].as_u64().and_then(|number| state.suite_emails.get(number as usize)).or(state.suite_emails.first())?;
            let record = &entry["email"]["record"];
            let text = |field: &str| record[field].as_str().unwrap_or("").to_string();
            let email = if entry["email"]["number"].is_null() { Prepared { record: EmailRecord { subject: text("subject"), event_uid: text("eventUid"), ..known.record.clone() }, ..known.clone() } } else { known.clone() };
            Some(Deferred { email, retry_at: entry["retryAt"].as_i64().unwrap_or(0), since: entry["since"].as_i64().unwrap_or(0) })
        }).collect();
    }

    pub fn suite_forget_sent(&self) {
        self.state().mails.pending.clear();
    }

    pub async fn suite_forget_answers(&self) {
        *self.answers.lock().await = Default::default();
    }

    pub async fn suite_forget_filed(&self) {
        *self.filed.lock().await = Default::default();
    }

    /// These emails are looked at in the next run.
    pub async fn suite_due(&self, ids: &[String]) {
        self.filed.lock().await.due(ids);
    }
}
