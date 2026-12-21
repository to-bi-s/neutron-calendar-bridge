//! Pure functions, by their TypeScript names: the tests run both and expect the same of both.

use std::path::{Path, PathBuf};

use neutron_bridge::{
    apps::CalendarApp,
    autostart,
    bridge::Health,
    config::email_list,
    digest, free_busy, ics, logs,
    menu::{self, AccountState, MenuState, Phase, Update},
    mirror::EventRecord,
    principals::{self, Contact},
    profile::{Profile, stable_uuid},
    proton::{Error, Result},
    schedule::{self, AccountDot, PassKind, Trouble},
    series::{self, You},
    server::CalendarProperties,
    texts, vtimezone,
};
use proton_calendar::{events::incoming, ical::Component, video::Conference};
use serde_json::{Value as Json, json};

use crate::{event_record, fakes, maybe, text};

fn number(value: &Json) -> i64 {
    value.as_i64().or_else(|| value.as_f64().map(|value| value as i64)).unwrap_or(0)
}

fn events(value: &Json) -> Vec<Component> {
    value.as_array().into_iter().flatten().filter_map(Component::from_json).collect()
}

fn texts_of(value: &Json) -> Vec<String> {
    value.as_array().into_iter().flatten().filter_map(maybe).collect()
}

fn date(value: &Json) -> Option<proton_calendar::time::Date> {
    value.is_object().then(|| proton_calendar::time::Date::new(number(&value["year"]), number(&value["month"]), number(&value["day"])))
}

fn plain(event: &Json) -> ics::Plain {
    ics::Plain {
        proton_event_id: text(&event["protonEventId"]),
        proton_calendar_id: text(&event["protonCalendarId"]),
        uid: text(&event["uid"]),
        href: text(&event["href"]),
        title: text(&event["title"]),
        description: text(&event["description"]),
        location: text(&event["location"]),
        start_timestamp: number(&event["startTimestamp"]),
        end_timestamp: number(&event["endTimestamp"]),
        timezone: text(&event["timezone"]),
        is_all_day: event["isAllDay"] == true,
        modified_timestamp: number(&event["modifiedTimestamp"]),
        proton_event_ids: serde_json::from_value(event["protonEventIds"].clone()).unwrap_or_default(),
        days: date(&event["allDay"]["start"]).map(|start| (start, date(&event["allDay"]["end"]))),
        alarms: texts_of(&event["alarms"]),
        conference: serde_json::from_value(event["conference"].clone()).ok(),
    }
}

/// An account of the menu; without a phase, from its health as the TypeScript menu does.
fn account(value: &Json) -> AccountState {
    let health: Health = serde_json::from_value(value["health"].clone()).unwrap_or_default();
    let signed_in = value["signedIn"] == true;
    let by_health = match health {
        Health::Connecting => Phase::Connecting,
        _ if !signed_in => if health == Health::Error { Phase::Error } else { Phase::SignedOut },
        Health::Error => Phase::Error,
        _ => Phase::Ready,
    };
    AccountState {
        id: maybe(&value["id"]),
        health,
        message: text(&value["message"]),
        signed_in,
        username: maybe(&value["username"]),
        calendars: match value["calendars"].as_str() {
            Some("error") => AccountDot::Error,
            Some("warning") => AccountDot::Warning,
            Some("warning-syncing") => AccountDot::WarningSyncing,
            Some("syncing") => AccountDot::Syncing,
            _ => AccountDot::Ok,
        },
        phase: serde_json::from_value(value["phase"].clone()).unwrap_or(by_health),
    }
}

fn menu_state(value: &Json) -> Option<MenuState> {
    value.is_object().then(|| MenuState {
        accounts: value["accounts"].as_array().into_iter().flatten().map(account).collect(),
        signing_in: value["signingIn"].is_object().then(|| account(&value["signingIn"])),
        update: serde_json::from_value::<Update>(value["update"].clone()).ok(),
    })
}

fn status_json((status, label): (menu::MenuStatus, String)) -> Json {
    json!({ "status": status, "label": label })
}

fn contacts(value: &Json) -> Vec<Contact> {
    value.as_array().into_iter().flatten().map(|contact| Contact { email: text(&contact["email"]), name: text(&contact["name"]), is_you: contact["self"] == true }).collect()
}

pub fn call(what: &str, with: &[Json]) -> Result<Json> {
    let none = Json::Null;
    let arg = |at: usize| with.get(at).unwrap_or(&none);
    let words = |at: usize| text(arg(at));
    let refused = |message: String| Error::other(message);
    Ok(match what {
        // Texts
        "setLanguage" => {
            texts::set_language(&words(0));
            Json::Null
        }
        "t" | "tn" => {
            let values: Vec<(String, String)> = arg(if what == "t" { 1 } else { 3 }).as_object().into_iter().flatten().map(|(name, value)| (name.clone(), value.as_str().map_or_else(|| value.to_string(), str::to_string))).collect();
            let values: Vec<(&str, &str)> = values.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
            json!(if what == "t" { texts::say(&words(0), &values) } else { texts::say_count(&words(0), &words(1), number(arg(2)) as usize, &values) })
        }
        "languageForLocale" => json!(texts::language_for_locale(&words(0))),
        "resolveLanguage" => json!(texts::resolve_language(&words(0), &words(1))),
        "catalogFor" => json!(texts::catalog_for(&words(0))),
        // Logs
        "setDetailedLogging" => {
            logs::set_detailed_logging(arg(0).as_i64().unwrap_or(if arg(0).is_null() || arg(0).as_f64().is_some_and(|until| until > 0.0) { logs::FOREVER } else { 0 }));
            Json::Null
        }
        "isDetailedLogging" => json!(arg(0).as_i64().map_or_else(logs::is_detailed_logging, logs::is_detailed_logging_at)),
        "logLine" => json!(logs::log_line(&words(0), arg(1).as_bool().unwrap_or_else(logs::is_detailed_logging))),
        "withoutAddresses" => json!(logs::without_addresses(&words(0))),
        "deleteLogFiles" => {
            logs::delete_log_files(Path::new(&words(0)));
            Json::Null
        }
        // One round trip: the answer comes after every log line the program wrote before it.
        "settled" => Json::Null,
        "removeOldLogsOnce" => json!(logs::remove_old_logs_once(Path::new(&words(0))).map_err(|error| refused(error.to_string()))?),
        // Apps
        "caldavClientOf" => json!(CalendarApp::of(&words(0))),
        // Settings
        "normalizeEmailList" => json!(email_list(arg(0))),
        // Schedule
        "touchesWindow" => json!(schedule::touches_window(number(arg(0)), number(arg(1)), arg(2).as_str(), number(arg(3)), number(arg(4)), arg(5).as_f64().map(|end| end as i64))),
        "includesHolidays" => {
            let kind = match arg(0).as_str() {
                Some("login") => PassKind::Login,
                Some("refresh") => PassKind::Refresh,
                _ => PassKind::Auto,
            };
            json!(schedule::includes_holidays(kind, arg(1).as_str(), &words(2)))
        }
        "isWarningWorthy" => json!(schedule::is_warning_worthy(&words(0), number(arg(1)) as u16)),
        "nextSyncDelayMs" => json!(schedule::next_sync_delay(number(&arg(0)["now"]), number(&arg(0)["lastActivityAt"]), number(&arg(0)["intervalMs"]), arg(0)["adaptive"] == true)),
        "localDayOf" => json!(schedule::local_day(number(arg(0)))),
        "msUntilLocalMidnight" => json!(schedule::ms_until_midnight(number(arg(0)))),
        "trayCalendarsStatusOf" => {
            let has = |status: &str| texts_of(arg(0)).iter().any(|known| known == status);
            json!(schedule::account_dot(has("error"), has("warning"), *arg(1) == true))
        }
        "calendarStatusOf" => {
            let trouble = |name: &str| arg(0)[name].is_object().then(|| Trouble { message: text(&arg(0)[name]["message"]), at: number(&arg(0)[name]["at"]) });
            let (connection, error, warning) = (trouble("connectionError"), trouble("error"), trouble("warning"));
            let (status, message, at) = schedule::calendar_status(arg(0)["removed"] == true, arg(0)["syncEnabled"] == true, connection.as_ref(), error.as_ref(), warning.as_ref());
            json!({ "status": status, "message": message, "at": at })
        }
        // The menu
        "trayMenuItems" => json!(menu::menu_items(menu_state(arg(0)).as_ref())),
        "trayOverallStatus" => status_json(menu::overall_status(menu_state(arg(0)).as_ref())),
        "trayStatusOf" => status_json(menu::overall_status(arg(0).is_object().then(|| MenuState { accounts: vec![account(arg(0))], ..Default::default() }).as_ref())),
        "webCalendarUrl" => json!(menu::web_calendar_url(arg(0).as_str())),
        // Calendar.app's profile
        "stableUuid" => json!(stable_uuid(&words(0))),
        "buildCalDAVProfile" => {
            let of = |name: &str| text(&arg(0)[name]);
            let port = u16::try_from(number(&arg(0)["port"])).ok().filter(|port| *port > 0).ok_or_else(|| refused(format!("not a port: {}", arg(0)["port"])))?;
            json!(Profile {
                account_name: &of("accountName"),
                identifier: &of("identifier"),
                description: &of("description"),
                host: &of("host"),
                port,
                username: &of("username"),
                password: &of("password"),
                principal_path: &of("principalPath"),
            }.text()?)
        }
        // Starting with the system (Linux)
        "autostartFile" => json!(autostart::entry_file(Path::new(&words(0)))),
        "linuxLaunchCommand" => {
            let there = texts_of(arg(2));
            json!(autostart::launch_command(arg(0).as_str(), &words(1), |path| there.iter().any(|known| known == path)))
        }
        "desktopExec" => json!(autostart::exec_value(&words(0))),
        "autostartStatus" => json!(match autostart::status(Path::new(&words(0)), &words(1)) {
            autostart::Status::Enabled => "enabled",
            autostart::Status::NotRegistered => "not-registered",
            autostart::Status::OtherApp => "other-app",
        }),
        "writeAutostart" => json!(autostart::write(&PathBuf::from(words(0)), &words(1), &words(2)).map_err(|error| refused(error.to_string()))?),
        "removeAutostart" => {
            autostart::remove(Path::new(&words(0)));
            Json::Null
        }
        // iCalendar
        "slugify" => json!(ics::slugify(&words(0))),
        "toIcs" => json!(plain(arg(0)).ics()),
        "buildEventRecordShape" => json!(plain(arg(0)).record(arg(1).as_str())),
        "parseIcs" => {
            let event = ics::read_event(&words(0), arg(1).as_str())?;
            json!({ "uid": event.uid, "eventData": {
                "title": event.title, "description": event.description, "location": event.location, "startTime": event.start, "endTime": event.end, "timezone": event.timezone, "isAllDay": event.is_all_day,
                "conference": event.conference
            } })
        }
        "withoutTimeZoneOnDates" => json!(ics::without_zone_on_dates(&words(0))),
        "buildVtimezoneLines" => json!(vtimezone::vtimezone_lines(&words(0), arg(1).as_i64().unwrap_or_else(vtimezone::this_year))),
        "withAlarmStateOf" => json!(ics::with_alarm_state_of(event_record(arg(0))?, &words(1))),
        "conferenceLines" => json!(ics::conference_lines(serde_json::from_value::<Conference>(arg(0).clone()).ok().as_ref())),
        "conferenceOfIcsText" => json!(ics::conference_of_ics(&words(0))),
        "icsHasConferenceRemoval" => json!(ics::has_conference_removal(&words(0))),
        "firstVeventOf" => json!(ics::first_event(&words(0)).map(|event| json!({ "location": event.location, "title": event.title, "hasConference": event.has_conference }))),
        "restoreConferenceLines" => json!(ics::restore_conference_lines(&words(0), arg(1).as_str())),
        "withConferenceRemoved" => json!(ics::with_conference_removed(&words(0))),
        // Series
        "sameForProton" => json!(series::same_for_proton(&events(arg(0)), &events(arg(1)))),
        "icsHasRecurrence" => json!(series::has_recurrence(&words(0))),
        "icsHasParticipants" => json!(series::has_participants(&words(0))),
        "formatRrule" => {
            let event = Component::from_json(&json!({ "component": "vevent", "rrule": { "value": arg(0) } }));
            json!(event.and_then(|event| series::rule_of(&event)))
        }
        "ownAnswerChanges" => json!(You::new(&texts_of(arg(2))).changed_answers(&events(arg(0)), &events(arg(1))).map(|changes| changes.into_iter().map(|(key, answer)| json!({ "key": key, "answer": answer })).collect::<Vec<_>>())),
        "answersNewOccurrence" => json!(You::new(&texts_of(arg(2))).answers_new_occurrence(&events(arg(0)), &events(arg(1)))),
        "groupIntoSeries" => {
            let events: Vec<_> = arg(0).as_array().into_iter().flatten().map(fakes::event).collect();
            series::group_into_series(&events).iter().map(|series| json!({ "uid": series.uid, "key": series.key, "duplicates": series.duplicates, "more": series.is_more_than_plain(), "ids": series.event_ids() })).collect()
        }
        "buildSeriesIcs" => {
            let events: Vec<_> = arg(0).as_array().into_iter().flatten().map(fakes::event).collect();
            let all = series::group_into_series(&events);
            json!(all.first().map(|series| series.ics(arg(2).as_str().unwrap_or(&series.uid), arg(1).as_i64().unwrap_or_else(vtimezone::this_year))))
        }
        "incoming" => incoming(&words(0))?.iter().map(Component::to_json).collect(),
        // Guests
        "contactPrincipalToken" => json!(principals::token(&words(0))),
        "emailOfContactPrincipalToken" => json!(principals::email_of_token(&words(0))),
        "searchContacts" => principals::parse(&words(1)).map(|report| principals::search(&contacts(arg(0)), &report)).unwrap_or_default().iter().map(|contact| json!({ "email": contact.email, "name": contact.name, "self": contact.is_you })).collect(),
        "parseFreeBusyRequest" => json!(free_busy::parse(&words(0)).map(|request| json!({ "uid": request.uid, "organizer": request.organizer, "attendees": request.guests, "window": request.window }))),
        "freeBusyReplyIcs" => {
            let request = free_busy::Request { uid: text(&arg(0)["uid"]), organizer: text(&arg(0)["organizer"]), guests: texts_of(&arg(0)["attendees"]), window: None };
            let periods: Vec<proton_calendar::busy::BusyPeriod> = arg(2).as_array().into_iter().flatten().map(|period| proton_calendar::busy::BusyPeriod {
                start: number(&period["start"]), end: number(&period["end"]), all_day: period["allDay"] == true, tentative: period["tentative"] == true
            }).collect();
            json!(free_busy::reply(&request, &words(1), (number(&arg(0)["start"]), number(&arg(0)["end"])), &periods, number(arg(3))))
        }
        // The server
        "parseCalendarProperties" => {
            let all = CalendarProperties::read(&words(0));
            let mut out = json!({ "others": all.others, "removed": all.removed });
            for (name, value) in [("displayName", json!(all.name)), ("color", json!(all.color)), ("description", json!(all.description)), ("order", json!(all.order)), ("components", json!(all.components)), ("transparency", json!(all.opaque.map(|opaque| if opaque { "opaque" } else { "transparent" })))] {
                if !value.is_null() {
                    out[name] = value;
                }
            }
            out
        }
        "isTaskListRequest" => json!(CalendarProperties { name: maybe(&arg(0)["displayName"]), components: arg(0)["components"].is_array().then(|| texts_of(&arg(0)["components"])), ..Default::default() }.is_task_list()),
        "requestedPropertyNames" => json!(neutron_bridge::server::asked_for(&words(0))),
        "digestRealm" => json!(digest::REALM),
        "rows" => json!(serde_json::from_value::<Vec<EventRecord>>(arg(0).clone()).is_ok()),
        other => panic!("the suites know no function \"{other}\""),
    })
}
