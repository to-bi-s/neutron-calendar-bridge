//! The bridge without a window, for trying calendar apps against it: a test account at the real Proton, with a data
//! folder, a Keychain name and a port of its own, so that an installed app is left alone.
//!
//!   BRIDGE_LIVE=1 cargo run --release -p neutron-bridge --features suites --example trial -- [protonGuest] [folder]
//!
//! It goes on with the account's seeded session and writes each renewal back (a session's renewal uses up the one
//! before). In the folder: login.txt and a profile for Calendar.app. It ends when a file "stop" appears there.

use std::{path::{Path, PathBuf}, sync::Arc, time::Duration};

use neutron_bridge::{
    accounts::{AccountManager, Parts},
    bridge::Host,
    files::write_private,
    keychain::{SafeStorage, system_storage},
    logs::LogFile,
    notices::Notice,
    proton::{Account, Ping, Proton, ProtonPing},
    secrets::{Credentials, SavedSession},
    server::Server,
};
use serde_json::{Value as Json, json};

const PORT: u16 = 33190;

struct Real(PathBuf);

impl Parts for Real {
    fn storage(&self) -> Box<dyn SafeStorage> {
        system_storage("neutron-calendar-bridge-dev", &self.0)
    }
    fn proton(&self, _id: &str, _dir: &Path) -> Arc<dyn Proton> {
        Arc::new(Account::default())
    }
    fn ping(&self, _id: &str) -> Arc<dyn Ping> {
        Arc::new(ProtonPing)
    }
}

struct Terminal;

impl Host for Terminal {
    fn notify(&self, notice: Notice) {
        log::info!("[notification] {}: {}", notice.title, neutron_bridge::logs::secret(notice.body));
    }
}

/// The accounts file with this role's newest session.
fn write_back(file: &Path, role: &str, session: &SavedSession) {
    let Some(mut accounts) = std::fs::read_to_string(file).ok().and_then(|text| serde_json::from_str::<Json>(&text).ok()) else { return };
    let mut newest = json!(session.session);
    if accounts[role]["session"]["RefreshToken"] == newest["RefreshToken"] || newest["RefreshToken"].is_null() {
        return;
    }
    newest["savedAt"] = proton_calendar::time::iso_string(neutron_bridge::now_ms()).into();
    accounts[role]["session"] = newest;
    if let Ok(text) = serde_json::to_string_pretty(&accounts) {
        match write_private(file, &(text + "\n")) {
            Ok(()) => eprintln!("[trial] the test account's newest session is saved"),
            Err(error) => eprintln!("[trial] the test account's session could not be saved: {error}"),
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os("BRIDGE_LIVE").is_none() {
        return Err("BRIDGE_LIVE=1 is needed: without it the library leaves out its request limits".into());
    }
    let role = std::env::args().nth(1).unwrap_or_else(|| "protonGuest".into());
    let dir = PathBuf::from(std::env::args().nth(2).unwrap_or_else(|| "target/trial".into()));
    let file = std::env::home_dir().ok_or("no home folder")?.join("github/.neutron-test-accounts.json");
    std::fs::create_dir_all(&dir)?;
    let stop = dir.join("stop");
    let _ = std::fs::remove_file(&stop);
    LogFile::install(&dir.join("logs"))?;

    let manager = AccountManager::new(&dir, Arc::new(Real(dir.clone())), Arc::new(Terminal), env!("CARGO_PKG_VERSION"));
    manager.settings.update(|config| config.caldav_port = PORT);
    let server = Server::new(manager.clone());
    server.start("127.0.0.1", PORT).await?;
    manager.initialize().await;
    if manager.list().first().is_none_or(|account| !account.is_signed_in()) {
        let accounts: Json = serde_json::from_str(&std::fs::read_to_string(&file)?)?;
        let username = accounts[&role]["username"].as_str().ok_or("no such test account")?.to_string();
        if !username.to_lowercase().contains("test") {
            return Err("this does not look like a test account".into());
        }
        let session = SavedSession { username: username.clone(), session: serde_json::from_value(accounts[&role]["session"].clone())?, identity: Some("own".into()) };
        let id = manager.list().first().and_then(|account| account.account_id().map(str::to_string));
        let account = manager.signing_in(id.as_deref()).await?;
        account.scoped(account.sign_in(Credentials { username, password: String::new() }, true, None, Some(session))).await?;
    }
    let account = manager.list().into_iter().next().ok_or("no account")?;
    let (username, password) = account.caldav_login().ok_or("no CalDAV login")?;
    write_private(&dir.join("login.txt"), &format!("http://127.0.0.1:{PORT}/principals/{username}/\nuser name: {username}\npassword: {password}\n"))?;
    write_private(&dir.join("Neutron Trial.mobileconfig"), &account.caldav_profile()?)?;
    eprintln!("[trial] ready on port {PORT}");
    while !stop.exists() {
        if let Some(session) = account.suite_secrets().session() {
            write_back(&file, &role, &session);
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    server.stop();
    if let Some(session) = account.suite_secrets().session() {
        write_back(&file, &role, &session);
    }
    manager.shutdown();
    eprintln!("[trial] stopped");
    Ok(())
}
