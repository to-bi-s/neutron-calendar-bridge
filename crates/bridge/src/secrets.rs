//! secrets.json: the saved Proton login and session, the local CalDAV password and the key of the local copy, encrypted
//! for this user (keychain.rs).
//!
//! A file that exists but cannot be read (macOS did not let the app use its Keychain item) is never written over: what is
//! needed to run is kept in memory, so "Always Allow" at the next start brings everything back. Only signing in or out
//! replaces it, once the new one could be encrypted, and the old file is kept aside. Plain text is the last resort on a
//! Linux desktop without a password store, never elsewhere.
//!
//! Upstream: src/main/secret-store.ts.

use std::{fs, path::{Path, PathBuf}, sync::Mutex};

use base64::{Engine, engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD}};
use proton_calendar::Session;
use serde::{Deserialize, Serialize};

use crate::{files::{restrict, write_private}, keychain::SafeStorage, now_ms};

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credentials {
    pub username: String,
    /// Empty since 0.45: Proton asks for a CAPTCHA with it anyway, so only the session is kept.
    #[serde(default)]
    pub password: String,
}

/// Proton's session, to go on with at the next start.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSession {
    #[serde(default)]
    pub username: String,
    #[serde(flatten)]
    pub session: Session,
    /// "own": opened under the app's own identity (since 0.50 the only kind that is resumed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Payload {
    #[serde(skip_serializing_if = "Option::is_none")]
    proton_credentials: Option<Credentials>,
    #[serde(skip_serializing_if = "Option::is_none")]
    local_caldav_password: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    proton_session: Option<SavedSession>,
    /// 64 hex digits.
    #[serde(skip_serializing_if = "Option::is_none")]
    mirror_key: Option<String>,
}

#[derive(Default)]
struct State {
    /// What the file holds (read once), and what was saved since.
    payload: Option<Payload>,
    unreadable: bool,
    was_encrypted: bool,
    /// The local copy's key was made in this run and could not be saved.
    mirror_key_unsaved: bool,
}

pub struct SecretStore {
    path: PathBuf,
    storage: Box<dyn SafeStorage>,
    allow_plain_text: bool,
    state: Mutex<State>,
}

impl SecretStore {
    pub fn new(dir: &Path, storage: Box<dyn SafeStorage>) -> Self {
        Self::with_plain_text(dir, storage, cfg!(target_os = "linux"))
    }

    pub fn with_plain_text(dir: &Path, storage: Box<dyn SafeStorage>, allow_plain_text: bool) -> Self {
        let _ = fs::create_dir_all(dir);
        let path = dir.join("secrets.json");
        restrict(&path, 0o600);
        SecretStore { path, storage, allow_plain_text, state: Mutex::default() }
    }

    fn loaded<T>(&self, use_it: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.payload.is_none() {
            let read = self.read(&mut state);
            state.unreadable |= read.is_err();
            state.payload = Some(read.unwrap_or_else(|reason| {
                log::warn!("[secret-store] Failed to read secrets file: {reason}");
                Payload::default()
            }));
        }
        use_it(&mut state)
    }

    fn read(&self, state: &mut State) -> Result<Payload, String> {
        if !self.path.exists() {
            return Ok(Payload::default());
        }
        let raw = fs::read_to_string(&self.path).map_err(|error| error.to_string())?;
        let raw = raw.trim();
        let text = if raw.starts_with('{') {
            raw.to_string()
        } else {
            state.was_encrypted = true;
            if !self.storage.available() {
                return Err("its key cannot be had".into());
            }
            self.storage.decrypt(&STANDARD.decode(raw).map_err(|error| error.to_string())?)?
        };
        // (without the text: a parser's message could quote it)
        serde_json::from_str(&text).map_err(|error| format!("not as expected (line {}, column {})", error.line(), error.column()))
    }

    /// The saved login exists but cannot be read: the window says what to do.
    pub fn is_unreadable(&self) -> bool {
        self.loaded(|state| state.unreadable)
    }

    /// Saves a change. `replaces_unreadable`: signing in or out may replace a file that cannot be read. Encrypted first:
    /// when that fails, nothing on disk changes. True when it is on disk.
    fn save(&self, replaces_unreadable: bool, change: impl FnOnce(&mut Payload)) -> bool {
        self.loaded(|state| {
            let payload = state.payload.get_or_insert_default();
            change(payload);
            let payload = payload.clone();
            let unreadable = state.unreadable && self.path.exists();
            if unreadable && !replaces_unreadable {
                log::warn!("[secret-store] the saved login cannot be read (Keychain access?): it is left as it is; the new values are kept until the app quits");
                return false;
            }
            let empty = payload.proton_credentials.is_none() && payload.local_caldav_password.is_none() && payload.proton_session.is_none() && payload.mirror_key.is_none();
            let mut contents = None;
            if !empty {
                let text = serde_json::to_string_pretty(&payload).unwrap_or_default() + "\n";
                if self.storage.available() {
                    match self.storage.encrypt(&text) {
                        Ok(sealed) => {
                            contents = Some(STANDARD.encode(sealed));
                            state.was_encrypted = true;
                        }
                        Err(error) => log::warn!("[secret-store] encryption failed: {error}"),
                    }
                }
                if contents.is_none() {
                    if state.was_encrypted || unreadable || !self.allow_plain_text {
                        log::warn!("[secret-store] encryption is not available (Keychain access?): the login is not saved, only kept until the app quits");
                        return false;
                    }
                    contents = Some(text);
                }
            }
            if unreadable {
                let aside = self.path.with_file_name(format!("secrets.json.unreadable-{}", now_ms()));
                let _ = fs::rename(&self.path, &aside);
                log::warn!("[secret-store] the saved login could not be read (Keychain access?); the file is kept as {}", aside.display());
            }
            state.unreadable = false;
            match contents {
                None => {
                    let _ = fs::remove_file(&self.path);
                    true
                }
                Some(contents) => write_private(&self.path, &contents).inspect_err(|error| log::warn!("[secret-store] the login could not be saved: {error}")).is_ok(),
            }
        })
    }

    pub fn credentials(&self) -> Option<Credentials> {
        self.loaded(|state| state.payload.clone()?.proton_credentials)
    }

    /// Signing out (`None`) forgets the session too.
    pub fn set_credentials(&self, credentials: Option<Credentials>) {
        self.save(true, |payload| {
            if credentials.is_none() {
                payload.proton_session = None;
            }
            payload.proton_credentials = credentials;
        });
    }

    pub fn session(&self) -> Option<SavedSession> {
        self.loaded(|state| state.payload.clone()?.proton_session)
    }

    /// After signing in and after each renewal (the one before is used up).
    pub fn set_session(&self, session: Option<SavedSession>) {
        self.save(false, |payload| payload.proton_session = session);
    }

    pub fn caldav_password(&self) -> Option<String> {
        self.loaded(|state| state.payload.clone()?.local_caldav_password).filter(|password| !password.is_empty())
    }

    pub fn ensure_caldav_password(&self, old: Option<String>) -> String {
        self.caldav_password().unwrap_or_else(|| {
            let password = old.unwrap_or_else(|| URL_SAFE_NO_PAD.encode(rand::random::<[u8; 18]>()));
            self.save(false, |payload| payload.local_caldav_password = Some(password.clone()));
            password
        })
    }

    /// The key of the local copy, made once, and whether it is on disk: one that is not must not encrypt a file meant to
    /// outlive this run.
    pub fn ensure_mirror_key(&self) -> (String, bool) {
        if let Some(key) = self.loaded(|state| state.payload.clone()?.mirror_key) {
            return (key, self.loaded(|state| !state.mirror_key_unsaved && !state.unreadable));
        }
        let key = hex::encode(rand::random::<[u8; 32]>());
        let saved = self.save(false, |payload| payload.mirror_key = Some(key.clone()));
        self.loaded(|state| state.mirror_key_unsaved = !saved);
        (key, saved)
    }
}
