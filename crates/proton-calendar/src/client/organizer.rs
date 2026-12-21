//! Meetings you organize, single ones: guests get an invitation, an update or a cancellation by email, and Proton keeps
//! the list of guests (those at Proton get the event's key as well, so it shows up in their calendar right away).
//!
//! Where Proton asks in a dialog, this decides: a new guest who cannot be emailed refuses the whole change (a typo is not
//! dropped silently), two addresses of one person refuse it, and from an address that cannot send, deleting tells nobody
//! and says so.
//!
//! Upstream: client/src/organizer.ts, a port of applications/calendar/…/eventActions/{getSaveEventActions,
//! getSaveSingleEventActions,inviteActions,sequence,dtstamp,getDeleteEventActions}.ts and getSyncMultipleEventsPayload.ts.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};

use indexmap::IndexMap;
use serde_json::{Value as Json, json};

use super::{
    Client,
    calendars::segment,
    invitations::{Acted, Done, EmailRecord, Failure, Kind, Leftover, Mode, Outcome, Pending, Prepared, REMEMBERED_MS, ReadEvent, Reason, Recipient, RefusedGuest, Sending, display_name, occurrence_of, persistently, refuse, slowed_down, title_of},
    recipients::SendPreferences,
    write::{GUESTS_SEE, create_operation, update_operation},
};
use crate::{
    crypto::PublicKey,
    duration::with_end_from_duration,
    email::{About, Method, body, has_new_times, has_news_for_guests, invite_ics, subject},
    ical::{Component, Property, Value},
    language::Style,
    people::{canonical_email, canonical_internal_email, emails_without_token, is_active, is_valid_email, mailto, participant_email, partstat_of, role_of, same_people, token_of, with_tokens},
    recurrence::is_rule_subset,
    time::iso_string,
    writing::{Extras, end_for, keep_free, new_uid, payload, without_redundant_end},
};

/// A meeting as a calendar app wants it saved.
#[derive(Clone, Default)]
pub struct SaveMeeting {
    pub calendar_id: String,
    /// The event at Proton (a series' main one); absent for a new meeting.
    pub event_id: Option<String>,
    /// All its events: the main one, and changed occurrences. Times, texts, the guests and the rule come from them;
    /// guests' answers and what calendar apps do not know stay as Proton has them.
    pub events: Vec<Component>,
    /// The version the app was given. When Proton's differs from that, somebody changed the meeting meanwhile, and the
    /// save is refused instead of undoing that and telling the guests so.
    pub based_on: Vec<Component>,
    /// Leave out new guests who cannot be invited, instead of refusing.
    pub without_refused_guests: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Send {
    Nothing,
    Invitation,
    Update,
}

/// What a save means for the guests.
#[derive(Debug, Clone)]
pub(super) struct Actions {
    pub send: Send,
    pub added: Vec<Property>,
    pub removed: Vec<Property>,
    /// The emails say that the whole series changed.
    pub whole_series: bool,
}

impl Actions {
    /// Everybody is invited, not somebody added.
    fn is_first_invitation(&self) -> bool {
        self.send == Send::Invitation && self.added.is_empty() && self.removed.is_empty()
    }

    pub fn removed_emails(&self) -> Vec<String> {
        emails_of(&self.removed)
    }

    /// Guests who are invited by this save.
    pub fn new_guests(&self, event: &Component) -> Vec<String> {
        if self.is_first_invitation() { emails_of(event.many("attendee")) } else { emails_of(&self.added) }
    }

    /// Everybody who gets an email.
    pub fn recipients(&self, event: &Component) -> Vec<String> {
        let mut emails = match self.send {
            Send::Nothing => return Vec::new(),
            Send::Invitation if !self.is_first_invitation() => emails_of(&self.added),
            _ => emails_of(event.many("attendee")),
        };
        emails.extend(self.removed_emails());
        let mut seen = HashSet::new();
        emails.retain(|email| seen.insert(email.clone()));
        emails
    }

    /// Proton refuses to email one person at two addresses.
    pub fn refuse_same_people(&self, event: &Component) -> Acted<()> {
        let groups = match self.send {
            Send::Nothing => return Ok(()),
            Send::Invitation if !self.is_first_invitation() => same_people(&self.added),
            _ => same_people(event.many("attendee")),
        };
        if groups.is_empty() {
            return Ok(());
        }
        let groups = groups.iter().map(|group| group.join(" = ")).collect::<Vec<_>>().join("; ");
        Err(refuse(Reason::Unsupported, format!("Some guests are the same person under different addresses ({groups}). Keep one address each.")))
    }
}

pub(super) fn emails_of(guests: &[Property]) -> Vec<String> {
    guests.iter().map(participant_email).collect()
}

/// New guests, those no longer there, and whether somebody's role changed.
pub(super) fn guests_diff(new: &Component, old: &Component) -> (Vec<Property>, Vec<Property>, bool) {
    let keyed = |event: &Component| event.many("attendee").iter().map(|guest| (canonical_email(&participant_email(guest)), guest.clone())).collect::<Vec<_>>();
    let (new, old) = (keyed(new), keyed(old));
    let missing = |from: &[(String, Property)], list: &[(String, Property)]| from.iter().filter(|(email, _)| !list.iter().any(|(known, _)| known == email)).map(|(_, guest)| guest.clone()).collect::<Vec<_>>();
    let roles: HashMap<&str, &str> = old.iter().map(|(email, guest)| (email.as_str(), role_of(guest))).collect();
    let role_changed = new.iter().any(|(email, guest)| roles.get(email.as_str()).is_some_and(|role| *role != role_of(guest)));
    (missing(&new, &old), missing(&old, &new), role_changed)
}

pub(super) fn actions_for(new: &Component, old: Option<&Component>) -> Acted<Actions> {
    let (guests, nothing) = (!new.many("attendee").is_empty(), Actions { send: Send::Nothing, added: Vec::new(), removed: Vec::new(), whole_series: false });
    let Some(old) = old else { return Ok(Actions { send: if guests { Send::Invitation } else { Send::Nothing }, ..nothing }) };
    let had_guests = !old.many("attendee").is_empty();
    if !guests && !had_guests {
        return Ok(nothing);
    }
    let (added, removed, _) = guests_diff(new, old);
    let news = has_news_for_guests(new, old)?;
    if !news && added.is_empty() && removed.is_empty() {
        return Ok(nothing);
    }
    Ok(Actions { send: if news && had_guests { Send::Update } else { Send::Invitation }, added, removed, whole_series: false })
}

/// SEQUENCE grows when the times change, or the rule by more than ending earlier.
pub(super) fn with_sequence(mut new: Component, old: &Component) -> Acted<Component> {
    let Some(before) = old.sequence().map(|before| before.max(0)) else {
        new.set_sequence(0);
        return Ok(new);
    };
    let all_day = |event: &Component| event.one("dtstart").is_some_and(Property::is_all_day);
    if all_day(&new) == all_day(old) && !has_new_times(&new, old)? && is_rule_subset(&new, old)? {
        if new.sequence().is_none() {
            new.set_sequence(before);
        }
    } else {
        new.set_sequence(before + 1);
    }
    Ok(new)
}

/// DTSTAMP is the time of the last change guests see.
pub(super) fn with_stamp(mut new: Component, old: &Component, at: i64) -> Acted<Component> {
    if has_news_for_guests(&new, old)? {
        new.set("dtstamp", Property::utc(at));
    }
    Ok(new)
}

/// A new time takes back everybody's answer.
pub(super) fn with_answers_reset(mut new: Component, old: &Component, send: Send) -> Component {
    let sequence = |event: &Component| event.sequence().unwrap_or(0).max(0);
    if send != Send::Nothing && sequence(&new) > sequence(old) {
        let guests = new.many("attendee").iter().map(|guest| guest.clone().with("partstat", "NEEDS-ACTION")).collect();
        new.set_many("attendee", guests);
    }
    new
}

/// What goes with the emails of one action.
pub(super) struct Emailing {
    pub own: Json,
    pub preferences: Arc<IndexMap<String, SendPreferences>>,
    pub settings: Arc<Json>,
    pub at: i64,
    pub style: Style,
}

impl Emailing {
    pub fn errors(&self, skip: &[String]) -> Vec<String> {
        self.preferences.iter().filter(|(email, _)| !skip.contains(email)).filter_map(|(email, preferences)| Some(format!("{email} ({})", preferences.error.as_ref()?))).collect()
    }
}

/// The event's identity at Proton, which the emails carry.
pub(super) struct Shared {
    pub id: String,
    pub key: String,
}

impl Shared {
    /// For trying out a new meeting's emails: Proton assigns these when it is saved.
    pub fn not_yet() -> Self {
        const LATER: &str = "assigned-by-proton-when-saved";
        Shared { id: LATER.into(), key: LATER.into() }
    }
}

/// Who you are in a calendar.
pub(super) struct Membership {
    pub address: Json,
    pub owned: bool,
}

pub(super) const NOT_LINKED: &str = "None of your addresses is linked to this calendar";
pub(super) const STALE: &str = "This meeting changed in Proton since your calendar app last read it (guests or time); nothing was sent. Make your change again once it shows the current version.";
pub(super) const SHARED_CALENDAR: &str = "Creating invites in a shared calendar is not allowed.";
const RECURRING: &str = "This is a recurring event; it is saved as a series.";
const MAX_GUESTS: i64 = 100;

pub(super) fn id_of(address: &Json) -> &str {
    address["ID"].as_str().unwrap_or("")
}

pub(super) fn email_of(address: &Json) -> &str {
    address["Email"].as_str().unwrap_or("")
}

/// `dtend`, whichever way the app wrote it.
pub(super) fn with_end(mut event: Component) -> Component {
    if event.one("dtend").is_none() {
        event = with_end_from_duration(event);
    }
    if event.one("dtend").is_none() && let Some(start) = event.one("dtstart").cloned() {
        event.set("dtend", end_for(&start));
    }
    event
}

pub(super) fn cannot_invite(refused: &[RefusedGuest]) -> String {
    let list = refused.iter().map(|guest| format!("{} ({})", guest.email, guest.reason)).collect::<Vec<_>>().join(", ");
    format!("Not invited: {list}. The meeting was saved without {}.", if refused.len() == 1 { "that guest" } else { "them" })
}

/// What an update changes besides the event itself.
#[derive(Default)]
pub(super) struct Change<'a> {
    pub removed: Vec<String>,
    pub added: Vec<(String, PublicKey)>,
    /// A new time or rule of a series.
    pub breaking: bool,
    pub personal: Option<bool>,
    pub cancelled_occurrence: Option<&'a Component>,
    /// Guests' notes stay with their answers.
    pub keep_comments: bool,
    /// The calendar's default reminders, whatever the event has.
    pub default_reminders: bool,
}

impl Client {
    fn own_addresses(&self) -> Acted<HashSet<String>> {
        Ok(self.account()?.addresses.iter().map(|address| canonical_internal_email(email_of(address))).collect())
    }

    /// Guests other than you.
    pub(super) fn guests_of(&self, event: &Component) -> Acted<BTreeMap<String, &'static str>> {
        let own = self.own_addresses()?;
        Ok(event.many("attendee").iter().map(|guest| (participant_email(guest), role_of(guest))).filter(|(email, _)| !own.contains(&canonical_internal_email(email))).map(|(email, role)| (canonical_email(&email), role)).collect())
    }

    pub(super) fn same_guests(&self, a: &Component, b: &Component) -> Acted<bool> {
        Ok(self.guests_of(a)?.into_keys().eq(self.guests_of(b)?.into_keys()))
    }

    /// Without these guests; with nobody left, a plain event.
    pub(super) fn without_guests(&self, event: &Component, emails: &[RefusedGuest]) -> Acted<Component> {
        let own = self.own_addresses()?;
        let dropped: HashSet<String> = emails.iter().map(|guest| guest.email.trim().to_lowercase()).collect();
        let left: Vec<Property> = event.many("attendee").iter().filter(|guest| !dropped.contains(&participant_email(guest).trim().to_lowercase())).cloned().collect();
        if left.iter().all(|guest| own.contains(&canonical_internal_email(&participant_email(guest)))) {
            return Ok(event.without(&["attendee", "organizer"]));
        }
        let mut event = event.clone();
        event.set_many("attendee", left);
        Ok(event)
    }

    pub(super) async fn membership(&self, calendar_id: &str) -> Acted<Membership> {
        let data = self.api("GET", "calendar/v1", &[("OrderBy", "1".into()), ("ReturnFlags", "1".into())], None).await?;
        let calendar = data["Calendars"].as_array().into_iter().flatten().find(|calendar| calendar["ID"] == calendar_id);
        let Some((calendar, member)) = calendar.map(|calendar| (calendar, &calendar["Members"][0])).filter(|(_, member)| member.is_object()) else {
            return Err(refuse(Reason::Failed, "Proton did not return this calendar"));
        };
        let address = self.account()?.addresses.iter().find(|address| address["ID"] == member["AddressID"]).cloned().ok_or_else(|| refuse(Reason::Failed, NOT_LINKED))?;
        const OWNS: i64 = 127;
        let owned = match calendar["Owner"]["Email"].as_str().filter(|email| !email.is_empty()) {
            Some(owner) => member["Email"] == owner,
            None => member["Permissions"].as_i64().unwrap_or(0) & OWNS == OWNS,
        };
        Ok(Membership { address, owned })
    }

    /// Reads an event that is yours to change.
    pub(super) fn check_organized(read: ReadEvent) -> Acted<ReadEvent> {
        let others = !read.event.many("attendee").is_empty() || read.event.one("organizer").is_some();
        if others && !read.participation.is_organizer {
            return Err(refuse(Reason::Unsupported, "You were invited to this event, so only its organizer can change it."));
        }
        Ok(read)
    }

    async fn read_organized(&self, calendar_id: &str, event_id: &str) -> Acted<ReadEvent> {
        let raw = self.fetch_event(calendar_id, event_id).await?;
        let read = Self::check_organized(self.read_raw(calendar_id, raw).await?)?;
        if read.event.one("rrule").is_some() || read.event.one("recurrence-id").is_some() {
            return Err(refuse(Reason::Unsupported, RECURRING));
        }
        Ok(read)
    }

    /// The guests an app asks for, the way Proton's form writes them. Those already invited keep their token and answer.
    fn wanted_guests(&self, wanted: &[Property], old: Option<&Component>) -> Acted<Vec<Property>> {
        let own = self.own_addresses()?;
        let known = old.map(|old| old.many("attendee")).unwrap_or_default();
        let mut seen = HashSet::new();
        let mut guests = Vec::new();
        for guest in wanted {
            let email = participant_email(guest).trim().to_string();
            // (calendar apps list yourself among the guests; Proton never does)
            if own.contains(&canonical_internal_email(&email)) {
                continue;
            }
            if !is_valid_email(&email) {
                return Err(refuse(Reason::Unsupported, format!("\"{email}\" is not a valid email address, so it cannot be invited.")));
            }
            if !seen.insert(email.to_lowercase()) {
                continue;
            }
            let previous = known.iter().find(|known| canonical_email(&participant_email(known)) == canonical_email(&email));
            let asked = |guest: &Property| guest.param("role").map(|role| role.trim().to_uppercase()).filter(|role| matches!(role.as_str(), "REQ-PARTICIPANT" | "OPT-PARTICIPANT"));
            let role = asked(guest).or_else(|| previous.and_then(asked)).unwrap_or_else(|| "REQ-PARTICIPANT".into());
            let email = previous.map_or(email, participant_email);
            let mut made = Property::new(Value::Text(mailto(&email))).with("cn", &email).with("role", role);
            made = made.with("rsvp", previous.and_then(|guest| guest.param("rsvp")).filter(|rsvp| !rsvp.is_empty()).unwrap_or("TRUE"));
            made = made.with("partstat", previous.map_or("NEEDS-ACTION", partstat_of));
            if let Some(token) = previous.and_then(token_of) {
                made = made.with("x-pm-token", token);
            }
            guests.push(made);
        }
        Ok(guests)
    }

    /// How Proton's server spells addresses; guests' tokens are made from that.
    async fn canonical_addresses(&self, emails: &[String]) -> crate::error::Result<HashMap<String, String>> {
        let mut map = HashMap::new();
        for batch in emails.chunks(100) {
            let query = batch.iter().map(|email| format!("Emails[]={}", segment(email))).collect::<Vec<_>>().join("&");
            let data = self.api("GET", &format!("core/v4/addresses/canonical?{query}"), &[], None).await?;
            for entry in data["Responses"].as_array().into_iter().flatten() {
                if let (Some(email), Some(canonical)) = (entry["Email"].as_str(), entry["Response"]["CanonicalEmail"].as_str()) {
                    map.insert(email.to_string(), canonical.to_string());
                }
            }
        }
        Ok(map)
    }

    pub(super) async fn canonical_address(&self, email: &str) -> crate::error::Result<Option<String>> {
        Ok(self.canonical_addresses(&[email.to_string()]).await?.remove(email))
    }

    /// The event as it should be saved: from what the app sent, and what Proton has (`old`, and whether it is yours).
    /// For an occurrence the rule stays out, and which occurrence it is comes from `old`.
    pub(super) async fn built(&self, wanted: &Component, old: Option<(&Component, bool)>, own: &Json, at: i64, occurrence: bool) -> Acted<Component> {
        const REBUILT: [&str; 13] = ["attendee", "organizer", "comment", "summary", "description", "location", "dtstart", "dtend", "duration", "sequence", "x-pm-session-key", "x-pm-shared-event-id", "x-pm-proton-reply"];
        if wanted.one("dtstart").is_none() {
            return Err(refuse(Reason::Unsupported, "The event has no start date"));
        }
        let wanted = with_end(wanted.clone());
        let guests = self.wanted_guests(wanted.many("attendee"), old.map(|(old, _)| old))?;
        // A meeting keeps its organizer; with guests for the first time, that is you.
        let organizer = old.filter(|(_, yours)| *yours).and_then(|(old, _)| old.one("organizer").cloned()).or_else(|| (!guests.is_empty()).then(|| Property::new(Value::Text(mailto(email_of(own)))).with("cn", display_name(own))));
        let mut event = match old {
            Some((old, _)) => {
                let mut event = old.without(&REBUILT);
                event.remove(if occurrence { &["rrule", "exdate"] } else { &["rrule", "exdate", "recurrence-id"] });
                event
            }
            None => {
                let mut event = Component::new("vevent");
                event.set_text("uid", new_uid()).set_text("status", "CONFIRMED");
                event
            }
        };
        let taken: &[&str] = if occurrence { &["dtstart", "dtend"] } else { &["dtstart", "dtend", "rrule", "exdate"] };
        event.properties.extend(wanted.pick(taken).properties);
        for name in ["summary", "description", "location"] {
            if let Some(text) = wanted.text(name).filter(|text| !text.trim().is_empty()) {
                event.set_text(name, text);
            }
        }
        // The meeting room: the app's, when its copy has one; taken off, when it says so with empty values; else Proton's.
        if let Some(id) = wanted.one("x-pm-conference-id") {
            match wanted.one("x-pm-conference-url") {
                Some(url) if wanted.trimmed("x-pm-conference-id").is_some() && wanted.trimmed("x-pm-conference-url").is_some() => {
                    event.set("x-pm-conference-id", id.clone()).set("x-pm-conference-url", url.clone());
                }
                _ if wanted.trimmed("x-pm-conference-id").is_none() => {
                    event.remove(&["x-pm-conference-id", "x-pm-conference-url"]);
                }
                _ => {}
            }
        }
        if !wanted.text("status").is_some_and(|status| status.eq_ignore_ascii_case("CANCELLED")) {
            event.set_text("status", "CONFIRMED");
        }
        event.remove(&["transp"]);
        if let Some(transp) = wanted.one("transp") {
            event.set("transp", transp.clone());
        }
        keep_free(&mut event);
        if let Some(organizer) = organizer {
            event.set("organizer", organizer);
        }
        if event.one("dtstamp").is_none() {
            event.set("dtstamp", Property::utc(at));
        }
        let lookup_failed = |error: String| refuse(Reason::Failed, format!("Could not look up the guests' addresses in Proton: {error}"));
        let canonical = self.canonical_addresses(&emails_without_token(&guests)).await.map_err(|error| match error {
            crate::Error::SessionExpired(_) | crate::Error::AppVersion(_) => error.into(),
            error => lookup_failed(error.to_string()).with(|refusal| refusal.unreachable = error.is_no_answer() || error.is_server_trouble()),
        })?;
        let guests = with_tokens(&guests, event.uid(), &canonical).map_err(lookup_failed)?;
        event.set_many("attendee", guests);
        Ok(event)
    }

    /// How each of them can be emailed. A network or server error is an error, so that nobody is left out quietly.
    pub(super) async fn preferences_for(&self, emails: &[String], settings: &Json) -> Acted<Arc<IndexMap<String, SendPreferences>>> {
        let account = self.account()?;
        let mut map = IndexMap::new();
        for email in emails {
            if !map.contains_key(email) {
                map.insert(email.clone(), self.send_preferences(&account, email, settings, true).await?);
            }
        }
        Ok(Arc::new(map))
    }

    /// New guests who cannot be invited refuse the change, before anything happens.
    pub(super) fn refuse_new_guests(&self, new: &[String], emailing: &Emailing, event: &Component, doing: &str) -> Acted<()> {
        let error = |email: &String| emailing.preferences.get(email).and_then(|preferences| preferences.error.clone());
        let unreachable: Vec<RefusedGuest> = new.iter().filter_map(|email| Some(RefusedGuest { email: email.clone(), reason: error(email)? })).collect();
        let blocked: Vec<RefusedGuest> = if self.mode() == Mode::Test { new.iter().filter(|email| error(email).is_none() && !self.allows(email)).map(|email| RefusedGuest { email: email.clone(), reason: "not on the test-mode allowlist".into() }).collect() } else { Vec::new() };
        if unreachable.is_empty() && blocked.is_empty() {
            return Ok(());
        }
        let (mut parts, mut records) = (Vec::new(), Vec::new());
        if !unreachable.is_empty() {
            parts.push(format!("Cannot invite {}.", unreachable.iter().map(|guest| format!("{} ({})", guest.email, guest.reason)).collect::<Vec<_>>().join(", ")));
        }
        if !blocked.is_empty() {
            let (list, are) = (blocked.iter().map(|guest| guest.email.as_str()).collect::<Vec<_>>().join(", "), if blocked.len() == 1 { "is" } else { "are" });
            let record = EmailRecord {
                at: self.now_text(), method: Method::Request, kind: Kind::Invitation, answer: None, from: email_of(&emailing.own).into(),
                to: blocked.iter().map(|guest| Recipient { email: guest.email.clone(), name: guest.email.clone(), delivery: None }).collect(),
                subject: String::new(), event_title: title_of(event), event_uid: event.uid().into(), recurrence_id: None, outcome: Sending::Blocked,
                external_id: None, deferred: None, retry_at: None, detail: Some(format!("Test mode: {list} {are} not on the allowlist.")), preview: None,
            };
            self.report(&record);
            records.push(record);
            parts.push(format!("Test mode: {doing} would email {list}, which {are} not on the allowlist."));
        }
        let reason = if blocked.is_empty() { Reason::Unsupported } else { Reason::Blocked };
        Err(refuse(reason, format!("{} Nothing was changed.", parts.join(" "))).with(|refusal| {
            refusal.emails = records;
            refusal.refused_guests = [unreachable, blocked].concat();
        }))
    }

    /// New guests at Proton, with the key that adds the event to their calendar.
    pub(super) async fn keys_for_new_guests(&self, emails: &[String], emailing: &Emailing) -> Acted<Vec<(String, PublicKey)>> {
        let account = self.account()?;
        let mut keys = Vec::new();
        for email in emails {
            let Some(preferences) = emailing.preferences.get(email) else { continue };
            let cannot = |why: &str| refuse(Reason::Failed, format!("Cannot invite a Proton guest: {why}"));
            if preferences.is_internal {
                match (&preferences.error, &preferences.key) {
                    (Some(error), _) => return Err(cannot(error)),
                    (None, None) => return Err(cannot(&format!("No public key for Proton guest {email}"))),
                    (None, Some(key)) => keys.push((email.clone(), key.clone())),
                }
            } else if preferences.encryption_disabled {
                // At Proton, but without encrypted email: asked for as such, the account still has a key.
                let own = self.send_preferences(&account, email, &emailing.settings, false).await.map_err(|error| if matches!(error, crate::Error::RateLimited { .. } | crate::Error::SessionExpired(_) | crate::Error::AppVersion(_)) { error.into() } else { cannot(&error.to_string()) })?;
                if let Some(key) = own.key.filter(|_| own.is_internal) {
                    keys.push((email.clone(), key));
                }
            }
        }
        Ok(keys)
    }

    /// One email to these guests; none when nobody of them can be reached.
    fn email_to(&self, emailing: &Emailing, method: Method, kind: Kind, ics: String, guests: &[Property], event: &Component, about: &About) -> Acted<Option<Prepared>> {
        let to: Vec<(String, String)> = guests.iter().map(|guest| {
            let email = participant_email(guest);
            let name = guest.param("cn").filter(|name| !name.is_empty()).unwrap_or(&email).to_string();
            (email, name)
        }).filter(|(email, _)| emailing.preferences.get(email).is_none_or(|preferences| preferences.error.is_none())).collect();
        if to.is_empty() {
            return Ok(None);
        }
        let from = email_of(&emailing.own).to_string();
        let record = EmailRecord {
            at: iso_string(emailing.at), method, kind, answer: None, from: from.clone(),
            to: to.iter().map(|(email, name)| Recipient { email: email.clone(), name: name.clone(), delivery: emailing.preferences.get(email).map(SendPreferences::delivery) }).collect(),
            subject: subject(method, event, about.is_new, &emailing.style)?,
            event_title: title_of(event), event_uid: event.uid().into(), recurrence_id: occurrence_of(event), outcome: Sending::Sent,
            external_id: None, deferred: None, retry_at: None, detail: None, preview: None,
        };
        Ok(Some(Prepared {
            record, ics, to,
            body: body(method, event, about, &emailing.style)?,
            address_id: id_of(&emailing.own).into(),
            from: (from, display_name(&emailing.own)),
            preferences: emailing.preferences.clone(),
            settings: emailing.settings.clone(),
            at: emailing.at,
        }))
    }

    /// The emails of a save: an update to who was there already, an invitation to who is new, a cancellation to who is
    /// not a guest any more.
    pub(super) async fn save_emails(&self, emailing: &Emailing, actions: &Actions, event: &Component, old: Option<&Component>, shared: &Shared) -> Acted<Vec<Prepared>> {
        if actions.send == Send::Nothing {
            return Ok(Vec::new());
        }
        let stamped = |event: &Component| {
            let mut event = event.clone();
            event.set("dtstamp", Property::utc(emailing.at)).set_text("x-pm-shared-event-id", &shared.id).set_text("x-pm-session-key", &shared.key);
            event
        };
        let app = self.app_name();
        let new = stamped(event);
        let old = old.map(stamped);
        let guests = event.many("attendee");
        let mut emails = Vec::new();
        if !guests.is_empty() || !actions.added.is_empty() {
            let ics = invite_ics(Method::Request, &app, &new, self.zone_components(&new).await?, &[])?;
            let request = |to: &[Property], is_new: bool| {
                // (a new occurrence of a series is an update as well, in Proton's words)
                let kind = if is_new && new.one("recurrence-id").is_none() { Kind::Invitation } else { Kind::Update };
                self.email_to(emailing, Method::Request, kind, ics.clone(), to, &new, &About { old: old.as_ref(), is_new, whole_series: actions.whole_series, answer: None })
            };
            if actions.is_first_invitation() {
                emails.extend(request(guests, true)?);
            } else {
                if actions.send == Send::Update {
                    let added = emails_of(&actions.added);
                    let staying: Vec<Property> = guests.iter().filter(|guest| !added.contains(&participant_email(guest))).cloned().collect();
                    if !staying.is_empty() {
                        emails.extend(request(&staying, false)?);
                    }
                }
                if !actions.added.is_empty() {
                    emails.extend(request(&actions.added, true)?);
                }
            }
        }
        if !actions.removed.is_empty() {
            let old = old.ok_or_else(|| refuse(Reason::Failed, "Cannot generate the cancellation for removed guests"))?;
            let ics = invite_ics(Method::Cancel, &app, &old, self.zone_components(&old).await?, &actions.removed)?;
            emails.extend(self.email_to(emailing, Method::Cancel, Kind::Cancellation, ics, &actions.removed, &old, &About::default())?);
        }
        Ok(emails)
    }

    /// The cancellation of a meeting (or of one occurrence) that is deleted, to all its guests.
    pub(super) async fn cancel_email(&self, emailing: &Emailing, event: &Component, shared_id: &str) -> Acted<Option<Prepared>> {
        let mut cancelled = event.clone();
        cancelled.set("dtstamp", Property::utc(emailing.at)).set_text("x-pm-shared-event-id", shared_id);
        cancelled.set_sequence(event.sequence().map_or(0, |sequence| sequence.max(0) + 1)); // (RFC 5546 wants it raised)
        let guests = event.many("attendee");
        let ics = invite_ics(Method::Cancel, &self.app_name(), &cancelled, self.zone_components(&cancelled).await?, guests)?;
        self.email_to(emailing, Method::Cancel, Kind::Cancellation, ics, guests, &cancelled, &About::default())
    }

    fn remembered(&self, key: &str, stamp: &str) -> HashSet<String> {
        let now = self.control.now();
        let pending = &mut self.state().mails.pending;
        // Only while the event is still as it was: guests may have been told something else in between.
        if pending.get(key).is_some_and(|pending| now - pending.at >= REMEMBERED_MS || pending.stamp != stamp) {
            pending.remove(key);
        }
        pending.get(key).map(|pending| pending.fingerprints.iter().cloned().collect()).unwrap_or_default()
    }

    pub(super) fn has_pending(&self, key: &str, stamp: &str) -> bool {
        !self.remembered(key, stamp).is_empty()
    }

    /// These went out, but Proton did not take the change: trying it again sends none of them twice.
    pub(super) fn remember_pending(&self, key: &str, emails: &[Prepared], stamp: &str) {
        let now = self.control.now();
        let mut fingerprints = self.remembered(key, stamp);
        fingerprints.extend(emails.iter().map(fingerprint));
        let pending = &mut self.state().mails.pending;
        pending.retain(|_, pending| now - pending.at < REMEMBERED_MS);
        pending.insert(key.into(), Pending { fingerprints: fingerprints.into_iter().collect(), at: now, stamp: stamp.into() });
    }

    pub(super) fn forget_pending(&self, key: &str) {
        self.state().mails.pending.remove(key);
    }

    pub(super) fn not_sent_yet(&self, done: &mut Done, key: &str, emails: Vec<Prepared>, stamp: &str) -> (Vec<Prepared>, bool) {
        let remembered = self.remembered(key, stamp);
        let count = emails.len();
        let to_send: Vec<Prepared> = emails.into_iter().filter(|email| !remembered.contains(&fingerprint(email))).collect();
        let skipped = count - to_send.len();
        if skipped > 0 {
            done.outcome.warnings.push(format!("{} already sent for this change a few minutes ago and not sent again.", if skipped == 1 { "One email was".into() } else { format!("{skipped} emails were") }));
        }
        (to_send, skipped > 0)
    }

    /// Sends the emails one after the other; those that went out, or may have, come back. A refused first one means that
    /// nothing went out, which is an error. Later trouble is reported and the change goes ahead, so that Proton matches
    /// what the guests were most likely told.
    pub(super) async fn send_all(&self, done: &mut Done, emails: &[Prepared]) -> Acted<Vec<Prepared>> {
        let mut sent = Vec::new();
        for email in emails {
            let failure = match self.send_email(email).await {
                Ok(record) => {
                    done.outcome.emails.push(record);
                    sent.push(email.clone());
                    continue;
                }
                Err(failure) => failure,
            };
            let about = format!("{} to {}", email.record.kind_name(), email.recipients());
            let refused = failure.is_refused();
            if let Some(retry_at) = failure.retry_at().filter(|_| !sent.is_empty()) {
                // A slow-down after the first went out: this one waits for its end.
                let record = EmailRecord { deferred: Some(true), retry_at: Some(retry_at), ..email.failed("Proton asked to slow down: sent once the pause is over") };
                self.defer(done, email, retry_at);
                self.report(&record);
                done.outcome.emails.push(record);
                done.outcome.warnings.push(format!("{about} waits: Proton asked to slow down"));
                continue;
            }
            let record = email.failed(if refused { failure.to_string() } else { format!("{failure} (it may have been sent anyway)") });
            self.report(&record);
            if refused && sent.is_empty() {
                let refusal = if failure.retry_at().is_some() {
                    slowed_down("Proton asked to slow down: no email was sent and nothing was changed yet.", &failure)
                } else {
                    refuse(failure.reason().unwrap_or(Reason::Unsupported), format!("Proton did not send the email to your guests ({failure}). Nothing was changed."))
                };
                return Err(refusal.with(|refusal| refusal.emails = vec![record]));
            }
            if !refused {
                sent.push(email.clone());
            }
            done.outcome.emails.push(record);
            done.outcome.warnings.push(format!("{about} {}: {failure}", if refused { "could not be sent" } else { "may not have been sent" }));
        }
        Ok(sent)
    }

    pub(super) async fn create_in_proton(&self, calendar_id: &str, address: &Json, event: &Component) -> Acted<Json> {
        let (account, calendar) = (self.account()?, self.calendar(calendar_id).await?);
        let event = without_redundant_end(event)?;
        let keys = account.writing_keys(account.signer(id_of(address))?, None, &calendar, &event)?;
        let operation = create_operation(payload(&event, &keys, &Extras::default())?, GUESTS_SEE);
        self.sync(calendar_id, &[operation]).await?.into_iter().flatten().next().ok_or_else(|| refuse(Reason::Failed, "Proton did not return the new event in a usable form"))
    }

    pub(super) async fn update_for(&self, calendar_id: &str, address: &Json, raw: &Json, event: &Component, change: Change<'_>) -> Acted<Json> {
        let (account, calendar) = (self.account()?, self.calendar(calendar_id).await?);
        let event = without_redundant_end(event)?;
        let keys = account.writing_keys(account.signer(id_of(address))?, Some(raw), &calendar, &event)?;
        let comments = raw["AttendeesInfo"]["Attendees"].as_array().into_iter().flatten().filter(|guest| change.keep_comments && guest["Comment"].is_object()).filter_map(|guest| Some((guest["Token"].as_str()?.to_string(), guest["Comment"].clone()))).collect();
        let cancelled = change.cancelled_occurrence.map(without_redundant_end).transpose()?;
        let extras = Extras {
            notifications: Some(raw["Notifications"].clone()).filter(|list| !change.default_reminders && list.is_array()),
            added: change.added,
            removed: change.removed,
            cancelled_occurrence: cancelled.as_ref(),
            comments,
        };
        let personal = change.personal.unwrap_or(super::invitations::is_set(&raw["IsPersonalSingleEdit"]));
        Ok(update_operation(id_of(raw), payload(&event, &keys, &extras)?, GUESTS_SEE, change.breaking, personal))
    }

    pub(super) async fn update_in_proton(&self, calendar_id: &str, operations: &[Json]) -> Acted<Vec<Option<Json>>> {
        Ok(self.sync(calendar_id, operations).await?)
    }

    pub(super) async fn shared_of(&self, calendar_id: &str, raw: &Json) -> Acted<Shared> {
        let calendar = self.calendar(calendar_id).await?;
        let key = self.account()?.session_keys(raw, &calendar).ok().and_then(|(shared, _)| shared);
        match (key, raw["SharedEventID"].as_str().filter(|id| !id.is_empty())) {
            (Some(key), Some(id)) => Ok(Shared { id: id.into(), key: key.raw() }),
            _ => Err(refuse(Reason::Failed, "Could not read the shared key of this event")),
        }
    }

    /// Removes the event without guests a failed invitation left; a slow-down leaves that to the caller.
    pub(super) async fn roll_back(&self, calendar_id: &str, id: &str, failure: Failure, what: &str, event: (String, String)) -> Failure {
        if failure.retry_at().is_some() {
            let refusal = if failure.reason().is_some() { failure } else { slowed_down("Proton asked to slow down: no email was sent and nothing was changed yet.", &failure) };
            return refusal.with(|refusal| refusal.leftover = Some(Leftover { calendar_id: calendar_id.into(), event_id: id.into() }));
        }
        let Err(second) = self.delete_events(calendar_id, &[id.to_string()]).await else { return failure };
        let emails = if let Failure::Refused(refusal) = &failure { refusal.emails.clone() } else { Vec::new() };
        refuse(failure.reason().unwrap_or(Reason::Failed), format!("{failure} {what} was created in Proton without guests and could not be removed again ({second}).")).with(|refusal| {
            refusal.emails = emails;
            refusal.event = Some(event);
        })
    }

    /// Saves a single event as a meeting, like `save_meeting`, with who cannot be invited left out if so wished.
    pub(super) async fn save_single(&self, done: &mut Done, meeting: &SaveMeeting, event: &Component) -> Acted<()> {
        let failure = match self.save_single_once(done, meeting, event).await {
            Err(Failure::Refused(refusal)) if meeting.without_refused_guests && !refusal.refused_guests.is_empty() => refusal,
            result => return result,
        };
        let event = self.without_guests(event, &failure.refused_guests)?;
        *done = Done::default();
        self.save_single_once(done, meeting, &event).await?;
        dropped(done, *failure);
        Ok(())
    }

    async fn save_single_once(&self, done: &mut Done, meeting: &SaveMeeting, wanted: &Component) -> Acted<()> {
        if wanted.one("recurrence-id").is_some() {
            return Err(refuse(Reason::Unsupported, RECURRING));
        }
        let calendar_id = meeting.calendar_id.as_str();
        let at = self.control.now();
        let membership = self.membership(calendar_id).await?;
        let old = match &meeting.event_id {
            Some(id) => Some(self.read_organized(calendar_id, id).await?),
            None => None,
        };
        if let (Some(old), Some(based_on)) = (&old, meeting.based_on.iter().find(|event| event.one("recurrence-id").is_none())) {
            let new_time = based_on.one("dtstart").is_some() && has_new_times(&with_end(based_on.clone()), &old.event)?;
            if new_time || !self.same_guests(based_on, &old.event)? {
                return Err(refuse(Reason::Stale, STALE));
            }
        }
        // The address you organize from: the meeting's, else the calendar's.
        let own = old.as_ref().filter(|old| old.participation.is_organizer).and_then(|old| old.own.clone()).unwrap_or_else(|| membership.address.clone());
        if let Some(organizer) = wanted.one("organizer") {
            let email = participant_email(organizer);
            if !self.own_addresses()?.contains(&canonical_internal_email(&email)) {
                return Err(refuse(Reason::Unsupported, format!("The organizer {email} is not one of your addresses, so this event cannot be saved with guests.")));
            }
        }
        let mut event = self.built(wanted, old.as_ref().map(|old| (&old.event, old.participation.is_organizer)), &own, at, false).await?;
        let settings = self.mail_settings().await?;
        self.check_guests(&event, &membership, &settings)?;

        event = match &old {
            Some(old) => with_sequence(event, &old.event)?,
            None => {
                event.set_sequence(0);
                event
            }
        };
        let actions = actions_for(&event, old.as_ref().map(|old| &old.event))?;
        if let Some(old) = &old {
            event = with_answers_reset(with_stamp(event, &old.event, at)?, &old.event, actions.send);
        }
        actions.refuse_same_people(&event)?;
        let uid = event.uid().to_string();
        let key = format!("{calendar_id}/{uid}");
        done.outcome.event_id = Some(old.as_ref().map_or(String::new(), |old| old.id().into()));
        done.outcome.proton_uid = Some(uid.clone());

        // Nobody to tell: a plain save.
        if actions.send == Send::Nothing {
            if self.mode() == Mode::DryRun {
                return Err(refuse(Reason::DryRun, "Dry run: would save the change (no email needed); nothing was changed."));
            }
            let id = match &old {
                Some(old) => {
                    let operation = self.update_for(calendar_id, &membership.address, &old.raw, &event, Change { removed: actions.removed_emails(), ..Default::default() }).await?;
                    self.update_in_proton(calendar_id, &[operation]).await?;
                    old.id().to_string()
                }
                None => id_of(&self.create_in_proton(calendar_id, &membership.address, &event).await?).to_string(),
            };
            self.forget_pending(&key);
            done.outcome.changed_event_ids.push(id.clone());
            done.outcome.event_id = Some(id);
            return Ok(());
        }

        if !is_active(&own) {
            return Err(refuse(Reason::Unsupported, format!("Your address {} cannot send emails, so guests cannot be invited or updated from it.", email_of(&own))));
        }
        let preferences = self.preferences_for(&actions.recipients(&event), &settings).await?;
        let emailing = Emailing { own, preferences, settings: Arc::new(settings), at, style: self.email_style().await };
        let doing = if old.is_some() { "this change" } else { "inviting these guests" };
        let new_guests = actions.new_guests(&event);
        self.refuse_new_guests(&new_guests, &emailing, &event, doing)?;
        let errors = emailing.errors(&new_guests);
        if !errors.is_empty() {
            done.outcome.warnings.push(format!("Not emailed (Proton cannot send to them): {}", errors.join(", ")));
        }
        let added = self.keys_for_new_guests(&new_guests, &emailing).await?;

        let Some(old) = old else {
            return self.save_new(done, calendar_id, &membership, &emailing, &actions, &event, added, &key).await;
        };
        // The emails first, then the change.
        let shared = self.shared_of(calendar_id, &old.raw).await?;
        let prepared = self.save_emails(&emailing, &actions, &event, Some(&old.event), &shared).await?;
        let stamp = stamp_of(std::slice::from_ref(&old.raw));
        let (emails, some_sent_before) = self.not_sent_yet(done, &key, prepared, &stamp);
        if emails.is_empty() && self.mode() == Mode::DryRun {
            return Err(refuse(Reason::DryRun, "Dry run: would save the change already emailed; nothing was changed."));
        }
        self.enforce_policy(&emails, doing)?;
        let sent = self.send_all(done, &emails).await?;
        let emailed = !sent.is_empty() || some_sent_before;
        let write = async || {
            let change = Change { removed: actions.removed_emails(), added: added.clone(), ..Default::default() };
            let operation = self.update_for(calendar_id, &membership.address, &old.raw, &event, change).await?;
            self.update_in_proton(calendar_id, &[operation]).await
        };
        if let Err(failure) = persistently(if emailed { 3 } else { 1 }, write).await {
            if !sent.is_empty() {
                self.remember_pending(&key, &sent, &stamp);
            }
            if !emailed {
                return Err(failure);
            }
            let message = format!("Your guests were emailed, but Proton did not save the change ({failure}). Save it again in a few minutes (no second email), or make the change in Proton Calendar.");
            return Err(incomplete(done, message, old.id(), &uid));
        }
        self.forget_pending(&key);
        done.outcome.changed_event_ids.push(old.id().into());
        Ok(())
    }

    pub(super) fn check_guests(&self, event: &Component, membership: &Membership, settings: &Json) -> Acted<()> {
        let count = event.many("attendee").len() as i64;
        if count > 0 && !membership.owned {
            return Err(refuse(Reason::Unsupported, SHARED_CALENDAR));
        }
        let most = settings["RecipientLimit"].as_i64().filter(|&limit| limit > 0).unwrap_or(MAX_GUESTS);
        if count > most {
            return Err(refuse(Reason::Unsupported, format!("At most {most} participants are allowed per invitation.")));
        }
        Ok(())
    }

    /// A new meeting: the event without guests first (the emails need its identity), the invitations, then the guests.
    #[allow(clippy::too_many_arguments)]
    async fn save_new(&self, done: &mut Done, calendar_id: &str, membership: &Membership, emailing: &Emailing, actions: &Actions, event: &Component, added: Vec<(String, PublicKey)>, key: &str) -> Acted<()> {
        let planned = self.save_emails(emailing, actions, event, None, &Shared::not_yet()).await?;
        self.enforce_policy(&planned, "inviting these guests")?;
        let made = self.create_in_proton(calendar_id, &membership.address, &event.without(&["attendee"])).await?;
        let (id, uid) = (id_of(&made).to_string(), event.uid().to_string());
        done.outcome.event_id = Some(id.clone());
        let stamp = stamp_of(std::slice::from_ref(&made));
        let invite = async {
            let shared = self.shared_of(calendar_id, &made).await?;
            let emails = self.save_emails(emailing, actions, event, None, &shared).await?;
            self.send_all(done, &emails).await
        };
        let sent = match invite.await {
            Ok(sent) => sent,
            Err(failure) => return Err(self.roll_back(calendar_id, &id, failure, "The event", (id.clone(), uid)).await),
        };
        let write = async || {
            let operation = self.update_for(calendar_id, &membership.address, &made, event, Change { added: added.clone(), default_reminders: true, ..Default::default() }).await?;
            self.update_in_proton(calendar_id, &[operation]).await
        };
        if let Err(failure) = persistently(3, write).await {
            self.remember_pending(key, &sent, &stamp);
            let message = format!("Your guests were invited, but Proton did not save the guest list ({failure}). Save the event again in a few minutes (no second invitation), or add the guests in Proton Calendar.");
            return Err(incomplete(done, message, &id, &uid));
        }
        self.forget_pending(key);
        done.outcome.changed_event_ids.push(id);
        Ok(())
    }

    pub(super) async fn cancel_single(&self, done: &mut Done, calendar_id: &str, event_id: &str, notify: bool) -> Acted<()> {
        let old = self.read_organized(calendar_id, event_id).await?;
        let uid = old.event.uid().to_string();
        let key = format!("{calendar_id}/{uid}");
        done.outcome.event_id = Some(old.id().into());
        done.outcome.proton_uid = Some(uid.clone());
        let guests = old.event.many("attendee");
        let own = old.own.clone().filter(is_active);
        if notify && !guests.is_empty() && own.is_none() {
            done.outcome.warnings.push(not_told(old.own.as_ref()));
        }
        let stamp = stamp_of(std::slice::from_ref(&old.raw));
        let (mut emails, mut sent_before) = (Vec::new(), false);
        if let Some(own) = own.filter(|_| notify && !guests.is_empty()) {
            let settings = self.mail_settings().await?;
            let preferences = self.preferences_for(&emails_of(guests), &settings).await?;
            let emailing = Emailing { own, preferences, settings: Arc::new(settings), at: self.control.now(), style: self.email_style().await };
            let errors = emailing.errors(&[]);
            if !errors.is_empty() {
                done.outcome.warnings.push(format!("Not emailed (Proton cannot send to them): {}", errors.join(", ")));
            }
            if old.shared_id().is_empty() {
                return Err(refuse(Reason::Failed, "Could not read the shared event ID of this event"));
            }
            let email = self.cancel_email(&emailing, &old.event, old.shared_id()).await?;
            (emails, sent_before) = self.not_sent_yet(done, &key, email.into_iter().collect(), &stamp);
        }
        if !emails.is_empty() {
            self.enforce_policy(&emails, "cancelling this event")?;
        } else if self.mode() == Mode::DryRun {
            return Err(refuse(Reason::DryRun, "Dry run: would delete the event without emailing the guests; nothing was changed."));
        }
        self.send_all(done, &emails).await?;
        let told = !emails.is_empty() || sent_before;
        let ids = [old.id().to_string()];
        if let Err(failure) = persistently(if told { 3 } else { 1 }, || self.delete_events(calendar_id, &ids)).await {
            if !emails.is_empty() {
                self.remember_pending(&key, &emails, &stamp);
            }
            if !told {
                return Err(failure);
            }
            let message = format!("Your guests were told the event is cancelled, but Proton did not delete it ({failure}). Delete it again in a few minutes (no second email), or delete it in Proton Calendar.");
            return Err(incomplete(done, message, old.id(), &uid));
        }
        self.forget_pending(&key);
        done.outcome.deleted_event_ids.extend(ids);
        Ok(())
    }
}

pub(super) fn not_told(own: Option<&Json>) -> String {
    match own.map(email_of).filter(|email| !email.is_empty()) {
        Some(email) => format!("Your guests were not told: your address {email} cannot send emails."),
        None => "Your guests were not told: your address cannot send emails.".into(),
    }
}

/// Emailed, but not saved.
pub(super) fn incomplete(done: &Done, message: String, id: &str, uid: &str) -> Failure {
    refuse(Reason::Incomplete, message).with(|refusal| {
        refusal.emails = done.outcome.emails.clone();
        refusal.event = Some((id.into(), uid.into()));
    })
}

/// Saved, without the guests who could not be invited.
pub(super) fn dropped(done: &mut Done, refusal: super::invitations::Refusal) {
    let Outcome { emails, warnings, dropped_guests, .. } = &mut done.outcome;
    emails.splice(0..0, refusal.emails);
    warnings.push(cannot_invite(&refusal.refused_guests));
    *dropped_guests = refusal.refused_guests;
}

/// When each event of a meeting was last changed.
pub(super) fn stamp_of(events: &[Json]) -> String {
    let mut stamps: Vec<(String, Json)> = events.iter().map(|event| (id_of(event).to_string(), event["ModifyTime"].clone())).collect();
    stamps.sort_by(|a, b| a.0.cmp(&b.0));
    json!(stamps).to_string()
}

/// What makes an email the same one again: its kind, its recipients, and its file but for the time it was made.
fn fingerprint(email: &Prepared) -> String {
    let file = email.ics.replace("\r\n ", "");
    let mut lines: Vec<&str> = file.split("\r\n").filter(|line| !line.is_empty() && !line.starts_with("DTSTAMP:") && !line.starts_with("DTSTAMP;")).collect();
    lines.sort_unstable();
    let mut to: Vec<String> = email.to.iter().map(|(email, _)| email.to_lowercase()).collect();
    to.sort();
    json!([email.record.method, to, lines]).to_string()
}

impl EmailRecord {
    fn kind_name(&self) -> &'static str {
        self.kind.named()
    }
}
