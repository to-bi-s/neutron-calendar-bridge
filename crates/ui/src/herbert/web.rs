//! The few things Herbert needs of the page and of a JSON value, in his own words: so that his folder stands by
//! itself and uses nothing else of the app. (2.0.0: his files are offered under the MIT licence as well, see
//! LICENSE-MIT here; before, he borrowed these from the window's helpers.)

use serde_json::Value as Json;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{Document, Window};

pub fn window() -> Window {
    web_sys::window().expect("a window")
}

pub fn document() -> Document {
    window().document().expect("a document")
}

/// Once, after this many milliseconds. The number stops it (`clear_timeout`).
pub fn after(ms: i32, run: impl FnOnce() + 'static) -> i32 {
    let run = Closure::once_into_js(run);
    window().set_timeout_with_callback_and_timeout_and_arguments_0(run.unchecked_ref(), ms).unwrap_or(0)
}

pub fn clear_timeout(timer: i32) {
    window().clear_timeout_with_handle(timer);
}

/// Milliseconds since 1970.
pub fn now() -> f64 {
    js_sys::Date::now()
}

/// What the page keeps between starts. Nothing, where storage is not to be had.
pub fn stored(key: &str) -> Option<String> {
    window().local_storage().ok().flatten()?.get_item(key).ok().flatten()
}

/// Keeps a value between starts, or forgets it.
pub fn store(key: &str, value: Option<&str>) {
    if let Ok(Some(storage)) = window().local_storage() {
        let _ = match value {
            Some(value) => storage.set_item(key, value),
            None => storage.remove_item(key),
        };
    }
}

/// A JavaScript value read by name ("a.b.c" from `root`).
pub fn js_get(root: &JsValue, path: &str) -> JsValue {
    path.split('.').fold(root.clone(), |value, name| if value.is_undefined() || value.is_null() { JsValue::UNDEFINED } else { js_sys::Reflect::get(&value, &name.into()).unwrap_or(JsValue::UNDEFINED) })
}

/// Whether JavaScript would take the value for "yes": not null, false, 0 or "".
pub fn is_truthy(value: &Json) -> bool {
    match value {
        Json::Null => false,
        Json::Bool(yes) => *yes,
        Json::Number(number) => number.as_f64().is_some_and(|number| number != 0.0 && !number.is_nan()),
        Json::String(text) => !text.is_empty(),
        _ => true,
    }
}

/// What his adapter reads of the app's state: a missing field is zero, empty or "no".
pub trait Read {
    /// The number (0 when there is none).
    fn n(&self, name: &str) -> f64;
    /// The list (empty when there is none).
    fn list(&self, name: &str) -> &[Json];
    fn truthy(&self, name: &str) -> bool;
}

impl Read for Json {
    fn n(&self, name: &str) -> f64 {
        self[name].as_f64().unwrap_or(0.0)
    }
    fn list(&self, name: &str) -> &[Json] {
        self[name].as_array().map_or(&[], Vec::as_slice)
    }
    fn truthy(&self, name: &str) -> bool {
        is_truthy(&self[name])
    }
}
