//! Signing in: with the saved session, or with the password (SRP), a second factor and, where an account has one, the
//! mailbox password.
//!
//! Upstream: client/src/proton-calendar-api.ts (`initialize`, `authenticateDirect`, `completeSecondFactor`, `getUserData`).

use std::sync::Arc;

use serde_json::{Value as Json, json};

use super::{Account, Client, SecondFactorRequest, Session, human_verification, refusal};
use crate::{crypto::{AccountKeys, key_password, sign_in_proof, unlock_account}, error::{Error, Result}};

impl Client {
    /// Signs in (with the saved session while Proton accepts it) and opens the account's keys and its first calendar.
    pub async fn connect(&self) -> Result<()> {
        let saved = self.credentials.session.clone().filter(|session| !session.uid.is_empty() && !session.access_token.is_empty());
        let resuming = saved.is_some();
        if let Some(session) = saved {
            log::info!("[session] using the saved session");
            {
                let mut state = self.state();
                state.key_password = session.key_password.clone().filter(|password| !password.is_empty());
                state.password_mode = session.password_mode.filter(|&mode| mode != 0);
            }
            self.set_session(Some(session));
        } else {
            self.sign_in().await?;
        }

        let opened = self.open_account().await.and_then(|account| {
            if resuming && !is_account_of(&account, &self.credentials.username) {
                return Err(Error::Other("the saved session belongs to another account".into()));
            }
            Ok(account)
        });
        let mut resumed = resuming;
        let account = match opened {
            Ok(account) => account,
            // Not for a lost connection, a slow-down or trouble at Proton's end: the session may still be good.
            Err(error) if !resuming || error.is_server_trouble() || error.is_no_answer() || matches!(error, Error::RateLimited { .. } | Error::AppVersion(_)) => return Err(error),
            Err(error) if self.credentials.password.is_empty() => return Err(Error::SessionExpired(format!("Proton ended the session ({error}): sign in again."))),
            Err(error) => {
                log::info!("[session] the saved session cannot be used ({error}): signing in with the password");
                resumed = false;
                self.state().key_password = None;
                self.sign_in().await?;
                self.open_account().await?
            }
        };
        self.state().account = Some(Arc::new(account));
        if resumed {
            self.control.note(|stats| stats.resumed_session = true);
        }
        self.hand_over_session();

        let calendars = self.list_calendars().await?;
        let first = calendars.first().ok_or_else(|| Error::Other("No calendars found".into()))?;
        self.calendar(&first.id).await?;
        Ok(())
    }

    /// The plain sign-in of a third-party client. What the caller does something about keeps its kind.
    async fn sign_in(&self) -> Result<()> {
        self.sign_in_with_password().await.map_err(|error| match error {
            Error::Api { status, code, message } => Error::Api { status, code, message: format!("Proton sign-in failed: {message}") },
            Error::Other(message) => Error::Other(format!("Proton sign-in failed: {message}")),
            other => other,
        })
    }

    async fn sign_in_with_password(&self) -> Result<()> {
        let username = &self.credentials.username;
        let info = self.login_request("core/v4/auth/info", vec![], json!({ "Username": username, "Intent": "Proton" })).await?;
        let text = |field: &str| info.data[field].as_str().unwrap_or("");
        if info.status != 200 || text("SRPSession").is_empty() {
            return Err(refusal("Failed to get Proton auth info", &info));
        }
        let version = info.data["Version"].as_u64().and_then(|version| u8::try_from(version).ok()).unwrap_or(4);
        let account = Some(text("Username")).filter(|name| !name.is_empty()).unwrap_or(username);
        let proof = sign_in_proof(account, &self.credentials.password, version, text("Salt"), text("Modulus"), text("ServerEphemeral"))?;

        let verified = self.credentials.human_verification.iter().flat_map(|(token, kind)| [("x-pm-human-verification-token", token.clone()), ("x-pm-human-verification-token-type", kind.clone())]);
        let body = json!({ "Username": username, "ClientProof": proof.proof, "ClientEphemeral": proof.ephemeral, "SRPSession": text("SRPSession") });
        let answer = self.login_request("auth/v4", verified.collect(), body).await?;
        if answer.status != 200 {
            return Err(human_verification(&answer.data).unwrap_or_else(|| refusal("Proton authentication failed", &answer)));
        }
        if !proof.is_servers(answer.data["ServerProof"].as_str().unwrap_or("")) {
            return Err(Error::Other("Unexpected server proof from Proton auth".into()));
        }
        self.control.note(|stats| stats.sign_ins += 1);
        let text = |field: &str| answer.data[field].as_str().unwrap_or("").to_string();
        let session = Session { uid: text("UID"), access_token: text("AccessToken"), refresh_token: text("RefreshToken"), key_password: None, password_mode: None };
        self.state().password_mode = Some(answer.data["PasswordMode"].as_i64().filter(|&mode| mode != 0).unwrap_or(1));

        // Until the second factor is given, the session can do nothing else.
        let enabled = answer.data["2FA"]["Enabled"].as_i64().unwrap_or(0);
        if enabled != 0 {
            self.second_factor(&session, enabled & 1 != 0, enabled & 2 != 0).await?;
        }
        self.set_session(Some(session));
        Ok(())
    }

    /// Asks for an authenticator code until Proton takes one or the owner gives up. The code is never logged.
    async fn second_factor(&self, session: &Session, totp: bool, security_key: bool) -> Result<()> {
        let mut wrong = false;
        loop {
            let Some(code) = self.owner.second_factor(SecondFactorRequest { totp, security_key, wrong }).await else {
                let message = if wrong {
                    "The second factor was not accepted."
                } else if !totp && security_key {
                    "This account signs in with a security key only; the bridge cannot use one yet. Add an authenticator app in Proton (Settings → Account → Two-factor authentication) to sign in here."
                } else {
                    "This account asks for a second factor when signing in (an authenticator code or a security key)."
                };
                return Err(Error::TwoFactorRequired { totp, security_key, message: message.into() });
            };
            let code: String = code.split_whitespace().collect();
            let who = vec![("Authorization", format!("Bearer {}", session.access_token)), ("x-pm-uid", session.uid.clone())];
            let answer = self.login_request("core/v4/auth/2fa", who, json!({ "TwoFactorCode": code })).await?;
            if answer.status == 200 {
                return Ok(());
            }
            if answer.status != 422 && answer.data["Code"] != 8002 {
                return Err(refusal("Proton two-factor authentication failed", &answer));
            }
            log::warn!("[session] the second factor was refused");
            wrong = true;
        }
    }

    /// Reads the account and unlocks its keys: with the key password saved with the session, else with one derived
    /// from the password (or the mailbox password) and the primary key's salt.
    async fn open_account(&self) -> Result<Account> {
        let user = self.read("core/v4/users", "Failed to get user info").await?["User"].take();
        let Json::Array(addresses) = self.read("core/v4/addresses", "Failed to get addresses").await?["Addresses"].take() else {
            return Err(Error::Other("Failed to get addresses".into()));
        };
        let has_keys = user["Keys"].as_array().is_some_and(|keys| !keys.is_empty());
        let saved = self.state().key_password.clone();
        if let Some(password) = saved {
            let keys = unlock(&user, &addresses, &password).await?;
            if keys.user.is_empty() {
                return Err(Error::Other("the keys could not be unlocked with the saved key password (changed since?)".into()));
            }
            return Ok(Account { user, addresses, keys });
        }

        let salts = self.read("core/v4/keys/salts", "Failed to get key salts").await?;
        let salt = salts["KeySalts"].as_array().into_iter().flatten().find(|salt| salt["ID"] == user["Keys"][0]["ID"]).and_then(|salt| salt["KeySalt"].as_str()).filter(|salt| !salt.is_empty());
        let two_passwords = self.state().password_mode == Some(2);
        let mut wrong = false;
        loop {
            let raw = if two_passwords {
                self.owner.mailbox_password(wrong).await.ok_or_else(|| {
                    Error::MailboxPasswordRequired(if wrong { "The mailbox password was not accepted." } else { "This account has a separate mailbox password; it is needed to unlock the keys." }.into())
                })?
            } else {
                self.credentials.password.clone()
            };
            // Keys from before salts were introduced are locked with the password itself.
            let password = match salt {
                Some(salt) => key_password(&raw, salt)?,
                None => raw,
            };
            let keys = unlock(&user, &addresses, &password).await?;
            if !keys.user.is_empty() || !has_keys {
                self.state().key_password = Some(password);
                return Ok(Account { user, addresses, keys });
            }
            if !two_passwords {
                return Err(Error::Other("the keys could not be unlocked with the password".into()));
            }
            log::warn!("[session] the mailbox password did not unlock the keys");
            wrong = true;
        }
    }

    async fn read(&self, path: &str, what: &str) -> Result<Json> {
        let answer = self.send("GET", path, &[], None).await?;
        if answer.status == 200 { Ok(answer.data) } else { Err(refusal(what, &answer)) }
    }

    /// Reads the addresses and their keys again, after the feed reported a change. The known ones stay when it fails.
    pub async fn refresh_addresses(&self) -> bool {
        let (Ok(account), Some(password)) = (self.account(), self.state().key_password.clone()) else { return false };
        let refreshed = async {
            let Json::Array(addresses) = self.read("core/v4/addresses", "Failed to get addresses").await?["Addresses"].take() else {
                return Err(Error::Other("Failed to get addresses".into()));
            };
            let keys = unlock(&account.user, &addresses, &password).await?;
            Ok(Account { user: account.user.clone(), addresses, keys })
        };
        match refreshed.await {
            Ok(account) => {
                log::info!("[feed] addresses read again: {}", account.addresses.len());
                self.state().account = Some(Arc::new(account));
                true
            }
            Err(error) => {
                log::warn!("[feed] the addresses could not be read again ({error}); keeping the known ones");
                false
            }
        }
    }
}

/// Unlocking takes a moment of computing: not on the thread that serves the requests.
async fn unlock(user: &Json, addresses: &[Json], password: &str) -> Result<AccountKeys> {
    let (keys, addresses, password) = (user["Keys"].clone(), addresses.to_vec(), password.to_string());
    tokio::task::spawn_blocking(move || unlock_account(&keys, &addresses, &password)).await.map_err(|error| Error::Other(error.to_string()))
}

/// The account signed in is the one asked for: by its username, its address or one of its addresses.
fn is_account_of(account: &Account, username: &str) -> bool {
    let wanted = username.trim().to_lowercase();
    let names = [&account.user["Name"], &account.user["Email"]].into_iter().chain(account.addresses.iter().map(|address| &address["Email"]));
    names.filter_map(Json::as_str).filter(|name| !name.is_empty()).map(str::to_lowercase).any(|name| name == wanted || !wanted.contains('@') && name.split('@').next() == Some(&wanted))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_account_by_username_address_or_alias() {
        let account = Account { user: json!({ "Name": "tobi", "Email": "tobi@proton.test" }), addresses: vec![json!({ "Email": "tobi@proton.test" }), json!({ "Email": "tobi@pm.test" })], keys: AccountKeys::default() };
        for name in ["tobi", "TOBI@proton.test", "tobi@pm.test"] {
            assert!(is_account_of(&account, name), "{name}");
        }
        assert!(!is_account_of(&account, "tobi@custom.test"), "not an account whose username only equals the local part of the login");
    }
}
