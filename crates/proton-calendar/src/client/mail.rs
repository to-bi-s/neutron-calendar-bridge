//! The email itself: its text and the calendar file, encrypted for each recipient the way Proton's apps do it, in one
//! request ("direct send").
//!
//! Upstream: packages/components/hooks/useSendIcs.ts as ported in client/src/invitations.ts; @proton/shared/lib/mail/send/
//! {attachments,generatePackages,sendTopPackages,sendSubPackages,sendEncrypt,helpers}.ts (WebClients 01c27d31ba).

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use indexmap::IndexMap;
use serde_json::{Map, Value as Json, json};

use super::{Account, recipients::{SendPreferences, package, primary}};
use crate::{
    crypto::{SessionKey, armored_message, encrypt_text},
    email::Method,
    error::{Error, Result},
};

/// An email ready to be sent.
pub(super) struct Mail<'a> {
    pub method: Method,
    pub address_id: &'a str,
    pub from: (&'a str, &'a str),
    pub to: Vec<(&'a str, &'a str)>,
    pub subject: &'a str,
    pub body: &'a str,
    pub ics: &'a str,
    pub preferences: &'a IndexMap<String, SendPreferences>,
    pub settings: &'a Json,
}

const PLAIN: &str = "text/plain";
const MIXED: &str = "multipart/mixed";

/// Quoted-printable, at most 76 characters a line.
fn quoted_printable(text: &str) -> String {
    let mut out = String::new();
    for (index, line) in text.replace("\r\n", "\n").split('\n').enumerate() {
        if index > 0 {
            out.push_str("\r\n");
        }
        let mut length = 0;
        let bytes = line.as_bytes();
        for (at, &byte) in bytes.iter().enumerate() {
            let last = at + 1 == bytes.len();
            let plain = matches!(byte, b'\t' | b' '..=b'~') && byte != b'=' && !(last && matches!(byte, b' ' | b'\t'));
            let piece = if plain { (byte as char).to_string() } else { format!("={byte:02X}") };
            if length + piece.len() > 75 {
                out.push_str("=\r\n");
                length = 0;
            }
            length += piece.len();
            out.push_str(&piece);
        }
    }
    out
}

/// The whole message for PGP/MIME: text and file in one, encrypted and signed together.
fn mime_message(body: &str, file_type: &str, file: &str) -> String {
    let boundary = format!("---------------------{}", hex::encode(rand::random::<[u8; 16]>()));
    let file = BASE64.encode(file).as_bytes().chunks(76).map(|line| String::from_utf8_lossy(line).into_owned()).collect::<Vec<_>>().join("\r\n");
    [
        &format!("Content-Type: multipart/mixed;boundary={boundary}\r\n"),
        &format!("--{boundary}"),
        "Content-Transfer-Encoding: quoted-printable",
        "Content-Type: text/plain;charset=utf-8\r\n",
        &quoted_printable(body),
        &format!("--{boundary}"),
        &format!("Content-Type: {file_type}; filename=\"invite.ics\"; name=\"invite.ics\""),
        "Content-Transfer-Encoding: base64",
        "Content-Disposition: attachment; filename=\"invite.ics\"; name=\"invite.ics\"\r\n",
        &file,
        // (without the line end Outlook adds one, which breaks the signature)
        &format!("--{boundary}--\r\n"),
    ].join("\r\n")
}

/// The request that sends an email. Nothing is sent here.
pub(super) fn sealed(account: &Account, mail: &Mail) -> Result<Json> {
    let keys = account.keys.addresses.get(mail.address_id).map(Vec::as_slice).unwrap_or_default();
    let (signer, own) = (primary(keys, false)?, primary(keys, true)?.public());
    let clear_key = |key: &SessionKey| json!({ "Key": key.raw(), "Algorithm": key.algorithm() });
    let packet = |key: &SessionKey, preferences: &SendPreferences| preferences.key.as_ref().map(|to| to.packet(key).map(|packet| BASE64.encode(packet))).transpose();

    // The file, encrypted once; each recipient gets its key.
    let file_type = format!("text/calendar; method={}", mail.method.name());
    let file_key = SessionKey::generate()?;
    let file_packet = own.packet(&file_key)?;
    // (Proton wants the three parts one after the other, not a valid PGP message)
    let contents = [encrypt_text(&file_key, mail.ics)?, file_packet.clone(), signer.sign_text(mail.ics)?].concat();

    // One package per format, with everybody who gets that one.
    let mut packages: IndexMap<&str, Vec<(&str, &SendPreferences)>> = IndexMap::new();
    for (email, _) in &mail.to {
        let preferences = mail.preferences.get(*email).ok_or_else(|| Error::Other("Missing send preferences".into()))?;
        packages.entry(if preferences.scheme == package::PGP_MIME { MIXED } else { PLAIN }).or_default().push((email, preferences));
    }
    let mut sealed = Vec::new();
    for (format, recipients) in packages {
        let mixed = format == MIXED;
        let key = SessionKey::generate()?;
        let text = if mixed { mime_message(mail.body, &file_type, mail.ics) } else { mail.body.to_string() };
        let mut addresses = Map::new();
        let mut types = 0;
        for (email, preferences) in recipients {
            let encrypt = preferences.encrypt;
            let (kind, signed) = match preferences.scheme {
                package::PROTON => (package::PROTON, true),
                package::PGP_MIME => (if encrypt { package::PGP_MIME } else { package::CLEAR_MIME }, true),
                package::PGP_INLINE => (if encrypt { package::PGP_INLINE } else { package::CLEAR }, true),
                _ => (package::CLEAR, false),
            };
            types |= kind;
            let mut address = Map::from_iter([("Type".to_string(), json!(kind))]);
            if kind != package::PGP_MIME {
                address.insert("Signature".into(), json!(i64::from(signed)));
            }
            if matches!(kind, package::PROTON | package::PGP_MIME | package::PGP_INLINE) {
                if let Some(packet) = packet(&key, preferences)? {
                    address.insert("BodyKeyPacket".into(), json!(packet));
                }
                if !mixed && let Some(packet) = packet(&file_key, preferences)? {
                    address.insert("AttachmentKeyPackets".into(), json!([packet]));
                }
            }
            addresses.insert(email.into(), address.into());
        }
        let mut sealed_package = json!({ "Addresses": addresses, "MIMEType": format, "Type": types, "Body": BASE64.encode(signer.encrypt_signed_text(&key, &text)?) });
        // Whoever gets it in the clear needs Proton's server to open it.
        if types & (package::CLEAR | package::CLEAR_MIME) != 0 {
            sealed_package["BodyKey"] = clear_key(&key);
        }
        if types & package::CLEAR != 0 && !mixed {
            sealed_package["AttachmentKeys"] = json!([clear_key(&file_key)]);
        }
        sealed.push(sealed_package);
    }

    // Your own copy, for the Sent folder.
    let draft_key = SessionKey::generate()?;
    let draft = armored_message(&[&own.packet(&draft_key)?, &signer.encrypt_signed_text(&draft_key, mail.body)?])?;
    let person = |(address, name): &(&str, &str)| json!({ "Address": address, "Name": name });
    let mut message = json!({
        "ToList": mail.to.iter().map(person).collect::<Vec<_>>(), "CCList": [], "BCCList": [], "Subject": mail.subject, "Sender": person(&mail.from), "Body": draft, "MIMEType": PLAIN,
        "Attachments": [{ "Filename": "invite.ics", "MIMEType": file_type, "Contents": BASE64.encode(contents) }]
    });
    if mail.settings["Sign"].as_i64().unwrap_or(0) != 0 {
        const SIGNED: i64 = 1 << 18;
        message["Flags"] = json!(SIGNED);
    }
    // An organizer is not saved as a contact (it could be a group's address); for invitations your setting counts.
    let save_contacts = if mail.method == Method::Reply { json!(0) } else { mail.settings["AutoSaveContacts"].clone() };
    Ok(json!({ "Message": message, "AttachmentKeys": BASE64.encode(file_packet), "AutoSaveContacts": save_contacts, "Packages": sealed }))
}
