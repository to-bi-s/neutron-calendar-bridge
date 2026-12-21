//! Digest sign-in (RFC 7616: MD5 and MD5-sess, "auth"), which Calendar.app uses over plain HTTP. The bridge knows the
//! generated password, so it can work out the answer and compare. A nonce is good for ten minutes, and each count once,
//! in any order: Thunderbird sends several requests at the same time.
//!
//! Upstream: src/main/digest-auth.ts.

use std::{collections::{HashMap, HashSet}, sync::{LazyLock, Mutex}};

use indexmap::IndexMap;
use md5::{Digest, Md5};
use regex::Regex;

use crate::{ics::decoded, now_ms};

pub const REALM: &str = "Neutron Calendar Bridge";
const NONCE_MS: i64 = 10 * 60 * 1000;
const MAX_NONCES: usize = 200;
const MAX_COUNTS: usize = 10_000;

/// The fields of a Digest header; `None` when it is none, or something it needs is missing.
#[derive(Debug, Clone)]
pub struct DigestHeader(HashMap<String, String>);

impl DigestHeader {
    pub fn parse(header: &str) -> Option<Self> {
        static FIELD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(\w+)\s*=\s*(?:"((?:[^"\\]|\\.)*)"|([^\s,]+))"#).expect("pattern"));
        static ESCAPE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\(.)").expect("pattern"));
        let rest = header.get(..7).filter(|scheme| scheme.eq_ignore_ascii_case("digest ")).map(|_| &header[7..])?;
        let fields: HashMap<String, String> = FIELD.captures_iter(rest).map(|field| {
            let value = field.get(2).or(field.get(3)).map_or("", |value| value.as_str());
            (field[1].to_lowercase(), ESCAPE.replace_all(value, "$1").into_owned())
        }).collect();
        ["username", "nonce", "uri", "response"].iter().all(|name| fields.get(*name).is_some_and(|value| !value.is_empty())).then_some(DigestHeader(fields))
    }

    fn get(&self, name: &str) -> &str {
        self.0.get(name).map_or("", String::as_str)
    }

    pub fn username(&self) -> &str {
        self.get("username")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Ok,
    Wrong,
    /// The password is right, the nonce is not good any more: the app answers the next challenge by itself.
    Stale,
}

struct Nonce {
    issued: i64,
    used: HashSet<u32>,
}

pub struct Authenticator {
    nonces: Mutex<IndexMap<String, Nonce>>,
    opaque: String,
}

impl Default for Authenticator {
    fn default() -> Self {
        Authenticator { nonces: Mutex::default(), opaque: hex::encode(rand::random::<[u8; 8]>()) }
    }
}

fn md5(text: &str) -> String {
    hex::encode(Md5::digest(text))
}

/// Compares in the same time wherever they differ.
pub fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |difference, (a, b)| difference | (a ^ b)) == 0
}

impl Authenticator {
    /// What a 401 asks for.
    pub fn challenge(&self, stale: bool) -> String {
        let nonce = hex::encode(rand::random::<[u8; 16]>());
        let now = now_ms();
        let mut nonces = self.nonces.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        nonces.insert(nonce.clone(), Nonce { issued: now, used: HashSet::new() });
        nonces.retain(|_, nonce| now - nonce.issued <= NONCE_MS);
        let extra = nonces.len().saturating_sub(MAX_NONCES);
        nonces.drain(..extra);
        format!("Digest realm=\"{REALM}\", qop=\"auth\", algorithm=MD5, nonce=\"{nonce}\", opaque=\"{}\"{}", self.opaque, if stale { ", stale=true" } else { "" })
    }

    pub fn verify(&self, given: &DigestHeader, method: &str, path: &str, password: &str) -> Verdict {
        let algorithm = given.get("algorithm").to_uppercase();
        let qop = given.get("qop").to_lowercase();
        // The address signed must be the one asked for, with or without the host.
        let uri = given.get("uri");
        let signed = uri.split_once("://").map_or(uri, |(_, rest)| rest.find('/').map_or("", |at| &rest[at..]));
        let signed = signed.split('?').next().unwrap_or("");
        let plain = |path: &str| decoded(path).unwrap_or_else(|| path.into());
        let well_formed = matches!(algorithm.as_str(), "" | "MD5" | "MD5-SESS")
            && matches!(given.get("realm"), "" | REALM)
            && (signed == path || plain(signed) == plain(path))
            && matches!(qop.as_str(), "" | "auth")
            && (qop.is_empty() || !given.get("nc").is_empty() && !given.get("cnonce").is_empty());
        if !well_formed {
            return Verdict::Wrong;
        }
        let nonce = given.get("nonce");
        let mut secret = md5(&format!("{}:{REALM}:{password}", given.username()));
        if algorithm == "MD5-SESS" {
            secret = md5(&format!("{secret}:{nonce}:{}", given.get("cnonce")));
        }
        let request = md5(&format!("{method}:{uri}"));
        let expected = if qop.is_empty() { md5(&format!("{secret}:{nonce}:{request}")) } else { md5(&format!("{secret}:{nonce}:{}:{}:{qop}:{request}", given.get("nc"), given.get("cnonce"))) };
        if !same(given.get("response").to_lowercase().as_bytes(), expected.as_bytes()) {
            return Verdict::Wrong;
        }
        let mut nonces = self.nonces.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(issued) = nonces.get_mut(nonce).filter(|nonce| now_ms() - nonce.issued <= NONCE_MS) else { return Verdict::Stale };
        if qop.is_empty() {
            return Verdict::Ok;
        }
        match u32::from_str_radix(given.get("nc"), 16) {
            Err(_) | Ok(0) => Verdict::Wrong,
            // A count used before is a replay: no access, but the password was right.
            Ok(count) if issued.used.len() >= MAX_COUNTS || !issued.used.insert(count) => Verdict::Stale,
            Ok(_) => Verdict::Ok,
        }
    }
}
