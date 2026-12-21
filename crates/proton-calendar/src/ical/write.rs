//! Writing iCalendar text (Proton's vcal.ts `serialize` on ical.js 1.5.0 `stringify`): CRLF between the lines, folded
//! at 75 bytes, no line break at the end.

use super::{Component, Duration, Param, Property, Recur, Slot, Value, design::{self, Multi, unescaped}};
use crate::time::{Date, DateTime};

pub fn serialize(component: &Component) -> String {
    let name = component.name.to_uppercase();
    let mut out = format!("BEGIN:{name}\r\n");
    for (name, slot) in &component.properties {
        for property in match slot { Slot::One(property) => std::slice::from_ref(property), Slot::Many(list) => list } {
            fold(&line(name, property), &mut out);
            out.push_str("\r\n");
        }
    }
    for child in &component.components {
        out.push_str(&serialize(child));
        out.push_str("\r\n");
    }
    out.push_str("END:");
    out.push_str(&name);
    out
}

/// At most 75 bytes a line, never inside a character; the space that marks a continuation is not counted.
fn fold(line: &str, out: &mut String) {
    let mut length = 0;
    for c in line.chars() {
        if length + c.len_utf8() > 75 {
            out.push_str("\r\n ");
            length = 0;
        }
        out.push(c);
        length += c.len_utf8();
    }
}

fn line(name: &str, property: &Property) -> String {
    let (default, multi) = design::property(name).unwrap_or((design::UNKNOWN, Multi::No));
    let mut kind = property.param("type").unwrap_or(default);
    // A date makes the property one of dates, and the other way round, whatever its usual type.
    match if let Value::List(list) = &property.value { list.first() } else { Some(&property.value) } {
        Some(Value::Date(_)) => kind = "date",
        Some(Value::DateTime { .. }) => kind = "date-time",
        Some(Value::Duration(_)) => kind = "duration",
        Some(Value::Period { .. }) => kind = "period",
        _ => {}
    }
    let mut out = name.to_uppercase();
    for (name, value) in property.params.iter().filter(|(name, _)| *name != "type") {
        let value = match value {
            Param::List(list) => list.iter().map(|value| caret(value)).collect::<Vec<_>>().join("\",\""),
            Param::Text(text) => caret(text),
        };
        let quoted = [",", ":", ";"].iter().any(|mark| unescaped(&value, mark, 0).is_some());
        out.push_str(&if quoted { format!(";{}=\"{value}\"", name.to_uppercase()) } else { format!(";{}={value}", name.to_uppercase()) });
    }
    if kind != default {
        out.push_str(&format!(";VALUE={}", kind.to_uppercase()));
    }
    out.push(':');
    out.push_str(&match (&property.value, multi) {
        (Value::List(list), Multi::Comma | Multi::No) => list.iter().map(|value| written(value, kind)).collect::<Vec<_>>().join(","),
        (Value::List(list), Multi::Structured) => list.iter().map(|value| written(value, kind)).collect::<Vec<_>>().join(";"),
        (value, _) => written(value, kind),
    });
    out
}

/// RFC 6868: what a parameter cannot hold as it is.
fn caret(text: &str) -> String {
    text.replace('^', "^^").replace('\n', "^n").replace('"', "^'")
}

pub(super) fn number(number: f64) -> String {
    format!("{number}")
}

fn written(value: &Value, kind: &str) -> String {
    match value {
        Value::Text(text) if kind == "text" => text.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace('\n', "\\n"),
        Value::Text(text) if kind == "boolean" => (if text.is_empty() { "FALSE" } else { "TRUE" }).into(),
        Value::Text(text) if kind == "utc-offset" || kind == "time" && text.len() >= 8 => text.replace(':', ""),
        Value::Text(text) => text.clone(),
        Value::Integer(number) => number.to_string(),
        Value::Float(float) => number(*float),
        Value::Date(date) => date_text(*date),
        Value::DateTime { at, utc } => date_time_text(*at, *utc),
        Value::Duration(duration) => duration.to_string(),
        Value::Period { start, end, duration } => {
            let end = end.as_ref().map(|end| written(end, "date-time")).or_else(|| duration.map(|duration| duration.to_string()));
            format!("{}/{}", written(start, "date-time"), end.unwrap_or_default())
        }
        Value::Recur(rule) => rule.to_string(),
        Value::List(list) => list.iter().map(|value| written(value, kind)).collect::<Vec<_>>().join(","),
    }
}

fn date_text(Date { year, month, day }: Date) -> String {
    format!("{year}{month:02}{day:02}")
}

fn date_time_text(at: DateTime, utc: bool) -> String {
    format!("{}T{:02}{:02}{:02}{}", date_text(at.date), at.hours, at.minutes, at.seconds, if utc { "Z" } else { "" })
}

impl std::fmt::Display for Duration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.total_seconds() == 0 {
            return f.write_str("PT0S");
        }
        f.write_str(if self.negative { "-P" } else { "P" })?;
        for (number, letter) in [(self.weeks, 'W'), (self.days, 'D')] {
            if number != 0 {
                write!(f, "{number}{letter}")?;
            }
        }
        if self.hours != 0 || self.minutes != 0 || self.seconds != 0 {
            f.write_str("T")?;
            for (number, letter) in [(self.hours, 'H'), (self.minutes, 'M'), (self.seconds, 'S')] {
                if number != 0 {
                    write!(f, "{number}{letter}")?;
                }
            }
        }
        Ok(())
    }
}

impl std::fmt::Display for Recur {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FREQ={}", self.freq.as_deref().unwrap_or("null"))?;
        if let Some(count) = self.count.filter(|&count| count != 0) {
            write!(f, ";COUNT={count}")?;
        }
        if let Some(interval) = self.interval.filter(|&interval| interval > 1) {
            write!(f, ";INTERVAL={interval}")?;
        }
        for (name, values) in &self.parts {
            write!(f, ";{}={}", name.to_uppercase(), values.iter().map(|value| written(value, "")).collect::<Vec<_>>().join(","))?;
        }
        match &self.until {
            Some(Value::Date(date)) => write!(f, ";UNTIL={}", date_text(*date))?,
            Some(Value::DateTime { at, utc }) => write!(f, ";UNTIL={}", date_time_text(*at, *utc))?,
            _ => {}
        }
        match &self.wkst {
            Some(day) => write!(f, ";WKST={day}"),
            None => Ok(()),
        }
    }
}
