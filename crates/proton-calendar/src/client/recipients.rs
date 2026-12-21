//! How an address can be emailed: with which key, signed or not, in which format. Proton's rules, from your own keys, the
//! keys Proton's server knows, and the ones you pinned in your contacts.
//!
//! Unlike Proton's apps, a failed look into the contacts is an error here, not "nothing pinned": an email to somebody
//! whose key you pinned must not go out in the clear because of a bad connection. Key transparency is not checked.
//!
//! Upstream: @proton/key-transparency/lib/keys/getPublicKeysEmailHelperWithKT.ts; @proton/shared/lib/keys/{publicKeys,
//! getActiveKeys,getPrimaryKey}.ts, mail/encryptionPreferences.ts, mail/send/{getSendPreferences,sendPreferences}.ts,
//! api/helpers/getPublicKeysVcardHelper.ts, contacts/{vcard,keyProperties}.ts (WebClients 01c27d31ba).

use std::collections::HashSet;

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use serde::Serialize;
use serde_json::Value as Json;

use super::{Account, Client};
use crate::{
    crypto::{AddressKey, PublicKey, Signature},
    error::{Error, Result},
    people::canonical_internal_email,
};

const NOT_COMPROMISED: i64 = 1;
const NOT_OBSOLETE: i64 = 2;
const NOT_FOR_EMAIL: i64 = 4;

/// Proton's package types.
pub(super) mod package {
    pub const PROTON: i64 = 1;
    pub const CLEAR: i64 = 4;
    pub const PGP_INLINE: i64 = 8;
    pub const PGP_MIME: i64 = 16;
    pub const CLEAR_MIME: i64 = 32;
}

/// How an email travels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "suites", derive(serde::Deserialize))]
#[serde(rename_all = "lowercase")]
pub enum Delivery {
    /// End to end, to another Proton account.
    Proton,
    /// Encrypted with a key known for the address.
    Pgp,
    Plain,
}

#[derive(Debug, Clone, Default)]
pub(super) struct SendPreferences {
    pub encrypt: bool,
    /// PROTON, CLEAR, PGP_INLINE or PGP_MIME.
    pub scheme: i64,
    pub key: Option<PublicKey>,
    /// Why the address cannot be emailed.
    pub error: Option<String>,
    pub is_internal: bool,
    /// A Proton account that takes normal email only.
    pub encryption_disabled: bool,
}

impl SendPreferences {
    pub fn delivery(&self) -> Delivery {
        match (self.encrypt, self.is_internal) {
            (false, _) => Delivery::Plain,
            (true, true) => Delivery::Proton,
            (true, false) => Delivery::Pgp,
        }
    }
}

struct KnownKey {
    key: PublicKey,
    flags: i64,
    primary: bool,
}

/// What Proton's server knows of an address.
#[derive(Default)]
struct ServerKeys {
    keys: Vec<KnownKey>,
    internal: bool,
    encryption_disabled: bool,
    error: Option<String>,
}

/// What your contact says about an address.
#[derive(Default)]
struct Pinned {
    keys: Vec<PublicKey>,
    encrypt_to_pinned: Option<bool>,
    encrypt_to_untrusted: Option<bool>,
    sign: Option<bool>,
    scheme: Option<String>,
    is_contact: bool,
    signature: Option<Signature>,
}

/// The primary keys of an address: for encrypting a post-quantum one first, for signing the usual kind only, since
/// others cannot read signatures of the new kind yet.
pub(super) fn primary(keys: &[AddressKey], prefer_v6: bool) -> Result<&AddressKey> {
    let of = |v6: bool| keys.iter().filter(move |key| key.primary && key.public().is_v6() == v6);
    let mut usual = of(false);
    let (first, second) = (usual.next(), usual.next());
    match (first, second) {
        (Some(key), None) if of(true).count() <= 1 => Ok(of(true).next().filter(|_| prefer_v6).unwrap_or(key)),
        _ => Err(Error::Other("Unexpected number of primary keys".into())),
    }
}

fn known_keys(list: &Json) -> Vec<KnownKey> {
    list["Keys"].as_array().into_iter().flatten().filter_map(|entry| {
        let key = PublicKey::armored(entry["PublicKey"].as_str()?).ok()?;
        Some(KnownKey { key, flags: entry["Flags"].as_i64().unwrap_or(0), primary: entry["Primary"] == 1 })
    }).collect()
}

/// One property of a contact card: `item1.KEY;PREF=1:data:…`.
struct CardLine {
    group: String,
    name: String,
    pref: Option<f64>,
    value: String,
}

fn card_lines(card: &str) -> Vec<CardLine> {
    let unfolded = card.replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "");
    unfolded.lines().filter_map(|line| {
        let quoted = |at: usize| line[..at].matches('"').count() % 2 == 1;
        let colon = line.char_indices().find(|&(at, c)| c == ':' && !quoted(at))?.0;
        let (head, value) = (&line[..colon], &line[colon + 1..]);
        let mut pieces = head.split(';');
        let name = pieces.next()?.to_lowercase();
        let (group, name) = name.split_once('.').map_or((String::new(), name.clone()), |(group, name)| (group.to_string(), name.to_string()));
        let pref = pieces.filter_map(|param| param.split_once('=')).find(|(name, _)| name.eq_ignore_ascii_case("pref")).and_then(|(_, value)| value.trim_matches('"').parse().ok());
        Some(CardLine { group, name, pref, value: value.replace("\\,", ",").replace(r"\;", ";").replace("\\\\", "\\") })
    }).collect()
}

fn pinned_in(card: &str, email: &str, internal: bool) -> Option<Pinned> {
    let canonical = |email: &str| if internal { canonical_internal_email(email) } else { email.to_lowercase() };
    let lines = card_lines(card);
    let group = &lines.iter().find(|line| line.name == "email" && canonical(line.value.strip_prefix("mailto:").unwrap_or(&line.value)) == canonical(email))?.group;
    if group.is_empty() {
        return None;
    }
    let value = |name: &str| lines.iter().find(|line| line.name == name && line.group == *group).map(|line| line.value.trim());
    let flag = |name: &str| value(name).map(|value| value.eq_ignore_ascii_case("true"));
    let mut keys: Vec<&CardLine> = lines.iter().filter(|line| line.name == "key" && line.group == *group).collect();
    keys.sort_by(|a, b| a.pref.partial_cmp(&b.pref).unwrap_or(std::cmp::Ordering::Equal));
    Some(Pinned {
        keys: keys.iter().filter_map(|line| PublicKey::binary(&BASE64.decode(line.value.split_once(',')?.1.trim()).ok()?).ok()).collect(),
        encrypt_to_pinned: flag("x-pm-encrypt"),
        encrypt_to_untrusted: flag("x-pm-encrypt-untrusted"),
        sign: flag("x-pm-sign"),
        scheme: value("x-pm-scheme").map(str::to_string),
        ..Default::default()
    })
}

impl Client {
    async fn server_keys(&self, email: &str, for_email: bool) -> Result<ServerKeys> {
        const ADDRESS_MISSING: i64 = 33102;
        const EXTERNAL_DOMAIN: i64 = 33103;
        let query = [("Email", email.to_string()), ("InternalOnly", i64::from(!for_email).to_string())];
        let data = match self.api("GET", "core/v4/keys/all", &query, None).await {
            Ok(data) => data,
            Err(Error::Api { code: Some(EXTERNAL_DOMAIN), .. }) => return Ok(ServerKeys::default()),
            Err(Error::Api { code: Some(33101 | ADDRESS_MISSING | 33104), message, .. }) => return Ok(ServerKeys { error: Some(message), ..Default::default() }),
            Err(error) => return Err(error),
        };
        let email_keys = |keys: Vec<KnownKey>| keys.into_iter().filter(|key| key.flags & NOT_FOR_EMAIL == 0).collect::<Vec<_>>();
        let proton_mx = data["ProtonMX"] == true;
        let address = known_keys(&data["Address"]);
        if !address.is_empty() {
            let usable = address.iter().any(|key| key.flags & NOT_FOR_EMAIL == 0);
            match (for_email, usable) {
                (true, true) => return Ok(ServerKeys { keys: email_keys(address), internal: true, ..Default::default() }),
                (true, false) if proton_mx => return Ok(ServerKeys { encryption_disabled: true, ..Default::default() }),
                (false, _) if usable || proton_mx => return Ok(ServerKeys { keys: address, internal: true, ..Default::default() }),
                _ => {}
            }
        }
        // Keys Proton knows, but has not verified; then those of a catch-all address; then ones found elsewhere.
        let unverified = |proton: bool| {
            let mut list = data["Unverified"].clone();
            if let Some(keys) = list["Keys"].as_array_mut() {
                keys.retain(|key| (key["Source"] == 0) == proton);
            }
            email_keys(known_keys(&list))
        };
        for keys in [unverified(true), email_keys(known_keys(&data["CatchAll"]))] {
            if !keys.is_empty() {
                return Ok(ServerKeys { keys, internal: true, ..Default::default() });
            }
        }
        Ok(ServerKeys { keys: unverified(false).into_iter().take(1).collect(), ..Default::default() })
    }

    async fn pinned(&self, account: &Account, email: &str, internal: bool) -> Result<Pinned> {
        let found = self.api("GET", "contacts/v4/contacts/emails", &[("Email", email.to_lowercase())], None).await?;
        let Some(contact) = found["ContactEmails"].get(0) else { return Ok(Pinned::default()) };
        let plain = Pinned { is_contact: true, ..Default::default() };
        if contact["Defaults"] == 1 {
            return Ok(plain); // nothing of its own for this address
        }
        let data = self.api("GET", &format!("contacts/v4/contacts/{}", contact["ContactID"].as_str().unwrap_or("")), &[], None).await?;
        const SIGNED: i64 = 2;
        let cards = data["Contact"]["Cards"].as_array().cloned().unwrap_or_default();
        let Some(card) = cards.iter().find(|card| card["Type"] == SIGNED) else {
            return Ok(Pinned { is_contact: !cards.is_empty(), ..Default::default() }); // made by the server: not signed
        };
        let text = card["Data"].as_str().unwrap_or("");
        let signature = card["Signature"].as_str().unwrap_or("");
        let valid = account.keys.user.iter().any(|key| key.public().verify_text(text, signature) == Signature::Valid);
        let signature = Some(if valid { Signature::Valid } else { Signature::NotValid });
        Ok(Pinned { is_contact: true, signature, ..pinned_in(text, email, internal).unwrap_or_default() })
    }

    /// `for_email`: the key to email the address with. Otherwise the address's own key at Proton, also when the account
    /// takes no encrypted email: that is the one to add an event to its calendar with.
    pub(super) async fn send_preferences(&self, account: &Account, email: &str, settings: &Json, for_email: bool) -> Result<SendPreferences> {
        let wanted = canonical_internal_email(email);
        let own = account.addresses.iter().find(|address| address["Receive"].as_i64().unwrap_or(0) != 0 && address["Email"].as_str().is_some_and(|own| canonical_internal_email(own) == wanted));
        let sign_all = settings["Sign"] == 1;
        if let Some(own) = own {
            let keys = account.keys.addresses.get(own["ID"].as_str().unwrap_or("")).map(Vec::as_slice).unwrap_or_default();
            let key = primary(keys, for_email)?;
            let usable = key.public().can_encrypt() && key.flags & NOT_OBSOLETE != 0;
            let error = if own["HasKeys"].as_i64().unwrap_or(1) == 0 { Some("No key was found for the Proton user") } else if !usable { Some("Primary key is not valid for sending") } else { None };
            return Ok(SendPreferences { encrypt: true, scheme: package::PROTON, key: error.is_none().then(|| key.public()), error: error.map(Into::into), is_internal: true, encryption_disabled: false });
        }

        let server = self.server_keys(email, for_email).await?;
        let pinned = self.pinned(account, email, server.internal).await?;
        let prints = |keys: &mut dyn Iterator<Item = &KnownKey>| keys.map(|key| key.key.fingerprint()).collect::<HashSet<_>>();
        let obsolete = prints(&mut server.keys.iter().filter(|key| key.flags & NOT_OBSOLETE == 0));
        let compromised = prints(&mut server.keys.iter().filter(|key| key.flags & NOT_COMPROMISED == 0));
        let first = prints(&mut server.keys.iter().filter(|key| key.primary));
        let trusted: HashSet<String> = pinned.keys.iter().map(PublicKey::fingerprint).collect();
        let usable = |key: &PublicKey| key.can_encrypt() && !obsolete.contains(&key.fingerprint()) && !compromised.contains(&key.fingerprint());
        // Proton's order: trusted before others, sound before compromised and obsolete, the primary one, the preferred kind.
        let mut api_keys: Vec<PublicKey> = server.keys.iter().map(|key| key.key.clone()).collect();
        api_keys.sort_by_key(|key| {
            let print = key.fingerprint();
            (!trusted.contains(&print), compromised.contains(&print), obsolete.contains(&print), !first.contains(&print), key.is_v6() != for_email)
        });
        let mut pinned_keys = pinned.keys.clone();
        pinned_keys.sort_by_key(|key| {
            let print = key.fingerprint();
            (!key.can_encrypt(), compromised.contains(&print), obsolete.contains(&print), key.is_v6() != for_email)
        });

        // Who encrypts: pinned keys unless the contact says no, and keys found elsewhere unless it says no.
        let encrypt = if !pinned_keys.is_empty() { pinned.encrypt_to_pinned != Some(false) } else { !server.internal && !api_keys.is_empty() && pinned.encrypt_to_untrusted != Some(false) };
        let sign = encrypt || pinned.sign.unwrap_or(sign_all);
        let (encrypt, sign) = if server.internal { (true, true) } else { (encrypt, sign) };
        let (key, error) = choose_key(&server, &pinned, &api_keys, &pinned_keys, encrypt, &usable);

        let disabled = server.encryption_disabled;
        let (encrypt, sign) = (encrypt && !disabled, (sign || sign_all) && !disabled);
        let inline = pinned.scheme.as_deref() == Some("pgp-inline") || pinned.scheme.as_deref() != Some("pgp-mime") && settings["PGPScheme"] == package::PGP_INLINE;
        let scheme = match (server.internal, sign) {
            (true, _) => package::PROTON,
            (false, true) if inline => package::PGP_INLINE,
            (false, true) => package::PGP_MIME,
            (false, false) => package::CLEAR,
        };
        Ok(SendPreferences { encrypt, scheme, key, error, is_internal: server.internal, encryption_disabled: disabled })
    }
}

/// The key to send with, or why there is none.
fn choose_key(server: &ServerKeys, pinned: &Pinned, api_keys: &[PublicKey], pinned_keys: &[PublicKey], encrypt: bool, usable: &dyn Fn(&PublicKey) -> bool) -> (Option<PublicKey>, Option<String>) {
    let refuse = |key: Option<&PublicKey>, why: &str| (key.cloned(), Some(why.to_string()));
    if let Some(error) = &server.error {
        return refuse(None, error);
    }
    if pinned.is_contact && pinned.signature == Some(Signature::NotValid) {
        return refuse(None, "Contact signature could not be verified");
    }
    let Some(first) = api_keys.first() else {
        if server.internal {
            return refuse(None, "No key was found for the Proton user");
        }
        // Nobody but you knows a key.
        return match pinned_keys.first().filter(|_| encrypt) {
            None => (None, None),
            Some(key) if usable(key) => (Some(key.clone()), None),
            Some(_) => refuse(None, "The sending key is not valid"),
        };
    };
    let fallback = if server.internal { Some(first).filter(|key| usable(key)) } else { api_keys.iter().find(|key| usable(key)) };
    let Some(fallback) = fallback else {
        return refuse(None, if server.internal { "Primary key retrieved for Proton user is not valid for sending" } else { "No external key retrieved for user is valid for sending" });
    };
    if pinned_keys.is_empty() {
        return (Some(first.clone()), None);
    }
    // What you pinned counts: the first key has to be one of those.
    match pinned_keys.iter().find(|key| key.fingerprint() == first.fingerprint()).filter(|_| usable(first)) {
        Some(key) => (Some(key.clone()), None),
        None => refuse(Some(fallback), "Trusted keys are not valid for sending"),
    }
}
