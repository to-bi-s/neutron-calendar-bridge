//! Neutron Calendar Bridge without its window: the accounts, the encrypted local copy of their calendars, syncing with
//! Proton, the changes calendar apps make, and the CalDAV server they talk to.
//!
//! Every file names the 1.0.x source it follows ("Upstream"). docs/BEHAVIOUR.md says what it does.

pub mod accounts;
pub mod apps;
pub mod autostart;
pub mod bridge;
pub mod config;
pub mod digest;
pub mod files;
pub mod free_busy;
pub mod ics;
pub mod keychain;
pub mod logs;
pub mod menu;
pub mod mirror;
pub mod notices;
pub mod principals;
pub mod profile;
pub mod proton;
pub mod schedule;
pub mod secrets;
pub mod series;
pub mod server;
pub mod texts;
pub mod vtimezone;

/// Unix milliseconds.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}
