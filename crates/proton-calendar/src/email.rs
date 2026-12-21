//! What the emails about a meeting say: the calendar file that goes with them, the subject and the text, in Proton's
//! words; and which differences between two versions of a meeting its guests are told about.
//!
//! Upstream: @proton/shared/lib/calendar/mailIntegration/invite.ts, mail/messages.ts `formatSubject` (WebClients
//! 01c27d31ba).

use serde::Serialize;

use crate::{
    html::comparable,
    ical::{Component, Property, Value, serialize},
    language::Style,
    people::{canonical_internal_email, participant_email},
    recurrence::{end_instant, instant, rule_of, same_rule},
    time::{DAY, DateTime},
    writing::without_redundant_end,
    zones,
};

type R<T> = Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "suites", derive(serde::Deserialize))]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    /// An invitation, or an update of one.
    Request,
    /// A cancellation.
    Cancel,
    /// Your answer.
    Reply,
}

impl Method {
    pub fn name(self) -> &'static str {
        match self {
            Method::Request => "REQUEST",
            Method::Cancel => "CANCEL",
            Method::Reply => "REPLY",
        }
    }
}

/// The calendar file of an email. `event` is complete (with its DTSTAMP); `to`: for a cancellation who it is for, for an
/// answer yourself, with the answer.
pub fn invite_ics(method: Method, app: &str, event: &Component, zones: Vec<Component>, to: &[Property]) -> R<String> {
    const SHORT: [&str; 11] = ["uid", "dtstart", "comment", "dtend", "sequence", "recurrence-id", "organizer", "rrule", "location", "summary", "dtstamp"];
    let event = if method == Method::Request {
        let mut event = event.without(&["x-pm-proton-reply", "color", "encryptedTitle"]);
        event.components.clear();
        if event.one("summary").is_none() {
            event.set_text("summary", "");
        }
        without_redundant_end(&event)?
    } else {
        // As short as it may be; rule, title and place only so that other providers show it nicely.
        let mut short = event.pick(&[&SHORT[..], if method == Method::Cancel { &["x-pm-shared-event-id"] } else { &["x-pm-proton-reply", "exdate"] }].concat());
        short.set_many("attendee", to.iter().map(|guest| {
            let person = Property::new(guest.value.clone());
            match guest.param("partstat") {
                Some(partstat) if method == Method::Reply => person.with("partstat", partstat),
                _ => person,
            }
        }).collect());
        let mut short = without_redundant_end(&short)?;
        if method == Method::Reply && short.one("recurrence-id").is_some() {
            short.remove(&["rrule"]);
        }
        short
    };
    let mut calendar = Component::new("vcalendar");
    calendar.set_text("prodid", app).set_text("version", "2.0").set_text("method", method.name()).set_text("calscale", "GREGORIAN");
    calendar.components = zones;
    calendar.components.push(event);
    Ok(serialize(&calendar))
}

/// The zones a calendar file has to explain, each once.
pub fn zones_of(event: &Component) -> Vec<String> {
    let mut zones: Vec<String> = Vec::new();
    for name in ["dtstart", "dtend", "recurrence-id", "exdate"] {
        for zone in event.many(name).iter().filter_map(Property::zone) {
            if !zone.eq_ignore_ascii_case("utc") && !zones.iter().any(|known| known == zone) {
                zones.push(zone.into());
            }
        }
    }
    zones
}

struct When {
    start: String,
    end: Option<String>,
    all_day: bool,
    one_day: bool,
}

/// `GMT+2`, `GMT-3:30`
fn offset(property: &Property) -> R<String> {
    let at = instant(property)?;
    let wall = zones::from_utc(DateTime::from_unix_ms(at), property.zone().unwrap_or("UTC")).ok_or("Unknown timezone")?.to_unix_ms();
    let minutes = (wall - at) / 60_000;
    let (hours, rest) = (minutes.abs() / 60, minutes.abs() % 60);
    Ok(format!("GMT{}{hours}{}", if minutes < 0 { '-' } else { '+' }, if rest > 0 { format!(":{rest:02}") } else { String::new() }))
}

fn when(event: &Component, style: &Style) -> R<When> {
    let start = event.one("dtstart").ok_or("the event has no start")?;
    let end = event.one("dtend");
    let wall = |property: &Property| match property.value {
        Value::Date(date) => date.midnight(),
        Value::DateTime { at, .. } => at,
        _ => DateTime::from_unix_ms(0),
    };
    if start.is_all_day() {
        let last = end.map(|end| wall(end).to_unix_ms() - DAY);
        let first = wall(start).to_unix_ms();
        return Ok(When {
            start: style.date(wall(start)),
            end: last.map(|last| style.date(DateTime::from_unix_ms(last))),
            all_day: true,
            // (an end on the day of the start is not allowed, but seen)
            one_day: last.is_none_or(|last| last == first || last + DAY == first),
        });
    }
    let say = |property: &Property| Ok::<_, String>(format!("{} ({})", style.date_time(wall(property)), offset(property)?));
    Ok(When { start: say(start)?, end: end.map(say).transpose()?, all_day: false, one_day: false })
}

/// `is_new`: the recipients are invited now, not told of a change.
pub fn subject(method: Method, event: &Component, is_new: bool, style: &Style) -> R<String> {
    const CONTEXT: &str = "Email subject";
    let when = when(&without_redundant_end(event)?, style)?;
    let say = |one_day: &str, other: &str| style.say(CONTEXT, if when.one_day { one_day } else { other }, &[("formattedStart", &when.start)]);
    let invitation = || say("Invitation for an event on ${ formattedStart }", "Invitation for an event starting on ${ formattedStart }");
    Ok(match method {
        Method::Request if is_new && event.one("recurrence-id").is_none() => invitation(),
        Method::Request => say("Update for an event on ${ formattedStart }", "Update for an event starting on ${ formattedStart }"),
        Method::Cancel => say("Cancellation of an event on ${ formattedStart }", "Cancellation of an event starting on ${ formattedStart }"),
        Method::Reply => {
            let (prefix, subject) = (style.say("Message", "Re:", &[]), invitation());
            if subject.to_lowercase().starts_with(&prefix.to_lowercase()) { subject } else { format!("{prefix} {subject}") }
        }
    })
}

const BODY: &str = "Email body for invitation";

/// What an email's text is about, besides the event.
#[derive(Default)]
pub struct About<'a> {
    /// The version the recipients know.
    pub old: Option<&'a Component>,
    pub is_new: bool,
    /// A change of every event of a series.
    pub whole_series: bool,
    /// An answer, and whose.
    pub answer: Option<(&'a str, &'a str)>,
}

pub fn body(method: Method, event: &Component, about: &About, style: &Style) -> R<String> {
    let say = |text: &str| style.say(BODY, text, &[]);
    let comment = |event: &Component| event.many("comment").first().and_then(Property::text).filter(|text| !text.is_empty()).map(str::to_string);
    let field = |label: &str, text: Option<&str>| text.filter(|text| !text.is_empty()).map_or(String::new(), |text| format!("{}\n{text}", say(label)));

    let without_end = without_redundant_end(event)?;
    let title = without_end.trimmed("summary").map_or_else(|| style.say("Event title", "(no title)", &[]), str::to_string);
    let time = {
        let when = when(&without_end, style)?;
        let dated = |text: &str, end: &str| style.say("Email body for invitation (date part)", text, &[("formattedStart", &when.start), ("formattedEnd", end)]);
        match &when.end {
            _ if when.all_day && when.one_day => dated("TIME:\n${ formattedStart } (all day)", ""),
            None if when.all_day => dated("TIME:\n${ formattedStart } (all day)", ""),
            Some(end) => dated("TIME:\n${ formattedStart } - ${ formattedEnd }", end),
            None => dated("TIME:\n${ formattedStart }", ""),
        }
    };
    let place = field("LOCATION:", without_end.text("location"));
    let notes = field("DESCRIPTION:", without_end.text("description"));
    let new_comment = comment(&without_end);
    let note = field("NOTE:", new_comment.as_deref());

    // What changed, one field after the other.
    let mut changes: Vec<String> = Vec::new();
    let mut comment_changed = new_comment.is_some();
    if let Some(old) = about.old {
        let old = without_redundant_end(old)?;
        let old_comment = comment(&old);
        comment_changed = new_comment != old_comment;
        let mut change = |changed: bool, text: String, label: &str| {
            if changed {
                changes.push(if text.is_empty() { format!("{}\n{}", say(label), style.say("Email body for invitation (event details part)", "Removed", &[])) } else { text });
            }
        };
        change(without_end.trimmed("summary") != old.trimmed("summary"), format!("{}\n{title}", say("TITLE:")), "TITLE:");
        change(has_new_times(&without_end, &old)?, time.clone(), "TIME:");
        change(without_end.trimmed("location") != old.trimmed("location"), place.clone(), "LOCATION:");
        change(without_end.trimmed("description") != old.trimmed("description"), notes.clone(), "DESCRIPTION:");
        change(new_comment.as_deref().map(str::trim) != old_comment.as_deref().map(str::trim), note.clone(), "NOTE:");
    }
    let changes = changes.join("\n\n");
    // (a new note is among the changes already)
    let note_below = if changes.is_empty() || !comment_changed { note.as_str() } else { "" };
    let below = if note_below.is_empty() { String::new() } else { format!("\n\n{note_below}") };
    let whats_changed = say("Here's what changed:");
    let occurrence = event.one("recurrence-id").is_some();

    Ok(match method {
        Method::Request if about.is_new && !occurrence && !about.whole_series => {
            let details: Vec<&str> = [&time, &place, &notes, &note].into_iter().map(String::as_str).filter(|text| !text.is_empty()).collect();
            format!("{} {title}.\n\n{}", say("You are invited to"), details.join("\n\n"))
        }
        Method::Request => {
            let intro = say(if occurrence { "This event occurrence was updated." } else if about.whole_series { "All events in this series were updated." } else { "This event was updated." });
            if changes.trim().is_empty() && !(comment_changed && !note_below.is_empty()) { format!("{intro}{below}") } else { format!("{intro}\n\n{whats_changed}\n\n{changes}{below}") }
        }
        Method::Cancel => {
            let intro = if occurrence { say("This event occurrence was canceled.") } else { style.say(BODY, "${ eventTitle } was canceled.", &[("eventTitle", &title)]) };
            if !changes.trim().is_empty() {
                format!("{intro}\n\n{whats_changed}\n\n{changes}{below}")
            } else if !note_below.is_empty() {
                format!("{intro}\n\n{whats_changed}\n{note_below}")
            } else {
                intro
            }
        }
        Method::Reply => {
            let (email, answer) = about.answer.ok_or("an answer needs its answer")?;
            let text = match answer {
                "ACCEPTED" => "${ emailAddress } accepted your invitation to ${ eventTitle }",
                "TENTATIVE" => "${ emailAddress } tentatively accepted your invitation to ${ eventTitle }",
                "DECLINED" => "${ emailAddress } declined your invitation to ${ eventTitle }",
                _ => return Err("an answer needs its answer".into()),
            };
            let intro = style.say("Email body for response to invitation", text, &[("emailAddress", email), ("eventTitle", &title)]);
            if changes.trim().is_empty() { format!("{intro}{below}") } else { format!("{intro}\n\n{whats_changed}\n\n{changes}{below}") }
        }
    })
}

/// The start or the end is another moment.
pub fn has_new_times(new: &Component, old: &Component) -> R<bool> {
    let start = |event: &Component| instant(event.one("dtstart").ok_or("no start")?);
    Ok(start(new)? != start(old)? || end_instant(new)? != end_instant(old)?)
}

/// Guests are told about a new time, rule, title, place, note or meeting room, not about the rest.
pub fn has_news_for_guests(new: &Component, old: &Component) -> R<bool> {
    let differs = |name: &str| comparable(new.trimmed(name).unwrap_or("")) != comparable(old.trimmed(name).unwrap_or(""));
    Ok(has_new_times(new, old)? || ["summary", "description", "location", "x-pm-conference-id", "x-pm-conference-url"].into_iter().any(differs) || !same_rule(rule_of(new), rule_of(old), false))
}

/// The guest an address stands for, matched as loosely as Proton Mail does when you look at the email.
pub fn find_guest<'a>(email: &str, guests: &'a [Property]) -> Option<&'a Property> {
    let wanted = canonical_internal_email(email);
    guests.iter().find(|guest| canonical_internal_email(&participant_email(guest)) == wanted)
}
