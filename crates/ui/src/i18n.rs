//! The window's texts in the language in use. English is the key; the catalog (English text → translation) comes
//! from the app. `t!` and `tn!` translate the texts the code builds, `apply_to_dom` the page as it stands in
//! index.html: every text-only node and attribute whose English text is a key, and the elements marked
//! data-i18n-html (text mixed with inline tags) by their markup. The English original is remembered per node, so the
//! language can change without loading the page again.
//!
//! Upstream: src/renderer/i18n.js.

use std::{cell::RefCell, collections::HashMap};

use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Element, Node};

use crate::dom::{all_in, document};

struct Texts {
    catalog: HashMap<String, String>,
    language: String,
    /// For dates and times: the system's full locale (en-GB, de-CH) while the language follows the system or matches
    /// it; the chosen language when another one was picked.
    locale: String,
}

thread_local! {
    static TEXTS: RefCell<Texts> = RefCell::new(Texts { catalog: HashMap::new(), language: "en".into(), locale: "en".into() });
    /// Node → its English text (or markup); element → its English attributes.
    static ORIGINALS: js_sys::WeakMap = js_sys::WeakMap::new();
    static ATTRIBUTE_ORIGINALS: js_sys::WeakMap = js_sys::WeakMap::new();
}

const TRANSLATED_ATTRIBUTES: [&str; 3] = ["title", "placeholder", "aria-label"];

/// What JavaScript's \s matches.
fn is_space(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

/// Runs of white space become one blank, and none at the ends.
pub fn normalize(text: &str) -> String {
    text.split(is_space).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

/// `{name}` becomes the value given under that name; a name nobody gave stays as it is.
pub fn interpolate(text: &str, params: &[(&str, String)]) -> String {
    if params.is_empty() || !text.contains('{') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let name_end = after.find(|character: char| !(character.is_ascii_alphanumeric() || character == '_')).unwrap_or(after.len());
        let value = (name_end > 0 && after[name_end..].starts_with('}')).then(|| params.iter().find(|(name, _)| *name == &after[..name_end])).flatten();
        match value {
            Some((_, value)) => {
                out.push_str(value);
                rest = &after[name_end + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn lookup(key: &str) -> Option<String> {
    TEXTS.with_borrow(|texts| texts.catalog.get(key).filter(|translation| !translation.is_empty()).cloned())
}

pub fn translate(text: &str, params: &[(&str, String)]) -> String {
    interpolate(&lookup(text).unwrap_or_else(|| text.to_string()), params)
}

/// Which of the forms: the first for "one" in the language's own rule, else the last.
fn plural_form(count: f64, forms: usize) -> usize {
    if forms <= 1 {
        return 0;
    }
    let rules = js_sys::Intl::PluralRules::new(&js_sys::Array::of1(&language().into()), &js_sys::Object::new());
    if rules.select(count) == "one" { 0 } else { forms - 1 }
}

pub fn translate_count(one: &str, other: &str, count: f64, params: &[(&str, String)]) -> String {
    let translated = lookup(&format!("{one}|{other}"));
    let forms: Vec<&str> = match &translated {
        Some(translated) => translated.split('|').collect(),
        None => vec![one, other],
    };
    let form = forms[plural_form(count, forms.len()).min(forms.len() - 1)];
    let mut all = vec![("count", if count.fract() == 0.0 { format!("{count:.0}") } else { count.to_string() })];
    all.extend(params.iter().cloned());
    interpolate(form, &all)
}

/// `t!("Text")`, `t!("{minutes}m ago", minutes = minutes)`.
#[macro_export]
macro_rules! t {
    ($text:expr) => { $crate::i18n::translate($text, &[]) };
    ($text:expr, $($name:ident = $value:expr),+ $(,)?) => { $crate::i18n::translate($text, &[$((stringify!($name), $value.to_string())),+]) };
}

/// `tn!("{count} event", "{count} events", count)`, with further values as in `t!`.
#[macro_export]
macro_rules! tn {
    ($one:expr, $other:expr, $count:expr) => { $crate::i18n::translate_count($one, $other, $count as f64, &[]) };
    ($one:expr, $other:expr, $count:expr, $($name:ident = $value:expr),+ $(,)?) => { $crate::i18n::translate_count($one, $other, $count as f64, &[$((stringify!($name), $value.to_string())),+]) };
}

pub fn language() -> String {
    TEXTS.with_borrow(|texts| texts.language.clone())
}

pub fn locale() -> String {
    TEXTS.with_borrow(|texts| texts.locale.clone())
}

fn remembered(map: &'static std::thread::LocalKey<js_sys::WeakMap>, key: &JsValue, or: impl FnOnce() -> JsValue) -> JsValue {
    map.with(|map| {
        let key: &js_sys::Object = key.unchecked_ref();
        if map.has(key) {
            return map.get(key);
        }
        let value = or();
        map.set(key, &value);
        value
    })
}

/// Translates a text node whose whole (trimmed) text is a key; the white space around it stays.
fn translate_text_node(node: &Node) {
    let original = remembered(&ORIGINALS, node, || node.node_value().unwrap_or_default().into()).as_string().unwrap_or_default();
    let key = normalize(&original);
    if key.is_empty() {
        return;
    }
    let replacement = lookup(&key).unwrap_or(key);
    let leading = &original[..original.len() - original.trim_start_matches(is_space).len()];
    let trailing = &original[original.trim_end_matches(is_space).len()..];
    let next = format!("{leading}{replacement}{trailing}");
    if node.node_value().as_deref() != Some(&next) {
        node.set_node_value(Some(&next));
    }
}

/// The page, or a part of it, in the language in use.
pub fn apply_to_dom(root: Option<&Element>) {
    let document = document();
    let root_node: Node = match root {
        Some(root) => root.clone().into(),
        None => document.clone().into(),
    };
    // Mixed elements (text with inline tags): by their markup.
    for element in all_in(&root_node, "[data-i18n-html]") {
        let original = remembered(&ORIGINALS, &element, || element.inner_html().into()).as_string().unwrap_or_default();
        let key = normalize(&original);
        let next = lookup(&key).unwrap_or(key);
        if normalize(&element.inner_html()) != next {
            element.set_inner_html(&next);
        }
    }
    // Text-only nodes anywhere else.
    let walk_from: Node = match root {
        Some(root) => root.clone().into(),
        None => document.body().map(Into::into).unwrap_or_else(|| document.clone().into()),
    };
    let mut nodes = Vec::new();
    if let Ok(walker) = document.create_tree_walker_with_what_to_show(&walk_from, 4) {
        while let Ok(Some(node)) = walker.next_node() {
            let skipped = node.parent_element().is_none_or(|parent| parent.closest("script, style, [data-i18n-html], [data-i18n-skip]").ok().flatten().is_some());
            if !skipped && node.node_value().is_some_and(|text| text.chars().any(|character| !is_space(character))) {
                nodes.push(node);
            }
        }
    }
    nodes.iter().for_each(translate_text_node);
    // Attributes people read.
    for attribute in TRANSLATED_ATTRIBUTES {
        for element in all_in(&root_node, &format!("[{attribute}]")) {
            if element.closest("[data-i18n-skip]").ok().flatten().is_some() {
                continue;
            }
            let store = remembered(&ATTRIBUTE_ORIGINALS, &element, || js_sys::Object::new().into());
            let name = JsValue::from_str(attribute);
            if !js_sys::Reflect::has(&store, &name).unwrap_or(false) {
                let _ = js_sys::Reflect::set(&store, &name, &element.get_attribute(attribute).unwrap_or_default().into());
            }
            let original = js_sys::Reflect::get(&store, &name).ok().and_then(|value| value.as_string()).unwrap_or_default();
            let next = lookup(&normalize(&original)).unwrap_or(original);
            if element.get_attribute(attribute).as_deref() != Some(&next) {
                let _ = element.set_attribute(attribute, &next);
            }
        }
    }
    if let Some(page) = document.document_element() {
        let _ = page.set_attribute("lang", &language());
    }
}

/// Whether the browser's date formatting takes this locale (a tag it does not take would make every date throw).
fn formats_dates(locale: &str) -> bool {
    let format = crate::dom::js_get(&js_sys::global(), "Intl.DateTimeFormat");
    format.dyn_ref::<js_sys::Function>().is_some_and(|format| js_sys::Reflect::construct(format, &js_sys::Array::of1(&locale.into())).is_ok())
}

pub fn set_catalog(code: &str, catalog: HashMap<String, String>, system_locale: &str, follows_system: bool) {
    let language = if code.is_empty() { "en" } else { code }.to_string();
    let system_language = system_locale.split(['-', '_']).next().unwrap_or("").to_lowercase();
    let mut locale = if follows_system || system_language == language { system_locale.to_string() } else { language.clone() };
    if !formats_dates(&locale) {
        locale = language.clone();
    }
    TEXTS.with_borrow_mut(|texts| *texts = Texts { catalog, language, locale });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_normalized_and_filled_in() {
        assert_eq!(normalize("  Sign \n\t in\u{a0} "), "Sign in");
        let params = [("minutes", "3".to_string())];
        assert_eq!(interpolate("{minutes}m ago", &params), "3m ago");
        assert_eq!(interpolate("{hours}h and {minutes}m, {", &params), "{hours}h and 3m, {");
        assert_eq!(interpolate("{not a name} {minutes}", &params), "{not a name} 3");
    }
}
