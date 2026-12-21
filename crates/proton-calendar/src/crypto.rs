//! The only place that speaks to Proton's crypto crates. Everything here answers with a verdict that cannot be
//! overlooked: the crate's own `is_verified()` always says yes in its Rust version (found in phase 0), so it is
//! forbidden by clippy.toml and not offered here.
//!
//! Upstream: @proton/shared/lib/calendar/crypto/{decrypt,helpers}.ts, crypto/keys/{helpers,calendarKeys}.ts,
//! keys/getDecrypted{User,Address}Keys.ts (WebClients 01c27d31ba).

use std::{collections::HashMap, fmt, ops::Deref, sync::Arc};

use aes_gcm::{Aes256Gcm, KeyInit, aead::{Aead, Payload}};

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use proton_crypto::{
    crypto::{
        AccessKeyInfo, ArmorerSync, DataEncoding, Decryptor, DecryptorSync, Encryptor, EncryptorSync, KeyGenerator, KeyGeneratorAlgorithm, KeyGeneratorSync, PGPProviderSync, SessionKeyAlgorithm, Signer, SignerSync,
        UnixTimestamp, VerifiedData, Verifier, VerifierSync,
    },
    new_pgp_provider, new_srp_provider,
    srp::{HashedPassword, SRPProvider},
};
use proton_crypto_account::{
    keys::{AddressKeys, LockedKey, UserKeys},
    salts::KeySecret,
};
use serde_json::Value as Json;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CryptoError(pub String);

impl fmt::Display for CryptoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for CryptoError {}

type R<T> = Result<T, CryptoError>;
fn because(error: impl fmt::Display) -> CryptoError {
    CryptoError(error.to_string())
}

/// What a signature says about a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signature {
    Valid,
    /// Wrong, missing, made by another key or for another purpose.
    NotValid,
}

/// The key a part of an event is encrypted with.
#[derive(Clone)]
pub struct SessionKey {
    data: Vec<u8>,
    algorithm: SessionKeyAlgorithm,
}

impl SessionKey {
    pub fn generate() -> R<Self> {
        let pgp = new_pgp_provider();
        let key = pgp.session_key_generate(SessionKeyAlgorithm::Aes256).map_err(because)?;
        let (data, algorithm) = pgp.session_key_export(&key).map_err(because)?;
        Ok(SessionKey { data: data.as_ref().to_vec(), algorithm })
    }

    /// The key itself, for a recipient who gets it in the clear.
    pub fn raw(&self) -> String {
        BASE64.encode(&self.data)
    }

    /// Its name in Proton's API.
    pub fn algorithm(&self) -> &'static str {
        if self.algorithm == SessionKeyAlgorithm::Aes128 { "aes128" } else { "aes256" }
    }

    pub fn encrypt(&self, data: &[u8]) -> R<Vec<u8>> {
        let pgp = new_pgp_provider();
        let key = pgp.session_key_import(&self.data, self.algorithm).map_err(because)?;
        pgp.new_encryptor().with_session_key_ref(&key).encrypt_raw(data, DataEncoding::Bytes).map_err(because)
    }

    /// The key packet that opens with a password (Proton Meet).
    pub fn lock(&self, password: &str) -> R<Vec<u8>> {
        let pgp = new_pgp_provider();
        let key = pgp.session_key_import(&self.data, self.algorithm).map_err(because)?;
        pgp.new_encryptor().with_passphrase(password).encrypt_session_key(&key).map_err(because)
    }

    pub fn unlock(packet: &[u8], password: &str) -> R<Self> {
        let pgp = new_pgp_provider();
        let key = pgp.new_decryptor().with_passphrase(password).decrypt_session_key(packet).map_err(because)?;
        let (data, algorithm) = pgp.session_key_export(&key).map_err(because)?;
        Ok(SessionKey { data: data.as_ref().to_vec(), algorithm })
    }

    /// A meeting room's name, encrypted as Proton Meet does: AES-GCM with a key derived from this one, the nonce first.
    pub fn encrypt_meeting_name(&self, name: &str) -> R<Vec<u8>> {
        let mut key = [0u8; 32];
        hkdf::Hkdf::<sha2::Sha256>::new(Some(&[0u8; 32]), &self.data).expand(b"aeskey.link.meet.proton", &mut key).map_err(because)?;
        let nonce: [u8; 12] = rand::random();
        let secret = Aes256Gcm::new(&key.into()).encrypt(&nonce.into(), Payload { msg: name.as_bytes(), aad: b"metadata.meet.proton" }).map_err(because)?;
        Ok([&nonce[..], &secret].concat())
    }

    /// Decrypts data encrypted with this key. Signatures are not looked at.
    pub fn decrypt(&self, data: &[u8]) -> R<Vec<u8>> {
        let pgp = new_pgp_provider();
        let key = pgp.session_key_import(&self.data, self.algorithm).map_err(because)?;
        Ok(pgp.new_decryptor().with_session_key_ref(&key).decrypt(data, DataEncoding::Bytes).map_err(because)?.into_vec())
    }
}

/// A private key, unlocked. (Proton's crate does not name its key types, hence the trait object.)
#[derive(Clone)]
pub struct PrivateKey(Arc<dyn KeyOperations>);

impl fmt::Debug for PrivateKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PrivateKey(…)")
    }
}

trait KeyOperations: Send + Sync {
    fn session_key(&self, packet: &[u8]) -> R<SessionKey>;
    fn decrypt_message(&self, armored: &str) -> R<Vec<u8>>;
    fn verify(&self, data: &[u8], armored_signature: &str, context: Option<&str>) -> Signature;
    fn sign(&self, data: &[u8]) -> R<String>;
    fn sign_text(&self, text: &str) -> R<Vec<u8>>;
    fn encrypt_signed_text(&self, key: &SessionKey, text: &str) -> R<Vec<u8>>;
    fn encrypt_to_self(&self, text: &str, context: &str) -> R<String>;
    fn public(&self) -> PublicKey;
}

/// Somebody's public key (your own, or a recipient's).
#[derive(Clone)]
pub struct PublicKey(Arc<dyn PublicOperations>);

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PublicKey({})", self.fingerprint())
    }
}

trait PublicOperations: Send + Sync {
    fn packet(&self, key: &SessionKey) -> R<Vec<u8>>;
    fn verify_text(&self, text: &str, armored_signature: &str) -> Signature;
    fn fingerprint(&self) -> String;
    fn sha256_fingerprints(&self) -> Vec<String>;
    fn version(&self) -> u8;
    fn can_encrypt(&self) -> bool;
}

struct Public<P: PGPProviderSync> {
    pgp: P,
    key: P::PublicKey,
}

impl<P: PGPProviderSync> PublicOperations for Public<P> {
    fn packet(&self, key: &SessionKey) -> R<Vec<u8>> {
        let key = self.pgp.session_key_import(&key.data, key.algorithm).map_err(because)?;
        self.pgp.new_encryptor().with_encryption_key(&self.key).encrypt_session_key(&key).map_err(because)
    }

    fn verify_text(&self, text: &str, armored_signature: &str) -> Signature {
        let verify = |text: &str| self.pgp.new_verifier().with_verification_key(&self.key).verify_detached(text, armored_signature, DataEncoding::Armor).is_ok();
        if verify(text) { Signature::Valid } else { Signature::NotValid }
    }

    fn fingerprint(&self) -> String {
        self.key.key_fingerprint().to_string()
    }

    fn sha256_fingerprints(&self) -> Vec<String> {
        self.key.sha256_key_fingerprints().iter().map(ToString::to_string).collect()
    }

    fn version(&self) -> u8 {
        self.key.version()
    }

    fn can_encrypt(&self) -> bool {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
        self.key.can_encrypt(UnixTimestamp::new(now))
    }
}

impl PublicKey {
    pub fn armored(text: &str) -> R<Self> {
        Self::import(text.as_bytes(), DataEncoding::Armor)
    }

    pub fn binary(data: &[u8]) -> R<Self> {
        Self::import(data, DataEncoding::Bytes)
    }

    fn import(data: &[u8], encoding: DataEncoding) -> R<Self> {
        let pgp = new_pgp_provider();
        let key = pgp.public_key_import(data, encoding).map_err(because)?;
        Ok(PublicKey(Arc::new(Public { pgp, key })))
    }

    /// The session key, encrypted to this key.
    pub fn packet(&self, key: &SessionKey) -> R<Vec<u8>> {
        self.0.packet(key)
    }

    /// Whether a signature over a text is this key's; spaces at the end of its lines do not count.
    pub fn verify_text(&self, text: &str, signature: &str) -> Signature {
        self.0.verify_text(&without_trailing_spaces(text), signature)
    }

    pub fn fingerprint(&self) -> String {
        self.0.fingerprint()
    }

    pub fn sha256_fingerprints(&self) -> Vec<String> {
        self.0.sha256_fingerprints()
    }

    pub fn is_v6(&self) -> bool {
        self.0.version() == 6
    }

    /// Neither expired nor revoked, and made for encrypting.
    pub fn can_encrypt(&self) -> bool {
        self.0.can_encrypt()
    }
}

/// Texts are signed and encrypted in emails without the spaces at the end of their lines, as in Proton's apps.
fn without_trailing_spaces(text: &str) -> String {
    text.split('\n').map(|line| line.trim_end_matches([' ', '\t', '\r'])).collect::<Vec<_>>().join("\n")
}

impl PrivateKey {
    pub fn public(&self) -> PublicKey {
        self.0.public()
    }

    /// A detached signature over exactly these bytes, armored (the parts of an event).
    pub fn sign(&self, data: &[u8]) -> R<String> {
        self.0.sign(data)
    }

    /// A detached signature over a text, in which the kind of line end does not matter (email attachments).
    pub fn sign_text(&self, text: &str) -> R<Vec<u8>> {
        self.0.sign_text(&without_trailing_spaces(text))
    }

    /// An email's body: the text with its signature inside.
    pub fn encrypt_signed_text(&self, key: &SessionKey, text: &str) -> R<Vec<u8>> {
        self.0.encrypt_signed_text(key, &without_trailing_spaces(text))
    }

    /// For your own eyes: encrypted to and signed by this key, for one purpose.
    pub fn encrypt_to_self(&self, text: &str, context: &str) -> R<String> {
        self.0.encrypt_to_self(text, context)
    }
}

/// An email's attachment as text, encrypted.
pub fn encrypt_text(key: &SessionKey, text: &str) -> R<Vec<u8>> {
    let pgp = new_pgp_provider();
    let key = pgp.session_key_import(&key.data, key.algorithm).map_err(because)?;
    pgp.new_encryptor().with_session_key_ref(&key).with_utf8().encrypt_raw(without_trailing_spaces(text), DataEncoding::Bytes).map_err(because)
}

/// A key packet and what it opens, as one armored message.
pub fn armored_message(parts: &[&[u8]]) -> R<String> {
    String::from_utf8(new_pgp_provider().armorer().armor_message(parts.concat()).map_err(because)?).map_err(because)
}

/// A new calendar's key, locked with a new passphrase, and that passphrase encrypted to and signed by an address.
pub struct NewCalendarKey {
    pub private_key: String,
    pub key_packet: Vec<u8>,
    pub data_packet: Vec<u8>,
    pub signature: String,
}

pub fn new_calendar_key(address_key: &PrivateKey) -> R<NewCalendarKey> {
    let pgp = new_pgp_provider();
    let passphrase = BASE64.encode(rand::random::<[u8; 32]>());
    let key = pgp.new_key_generator().with_user_id("Calendar key", "").with_algorithm(KeyGeneratorAlgorithm::ECC).generate().map_err(because)?;
    let private_key = String::from_utf8(pgp.private_key_export(&key, &passphrase, DataEncoding::Armor).map_err(because)?.as_ref().to_vec()).map_err(because)?;
    let session = SessionKey::generate()?;
    Ok(NewCalendarKey { private_key, key_packet: address_key.public().packet(&session)?, data_packet: session.encrypt(passphrase.as_bytes())?, signature: address_key.sign(passphrase.as_bytes())? })
}

struct Key<P: PGPProviderSync> {
    pgp: P,
    private: P::PrivateKey,
    public: P::PublicKey,
}

impl<P: PGPProviderSync> KeyOperations for Key<P> {
    fn session_key(&self, packet: &[u8]) -> R<SessionKey> {
        let key = self.pgp.new_decryptor().with_decryption_key(&self.private).decrypt_session_key(packet).map_err(because)?;
        let (data, algorithm) = self.pgp.session_key_export(&key).map_err(because)?;
        Ok(SessionKey { data: data.as_ref().to_vec(), algorithm })
    }

    fn decrypt_message(&self, armored: &str) -> R<Vec<u8>> {
        Ok(self.pgp.new_decryptor().with_decryption_key(&self.private).decrypt(armored, DataEncoding::Armor).map_err(because)?.into_vec())
    }

    fn verify(&self, data: &[u8], armored_signature: &str, context: Option<&str>) -> Signature {
        let context = context.map(|context| self.pgp.new_verification_context(context.into(), true, UnixTimestamp::zero()));
        let mut verifier = self.pgp.new_verifier().with_verification_key(&self.public);
        if let Some(context) = &context {
            verifier = verifier.with_verification_context(context);
        }
        if verifier.verify_detached(data, armored_signature, DataEncoding::Armor).is_ok() { Signature::Valid } else { Signature::NotValid }
    }

    fn sign(&self, data: &[u8]) -> R<String> {
        String::from_utf8(self.pgp.new_signer().with_signing_key(&self.private).sign_detached(data, DataEncoding::Armor).map_err(because)?).map_err(because)
    }

    fn sign_text(&self, text: &str) -> R<Vec<u8>> {
        self.pgp.new_signer().with_signing_key(&self.private).with_utf8().sign_detached(text, DataEncoding::Bytes).map_err(because)
    }

    fn encrypt_signed_text(&self, key: &SessionKey, text: &str) -> R<Vec<u8>> {
        let key = self.pgp.session_key_import(&key.data, key.algorithm).map_err(because)?;
        self.pgp.new_encryptor().with_session_key_ref(&key).with_signing_key(&self.private).with_utf8().encrypt_raw(text, DataEncoding::Bytes).map_err(because)
    }

    fn encrypt_to_self(&self, text: &str, context: &str) -> R<String> {
        let context = self.pgp.new_signing_context(context.into(), true);
        let message = self.pgp.new_encryptor().with_encryption_key(&self.public).with_signing_key(&self.private).with_signing_context(&context).encrypt_raw(text, DataEncoding::Armor).map_err(because)?;
        String::from_utf8(message).map_err(because)
    }

    fn public(&self) -> PublicKey {
        PublicKey(Arc::new(Public { pgp: self.pgp.clone(), key: self.public.clone() }))
    }
}

/// Opens a private key with its passphrase.
pub fn import_key(armored: &str, passphrase: &[u8]) -> R<PrivateKey> {
    import_with(new_pgp_provider(), armored, passphrase)
}

fn import_with<P: PGPProviderSync>(pgp: P, armored: &str, passphrase: &[u8]) -> R<PrivateKey> {
    let private = pgp.private_key_import(armored, passphrase, DataEncoding::Armor).map_err(because)?;
    let public = pgp.private_key_to_public_key(&private).map_err(because)?;
    Ok(PrivateKey(Arc::new(Key { pgp, private, public })))
}

/// The session key in a key packet (base64), with whichever of the keys opens it.
pub fn open_session_key(packet: &str, keys: &[PrivateKey]) -> R<SessionKey> {
    let packet = BASE64.decode(packet).map_err(because)?;
    let mut last = CryptoError("no key to decrypt the session key with".into());
    for key in keys {
        match key.0.session_key(&packet) {
            Ok(session_key) => return Ok(session_key),
            Err(error) => last = CryptoError(format!("Error decrypting session key: {error}")),
        }
    }
    Err(last)
}

/// The passphrase of a calendar's keys: decrypted, and its signature must be one of the same address's keys.
pub fn open_passphrase(armored: &str, signature: &str, keys: &[PrivateKey]) -> R<Vec<u8>> {
    let mut last = CryptoError("no address key".into());
    for key in keys {
        match key.0.decrypt_message(armored) {
            Ok(passphrase) if keys.iter().any(|key| key.0.verify(&passphrase, signature, None) == Signature::Valid) => return Ok(passphrase),
            Ok(_) => return Err(CryptoError("Signature verification failed".into())),
            Err(error) => last = error,
        }
    }
    Err(last)
}

/// Whether `signature` is one of these keys' for exactly this text (and this purpose, when `context` names one).
pub fn verify(data: &[u8], signature: &str, keys: &[PrivateKey], context: Option<&str>) -> Signature {
    if keys.iter().any(|key| key.0.verify(data, signature, context) == Signature::Valid) { Signature::Valid } else { Signature::NotValid }
}

/// The password the keys are locked with: bcrypt of the login (or mailbox) password and the key's salt.
pub fn key_password(password: &str, salt: &str) -> R<String> {
    let salt = BASE64.decode(salt).map_err(because)?;
    let hashed = new_srp_provider().mailbox_password(password, salt).map_err(because)?;
    String::from_utf8(hashed.password_hash().to_vec()).map_err(because)
}

/// A new salt for `key_password`.
pub fn new_salt() -> String {
    BASE64.encode(rand::random::<[u8; 16]>())
}

/// An address's key, with what Proton says about it.
#[derive(Debug, Clone)]
pub struct AddressKey {
    pub key: PrivateKey,
    /// 1 not compromised, 2 not obsolete, 4 not for email.
    pub flags: i64,
    pub primary: bool,
}

impl Deref for AddressKey {
    type Target = PrivateKey;
    fn deref(&self) -> &PrivateKey {
        &self.key
    }
}

/// An account's keys, unlocked: its own, and those of each address (by the address's ID).
#[derive(Debug, Clone, Default)]
pub struct AccountKeys {
    pub user: Vec<PrivateKey>,
    pub addresses: HashMap<String, Vec<AddressKey>>,
}

impl AccountKeys {
    pub fn of_address(&self, id: &str) -> Vec<PrivateKey> {
        self.addresses.get(id).into_iter().flatten().map(|key| key.key.clone()).collect()
    }
}

/// What the address's signed list of keys says about its keys counts before what the keys themselves say.
fn with_signed_list(mut keys: Vec<AddressKey>, list: &Json) -> Vec<AddressKey> {
    let items: Vec<Json> = list["Data"].as_str().and_then(|data| serde_json::from_str(data).ok()).unwrap_or_default();
    let fits = |item: &Json| matches!(item["Primary"].as_i64(), Some(0 | 1)) && item["Flags"].is_i64() && item["Fingerprint"].is_string() && item["SHA256Fingerprints"].is_array();
    if items.iter().all(fits) {
        for key in &mut keys {
            let prints = key.public().sha256_fingerprints();
            let same = |item: &&Json| item["SHA256Fingerprints"].as_array().is_some_and(|list| list.iter().filter_map(Json::as_str).eq(prints.iter().map(String::as_str)));
            if let Some(item) = items.iter().find(same) {
                key.flags = item["Flags"].as_i64().unwrap_or(key.flags);
                key.primary = item["Primary"] == 1;
            }
        }
    }
    keys
}

fn locked(keys: &Json) -> Vec<LockedKey> {
    keys.as_array().into_iter().flatten().filter_map(|key| serde_json::from_value(key.clone()).inspect_err(|error| log::warn!("[keys] a key is not as expected: {error}")).ok()).collect()
}

/// Unlocks what opens with this key password; keys that do not are left out, as in Proton's apps.
/// `user_keys` and `addresses` as Proton's API gives them.
pub fn unlock_account(user_keys: &Json, addresses: &[Json], key_password: &str) -> AccountKeys {
    unlock_with(&new_pgp_provider(), user_keys, addresses, key_password)
}

fn unlock_with<P: PGPProviderSync>(pgp: &P, user_keys: &Json, addresses: &[Json], key_password: &str) -> AccountKeys {
    let secret = KeySecret::new(key_password.as_bytes().to_vec());
    let user = UserKeys::new(locked(user_keys)).unlock(pgp, &secret).unlocked_keys;
    let wrap = |private: &P::PrivateKey, public: &P::PublicKey| PrivateKey(Arc::new(Key { pgp: pgp.clone(), private: private.clone(), public: public.clone() }));
    let of_addresses = addresses.iter().filter_map(|address| {
        let keys = AddressKeys::new(locked(&address["Keys"])).unlock(pgp, &user, Some(&secret)).unlocked_keys;
        let about = |id: &str| address["Keys"].as_array().into_iter().flatten().find(|key| key["ID"] == id).unwrap_or(&Json::Null);
        let keys = keys.iter().map(|key| {
            let about = about(key.id.as_ref());
            AddressKey { key: wrap(&key.private_key, &key.public_key), flags: about["Flags"].as_i64().unwrap_or(3), primary: about["Primary"] == 1 }
        }).collect();
        Some((address["ID"].as_str()?.to_string(), with_signed_list(keys, &address["SignedKeyList"])))
    }).collect();
    AccountKeys { user: user.iter().map(|key| wrap(&key.private_key, &key.public_key)).collect(), addresses: of_addresses }
}

/// What Proton stores to check a password without knowing it (the door of a meeting room): (salt, verifier).
pub fn password_verifier(password: &str, modulus: &str) -> R<(String, String)> {
    let made = new_srp_provider().generate_client_verifier(password, modulus).map_err(because)?;
    Ok((made.salt, made.verifier))
}

/// What a client answers Proton's sign-in challenge with.
pub struct SignInProof {
    pub proof: String,
    pub ephemeral: String,
    expected: String,
}

impl SignInProof {
    /// The server knows the password too (so it is Proton's).
    pub fn is_servers(&self, server_proof: &str) -> bool {
        self.expected == server_proof
    }
}

/// SRP: proves the password without sending it. The modulus must carry Proton's signature (checked by the crate).
pub fn sign_in_proof(username: &str, password: &str, version: u8, salt: &str, modulus: &str, server_ephemeral: &str) -> R<SignInProof> {
    let proof = new_srp_provider().generate_client_proof(username, password, version, salt, modulus, server_ephemeral).map_err(because)?;
    Ok(SignInProof { proof: proof.proof, ephemeral: proof.ephemeral, expected: proof.expected_server_proof })
}
