//! Proton's change feeds: what happened in a calendar or in the account since a cursor, instead of listing everything
//! again. The shapes and the folding of their pages; the requests are made by client.rs.
//!
//! Upstream: client/src/change-feed.ts.

use indexmap::{IndexMap, IndexSet};
use serde::{Serialize, Serializer};
use serde_json::Value as Json;

use crate::error::{Error, Result};

/// How many pages of a feed are read in one go before the rest is left for the next time.
pub const MAX_FEED_PAGES: usize = 20;

/// What the feed says about a created or changed event: never its encrypted parts. Times in unix seconds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangedEvent {
    pub id: String,
    pub uid: String,
    pub calendar_id: String,
    pub start_time: i64,
    pub end_time: i64,
    /// The rule of a recurring series.
    pub rrule: Option<String>,
    /// The occurrence a single changed occurrence stands for.
    pub recurrence_id: Option<i64>,
    pub modify_time: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarChanges {
    pub calendar_id: String,
    /// To pass next time.
    pub cursor: String,
    /// False when no cursor was passed: nothing could be listed, everything must be read in full once.
    pub started: bool,
    /// List everything again (Proton asks for it, or did not know the cursor).
    pub refresh: bool,
    /// Created or changed events, the last word on each.
    #[serde(serialize_with = "values")]
    pub changed: IndexMap<String, ChangedEvent>,
    pub deleted: IndexSet<String>,
    /// The calendar's keys or settings changed.
    pub keys_changed: bool,
    pub requests: u32,
}

fn values<S: Serializer>(map: &IndexMap<String, ChangedEvent>, serializer: S) -> std::result::Result<S::Ok, S::Error> {
    serializer.collect_seq(map.values())
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "suites", derive(serde::Deserialize))]
pub struct AccountChanges {
    pub cursor: String,
    pub started: bool,
    pub refresh: bool,
    /// Calendars added, changed or removed, or a member (name, colour, permissions) changed.
    pub calendars: bool,
    pub addresses: bool,
    /// Messages created, changed or deleted.
    pub mail: bool,
    pub settings: bool,
    pub requests: u32,
}

fn filled(value: &Json) -> bool {
    value.as_array().is_some_and(|list| !list.is_empty())
}

/// What JavaScript takes for true.
pub(crate) fn truthy(value: &Json) -> bool {
    match value {
        Json::Null => false,
        Json::Bool(yes) => *yes,
        Json::Number(number) => number.as_f64() != Some(0.0),
        Json::String(text) => !text.is_empty(),
        _ => true,
    }
}

fn stub(calendar_id: &str, event: &Json) -> Option<ChangedEvent> {
    let number = |field: &str| event[field].as_i64().unwrap_or(0);
    Some(ChangedEvent {
        id: event["ID"].as_str()?.into(),
        uid: event["UID"].as_str()?.into(),
        calendar_id: event["CalendarID"].as_str().unwrap_or(calendar_id).into(),
        start_time: number("StartTime"),
        end_time: number("EndTime"),
        rrule: event["RRule"].as_str().filter(|rule| !rule.is_empty()).map(str::to_string),
        recurrence_id: event["RecurrenceID"].as_i64(),
        modify_time: number("ModifyTime"),
    })
}

impl CalendarChanges {
    pub fn new(calendar_id: &str, cursor: &str) -> Self {
        CalendarChanges { calendar_id: calendar_id.into(), cursor: cursor.into(), ..Default::default() }
    }

    /// Folds one page in: a later word on an event replaces an earlier one. Whether there are more pages.
    pub fn apply(&mut self, page: &Json) -> Result<bool> {
        if !page.is_object() {
            return Err(Error::Other("Proton answered the calendar feed without a body".into()));
        }
        if let Some(cursor) = page["CalendarModelEventID"].as_str().filter(|cursor| !cursor.is_empty()) {
            self.cursor = cursor.into();
        }
        self.refresh |= truthy(&page["Refresh"]);
        self.keys_changed |= filled(&page["CalendarKeys"]) || filled(&page["CalendarSettings"]);
        for item in page["CalendarEvents"].as_array().into_iter().flatten() {
            let Some(id) = item["ID"].as_str() else { continue };
            match item["Action"].as_i64() {
                Some(0) => {
                    self.changed.shift_remove(id);
                    self.deleted.insert(id.into());
                }
                Some(1 | 2) => match stub(&self.calendar_id, &item["Event"]) {
                    Some(event) => {
                        self.deleted.shift_remove(id);
                        self.changed.insert(id.into(), event);
                    }
                    // Nothing said about it: the only safe reading is "read everything again".
                    None => self.refresh = true,
                },
                _ => {}
            }
        }
        self.requests += 1;
        Ok(page["More"] == 1 || page["More"] == true)
    }
}

impl AccountChanges {
    pub fn new(cursor: &str) -> Self {
        AccountChanges { cursor: cursor.into(), ..Default::default() }
    }

    pub fn apply(&mut self, page: &Json) -> Result<bool> {
        if !page.is_object() {
            return Err(Error::Other("Proton answered the account feed without a body".into()));
        }
        if let Some(cursor) = page["EventID"].as_str().filter(|cursor| !cursor.is_empty()) {
            self.cursor = cursor.into();
        }
        self.refresh |= truthy(&page["Refresh"]);
        self.calendars |= filled(&page["Calendars"]) || filled(&page["CalendarMembers"]);
        self.addresses |= filled(&page["Addresses"]);
        self.mail |= filled(&page["Messages"]) || filled(&page["Conversations"]);
        self.settings |= ["MailSettings", "CalendarUserSettings", "UserSettings"].iter().any(|field| truthy(&page[*field]));
        self.requests += 1;
        Ok(page["More"] == 1 || page["More"] == true)
    }
}
