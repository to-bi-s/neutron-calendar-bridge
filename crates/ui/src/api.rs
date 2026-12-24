//! What the window asks of the app, and what the app tells the window. In the app the calls go to Tauri's command
//! "bridge" (crates/app/src/calls.rs), by the names Electron's preload gave them. A page that brings its own
//! `window.bridgeApi` (the comparisons with the old window do) is asked instead.

use serde_json::Value as Json;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;

use crate::dom::{js_get, said, window};

/// Tauri's side of the window, when the window runs in the app.
fn tauri() -> Option<JsValue> {
    Some(js_get(&window(), "__TAURI_INTERNALS__")).filter(JsValue::is_object)
}

fn page_api() -> JsValue {
    js_get(&window(), "bridgeApi")
}

fn to_js(value: &Json) -> JsValue {
    js_sys::JSON::parse(&value.to_string()).unwrap_or(JsValue::NULL)
}

fn from_js(value: &JsValue) -> Json {
    js_sys::JSON::stringify(value).ok().and_then(|text| text.as_string()).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Json::Null)
}

/// One call. The error is the app's sentence, as it is shown.
pub async fn call(name: &str, args: &[Json]) -> Result<Json, String> {
    let promised = match tauri() {
        Some(tauri) => {
            let invoke: js_sys::Function = js_get(&tauri, "invoke").dyn_into().map_err(|_| "the app cannot be reached".to_string())?;
            invoke.call2(&tauri, &"bridge".into(), &to_js(&serde_json::json!({ "name": name, "args": args })))
        }
        None => {
            let api = page_api();
            let function: js_sys::Function = js_get(&api, name).dyn_into().map_err(|_| format!("the app knows no \"{name}\""))?;
            function.apply(&api, &args.iter().map(to_js).collect::<js_sys::Array>())
        }
    };
    let promised = promised.map_err(|error| said(&error))?;
    let answer = match promised.dyn_into::<js_sys::Promise>() {
        Ok(promise) => JsFuture::from(promise).await,
        Err(value) => Ok(value),
    };
    answer.map(|value| from_js(&value)).map_err(|error| {
        // (Electron wrapped a main-process error like this)
        let message = said(&error);
        match message.strip_prefix("Error invoking remote method '").and_then(|rest| rest.split_once("': ")) {
            Some((_, rest)) => rest.strip_prefix("Error: ").unwrap_or(rest).to_string(),
            None => message,
        }
    })
}

/// `call!("signOut", id)`.
#[macro_export]
macro_rules! call {
    ($name:expr) => { $crate::api::call($name, &[]) };
    ($name:expr, $($arg:expr),+ $(,)?) => { $crate::api::call($name, &[$(serde_json::json!($arg)),+]) };
}

/// "darwin", "win32" or "linux", as Electron named the systems (the page's layout asks).
pub fn platform() -> &'static str {
    let given = js_get(&page_api(), "platform").as_string().unwrap_or_default();
    let navigator = window().navigator();
    let seen = format!("{} {}", navigator.platform().unwrap_or_default(), navigator.user_agent().unwrap_or_default()).to_lowercase();
    if given == "win32" || (given.is_empty() && seen.contains("win")) {
        "win32"
    } else if given == "linux" || (given.is_empty() && !seen.contains("mac")) {
        "linux"
    } else {
        "darwin"
    }
}

/// Whether the window runs in the app (and not in a page of the comparisons).
pub fn in_app() -> bool {
    tauri().is_some()
}

/// What the app tells the window: open a page (for an account), something changed, the verification window is done,
/// Herbert's card may be another now (drawn in glass, or the simple one).
pub fn listen(navigate: impl Fn(String, Option<String>) + 'static, state_changed: impl Fn() + 'static, verification_complete: impl Fn() + 'static, herbert_changed: impl Fn() + 'static) {
    let navigate = Closure::<dyn Fn(JsValue, JsValue)>::new(move |page: JsValue, account: JsValue| navigate(page.as_string().unwrap_or_default(), account.as_string().filter(|id| !id.is_empty())));
    let state_changed = Closure::<dyn Fn()>::new(state_changed);
    let verification_complete = Closure::<dyn Fn()>::new(verification_complete);
    let herbert_changed = Closure::<dyn Fn()>::new(herbert_changed);
    if in_app() {
        // The app calls these by name (crates/app/src/window.rs: `tell`).
        let ours = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&ours, &"navigate".into(), navigate.as_ref());
        let _ = js_sys::Reflect::set(&ours, &"stateChanged".into(), state_changed.as_ref());
        let _ = js_sys::Reflect::set(&ours, &"verificationComplete".into(), verification_complete.as_ref());
        let _ = js_sys::Reflect::set(&ours, &"herbertChanged".into(), herbert_changed.as_ref());
        let _ = js_sys::Reflect::set(&window(), &"__neutron".into(), &ours);
    } else {
        let api = page_api();
        for (name, listener) in [("onNavigate", navigate.as_ref()), ("onStateChanged", state_changed.as_ref())] {
            if let Ok(register) = js_get(&api, name).dyn_into::<js_sys::Function>() {
                let _ = register.call1(&api, listener);
            }
        }
        let _ = window().add_event_listener_with_callback("bridge:verification-complete", verification_complete.as_ref().unchecked_ref());
    }
    navigate.forget();
    state_changed.forget();
    verification_complete.forget();
    herbert_changed.forget();
}
