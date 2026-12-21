//! The local copy of Proton's calendars (mirror.db), which calendar apps are served from: SQLite, encrypted with a random
//! key kept with the saved login (SQLCipher 4). It is a copy: all of it can be fetched again, except the UIDs calendar apps
//! gave to events made there, and the changes waiting for Proton (the outbox).
//!
//! The file is 1.0.x's, both ways. Upstream: src/main/mirror-database.ts.

use std::{fs, io::Read, path::{Path, PathBuf}, sync::Mutex};

use indexmap::IndexMap;
use rusqlite::{Connection, ErrorCode, OptionalExtension, Row, ToSql, params, params_from_iter};
use serde::{Deserialize, Serialize};

use crate::{files::restrict, now_ms};

pub type R<T> = rusqlite::Result<T>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CalendarKind {
    #[default]
    Own,
    Shared,
    Subscribed,
    Holidays,
}

impl CalendarKind {
    fn name(self) -> &'static str {
        match self {
            CalendarKind::Own => "own",
            CalendarKind::Shared => "shared",
            CalendarKind::Subscribed => "subscribed",
            CalendarKind::Holidays => "holidays",
        }
    }

    fn named(name: Option<&str>) -> Self {
        [CalendarKind::Shared, CalendarKind::Subscribed, CalendarKind::Holidays].into_iter().find(|kind| Some(kind.name()) == name).unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarRecord {
    pub proton_calendar_id: String,
    /// Its place in CalDAV paths.
    pub slug: String,
    pub display_name: String,
    pub color: String,
    #[serde(default)]
    pub description: String,
    pub visible: bool,
    /// Gone from Proton.
    #[serde(default)]
    pub removed: bool,
    /// Changes whenever something in it does.
    pub ctag: String,
    #[serde(default)]
    pub last_polled_at: Option<i64>,
    #[serde(default)]
    pub last_synced_at: Option<i64>,
    /// Its events cannot be changed in Proton, and why.
    #[serde(default)]
    pub read_only: bool,
    #[serde(default)]
    pub read_only_reason: Option<String>,
    #[serde(default)]
    pub kind: CalendarKind,
    /// Where to go on in Proton's change feed; none until it was listed in full once.
    #[serde(default)]
    pub feed_cursor: Option<String>,
    #[serde(default)]
    pub full_synced_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventRecord {
    pub proton_event_id: String,
    pub proton_calendar_id: String,
    pub uid: String,
    pub href: String,
    pub etag: String,
    pub content_hash: String,
    pub serialized_ics: String,
    pub title: String,
    pub description: String,
    pub location: String,
    pub start_timestamp: i64,
    pub end_timestamp: i64,
    pub timezone: String,
    pub is_all_day: bool,
    pub modified_timestamp: i64,
    #[serde(default)]
    pub deleted: bool,
    pub last_synced_at: i64,
    /// Every Proton event in it, by its RECURRENCE-ID ("": the main one, or a single event).
    #[serde(default)]
    pub proton_event_ids: IndexMap<String, String>,
}

impl EventRecord {
    pub fn is_live(&self) -> bool {
        !self.deleted
    }

    /// The same, also for a row from before the column existed.
    pub fn event_ids(&self) -> IndexMap<String, String> {
        if self.proton_event_ids.is_empty() { IndexMap::from([(String::new(), self.proton_event_id.clone())]) } else { self.proton_event_ids.clone() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutboxKind {
    Put,
    Delete,
    /// A calendar's name, colour or description.
    Appearance,
}

/// What waits for Proton: a change a calendar app made while it could not be reached.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutboxItem {
    #[serde(default)]
    pub id: i64,
    pub created_at: i64,
    pub proton_calendar_id: String,
    pub slug: String,
    pub uid: String,
    pub kind: OutboxKind,
    pub resource_name: String,
    pub href: String,
    /// The event as the app sent it; for a calendar, its new properties as JSON.
    pub ics: Option<String>,
    pub notify_organizer: bool,
    /// The row as it was before the first change, as JSON (an event's, or the calendar's); absent: it was new.
    pub snapshot: Option<serde_json::Value>,
    #[serde(default)]
    pub attempts: i64,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub last_attempt_at: Option<i64>,
}

impl OutboxItem {
    pub fn event_before(&self) -> Option<EventRecord> {
        serde_json::from_value(self.snapshot.clone()?).ok()
    }
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    /// An unencrypted copy (from before 0.24) was converted in place.
    pub converted: bool,
    /// The key did not open the file, or it was damaged: set aside there, and a new one started.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaced_by: Option<String>,
    pub in_memory: bool,
    /// The unencrypted copy from before was damaged: deleted, and a new one started.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub discarded_damaged: bool,
}

/// How the copy is kept.
pub enum Keep<'a> {
    /// Encrypted with this key (64 hex digits).
    Encrypted(&'a str),
    /// Nothing on disk in this run.
    InMemory,
    /// For tests.
    Plain,
}

pub struct Mirror {
    path: PathBuf,
    db: Mutex<Option<Connection>>,
}

/// The files SQLite keeps beside a database.
const SIDE_FILES: [&str; 3] = ["-wal", "-shm", "-journal"];

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn remove_with_side_files(path: &Path) {
    for suffix in ["", SIDE_FILES[0], SIDE_FILES[1], SIDE_FILES[2]] {
        let _ = fs::remove_file(beside(path, suffix));
    }
}

/// Side files first: a journal must never lie next to another database, SQLite would roll it back into that one.
fn move_with_side_files(from: &Path, to: &Path) -> std::io::Result<()> {
    for suffix in [SIDE_FILES[0], SIDE_FILES[1], SIDE_FILES[2], ""] {
        if beside(from, suffix).exists() {
            fs::rename(beside(from, suffix), beside(to, suffix))?;
        }
    }
    Ok(())
}

fn is_unencrypted(path: &Path) -> bool {
    let mut header = [0; 16];
    fs::File::open(path).and_then(|mut file| file.read_exact(&mut header)).is_ok() && &header == b"SQLite format 3\0"
}

/// SQLCipher's raw key form, as the key is random and no password.
fn raw_key(key: &str) -> R<String> {
    if key.len() != 64 || !key.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(other("The local copy needs a 256-bit key (64 hex digits)."));
    }
    Ok(format!("'x''{key}'''"))
}

fn other(message: &str) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(message.into())
}

/// Trying again will not help: the file is damaged, or no database for this key.
fn is_lasting_damage(error: &rusqlite::Error) -> bool {
    matches!(error.sqlite_error_code(), Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase))
}

/// SQLCipher 4's settings, pinned: a later version with other defaults still opens the copy.
const CIPHER_SETTINGS: &str = "PRAGMA cipher_compatibility = 4;";

fn check(db: &Connection) -> R<bool> {
    db.query_row("PRAGMA quick_check(1)", [], |row| row.get::<_, String>(0)).map(|answer| answer == "ok")
}

/// Keys the open file; false for a wrong key and for a damaged file.
fn opens_with(db: &Connection, key: &str) -> R<bool> {
    // (a wrong key is handled here; SQLCipher need not print its errors)
    db.execute_batch(&format!("PRAGMA key = {key}; {CIPHER_SETTINGS} PRAGMA cipher_log_level = NONE;"))?;
    match check(db) {
        Err(error) if is_lasting_damage(&error) => Ok(false),
        answer => answer,
    }
}

const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS calendars (
        proton_calendar_id TEXT PRIMARY KEY, slug TEXT NOT NULL UNIQUE, display_name TEXT NOT NULL, color TEXT NOT NULL, description TEXT NOT NULL DEFAULT '',
        visible INTEGER NOT NULL DEFAULT 1, removed INTEGER NOT NULL DEFAULT 0, ctag TEXT NOT NULL, last_polled_at INTEGER, last_synced_at INTEGER
    );
    CREATE TABLE IF NOT EXISTS events (
        proton_event_id TEXT PRIMARY KEY, proton_calendar_id TEXT NOT NULL, uid TEXT NOT NULL, href TEXT NOT NULL UNIQUE, etag TEXT NOT NULL, content_hash TEXT NOT NULL,
        serialized_ics TEXT NOT NULL, title TEXT NOT NULL DEFAULT '', description TEXT NOT NULL DEFAULT '', location TEXT NOT NULL DEFAULT '', start_timestamp INTEGER NOT NULL,
        end_timestamp INTEGER NOT NULL, timezone TEXT NOT NULL DEFAULT 'UTC', is_all_day INTEGER NOT NULL DEFAULT 0, modified_timestamp INTEGER NOT NULL,
        deleted INTEGER NOT NULL DEFAULT 0, last_synced_at INTEGER NOT NULL, FOREIGN KEY (proton_calendar_id) REFERENCES calendars (proton_calendar_id)
    );
    CREATE UNIQUE INDEX IF NOT EXISTS idx_events_calendar_uid ON events(proton_calendar_id, uid);
    CREATE INDEX IF NOT EXISTS idx_events_calendar ON events(proton_calendar_id);
    CREATE TABLE IF NOT EXISTS outbox (
        id INTEGER PRIMARY KEY AUTOINCREMENT, created_at INTEGER NOT NULL, proton_calendar_id TEXT NOT NULL, slug TEXT NOT NULL, uid TEXT NOT NULL, kind TEXT NOT NULL,
        resource_name TEXT NOT NULL, href TEXT NOT NULL, ics TEXT, notify_organizer INTEGER NOT NULL DEFAULT 1, snapshot TEXT, attempts INTEGER NOT NULL DEFAULT 0,
        last_error TEXT, last_attempt_at INTEGER
    );
    CREATE UNIQUE INDEX IF NOT EXISTS idx_outbox_calendar_uid ON outbox(proton_calendar_id, uid);
";

/// Columns added over time, which an older copy lacks.
const LATER_COLUMNS: [(&str, &str, &str); 6] = [
    ("events", "proton_event_ids", "TEXT"),
    ("calendars", "read_only", "INTEGER NOT NULL DEFAULT 0"),
    ("calendars", "read_only_reason", "TEXT"),
    ("calendars", "kind", "TEXT"),
    ("calendars", "feed_cursor", "TEXT"),
    ("calendars", "full_synced_at", "INTEGER"),
];

fn create_schema(db: &Connection) -> R<()> {
    db.execute_batch(SCHEMA)?;
    for (table, column, kind) in LATER_COLUMNS {
        if db.query_row("SELECT 1 FROM pragma_table_info(?) WHERE name = ?", [table, column], |_| Ok(())).optional()?.is_none() {
            db.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind}"))?;
        }
    }
    Ok(())
}

fn calendar(row: &Row) -> R<CalendarRecord> {
    let filled = |name: &str| row.get::<_, Option<String>>(name).map(|text| text.filter(|text| !text.is_empty()));
    Ok(CalendarRecord {
        proton_calendar_id: row.get("proton_calendar_id")?,
        slug: row.get("slug")?,
        display_name: row.get("display_name")?,
        color: filled("color")?.unwrap_or_else(|| "#5865F2".into()),
        description: row.get("description")?,
        visible: row.get("visible")?,
        removed: row.get("removed")?,
        ctag: row.get("ctag")?,
        last_polled_at: row.get("last_polled_at")?,
        last_synced_at: row.get("last_synced_at")?,
        read_only: row.get("read_only")?,
        read_only_reason: filled("read_only_reason")?,
        kind: CalendarKind::named(row.get::<_, Option<String>>("kind")?.as_deref()),
        feed_cursor: filled("feed_cursor")?,
        full_synced_at: row.get("full_synced_at")?,
    })
}

fn event(row: &Row) -> R<EventRecord> {
    let proton_event_id: String = row.get("proton_event_id")?;
    let ids: Option<String> = row.get("proton_event_ids")?;
    Ok(EventRecord {
        proton_event_ids: ids.and_then(|ids| serde_json::from_str(&ids).ok()).unwrap_or_else(|| IndexMap::from([(String::new(), proton_event_id.clone())])),
        proton_event_id,
        proton_calendar_id: row.get("proton_calendar_id")?,
        uid: row.get("uid")?,
        href: row.get("href")?,
        etag: row.get("etag")?,
        content_hash: row.get("content_hash")?,
        serialized_ics: row.get("serialized_ics")?,
        title: row.get("title")?,
        description: row.get("description")?,
        location: row.get("location")?,
        start_timestamp: row.get("start_timestamp")?,
        end_timestamp: row.get("end_timestamp")?,
        timezone: row.get("timezone")?,
        is_all_day: row.get("is_all_day")?,
        modified_timestamp: row.get("modified_timestamp")?,
        deleted: row.get("deleted")?,
        last_synced_at: row.get("last_synced_at")?,
    })
}

fn outbox_item(row: &Row) -> R<OutboxItem> {
    let snapshot: Option<String> = row.get("snapshot")?;
    Ok(OutboxItem {
        id: row.get("id")?,
        created_at: row.get("created_at")?,
        proton_calendar_id: row.get("proton_calendar_id")?,
        slug: row.get("slug")?,
        uid: row.get("uid")?,
        kind: match row.get::<_, String>("kind")?.as_str() {
            "delete" => OutboxKind::Delete,
            "appearance" => OutboxKind::Appearance,
            _ => OutboxKind::Put,
        },
        resource_name: row.get("resource_name")?,
        href: row.get("href")?,
        ics: row.get("ics")?,
        notify_organizer: row.get("notify_organizer")?,
        snapshot: snapshot.and_then(|text| serde_json::from_str(&text).ok()),
        attempts: row.get("attempts")?,
        last_error: row.get("last_error")?,
        last_attempt_at: row.get("last_attempt_at")?,
    })
}

impl Mirror {
    pub fn new(dir: &Path) -> Self {
        let _ = fs::create_dir_all(dir);
        Mirror { path: dir.join("mirror.db"), db: Mutex::new(None) }
    }

    fn with<T>(&self, use_it: impl FnOnce(&Connection) -> R<T>) -> R<T> {
        let db = self.db.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        use_it(db.as_ref().ok_or_else(|| other("The local copy is not open yet."))?)
    }

    pub fn open(&self, keep: Keep) -> R<Opened> {
        let mut db = self.db.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut result = Opened { in_memory: matches!(keep, Keep::InMemory), ..Default::default() };
        if db.is_some() {
            return Ok(result);
        }
        let opened = match keep {
            Keep::InMemory => Connection::open_in_memory()?,
            Keep::Plain => Connection::open(&self.path)?,
            Keep::Encrypted(key) => self.open_encrypted(&raw_key(key)?, &mut result)?,
        };
        create_schema(&opened)?;
        if !result.in_memory {
            restrict(&self.path, 0o600);
        }
        *db = Some(opened);
        Ok(result)
    }

    fn open_encrypted(&self, key: &str, result: &mut Opened) -> R<Connection> {
        let moved = |outcome: std::io::Result<()>| outcome.map_err(|error| other(&error.to_string()));
        moved(self.finish_interrupted_conversion())?;
        if is_unencrypted(&self.path) {
            match self.convert(key) {
                Ok(()) => result.converted = true,
                // It is only a copy: deleted, and a new, encrypted one started.
                Err(error) if is_lasting_damage(&error) => {
                    remove_with_side_files(&self.path);
                    remove_with_side_files(&beside(&self.path, ".encrypting"));
                    result.discarded_damaged = true;
                }
                Err(error) => return Err(error), // e.g. the disk is full: the next start tries again
            }
        }
        let db = Connection::open(&self.path)?;
        if opens_with(&db, key)? {
            match create_schema(&db) {
                Ok(()) => return Ok(db),
                Err(error) if is_lasting_damage(&error) => {}
                Err(error) => return Err(error),
            }
        }
        // A key that does not fit (lost with the saved login), or a damaged file: set aside, a new copy started.
        drop(db);
        let aside = beside(&self.path, &format!(".unreadable-{}", now_ms()));
        self.forget_files_set_aside();
        moved(move_with_side_files(&self.path, &aside))?;
        result.replaced_by = Some(aside.to_string_lossy().into_owned());
        let db = Connection::open(&self.path)?;
        db.execute_batch(&format!("PRAGMA key = {key}; {CIPHER_SETTINGS}"))?;
        Ok(db)
    }

    /// Only the newest is kept: it holds next to nothing Proton does not have.
    fn forget_files_set_aside(&self) {
        let prefix = "mirror.db.unreadable-";
        for entry in self.path.parent().and_then(|dir| fs::read_dir(dir).ok()).into_iter().flatten().flatten() {
            if entry.file_name().to_string_lossy().starts_with(prefix) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    /// Exported into a new encrypted file, checked, then put in place; the unencrypted one is deleted. Interrupted, it is
    /// still there, and the next start converts it again.
    fn convert(&self, key: &str) -> R<()> {
        let encrypted = beside(&self.path, ".encrypting");
        remove_with_side_files(&encrypted);
        {
            let plain = Connection::open(&self.path)?;
            plain.execute_batch(&format!(
                "ATTACH DATABASE '{}' AS encrypted KEY {key}; PRAGMA encrypted.cipher_compatibility = 4; SELECT sqlcipher_export('encrypted'); DETACH DATABASE encrypted;",
                encrypted.to_string_lossy().replace('\'', "''")
            ))?;
        }
        {
            let db = Connection::open(&encrypted)?;
            db.execute_batch(&format!("PRAGMA key = {key}; {CIPHER_SETTINGS}"))?;
            if !check(&db)? {
                return Err(rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(11), Some("the converted copy failed its check".into())));
            }
        }
        let old = beside(&self.path, ".unencrypted");
        move_with_side_files(&self.path, &old).and_then(|()| move_with_side_files(&encrypted, &self.path)).map_err(|error| other(&error.to_string()))?;
        remove_with_side_files(&old);
        Ok(())
    }

    /// A conversion cut short: the unencrypted file goes back when the encrypted one is not in its place yet, and is
    /// deleted when it is. A half-written encrypted file is deleted either way.
    fn finish_interrupted_conversion(&self) -> std::io::Result<()> {
        let old = beside(&self.path, ".unencrypted");
        if old.exists() && !self.path.exists() {
            move_with_side_files(&old, &self.path)?;
        } else {
            remove_with_side_files(&old);
        }
        remove_with_side_files(&beside(&self.path, ".encrypting"));
        Ok(())
    }

    pub fn close(&self) {
        *self.db.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }

    fn run(&self, sql: &str, values: impl rusqlite::Params) -> R<usize> {
        self.with(|db| db.prepare_cached(sql)?.execute(values))
    }

    fn all<T>(&self, sql: &str, values: impl rusqlite::Params, read: fn(&Row) -> R<T>) -> R<Vec<T>> {
        self.with(|db| db.prepare_cached(sql)?.query_map(values, read)?.collect())
    }

    fn first<T>(&self, sql: &str, values: impl rusqlite::Params, read: fn(&Row) -> R<T>) -> R<Option<T>> {
        self.with(|db| db.prepare_cached(sql)?.query_row(values, read).optional())
    }

    #[cfg(feature = "suites")]
    pub fn exec(&self, sql: &str) -> R<()> {
        self.with(|db| db.execute_batch(sql))
    }

    // ── Calendars ──────────────────────────────────────────────────────────────

    pub fn upsert_calendar(&self, calendar: &CalendarRecord) -> R<()> {
        self.run(
            "INSERT INTO calendars (proton_calendar_id, slug, display_name, color, description, visible, removed, ctag, last_polled_at, last_synced_at, read_only, read_only_reason, kind)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(proton_calendar_id) DO UPDATE SET slug = excluded.slug, display_name = excluded.display_name, color = excluded.color, description = excluded.description,
                visible = excluded.visible, removed = excluded.removed, ctag = excluded.ctag, last_polled_at = excluded.last_polled_at, last_synced_at = excluded.last_synced_at,
                read_only = excluded.read_only, read_only_reason = excluded.read_only_reason, kind = excluded.kind",
            params![
                calendar.proton_calendar_id, calendar.slug, calendar.display_name, calendar.color, calendar.description, calendar.visible, calendar.removed, calendar.ctag, calendar.last_polled_at,
                calendar.last_synced_at, calendar.read_only, calendar.read_only_reason, calendar.kind.name()
            ],
        ).map(drop)
    }

    pub fn calendars(&self, with_removed: bool) -> R<Vec<CalendarRecord>> {
        self.all(if with_removed { "SELECT * FROM calendars ORDER BY display_name COLLATE NOCASE ASC" } else { "SELECT * FROM calendars WHERE removed = 0 ORDER BY display_name COLLATE NOCASE ASC" }, [], calendar)
    }

    pub fn calendar(&self, id: &str) -> R<Option<CalendarRecord>> {
        self.first("SELECT * FROM calendars WHERE proton_calendar_id = ?", [id], calendar)
    }

    pub fn calendar_by_slug(&self, slug: &str) -> R<Option<CalendarRecord>> {
        self.first("SELECT * FROM calendars WHERE slug = ? AND removed = 0", [slug], calendar)
    }

    /// Those not among `active` are gone from Proton.
    pub fn mark_missing_calendars_removed(&self, active: &[String]) -> R<()> {
        let marks = vec!["?"; active.len()].join(", ");
        let values = std::iter::once(now_ms().to_string()).chain(active.iter().cloned());
        self.run(&format!("UPDATE calendars SET removed = 1, ctag = ? WHERE proton_calendar_id NOT IN ({marks})"), params_from_iter(values)).map(drop)
    }

    /// A calendar's details, without what a sync of its events writes (it may be running). `changed`: calendar apps see
    /// something different now.
    pub fn update_calendar_details(&self, calendar: &CalendarRecord, changed: bool) -> R<()> {
        self.run(
            "UPDATE calendars SET slug = ?, display_name = ?, color = ?, description = ?, visible = ?, removed = 0, read_only = ?, read_only_reason = ?, kind = ?, ctag = CASE WHEN ? THEN ? ELSE ctag END
             WHERE proton_calendar_id = ?",
            params![
                calendar.slug, calendar.display_name, calendar.color, calendar.description, calendar.visible, calendar.read_only, calendar.read_only_reason, calendar.kind.name(), changed,
                now_ms().to_string(), calendar.proton_calendar_id
            ],
        ).map(drop)
    }

    /// Where the next look at the calendar's change feed starts; `listed_at`: when it was listed in full.
    pub fn set_calendar_feed(&self, id: &str, cursor: Option<&str>, listed_at: Option<i64>) -> R<()> {
        self.run("UPDATE calendars SET feed_cursor = COALESCE(?, feed_cursor), full_synced_at = COALESCE(?, full_synced_at) WHERE proton_calendar_id = ?", params![cursor, listed_at, id]).map(drop)
    }

    /// After a sync of its events.
    pub fn record_calendar_poll(&self, id: &str, changed: bool) -> R<()> {
        let now = now_ms();
        self.run("UPDATE calendars SET last_polled_at = ?1 WHERE proton_calendar_id = ?2", params![now, id])?;
        if changed { self.bump_calendar(id) } else { Ok(()) }
    }

    pub fn bump_calendar(&self, id: &str) -> R<()> {
        let now = now_ms();
        self.run("UPDATE calendars SET ctag = ?, last_synced_at = ? WHERE proton_calendar_id = ?", params![now.to_string(), now, id]).map(drop)
    }

    // ── Events ─────────────────────────────────────────────────────────────────

    pub fn upsert_event(&self, record: &EventRecord) -> R<()> {
        let ids = serde_json::to_string(&record.event_ids()).unwrap_or_default();
        self.run(
            "INSERT INTO events (proton_event_id, proton_calendar_id, uid, href, etag, content_hash, serialized_ics, title, description, location, start_timestamp, end_timestamp, timezone, is_all_day,
                modified_timestamp, deleted, last_synced_at, proton_event_ids)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(proton_event_id) DO UPDATE SET proton_calendar_id = excluded.proton_calendar_id, uid = excluded.uid, href = excluded.href, etag = excluded.etag,
                content_hash = excluded.content_hash, serialized_ics = excluded.serialized_ics, title = excluded.title, description = excluded.description, location = excluded.location,
                start_timestamp = excluded.start_timestamp, end_timestamp = excluded.end_timestamp, timezone = excluded.timezone, is_all_day = excluded.is_all_day,
                modified_timestamp = excluded.modified_timestamp, deleted = excluded.deleted, last_synced_at = excluded.last_synced_at, proton_event_ids = excluded.proton_event_ids",
            params![
                record.proton_event_id, record.proton_calendar_id, record.uid, record.href, record.etag, record.content_hash, record.serialized_ics, record.title, record.description, record.location,
                record.start_timestamp, record.end_timestamp, record.timezone, record.is_all_day, record.modified_timestamp, record.deleted, record.last_synced_at, ids
            ],
        ).map(drop)
    }

    pub fn events(&self, calendar_id: &str, with_deleted: bool) -> R<Vec<EventRecord>> {
        let sql = if with_deleted { "SELECT * FROM events WHERE proton_calendar_id = ? ORDER BY start_timestamp ASC" } else { "SELECT * FROM events WHERE proton_calendar_id = ? AND deleted = 0 ORDER BY start_timestamp ASC" };
        self.all(sql, [calendar_id], event)
    }

    pub fn event(&self, proton_event_id: &str) -> R<Option<EventRecord>> {
        self.first("SELECT * FROM events WHERE proton_event_id = ?", [proton_event_id], event)
    }

    pub fn event_by_uid(&self, calendar_id: &str, uid: &str) -> R<Option<EventRecord>> {
        self.first("SELECT * FROM events WHERE proton_calendar_id = ? AND uid = ?", [calendar_id, uid], event)
    }

    /// In any calendar.
    pub fn live_events_by_uid(&self, uid: &str) -> R<Vec<EventRecord>> {
        self.all("SELECT * FROM events WHERE uid = ? AND deleted = 0", [uid], event)
    }

    /// The row a Proton event belongs to: its own, or the series it is an occurrence of.
    pub fn event_with(&self, calendar_id: &str, proton_event_id: &str) -> R<Option<EventRecord>> {
        let quoted = serde_json::to_string(proton_event_id).unwrap_or_default();
        let like = quoted.trim_matches('"').replace('\\', r"\\").replace('%', r"\%").replace('_', r"\_");
        let rows = self.all(r"SELECT * FROM events WHERE proton_calendar_id = ? AND (proton_event_id = ? OR proton_event_ids LIKE ? ESCAPE '\')", [calendar_id, proton_event_id, &format!("%{like}%")], event)?;
        Ok(rows.into_iter().find(|row| row.proton_event_id == proton_event_id || row.proton_event_ids.values().any(|id| id == proton_event_id)))
    }

    pub fn mark_event_deleted(&self, proton_event_id: &str) -> R<usize> {
        self.run("UPDATE events SET deleted = 1, last_synced_at = ? WHERE proton_event_id = ? AND deleted = 0", params![now_ms(), proton_event_id])
    }

    pub fn remove_event_by_uid(&self, calendar_id: &str, uid: &str) -> R<()> {
        self.run("DELETE FROM events WHERE proton_calendar_id = ? AND uid = ?", [calendar_id, uid]).map(drop)
    }

    /// Those not among `active` are gone; how many there were.
    pub fn mark_missing_events_deleted(&self, calendar_id: &str, active: &[String]) -> R<usize> {
        let now = now_ms();
        let marks = vec!["?"; active.len()].join(", ");
        let values: Vec<&dyn ToSql> = [&now as &dyn ToSql, &calendar_id].into_iter().chain(active.iter().map(|id| id as &dyn ToSql)).collect();
        self.run(&format!("UPDATE events SET deleted = 1, last_synced_at = ? WHERE proton_calendar_id = ? AND deleted = 0 AND proton_event_id NOT IN ({marks})"), values.as_slice())
    }

    pub fn delete_events_of(&self, calendar_id: &str) -> R<usize> {
        self.run("DELETE FROM events WHERE proton_calendar_id = ?", [calendar_id])
    }

    pub fn clear(&self) -> R<()> {
        self.with(|db| db.execute_batch("DELETE FROM outbox; DELETE FROM events; DELETE FROM calendars;"))
    }

    // ── The outbox ─────────────────────────────────────────────────────────────

    pub fn outbox(&self) -> R<Vec<OutboxItem>> {
        self.all("SELECT * FROM outbox ORDER BY id ASC", [], outbox_item)
    }

    pub fn outbox_item(&self, calendar_id: &str, uid: &str) -> R<Option<OutboxItem>> {
        self.first("SELECT * FROM outbox WHERE proton_calendar_id = ? AND uid = ?", [calendar_id, uid], outbox_item)
    }

    /// Adds a waiting change, or replaces the one for the same event (which keeps its first snapshot).
    pub fn put_outbox_item(&self, item: &OutboxItem) -> R<()> {
        self.run(
            "INSERT INTO outbox (created_at, proton_calendar_id, slug, uid, kind, resource_name, href, ics, notify_organizer, snapshot) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(proton_calendar_id, uid) DO UPDATE SET kind = excluded.kind, resource_name = excluded.resource_name, href = excluded.href, ics = excluded.ics,
                notify_organizer = excluded.notify_organizer, attempts = 0, last_error = NULL, last_attempt_at = NULL",
            params![
                item.created_at, item.proton_calendar_id, item.slug, item.uid,
                match item.kind { OutboxKind::Put => "put", OutboxKind::Delete => "delete", OutboxKind::Appearance => "appearance" },
                item.resource_name, item.href, item.ics, item.notify_organizer, item.snapshot.as_ref().map(ToString::to_string)
            ],
        ).map(drop)
    }

    pub fn note_outbox_attempt(&self, id: i64, error: &str) -> R<()> {
        self.run("UPDATE outbox SET attempts = attempts + 1, last_error = ?, last_attempt_at = ? WHERE id = ?", params![error, now_ms(), id]).map(drop)
    }

    pub fn remove_outbox_item(&self, id: i64) -> R<()> {
        self.run("DELETE FROM outbox WHERE id = ?", [id]).map(drop)
    }
}
