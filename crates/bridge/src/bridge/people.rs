//! Guests: the contacts their search is answered from, and their busy times (yours from the local copy).

use std::collections::HashSet;

use proton_calendar::{
    busy::{BusyPeriod, busy_periods, merge_busy_periods},
    time::{DAY, DateTime, MINUTE, SECOND},
    zones,
};

use super::Bridge;
use crate::{logs::secret, now_ms, principals::Contact, proton::Result, schedule::touches_window, series::rule_in};

/// The contacts are read again after ten minutes, or a minute after a failure.
const CONTACTS_MS: i64 = 10 * MINUTE;
const CONTACTS_RETRY_MS: i64 = MINUTE;
/// How long answers about a guest are kept: busy times, "not shared", and no answer.
const BUSY_MS: i64 = 2 * MINUTE;
const NOT_SHARED_MS: i64 = 10 * MINUTE;
const NO_ANSWER_MS: i64 = MINUTE;
/// Your own times: Calendar.app asks again at every keystroke.
const OWN_BUSY_MS: i64 = 30 * SECOND;
const LONGEST_WINDOW_MS: i64 = 92 * DAY;

/// Somebody's busy times, if they are known.
pub type Busy = Option<BusyTimes>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusyTimes {
    pub periods: Vec<BusyPeriod>,
    /// How far they go (windows are capped).
    pub end: i64,
}

/// What Proton said about a guest.
#[derive(Debug, Clone)]
pub(super) struct Known {
    pub at: i64,
    window: (i64, i64),
    answer: Answer,
}

#[derive(Debug, Clone)]
enum Answer {
    Busy(Vec<BusyPeriod>),
    NotShared,
    Failed,
}

#[derive(Debug, Clone)]
pub(super) struct OwnBusy {
    at: i64,
    window: (i64, i64),
    periods: Vec<BusyPeriod>,
}

/// An all-day period of dates, put on this computer's midnights.
fn in_local_time(period: BusyPeriod) -> BusyPeriod {
    if !period.all_day {
        return period;
    }
    let zone = zones::local();
    let local = |ms: i64| {
        let midnight = DateTime::from_unix_ms(ms).date.midnight();
        zones::to_utc(midnight, &zone).unwrap_or(midnight).to_unix_ms()
    };
    BusyPeriod { start: local(period.start), end: local(period.end), ..period }
}

impl Bridge {
    /// Your own addresses, then the account's contacts. The first search waits for the list; later ones get what is known
    /// while it is read again.
    pub async fn contacts(&self) -> Vec<Contact> {
        let name = self.proton.username().unwrap_or_default();
        let own: Vec<Contact> = self.addresses().into_iter().map(|email| Contact { email, name: name.clone(), is_you: true }).collect();
        if !self.proton.is_signed_in() {
            return own;
        }
        let reading = {
            let mut state = self.state();
            let outdated = state.contacts.as_ref().is_none_or(|(at, _)| now_ms() - at > CONTACTS_MS);
            if outdated && state.contacts_refresh.is_none() {
                let (me, session) = (self.me(), state.session);
                state.contacts_refresh = Some(self.start((), async move { me.read_contacts(session).await }));
            }
            state.contacts_refresh.clone().filter(|_| state.contacts.is_none())
        };
        if let Some(reading) = reading {
            reading.await;
        }
        let mine: HashSet<String> = own.iter().map(|contact| contact.email.to_lowercase()).collect();
        let known = self.state().contacts.clone().map(|(_, list)| list).unwrap_or_default();
        own.into_iter().chain(known.into_iter().filter(|(email, _)| !mine.contains(&email.to_lowercase())).map(|(email, name)| Contact { email, name, is_you: false })).collect()
    }

    async fn read_contacts(&self, session: u64) {
        let found = self.proton.contacts().await;
        let mut state = self.state();
        if state.session != session {
            return; // signed out meanwhile: not this account's any more
        }
        match found {
            Ok(list) => {
                let mut seen = HashSet::new();
                let list: Vec<(String, String)> = list.into_iter().filter(|contact| seen.insert(contact.email.to_lowercase())).map(|contact| (contact.email, contact.name)).collect();
                log::info!("[contacts] {} contact address(es) for the guest search", list.len());
                state.contacts = Some((now_ms(), list));
            }
            Err(error) => {
                log::warn!("[contacts] could not read the contacts: {error}");
                let known = state.contacts.take().map(|(_, list)| list).unwrap_or_default();
                state.contacts = Some((now_ms() - CONTACTS_MS + CONTACTS_RETRY_MS, known));
            }
        }
        state.contacts_refresh = None;
    }

    /// Somebody's busy times between two moments (unix ms). Yours come from the local copy; others' from Proton, which only
    /// shares them inside an organization.
    pub async fn busy_times(&self, email: &str, from: i64, to: i64) -> Busy {
        if to <= from {
            return None;
        }
        let end = to.min(from + LONGEST_WINDOW_MS);
        if self.is_own_address(email) {
            return self.own_busy_times(from, end).ok();
        }
        let key = email.to_lowercase();
        loop {
            if !self.proton.is_signed_in() {
                return None;
            }
            let lookup = {
                let mut state = self.state();
                if let Some(answer) = known_answer(state.busy.get(&key), from, end) {
                    return answer;
                }
                // One lookup for each guest at a time: its answer serves this request too, if it covers the window.
                match state.busy_lookups.get(&key) {
                    Some(running) => running.clone(),
                    None => {
                        let (me, guest, session) = (self.me(), email.to_string(), state.session);
                        let lookup = self.start((), async move { me.look_up_busy(guest, (from, end), session).await });
                        state.busy_lookups.insert(key.clone(), lookup.clone());
                        lookup
                    }
                }
            };
            lookup.await;
        }
    }

    async fn look_up_busy(&self, email: String, window: (i64, i64), session: u64) {
        let key = email.to_lowercase();
        let answer = match self.proton.busy_schedule(&email, window.0.div_euclid(1000), (window.1 + 999).div_euclid(1000), &zones::local()).await {
            Ok(schedule) if schedule.accessible => Answer::Busy(schedule.slots.iter().map(|slot| BusyPeriod { start: slot.start * 1000, end: slot.end * 1000, all_day: slot.all_day, tentative: false }).collect()),
            Ok(_) => Answer::NotShared,
            Err(error) => {
                log::warn!("[availability] Proton did not answer a busy-times lookup: {error}");
                Answer::Failed
            }
        };
        let mut state = self.state();
        state.busy_lookups.remove(&key);
        if state.session == session {
            state.busy.insert(key, Known { at: now_ms(), window, answer });
            if state.busy.len() > 200 {
                state.busy.shift_remove_index(0);
            }
        }
    }

    /// Every ticked calendar that counts towards availability, series expanded.
    fn own_busy_times(&self, from: i64, end: i64) -> Result<BusyTimes> {
        let known = self.state().own_busy.clone().filter(|own| now_ms() - own.at < OWN_BUSY_MS && own.window.0 <= from && own.window.1 >= end);
        let periods = match known {
            Some(known) => known.periods,
            None => {
                let own = self.addresses();
                let mut periods = Vec::new();
                for calendar in self.synced_calendars()?.into_iter().filter(|calendar| self.is_opaque(calendar)) {
                    for row in self.mirror.events(&calendar.proton_calendar_id, false)? {
                        // (a day of room on either side: the row's times are the first occurrence's)
                        if !touches_window(row.start_timestamp, row.end_timestamp, rule_in(&row.serialized_ics).as_deref(), (from - DAY).div_euclid(1000), (end + DAY).div_euclid(1000), None) {
                            continue;
                        }
                        match busy_periods(&row.serialized_ics, from - DAY, end + DAY, &own) {
                            Ok(found) => periods.extend(found.into_iter().map(in_local_time)),
                            Err(error) => log::warn!("[availability] an event could not be read for free/busy: {}", secret(error)),
                        }
                    }
                }
                self.state().own_busy = Some(OwnBusy { at: now_ms(), window: (from, end), periods: periods.clone() });
                periods
            }
        };
        Ok(BusyTimes { periods: merge_busy_periods(&periods, from, end), end })
    }
}

/// What is known about a guest, if it is recent enough and covers the window. `Some(None)`: not shared, or no answer.
fn known_answer(known: Option<&Known>, from: i64, end: i64) -> Option<Busy> {
    let known = known?;
    let recent = |ms: i64| now_ms() - known.at < ms;
    match &known.answer {
        Answer::Busy(periods) => (recent(BUSY_MS) && known.window.0 <= from && known.window.1 >= end).then(|| Some(BusyTimes { periods: merge_busy_periods(periods, from, end), end })),
        Answer::NotShared => recent(NOT_SHARED_MS).then_some(None),
        Answer::Failed => recent(NO_ANSWER_MS).then_some(None),
    }
}
