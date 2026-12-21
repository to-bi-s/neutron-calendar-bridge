//! The Rust library against what the TypeScript library was recorded doing (`node compare/record.mjs`).
//! RECORDED=<folder> reads other recordings, e.g. the many random cases of a longer run.

use proton_calendar::{
    busy::{BusyPeriod, busy_periods, merge_busy_periods, series_last_end},
    colours::proton_colour,
    crypto::import_key,
    events::{Reader, synced},
    ical::{Param, Property, Value as IcalValue, parse, parse_calendar_file, parse_with_folding_recovery, serialize},
    people::{canonical_email, canonical_internal_email, email_of_mailto, emails_without_token, is_valid_email, participant_email, participation, same_people, with_alias_of, with_tokens},
    email::{About, Method, body, find_guest, has_news_for_guests, invite_ics, subject},
    language::Style,
    recurrence::{Occurrence, first_occurrences, is_rule_subset, occurrences_between, same_rule},
    reminders::{alarm_blocks, decide, notifications_in, reminders_of, same_notifications},
    time::DateTime,
    video::conference_of,
    writing::supported_uid,
    zones,
};
use serde_json::{Value, json};

struct Case {
    input: Value,
    /// `None`: the TypeScript library refused it (how it words that is its own business, except where repairs go by it).
    out: Option<Value>,
}

fn recorded(name: &str) -> Vec<Case> {
    let folder = std::env::var("RECORDED").unwrap_or_else(|_| format!("{}/tests/recorded", env!("CARGO_MANIFEST_DIR")));
    let text = std::fs::read_to_string(format!("{folder}/{name}.json")).expect("recorded cases");
    let cases: Vec<Value> = serde_json::from_str(&text).expect("JSON");
    cases.into_iter().map(|mut case| Case { input: case["in"].take(), out: case.get_mut("out").map(Value::take) }).collect()
}

/// Runs every case and shows the first few that differ.
fn compare(name: &str, run: impl Fn(&Value) -> Option<Value>) {
    compare_but(name, run, |_, _| {});
}

/// The same, where the Rust library may go on although the TypeScript library gives up: a rule that names the same day
/// twice, an alarm of an event whose time zone nobody knows.
fn compare_answers(name: &str, run: impl Fn(&Value) -> Option<Value>) {
    let refused: std::collections::HashSet<String> = recorded(name).into_iter().filter(|case| case.out.is_none()).map(|case| case.input.to_string()).collect();
    compare(name, |input| run(input).filter(|_| !refused.contains(&input.to_string())));
}

/// The same, with differences that do not count evened out first.
fn compare_but(name: &str, run: impl Fn(&Value) -> Option<Value>, even_out: impl Fn(&Value, &mut Value)) {
    let cases = recorded(name);
    let mut wrong = Vec::new();
    for case in &cases {
        let mut got = run(&case.input);
        if let (Some(out), Some(got)) = (&case.out, &mut got) {
            even_out(out, got);
        }
        if got != case.out {
            wrong.push(format!("in:         {}\nTypeScript: {}\nRust:       {}", case.input, show(&case.out), show(&got)));
        }
    }
    assert!(wrong.is_empty(), "{name}: {} of {} differ\n\n{}", wrong.len(), cases.len(), wrong.iter().take(5).cloned().collect::<Vec<_>>().join("\n\n"));
}

fn show(value: &Option<Value>) -> String {
    value.as_ref().map_or("refused".into(), Value::to_string)
}

#[test]
fn recorded_ical() {
    let run = |input: &Value| {
        let text = input.as_str()?;
        if text.is_empty() {
            return Some(json!({ "component": {}, "written": null })); // Proton's parse gives an empty component for no text
        }
        let component = parse(text).ok()?;
        Some(json!({ "component": component.to_json(), "written": serialize(&component) }))
    };
    // What ical.js cannot write (a value type it does not know) is written all the same.
    compare_but("ical", run, |out, got| if out["written"].is_null() { got["written"] = Value::Null });
}

#[test]
fn recorded_folding() {
    compare("folding", |input| parse_with_folding_recovery(input.as_str()?).ok().map(|component| component.to_json()));
}

#[test]
fn recorded_files() {
    compare("files", |input| {
        let (calendar, incomplete) = parse_calendar_file(input.as_str()?).ok()?;
        Some(if incomplete { json!({ "incomplete": true }) } else { calendar.to_json() })
    });
}

#[test]
fn recorded_zones() {
    compare("zones", |input| {
        let (tzid, at) = (input[0].as_str()?, DateTime::from_unix_ms(input[1].as_i64()?));
        Some(json!([zones::to_utc(at, tzid)?.to_unix_ms(), zones::from_utc(at, tzid)?.to_unix_ms()]))
    });
}

#[test]
fn recorded_zone_names() {
    compare("zone-names", |input| Some(json!(zones::supported_tzid(input.as_str()?))));
}

fn property(json: &Value) -> Property {
    let params = json["parameters"].as_object().into_iter().flatten().map(|(name, value)| (name.clone(), Param::Text(value.as_str().unwrap_or("").into())));
    Property { value: IcalValue::Text(json["value"].as_str().unwrap_or("").into()), params: params.collect() }
}

#[test]
fn recorded_emails() {
    compare("emails", |input| {
        let text = input.as_str()?;
        let guest = Property::new(IcalValue::Text(text.into()));
        Some(json!({
            "canonical": canonical_internal_email(text), "valid": is_valid_email(text), "to": email_of_mailto(text),
            "participant": participant_email(&guest.clone().with("cn", "Anna <x>").with("email", "anna@x.test")), "byName": participant_email(&guest.with("cn", "name@x.test"))
        }))
    });
}

#[test]
fn recorded_roles() {
    compare("roles", |input| {
        let organizer = input["organizer"].is_object().then(|| property(&input["organizer"]));
        let attendees: Vec<Property> = input["attendees"].as_array()?.iter().map(property).collect();
        serde_json::to_value(participation(organizer.as_ref(), &attendees, input["addresses"].as_array()?)).ok()
    });
}

#[test]
fn recorded_alarms() {
    compare("alarms", |input| {
        let all_day = input["allDay"].as_bool()?;
        serde_json::to_value(reminders_of(&input["notifications"], all_day, &input["settings"], input["title"].as_str(), input["email"].as_str()).ok()?).ok()
    });
}

#[test]
fn recorded_colours() {
    compare("colours", |input| proton_colour(input[0].as_str()?, input[1].as_str()).map(Value::from));
}

#[test]
fn recorded_conferences() {
    compare("conferences", |input| Some(conference_of(&parse(input.as_str()?).ok()?).map_or(Value::Null, |conference| serde_json::to_value(conference).unwrap_or_default())));
}

/// Encrypted events, as Proton's API gives them, down to the content hash a calendar app goes by.
#[test]
fn recorded_events() {
    let setup = recorded("events").remove(0).input;
    let keys = |name: &str| -> Vec<_> {
        let passphrase = setup["passphrase"].as_str().unwrap_or("").as_bytes();
        setup[name].as_array().into_iter().flatten().map(|key| import_key(key.as_str().unwrap_or(""), passphrase).expect("key")).collect()
    };
    let (calendar_keys, address_keys) = (keys("calendarKeys"), keys("addressKeys"));
    let reader = Reader { calendar_keys: &calendar_keys, address_keys: &address_keys, addresses: setup["addresses"].as_array().expect("addresses"), settings: &setup["settings"] };
    compare("events", |event| {
        if event["ID"].is_null() {
            return None; // the first entry: the keys
        }
        let read = reader.read(event).ok().map(|decrypted| synced("cal-1", event.clone(), decrypted.into()));
        serde_json::to_value(read).ok()
    });
}

/// An event as a calendar app sends it, as the library takes it in.
fn incoming(text: &str) -> Option<proton_calendar::ical::Component> {
    proton_calendar::events::incoming(text).ok()?.pop()
}

fn rule(event: &proton_calendar::ical::Component) -> Option<&proton_calendar::ical::Recur> {
    match &event.one("rrule")?.value {
        IcalValue::Recur(rule) => Some(rule),
        _ => None,
    }
}

#[test]
fn recorded_series() {
    compare_answers("series", |input| {
        let (text, from, to) = (input[0].as_str()?, input[1].as_i64()?, input[2].as_i64()?);
        let event = incoming(text)?;
        let short = |o: &Occurrence| json!([o.local_start, o.local_end, o.number]);
        let long = |o: &Occurrence| json!([o.local_start, o.local_end, o.number, o.start, o.end]);
        Some(json!({
            "between": occurrences_between(&event, from, to).ok()?.iter().map(long).collect::<Vec<_>>(),
            "first": first_occurrences(&event, 7).ok()?.iter().map(short).collect::<Vec<_>>(),
            "lastEnd": series_last_end(&event),
            "busy": busy_periods(text, from, to, &[]).ok()?
        }))
    });
}

#[test]
fn recorded_rules() {
    compare_answers("rules", |input| {
        let (old, new) = (incoming(input[0].as_str()?)?, incoming(input[1].as_str()?)?);
        Some(json!({ "equal": same_rule(rule(&old), rule(&new), false), "ignoringWeekStart": same_rule(rule(&old), rule(&new), true), "subset": is_rule_subset(&new, &old).ok()? }))
    });
}

#[test]
fn recorded_busy() {
    compare("busy", |input| {
        let (from, to) = (input[1].as_i64()?, input[2].as_i64()?);
        match input[0].as_str() {
            Some(text) => Some(json!(busy_periods(text, from, to, &serde_json::from_value::<Vec<String>>(input[3].clone()).ok()?).ok()?)),
            None => Some(json!(merge_busy_periods(&serde_json::from_value::<Vec<BusyPeriod>>(input[0].clone()).ok()?, from, to))),
        }
    });
}

#[test]
fn recorded_incoming() {
    compare_answers("incoming", |input| {
        let text = input["text"].as_str()?;
        let event = incoming(text)?;
        let notifications = decide(&event, &input["settings"], input["isNew"] == true, input["zone"].as_str()?);
        let mut json = event.to_json();
        json.as_object_mut()?.remove("components");
        Some(json!({ "event": json, "notifications": notifications, "blocks": alarm_blocks(text) }))
    });
    compare("same-reminders", |input| Some(json!(same_notifications(&notifications_in(&input[0])?, &notifications_in(&input[1])?))));
}

#[test]
fn recorded_email_texts() {
    compare("email-texts", |input| {
        let event = parse(input["event"].as_str()?).ok()?;
        let old = input["old"].as_str().and_then(|text| parse(text).ok());
        let method = match input["method"].as_str()? {
            "REQUEST" => Method::Request,
            "CANCEL" => Method::Cancel,
            _ => Method::Reply,
        };
        let style = Style::new(input["language"].as_str(), input["region"].as_str(), input["hours"].as_u64().map(|hours| hours as u8));
        let is_new = input["isNew"] == true;
        let about = About { old: old.as_ref(), is_new, whole_series: input["wholeSeries"] == true, answer: Some(("me@proton.test", input["answer"].as_str()?)) };
        let guests = event.many("attendee");
        Some(json!({
            "subject": subject(method, &event, is_new, &style).ok()?,
            "body": body(method, &event, &about, &style).ok()?,
            "news": old.as_ref().is_some_and(|old| has_news_for_guests(&event, old).unwrap_or(false)),
            "ics": invite_ics(method, "-//x//EN", &event, vec![], if method == Method::Reply { &guests[1..] } else { guests }).ok()?
        }))
    });
}

#[test]
fn recorded_guests() {
    compare("guests", |input| {
        let event = parse(input.as_str()?).ok()?;
        let guests = event.many("attendee");
        let canonical = emails_without_token(guests).into_iter().filter(|email| !email.starts_with("unbekannt")).map(|email| (email.clone(), canonical_email(&email))).collect();
        let made = with_tokens(guests, event.uid(), &canonical).ok()?;
        let found = find_guest("An.na@proton.test", guests).map_or(-1, |found| guests.iter().position(|guest| std::ptr::eq(guest, found)).map_or(-1, |at| at as i64));
        Some(json!({ "guests": made.iter().map(Property::to_json).collect::<Vec<_>>(), "same": same_people(&made), "sameBefore": same_people(guests), "found": found }))
    });
    compare("addresses", |input| {
        let (own, invited) = (input[0].as_str()?, input[1].as_str()?);
        Some(json!({ "guessed": canonical_email(own), "alias": with_alias_of(own, invited), "uid": supported_uid(own) }))
    });
}
