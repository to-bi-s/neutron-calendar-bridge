//! Video links: "Proton Meet" or "Zoom" as an event's place makes a room, taking the link away takes the room off, and a
//! Proton Meet room follows its event's title and goes when it goes.

use proton_calendar::{
    time::HOUR,
    video::{Conference, PROVIDER_PROTON_MEET, PROVIDER_ZOOM, description_with_conference, provider_of_location},
};

use super::{Bridge, connection::{calendar_name, named}};
use crate::{
    ics::{
        conference_of_ics, first_event, has_conference_removal, main_event, peek_uid, place_kind, provider_name, restore_conference_lines, same_room, with_conference_described,
        with_conference_removed, with_location, with_video_link, without_location,
    },
    mirror::{CalendarRecord, EventRecord},
    now_ms,
    proton::{Error, Feature, Kind, Result},
    series::has_recurrence,
    t,
};

/// A room made for a save is used again for the same event this long, should the save come again.
const MADE_ROOM_MS: i64 = HOUR;

/// What a save did to an event's link.
#[derive(Default)]
pub(super) struct Link {
    pub ics: String,
    /// A room was made for this save: under this key in `made_rooms`.
    pub made: Option<(String, String, u8)>,
    pub removed: bool,
    /// Moved from another calendar with its link.
    pub carried: bool,
    /// A room was asked for, and the event's own link became its place again.
    pub place_restored: bool,
    title_before: Option<String>,
}

/// An event as it is before a save.
pub(super) struct Before {
    pub row: Option<EventRecord>,
    /// The link it had until somebody took it off in Proton, just now.
    taken_off: Option<String>,
}

impl Bridge {
    /// The stored event a save starts from. The save of a series with a link sends the link too (calendar apps drop what
    /// they do not know), so that one is read from Proton again first: a link taken off there must not come back.
    pub(super) async fn with_fresh_link(&self, calendar: &CalendarRecord, row: Option<EventRecord>) -> Result<Before> {
        let Some(existing) = row else { return Ok(Before { row: None, taken_off: None }) };
        let unchanged = |row: EventRecord| Ok(Before { row: Some(row), taken_off: None });
        let Some(link) = conference_of_ics(&existing.serialized_ics).filter(|_| existing.is_live()) else { return unchanged(existing) };
        if existing.proton_event_ids.len() <= 1 && !has_recurrence(&existing.serialized_ics) {
            return unchanged(existing); // (a single event's save leaves Proton's link alone)
        }
        match self.read_again(calendar, &existing).await {
            Ok(true) => {}
            Ok(false) => return unchanged(existing),
            Err(error) if matches!(error.kind, Kind::Stale | Kind::RateLimited { .. } | Kind::SessionExpired | Kind::AppVersion) => return Err(error),
            Err(error) => {
                log::warn!("[video] could not re-read \"{}\" before the change: {error}", named(&existing));
                return unchanged(existing);
            }
        }
        // Deleted in Proton meanwhile: refused, instead of creating the series anew (and inviting everyone again).
        let Some(fresh) = self.mirror.event_by_uid(&calendar.proton_calendar_id, &existing.uid)?.filter(EventRecord::is_live) else { return Err(super::meetings::stale()) };
        if fresh.etag != existing.etag {
            self.remember_replaced(&existing);
        }
        if conference_of_ics(&fresh.serialized_ics).is_none() {
            log::info!("[video] the link of \"{}\" was taken off in Proton; the change does not bring it back", named(&existing));
            return Ok(Before { row: Some(fresh), taken_off: Some(link.url) });
        }
        unchanged(fresh)
    }

    /// False when one series cannot be read on its own.
    async fn read_again(&self, calendar: &CalendarRecord, row: &EventRecord) -> Result<bool> {
        let _lock = self.calendar_locks.lock(&calendar.proton_calendar_id).await;
        match self.refresh_series(calendar, row, &self.proton_uid(row), false).await? {
            super::meetings::Reread::Unconfirmed if self.is_pending(&calendar.proton_calendar_id, &row.uid) => {
                // A change from the outbox: a pass leaves its row alone, so it cannot say whether the series was deleted
                // meanwhile. Refused as outdated instead of written anew.
                Err(super::meetings::stale())
            }
            super::meetings::Reread::Unconfirmed => {
                // The calendar's changes say whether it was deleted.
                let current = self.mirror.calendar_by_slug(&calendar.slug)?.unwrap_or_else(|| calendar.clone());
                self.sync_events(&current, false).await?;
                Ok(true)
            }
            super::meetings::Reread::Done => Ok(true),
            super::meetings::Reread::NotPossible => Ok(false),
        }
    }

    /// Puts an event's link into what is saved: the stored lines come back where the app left them out; a place that was
    /// the link and no longer is takes it off; "Proton Meet" or "Zoom" as the place makes a room. A room that cannot be
    /// made refuses the save with the reason.
    pub(super) async fn with_video_links(&self, calendar: &CalendarRecord, ics: &str, before: &Before) -> Result<Link> {
        let mut ics = ics.to_string();
        let supported = self.proton.can(Feature::VideoLinks);
        if let Some(url) = before.taken_off.as_ref().filter(|_| supported) {
            // The app's copy still shows the link as the place, and Proton's block in the notes.
            ics = with_conference_removed(&without_location(&ics, url));
        }
        let uid = peek_uid(&ics);
        // Calendar.app moves an event by saving it in the new calendar, then deleting it in the old one.
        let moved = match &uid {
            Some(uid) if before.row.is_none() => self.mirror.live_events_by_uid(uid).unwrap_or_default().into_iter().next(),
            _ => None,
        };
        let stored_ics = before.row.as_ref().filter(|row| row.is_live()).or(moved.as_ref()).map(|row| row.serialized_ics.clone());
        let stored = stored_ics.as_deref().and_then(conference_of_ics);
        let stored_place = stored_ics.as_deref().and_then(first_event).map(|event| event.location.trim().to_string()).unwrap_or_default();
        let mut link = Link { title_before: stored_ics.as_deref().and_then(main_event).map(|event| event.title), ..Default::default() };
        let incoming = first_event(&ics);
        let provider = incoming.as_ref().filter(|_| supported).and_then(|event| provider_of_location(&event.location));
        if let (true, Some(stored), Some(incoming)) = (supported, &stored, &incoming) {
            let in_copy = conference_of_ics(&ics);
            log::info!(
                "[video] save of an event with a link: place now {}; stored place: {}; conference fields in the copy: {}{}",
                place_kind(&incoming.location, stored, provider.is_some()),
                place_kind(&stored_place, stored, false),
                in_copy.as_ref().map_or("none", |copy| if copy.url == stored.url { "the same" } else { "another" }),
                if has_conference_removal(&ics) { ", removal marker" } else { "" }
            );
            // (Calendar.app may keep Proton's fields in its copy: they count only if they name another room.)
            let names_no_other = in_copy.is_none_or(|copy| copy.url == stored.url || copy.id == stored.id);
            if has_conference_removal(&ics) || names_no_other && same_room(&stored_place, stored) && !same_room(&incoming.location, stored) {
                ics = with_conference_removed(&ics);
                link.removed = true;
                self.forget_rooms(&calendar.proton_calendar_id, uid.as_deref()); // a new request makes a new room
                log::info!(
                    "[video] the {} link was taken off an event in \"{}\"{}",
                    provider_name(stored.provider),
                    calendar_name(calendar),
                    if provider.is_some() { " (a new one is asked for)" } else { "" }
                );
            }
        }
        if supported && !link.removed && stored_ics.is_some() && stored.is_none() && first_event(&ics).is_some_and(|event| event.has_conference) {
            // The saved event has no link any more, but the app's copy still carries the old one.
            ics = with_conference_removed(&ics);
        }
        if !link.removed {
            ics = restore_conference_lines(&ics, stored_ics.as_deref());
        }
        // Calendar apps get the notes without Proton's join block; on the way to Proton it goes back in.
        if let Some(conference) = conference_of_ics(&ics).filter(|_| supported && !link.removed) {
            ics = with_conference_described(&ics, |description| description_with_conference(description, Some(&conference)));
        }
        // A moved event is created anew: its room has to travel with it.
        link.carried = moved.is_some() && !link.removed && conference_of_ics(&ics).is_some();
        let Some((first, provider)) = first_event(&ics).zip(provider) else {
            link.ics = ics;
            return Ok(link);
        };
        if first.has_conference {
            if let Some(conference) = conference_of_ics(&ics) {
                // "Proton Meet" typed on an event that has a link: that link is the answer, no second room.
                ics = with_location(&ics, &conference.url);
                link.place_restored = true;
            }
            link.ics = ics;
            return Ok(link);
        }
        // A save refused further down comes back unchanged: the room made the first time is used again.
        let key = (calendar.proton_calendar_id.clone(), peek_uid(&ics).unwrap_or_else(|| first.title.clone()), provider);
        let kept = self.state().made_rooms.get(&key).filter(|(at, _)| now_ms() - at < MADE_ROOM_MS).map(|(_, room)| room.clone());
        let room = match kept {
            Some(room) => room,
            None => self.make_room(calendar, provider, &first.title, &key).await?,
        };
        link.ics = with_video_link(&ics, &room, |description| description_with_conference(description, Some(&room)));
        link.made = Some(key);
        Ok(link)
    }

    async fn make_room(&self, calendar: &CalendarRecord, provider: u8, title: &str, key: &(String, String, u8)) -> Result<Conference> {
        let made = self.write(async { self.proton.create_room(provider, title, &calendar.proton_calendar_id).await.map_err(|error| refusal_of_room(provider, error)) }).await?;
        let mut state = self.state();
        state.made_rooms.insert(key.clone(), (now_ms(), made.clone()));
        if state.made_rooms.len() > 100 {
            state.made_rooms.shift_remove_index(0);
        }
        log::info!("[video] a {} link was made for an event in \"{}\"", provider_name(provider), calendar_name(calendar));
        Ok(made)
    }

    fn forget_rooms(&self, calendar_id: &str, uid: Option<&str>) {
        self.state().made_rooms.retain(|(calendar, known, _), _| calendar != calendar_id || known != uid.unwrap_or(""));
    }

    /// After a save: a Proton Meet room of yours is renamed with its event.
    pub(super) async fn follow_title(&self, link: &Link) {
        if link.made.is_some() || link.removed || !self.proton.can(Feature::VideoLinks) {
            return;
        }
        let Some(conference) = self.own_meet_room(&link.ics) else { return };
        let title = main_event(&link.ics).map(|event| event.title).unwrap_or_default();
        if title.is_empty() || Some(&title) == link.title_before.as_ref() {
            return;
        }
        match self.proton.rename_room(&conference.url, &title).await {
            Ok(true) => log::info!("[video] a Proton Meet room was renamed after its event"),
            Ok(false) => {}
            Err(error) => log::warn!("[video] the Proton Meet room could not be renamed: {error}"),
        }
    }

    /// After a deletion: Proton leaves the room behind, so it is removed here. Not when the event lives on in another
    /// calendar (moved).
    pub(super) async fn drop_room(&self, row: &EventRecord) {
        let Some(conference) = self.own_meet_room(&row.serialized_ics).filter(|_| self.proton.can(Feature::VideoLinks)) else { return };
        if self.mirror.live_events_by_uid(&row.uid).unwrap_or_default().iter().any(|other| other.proton_calendar_id != row.proton_calendar_id) {
            return;
        }
        match self.proton.delete_room(&conference.url).await {
            Ok(true) => log::info!("[video] the Proton Meet room was removed with its event"),
            Ok(false) => {}
            Err(error) => log::warn!("[video] the Proton Meet room could not be removed: {error}"),
        }
    }

    fn own_meet_room(&self, ics: &str) -> Option<Conference> {
        conference_of_ics(ics).filter(|conference| conference.provider == PROVIDER_PROTON_MEET && conference.host.as_deref().is_some_and(|host| self.is_own_address(host)))
    }
}

/// Why a room could not be made. Not in the plan, or not connected, is a refusal for good (403).
fn refusal_of_room(provider: u8, error: Error) -> Error {
    let (status, code) = match error.kind {
        Kind::Refused { status, code } => (status, code),
        _ => (0, None),
    };
    let message = match code {
        Some(2904) if provider == PROVIDER_ZOOM => t!("Zoom is not connected to your Proton account, so no Zoom link could be made. Connect it in Proton Calendar's settings, or type \"Proton Meet\" as the location."),
        Some(2032 | 9100) if provider == PROVIDER_ZOOM => zoom_not_in_plan(),
        _ if provider == PROVIDER_ZOOM && status == 403 => zoom_not_in_plan(),
        _ => {
            let message = t!("No {provider} link could be made: {error}", provider = provider_name(provider), error = error);
            return error.reworded(message);
        }
    };
    Error::new(Kind::ReadOnly, message)
}

fn zoom_not_in_plan() -> String {
    t!("Zoom links are not included in your Proton plan, so no Zoom link could be made. Type \"Proton Meet\" as the location instead.")
}
