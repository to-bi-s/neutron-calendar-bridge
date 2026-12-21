//! Availability: Calendar.app asks for the busy times of a meeting's guests with a VFREEBUSY request to the scheduling
//! outbox (RFC 6638, RFC 5546), and gets one reply for each.
//!
//! Upstream: src/main/free-busy.ts.

use proton_calendar::{busy::BusyPeriod, time::DateTime};

use crate::{ics::{is_line, is_property, unfolded_lines}, series::Time};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub uid: String,
    pub organizer: String,
    /// As given (mailto:…).
    pub guests: Vec<String>,
    /// Unix ms; `None`: not readable.
    pub window: Option<(i64, i64)>,
}

/// The value of a line; a colon in a quoted parameter does not count.
fn value(line: &str) -> &str {
    let mut quoted = false;
    line.find(|c| {
        quoted ^= c == '"';
        c == ':' && !quoted
    }).map_or("", |at| line[at + 1..].trim())
}

/// 20261005T090000Z; without a zone or a time it is read as UTC.
fn moment(text: &str) -> Option<i64> {
    let digits: Vec<i64> = [(0, 4), (4, 6), (6, 8)].into_iter().map(|(from, to)| text.get(from..to)?.parse().ok()).collect::<Option<_>>()?;
    let time = text.get(8..).filter(|rest| !rest.is_empty());
    let clock = |from: usize| time.map_or(Some(0), |time| time.strip_prefix('T')?.get(from..from + 2)?.parse().ok());
    if time.is_some_and(|time| time.trim_end_matches('Z').len() != 7) {
        return None;
    }
    Some(DateTime::new(digits[0], digits[1], digits[2], clock(0)?, clock(2)?, clock(4)?).to_unix_ms())
}

/// `None`: the body holds no such request.
pub fn parse(body: &str) -> Option<Request> {
    let lines = unfolded_lines(body);
    let begin = lines.iter().position(|line| is_line(line.trim(), "BEGIN:VFREEBUSY"))?;
    let block: Vec<&String> = lines[begin + 1..].iter().take_while(|line| !is_line(line.trim(), "END:VFREEBUSY")).collect();
    let of = |name: &str| block.iter().find(|line| is_property(line, name)).map(|line| value(line).to_string()).unwrap_or_default();
    Some(Request {
        uid: of("UID"),
        organizer: of("ORGANIZER"),
        guests: block.iter().filter(|line| is_property(line, "ATTENDEE")).map(|line| value(line).to_string()).filter(|guest| !guest.is_empty()).collect(),
        window: moment(&of("DTSTART")).zip(moment(&of("DTEND"))),
    })
}

fn utc(ms: i64) -> String {
    Time { at: DateTime::from_unix_ms(ms), is_date: false, utc: true, tzid: None }.text()
}

/// The reply about one guest (METHOD:REPLY). `end`: how far it was answered.
pub fn reply(request: &Request, guest: &str, (start, end): (i64, i64), periods: &[BusyPeriod], now: i64) -> String {
    let uid = if request.uid.is_empty() { format!("freebusy-{now}@neutron-calendar-bridge") } else { request.uid.clone() };
    let mut lines = vec![
        "BEGIN:VCALENDAR".to_string(), "VERSION:2.0".into(), "PRODID:-//Neutron Calendar Bridge//EN".into(), "METHOD:REPLY".into(), "BEGIN:VFREEBUSY".into(), format!("UID:{uid}"),
        format!("DTSTAMP:{}", utc(now)), format!("DTSTART:{}", utc(start)), format!("DTEND:{}", utc(end)),
    ];
    if !request.organizer.is_empty() {
        lines.push(format!("ORGANIZER:{}", request.organizer));
    }
    lines.push(format!("ATTENDEE:{guest}"));
    lines.extend(periods.iter().map(|period| format!("FREEBUSY;FBTYPE={}:{}/{}", if period.tentative { "BUSY-TENTATIVE" } else { "BUSY" }, utc(period.start), utc(period.end))));
    lines.extend(["END:VFREEBUSY".into(), "END:VCALENDAR".into()]);
    lines.join("\r\n") + "\r\n"
}
