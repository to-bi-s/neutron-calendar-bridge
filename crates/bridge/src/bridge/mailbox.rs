//! Emails about meetings: those sent (listed on the Overview), answers guests emailed, and filing what is dealt with.
//! Nothing here makes a sync fail.

use proton_calendar::{
    client::{AnswerOutcome, AnswersToLookFor, Destination, EmailKind, EmailRecord, EmailedAnswer, EmailsToFile, FilingOutcome, GoneMeeting, Sending},
    email::Method,
    time::{DAY, DateTime, HOUR},
};
use serde_json::{Value as Json, json};

use super::{Bridge, EmailsStatus};
use crate::{
    config::{AnswersCursor, EmailMode, EmailsAfter, SENT_INVITATION_IDS_MAX, SentInvitation},
    logs::secret,
    notices::{Notice, Page},
    now_ms,
    proton::{Feature, Kind},
    t, tn,
};

/// Guests' emailed answers (seconds): how far back the first look goes, and how much each look repeats …
const FIRST_LOOK_S: i64 = 30 * DAY / 1000;
const OVERLAP_S: i64 = 10 * 60;
/// … and how far, and how often, for replies taken out of Spam (they keep their time of arrival).
const LOOK_BACK_S: i64 = 7 * DAY / 1000;
const LOOK_BACK_EVERY_MS: i64 = 6 * HOUR;
/// Emails about a meeting that left your calendars count as dealt with for this long.
const GONE_MS: i64 = 30 * DAY;

fn word<T: serde::Serialize>(value: T) -> String {
    serde_json::to_value(value).ok().and_then(|value| value.as_str().map(str::to_string)).unwrap_or_default()
}

/// Of an ISO time as the library writes it.
fn moment(text: &str) -> Option<i64> {
    let part = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let seconds = DateTime::new(part(0, 4)?, part(5, 7)?, part(8, 10)?, part(11, 13)?, part(14, 16)?, part(17, 19)?).to_unix_ms();
    Some(seconds + part(20, 23).unwrap_or(0))
}

impl Bridge {
    fn list_email(&self, entry: Json) {
        let mut state = self.state();
        state.recent_emails.push_front(entry);
        state.recent_emails.truncate(20);
    }

    /// An email about a meeting was sent, held back or failed: for the log and the Overview.
    pub fn record_email(&self, record: &EmailRecord) {
        let kind = word(record.kind);
        let mut entry = json!({
            "at": moment(&record.at).unwrap_or_else(now_ms), "method": record.method, "kind": kind, "answer": record.answer, "from": record.from, "to": record.to, "subject": record.subject,
            "eventTitle": record.event_title, "outcome": record.outcome, "detail": record.detail
        });
        if let Some(fields) = entry.as_object_mut() {
            fields.retain(|_, value| !value.is_null());
        }
        self.list_email(entry);
        if let Some(id) = record.external_id.clone().filter(|_| record.outcome == Sending::Sent && record.method == Method::Request) {
            // Guests answer this email: a reply to it counts even when it lands in Spam.
            self.config.update(|config| {
                config.sent_invitation_ids.retain(|sent| sent.id != id);
                config.sent_invitation_ids.push(SentInvitation { id, at: now_ms() });
                let extra = config.sent_invitation_ids.len().saturating_sub(SENT_INVITATION_IDS_MAX);
                config.sent_invitation_ids.drain(..extra);
            });
        }
        let to: Vec<String> = record.to.iter().map(|to| format!("{}{}", to.email, to.delivery.map(|delivery| format!(" ({})", word(delivery))).unwrap_or_default())).collect();
        log::info!(
            "[invitations] {}: {} {} from {} to {} for \"{}\"{}{}",
            word(record.outcome),
            word(record.method),
            record.answer.map_or(kind, |answer| answer.partstat().into()),
            record.from,
            to.join(", "),
            secret(&record.event_title),
            record.recurrence_id.as_ref().map(|id| format!(" (occurrence {id})")).unwrap_or_default(),
            record.detail.as_ref().filter(|detail| !detail.is_empty()).map(|detail| format!(" - {detail}")).unwrap_or_default()
        );
        if let Some(preview) = &record.preview {
            let text = format!("\nSubject: {}\n\n{}\n\n{}", record.subject, preview.body, preview.ics);
            log::info!("[invitations] dry run, the email that would have been sent (shown with detailed logging):{}", secret(text));
        }
    }

    /// Emails Proton refused during a slow-down, after the change itself was saved, go out with the next pass. One that
    /// waited for more than a day is given up.
    pub(super) async fn send_waiting_emails(&self) {
        if self.proton.waiting_emails() == 0 {
            return;
        }
        match self.proton.send_waiting_emails().await {
            Ok((sent, waiting, given_up)) => {
                if sent > 0 || given_up > 0 {
                    log::info!("[invitations] emails that waited for the slow-down: {sent} sent, {given_up} given up, {waiting} still waiting");
                }
                if given_up > 0 {
                    let body = tn!("{count} email waited too long for Proton and was not sent. The Overview lists it.", "{count} emails waited too long for Proton and were not sent. The Overview lists them.", given_up);
                    self.notify_about("emails-given-up", t!("Not every guest was emailed"), body, Page::Overview);
                }
            }
            Err(error) => match error.kind {
                Kind::SessionExpired => self.recover_session(), // (they go out once signed in again)
                Kind::AppVersion => self.note_app_version_refused(&error.message),
                _ => log::warn!("[invitations] could not send the emails that waited for the slow-down: {error}"),
            },
        }
    }

    // ── Answers by email ───────────────────────────────────────────────────────

    /// Applies answers that guests outside Proton emailed, as Proton Mail does when you open them. A developer option.
    /// False: there is more to look at, or it went wrong; the next pass goes on.
    pub(super) async fn apply_emailed_answers(&self) -> bool {
        let config = self.config.load();
        if !config.developer_mode || !config.apply_emailed_answers || !self.proton.can(Feature::EmailedAnswers) {
            return true;
        }
        let account = self.proton.username().unwrap_or_default();
        let dry_run = Self::email_mode(&config) == EmailMode::DryRun;
        let saved = config.emailed_answers_cursor.as_ref().filter(|cursor| cursor.account == account).map(|cursor| cursor.cursor);
        let now = now_ms();
        // Never further back than the first look (the option may have been off for months).
        let earliest = now.div_euclid(1000) - FIRST_LOOK_S;
        let (start, look_back_from) = {
            let mut state = self.state();
            let of_dry_run = state.answers_dry_run.as_ref().filter(|(known, _)| dry_run && *known == account).map(|(_, cursor)| *cursor);
            let start = of_dry_run.or(saved);
            if start.is_some() && state.answers_look_back_from.is_none() && now - state.answers_looked_back_at >= LOOK_BACK_EVERY_MS {
                // (the same start until it is done)
                state.answers_look_back_from = Some(earliest.max(now.div_euclid(1000) - LOOK_BACK_S));
            }
            (start, state.answers_look_back_from.filter(|_| start.is_some()))
        };
        let since = start.map_or(earliest, |start| earliest.max(start - OVERLAP_S));
        let wanted = AnswersToLookFor { since, replies_to: config.sent_invitation_ids.into_iter().map(|sent| sent.id).collect(), look_back_from, ..Default::default() };
        let found = match self.proton.apply_emailed_answers(&wanted).await {
            Ok(found) => found,
            Err(error) => {
                log::warn!("[invitations] could not read emailed answers: {error}");
                return false;
            }
        };
        let done = found.error.is_none() && !found.more;
        if look_back_from.is_some() && done {
            let mut state = self.state();
            (state.answers_looked_back_at, state.answers_look_back_from) = (now, None);
        }
        found.answers.iter().for_each(|answer| self.record_emailed_answer(answer));
        for ignored in &found.ignored {
            log::info!("[invitations] email ignored: \"{}\" from {}: {}", secret(&ignored.subject), ignored.from, ignored.why);
        }
        if found.opened > 0 {
            let count = |outcome: AnswerOutcome| found.answers.iter().filter(|answer| answer.outcome == outcome).count();
            log::info!(
                "[invitations] emailed answers: {} email(s) with a calendar file read; {} applied, {} dry run, {} skipped, {} ignored{}",
                found.opened,
                count(AnswerOutcome::Applied),
                count(AnswerOutcome::DryRun),
                count(AnswerOutcome::Skipped),
                found.ignored.len(),
                if found.more { "; more next sync" } else { "" }
            );
        }
        if let Some(error) = &found.error {
            log::warn!("[invitations] reading emailed answers stopped early (tried again next sync): {error}");
        }
        let cursor = start.unwrap_or(since).max(found.cursor);
        self.state().answers_dry_run = dry_run.then(|| (account.clone(), cursor));
        if !dry_run && Some(cursor) != saved {
            self.config.update(|config| config.emailed_answers_cursor = Some(AnswersCursor { account, cursor }));
        }
        done
    }

    /// For the log and the Overview.
    pub fn record_emailed_answer(&self, answer: &EmailedAnswer) {
        let email = &answer.email;
        let reason = answer.reason.as_deref().unwrap_or("");
        let note = answer.comment.as_deref().filter(|comment| !comment.is_empty());
        let details: Vec<String> = [
            match answer.outcome {
                AnswerOutcome::Skipped => Some(format!("Not applied: {reason}")),
                AnswerOutcome::DryRun => Some("Dry run: not applied in Proton".into()),
                AnswerOutcome::Applied => None,
            },
            note.map(|note| t!("Note from {guest}: {note}", guest = email.from, note = note)),
        ].into_iter().flatten().collect();
        let title = answer.event_title.as_deref().filter(|title| !title.is_empty());
        let mut entry = json!({
            "at": now_ms(), "method": "REPLY", "kind": "received", "from": email.from, "to": if email.to.is_empty() { json!([]) } else { json!([{ "email": email.to, "name": "" }]) },
            "subject": email.subject, "eventTitle": title.unwrap_or(&email.subject), "outcome": answer.outcome
        });
        if let Some(answer) = answer.answer {
            entry["answer"] = answer.into();
        }
        if !details.is_empty() {
            entry["detail"] = details.join(" — ").into();
        }
        self.list_email(entry);
        let meeting = title.map(|title| format!(" for \"{}\"", secret(title))).or_else(|| answer.event_uid.as_ref().map(|uid| format!(" for {uid}"))).unwrap_or_default();
        let what = format!(
            "{} from {} to {}{meeting} (email of {}, \"{}\"){}",
            answer.answer.unwrap_or("answer"),
            email.from,
            if email.to.is_empty() { "?" } else { &email.to },
            email.received_at,
            secret(&email.subject),
            note.map(|note| format!(", with a note {}", secret(note))).unwrap_or_default()
        );
        match answer.outcome {
            AnswerOutcome::Applied => log::info!("[invitations] received: {what}, applied in Proton"),
            AnswerOutcome::DryRun => log::info!("[invitations] dry run: received {what}, would be applied"),
            AnswerOutcome::Skipped => log::info!("[invitations] received: {what}, not applied: {reason}"),
        }
    }

    // ── Filing ─────────────────────────────────────────────────────────────────

    /// Moves emails about meetings that are dealt with from the Inbox to where the settings say. At the end of a pass, so
    /// that what changed in it counts. False: it stopped early; the next pass looks again.
    pub(super) async fn file_emails(&self) -> bool {
        let config = self.config.load();
        let now = now_ms();
        let (changed, gone_meetings) = {
            let mut state = self.state();
            let changed: Vec<String> = std::mem::take(&mut state.emails_changed).into_iter().collect();
            state.emails_gone.retain(|_, at| now - *at <= GONE_MS);
            (changed, state.emails_gone.iter().map(|(uid, at)| GoneMeeting { uid: uid.clone(), at: at.div_euclid(1000) }).collect())
        };
        let (move_to, destination) = match config.calendar_emails_after {
            EmailsAfter::Leave => return true,
            EmailsAfter::Trash => (Destination::Trash, "Bin".to_string()),
            EmailsAfter::Archive => (Destination::Archive, "Archive".into()),
            EmailsAfter::Folder => (Destination::Folder, config.calendar_emails_folder.clone()),
        };
        if !self.proton.can(Feature::CalendarEmails) {
            return true;
        }
        let wanted = EmailsToFile { move_to, folder_name: config.calendar_emails_folder, changed_uids: changed.clone(), gone_meetings, ..Default::default() };
        let mut status = self.state().emails_status.clone().unwrap_or_default();
        status.would_move = 0;
        let keep_changed = || self.state().emails_changed.extend(changed.iter().cloned()); // (checked first again next time)
        let finished;
        match self.proton.file_emails(&wanted).await {
            Ok(filed) => {
                if filed.error.is_some() {
                    keep_changed();
                }
                finished = filed.error.is_none() && !filed.more;
                if let Some(folder) = &filed.folder_created {
                    log::info!("[mail] created the folder \"{folder}\"");
                }
                let named = |kind: Option<EmailKind>, title: &str, subject: &str, from: &str| {
                    format!("{} \"{}\" from {from}", kind.map_or_else(|| "email".into(), word), secret(if title.is_empty() { subject } else { title }))
                };
                let mut moved = 0;
                for entry in &filed.filed {
                    let place = if entry.destination == "Trash" { "Bin" } else { &entry.destination };
                    let what = named(Some(entry.kind), &entry.event_title, &entry.email.subject, &entry.email.from);
                    match entry.outcome {
                        FilingOutcome::Moved => {
                            moved += 1;
                            log::info!("[mail] moved to {place}: {what} ({})", entry.why);
                        }
                        FilingOutcome::DryRun => log::info!("[mail] dry run, would move to {place}: {what} ({})", entry.why),
                        FilingOutcome::Failed => log::warn!("[mail] could not move to {place}: {what}: {}", entry.error.as_deref().unwrap_or("refused")),
                    }
                }
                self.state().emails_moved += moved;
                for entry in &filed.left {
                    let note = entry.note.as_deref().filter(|note| !note.is_empty());
                    log::info!("[mail] left in the Inbox: {}: {}{}", named(entry.kind, &entry.event_title, &entry.subject, &entry.from), entry.why, note.map(|note| format!(" — {}", secret(note))).unwrap_or_default());
                    if let Some(note) = note {
                        self.list_email(json!({
                            "at": now_ms(), "method": "REPLY", "kind": "received", "from": entry.from, "to": [], "subject": entry.subject,
                            "eventTitle": if entry.event_title.is_empty() { &entry.subject } else { &entry.event_title }, "outcome": "note",
                            "detail": t!("Note from {guest}: {note}", guest = entry.from, note = note)
                        }));
                    }
                }
                if moved > 0 || !filed.left.is_empty() {
                    log::info!("[mail] emails about meetings: {moved} moved to {destination}, {} waiting, {} left for you{}", filed.waiting, filed.left_count, if filed.more { "; more next sync" } else { "" });
                }
                let no_folder = filed.folder_error.is_some();
                status.problem = filed.folder_error.or_else(|| filed.error.map(|error| format!("stopped early (tried again next sync): {error}")));
                (status.waiting, status.left, status.would_move) = (filed.waiting, filed.left_count, filed.would_move);
                if let Some(problem) = status.problem.clone().filter(|_| no_folder && self.state().emails_problem != status.problem) {
                    self.notify(Notice::new(format!("mail:{problem}"), t!("Emails About Meetings"), problem, Page::Settings));
                }
            }
            Err(error) => {
                keep_changed();
                finished = false;
                status.problem = Some(format!("could not look at the Inbox: {error}"));
            }
        }
        {
            let mut state = self.state();
            if let Some(problem) = status.problem.as_ref().filter(|_| state.emails_problem != status.problem) {
                log::warn!("[mail] emails about meetings: {problem}");
            }
            state.emails_problem = status.problem.clone();
            state.emails_status = Some(EmailsStatus { at: now_ms(), moved: state.emails_moved, destination, ..status });
        }
        self.changed();
        finished
    }
}
