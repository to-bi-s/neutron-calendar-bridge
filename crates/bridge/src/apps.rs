//! Which calendar app a CalDAV request comes from, by its User-Agent, and its name for messages. Nothing is kept of the
//! string itself. Inside a request, `current_app_name` names the app that asked; elsewhere it says "your calendar app".
//!
//! Upstream: src/main/caldav-client.ts.

use std::{future::Future, sync::LazyLock};

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::t;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AppKind {
    CalendarApp,
    Thunderbird,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarApp {
    pub kind: AppKind,
    /// For another app: the product its User-Agent names (BusyCal, Fantastical …), if any.
    pub name: Option<String>,
}

impl CalendarApp {
    pub fn of(user_agent: &str) -> Self {
        static APPLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:CalendarAgent|dataaccessd|accountsd|remindd|CoreDAV|iOS/|macOS/|Mac OS X/|CalendarFoundation|Calendar/)").expect("pattern"));
        static PRODUCT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([A-Za-z][A-Za-z0-9._-]*)/\d").expect("pattern"));
        // (no product of their own: browser engines, systems)
        const GENERIC: [&str; 15] = ["mozilla", "applewebkit", "gecko", "khtml", "safari", "version", "cfnetwork", "darwin", "macintosh", "intel", "mac", "os", "like", "rv", "thunderbird"];
        // First: its string names Mac OS X too.
        if user_agent.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '_').any(|word| word == "thunderbird") {
            return CalendarApp { kind: AppKind::Thunderbird, name: None };
        }
        if APPLE.is_match(user_agent) {
            return CalendarApp { kind: AppKind::CalendarApp, name: None };
        }
        let name = PRODUCT.captures_iter(user_agent).map(|found| found[1].to_string()).find(|name| name.len() >= 3 && !GENERIC.contains(&name.to_lowercase().as_str()));
        CalendarApp { kind: AppKind::Other, name: name.map(|name| name.chars().take(40).collect()) }
    }

    /// Calendar.app, Thunderbird, another app's own name; `None`: unknown.
    pub fn display_name(&self) -> Option<&str> {
        match self.kind {
            AppKind::CalendarApp => Some("Calendar.app"),
            AppKind::Thunderbird => Some("Thunderbird"),
            AppKind::Other => self.name.as_deref(),
        }
    }
}

tokio::task_local! {
    static APP: CalendarApp;
}

pub fn with_app<F: Future>(app: CalendarApp, run: F) -> impl Future<Output = F::Output> {
    APP.scope(app, run)
}

pub fn current_app() -> Option<CalendarApp> {
    APP.try_with(Clone::clone).ok()
}

pub fn current_app_name() -> String {
    current_app().and_then(|app| app.display_name().map(str::to_string)).unwrap_or_else(|| t!("your calendar app"))
}
