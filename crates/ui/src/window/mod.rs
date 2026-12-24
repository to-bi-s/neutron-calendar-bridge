//! The window: what renderer.js did to the page (src/renderer/index.html), in Rust. The page stays as it is; this
//! code writes the same texts, classes and markup into the same elements, listens to the same events and asks the
//! app the same things.
//!
//! Upstream: src/renderer/renderer.js. Herbert, the Pro Version's unicorn, is not here (crate::pro has his hooks).

mod accounts;
mod calendars;
mod elements;
mod handlers;
mod markdown;
mod nav;
mod overview;
#[cfg(test)]
mod recorded;
mod render;
mod settings;
mod setup;
mod sign_in;
mod state;
mod theme;
mod util;

use crate::dom::{Short, every, query_all};

/// 1.0.6: the window follows the platform — an element marked data-platform="darwin" or "linux" stays only there
/// (Calendar.app and its Auto Setup are macOS; the Linux texts name Thunderbird and "your calendar app").
/// 1.0.8: "win32" too, and a mark may name several platforms ("linux win32": the texts Linux and Windows share).
fn apply_platform() {
    let platform = crate::api::platform();
    for element in query_all("[data-platform]") {
        if !element.data("platform").unwrap_or_default().split(util::is_space).any(|named| named == platform) {
            element.remove();
        }
    }
}

/// Draws the window anew from the app's state (Herbert's simple card has just been put up: pro.rs).
pub fn refresh() {
    render::request_render();
}

/// Opens one of the pages (a shortcut asked for it).
pub fn navigate(page: &str) {
    nav::navigate_from_app(page.into(), None);
}

/// Runs once the page has loaded: finds the elements, listens, and draws the window from the app's state.
pub fn start() {
    elements::find();
    // The listeners, in the order renderer.js registers them (where two listen to the same thing, the first one
    // registered hears it first).
    theme::listen();
    theme::listen_to_sidebar_resizer();
    handlers::listen_to_sign_in_and_accounts();
    calendars::listen();
    settings::listen_to_settings();
    settings::listen_to_updates();
    settings::listen_to_the_rest();
    handlers::listen_to_the_page();

    // Bootstrap
    util::run(async {
        apply_platform();
        nav::init();
        // The menu-bar menu (the status line, an account line, Info / Setup / Settings open a given page), the bridge
        // reporting a change, and the verification window being done.
        crate::api::listen(
            nav::navigate_from_app,
            render::request_render,
            || {
                util::run(async {
                    let _ = render::render_state().await;
                });
            },
            crate::pro::changed,
        );
        if render::render_state().await.is_ok() {
            every(15000, render::request_render);
        }
    });
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, path::Path};

    use regex::Regex;

    /// The sources of the window, as one text.
    fn sources() -> String {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/window");
        let mut all = String::new();
        for entry in std::fs::read_dir(folder).expect("sources").flatten() {
            if entry.path().extension().is_some_and(|extension| extension == "rs") {
                all.push_str(&std::fs::read_to_string(entry.path()).expect("a source"));
            }
        }
        all
    }

    /// Every text in `t!`, `tn!` and `translate`, and every text of the label tables, is in every catalog.
    #[test]
    fn every_text_is_translated() {
        let all = sources();
        let one = Regex::new(r#"\b(?:t!|translate)\(\s*"((?:[^"\\]|\\.)*)""#).expect("pattern");
        let two = Regex::new(r#"\btn!\(\s*"((?:[^"\\]|\\.)*)",\s*"((?:[^"\\]|\\.)*)""#).expect("pattern");
        let plain = |text: &str| text.replace("\\\"", "\"").replace("\\\\", "\\");
        let mut keys: Vec<String> = one.captures_iter(&all).map(|found| plain(&found[1])).collect();
        keys.extend(two.captures_iter(&all).map(|found| format!("{}|{}", plain(&found[1]), plain(&found[2]))));
        assert!(keys.len() > 150, "{} texts", keys.len());
        assert!(keys.iter().all(|key| !key.contains('\\')), "a text with an escape the test does not read");
        let labels: Vec<&str> = [super::accounts::labels(), super::calendars::labels(), super::overview::labels(), super::settings::labels()].concat();
        assert!(labels.len() > 45, "{} labels", labels.len());
        keys.extend(labels.iter().map(|label| label.to_string()));
        for language in ["de", "nl", "fr", "es", "it"] {
            let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../locales/{language}.json"));
            let catalog: HashMap<String, serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(file).expect("a catalog")).expect("a catalog of texts");
            let missing: Vec<&String> = keys.iter().filter(|key| !catalog.contains_key(*key)).collect();
            assert!(missing.is_empty(), "{language}: {missing:#?}");
        }
    }

    /// The label tables keep the entries of the JavaScript's (their texts are checked above).
    #[test]
    fn the_label_tables_are_complete() {
        assert_eq!(super::accounts::HEALTH_LABELS.len(), 5);
        assert_eq!(super::accounts::ACCOUNT_DOT_LABELS.len(), 7);
        assert_eq!(super::calendars::STATUS_LABELS.len(), 4);
        assert_eq!(super::overview::CALDAV_PHRASES.len(), 6);
        assert_eq!(super::overview::OUTCOME_LABELS.len(), 7);
    }
}
