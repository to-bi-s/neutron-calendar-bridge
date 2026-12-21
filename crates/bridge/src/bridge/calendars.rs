//! The calendars themselves: ticking and unticking, and what calendar apps may change (name, colour, description,
//! availability, a new calendar, deleting one, which only unticks it here).

use std::{sync::LazyLock, time::Duration};

use futures_util::FutureExt;
use proton_calendar::client::Appearance;
use regex::Regex;
use serde_json::{Value as Json, json};

use super::{APPEARANCE_UID, Bridge, Job, connection::calendar_name, event_lock};
use crate::{
    apps::current_app_name,
    ics::collection_path,
    logs::secret,
    mirror::{CalendarKind, CalendarRecord, OutboxItem, OutboxKind},
    notices::{Notice, Page},
    now_ms,
    proton::{Error, Kind, Result},
    t, tn,
};

/// What waits in the outbox for a calendar: its new properties as JSON.
pub(super) fn wanted_of(item: &OutboxItem) -> Appearance {
    let wanted: Json = item.ics.as_deref().and_then(|text| serde_json::from_str(text).ok()).unwrap_or_default();
    let text = |name: &str| wanted[name].as_str().map(str::to_string);
    Appearance { name: text("name"), color: text("color"), description: text("description"), address: None }
}

/// Calendar.app writes colours with an alpha part.
fn same_colour(a: &str, b: &str) -> bool {
    let plain = |colour: &str| {
        let colour = colour.to_lowercase();
        if colour.len() == 9 && colour.starts_with('#') && colour.ends_with("ff") { colour[..7].to_string() } else { colour }
    };
    plain(a) == plain(b)
}

impl Bridge {
    /// Ticked and unticked ones; not those removed in Proton.
    pub(super) fn synced_calendars(&self) -> Result<Vec<CalendarRecord>> {
        Ok(self.mirror.calendars(false)?.into_iter().filter(|calendar| self.is_calendar_synced(&calendar.proton_calendar_id)).collect())
    }

    /// For the CalDAV server: what is served.
    pub fn served_calendars(&self) -> Result<Vec<CalendarRecord>> {
        self.synced_calendars()
    }

    pub fn served_calendar(&self, slug: &str) -> Result<Option<CalendarRecord>> {
        Ok(self.mirror.calendar_by_slug(slug)?.filter(|calendar| self.is_calendar_synced(&calendar.proton_calendar_id)))
    }

    /// Ticks or unticks a calendar. An unticked one is neither synced nor served, and its events are cleared here; ticking
    /// it again reads it from Proton.
    pub fn set_calendar_synced(&self, id: &str, synced: bool) -> Result<()> {
        if id.is_empty() {
            return Err(Error::other("Missing calendar ID"));
        }
        self.config.update(|config| {
            config.excluded_calendar_ids.retain(|excluded| excluded != id);
            if !synced {
                config.excluded_calendar_ids.push(id.into());
            }
        });
        if !synced {
            self.state().queue.retain(|job| job.calendar_id != id);
            // A running sync of it ends first, so that it cannot write events back. In the background: the tick counts at
            // once.
            let (me, calendar_id) = (self.me(), id.to_string());
            let clearing = self.start((), async move {
                let _lock = me.calendar_locks.lock(&calendar_id).await;
                if me.is_calendar_synced(&calendar_id) {
                    return; // ticked again meanwhile
                }
                {
                    let mut state = me.state();
                    state.calendar_errors.shift_remove(&calendar_id);
                    state.calendar_warnings.shift_remove(&calendar_id);
                }
                if let Err(error) = me.mirror.delete_events_of(&calendar_id) {
                    log::error!("[calendars] clearing an unticked calendar's copy failed: {error}");
                }
                me.changed();
            });
            self.state().clearing = Some(clearing);
        } else if self.proton.is_signed_in() {
            self.enqueue(Job { calendar_id: id.into(), manual: true, clears_warnings: true, full: true });
            self.drain_in_background();
        }
        self.changed();
        Ok(())
    }

    /// A calendar app deleted a calendar: it is unticked here and stays in Proton; a notification says so.
    pub fn untick_from_app(&self, slug: &str) -> Result<()> {
        let calendar = self.mirror.calendar_by_slug(slug)?.ok_or_else(|| Error::new(Kind::CalendarNotFound, t!("Calendar not found")))?;
        let waiting = self.pending_changes(Some(&calendar.proton_calendar_id));
        let app = current_app_name();
        let dropped = if waiting > 0 { format!("; {waiting} change(s) that waited for Proton are dropped") } else { String::new() };
        log::info!("[calendars] \"{}\" deleted in {app}: unticked here, kept in Proton{dropped}", calendar_name(&calendar));
        self.set_calendar_synced(&calendar.proton_calendar_id, false)?;
        let body = if waiting > 0 {
            tn!(
                "The calendar stays in Proton Calendar; {count} change made while Proton could not be reached is dropped. To see the calendar in {app} again, tick it on the Calendars page.",
                "The calendar stays in Proton Calendar; {count} changes made while Proton could not be reached are dropped. To see the calendar in {app} again, tick it on the Calendars page.",
                waiting,
                app = app
            )
        } else {
            t!("The calendar stays in Proton Calendar. To see it in {app} again, tick it on the Calendars page.", app = app)
        };
        let notice = Notice::new(format!("calendar-unticked:{}", calendar.proton_calendar_id), t!("Calendar removed from {app} only", app = app), body, Page::Calendars);
        self.notify(Notice { subtitle: Some(calendar.display_name), ..notice });
        Ok(())
    }

    /// Whether its events count towards your availability: your own and shared calendars do unless a calendar app switched
    /// that off; holidays and subscriptions never.
    pub fn is_opaque(&self, calendar: &CalendarRecord) -> bool {
        matches!(calendar.kind, CalendarKind::Own | CalendarKind::Shared) && !self.config.load().transparent_calendar_ids.contains(&calendar.proton_calendar_id)
    }

    pub fn set_availability(&self, slug: &str, opaque: bool) -> Result<()> {
        let Some(calendar) = self.mirror.calendar_by_slug(slug)? else { return Ok(()) };
        let id = &calendar.proton_calendar_id;
        if self.config.load().transparent_calendar_ids.contains(id) != opaque {
            return Ok(()); // as it was
        }
        self.config.update(|config| {
            config.transparent_calendar_ids.retain(|known| known != id);
            if !opaque {
                config.transparent_calendar_ids.push(id.clone());
            }
        });
        self.state().own_busy = None;
        log::info!("[availability] \"{}\" {} towards your availability (Calendar.app)", calendar_name(&calendar), if opaque { "counts" } else { "no longer counts" });
        Ok(())
    }

    // ── Name, colour, description ──────────────────────────────────────────────

    /// How Proton has the calendar now; `None` when it does not say.
    pub(super) async fn as_in_proton(&self, calendar: &CalendarRecord) -> Option<CalendarRecord> {
        let remote = self.proton.calendars().await.ok()?.into_iter().find(|remote| remote.id == calendar.proton_calendar_id)?;
        Some(CalendarRecord { display_name: remote.name, color: remote.color, description: remote.description, ..calendar.clone() })
    }

    /// Changed in a calendar app: first in Proton, then here. (Proton has a few colours; the nearest is taken.)
    pub async fn change_calendar(&self, slug: &str, changes: Appearance) -> Result<CalendarRecord> {
        let calendar = self.require_calendar(slug)?;
        let id = calendar.proton_calendar_id.clone();
        let wanted = Appearance { name: changes.name.map(|name| name.trim().to_string()), address: None, ..changes };
        if wanted.name.as_deref() == Some("") {
            return Err(Error::other(t!("A calendar needs a name.")));
        }
        // Calendar.app sends all properties back after every edit, mostly unchanged.
        let unchanged = wanted.name.as_ref().is_none_or(|name| *name == calendar.display_name)
            && wanted.color.as_ref().is_none_or(|color| same_colour(color, &calendar.color))
            && wanted.description.as_ref().is_none_or(|description| description.trim() == calendar.description.trim());
        if unchanged {
            return Ok(calendar);
        }
        {
            // One lock for all of it, so that changes close together keep their order.
            let _lock = self.event_locks.lock(&event_lock(&calendar.slug, APPEARANCE_UID)).await;
            let why = if self.is_pending(&id, APPEARANCE_UID) {
                Some("an earlier change still waits".to_string())
            } else if self.is_known_unreachable() {
                Some("Proton cannot be reached".into())
            } else {
                self.send_appearance(&id, &wanted).await?
            };
            if let Some(why) = why {
                return self.queue_appearance(&calendar, &wanted, &why);
            }
        }
        // What Proton made of it.
        let updated = self.as_in_proton(&calendar).await.unwrap_or_else(|| merged(&calendar, &wanted));
        self.mirror.update_calendar_details(&updated, true)?;
        let what: Vec<&str> = [(wanted.name.is_some(), "name"), (wanted.color.is_some(), "colour"), (wanted.description.is_some(), "description")].into_iter().filter(|(given, _)| *given).map(|(_, what)| what).collect();
        log::info!("[calendars] \"{}\" changed from Calendar.app ({})", calendar_name(&calendar), what.join(", "));
        self.changed();
        Ok(updated)
    }

    /// `Some(why)`: it has to wait. Calendar.app gives up on a slow answer, and then refuses to refresh until it has sent
    /// the change again: without an answer in a few seconds the change goes to the outbox. Should the request still get
    /// through, the same values are sent once more.
    async fn send_appearance(&self, id: &str, wanted: &Appearance) -> Result<Option<String>> {
        let (me, calendar_id, changes) = (self.me(), id.to_string(), wanted.clone());
        let sending = self.start(Err(Error::other("the change was interrupted")), async move {
            me.write(async {
                me.proton.update_calendar(&calendar_id, &changes).await.map_err(|error| {
                    let message = t!("The calendar could not be changed in Proton: {error}", error = error);
                    error.reworded(message)
                })
            }).await
        });
        let patience = self.pace().appearance_answer_ms;
        match tokio::time::timeout(Duration::from_millis(patience.max(0) as u64), sending.clone()).await {
            Ok(Ok(())) => Ok(None),
            Ok(Err(error)) if self.can_wait(&error) => Ok(Some(error.message)),
            Ok(Err(error)) => Err(error),
            Err(_) => {
                self.state().late_changes.insert(id.into(), sending.map(drop).boxed().shared());
                Ok(Some(format!("Proton did not answer within {} s", patience as f64 / 1000.0)))
            }
        }
    }

    /// Shown at once, sent later; joined with a change that waits already.
    fn queue_appearance(&self, calendar: &CalendarRecord, wanted: &Appearance, why: &str) -> Result<CalendarRecord> {
        let id = &calendar.proton_calendar_id;
        let queued = self.mirror.outbox_item(id, APPEARANCE_UID)?;
        let mut all = queued.as_ref().and_then(|queued| serde_json::from_str::<Json>(queued.ics.as_deref()?).ok()).filter(Json::is_object).unwrap_or_else(|| json!({}));
        for (name, value) in [("name", &wanted.name), ("color", &wanted.color), ("description", &wanted.description)] {
            if let Some(value) = value {
                all[name] = value.clone().into();
            }
        }
        self.mirror.put_outbox_item(&OutboxItem {
            id: 0,
            created_at: queued.as_ref().map_or_else(now_ms, |queued| queued.created_at),
            proton_calendar_id: id.clone(),
            slug: calendar.slug.clone(),
            uid: APPEARANCE_UID.into(),
            kind: OutboxKind::Appearance,
            resource_name: String::new(),
            href: collection_path(&self.config.load().caldav_username, &calendar.slug),
            ics: Some(all.to_string()),
            notify_organizer: false,
            // What Proton last had, for a refusal.
            snapshot: queued.and_then(|queued| queued.snapshot).or_else(|| serde_json::to_value(calendar).ok()),
            attempts: 0,
            last_error: None,
            last_attempt_at: None,
        })?;
        self.note_pending(id, APPEARANCE_UID, true);
        let updated = merged(calendar, wanted);
        self.mirror.update_calendar_details(&updated, true)?;
        log::info!("[outbox] a change of the calendar \"{}\" waits for Proton ({why})", calendar_name(&updated));
        self.now_waiting(&updated);
        Ok(updated)
    }

    // ── A new one ──────────────────────────────────────────────────────────────

    /// Made in a calendar app, under the path it chose. `None`: it exists in Proton, but could not be listed yet (the next
    /// pass does).
    pub async fn create_calendar(&self, slug: &str, appearance: Appearance) -> Result<Option<CalendarRecord>> {
        static PATH: LazyLock<Regex> = LazyLock::new(|| Regex::new("^[A-Za-z0-9][A-Za-z0-9._-]{0,120}$").expect("pattern"));
        if !self.proton.is_signed_in() {
            return Err(Error::other(t!("Sign in to Proton first.")));
        }
        let name = appearance.name.as_deref().map(str::trim).filter(|name| !name.is_empty()).ok_or_else(|| Error::other(t!("A calendar needs a name.")))?.to_string();
        let failed = |error: &str| t!("The calendar could not be created in Proton: {error}", error = error);
        // Creating and listing as one step: a pass that lists at the same time could give it another path.
        let _listing = self.listing.lock().await;
        if !PATH.is_match(slug) || self.mirror.calendars(true)?.iter().any(|calendar| calendar.slug == slug) {
            return Err(Error::other(failed(&format!("the path \"{slug}\" cannot be used"))));
        }
        let wanted = Appearance { name: Some(name.clone()), address: self.owner_of_new_calendars(), ..appearance };
        let id = self.write(async {
            self.proton.create_calendar(&wanted).await.map_err(|error| {
                let message = failed(&error.message);
                error.reworded(message)
            })
        }).await?;
        log::info!("[calendars] \"{}\" created from Calendar.app", secret(&name));
        // It exists from here on: trouble with listing it is no failure (the app would make a second one).
        let listed = match self.proton.calendars().await {
            Ok(remote) => self.reconcile_calendars(remote, Some((&id, slug))),
            Err(error) => Err(error),
        };
        let record = listed.map(|all| all.into_iter().find(|calendar| calendar.proton_calendar_id == id)).unwrap_or_else(|error| {
            log::warn!("[calendars] the new calendar could not be listed yet: {error}");
            None
        });
        self.changed();
        if record.is_some() {
            self.enqueue(Job { calendar_id: id, manual: false, clears_warnings: false, full: true });
            self.drain_in_background();
        }
        Ok(record)
    }

    /// The address set for new calendars; one that is no longer active is let go of. `None`: the first active one.
    fn owner_of_new_calendars(&self) -> Option<String> {
        let chosen = self.config.load().new_calendar_address;
        if chosen.is_empty() || self.state().active_addresses.iter().any(|address| address.eq_ignore_ascii_case(&chosen)) {
            return Some(chosen).filter(|chosen| !chosen.is_empty());
        }
        log::warn!("[calendars] the address set for new calendars ({}) is no longer active: the first active one owns this calendar, the setting is cleared", secret(&chosen));
        self.config.update(|config| config.new_calendar_address.clear());
        None
    }
}

fn merged(calendar: &CalendarRecord, wanted: &Appearance) -> CalendarRecord {
    let or = |new: &Option<String>, old: &String| new.clone().unwrap_or_else(|| old.clone());
    CalendarRecord {
        display_name: or(&wanted.name, &calendar.display_name),
        color: or(&wanted.color, &calendar.color),
        description: or(&wanted.description, &calendar.description),
        ..calendar.clone()
    }
}
