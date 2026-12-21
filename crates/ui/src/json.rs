//! The app's state arrives as JSON (BridgeState in src/shared/types.ts) and is read as it comes, like the JavaScript
//! did: a missing field is empty, zero or false.

use serde_json::Value as Json;

pub trait Read {
    /// The text under this name ("" when there is none).
    fn s(&self, name: &str) -> &str;
    /// The text, if there is one and it is not empty.
    fn text(&self, name: &str) -> Option<&str>;
    /// The number (0 when there is none).
    fn n(&self, name: &str) -> f64;
    fn number(&self, name: &str) -> Option<f64>;
    /// True only for `true`.
    fn b(&self, name: &str) -> bool;
    /// The list (empty when there is none).
    fn list(&self, name: &str) -> &[Json];
    /// Whether JavaScript would take the value for "yes": not null, false, 0 or "".
    fn truthy(&self, name: &str) -> bool;
}

impl Read for Json {
    fn s(&self, name: &str) -> &str {
        self[name].as_str().unwrap_or("")
    }
    fn text(&self, name: &str) -> Option<&str> {
        self[name].as_str().filter(|text| !text.is_empty())
    }
    fn n(&self, name: &str) -> f64 {
        self[name].as_f64().unwrap_or(0.0)
    }
    fn number(&self, name: &str) -> Option<f64> {
        self[name].as_f64()
    }
    fn b(&self, name: &str) -> bool {
        self[name] == true
    }
    fn list(&self, name: &str) -> &[Json] {
        self[name].as_array().map_or(&[], Vec::as_slice)
    }
    fn truthy(&self, name: &str) -> bool {
        is_truthy(&self[name])
    }
}

pub fn is_truthy(value: &Json) -> bool {
    match value {
        Json::Null => false,
        Json::Bool(yes) => *yes,
        Json::Number(number) => number.as_f64().is_some_and(|number| number != 0.0 && !number.is_nan()),
        Json::String(text) => !text.is_empty(),
        _ => true,
    }
}

/// How JavaScript writes a value into a text (`${value}`): numbers without a needless ".0", null as "null".
pub fn shown(value: &Json) -> String {
    match value {
        Json::String(text) => text.clone(),
        Json::Number(number) => match number.as_f64() {
            Some(number) if number.fract() == 0.0 && number.abs() < 1e15 => format!("{number:.0}"),
            _ => number.to_string(),
        },
        Json::Null => "null".into(),
        other => other.to_string(),
    }
}
