//! Texts that other programs did not write quite right, repaired the way Proton's apps do: events saved with bad folding,
//! and the calendar files of emails.
//!
//! Upstream: @proton/shared/lib/calendar/vcalRecovery.ts, icsSurgery/ics.ts, vcal.ts
//! `parseVcalendarWithRecoveryAndMaybeErrors` (WebClients 01c27d31ba).

use std::sync::LazyLock;

use regex::Regex;

use super::{Component, IcalError, design, parse, parse::parse_what_can_be_read};

type Repair = fn(&str) -> String;

/// A calendar file from an email, repaired where that helps. The flag: it has parts that cannot be read even so.
pub fn parse_calendar_file(text: &str) -> Result<(Component, bool), IcalError> {
    let mut repaired = text.to_string();
    let mut tried = [false; 5];
    loop {
        let error = match parse(&repaired) {
            Ok(calendar) => return Ok((calendar, false)),
            Err(error) => error.0.to_lowercase(),
        };
        let about = |text: &str| error.contains(text);
        let repairs: [(bool, Repair); 5] = [
            (about("missing parameter value") || about("invalid line (no token \";\" or \":\")"), reformat_line_breaks),
            (about("invalid ical body"), with_enclosing),
            (about("invalid date-time value") || about("could not extract integer from"), reformat_date_times),
            (about("missing parameter value in 'organizer"), |text| unfolded_lines(text).into_iter().filter(|line| !line.starts_with("ORGANIZER")).collect::<Vec<_>>().join("\r\n")),
            (has_bad_trigger(&repaired), without_bad_trigger),
        ];
        // The first that could help and has not been tried.
        let Some(index) = (0..repairs.len()).find(|&index| repairs[index].0 && !tried[index]) else { return parse_what_can_be_read(text) };
        tried[index] = true;
        repaired = repairs[index].1(&repaired);
    }
}

fn unfolded_lines(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in text.replace("\r\n", "\n").split('\n') {
        match (line.strip_prefix(' '), lines.last_mut()) {
            (Some(more), Some(last)) => last.push_str(more),
            _ => lines.push(line.into()),
        }
    }
    lines
}

fn with_enclosing(text: &str) -> String {
    let start = if text.starts_with("BEGIN:VCALENDAR") { "" } else { "BEGIN:VCALENDAR\r\n" };
    let end = if text.ends_with("END:VCALENDAR") { "" } else { "\r\nEND:VCALENDAR" };
    format!("{start}{text}{end}")
}

/// Times as ISO texts, incomplete ones, dates without VALUE=DATE, several Zs at the end.
fn reformat_date_times(text: &str) -> String {
    static ISO_DATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d{4})-(\d\d)-(\d\d)").expect("pattern"));
    static ISO_TIME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d{8})[Tt](\d\d):(\d\d):(\d\d).*?([Zz]*)$").expect("pattern"));
    unfolded_lines(text).into_iter().map(|line| {
        if !["dtstart", "dtend", "dtstamp", "last-modified", "created", "recurrence-id"].contains(&naive_field(&line).trim().to_lowercase().as_str()) {
            return line;
        }
        let line = ISO_DATE.replacen(&line, 1, "$1$2$3");
        let line = ISO_TIME.replace(&line, "${1}T$2$3$4$5");
        let mut parts: Vec<String> = line.split(':').map(|part| part.trim().to_string()).collect();
        if parts.len() == 2 && parts[1].len() == 8 && parts[1].bytes().all(|byte| byte.is_ascii_digit()) {
            let kind = if parts[0].contains(";VALUE=DATE") { "" } else { ";VALUE=DATE" };
            return format!("{}{kind}:{}", parts[0], parts[1]);
        }
        if let Some(last) = parts.last_mut() {
            let value = last.trim_end_matches(['Z', 'z']);
            let utc = if value.len() < last.len() { "Z" } else { "" };
            let (date, time) = value.split_once(['T', 't']).unwrap_or((value, ""));
            if date.chars().count() == 8 {
                let time: String = time.chars().take(6).collect();
                *last = format!("{date}T{time:0<6}{utc}");
            }
        }
        parts.join(":")
    }).collect::<Vec<_>>().join("\r\n")
}

fn trigger(text: &str) -> Option<String> {
    Some(unfolded_lines(text).into_iter().find(|line| line.contains("TRIGGER"))?.split(':').nth(1).unwrap_or("").trim().to_string()).filter(|value| !value.is_empty())
}

fn has_bad_trigger(text: &str) -> bool {
    static DURATION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^-?P(?:\d+D(?:T(?:\d+H)?(?:\d+M)?(?:\d+S)?)?|T(?:\d+H(?:\d+M)?(?:\d+S)?|\d+M(?:\d+S)?|\d+S))$").expect("pattern"));
    trigger(text).is_some_and(|value| !DURATION.is_match(&value))
}

fn without_bad_trigger(text: &str) -> String {
    let mut lines = unfolded_lines(text);
    if let Some(line) = lines.iter_mut().find(|line| line.contains("TRIGGER")) {
        *line = format!("{}:PT0S", line.split(':').next().unwrap_or(""));
    }
    lines.join("\r\n")
}

pub fn parse_with_folding_recovery(text: &str) -> Result<Component, IcalError> {
    parse(text).or_else(|error| {
        let message = error.0.to_lowercase();
        if message.contains("missing parameter value") || message.contains("invalid line (no token \";\" or \":\")") {
            parse(&reformat_line_breaks(text))
        } else {
            Err(error)
        }
    })
}

/// The name a line seems to start with: what is before its first ";", else before its first ":".
fn naive_field(line: &str) -> &str {
    line.split_once(';').or_else(|| line.split_once(':')).map_or("", |(field, _)| field)
}

fn reformat_line_breaks(text: &str) -> String {
    let separator = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = String::with_capacity(text.len() + 16);
    for line in text.split(separator).flat_map(|line| line.split('\n')) {
        let field = naive_field(line).to_lowercase();
        if design::field(&field) || field.starts_with("x-") || field == "begin" || field == "end" {
            if !out.is_empty() {
                out.push_str(separator);
            }
        } else {
            out.push_str(separator);
            out.push(' ');
        }
        out.push_str(line);
    }
    out
}
