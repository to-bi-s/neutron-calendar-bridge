//! Guest autocomplete: while you type a guest, Calendar.app searches the server's "principals" (RFC 3744, and Apple's
//! own report). The bridge answers from your Proton contacts and your own addresses: each contact address is a principal
//! of its own at /principals/contacts/<token>/.
//!
//! Upstream: src/main/principal-search.ts.

use std::sync::LazyLock;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use regex::Regex;
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contact {
    pub email: String,
    pub name: String,
    /// One of the account's own addresses.
    pub is_you: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    StartsWith,
    Contains,
    Equals,
    EndsWith,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Search {
    /// Which properties can be searched.
    PropertySet,
    /// Every one of these (or any) must match: a text in one of the properties.
    Properties { any: bool, wanted: Vec<(Vec<String>, String, Match)> },
    /// Apple's: every word must match something. `people`: not rooms or resources.
    Words { words: Vec<String>, people: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub search: Search,
    /// What the app wants to know; none: everything there is.
    pub properties: Vec<String>,
    pub limit: Option<usize>,
}

const PROPERTIES: [&str; 10] = ["displayname", "resourcetype", "principal-URL", "calendar-user-address-set", "calendar-user-type", "email-address-set", "first-name", "last-name", "record-type", "calendar-home-set"];
const SEARCHABLE: [&str; 5] = ["displayname", "email-address-set", "calendar-user-address-set", "first-name", "last-name"];

pub fn xml_escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

pub fn xml_unescaped(text: &str) -> String {
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new("&#(?:x([0-9a-fA-F]+)|([0-9]+));").expect("pattern"));
    let text = text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'");
    NUMBER.replace_all(&text, |found: &regex::Captures| {
        let code = found.get(1).map_or_else(|| found[2].parse().ok(), |hex| u32::from_str_radix(hex.as_str(), 16).ok());
        code.filter(|code| *code > 0).and_then(char::from_u32).unwrap_or('\u{fffd}').to_string()
    }).replace("&amp;", "&")
}

const PREFIX: &str = "(?:[A-Za-z0-9_.-]+:)?";

/// The contents of every `<name>…</name>`, whatever its prefix, and their opening tags.
pub fn elements<'a>(xml: &'a str, name: &str) -> Vec<(&'a str, &'a str)> {
    let pattern = format!(r"(?s)(<{PREFIX}{name}(?:\s[^>]*)?>)(.*?)</{PREFIX}{name}\s*>");
    let Ok(pattern) = Regex::new(&pattern) else { return Vec::new() };
    pattern.captures_iter(xml).filter_map(|found| Some((found.get(1)?.as_str(), found.get(2)?.as_str()))).filter(|(tag, _)| !tag.ends_with("/>")).collect()
}

/// The names of the elements in a piece of XML, without prefixes.
pub fn element_names(xml: &str) -> Vec<String> {
    static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<(?:[A-Za-z0-9_.-]+:)?([A-Za-z0-9_.-]+)[\s/>]").expect("pattern"));
    let mut names: Vec<String> = Vec::new();
    for found in NAME.captures_iter(xml) {
        if !names.contains(&found[1].to_string()) {
            names.push(found[1].into());
        }
    }
    names
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let found = Regex::new(&format!(r#"\s{name}\s*=\s*(?:"([^"]*)"|'([^']*)')"#)).ok()?.captures(tag)?;
    found.get(1).or(found.get(2)).map(|value| xml_unescaped(value.as_str()))
}

/// `None`: none of the three reports.
pub fn parse(body: &str) -> Option<Report> {
    static ROOT: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"<{PREFIX}(principal-property-search|calendarserver-principal-search|principal-search-property-set)(\s[^>]*)?>")).expect("pattern"));
    static BLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?s)<{PREFIX}property-search(?:\s[^>]*)?>(.*?)</{PREFIX}property-search\s*>")).expect("pattern"));
    static LIMIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?s)<{PREFIX}limit(?:\s[^>]*)?>.*?</{PREFIX}limit\s*>")).expect("pattern"));
    let root = ROOT.captures(body)?;
    let mut rest = body.to_string();
    let search = match &root[1] {
        "principal-search-property-set" => return Some(Report { search: Search::PropertySet, properties: Vec::new(), limit: None }),
        "principal-property-search" => {
            let wanted = BLOCK.captures_iter(body).filter_map(|block| {
                let properties: Vec<String> = element_names(elements(&block[1], "prop").first()?.1).into_iter().filter(|name| SEARCHABLE.contains(&name.as_str())).collect();
                let inner = block.get(1)?.as_str();
                let (tag, text) = elements(inner, "match").into_iter().next()?;
                let text = xml_unescaped(text).trim().to_string();
                let how = match attribute(tag, "match-type").as_deref() {
                    Some("starts-with") => Match::StartsWith,
                    Some("equals") => Match::Equals,
                    Some("ends-with") => Match::EndsWith,
                    _ => Match::Contains,
                };
                (!text.is_empty() && !properties.is_empty()).then_some((properties, text, how))
            }).collect();
            rest = BLOCK.replace_all(body, "").into_owned();
            Search::Properties { any: attribute(&root[0], "test").as_deref() == Some("anyof"), wanted }
        }
        _ => Search::Words {
            words: elements(body, "search-token").iter().map(|(_, word)| xml_unescaped(word).trim().to_string()).filter(|word| !word.is_empty()).collect(),
            people: attribute(&root[0], "context").is_none_or(|context| matches!(context.as_str(), "" | "attendee")),
        },
    };
    let limit = elements(&rest, "nresults").first().and_then(|(_, number)| number.trim().parse().ok());
    let rest = LIMIT.replace_all(&rest, "");
    Some(Report { search, properties: elements(&rest, "prop").first().map(|(_, names)| element_names(names)).unwrap_or_default(), limit })
}

/// Lower case without accents, so that "mu" finds "Müller".
fn plain(text: &str) -> String {
    text.nfd().filter(|c| !unicode_normalization::char::is_combining_mark(*c)).collect::<String>().to_lowercase()
}

fn first_name(name: &str) -> &str {
    name.split_whitespace().next().unwrap_or("")
}

fn last_name(name: &str) -> &str {
    name.split_whitespace().skip(1).last().unwrap_or("")
}

fn shown(contact: &Contact) -> &str {
    if contact.name.is_empty() { &contact.email } else { &contact.name }
}

fn fields(contact: &Contact, property: &str) -> Vec<String> {
    match property {
        "displayname" => vec![shown(contact).into()],
        "first-name" => vec![first_name(&contact.name).into()],
        "last-name" => vec![last_name(&contact.name).into()],
        "calendar-user-address-set" => vec![contact.email.clone(), format!("mailto:{}", contact.email)],
        _ => vec![contact.email.clone()],
    }
}

/// The start of any word counts as a start, also what follows an "@".
fn matches(value: &str, text: &str, how: Match) -> bool {
    let (value, text) = (plain(value), plain(text));
    if value.is_empty() || text.is_empty() {
        return false;
    }
    match how {
        Match::Equals => value == text,
        Match::EndsWith => value.ends_with(&text),
        Match::Contains => value.contains(&text),
        Match::StartsWith => value.match_indices(&text).any(|(at, _)| value[..at].chars().next_back().is_none_or(|c| c.is_whitespace() || "@.,;_-".contains(c))),
    }
}

/// The contacts a search finds, in the order given.
pub fn search(contacts: &[Contact], report: &Report) -> Vec<Contact> {
    let is_in = |contact: &Contact, properties: &[&str], text: &str, how: Match| properties.iter().any(|property| fields(contact, property).iter().any(|value| matches(value, text, how)));
    let found = contacts.iter().filter(|contact| match &report.search {
        Search::PropertySet => false,
        Search::Words { words, people } => *people && !words.is_empty() && words.iter().all(|word| is_in(contact, &SEARCHABLE, word, Match::StartsWith)),
        Search::Properties { any, wanted } => {
            let fits = |(properties, text, how): &(Vec<String>, String, Match)| is_in(contact, &properties.iter().map(String::as_str).collect::<Vec<_>>(), text, *how);
            !wanted.is_empty() && if *any { wanted.iter().any(fits) } else { wanted.iter().all(fits) }
        }
    });
    found.take(report.limit.unwrap_or(usize::MAX)).cloned().collect()
}

pub fn token(email: &str) -> String {
    URL_SAFE_NO_PAD.encode(email)
}

pub fn email_of_token(token: &str) -> Option<String> {
    let email = String::from_utf8(URL_SAFE_NO_PAD.decode(token).ok()?).ok()?;
    (email.contains('@') && self::token(&email) == token).then_some(email)
}

/// Where your own principal and calendars are, and your addresses.
pub struct Account<'a> {
    pub principal: &'a str,
    pub home: &'a str,
    pub addresses: &'a [String],
}

/// One `<D:response>` about a contact: what was asked for, and what there is not.
pub fn response(contact: &Contact, account: &Account, wanted: &[String]) -> String {
    let href = if contact.is_you { account.principal.to_string() } else { format!("/principals/contacts/{}/", token(&contact.email)) };
    let own = contact.is_you && !account.addresses.is_empty();
    let addresses: Vec<&String> = if own { account.addresses.iter().collect() } else { vec![&contact.email] };
    let all: Vec<String> = PROPERTIES.map(String::from).into();
    let (mut found, mut missing) = (Vec::new(), Vec::new());
    for name in if wanted.is_empty() { &all } else { wanted } {
        let mut named = |tag: &str, value: &str| if value.is_empty() { missing.push(format!("<{tag}/>")) } else { found.push(format!("<{tag}>{}</{tag}>", xml_escaped(value))) };
        match name.as_str() {
            "displayname" => found.push(format!("<D:displayname>{}</D:displayname>", xml_escaped(shown(contact)))),
            "resourcetype" => found.push("<D:resourcetype><D:collection/><D:principal/></D:resourcetype>".into()),
            "principal-URL" => found.push(format!("<D:principal-URL><D:href>{}</D:href></D:principal-URL>", xml_escaped(&href))),
            "calendar-user-address-set" => found.push(format!("<C:calendar-user-address-set>{}</C:calendar-user-address-set>", addresses.iter().map(|address| format!("<D:href>{}</D:href>", xml_escaped(&format!("mailto:{address}")))).collect::<String>())),
            "calendar-user-type" => found.push("<C:calendar-user-type>INDIVIDUAL</C:calendar-user-type>".into()),
            "email-address-set" => found.push(format!("<CS:email-address-set>{}</CS:email-address-set>", addresses.iter().map(|address| format!("<CS:email-address>{}</CS:email-address>", xml_escaped(address))).collect::<String>())),
            "first-name" => named("CS:first-name", first_name(&contact.name)),
            "last-name" => named("CS:last-name", last_name(&contact.name)),
            "record-type" => found.push("<CS:record-type>users</CS:record-type>".into()),
            "calendar-home-set" if contact.is_you => found.push(format!("<C:calendar-home-set><D:href>{}</D:href></C:calendar-home-set>", xml_escaped(account.home))),
            "calendar-home-set" => missing.push("<C:calendar-home-set/>".into()),
            other => missing.push(format!("<D:{other}/>")),
        }
    }
    let part = |lines: &[String], status: &str| {
        let lines: Vec<String> = lines.iter().map(|line| format!("        {line}")).collect();
        format!("\n    <D:propstat>\n      <D:prop>\n{}\n      </D:prop>\n      <D:status>HTTP/1.1 {status}</D:status>\n    </D:propstat>", lines.join("\n"))
    };
    let mut out = format!("  <D:response>\n    <D:href>{}</D:href>", xml_escaped(&href));
    if !found.is_empty() || missing.is_empty() {
        out.push_str(&part(&found, "200 OK"));
    }
    if !missing.is_empty() {
        out.push_str(&part(&missing, "404 Not Found"));
    }
    out + "\n  </D:response>"
}

pub fn multistatus(responses: &[String]) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<D:multistatus xmlns:D=\"DAV:\" xmlns:C=\"urn:ietf:params:xml:ns:caldav\" xmlns:CS=\"http://calendarserver.org/ns/\">\n{}\n</D:multistatus>",
        responses.join("\n")
    )
}

/// What a search may name (RFC 3744 §9.5).
pub fn property_set() -> String {
    let one = |tag: &str, about: &str| format!("  <D:principal-search-property>\n    <D:prop><{tag}/></D:prop>\n    <D:description xml:lang=\"en\">{about}</D:description>\n  </D:principal-search-property>\n");
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<D:principal-search-property-set xmlns:D=\"DAV:\" xmlns:C=\"urn:ietf:params:xml:ns:caldav\" xmlns:CS=\"http://calendarserver.org/ns/\">\n{}</D:principal-search-property-set>",
        [("D:displayname", "Name"), ("CS:email-address-set", "Email address"), ("C:calendar-user-address-set", "Calendar address"), ("CS:first-name", "First name"), ("CS:last-name", "Last name")].map(|(tag, about)| one(tag, about)).concat()
    )
}
