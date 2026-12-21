//! The key that encrypts the saved login, where Electron kept it, in Electron's format (`safeStorage`), so that nobody has
//! to sign in again after the upgrade and 1.0.x can still read what is written here:
//! - macOS: the Keychain item "neutron-calendar-bridge Safe Storage", AES-128-CBC ("v10");
//! - Linux: the desktop's password store (Secret Service), the same with one round ("v11");
//! - Windows: a key in `Local State` next to the app's data, wrapped for your Windows login (DPAPI), AES-256-GCM.

use std::path::Path;
#[cfg(not(windows))]
use std::sync::Mutex;

/// Encrypts texts for this user on this computer. `Err`: no key (the Keychain refused, no password store).
pub trait SafeStorage: Send + Sync {
    fn available(&self) -> bool;
    fn encrypt(&self, text: &str) -> Result<Vec<u8>, String>;
    fn decrypt(&self, data: &[u8]) -> Result<String, String>;
}

/// `app`: the name the key is filed under; `dir`: the app's data folder.
pub fn system_storage(app: &str, dir: &Path) -> Box<dyn SafeStorage> {
    #[cfg(windows)]
    return Box::new(windows::Dpapi::new(app, dir));
    #[cfg(not(windows))]
    {
        let _ = dir;
        Box::new(PasswordStore { app: app.into(), key: Mutex::new(None) })
    }
}

#[cfg(not(windows))]
struct PasswordStore {
    app: String,
    /// Asked for once: a refusal holds until the next start (the system would ask again and again).
    key: Mutex<Option<Result<[u8; 16], String>>>,
}

#[cfg(not(windows))]
impl PasswordStore {
    fn key(&self) -> Result<[u8; 16], String> {
        let mut key = self.key.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        key.get_or_insert_with(|| store::password(&self.app).map(|password| derived(&password, store::ROUNDS))).clone()
    }
}

#[cfg(not(windows))]
fn derived(password: &[u8], rounds: u32) -> [u8; 16] {
    pbkdf2::pbkdf2_hmac_array::<sha1::Sha1, 16>(password, b"saltysalt", rounds)
}

#[cfg(not(windows))]
const IV: [u8; 16] = [b' '; 16];

#[cfg(not(windows))]
impl SafeStorage for PasswordStore {
    fn available(&self) -> bool {
        self.key().is_ok()
    }

    fn encrypt(&self, text: &str) -> Result<Vec<u8>, String> {
        use aes::cipher::{BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};
        let body = cbc::Encryptor::<aes::Aes128>::new(&self.key()?.into(), &IV.into()).encrypt_padded_vec_mut::<Pkcs7>(text.as_bytes());
        Ok([store::PREFIX, &body].concat())
    }

    fn decrypt(&self, data: &[u8]) -> Result<String, String> {
        use aes::cipher::{BlockDecryptMut, KeyIvInit, block_padding::Pkcs7};
        let (prefix, body) = data.split_at_checked(3).ok_or("not an encrypted file")?;
        // (Chromium's fixed key, for a desktop without a password store)
        let key = if cfg!(target_os = "linux") && prefix == b"v10" { derived(b"peanuts", 1) } else { self.key()? };
        let plain = cbc::Decryptor::<aes::Aes128>::new(&key.into(), &IV.into()).decrypt_padded_vec_mut::<Pkcs7>(body).map_err(|_| "the key does not fit")?;
        String::from_utf8(plain).map_err(|_| "the key does not fit".into())
    }
}

#[cfg(not(windows))]
fn new_password() -> String {
    use base64::{Engine, engine::general_purpose::STANDARD};
    STANDARD.encode(rand::random::<[u8; 16]>())
}

#[cfg(target_os = "macos")]
mod store {
    use security_framework::passwords::{get_generic_password, set_generic_password};

    pub const PREFIX: &[u8] = b"v10";
    pub const ROUNDS: u32 = 1003;
    const NOT_FOUND: i32 = -25300;

    pub fn password(app: &str) -> Result<Vec<u8>, String> {
        let (service, account) = (format!("{app} Safe Storage"), format!("{app} Key"));
        match get_generic_password(&service, &account) {
            Ok(password) => Ok(password),
            Err(error) if error.code() == NOT_FOUND => {
                let password = super::new_password();
                set_generic_password(&service, &account, password.as_bytes()).map_err(|error| error.to_string())?;
                Ok(password.into_bytes())
            }
            Err(error) => Err(error.to_string()),
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod store {
    use std::collections::HashMap;

    use secret_service::{EncryptionType, SecretService};

    pub const PREFIX: &[u8] = b"v11";
    pub const ROUNDS: u32 = 1;
    const SCHEMA: &str = "chrome_libsecret_os_crypt_password_v2";

    /// (On a thread and runtime of its own: the caller may be inside another one.)
    pub fn password(app: &str) -> Result<Vec<u8>, String> {
        let app = app.to_string();
        let ask = move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|error| error.to_string())?;
            runtime.block_on(async {
                let service = SecretService::connect(EncryptionType::Dh).await.map_err(|error| error.to_string())?;
                let wanted = HashMap::from([("application", app.as_str())]);
                let found = service.search_items(wanted.clone()).await.map_err(|error| error.to_string())?;
                let item = found.unlocked.first().or(found.locked.first());
                if let Some(item) = item {
                    item.unlock().await.map_err(|error| error.to_string())?;
                    return item.get_secret().await.map_err(|error| error.to_string());
                }
                let collection = service.get_default_collection().await.map_err(|error| error.to_string())?;
                collection.unlock().await.map_err(|error| error.to_string())?;
                let password = super::new_password();
                let attributes = HashMap::from([("application", app.as_str()), ("xdg:schema", SCHEMA)]);
                collection.create_item("Chromium Safe Storage", attributes, password.as_bytes(), false, "text/plain").await.map_err(|error| error.to_string())?;
                Ok(password.into_bytes())
            })
        };
        std::thread::spawn(ask).join().map_err(|_| "the password store could not be asked".to_string())?
    }
}

#[cfg(windows)]
#[allow(unsafe_code)] // (two calls into Windows' own encryption, which has no safe wrapper we would trust more)
mod windows {
    use std::{fs, path::{Path, PathBuf}, sync::Mutex};

    use aes_gcm::{Aes256Gcm, KeyInit, aead::Aead};
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde_json::{Value, json};
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::{CRYPT_INTEGER_BLOB, CryptProtectData, CryptUnprotectData}};

    pub struct Dpapi {
        local_state: PathBuf,
        key: Mutex<Option<Vec<u8>>>,
    }

    fn converted(data: &[u8], protect: bool) -> Result<Vec<u8>, String> {
        let length = u32::try_from(data.len()).map_err(|error| error.to_string())?;
        let input = CRYPT_INTEGER_BLOB { cbData: length, pbData: data.as_ptr().cast_mut() };
        let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: `input` points to `data` for the whole call; Windows fills `output` with memory it allocated, which is
        // copied and given back once.
        unsafe {
            let done = if protect {
                CryptProtectData(&input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0, &mut output)
            } else {
                CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0, &mut output)
            };
            if done == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let copy = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
            LocalFree(output.pbData.cast());
            Ok(copy)
        }
    }

    impl Dpapi {
        pub fn new(_app: &str, dir: &Path) -> Self {
            Dpapi { local_state: dir.join("Local State"), key: Mutex::new(None) }
        }

        fn key(&self) -> Result<Vec<u8>, String> {
            let mut known = self.key.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(key) = known.as_ref() {
                return Ok(key.clone());
            }
            let mut state: Value = fs::read(&self.local_state).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_else(|| json!({}));
            let key = match state["os_crypt"]["encrypted_key"].as_str() {
                Some(wrapped) => {
                    let wrapped = STANDARD.decode(wrapped).map_err(|error| error.to_string())?;
                    converted(wrapped.strip_prefix(b"DPAPI").ok_or("not a key of this kind")?, false)?
                }
                // (Electron writes it some time after its first start: there may be none yet)
                None => {
                    let key = rand::random::<[u8; 32]>().to_vec();
                    state["os_crypt"]["encrypted_key"] = STANDARD.encode([b"DPAPI".as_slice(), &converted(&key, true)?].concat()).into();
                    fs::write(&self.local_state, state.to_string()).map_err(|error| error.to_string())?;
                    key
                }
            };
            *known = Some(key.clone());
            Ok(key)
        }
    }

    impl super::SafeStorage for Dpapi {
        fn available(&self) -> bool {
            self.key().is_ok()
        }

        fn encrypt(&self, text: &str) -> Result<Vec<u8>, String> {
            let cipher = Aes256Gcm::new_from_slice(&self.key()?).map_err(|error| error.to_string())?;
            let nonce: [u8; 12] = rand::random();
            let body = cipher.encrypt(&nonce.into(), text.as_bytes()).map_err(|error| error.to_string())?;
            Ok([b"v10".as_slice(), &nonce, &body].concat())
        }

        fn decrypt(&self, data: &[u8]) -> Result<String, String> {
            let cipher = Aes256Gcm::new_from_slice(&self.key()?).map_err(|error| error.to_string())?;
            let (nonce, body) = data.strip_prefix(b"v10").and_then(|rest| rest.split_at_checked(12)).ok_or("not an encrypted file")?;
            String::from_utf8(cipher.decrypt(nonce.into(), body).map_err(|_| "the key does not fit")?).map_err(|_| "the key does not fit".into())
        }
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn electrons_format() {
        let storage = PasswordStore { app: "test".into(), key: Mutex::new(Some(Ok(derived(b"cGVhbnV0cw==", store::ROUNDS)))) };
        let sealed = storage.encrypt("{\"a\":\"ü\"}").expect("encrypted");
        assert!(sealed.starts_with(store::PREFIX) && (sealed.len() - 3).is_multiple_of(16));
        assert_eq!(storage.decrypt(&sealed).expect("decrypted"), "{\"a\":\"ü\"}");
        let other = PasswordStore { app: "test".into(), key: Mutex::new(Some(Ok(derived(b"other", store::ROUNDS)))) };
        assert!(other.decrypt(&sealed).is_err(), "another key");
        let refused = PasswordStore { app: "test".into(), key: Mutex::new(Some(Err("denied".into()))) };
        assert!(!refused.available() && refused.encrypt("x").is_err());
    }
}
