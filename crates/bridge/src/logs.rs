//! bridge.log. Quiet unless "Detailed logging" is on: what is marked with `secret` (titles, subjects, calendar names, email
//! text, paths naming an event) is written as ‹private›, email addresses as ‹address 1a2b› (the same tag for the same
//! address until the next start), your home folder as ~. Lines about an account start with its tag, "[a:3f9a] ".
//!
//! Upstream: src/main/{private-log,account-context,log-files}.ts and main.ts `setupFileLogging`.

use std::{
    fs::{self, File, OpenOptions},
    future::Future,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, atomic::{AtomicI64, Ordering}},
};

use regex::Regex;
use sha2::{Digest, Sha256};

use crate::{files::restrict, now_ms};

const OPEN: char = '\u{1}';
const CLOSE: char = '\u{2}';
static MARKED: LazyLock<Regex> = LazyLock::new(|| Regex::new("\u{1}([^\u{1}\u{2}]*)\u{2}").expect("pattern"));
static ADDRESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z0-9.!#$%&'*+/=?^_`{|}~-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+").expect("pattern"));
static RUN_SALT: LazyLock<[u8; 16]> = LazyLock::new(rand::random);
/// Detailed logging is on until then (unix ms; 0 off, `FOREVER` until switched off).
static DETAILED_UNTIL: AtomicI64 = AtomicI64::new(0);
pub const FOREVER: i64 = i64::MAX;

/// Marks a private part of a log line: shown only with detailed logging.
pub fn secret(value: impl std::fmt::Display) -> String {
    format!("{OPEN}{}{CLOSE}", value.to_string().replace([OPEN, CLOSE], ""))
}

pub fn set_detailed_logging(until: i64) {
    DETAILED_UNTIL.store(until, Ordering::Relaxed);
}

pub fn is_detailed_logging() -> bool {
    is_detailed_logging_at(now_ms())
}

pub fn is_detailed_logging_at(now: i64) -> bool {
    now < DETAILED_UNTIL.load(Ordering::Relaxed)
}

fn address_tag(address: &str) -> String {
    let digest = Sha256::new().chain_update(*RUN_SALT).chain_update(address.to_lowercase()).finalize();
    format!("‹address {}›", &hex::encode(digest)[..4])
}

fn without_home(line: &str) -> String {
    static HOME: LazyLock<Option<String>> = LazyLock::new(|| std::env::home_dir().map(|home| home.to_string_lossy().into_owned()).filter(|home| home.len() > 1));
    let Some(home) = HOME.as_deref() else { return line.into() };
    let mut out = String::new();
    let mut rest = line;
    while let Some(at) = rest.find(home) {
        let after = &rest[at + home.len()..];
        out.push_str(&rest[..at]);
        out.push_str(if after.is_empty() || after.starts_with(|c: char| c == '/' || c == '\\' || c.is_whitespace()) { "~" } else { home });
        rest = after;
    }
    out + rest
}

/// A log line as it is written: private parts hidden, or with detailed logging only the marks removed.
pub fn log_line(line: &str, detailed: bool) -> String {
    if detailed {
        return line.replace([OPEN, CLOSE], "");
    }
    let quiet = MARKED.replace_all(line, "‹private›").replace([OPEN, CLOSE], "");
    without_home(&ADDRESS.replace_all(&quiet, |found: &regex::Captures| address_tag(&found[0])))
}

/// For notifications without details.
pub fn without_addresses(text: &str) -> String {
    ADDRESS.replace_all(text, "(address hidden)").into_owned()
}

/// The account the running code belongs to.
#[derive(Clone)]
pub struct AccountContext {
    pub id: String,
    /// The account's address, for the detailed log only.
    pub label: Arc<dyn Fn() -> Option<String> + Send + Sync>,
}

tokio::task_local! {
    static ACCOUNT: Option<AccountContext>;
}

pub fn account_tag(id: &str) -> String {
    format!("a:{}", id.get(..4).unwrap_or(id))
}

pub fn in_account<F: Future>(context: Option<AccountContext>, run: F) -> impl Future<Output = F::Output> {
    ACCOUNT.scope(context, run)
}

pub fn in_account_sync<T>(context: Option<AccountContext>, run: impl FnOnce() -> T) -> T {
    ACCOUNT.sync_scope(context, run)
}

pub fn log_prefix() -> String {
    ACCOUNT.try_with(|context| context.clone()).ok().flatten().map_or_else(String::new, |context| {
        let label = if is_detailed_logging() { (context.label)() } else { None };
        format!("[{}{}] ", account_tag(&context.id), label.map(|label| format!(" {label}")).unwrap_or_default())
    })
}

const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;
pub const LOG_FILE_NAMES: [&str; 2] = ["bridge.log", "bridge.log.1"];
/// Written once the logs from before 0.24 (with titles, addresses and email text) are gone.
const QUIET_MARKER: &str = ".quiet-logs";

pub fn delete_log_files(dir: &Path) {
    for name in LOG_FILE_NAMES {
        let _ = fs::remove_file(dir.join(name));
    }
}

/// The first start after an upgrade from before 0.24: the logs of then are deleted. True when there were some.
pub fn remove_old_logs_once(dir: &Path) -> std::io::Result<bool> {
    let marker = dir.join(QUIET_MARKER);
    if marker.exists() {
        return Ok(false);
    }
    let had_logs = LOG_FILE_NAMES.iter().any(|name| dir.join(name).exists());
    delete_log_files(dir);
    fs::write(&marker, "The logs from before 0.24 were deleted; bridge.log is quiet unless detailed logging is on.\n")?;
    restrict(&marker, 0o600);
    Ok(had_logs)
}

struct Open {
    file: File,
    written: u64,
}

/// The app's log: bridge.log (yours only; at 5 MB it becomes bridge.log.1) and the terminal.
pub struct LogFile {
    dir: PathBuf,
    open: Mutex<Option<Open>>,
}

impl LogFile {
    /// Starts logging into a folder; everything the bridge and the Proton library log goes there.
    pub fn install(dir: &Path) -> std::io::Result<&'static LogFile> {
        fs::create_dir_all(dir)?;
        restrict(dir, 0o700);
        let old_deleted = remove_old_logs_once(dir)?;
        let log: &'static LogFile = Box::leak(Box::new(LogFile { dir: dir.into(), open: Mutex::new(None) }));
        log.reopen();
        if log::set_logger(log).is_ok() {
            log::set_max_level(log::LevelFilter::Info);
        }
        if old_deleted {
            log::info!("[app] the logs from before 0.24 (with titles and addresses) were deleted");
        }
        Ok(log)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Open>> {
        self.open.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn opened(&self) -> Option<Open> {
        let path = self.dir.join(LOG_FILE_NAMES[0]);
        let size = || fs::metadata(&path).map_or(0, |about| about.len());
        if size() > MAX_LOG_BYTES {
            let _ = fs::rename(&path, self.dir.join(LOG_FILE_NAMES[1]));
        }
        let file = OpenOptions::new().create(true).append(true).open(&path).ok()?;
        restrict(&path, 0o600);
        Some(Open { file, written: size() })
    }

    fn reopen(&self) {
        *self.lock() = self.opened();
    }

    /// "Delete the Logs": both files removed, a new one started.
    pub fn delete(&self) {
        let mut open = self.lock();
        *open = None;
        delete_log_files(&self.dir);
        *open = self.opened();
    }

    fn write(&self, level: &str, text: &str) {
        let line = format!("{} {level:<5} {text}\n", proton_calendar::time::iso_string(now_ms()));
        let mut open = self.lock();
        let Some(current) = open.as_mut() else { return };
        if current.file.write_all(line.as_bytes()).is_err() {
            *open = None;
            return;
        }
        current.written += line.len() as u64;
        if current.written > MAX_LOG_BYTES {
            *open = None;
            *open = self.opened();
        }
    }
}

impl log::Log for LogFile {
    fn enabled(&self, about: &log::Metadata) -> bool {
        about.level() <= log::Level::Info && (about.target().starts_with("neutron") || about.target().starts_with("proton_calendar"))
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let text = format!("{}{}", log_prefix(), log_line(&record.args().to_string(), is_detailed_logging()));
        eprintln!("{text}");
        self.write(match record.level() {
            log::Level::Error => "ERROR",
            log::Level::Warn => "WARN",
            _ => "LOG",
        }, &text);
    }

    fn flush(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_parts_stay_private() {
        let line = format!("[sync] \"{}\" from anna@example.org in {}/x", secret("Zahnarzt"), std::env::home_dir().expect("home").display());
        let quiet = log_line(&line, false);
        assert!(quiet.starts_with("[sync] \"‹private›\" from ‹address ") && quiet.ends_with(" in ~/x"), "{quiet}");
        assert_eq!(log_line("a@b.org A@B.org", false).split(' ').collect::<Vec<_>>().chunks(2).map(<[_]>::concat).collect::<std::collections::HashSet<_>>().len(), 1, "one tag per address");
        assert!(log_line(&line, true).contains("\"Zahnarzt\" from anna@example.org"));
    }

    #[test]
    fn a_full_log_is_put_aside() {
        let dir = std::env::temp_dir().join(format!("neutron-log-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("folder");
        let log = LogFile { dir: dir.clone(), open: Mutex::new(None) };
        log.reopen();
        log.lock().as_mut().expect("open").written = MAX_LOG_BYTES;
        fs::write(dir.join("bridge.log"), vec![b'x'; MAX_LOG_BYTES as usize + 1]).expect("write");
        log.write("LOG", "one");
        log.write("WARN", "two");
        let now = fs::read_to_string(dir.join("bridge.log")).expect("log");
        assert!(now.contains(" WARN  two\n") && !now.contains("one") && dir.join("bridge.log.1").exists());
        log.delete();
        assert_eq!(fs::read_to_string(dir.join("bridge.log")).expect("log"), "");
        assert!(!dir.join("bridge.log.1").exists());
        fs::remove_dir_all(dir).expect("removed");
    }
}
