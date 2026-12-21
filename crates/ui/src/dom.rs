//! The page, as the window's code reaches it: elements by their id, texts, classes, listeners.

use std::future::Future;

use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{Document, Element, Event, EventTarget, HtmlElement, HtmlInputElement, HtmlSelectElement, Window};

pub fn window() -> Window {
    web_sys::window().expect("a window")
}

pub fn document() -> Document {
    window().document().expect("a document")
}

/// The element with this id. (Every id the code asks for is in index.html.)
pub fn el(id: &str) -> HtmlElement {
    maybe(id).unwrap_or_else(|| panic!("index.html has no #{id}"))
}

pub fn maybe(id: &str) -> Option<HtmlElement> {
    document().get_element_by_id(id).and_then(|element| element.dyn_into().ok())
}

pub fn input(id: &str) -> HtmlInputElement {
    el(id).unchecked_into()
}

pub fn select(id: &str) -> HtmlSelectElement {
    el(id).unchecked_into()
}

pub fn query(selector: &str) -> Option<HtmlElement> {
    document().query_selector(selector).ok().flatten().and_then(|element| element.dyn_into().ok())
}

pub fn query_all(selector: &str) -> Vec<HtmlElement> {
    all_in(&document(), selector)
}

/// Every element under `root` that the selector matches.
pub fn all_in(root: &impl AsRef<web_sys::Node>, selector: &str) -> Vec<HtmlElement> {
    let root: &web_sys::Node = root.as_ref();
    let found = match root.dyn_ref::<Element>() {
        Some(element) => element.query_selector_all(selector),
        None => root.unchecked_ref::<Document>().query_selector_all(selector),
    };
    let Ok(found) = found else { return Vec::new() };
    (0..found.length()).filter_map(|index| found.item(index)?.dyn_into().ok()).collect()
}

pub fn first_in(root: &Element, selector: &str) -> Option<HtmlElement> {
    root.query_selector(selector).ok().flatten().and_then(|element| element.dyn_into().ok())
}

/// The short forms the code is full of.
pub trait Short {
    fn text(&self, text: &str);
    fn html(&self, html: &str);
    fn hide(&self, hidden: bool);
    fn class(&self, name: &str, on: bool);
    fn has_class(&self, name: &str) -> bool;
    fn data(&self, name: &str) -> Option<String>;
    fn attr(&self, name: &str, value: &str);
    fn disable(&self, disabled: bool);
    /// The nearest one upwards (itself included) that the selector matches.
    fn up(&self, selector: &str) -> Option<HtmlElement>;
}

impl Short for HtmlElement {
    fn text(&self, text: &str) {
        if self.text_content().as_deref() != Some(text) {
            self.set_text_content(Some(text));
        }
    }
    fn html(&self, html: &str) {
        self.set_inner_html(html);
    }
    fn hide(&self, hidden: bool) {
        self.set_hidden(hidden);
    }
    fn class(&self, name: &str, on: bool) {
        let _ = self.class_list().toggle_with_force(name, on);
    }
    fn has_class(&self, name: &str) -> bool {
        self.class_list().contains(name)
    }
    fn data(&self, name: &str) -> Option<String> {
        self.dataset().get(name)
    }
    fn attr(&self, name: &str, value: &str) {
        let _ = self.set_attribute(name, value);
    }
    fn disable(&self, disabled: bool) {
        // (buttons, inputs and selects alike)
        let _ = js_sys::Reflect::set(self, &"disabled".into(), &disabled.into());
    }
    fn up(&self, selector: &str) -> Option<HtmlElement> {
        self.closest(selector).ok().flatten().and_then(|element| element.dyn_into().ok())
    }
}

/// What an event was aimed at, as an element (a text node's parent).
pub fn target(event: &Event) -> Option<HtmlElement> {
    let target = event.target()?;
    match target.dyn_into::<HtmlElement>() {
        Ok(element) => Some(element),
        Err(other) => other.dyn_into::<web_sys::Node>().ok()?.parent_element()?.dyn_into().ok(),
    }
}

/// Listens for good: the window's own elements live as long as the window.
pub fn on(target: &impl AsRef<EventTarget>, kind: &str, listener: impl FnMut(Event) + 'static) {
    let listener = Closure::<dyn FnMut(Event)>::new(listener);
    let _ = target.as_ref().add_event_listener_with_callback(kind, listener.as_ref().unchecked_ref());
    listener.forget();
}

/// The same, in the capturing phase.
pub fn on_capture(target: &impl AsRef<EventTarget>, kind: &str, listener: impl FnMut(Event) + 'static) {
    let listener = Closure::<dyn FnMut(Event)>::new(listener);
    let _ = target.as_ref().add_event_listener_with_callback_and_bool(kind, listener.as_ref().unchecked_ref(), true);
    listener.forget();
}

/// A listener whose work takes a while (it asks the app).
pub fn on_async<F: Future<Output = ()> + 'static>(target: &impl AsRef<EventTarget>, kind: &str, listener: impl Fn(Event) -> F + 'static) {
    on(target, kind, move |event| spawn(listener(event)));
}

pub fn spawn(work: impl Future<Output = ()> + 'static) {
    wasm_bindgen_futures::spawn_local(work);
}

/// Once, after this many milliseconds. The number stops it (`clear_timeout`).
pub fn after(ms: i32, run: impl FnOnce() + 'static) -> i32 {
    let run = Closure::once_into_js(run);
    window().set_timeout_with_callback_and_timeout_and_arguments_0(run.unchecked_ref(), ms).unwrap_or(0)
}

pub fn clear_timeout(timer: i32) {
    window().clear_timeout_with_handle(timer);
}

/// Again and again, every so many milliseconds, for as long as the window lives.
pub fn every(ms: i32, run: impl FnMut() + 'static) {
    let run = Closure::<dyn FnMut()>::new(run);
    let _ = window().set_interval_with_callback_and_timeout_and_arguments_0(run.as_ref().unchecked_ref(), ms);
    run.forget();
}

/// Before the next picture is drawn.
pub fn next_frame(run: impl FnOnce() + 'static) {
    let run = Closure::once_into_js(run);
    let _ = window().request_animation_frame(run.unchecked_ref());
}

pub async fn sleep(ms: i32) {
    let waited = js_sys::Promise::new(&mut |done, _| {
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&done, ms);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(waited).await;
}

/// Milliseconds since 1970.
pub fn now() -> f64 {
    js_sys::Date::now()
}

pub fn escape_html(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// What the page keeps between starts (the look, the side panel's width). Nothing, where storage is not to be had.
pub fn stored(key: &str) -> Option<String> {
    window().local_storage().ok().flatten()?.get_item(key).ok().flatten()
}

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

/// What an error from JavaScript says.
pub fn said(error: &JsValue) -> String {
    error.as_string().or_else(|| js_get(error, "message").as_string()).unwrap_or_else(|| format!("{error:?}"))
}
