//! Meeting rooms (0.34.1): Proton Meet, made the way Proton Calendar's event form makes one, and Zoom through Proton.
//!
//! A Meet room's password travels in its link only. Proton gets a key locked with a hash of it, the room's name encrypted
//! with that key, the password encrypted to yourself, and what it needs to check the password at the door (SRP).
//!
//! Upstream: client/src/proton-calendar-api.ts (`createVideoConference` and what follows); packages/meet/utils.

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use serde_json::{Value as Json, json};

use super::Client;
use crate::{
    crypto::{SessionKey, key_password, new_salt, password_verifier},
    error::{Error, Result},
    video::{Conference, PROVIDER_PROTON_MEET, PROVIDER_ZOOM, meet_url, new_room_password, parse_meet_url},
};

impl Client {
    /// A new room. `title` names a Meet room; the calendar's address hosts it.
    pub async fn create_video_conference(&self, provider: u8, title: &str, calendar_id: Option<&str>) -> Result<Conference> {
        let (account, address) = self.host_address(calendar_id).await?;
        let host = address.as_ref().and_then(|address| address["Email"].as_str()).map(str::to_string);
        if provider == PROVIDER_ZOOM {
            let data = self.api("POST", "calendar/v1/videoconferences", &[], Some(&json!({ "Provider": PROVIDER_ZOOM }))).await?;
            let room = &data["VideoConference"];
            let text = |field: &str| match &room[field] {
                Json::String(text) if !text.is_empty() => Some(text.clone()),
                Json::Number(number) => Some(number.to_string()),
                _ => None,
            };
            let (Some(id), Some(url)) = (text("ID"), text("URL")) else { return Err(Error::Other("Proton did not return a Zoom meeting".into())) };
            return Ok(Conference { provider, id, url, password: text("Password"), host });
        }
        let password = new_room_password();
        let salt = new_salt();
        let (session_key, key) = {
            let (password, salt) = (password.clone(), salt.clone());
            // (the hash takes its time, on purpose)
            tokio::task::spawn_blocking(move || {
                let key = SessionKey::generate()?;
                Ok::<_, crate::crypto::CryptoError>((key.lock(&key_password(&password, &salt)?)?, key))
            }).await.map_err(|error| Error::Other(error.to_string()))??
        };
        let name = key.encrypt_meeting_name(if title.is_empty() { "Meeting" } else { title })?;
        let for_yourself = account.keys.user.first().map(|key| key.encrypt_to_self(&password, "pw.link.meet.proton")).transpose()?;
        let modulus = self.api("GET", "core/v4/auth/modulus", &[], None).await?;
        let (srp_salt, verifier) = password_verifier(&password, modulus["Modulus"].as_str().unwrap_or(""))?;
        let body = json!({
            "Name": BASE64.encode(name), "Password": for_yourself, "Salt": salt, "SessionKey": BASE64.encode(session_key), "SRPModulusID": modulus["ModulusID"], "SRPSalt": srp_salt, "SRPVerifier": verifier,
            "AddressID": address.as_ref().map(|address| address["ID"].clone()), "StartTime": null, "EndTime": null, "RRule": null, "Timezone": null, "CustomPassword": 0,
            "Type": 2, // scheduled
            "ProtonCalendar": 1
        });
        let made = self.api("POST", "meet/v1/meetings", &[], Some(&body)).await?;
        let link = made["Meeting"]["MeetingLinkName"].as_str().filter(|link| !link.is_empty()).ok_or_else(|| Error::Other("Proton did not return a Meet link".into()))?;
        Ok(Conference { provider: PROVIDER_PROTON_MEET, id: link.into(), url: meet_url(link, &password), password: None, host })
    }

    /// The room behind a link, opened with the password in it. `None`: no such link, no such room, or somebody else's.
    async fn open_room(&self, url: &str) -> Result<Option<(String, SessionKey)>> {
        let Some((link, password)) = parse_meet_url(url) else { return Ok(None) };
        let room = match self.meet_api("GET", &format!("meet/v1/meetings/by-link/{link}"), None).await {
            Ok(mut data) => data["Meeting"].take(),
            Err(Error::Api { status, .. }) if (400..500).contains(&status) && status != 401 && status != 429 => return Ok(None),
            Err(error) => return Err(error),
        };
        let text = |field: &str| room[field].as_str().filter(|text| !text.is_empty()).map(str::to_string);
        let (Some(id), Some(packet), Some(salt)) = (text("ID"), text("SessionKey"), text("Salt")) else { return Ok(None) };
        let key = tokio::task::spawn_blocking(move || SessionKey::unlock(&BASE64.decode(packet).ok()?, &key_password(&password, &salt).ok()?).ok()).await;
        Ok(key.ok().flatten().map(|key| (id, key)))
    }

    /// Gives a Meet room the event's title; false when the link is not a room of this account.
    pub async fn rename_meet_room(&self, url: &str, title: &str) -> Result<bool> {
        let Some((id, key)) = self.open_room(url).await? else { return Ok(false) };
        let name = key.encrypt_meeting_name(if title.is_empty() { "Meeting" } else { title })?;
        self.meet_api("PUT", &format!("meet/v1/meetings/{id}/name"), Some(&json!({ "Name": BASE64.encode(name) }))).await?;
        Ok(true)
    }

    pub async fn delete_meet_room(&self, url: &str) -> Result<bool> {
        let Some((id, _)) = self.open_room(url).await? else { return Ok(false) };
        self.meet_api("DELETE", &format!("meet/v1/meetings/{id}"), None).await?;
        Ok(true)
    }
}
