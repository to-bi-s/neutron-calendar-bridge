//! Reading iCalendar text (ical.js 1.5.0 `parse`, `Property`, and Proton's vcalParse.ts).

use indexmap::IndexMap;

use super::{Component, Duration, Param, Property, Recur, Slot, Value, design::{self, Multi, unescaped}};
use crate::time::{Date, DateTime, days_in_month};

/// Why a text is not iCalendar. The wording follows ical.js, because repairs go by it (recovery.rs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IcalError(pub String);

impl std::fmt::Display for IcalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for IcalError {}

type R<T> = Result<T, IcalError>;
fn fail<T>(message: impl Into<String>) -> R<T> {
    Err(IcalError(message.into()))
}

/// One property as ical.js holds it between reading the line and giving its values a type.
struct Line {
    name: String,
    params: IndexMap<String, Param>,
    kind: String,
    values: Vec<Raw>,
}

enum Raw {
    Text(String),
    Number(f64),
    Parts(Vec<Raw>),
    Recur(Box<Recur>),
}

#[derive(Default)]
struct Open {
    name: String,
    lines: Vec<Line>,
    children: Vec<Open>,
}

/// Parses a text with one component (and what is inside it).
pub fn parse(text: &str) -> R<Component> {
    finish(read(text)?)
}

/// The same, but without the parts inside that cannot be read. The flag: a whole event (or zone) is missing, not only
/// something in it, such as an alarm.
pub(super) fn parse_what_can_be_read(text: &str) -> R<(Component, bool)> {
    let mut open = read(text)?;
    let children: Vec<R<Component>> = std::mem::take(&mut open.children).into_iter().map(readable).collect();
    let incomplete = children.iter().any(Result::is_err);
    let mut component = finish(open)?;
    component.components = children.into_iter().flatten().collect();
    Ok((component, incomplete))
}

fn readable(mut open: Open) -> R<Component> {
    let children = std::mem::take(&mut open.children);
    let mut component = finish(open)?;
    component.components = children.into_iter().filter_map(|child| readable(child).ok()).collect();
    Ok(component)
}

fn read(text: &str) -> R<Open> {
    let mut open: Vec<Open> = Vec::new();
    let mut done: Vec<Open> = Vec::new();
    let mut closed_too_often = false;
    each_line(text, |line| {
        let name_end = line.find([':', ';']);
        if let Some((name, value)) = line.split_once(':').filter(|(name, _)| name_end == Some(name.len())) {
            if name.eq_ignore_ascii_case("begin") {
                if closed_too_often {
                    return fail("invalid ical body. a component begins after one end too many");
                }
                open.push(Open { name: value.to_lowercase(), ..Default::default() });
                return Ok(());
            }
            if name.eq_ignore_ascii_case("end") {
                let Some(ended) = open.pop() else {
                    closed_too_often = true;
                    return Ok(());
                };
                match open.last_mut() {
                    Some(parent) => parent.children.push(ended),
                    None => done.push(ended),
                }
                return Ok(());
            }
        }
        let parsed = content_line(line)?;
        match open.last_mut() {
            Some(component) => component.lines.push(parsed),
            None => return fail("a property outside of a component"),
        }
        Ok(())
    })?;
    if !open.is_empty() {
        return fail("invalid ical body. component began but did not end");
    }
    match done.len() {
        1 => Ok(done.remove(0)),
        0 => fail("no component"),
        _ => fail("more than one component"),
    }
}

/// Calls `each` with every unfolded line. (Values are typed when the whole text has been read, so that an
/// unreadable line is reported before an unreadable value, as ical.js does.)
fn each_line(text: &str, mut each: impl FnMut(&str) -> R<()>) -> R<()> {
    let mut line = String::new();
    let mut rest = text.trim_start_matches([' ', '\t']);
    while !rest.is_empty() {
        let (raw, next) = rest.split_once('\n').map_or((rest, ""), |(raw, next)| (raw.strip_suffix('\r').unwrap_or(raw), next));
        if let Some(folded) = raw.strip_prefix([' ', '\t']) {
            line.push_str(folded);
        } else {
            if !line.is_empty() {
                each(&line)?;
            }
            line = raw.to_string();
        }
        rest = next;
    }
    let last = line.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if last.is_empty() { Ok(()) } else { each(last) }
}

fn content_line(line: &str) -> R<Line> {
    let colon = line.find(':');
    let semicolon = line.find(';').filter(|&at| colon.is_none_or(|colon| at < colon));
    let (name, mut params, value) = if let Some(at) = semicolon {
        let (params, length, start) = parameters(&line[at..])?;
        let Some(start) = start else { return fail(format!("Invalid parameters in '{line}'")) };
        // ical.js looks for the ":" after the last parameter's value, counted in its unescaped length
        let from = (at + start + length).min(line.len());
        let Some(colon) = line.as_bytes()[from..].iter().position(|&byte| byte == b':') else {
            return fail(format!("Missing parameter value in '{line}'"));
        };
        (&line[..at], params, &line[from + colon + 1..])
    } else if let Some(colon) = colon {
        (&line[..colon], IndexMap::new(), &line[colon + 1..])
    } else {
        return fail(format!("invalid line (no token \";\" or \":\") \"{line}\""));
    };
    let name = name.to_lowercase();
    let (default, multi) = design::property(&name).unwrap_or((design::UNKNOWN, Multi::No));
    let written = params.shift_remove("value");
    let kind = if name == "rdate" && !value.is_empty() {
        if value.contains('/') { "period" } else if value.contains('T') { "date-time" } else { "date" }.to_string()
    } else {
        match written {
            Some(Param::Text(kind)) => kind.to_lowercase(),
            _ => default.to_string(),
        }
    };
    let values = match multi {
        // ical.js reads a rule with its line, unlike the other values: a wrong one is reported in the order of the lines
        _ if kind == "recur" => vec![Raw::Recur(Box::new(parse_recur(value)?))],
        Multi::Comma => split(value, ",").map(|piece| from_ical(piece, &kind)).collect(),
        Multi::Structured => {
            let mut parts: Vec<Raw> = split(value, ";").map(|piece| from_ical(piece, &kind)).collect();
            vec![if parts.len() == 1 { parts.remove(0) } else { Raw::Parts(parts) }]
        }
        Multi::No => vec![from_ical(value, &kind)],
    };
    Ok(Line { name, params, kind, values })
}

fn split<'a>(text: &'a str, by: &'a str) -> impl Iterator<Item = &'a str> {
    let mut rest = Some(text);
    std::iter::from_fn(move || {
        let text = rest?;
        match unescaped(text, by, 0) {
            Some(at) => {
                rest = Some(&text[at + by.len()..]);
                Some(&text[..at])
            }
            None => {
                rest = None;
                Some(text)
            }
        }
    })
}

/// The parameters of a line from its first ";", the length of the last value and where it starts.
#[allow(clippy::type_complexity)]
fn parameters(line: &str) -> R<(IndexMap<String, Param>, usize, Option<usize>)> {
    let mut result: IndexMap<String, Param> = IndexMap::new();
    let mut length = 0;
    let mut value_at = None;
    let mut name_from = 0;
    let mut position = Some(0);
    while let Some(equals) = position.and_then(|position| unescaped(line, "=", position + 1)) {
        let name = line.get(name_from + 1..equals).unwrap_or("").to_lowercase();
        if name.is_empty() {
            return fail(format!("Empty parameter name in '{line}'"));
        }
        let multi = design::multi_param(&name);
        let raw = if line[equals + 1..].starts_with('"') {
            let start = equals + 2;
            value_at = Some(start);
            let mut end = unescaped(line, "\"", start);
            while multi && end.is_some_and(|end| line[end + 1..].starts_with(",\"")) {
                end = end.and_then(|end| unescaped(line, "\"", end + 3));
            }
            let Some(end) = end else {
                return fail(format!("invalid line (no matching double quote) \"{line}\""));
            };
            let next = unescaped(line, ";", end);
            name_from = next.unwrap_or(name_from);
            position = next.map(|_| end);
            &line[start..end]
        } else {
            let start = equals + 1;
            value_at = Some(start);
            let next = unescaped(line, ";", start);
            let colon = unescaped(line, ":", start);
            let end = match (next, colon) {
                (Some(next), Some(colon)) if next > colon => {
                    position = None;
                    colon
                }
                (Some(next), _) => {
                    name_from = next;
                    position = Some(next);
                    next
                }
                (None, colon) => {
                    position = None;
                    colon.unwrap_or(line.len())
                }
            };
            &line[start..end]
        };
        let value = raw.replace("^^", "\0").replace("^'", "\"").replace("^n", "\n").replace('\0', "^");
        let typed = |piece: &str| if design::address_param(&name) { piece.to_string() } else { unescape(piece) };
        if multi {
            let mut list: Vec<String> = split(&value, "\",\"").map(typed).collect();
            length = if list.len() == 1 { list[0].len() } else { list.len() };
            match result.get_mut(&name) {
                // ical.js collects a repeated parameter of this kind
                Some(Param::List(known)) => known.append(&mut list),
                Some(known) => *known = Param::List(known.text().map(str::to_string).into_iter().chain(list).collect()),
                None => {
                    result.insert(name, if list.len() == 1 { Param::Text(list.remove(0)) } else { Param::List(list) });
                }
            }
        } else {
            let value = typed(&value);
            length = value.len();
            result.insert(name, Param::Text(value));
        }
    }
    Ok((result, length, value_at))
}

/// `\\`, `\;`, `\,` and `\n` back to what they stand for.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\\', Some(&next @ ('\\' | ';' | ','))) => {
                out.push(next);
                chars.next();
            }
            ('\\', Some('n' | 'N')) => {
                out.push('\n');
                chars.next();
            }
            _ => out.push(c),
        }
    }
    out
}

fn part(text: &str, from: usize, length: usize) -> &str {
    let from = from.min(text.len());
    text.get(from..(from + length).min(text.len())).unwrap_or("")
}

/// `20261005T100000Z` → `2026-10-05T10:00:00Z`, `20261005` → `2026-10-05` (pieces that are missing stay empty).
fn dashed(text: &str, with_time: bool) -> String {
    let date = format!("{}-{}-{}", part(text, 0, 4), part(text, 4, 2), part(text, 6, 2));
    if !with_time {
        return date;
    }
    format!("{date}T{}:{}:{}{}", part(text, 9, 2), part(text, 11, 2), part(text, 13, 2), if text.as_bytes().get(15) == Some(&b'Z') { "Z" } else { "" })
}

/// JavaScript's parseInt(text, 10).
fn parse_int(text: &str) -> Option<i64> {
    let text = text.trim_start();
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let end = digits.bytes().position(|byte| !byte.is_ascii_digit()).unwrap_or(digits.len());
    let number: i64 = digits[..end].parse().ok()?;
    Some(if negative { -number } else { number })
}

fn strict_int(text: &str) -> R<i64> {
    parse_int(text).map_or_else(|| fail(format!("Could not extract integer from \"{text}\"")), Ok)
}

/// JavaScript's parseFloat.
fn parse_float(text: &str) -> Option<f64> {
    let text = text.trim_start();
    let longest = (1..=text.len()).rev().filter(|&end| text.is_char_boundary(end)).find_map(|end| {
        let head = &text[..end];
        (head.bytes().all(|byte| byte.is_ascii_digit() || b"+-.eE".contains(&byte))).then(|| head.parse::<f64>().ok()).flatten()
    });
    longest.filter(|number| number.is_finite())
}

fn from_ical(text: &str, kind: &str) -> Raw {
    Raw::Text(match kind {
        "text" => unescape(text),
        "date" => dashed(text, false),
        "date-time" => dashed(text, true),
        "float" => return Raw::Number(parse_float(text).unwrap_or(0.0)),
        "integer" => return Raw::Number(parse_int(text).unwrap_or(0) as f64),
        "boolean" => (if text == "TRUE" { "true" } else { "false" }).into(),
        "utc-offset" if text.len() < 6 => format!("{}:{}", part(text, 0, 3), part(text, 3, 2)),
        "utc-offset" => format!("{}:{}:{}", part(text, 0, 3), part(text, 3, 2), part(text, 5, 2)),
        "time" if text.len() >= 6 => format!("{}:{}:{}{}", part(text, 0, 2), part(text, 2, 2), part(text, 4, 2), if text.as_bytes().get(6) == Some(&b'Z') { "Z" } else { "" }),
        "period" => {
            let (start, end) = text.split_once('/').unwrap_or((text, ""));
            return Raw::Parts(vec![Raw::Text(dashed(start, true)), Raw::Text(if is_duration(end) { end.into() } else { dashed(end, true) })]);
        }
        _ => text.into(),
    })
}

fn is_duration(text: &str) -> bool {
    text.as_bytes().first() == Some(&b'P') || text.as_bytes().get(1) == Some(&b'P')
}

fn parse_date(text: &str) -> R<Value> {
    let date = Date::new(strict_int(part(text, 0, 4))?, strict_int(part(text, 5, 2))?, strict_int(part(text, 8, 2))?);
    Ok(Value::Date(rolled_over(date.midnight()).date))
}

fn parse_date_time(text: &str, tzid: Option<&str>) -> R<Value> {
    if text.len() < 19 {
        return fail(format!("invalid date-time value: \"{text}\""));
    }
    let number = |from, length| strict_int(part(text, from, length));
    let at = DateTime::new(number(0, 4)?, number(5, 2)?, number(8, 2)?, number(11, 2)?, number(14, 2)?, number(17, 2)?);
    let utc = text.as_bytes().get(19) == Some(&b'Z') || matches!(tzid, Some("Z" | "UTC" | "GMT"));
    Ok(Value::DateTime { at: rolled_over(at), utc })
}

/// Fields out of range move on (ICAL.Time.adjust): February 30 is March 2. Unlike JavaScript's Date, month 0 and the
/// years before 100 stay themselves.
fn rolled_over(at: DateTime) -> DateTime {
    let minutes = at.minutes + at.seconds.div_euclid(60);
    let hours = at.hours + minutes.div_euclid(60);
    let months = at.date.year * 12 + at.date.month - 1;
    let (mut year, mut month) = (months.div_euclid(12), months.rem_euclid(12) + 1);
    let mut day = at.date.day + hours.div_euclid(24);
    while day > days_in_month(month, year) {
        day -= days_in_month(month, year);
        (year, month) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    }
    while day <= 0 {
        (year, month) = if month == 1 { (year - 1, 12) } else { (year, month - 1) };
        day += days_in_month(month, year);
    }
    DateTime::new(year, month, day, hours.rem_euclid(24), minutes.rem_euclid(60), at.seconds.rem_euclid(60))
}

/// `+01:00`: hours and minutes only, and between -12:00 and +14:00, as ICAL.UtcOffset keeps it.
fn offset(text: &str) -> R<String> {
    let negative = !text.starts_with('+');
    let total = strict_int(part(text, 1, 2))? * 60 + strict_int(part(text, 4, 2))?;
    let mut minutes = if negative { -total } else { total };
    while minutes < -720 {
        minutes += 1620;
    }
    while minutes > 840 {
        minutes -= 1620;
    }
    let negative = if minutes == 0 { negative } else { minutes < 0 };
    Ok(format!("{}{:02}:{:02}", if negative { '-' } else { '+' }, minutes.abs() / 60, minutes.abs() % 60))
}

/// `-PT15M` (ICAL.Duration.fromString).
pub fn parse_duration(text: &str) -> R<Duration> {
    let mut duration = Duration::default();
    let mut chunks = 0;
    let mut rest = text;
    while let Some(at) = rest.find(['P', 'D', 'W', 'H', 'M', 'T', 'S']) {
        let (number, letter) = (&rest[..at], rest.as_bytes()[at]);
        rest = &rest[at + 1..];
        let field = match letter {
            b'P' => {
                duration.negative = number == "-";
                chunks += 1;
                continue;
            }
            b'T' => continue,
            b'D' => &mut duration.days,
            b'W' => &mut duration.weeks,
            b'H' => &mut duration.hours,
            b'M' => &mut duration.minutes,
            _ => &mut duration.seconds,
        };
        let letter = letter as char;
        if number.is_empty() {
            return fail(format!("invalid duration value: Missing number before \"{letter}\""));
        }
        let Some(number) = parse_int(number) else {
            return fail(format!("invalid duration value: Invalid number \"{number}\" before \"{letter}\""));
        };
        *field = number;
        chunks += 1;
    }
    if chunks < 2 {
        return fail(format!("invalid duration value: Not enough duration components in \"{rest}\""));
    }
    Ok(duration)
}

/// The text of an RRULE (ICAL.Recur).
pub fn parse_recur(text: &str) -> R<Recur> {
    let mut rule = Recur::default();
    for piece in text.split(';') {
        let mut halves = piece.split('=');
        let name = halves.next().unwrap_or("").to_uppercase();
        let value = halves.next();
        let range = match name.as_str() {
            "BYSECOND" => Some((0, 60)),
            "BYMINUTE" => Some((0, 59)),
            "BYHOUR" => Some((0, 23)),
            "BYMONTHDAY" => Some((-31, 31)),
            "BYYEARDAY" => Some((-366, 366)),
            "BYWEEKNO" => Some((-53, 53)),
            "BYMONTH" => Some((1, 12)),
            "BYSETPOS" => Some((-366, 366)),
            "BYDAY" | "FREQ" | "COUNT" | "INTERVAL" | "UNTIL" | "WKST" => None,
            _ => continue, // kept by ical.js, but never given out
        };
        let Some(value) = value else { return fail(format!("no value for {name}")) };
        if name.starts_with("BY") {
            let values = value.split(',').map(|value| match range {
                Some((min, max)) => {
                    let number = strict_int(value.strip_prefix('+').unwrap_or(value))?;
                    // (compared as JavaScript compares a text with a number: "5x" is neither below nor above)
                    let whole: f64 = value.trim().parse().unwrap_or(f64::NAN);
                    if whole < f64::from(min) || whole > f64::from(max) {
                        return fail(format!("{name}: invalid value \"{value}\""));
                    }
                    Ok(Value::Integer(number))
                }
                None if by_day(value) => Ok(Value::Text(value.into())),
                None => fail(format!("invalid BYDAY value \"{value}\"")),
            }).collect::<R<Vec<_>>>()?;
            rule.parts.insert(name.to_lowercase(), values);
            continue;
        }
        match name.as_str() {
            "FREQ" if ["SECONDLY", "MINUTELY", "HOURLY", "DAILY", "WEEKLY", "MONTHLY", "YEARLY"].contains(&value) => rule.freq = Some(value.into()),
            "FREQ" => return fail(format!("invalid frequency \"{value}\"")),
            "COUNT" => rule.count = Some(strict_int(value)?),
            "INTERVAL" => rule.interval = Some(strict_int(value)?.max(1)),
            "UNTIL" => {
                let text = dashed(value, value.len() > 10);
                rule.until = Some(if text.len() > 10 { parse_date_time(&text, None)? } else { parse_date(&text)? });
            }
            _ if ["SU", "MO", "TU", "WE", "TH", "FR", "SA"].contains(&value) => rule.wkst = (value != "MO").then(|| value.into()),
            _ => return fail(format!("invalid WKST value \"{value}\"")),
        }
    }
    Ok(rule)
}

/// `MO`, `1MO`, `-1FR`: a day, with a week from 1 to 53 before it.
fn by_day(text: &str) -> bool {
    let Some(split) = text.len().checked_sub(2).filter(|&at| text.is_char_boundary(at)) else { return false };
    let (week, day) = text.split_at(split);
    let number = week.strip_prefix(['+', '-']).unwrap_or(week);
    ["SU", "MO", "TU", "WE", "TH", "FR", "SA"].contains(&day)
        && (number.is_empty() || (!number.starts_with('0') && number.bytes().all(|byte| byte.is_ascii_digit()) && number.parse::<u32>().is_ok_and(|number| number <= 53)))
}

/// Gives the values their types, as Proton's fromIcalProperties does.
fn finish(open: Open) -> R<Component> {
    let mut component = Component { name: open.name, components: open.children.into_iter().map(finish).collect::<R<_>>()?, ..Default::default() };
    for Line { name, mut params, kind, values } in open.lines {
        if name.is_empty() {
            continue;
        }
        if (kind == "date" || kind == "date-time") && matches!(values.first(), Some(Raw::Text(text)) if text.contains("--")) {
            return fail(if kind == "date" { "could not extract integer from" } else { "invalid date-time value" });
        }
        let tzid = params.get("tzid").and_then(Param::text).map(str::to_string);
        let mut values = values.into_iter().map(|raw| typed(raw, &kind, tzid.as_deref())).collect::<R<Vec<_>>>()?;
        let list = design::known_type(&kind) && matches!(design::property(&name), Some((_, Multi::Comma)));
        if kind != design::default_type(&name) {
            params.insert("type".into(), Param::Text(kind));
        }
        if name == "exdate" {
            let all = values.into_iter().map(|value| Property { value, params: params.clone() });
            match component.properties.entry(name).or_insert_with(|| Slot::Many(Vec::new())) {
                Slot::Many(known) => known.extend(all),
                Slot::One(_) => {}
            }
            continue;
        }
        let property = Property { value: if list { Value::List(values) } else { values.swap_remove(0) }, params };
        if design::unique(&name) {
            component.properties.insert(name, Slot::One(property));
        } else if let Slot::Many(known) = component.properties.entry(name).or_insert_with(|| Slot::Many(Vec::new())) {
            known.push(property);
        }
    }
    Ok(component)
}

fn typed(raw: Raw, kind: &str, tzid: Option<&str>) -> R<Value> {
    Ok(match (raw, kind) {
        (Raw::Text(text), "date") => parse_date(&text)?,
        (Raw::Text(text), "date-time") => parse_date_time(&text, tzid)?,
        (Raw::Text(text), "duration") => Value::Duration(parse_duration(&text)?),
        (Raw::Recur(rule), _) => Value::Recur(rule),
        (Raw::Text(text), "utc-offset") => Value::Text(offset(&text)?),
        (Raw::Text(text), _) => Value::Text(text),
        (Raw::Number(number), "integer") => Value::Integer(number as i64),
        (Raw::Number(number), _) => Value::Text(super::write::number(number)),
        (Raw::Parts(parts), "period") => {
            let mut parts = parts.into_iter().filter_map(|part| if let Raw::Text(text) = part { Some(text) } else { None });
            let (start, end) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
            let start = Box::new(parse_date_time(&start, tzid)?);
            if is_duration(&end) {
                Value::Period { start, end: None, duration: Some(parse_duration(&end)?) }
            } else {
                Value::Period { start, end: Some(Box::new(parse_date_time(&end, tzid)?)), duration: None }
            }
        }
        (Raw::Parts(parts), _) => Value::List(parts.into_iter().map(|part| match part {
            Raw::Number(number) => Value::Float(number),
            Raw::Text(text) => Value::Text(text),
            Raw::Parts(_) | Raw::Recur(_) => Value::List(Vec::new()),
        }).collect()),
    })
}
