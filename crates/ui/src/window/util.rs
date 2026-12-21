//! JavaScript's habits, where the window's code leaned on them: how a value reads as text, what counts as white
//! space, how a number rounds. Also the clock and the browser's dates (the tests, which run without a browser, get
//! stand-ins for those), and a listener's work that starts at once.
//!
//! Upstream: src/renderer/renderer.js (escapeHtml, formatRelativeTime, formatLogTime, withLoading, the error helpers).

use std::{
    future::Future,
    task::{Context, Waker},
};

use serde_json::Value as Json;
use web_sys::HtmlElement;

use super::elements::els;
use crate::{
    dom::Short,
    i18n::translate,
    json::{is_truthy, shown},
    t,
};

/// What JavaScript's \s matches, and what its trim() takes off.
pub fn is_space(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// What a regular expression's "." does not match.
pub fn is_line_end(character: char) -> bool {
    matches!(character, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// How JavaScript writes a number.
pub fn number(value: f64) -> String {
    if value.is_nan() {
        "NaN".into()
    } else if value.is_infinite() {
        if value > 0.0 { "Infinity" } else { "-Infinity" }.into()
    } else if value == 0.0 {
        "0".into()
    } else if value.fract() == 0.0 && value.abs() < 1e21 {
        format!("{value:.0}")
    } else {
        value.to_string()
    }
}

/// Math.round: a half goes up.
pub fn round(value: f64) -> f64 {
    let floor = value.floor();
    if value - floor >= 0.5 { floor + 1.0 } else { floor }
}

/// `String(value)`.
pub fn text(value: &Json) -> String {
    match value {
        Json::Number(value) => number(value.as_f64().unwrap_or(f64::NAN)),
        Json::Array(items) => joined(items, ","),
        Json::Object(_) => "[object Object]".into(),
        other => shown(other),
    }
}

/// `${object.name}`: a field that is not there reads "undefined".
pub fn field(object: &Json, name: &str) -> String {
    object.get(name).map_or_else(|| "undefined".into(), text)
}

/// `value || otherwise`, as text.
pub fn or_text(value: &Json, otherwise: &str) -> String {
    if is_truthy(value) { text(value) } else { otherwise.into() }
}

/// What `element.textContent = value` shows: nothing for null and for a field that is not there.
pub fn content(value: &Json) -> String {
    if value.is_null() { String::new() } else { text(value) }
}

/// `list.join(separator)`: null stands for nothing.
pub fn joined(list: &[Json], separator: &str) -> String {
    list.iter().map(content).collect::<Vec<_>>().join(separator)
}

/// `Number(value) || 0`.
pub fn number_or_zero(value: &Json) -> f64 {
    let number = match value {
        Json::Number(number) => number.as_f64().unwrap_or(f64::NAN),
        Json::String(text) if trim(text).is_empty() => 0.0,
        Json::String(text) => trim(text).parse().unwrap_or(f64::NAN),
        Json::Bool(yes) => f64::from(u8::from(*yes)),
        _ => f64::NAN,
    };
    if number.is_nan() { 0.0 } else { number }
}

/// `Number(text)` of a select's value, as it goes to the app.
pub fn number_of(text: &str) -> Json {
    let text = trim(text);
    let number: f64 = if text.is_empty() { 0.0 } else { text.parse().unwrap_or(f64::NAN) };
    if number.fract() == 0.0 && number.abs() < 9e15 { Json::from(number as i64) } else { serde_json::Number::from_f64(number).map_or(Json::Null, Json::Number) }
}

/// The first so many UTF-16 units, as `text.slice(0, units)` counts them.
pub fn slice(text: &str, units: usize) -> String {
    String::from_utf16_lossy(&text.encode_utf16().take(units).collect::<Vec<_>>())
}

/// A label table's entry (the JavaScript objects marked `/* i18n */`).
pub fn label(table: &[(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table.iter().find(|(name, _)| *name == key).map(|(_, label)| *label)
}

/// `t(TABLE[key] || key)`: the table's text in the language in use; a key it does not know stands for itself.
pub fn labelled(table: &[(&'static str, &'static str)], key: &str) -> String {
    translate(label(table, key).unwrap_or(key), &[])
}

// ─── The clock and the browser's dates ───────────────────────────────────────

/// How a moment is written, in the window's locale.
#[derive(Clone, Copy, Debug)]
pub enum Form {
    /// toLocaleDateString(locale)
    Day,
    /// toLocaleTimeString(locale)
    Time,
    /// toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' })
    Clock,
    /// toLocaleString(locale)
    DateTime,
    /// toLocaleString(locale, { weekday: 'short', hour: '2-digit', minute: '2-digit' })
    WeekdayClock,
}

/// Milliseconds since 1970.
#[cfg(not(test))]
pub fn now() -> f64 {
    crate::dom::now()
}

/// `new Date(value)`.
#[cfg(not(test))]
fn date(value: &Json) -> js_sys::Date {
    use wasm_bindgen::JsValue;
    js_sys::Date::new(&match value {
        Json::Number(number) => JsValue::from_f64(number.as_f64().unwrap_or(f64::NAN)),
        Json::String(text) => JsValue::from_str(text),
        Json::Bool(yes) => JsValue::from_bool(*yes),
        _ => JsValue::NULL,
    })
}

/// `new Date(value).toLocale…String(window.i18n.locale, options)`.
#[cfg(not(test))]
pub fn local(value: &Json, form: Form) -> String {
    use wasm_bindgen::JsValue;
    let options = |pairs: &[(&str, &str)]| -> JsValue {
        let options = js_sys::Object::new();
        for (name, value) in pairs {
            let _ = js_sys::Reflect::set(&options, &(*name).into(), &(*value).into());
        }
        options.into()
    };
    let (date, locale) = (date(value), crate::i18n::locale());
    String::from(match form {
        Form::Day => date.to_locale_date_string(&locale, &JsValue::UNDEFINED),
        Form::Time => date.to_locale_time_string(&locale),
        Form::Clock => date.to_locale_time_string_with_options(&locale, &options(&[("hour", "2-digit"), ("minute", "2-digit")])),
        Form::DateTime => date.to_locale_string(&locale, &JsValue::UNDEFINED),
        Form::WeekdayClock => date.to_locale_string(&locale, &options(&[("weekday", "short"), ("hour", "2-digit"), ("minute", "2-digit")])),
    })
}

/// `new Date(value).toDateString() === new Date().toDateString()`.
#[cfg(not(test))]
pub fn is_today(value: &Json) -> bool {
    date(value).to_date_string() == js_sys::Date::new_0().to_date_string()
}

/// `a.localeCompare(b)`.
#[cfg(not(test))]
pub fn locale_compare(a: &str, b: &str) -> std::cmp::Ordering {
    js_sys::JsString::from(a).locale_compare(b, &js_sys::Array::new(), &js_sys::Object::new()).cmp(&0)
}

// The tests' stand-ins: a clock that stands still, dates written as what was asked for ("Time(1700000000000)"), days
// counted in UTC.
#[cfg(test)]
thread_local! {
    pub static NOW: std::cell::Cell<f64> = const { std::cell::Cell::new(1_700_000_000_000.0) };
}

#[cfg(test)]
pub fn now() -> f64 {
    NOW.get()
}

#[cfg(test)]
pub fn local(value: &Json, form: Form) -> String {
    format!("{form:?}({})", if value.is_null() { "0".into() } else { text(value) })
}

#[cfg(test)]
pub fn is_today(value: &Json) -> bool {
    (value.as_f64().unwrap_or(0.0) / 86_400_000.0).floor() == (now() / 86_400_000.0).floor()
}

#[cfg(test)]
pub fn locale_compare(a: &str, b: &str) -> std::cmp::Ordering {
    a.cmp(b)
}

/// "Never", "Just now", "3m ago" or a date; mid-sentence ("Checked just now") with the lower-case forms.
pub fn relative_time(timestamp: &Json, mid_sentence: bool) -> String {
    if !is_truthy(timestamp) {
        return if mid_sentence { t!("never") } else { t!("Never") };
    }
    let seconds = ((now() - timestamp.as_f64().unwrap_or(f64::NAN)) / 1000.0).floor();
    if seconds < 5.0 {
        return if mid_sentence { t!("just now") } else { t!("Just now") };
    }
    if seconds < 60.0 {
        return t!("{seconds}s ago", seconds = number(seconds));
    }
    let minutes = (seconds / 60.0).floor();
    if minutes < 60.0 {
        return t!("{minutes}m ago", minutes = number(minutes));
    }
    let hours = (minutes / 60.0).floor();
    if hours < 24.0 {
        return t!("{hours}h ago", hours = number(hours));
    }
    local(timestamp, Form::Day)
}

/// A time of today, a date and time of another day.
pub fn log_time(timestamp: &Json) -> String {
    local(timestamp, if is_today(timestamp) { Form::Time } else { Form::DateTime })
}

// ─── The page ────────────────────────────────────────────────────────────────

/// `CSS.escape(value)`, for a selector built around an id.
pub fn css_escape(value: &str) -> String {
    use wasm_bindgen::JsCast;
    let css = crate::dom::js_get(&js_sys::global(), "CSS");
    match crate::dom::js_get(&css, "escape").dyn_into::<js_sys::Function>() {
        Ok(escape) => escape.call1(&css, &value.into()).ok().and_then(|escaped| escaped.as_string()).unwrap_or_else(|| value.into()),
        Err(_) => value.into(),
    }
}

/// A listener's work. Like a JavaScript `async` function it runs at once, up to the first thing it has to wait for
/// (so the button is marked and the app is asked before the listener returns); the rest follows when the answer is in.
pub fn run(work: impl Future<Output = ()> + 'static) {
    let mut work = Box::pin(work);
    if work.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending() {
        crate::dom::spawn(work);
    }
}

/// The button shows that it is working, and cannot be clicked again, until the work is done (also when it failed).
pub async fn with_loading<T>(button: &HtmlElement, action: impl Future<Output = T>) -> T {
    button.class("loading", true);
    button.disable(true);
    let done = action.await;
    button.class("loading", false);
    button.disable(false);
    done
}

/// `confirm(text)`.
pub fn confirm(text: &str) -> bool {
    crate::dom::window().confirm_with_message(text).unwrap_or(false)
}

// ─── Error helpers ───────────────────────────────────────────────────────────

/// (0.44.1: without Electron's wrapper, "Error invoking remote method 'bridge:sign-in': Error: …" — crate::api takes
/// it off every error.)
pub fn set_auth_error(message: &str) {
    let elements = els();
    elements.auth_error.hide(false);
    elements.auth_error.text(message);
}

pub fn set_dashboard_error(message: &str) {
    let elements = els();
    elements.dashboard_error.hide(false);
    elements.dashboard_error.text(message);
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn values_read_as_javascript_reads_them() {
        assert_eq!(text(&json!(12)), "12");
        assert_eq!(text(&json!(12.5)), "12.5");
        assert_eq!(text(&json!(1_700_000_000_000.0)), "1700000000000");
        assert_eq!(text(&json!(null)), "null");
        assert_eq!(text(&json!(true)), "true");
        assert_eq!(text(&json!(["a", null, 3])), "a,,3");
        assert_eq!(text(&json!({"a": 1})), "[object Object]");
        assert_eq!(field(&json!({"a": null}), "a"), "null");
        assert_eq!(field(&json!({"a": null}), "b"), "undefined");
        assert_eq!(or_text(&json!(""), "x"), "x");
        assert_eq!(or_text(&json!(0), "x"), "x");
        assert_eq!(or_text(&json!("y"), "x"), "y");
        assert_eq!(content(&json!(null)), "");
        assert_eq!(content(&json!(8080)), "8080");
        assert_eq!(joined(&[json!("a"), json!(null), json!("b")], ", "), "a, , b");
        assert_eq!(number(-0.0), "0");
        assert_eq!(number(f64::NAN), "NaN");
        assert_eq!(number(0.25), "0.25");
        assert_eq!(round(2.5), 3.0);
        assert_eq!(round(-2.5), -2.0);
        assert_eq!(round(2.4), 2.0);
        assert_eq!(number_or_zero(&json!("12")), 12.0);
        assert_eq!(number_or_zero(&json!(null)), 0.0);
        assert_eq!(number_or_zero(&json!("x")), 0.0);
        assert_eq!(number_or_zero(&json!(3)), 3.0);
        assert_eq!(number_of("60000"), json!(60000));
        assert_eq!(number_of(""), json!(0));
        assert_eq!(number_of("x"), json!(null));
        assert_eq!(slice("abcdef", 4), "abcd");
        assert_eq!(slice("ab", 4), "ab");
        assert_eq!(trim("\u{a0} a b\r\n"), "a b");
    }

    #[test]
    fn times_are_told_from_now() {
        let ago = |ms: f64| json!(now() - ms);
        assert_eq!(relative_time(&json!(null), false), "Never");
        assert_eq!(relative_time(&json!(0), true), "never");
        assert_eq!(relative_time(&ago(4_999.0), false), "Just now");
        assert_eq!(relative_time(&ago(-60_000.0), true), "just now");
        assert_eq!(relative_time(&ago(5_000.0), false), "5s ago");
        assert_eq!(relative_time(&ago(59_999.0), true), "59s ago");
        assert_eq!(relative_time(&ago(60_000.0), false), "1m ago");
        assert_eq!(relative_time(&ago(3_599_999.0), false), "59m ago");
        assert_eq!(relative_time(&ago(3_600_000.0), false), "1h ago");
        assert_eq!(relative_time(&ago(86_399_999.0), false), "23h ago");
        assert_eq!(relative_time(&json!(1_600_000_000_000.0), false), "Day(1600000000000)");
        assert_eq!(log_time(&json!(now() - 1000.0)), "Time(1699999999000)");
        assert_eq!(log_time(&json!(1_600_000_000_000.0)), "DateTime(1600000000000)");
    }

    #[test]
    fn labels_come_from_their_table() {
        let table = [("ok", "In Sync")];
        assert_eq!(label(&table, "ok"), Some("In Sync"));
        assert_eq!(labelled(&table, "ok"), "In Sync");
        assert_eq!(labelled(&table, "odd"), "odd");
    }
}
