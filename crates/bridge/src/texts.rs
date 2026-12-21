//! The app's texts in its six languages. English is the source and the key; the others are catalogs in locales
//! (a missing translation falls back to English). `t!` fills `{name}` places, `tn!` picks the form for a count.
//!
//! Upstream: src/main/i18n.ts.

use std::{collections::HashMap, sync::{LazyLock, RwLock}};

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AppLanguage {
    pub code: &'static str,
    /// The language's own name.
    pub name: &'static str,
}

pub const APP_LANGUAGES: [AppLanguage; 6] = [
    AppLanguage { code: "en", name: "English" },
    AppLanguage { code: "de", name: "Deutsch" },
    AppLanguage { code: "nl", name: "Nederlands" },
    AppLanguage { code: "fr", name: "Français" },
    AppLanguage { code: "es", name: "Español" },
    AppLanguage { code: "it", name: "Italiano" },
];

pub type Catalog = HashMap<String, String>;

static CATALOGS: LazyLock<HashMap<&'static str, Catalog>> = LazyLock::new(|| {
    [
        ("de", include_str!("../../../locales/de.json")),
        ("nl", include_str!("../../../locales/nl.json")),
        ("fr", include_str!("../../../locales/fr.json")),
        ("es", include_str!("../../../locales/es.json")),
        ("it", include_str!("../../../locales/it.json")),
    ].into_iter().map(|(code, text)| (code, serde_json::from_str(text).unwrap_or_default())).collect()
});
static CURRENT: RwLock<&'static str> = RwLock::new("en");

fn known(code: &str) -> Option<&'static str> {
    APP_LANGUAGES.iter().map(|language| language.code).find(|known| *known == code)
}

pub fn is_app_language(code: &str) -> bool {
    known(code).is_some()
}

/// The system's language ("de-DE", "nl", "en_US") when it is one of ours, else English.
pub fn language_for_locale(locale: &str) -> &'static str {
    known(&locale.split(['-', '_']).next().unwrap_or("").to_lowercase()).unwrap_or("en")
}

/// The language a choice ("system" or a code) means right now.
pub fn resolve_language(choice: &str, system_locale: &str) -> &'static str {
    if matches!(choice, "" | "system") { language_for_locale(system_locale) } else { known(choice).unwrap_or("en") }
}

/// Switches the language of everything produced from now on.
pub fn set_language(code: &str) {
    *CURRENT.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = known(code).unwrap_or("en");
}

pub fn current_language() -> &'static str {
    *CURRENT.read().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The catalog of a language, for the window; none for English.
pub fn catalog_for(code: &str) -> Option<&'static Catalog> {
    CATALOGS.get(code)
}

pub fn interpolate(text: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let found = after.find('}').and_then(|close| Some((close, values.iter().find(|(name, _)| *name == &after[..close])?.1)));
        if let Some((close, value)) = found {
            out.push_str(value);
            rest = &after[close + 1..];
        } else {
            out.push('{');
            rest = after;
        }
    }
    out + rest
}

fn lookup(key: &str) -> Option<&'static str> {
    CATALOGS.get(current_language())?.get(key).map(String::as_str).filter(|text| !text.is_empty())
}

pub fn say(text: &str, values: &[(&str, &str)]) -> String {
    interpolate(lookup(text).unwrap_or(text), values)
}

/// The catalog's entry for a count is "one|other", and so is the key.
pub fn say_count(one: &str, other: &str, count: usize, values: &[(&str, &str)]) -> String {
    let translated = lookup(&format!("{one}|{other}"));
    let forms: Vec<&str> = translated.map_or_else(|| vec![one, other], |text| text.split('|').collect());
    let singular = count == 1 || count == 0 && current_language() == "fr";
    let count = count.to_string();
    let mut all = vec![("count", count.as_str())];
    all.extend_from_slice(values);
    interpolate(if singular { forms[0] } else { forms[forms.len() - 1] }, &all)
}

#[macro_export]
macro_rules! t {
    ($text:expr) => { $crate::texts::say($text, &[]) };
    ($text:expr, $($name:ident = $value:expr),+ $(,)?) => { $crate::texts::say($text, &[$((stringify!($name), &*$value.to_string())),+]) };
}

#[macro_export]
macro_rules! tn {
    ($one:expr, $other:expr, $count:expr) => { $crate::texts::say_count($one, $other, $count, &[]) };
    ($one:expr, $other:expr, $count:expr, $($name:ident = $value:expr),+ $(,)?) => { $crate::texts::say_count($one, $other, $count, &[$((stringify!($name), &*$value.to_string())),+]) };
}

#[cfg(test)]
mod tests {
    use regex::Regex;

    use super::*;

    /// Every text in `t!` and `tn!` is in every catalog. (Their own test is tests/i18n.test.ts.)
    #[test]
    fn every_text_is_translated() {
        fn sources(dir: &std::path::Path, out: &mut String) {
            for entry in std::fs::read_dir(dir).expect("sources").flatten() {
                if entry.path().is_dir() {
                    sources(&entry.path(), out);
                } else if entry.path().file_name().is_some_and(|name| name != "texts.rs") {
                    out.push_str(&std::fs::read_to_string(entry.path()).expect("a source"));
                }
            }
        }
        let mut all = String::new();
        sources(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
        let one = Regex::new(r#"\bt!\(\s*"((?:[^"\\]|\\.)*)""#).expect("pattern");
        let two = Regex::new(r#"\btn!\(\s*"((?:[^"\\]|\\.)*)",\s*"((?:[^"\\]|\\.)*)""#).expect("pattern");
        let plain = |text: &str| text.replace("\\\"", "\"").replace("\\\\", "\\");
        let mut keys: Vec<String> = one.captures_iter(&all).map(|found| plain(&found[1])).collect();
        keys.extend(two.captures_iter(&all).map(|found| format!("{}|{}", plain(&found[1]), plain(&found[2]))));
        assert!(keys.len() > 100, "{} texts", keys.len());
        for language in APP_LANGUAGES.iter().filter(|language| language.code != "en") {
            let catalog = catalog_for(language.code).expect("a catalog");
            let missing: Vec<&String> = keys.iter().filter(|key| !catalog.contains_key(*key)).collect();
            assert!(missing.is_empty(), "{}: {missing:#?}", language.code);
        }
    }
}
