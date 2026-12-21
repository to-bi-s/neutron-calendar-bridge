//! Addresses, guests and who you are in an event.
//!
//! Upstream: @proton/shared/lib/helpers/email.ts, calendar/attendees.ts, calendar/deserialize.ts `getSelfAddressData`
//! (WebClients 01c27d31ba).

use std::{collections::HashMap, sync::LazyLock};

use indexmap::IndexMap;
use regex::Regex;
use serde::Serialize;
use serde_json::Value as Json;
use sha1::{Digest, Sha1};

use crate::{html::escape_invalid_tags, ical::{Property, Value}};

fn parts(email: &str) -> (&str, &str) {
    email.rsplit_once('@').unwrap_or((email, ""))
}

/// One spelling for the same Proton address: no dots, dashes, underscores or "+alias", lower case.
pub fn canonical_internal_email(email: &str) -> String {
    let (local, domain) = parts(email);
    let local: String = local.split('+').next().unwrap_or("").chars().filter(|c| !matches!(c, '.' | '_' | '-')).collect();
    format!("{}{}{}", local.to_lowercase(), if email.contains('@') { "@" } else { "" }, domain.to_lowercase())
}

/// One spelling for the same mailbox, by what is known of the provider: Gmail ignores dots and "+alias", others only the
/// alias, most nothing but the case.
pub fn canonical_email(email: &str) -> String {
    let (local, domain) = parts(email);
    let without_alias = || local.split('+').next().unwrap_or("").to_lowercase();
    let local = match domain.to_lowercase().as_str() {
        "protonmail.com" | "protonmail.ch" | "pm.me" | "proton.me" => return canonical_internal_email(email),
        "gmail.com" | "googlemail.com" | "google.com" => without_alias().replace('.', ""),
        "hotmail.com" | "hotmail.co.uk" | "hotmail.fr" | "outlook.com" | "yandex.ru" | "mail.ru" => without_alias(),
        _ => return email.to_lowercase(),
    };
    format!("{local}@{}", domain.to_lowercase())
}

/// Your address, with the "+alias" you were invited at.
pub fn with_alias_of(own: &str, invited: &str) -> String {
    let (Some(plus), Some(at)) = (invited.find('+'), own.find('@')) else { return own.to_string() };
    if own.contains('+') {
        return own.to_string();
    }
    let end = invited.find('@').unwrap_or(0);
    let alias = invited.get((plus + 1).min(end)..(plus + 1).max(end)).unwrap_or("");
    format!("{}+{alias}{}", &own[..at], &own[at..])
}

pub fn mailto(email: &str) -> String {
    format!("mailto:{email}")
}

/// What Proton knows a guest by in an event: SHA-1 of the event's UID and the guest's address.
pub fn guest_token(canonical_email: &str, uid: &str) -> String {
    let bytes: Vec<u8> = uid.encode_utf16().chain(canonical_email.encode_utf16()).map(|unit| unit as u8).collect();
    hex::encode(Sha1::digest(&bytes))
}

pub fn token_of(guest: &Property) -> Option<&str> {
    guest.param("x-pm-token").filter(|token| !token.is_empty())
}

pub const ANSWERS: [&str; 4] = ["NEEDS-ACTION", "TENTATIVE", "DECLINED", "ACCEPTED"];

/// A guest's answer; an unknown one counts as none.
pub fn partstat_of(guest: &Property) -> &'static str {
    let partstat = guest.param("partstat").unwrap_or("");
    ["ACCEPTED", "TENTATIVE", "DECLINED", "DELEGATED"].into_iter().find(|known| *known == partstat).unwrap_or("NEEDS-ACTION")
}

/// Proton's number for an answer.
pub fn api_partstat(partstat: &str) -> i64 {
    ANSWERS.iter().position(|known| *known == partstat).unwrap_or(0) as i64
}

/// REQ-PARTICIPANT unless the guest says otherwise.
pub fn role_of(guest: &Property) -> &'static str {
    let role = guest.param("role").unwrap_or("");
    ["OPT-PARTICIPANT", "NON-PARTICIPANT"].into_iter().find(|known| *known == role).unwrap_or("REQ-PARTICIPANT")
}

/// At most `length` characters, with "…" in the middle.
fn shortened(text: &str, length: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    if units.len() <= length {
        return text.to_string();
    }
    let start = length / 2;
    let end = length - 1 - start;
    format!("{}…{}", String::from_utf16_lossy(&units[..start]), String::from_utf16_lossy(&units[units.len() - end..]))
}

/// A guest with only what Proton keeps, in its spelling.
fn supported_guest(guest: &Property) -> Property {
    const NAME_LENGTH: usize = 190;
    let email = participant_email(guest);
    let name = guest.param("cn").unwrap_or(&email);
    let quoted = name.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')).filter(|inner| !inner.is_empty() && !inner.contains('\n'));
    let name = quoted.map_or_else(|| shortened(name, NAME_LENGTH), |inner| format!("\"{}\"", shortened(inner, NAME_LENGTH - 2)));
    let mut out = Property::new(Value::Text(mailto(&email))).with("cn", name);
    let role = guest.param("role").unwrap_or("").trim().to_uppercase();
    if matches!(role.as_str(), "REQ-PARTICIPANT" | "OPT-PARTICIPANT") {
        out = out.with("role", role);
    }
    if guest.param("rsvp").is_some_and(|rsvp| rsvp.trim().eq_ignore_ascii_case("true")) {
        out = out.with("rsvp", "TRUE");
    }
    if guest.param("partstat").is_some_and(|partstat| !partstat.is_empty()) {
        out = out.with("partstat", partstat_of(guest));
    }
    if let Some(token) = guest.param("x-pm-token").filter(|token| token.len() == 40) {
        out = out.with("x-pm-token", token);
    }
    if let Some(comment) = guest.param("x-pm-comment").filter(|comment| !comment.is_empty()) {
        out = out.with("x-pm-comment", escape_invalid_tags(comment));
    }
    out
}

/// The addresses of guests without a token yet.
pub fn emails_without_token(guests: &[Property]) -> Vec<String> {
    guests.iter().filter(|guest| token_of(guest).is_none()).map(participant_email).collect()
}

/// The guests as Proton stores them, each with its token. `canonical`: address → the spelling Proton's server gave for it.
pub fn with_tokens(guests: &[Property], uid: &str, canonical: &HashMap<String, String>) -> Result<Vec<Property>, String> {
    guests.iter().map(|guest| {
        let supported = supported_guest(guest);
        if token_of(&supported).is_some() {
            return Ok(supported);
        }
        let email = canonical.get(&participant_email(guest)).ok_or("No canonical email provided")?;
        Ok(supported.with("x-pm-token", guest_token(email, uid)))
    }).collect()
}

/// Guests who are the same person at different addresses, in groups.
pub fn same_people(guests: &[Property]) -> Vec<Vec<String>> {
    let all_have_tokens = guests.iter().all(|guest| token_of(guest).is_some());
    let mut groups: IndexMap<String, Vec<String>> = IndexMap::new();
    for guest in guests {
        let email = participant_email(guest);
        let key = if all_have_tokens { token_of(guest).unwrap_or("").to_string() } else { canonical_email(&email) };
        groups.entry(key).or_default().push(email);
    }
    groups.into_values().filter(|group| group.len() > 1).collect()
}

pub fn is_valid_email(email: &str) -> bool {
    let (local, domain) = parts(email);
    !local.is_empty() && !domain.is_empty() && valid_local_part(local) && valid_domain(domain)
}

fn valid_local_part(local: &str) -> bool {
    static PIECES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(^\(.+?\))?([^()]*)(\(.+?\)$)?").expect("pattern"));
    static WRONG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^a-zA-Z0-9!#$%&'*+/=?^_`{|}~.-]|^\.|\.$|\.\.").expect("pattern"));
    let Some(found) = PIECES.captures(local) else { return false };
    let plain = found.get(2).map_or("", |m| m.as_str());
    if plain.len() > 2 && plain.starts_with('"') && plain.ends_with('"') && !plain.contains('\n') {
        // in quotes, only a quote or a backslash needs a backslash before it
        return !plain[1..plain.len() - 1].split("\\\"").flat_map(|chunk| chunk.split("\\\\")).any(|chunk| chunk.contains(['"', '\\']));
    }
    !WRONG.is_match(plain)
}

fn valid_domain(domain: &str) -> bool {
    static USUAL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^((\[[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}\])|(([a-zA-Z\-0-9]+\.)+([a-zA-Z]{2,}[0-9]*|xn--[a-zA-Z\-0-9]+)))$").expect("pattern")
    });
    static WRONG_LABEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^a-z0-9\-_]|^-|-$").expect("pattern"));
    if domain.encode_utf16().count() > 255 {
        return false;
    }
    if USUAL.is_match(domain) {
        return true;
    }
    let lower = domain.to_lowercase();
    let labels: Vec<&str> = lower.split('.').filter(|label| !label.is_empty()).collect();
    let Some((top, labels)) = labels.split_last().filter(|(_, rest)| !rest.is_empty()) else { return false };
    top.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit()) && !labels.iter().any(|label| WRONG_LABEL.is_match(label))
}

/// The address in a `mailto:` link (the first one); another text as it is.
pub fn email_of_mailto(text: &str) -> String {
    let Some(url) = text.get(..7).filter(|head| head.eq_ignore_ascii_case("mailto:")).map(|_| &text[7..]) else { return text.to_string() };
    let mut pieces = url.split('?');
    let to = pieces.next().unwrap_or("");
    let in_headers = pieces.next().unwrap_or("").split('&').filter(|header| header.get(..3).is_some_and(|name| name.eq_ignore_ascii_case("to="))).flat_map(|header| header[3..].split(','));
    to.split(',').chain(in_headers).find(|item| !item.is_empty()).map(decode_uri).unwrap_or_default()
}

/// JavaScript's decodeURI: what separates the parts of an address (%40, %3F …) stays; the text as it is when it fails.
fn decode_uri(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'%' {
            out.push(bytes[at]);
            at += 1;
            continue;
        }
        let Some(hex) = bytes.get(at + 1..at + 3).filter(|hex| hex.iter().all(u8::is_ascii_hexdigit)) else { return text.to_string() };
        let byte = u8::from_str_radix(std::str::from_utf8(hex).unwrap_or("0"), 16).unwrap_or(0);
        if b";/?:@&=+$,#".contains(&byte) {
            out.extend_from_slice(&bytes[at..at + 3]);
        } else {
            out.push(byte);
        }
        at += 3;
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_string())
}

/// The address of an ORGANIZER or ATTENDEE: its value, else the EMAIL or CN parameter when that is an address.
pub fn participant_email(participant: &Property) -> String {
    let value = email_of_mailto(participant.text().unwrap_or(""));
    if is_valid_email(&value) {
        return value;
    }
    ["email", "cn"].iter().filter_map(|name| participant.param(name)).find(|text| !text.is_empty() && is_valid_email(text)).map_or(value, str::to_string)
}

/// Proton's numbers for an answer.
pub fn ics_partstat(status: i64) -> &'static str {
    match status {
        1 => "TENTATIVE",
        2 => "DECLINED",
        3 => "ACCEPTED",
        _ => "NEEDS-ACTION",
    }
}

/// Your role in an event, as Proton's own apps determine it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Participation {
    pub is_organizer: bool,
    pub is_attendee: bool,
    /// Your address in this event (the organizer's, or the one you were invited at).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub self_email: Option<String>,
    /// Your entry in the list of guests.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub self_attendee_index: Option<usize>,
}

const TYPE_EXTERNAL: i64 = 5;

pub(crate) fn is_external(address: &Json) -> bool {
    address["Type"] == TYPE_EXTERNAL
}

/// Proton's getIsAddressActive.
pub(crate) fn is_active(address: &Json) -> bool {
    ["Status", "Receive", "Send"].iter().all(|field| address[*field] == 1)
}

/// `addresses`: the account's, as Proton's API gives them.
pub fn participation(organizer: Option<&Property>, attendees: &[Property], addresses: &[Json]) -> Participation {
    let Some(organizer) = organizer else { return Participation::default() };
    let own: Vec<(&Json, &str, String)> = addresses.iter().filter(|address| !is_external(address)).map(|address| {
        let email = address["Email"].as_str().unwrap_or("");
        (address, email, canonical_internal_email(email))
    }).collect();
    let organizer = canonical_internal_email(&participant_email(organizer));
    if let Some((_, email, _)) = own.iter().find(|(_, _, canonical)| *canonical == organizer) {
        return Participation { is_organizer: true, is_attendee: false, self_email: Some(email.to_string()), self_attendee_index: None };
    }
    let guests: Vec<String> = attendees.iter().map(|attendee| canonical_internal_email(&participant_email(attendee))).collect();
    // Active addresses first; among them the first that has answered, else the first invited.
    for active in [true, false] {
        let mut invited: Option<(&str, usize)> = None;
        for (_, email, canonical) in own.iter().filter(|(address, _, _)| is_active(address) == active) {
            let Some(index) = guests.iter().position(|guest| guest == canonical) else { continue };
            let answered = matches!(attendees[index].param("partstat"), Some("TENTATIVE" | "ACCEPTED" | "DECLINED"));
            if answered || invited.is_none() {
                invited = Some((email, index));
            }
            if answered {
                break;
            }
        }
        if let Some((email, index)) = invited {
            return Participation { is_organizer: false, is_attendee: true, self_email: Some(email.into()), self_attendee_index: Some(index) };
        }
    }
    Participation::default()
}
