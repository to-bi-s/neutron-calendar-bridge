//! Several Proton accounts: one bridge for each, with its own session, local copy, outbox, saved login and principal, in
//! <data>/accounts/<id>/, in your order (accounts.json). The app's settings are in <data>/config.json, an account's own in
//! its folder.
//!
//! A new account is signed in apart ("pending") and joins the list once Proton took the login, before its first sync.
//!
//! Upstream: src/main/accounts.ts.

use std::{fs, path::{Path, PathBuf}, sync::{Arc, Mutex, MutexGuard, Weak}};

use futures_util::{FutureExt, future::{BoxFuture, Shared, join_all}};
use serde_json::{Map, Value as Json, json};

use crate::{
    bridge::{AccountOptions, Bridge, HOST, Host, Options, PROFILE_IDENTIFIER, Siblings},
    config::{ACCOUNT_KEYS, ConfigFile, ConfigStore, Scope},
    files::write_private,
    keychain::SafeStorage,
    menu::MenuState,
    proton::{Error, Ping, Proton, Result},
    secrets::SecretStore,
    server,
};

const FILE: &str = "accounts.json";
/// The last list written: gives the order when the list itself is lost.
const BACKUP: &str = "accounts.json.bak";
const DIR: &str = "accounts";

/// What each account's bridge is made with.
pub trait Parts: Send + Sync {
    fn storage(&self) -> Box<dyn SafeStorage>;
    /// For the account with this ID, whose data is in `dir`.
    fn proton(&self, id: &str, dir: &Path) -> Arc<dyn Proton>;
    fn ping(&self, id: &str) -> Arc<dyn Ping>;
}

#[derive(Clone)]
struct Account {
    id: String,
    dir: PathBuf,
    bridge: Arc<Bridge>,
    /// Its start is done.
    ready: Option<Shared<BoxFuture<'static, ()>>>,
}

impl Account {
    async fn ready(&self) {
        if let Some(ready) = self.ready.clone() {
            ready.await;
        }
    }

    fn start(&mut self) {
        let bridge = self.bridge.clone();
        let task = tokio::spawn(async move { bridge.initialize().await });
        self.ready = Some(async move { drop(task.await) }.boxed().shared());
    }
}

#[derive(Default)]
struct State {
    accounts: Vec<Account>,
    /// The one being signed in.
    pending: Option<Account>,
    /// "Add Account" was chosen: the sign-in page shows, with a way back.
    adding: bool,
    started: bool,
    /// The list is read: the menu shows the accounts from here on.
    loaded: bool,
}

pub struct AccountManager {
    me: Weak<AccountManager>,
    dir: PathBuf,
    pub settings: Arc<ConfigFile>,
    parts: Arc<dyn Parts>,
    host: Arc<dyn Host>,
    app_version: String,
    state: Mutex<State>,
}

/// What an account asks about the others.
struct Place {
    manager: Weak<AccountManager>,
    id: String,
}

impl Siblings for Place {
    fn account_name(&self) -> String {
        let label = self.manager.upgrade().and_then(|manager| manager.by_id(&self.id)).and_then(|bridge| bridge.account_label());
        label.map_or_else(|| "Proton".into(), |label| format!("Proton ({label})"))
    }

    fn label_for_notifications(&self) -> Option<String> {
        let manager = self.manager.upgrade()?;
        if manager.count() < 2 {
            return None;
        }
        manager.by_id(&self.id)?.account_label()
    }

    fn signed_in(&self) {
        if let Some(manager) = self.manager.upgrade() {
            manager.adopt(&self.id);
        }
    }
}

fn is_id(text: &str) -> bool {
    text.len() == 8 && text.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

impl AccountManager {
    pub fn new(dir: &Path, parts: Arc<dyn Parts>, host: Arc<dyn Host>, app_version: &str) -> Arc<Self> {
        Arc::new_cyclic(|me| AccountManager {
            me: me.clone(),
            dir: dir.into(),
            settings: Arc::new(ConfigFile::new(dir, Scope::Shared)),
            parts,
            host,
            app_version: app_version.into(),
            state: Mutex::default(),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    // ── The list ───────────────────────────────────────────────────────────────

    /// `None`: no such file, or it cannot be read.
    fn read_list(&self, file: &str) -> Option<Vec<String>> {
        let list: Json = serde_json::from_str(&fs::read_to_string(self.dir.join(file)).ok()?).ok()?;
        let mut ids: Vec<String> = Vec::new();
        for id in list["accounts"].as_array().into_iter().flatten().filter_map(|entry| entry["id"].as_str()).filter(|id| is_id(id)) {
            if !ids.iter().any(|known| known == id) {
                ids.push(id.into());
            }
        }
        Some(ids)
    }

    fn write_list(&self) {
        let entries: Vec<Json> = self.state().accounts.iter().map(|account| json!({ "id": account.id })).collect();
        let text = serde_json::to_string_pretty(&json!({ "accounts": entries })).unwrap_or_default() + "\n";
        for file in [FILE, BACKUP] {
            if let Err(error) = write_private(&self.dir.join(file), &text) {
                log::error!("[accounts] {file} could not be written: {error}");
            }
        }
    }

    fn folder(&self, id: &str) -> PathBuf {
        self.dir.join(DIR).join(id)
    }

    fn build(&self, id: &str) -> Account {
        let dir = self.folder(id);
        if let Err(error) = crate::files::make_private_dir(&dir) {
            log::error!("[accounts] the folder of account {id} could not be made: {error}");
        }
        let bridge = Bridge::new(&dir, Options {
            config: ConfigStore::of_account(self.settings.clone(), &dir),
            storage: self.parts.storage(),
            proton: self.parts.proton(id, &dir),
            ping: self.parts.ping(id),
            host: self.host.clone(),
            account: Some(AccountOptions { id: id.into(), profile_identifier: format!("{PROFILE_IDENTIFIER}.{id}"), siblings: Arc::new(Place { manager: self.me.clone(), id: id.into() }) }),
            app_version: self.app_version.clone(),
        });
        Account { id: id.into(), dir, bridge, ready: None }
    }

    /// Reads the list and starts every account, and waits until each has signed in with its saved login and synced
    /// once (or could not).
    pub async fn initialize(&self) {
        self.load();
        let accounts = self.state().accounts.clone();
        join_all(accounts.iter().map(Account::ready)).await;
    }

    /// The first half of `initialize`, without the waiting: afterwards the accounts are known and starting, and can be
    /// shown as they are (2.0.0, for the window that comes at once). Once only; a second call does nothing.
    pub fn load(&self) {
        if std::mem::replace(&mut self.state().started, true) {
            return;
        }
        let exists = self.dir.join(FILE).exists();
        let ids = self.read_list(FILE).unwrap_or_else(|| match self.read_list(BACKUP) {
            Some(ids) => {
                log::warn!("[accounts] accounts.json {}: the order comes from accounts.json.bak", if exists { "could not be read" } else { "is missing" });
                ids
            }
            None => {
                if exists {
                    log::warn!("[accounts] accounts.json could not be read: the account folders are taken as they are");
                }
                Vec::new()
            }
        });
        let (ids, missing): (Vec<String>, Vec<String>) = ids.into_iter().partition(|id| self.folder(id).exists());
        for id in missing {
            log::warn!("[accounts] account {id} is listed but its folder is gone: dropped from the list");
        }
        let accounts: Vec<Account> = ids.iter().map(|id| self.build(id)).collect();
        {
            let mut state = self.state();
            (state.accounts, state.loaded) = (accounts, true);
        }
        self.sweep(&ids);
        self.write_list();
        self.state().accounts.iter_mut().for_each(Account::start);
        // (A listed account stays listed, signed in or not.)
    }

    /// Folders the list does not name: one with a saved login is an account (the list was lost); one without is a sign-in
    /// that never finished, and is removed.
    fn sweep(&self, listed: &[String]) {
        let mut names: Vec<String> = fs::read_dir(self.dir.join(DIR)).into_iter().flatten().flatten().filter_map(|entry| entry.file_name().into_string().ok()).collect();
        names.sort();
        for id in names.into_iter().filter(|name| is_id(name) && !listed.contains(name)) {
            let folder = self.folder(&id);
            let secrets = SecretStore::new(&folder, self.parts.storage());
            if secrets.is_unreadable() || secrets.credentials().is_some() {
                let account = self.build(&id);
                self.state().accounts.push(account);
                log::warn!("[accounts] account {id} was not in the list: taken back");
            } else {
                let _ = fs::remove_dir_all(&folder);
                log::info!("[accounts] folder {id} held no account (a sign-in that never finished): removed");
            }
        }
    }

    pub fn shutdown(&self) {
        let (accounts, pending) = {
            let state = self.state();
            (state.accounts.clone(), state.pending.clone())
        };
        accounts.iter().chain(&pending).for_each(|account| account.bridge.shutdown());
    }

    // ── Finding one ────────────────────────────────────────────────────────────

    pub fn is_loaded(&self) -> bool {
        self.state().loaded
    }

    pub fn list(&self) -> Vec<Arc<Bridge>> {
        self.state().accounts.iter().map(|account| account.bridge.clone()).collect()
    }

    pub fn count(&self) -> usize {
        self.state().accounts.len()
    }

    pub fn by_id(&self, id: &str) -> Option<Arc<Bridge>> {
        self.state().accounts.iter().find(|account| account.id == id).map(|account| account.bridge.clone())
    }

    pub fn by_username(&self, username: &str) -> Option<Arc<Bridge>> {
        self.list().into_iter().find(|bridge| bridge.caldav_login().is_some_and(|(name, _)| name == username))
    }

    /// Where the CalDAV server listens.
    pub fn listen_on(&self) -> (&'static str, u16) {
        (HOST, self.settings.load().caldav_port)
    }

    pub fn pending(&self) -> Option<Arc<Bridge>> {
        self.state().pending.as_ref().map(|account| account.bridge.clone())
    }

    /// An account; without an ID the one being signed in, else the first.
    pub fn account(&self, id: Option<&str>) -> Result<Arc<Bridge>> {
        match id {
            Some(id) => self.by_id(id).ok_or_else(|| Error::other(format!("Unknown account: {id}"))),
            None => Ok(self.pending().or_else(|| self.list().into_iter().next()).unwrap_or_else(|| self.ensure_pending().bridge)),
        }
    }

    /// Who the sign-in page talks to: an account that asks something, or the one being added, once its folder is ready.
    pub async fn signing_in(&self, id: Option<&str>) -> Result<Arc<Bridge>> {
        if id.is_some() {
            return self.account(id);
        }
        let pending = self.ensure_pending();
        pending.ready().await;
        Ok(pending.bridge)
    }

    // ── Adding and removing ────────────────────────────────────────────────────

    fn ensure_pending(&self) -> Account {
        if let Some(pending) = &self.state().pending {
            return pending.clone();
        }
        let mut account = self.build(&hex::encode(rand::random::<[u8; 4]>()));
        let mut state = self.state();
        if let Some(pending) = &state.pending {
            let _ = fs::remove_dir_all(&account.dir); // (somebody was faster)
            return pending.clone();
        }
        account.start();
        state.pending = Some(account.clone());
        account
    }

    pub fn is_adding(&self) -> bool {
        let state = self.state();
        state.adding && !state.accounts.is_empty()
    }

    /// The sign-in page for another account.
    pub fn add_account(&self) {
        self.state().adding = true;
        self.ensure_pending();
        self.host.changed();
    }

    /// Back from that page: nothing of the account was saved.
    pub async fn cancel_add(&self) {
        let pending = {
            let mut state = self.state();
            state.adding = false;
            state.pending.take()
        };
        if let Some(pending) = pending {
            self.discard(pending).await;
        }
        self.host.changed();
    }

    /// Proton took the login of the account being added: it gets its CalDAV user name and joins the list. (Its name is
    /// made from its ID, not its address: the path is in every log line.)
    fn adopt(&self, id: &str) {
        let count = {
            let mut state = self.state();
            let Some(account) = state.pending.take_if(|pending| pending.id == id) else { return }; // (one restored at the start)
            account.bridge.set_caldav_username(&format!("neutron-{id}"));
            state.adding = false;
            state.accounts.push(account);
            state.accounts.len()
        };
        self.write_list();
        log::info!("[accounts] account {id} added ({count} now)");
        self.host.changed();
    }

    async fn discard(&self, account: Account) {
        account.ready().await;
        account.bridge.sign_out().await; // (also ends a sign-in still running)
        account.bridge.shutdown();
        if let Err(error) = fs::remove_dir_all(&account.dir) {
            log::warn!("[accounts] could not remove the folder of account {}: {error}", account.id);
        }
    }

    /// Its session, local copy and saved login go; it stays in the list with its CalDAV password and settings.
    pub async fn sign_out(&self, id: &str) -> Result<()> {
        self.account(Some(id))?.sign_out().await;
        self.host.changed();
        Ok(())
    }

    /// Signed out, and gone with its folder.
    pub async fn remove(&self, id: &str) -> Result<()> {
        let (account, left) = {
            let mut state = self.state();
            let at = state.accounts.iter().position(|account| account.id == id).ok_or_else(|| Error::other(format!("Unknown account: {id}")))?;
            (state.accounts.remove(at), state.accounts.len())
        };
        self.write_list();
        self.discard(account).await;
        log::info!("[accounts] account {id} removed ({left} left)");
        self.host.changed();
        Ok(())
    }

    /// Every ID once, in the new order.
    pub fn set_order(&self, ids: &[String]) -> Result<()> {
        {
            let mut state = self.state();
            let mut left = state.accounts.clone();
            let ordered: Vec<Account> = ids.iter().filter_map(|id| left.iter().position(|account| account.id == *id).map(|at| left.remove(at))).collect();
            if ordered.len() != ids.len() || !left.is_empty() {
                return Err(Error::other("The order must name every account once"));
            }
            state.accounts = ordered;
        }
        self.write_list();
        self.host.changed();
        Ok(())
    }

    // ── All of them ────────────────────────────────────────────────────────────

    /// An account's own settings go to it (without an ID: the one being added); the app's to every account, so that each
    /// acts on them.
    pub fn change_settings(&self, wanted: &Json, id: Option<&str>) -> Result<()> {
        let (own, shared): (Map<String, Json>, Map<String, Json>) = wanted.as_object().cloned().unwrap_or_default().into_iter().partition(|(key, _)| ACCOUNT_KEYS.contains(&key.as_str()));
        if !own.is_empty() {
            self.account(id)?.change_settings(&Json::Object(own))?;
        }
        if !shared.is_empty() {
            let shared = Json::Object(shared);
            let accounts = self.list();
            if accounts.is_empty() {
                self.ensure_pending().bridge.change_settings(&shared)?;
            }
            for account in &accounts {
                account.change_settings(&shared)?; // (the first refuses for all)
            }
            if let Some(pending) = self.pending().filter(|_| !accounts.is_empty()) {
                let _ = pending.change_settings(&shared);
            }
        }
        Ok(())
    }

    /// Refresh Now, of one or all.
    pub async fn refresh(&self, id: Option<&str>) -> Result<()> {
        let accounts = match id {
            Some(_) => vec![self.account(id)?],
            None => self.list(),
        };
        join_all(accounts.iter().map(|account| account.scoped(account.refresh()))).await;
        Ok(())
    }

    pub fn woke_up(&self) {
        for account in self.list() {
            account.scoped_sync(|| account.woke_up());
        }
    }

    pub fn menu_state(&self) -> MenuState {
        MenuState { accounts: self.list().iter().map(|account| account.menu_state()).collect(), signing_in: self.pending().map(|account| account.menu_state()), update: None }
    }

    /// Everything the window shows.
    pub async fn view(&self) -> Result<Json> {
        let (none, adding) = {
            let state = self.state();
            (state.accounts.is_empty(), state.adding)
        };
        let signing_in = if none || adding { Some(self.ensure_pending()) } else { self.state().pending.clone() };
        let signing_in = match signing_in {
            Some(account) => {
                account.ready().await;
                Some(account.bridge.view()?)
            }
            None => None,
        };
        let accounts = self.list().iter().map(|account| account.view()).collect::<Result<Vec<_>>>()?;
        Ok(json!({ "accounts": accounts, "signingIn": signing_in, "addingAccount": self.is_adding() }))
    }
}

impl server::Accounts for AccountManager {
    fn list(&self) -> Vec<server::Account> {
        AccountManager::list(self).into_iter().map(|bridge| bridge as server::Account).collect()
    }
    fn by_username(&self, username: &str) -> Option<server::Account> {
        AccountManager::by_username(self, username).map(|bridge| bridge as server::Account)
    }
    fn any(&self) -> Option<server::Account> {
        self.account(None).ok().map(|bridge| bridge as server::Account)
    }
}
