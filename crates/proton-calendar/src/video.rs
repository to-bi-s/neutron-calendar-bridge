//! The video conference of an event (0.34.1): Proton's x-pm-conference properties, the lines a calendar app gets, and the
//! block Proton's own forms put into the description, which its apps and invitation emails show.
//!
//! Upstream: client/src/video-links.ts; packages/meet/utils (WebClients 01c27d31ba).

use std::sync::LazyLock;

use rand::Rng;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::ical::{Component, Property, Value};

pub const PROVIDER_ZOOM: u8 = 1;
pub const PROVIDER_PROTON_MEET: u8 = 2;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conference {
    pub provider: u8,
    /// Zoom's meeting ID, Proton Meet's link name.
    pub id: String,
    pub url: String,
    /// Zoom's passcode (Proton Meet has it in the link).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// The address that hosts the meeting.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
}

pub fn conference_of(event: &Component) -> Option<Conference> {
    let id = event.one("x-pm-conference-id")?;
    let url = event.one("x-pm-conference-url")?;
    let filled = |text: &&str| !text.is_empty();
    Some(Conference {
        provider: if id.param("x-pm-provider").and_then(|number| number.trim().parse::<f64>().ok()) == Some(f64::from(PROVIDER_ZOOM)) { PROVIDER_ZOOM } else { PROVIDER_PROTON_MEET },
        id: id.text().filter(filled)?.into(),
        url: url.text().filter(filled)?.into(),
        password: url.param("x-pm-password").filter(filled).map(Into::into),
        host: url.param("x-pm-host").filter(filled).map(Into::into),
    })
}

/// Gives an event this conference, or none.
pub fn set_conference(event: &mut Component, conference: Option<&Conference>) {
    event.remove(&["x-pm-conference-id", "x-pm-conference-url"]);
    let Some(conference) = conference else { return };
    event.set("x-pm-conference-id", Property::new(Value::Text(conference.id.clone())).with("x-pm-provider", conference.provider.to_string()));
    let mut url = Property::new(Value::Text(conference.url.clone()));
    for (name, value) in [("x-pm-password", &conference.password), ("x-pm-host", &conference.host)] {
        if let Some(value) = value.as_deref().filter(|value| !value.is_empty()) {
            url = url.with(name, value);
        }
    }
    event.set("x-pm-conference-url", url);
}

/// What somebody types as the place to ask for a room.
pub fn provider_of_location(location: &str) -> Option<u8> {
    let key: String = location.to_lowercase().chars().filter(|c| !c.is_whitespace() && !matches!(c, '.' | '_' | '-')).collect();
    match key.as_str() {
        "protonmeet" | "meet" => Some(PROVIDER_PROTON_MEET),
        "zoom" | "zoommeeting" => Some(PROVIDER_ZOOM),
        _ => None,
    }
}

/// The lines of a conference for the event a calendar app gets (not folded yet).
pub fn conference_lines(conference: Option<&Conference>) -> Vec<String> {
    let Some(conference) = conference else { return Vec::new() };
    let param = |name: &str, value: &Option<String>| value.as_deref().filter(|value| !value.is_empty()).map_or(String::new(), |value| format!(";{name}=\"{}\"", value.replace('"', "")));
    vec![
        format!("X-PM-CONFERENCE-ID;X-PM-PROVIDER={}:{}", conference.provider, conference.id),
        format!("X-PM-CONFERENCE-URL{}{}:{}", param("X-PM-PASSWORD", &conference.password), param("X-PM-HOST", &conference.host), conference.url),
    ]
}

/// The lines that mean "the link was taken off"; Proton stores none.
pub fn conference_removal_lines() -> [&'static str; 2] {
    ["X-PM-CONFERENCE-ID:", "X-PM-CONFERENCE-URL:"]
}

/// The conference in the text of an event.
pub fn conference_in_text(event: &str) -> Option<Conference> {
    static FOLD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\r?\n[ \t]").expect("pattern"));
    let text = FOLD.replace_all(event, "");
    let line = |name: &str| text.lines().find_map(|line| {
        let rest = line.get(..name.len()).filter(|start| start.eq_ignore_ascii_case(name)).map(|_| &line[name.len()..]).filter(|rest| rest.starts_with([':', ';']))?;
        let (params, value) = rest.split_once(':')?;
        Some((params.to_string(), value.trim().to_string())).filter(|(_, value)| !value.is_empty())
    });
    let param = |params: &str, name: &str| params.split(';').filter_map(|param| param.split_once('=')).find(|(known, _)| known.eq_ignore_ascii_case(name)).map(|(_, value)| value.trim_matches('"').to_string()).filter(|value| !value.is_empty());
    let (id_params, id) = line("X-PM-CONFERENCE-ID")?;
    let (url_params, url) = line("X-PM-CONFERENCE-URL")?;
    let provider = if param(&id_params, "X-PM-PROVIDER").as_deref() == Some("1") { PROVIDER_ZOOM } else { PROVIDER_PROTON_MEET };
    Some(Conference { provider, id, url, password: param(&url_params, "X-PM-PASSWORD"), host: param(&url_params, "X-PM-HOST") })
}

/// Proton's line above and below the conference in a description.
pub const SEPARATOR: &str = "~-~-~-~-~-~-~%~!~%~!~%~!~%~!~%~!~%~!~%~!~%~!~%~!~%~!~%~!~%~!~%~!~-~-~-~-~-~-~";

pub fn description_without_conference(description: &str) -> String {
    static BLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?s)\n?{0}.*?{0}", regex::escape(SEPARATOR))).expect("pattern"));
    BLOCK.replace_all(description, "").into_owned()
}

pub fn description_with_conference(description: &str, conference: Option<&Conference>) -> String {
    let base = description_without_conference(description);
    let Some(conference) = conference else { return base };
    let about = if conference.provider == PROVIDER_PROTON_MEET {
        format!("Join Proton Meet: {}", conference.url)
    } else {
        let passcode = conference.password.as_deref().filter(|password| !password.is_empty()).map_or(String::new(), |password| format!(", passcode: {password}"));
        let host = conference.host.as_deref().filter(|host| !host.is_empty()).map_or(String::new(), |host| format!("Meeting host: {host}"));
        format!("Join Zoom Meeting: {} (ID: {}{passcode})\n\n{host}", conference.url, conference.id)
    };
    format!("{base}\n{SEPARATOR}\n{about}\n{SEPARATOR}")
}

/// The link to a Proton Meet room. Its password is only ever here, behind the `#`, which no server sees.
pub fn meet_url(link_name: &str, password: &str) -> String {
    format!("https://meet.proton.me/join/id-{link_name}#pwd-{password}")
}

/// The room and the password in such a link.
pub fn parse_meet_url(url: &str) -> Option<(String, String)> {
    static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^https://meet(?:\.[\w-]+)?\.[\w.-]+/join/id-([A-Za-z0-9]{10})#pwd-([A-Za-z0-9]{12})$").expect("pattern"));
    LINK.captures(url.trim()).map(|found| (found[1].to_string(), found[2].to_string()))
}

/// A new room's password.
pub(crate) fn new_room_password() -> String {
    rand::thread_rng().sample_iter(rand::distributions::Alphanumeric).take(12).map(char::from).collect()
}
