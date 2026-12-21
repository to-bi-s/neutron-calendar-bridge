//! iCalendar as Proton's code holds it: a component with its properties in order, each with a typed value and its
//! parameters. What Proton keeps once per component is one property, everything else a list.
//!
//! Upstream: @proton/shared/lib/calendar/vcal*.ts (WebClients 01c27d31ba) on top of ical.js 1.5.0, whose reading and
//! writing this reproduces to the byte (tests/recorded/ical.json).

mod design;
mod parse;
mod recovery;
mod write;

use indexmap::IndexMap;
use serde_json::{Map, Value as Json, json};

pub use parse::{IcalError, parse, parse_duration, parse_recur};
pub use recovery::{parse_calendar_file, parse_with_folding_recovery};
pub use write::serialize;

use crate::{time::{Date, DateTime}, zones};

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    Integer(i64),
    Float(f64),
    Date(Date),
    DateTime { at: DateTime, utc: bool },
    Duration(Duration),
    Period { start: Box<Value>, end: Option<Box<Value>>, duration: Option<Duration> },
    Recur(Box<Recur>),
    List(Vec<Value>),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Duration {
    pub weeks: i64,
    pub days: i64,
    pub hours: i64,
    pub minutes: i64,
    pub seconds: i64,
    pub negative: bool,
}

impl Duration {
    pub fn total_seconds(self) -> i64 {
        let total = self.seconds + 60 * self.minutes + 3600 * self.hours + 86_400 * self.days + 7 * 86_400 * self.weeks;
        if self.negative { -total } else { total }
    }
}

/// A recurrence rule: its options, and the BY… parts in the order they were written (names in lower case).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Recur {
    pub freq: Option<String>,
    pub count: Option<i64>,
    pub interval: Option<i64>,
    pub parts: IndexMap<String, Vec<Value>>,
    pub until: Option<Value>,
    /// Two letters; absent for Monday, the default.
    pub wkst: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Param {
    Text(String),
    List(Vec<String>),
}

impl Param {
    pub fn text(&self) -> Option<&str> {
        match self {
            Param::Text(text) => Some(text),
            Param::List(_) => None,
        }
    }
}

/// A value with its parameters. The value's type is the parameter `type` when it is not the property's usual one.
#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub value: Value,
    pub params: IndexMap<String, Param>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Slot {
    One(Property),
    Many(Vec<Property>),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Component {
    /// Lower case: `vevent`.
    pub name: String,
    pub components: Vec<Component>,
    pub properties: IndexMap<String, Slot>,
}

impl Property {
    pub fn new(value: Value) -> Self {
        Property { value, params: IndexMap::new() }
    }

    pub fn with(mut self, name: &str, value: impl Into<String>) -> Self {
        self.params.insert(name.into(), Param::Text(value.into()));
        self
    }

    pub fn param(&self, name: &str) -> Option<&str> {
        self.params.get(name).and_then(Param::text)
    }

    pub fn text(&self) -> Option<&str> {
        match &self.value {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn is_all_day(&self) -> bool {
        self.param("type") == Some("date")
    }

    /// A moment in UTC.
    pub fn utc(ms: i64) -> Self {
        Property::new(Value::DateTime { at: DateTime::from_unix_ms(ms), utc: true })
    }

    /// A day, or a wall-clock time (both given as if in UTC) in a zone; a zone named like UTC makes a time in UTC.
    pub fn at(wall: i64, all_day: bool, zone: Option<&str>) -> Self {
        let at = DateTime::from_unix_ms(wall);
        if all_day {
            return Property::new(Value::Date(at.date)).with("type", "date");
        }
        let utc = zone.is_some_and(|zone| zone.to_lowercase().contains("utc"));
        let time = Property::new(Value::DateTime { at, utc });
        match zone.filter(|zone| !utc && !zone.is_empty()) {
            Some(zone) => time.with("tzid", zone),
            None => time,
        }
    }

    /// The zone of a time: "UTC", a TZID, or none (a date, a floating time).
    pub fn zone(&self) -> Option<&str> {
        match self.value {
            _ if self.is_all_day() => None,
            Value::DateTime { utc: true, .. } => Some("UTC"),
            _ => self.param("tzid").filter(|tzid| !tzid.is_empty()),
        }
    }

    /// The instant of a date or time (unix ms): an all-day date and a time without a zone are read as UTC, as in
    /// Proton's `propertyToUTCDate`. `None` for another value or an unknown zone.
    pub fn instant(&self) -> Option<i64> {
        match &self.value {
            Value::Date(date) => Some(date.midnight().to_unix_ms()),
            Value::DateTime { at, utc } => match self.param("tzid") {
                Some(tzid) if !utc && !tzid.is_empty() && !self.is_all_day() => Some(zones::to_utc(*at, tzid)?.to_unix_ms()),
                _ => Some(at.to_unix_ms()),
            },
            _ => None,
        }
    }

    pub fn to_json(&self) -> Json {
        let mut out = Map::new();
        out.insert("value".into(), self.value.to_json());
        if !self.params.is_empty() {
            out.insert("parameters".into(), self.params.iter().map(|(name, value)| (name.clone(), match value {
                Param::Text(text) => json!(text),
                Param::List(list) => json!(list),
            })).collect::<Map<_, _>>().into());
        }
        Json::Object(out)
    }
}

impl Component {
    pub fn new(name: &str) -> Self {
        Component { name: name.into(), ..Default::default() }
    }

    pub fn set(&mut self, name: &str, property: Property) -> &mut Self {
        self.properties.insert(name.into(), Slot::One(property));
        self
    }

    pub fn one(&self, name: &str) -> Option<&Property> {
        match self.properties.get(name)? {
            Slot::One(property) => Some(property),
            Slot::Many(list) => list.first(),
        }
    }

    pub fn many(&self, name: &str) -> &[Property] {
        match self.properties.get(name) {
            Some(Slot::One(property)) => std::slice::from_ref(property),
            Some(Slot::Many(list)) => list,
            None => &[],
        }
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        self.one(name)?.text()
    }

    pub fn remove(&mut self, names: &[&str]) -> &mut Self {
        for name in names {
            self.properties.shift_remove(*name);
        }
        self
    }

    /// A copy without some properties.
    pub fn without(&self, names: &[&str]) -> Self {
        let mut copy = self.clone();
        copy.remove(names);
        copy
    }

    pub fn set_text(&mut self, name: &str, text: impl Into<String>) -> &mut Self {
        self.set(name, Property::new(Value::Text(text.into())))
    }

    pub fn set_many(&mut self, name: &str, list: Vec<Property>) -> &mut Self {
        if list.is_empty() {
            self.remove(&[name]);
        } else {
            self.properties.insert(name.into(), Slot::Many(list));
        }
        self
    }

    /// A copy with only these properties, in this order; nothing inside it.
    pub fn pick(&self, names: &[&str]) -> Self {
        let properties = names.iter().filter_map(|name| self.properties.get_key_value(*name)).map(|(name, slot)| (name.clone(), slot.clone())).collect();
        Component { name: self.name.clone(), components: Vec::new(), properties }
    }

    pub fn uid(&self) -> &str {
        self.text("uid").unwrap_or("")
    }

    pub fn sequence(&self) -> Option<i64> {
        match self.one("sequence")?.value {
            Value::Integer(number) => Some(number),
            _ => None,
        }
    }

    pub fn set_sequence(&mut self, number: i64) -> &mut Self {
        self.set("sequence", Property::new(Value::Integer(number)))
    }

    /// A text without spaces around it; `None` when nothing is left.
    pub fn trimmed(&self, name: &str) -> Option<&str> {
        self.text(name).map(str::trim).filter(|text| !text.is_empty())
    }

    pub fn is_event(&self) -> bool {
        self.name == "vevent"
    }

    /// The shape Proton's code gives a component (`VcalVeventComponent` and the like), for comparisons and for callers
    /// that speak JSON.
    pub fn to_json(&self) -> Json {
        let mut out = Map::new();
        out.insert("component".into(), json!(self.name));
        if !self.components.is_empty() {
            out.insert("components".into(), self.components.iter().map(Component::to_json).collect::<Vec<_>>().into());
        }
        for (name, slot) in &self.properties {
            out.insert(name.clone(), slot.to_json());
        }
        Json::Object(out)
    }
}

/// The other way round, for callers that speak JSON. `None`: not such a shape.
impl Component {
    pub fn from_json(json: &Json) -> Option<Self> {
        let mut component = Component::new(json["component"].as_str().unwrap_or("vevent"));
        for (name, slot) in json.as_object()? {
            match name.as_str() {
                "component" => {}
                "components" => component.components = slot.as_array()?.iter().map(Component::from_json).collect::<Option<_>>()?,
                _ => {
                    let slot = match slot {
                        Json::Array(list) => Slot::Many(list.iter().map(Property::from_json).collect::<Option<_>>()?),
                        one => Slot::One(Property::from_json(one)?),
                    };
                    if !matches!(&slot, Slot::Many(list) if list.is_empty()) {
                        component.properties.insert(name.clone(), slot);
                    }
                }
            }
        }
        Some(component)
    }
}

impl Property {
    fn from_json(json: &Json) -> Option<Self> {
        let mut property = Property::new(Value::from_json(json.get("value")?)?);
        for (name, value) in json["parameters"].as_object().into_iter().flatten() {
            let value = match value {
                Json::String(text) => Param::Text(text.clone()),
                Json::Array(list) => Param::List(list.iter().filter_map(|text| text.as_str().map(str::to_string)).collect()),
                _ => continue,
            };
            property.params.insert(name.clone(), value);
        }
        Some(property)
    }
}

impl Value {
    fn from_json(json: &Json) -> Option<Self> {
        let number = |name: &str| json[name].as_i64().unwrap_or(0);
        Some(match json {
            Json::String(text) => Value::Text(text.clone()),
            Json::Number(number) => number.as_i64().map_or_else(|| Value::Float(number.as_f64().unwrap_or(0.0)), Value::Integer),
            Json::Array(list) => Value::List(list.iter().map(Value::from_json).collect::<Option<_>>()?),
            Json::Object(fields) if fields.contains_key("year") => {
                let date = Date::new(number("year"), number("month"), number("day"));
                if fields.contains_key("hours") {
                    Value::DateTime { at: DateTime { date, hours: number("hours"), minutes: number("minutes"), seconds: number("seconds") }, utc: json["isUTC"] == true }
                } else {
                    Value::Date(date)
                }
            }
            Json::Object(fields) if fields.contains_key("freq") => {
                let mut rule = Recur { freq: json["freq"].as_str().map(str::to_string), count: json["count"].as_i64(), interval: json["interval"].as_i64(), wkst: json["wkst"].as_str().filter(|day| *day != "MO").map(str::to_string), ..Default::default() };
                for (name, value) in fields.iter().filter(|(name, _)| name.starts_with("by")) {
                    rule.parts.insert(name.clone(), match Value::from_json(value)? { Value::List(list) => list, one => vec![one] });
                }
                rule.until = json.get("until").filter(|until| until.is_object()).and_then(Value::from_json);
                Value::Recur(Box::new(rule))
            }
            Json::Object(fields) if fields.contains_key("start") => {
                let of = |name: &str| json.get(name).filter(|value| value.is_object()).and_then(Value::from_json);
                let duration = of("duration").and_then(|duration| if let Value::Duration(duration) = duration { Some(duration) } else { None });
                Value::Period { start: Box::new(of("start")?), end: of("end").map(Box::new), duration }
            }
            Json::Object(_) => Value::Duration(Duration { weeks: number("weeks"), days: number("days"), hours: number("hours"), minutes: number("minutes"), seconds: number("seconds"), negative: json["isNegative"] == true }),
            _ => return None,
        })
    }
}

impl Slot {
    pub fn to_json(&self) -> Json {
        match self {
            Slot::One(property) => property.to_json(),
            Slot::Many(list) => list.iter().map(Property::to_json).collect::<Vec<_>>().into(),
        }
    }
}

impl Value {
    pub fn to_json(&self) -> Json {
        match self {
            Value::Text(text) => json!(text),
            Value::Integer(number) => json!(number),
            // JavaScript knows one kind of number: 37.0 is 37
            Value::Float(number) if number.fract() == 0.0 && number.abs() < 9e15 => json!(*number as i64),
            Value::Float(number) => json!(number),
            Value::Date(Date { year, month, day }) => json!({ "year": year, "month": month, "day": day }),
            Value::DateTime { at: DateTime { date, hours, minutes, seconds }, utc } => {
                json!({ "year": date.year, "month": date.month, "day": date.day, "hours": hours, "minutes": minutes, "seconds": seconds, "isUTC": utc })
            }
            Value::Duration(duration) => duration.to_json(),
            Value::Period { start, end, duration } => {
                let mut out = Map::new();
                out.insert("start".into(), start.to_json());
                if let Some(end) = end {
                    out.insert("end".into(), end.to_json());
                }
                if let Some(duration) = duration {
                    out.insert("duration".into(), duration.to_json());
                }
                Json::Object(out)
            }
            Value::Recur(rule) => rule.to_json(),
            Value::List(list) => list.iter().map(Value::to_json).collect::<Vec<_>>().into(),
        }
    }
}

impl Duration {
    pub fn to_json(self) -> Json {
        json!({ "weeks": self.weeks, "days": self.days, "hours": self.hours, "minutes": self.minutes, "seconds": self.seconds, "isNegative": self.negative })
    }
}

impl Recur {
    pub fn to_json(&self) -> Json {
        let mut out = Map::new();
        out.insert("freq".into(), json!(self.freq));
        if let Some(count) = self.count.filter(|&count| count != 0) {
            out.insert("count".into(), json!(count));
        }
        if let Some(interval) = self.interval.filter(|&interval| interval > 1) {
            out.insert("interval".into(), json!(interval));
        }
        for (name, values) in &self.parts {
            out.insert(name.clone(), if let [one] = values.as_slice() { one.to_json() } else { values.iter().map(Value::to_json).collect::<Vec<_>>().into() });
        }
        if let Some(until) = &self.until {
            out.insert("until".into(), until.to_json());
        }
        if let Some(wkst) = &self.wkst {
            out.insert("wkst".into(), json!(wkst));
        }
        if self.count == Some(0) {
            out.insert("count".into(), json!(0));
        }
        Json::Object(out)
    }
}
