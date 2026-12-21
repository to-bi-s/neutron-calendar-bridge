//! Answers that guests outside Proton send by email. Proton writes them into the meeting only when the reply is opened in
//! its own mail app; this does it for the replies that arrived since the last time.
//!
//! Upstream: client/src/emailed-answers.ts `applyEmailedAnswers`.

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use super::{
    Client,
    invitations::{Acted, Failure, Mode},
    mailbox::{ALL_MAIL, AnswerOutcome, Calendars, EmailInfo, EmailedAnswer, FileMethod, Found, PAGE_SIZE, SPAM, arrived, info, is_outage, is_transient, may_have_calendar_file, note_of, skip_reason, without_content},
};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AnswersToLookFor {
    /// Emails that arrived at or after this time (unix seconds).
    pub since: i64,
    /// At most this many lists of 100 emails.
    pub max_pages: u32,
    /// At most this many emails opened, so that a sync is not held up.
    pub max_opened: u32,
    /// No more emails opened after this long (at least one).
    pub budget_ms: i64,
    /// Message-IDs of invitations this account sent: a reply in Spam counts only when it answers one of them.
    pub replies_to: Vec<String>,
    /// Also look again from here up to `since`: a reply taken out of Spam keeps its time of arrival.
    pub look_back_from: Option<i64>,
}

impl Default for AnswersToLookFor {
    fn default() -> Self {
        AnswersToLookFor { since: 0, max_pages: 5, max_opened: 25, budget_ms: 20_000, replies_to: Vec::new(), look_back_from: None }
    }
}

/// An email with a calendar file that is none of this feature's business.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "suites", derive(serde::Deserialize))]
#[serde(rename_all = "camelCase")]
pub struct IgnoredEmail {
    pub message_id: String,
    pub from: String,
    pub subject: String,
    pub why: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FoundAnswers {
    pub answers: Vec<EmailedAnswer>,
    pub ignored: Vec<IgnoredEmail>,
    /// Up to when every email is dealt with (unix seconds): where to start next time.
    pub cursor: i64,
    pub opened: u32,
    /// A limit was reached: there is more for the next time.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
    /// Stopped early; the cursor stays before that email.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// How long an email dealt with is remembered (after a restart the cursor does).
const REMEMBERED_SECONDS: i64 = 7 * 24 * 3600;
/// An email that failed this often is given up, so that it cannot hold up the rest.
const MAX_FAILURES: u32 = 3;
/// Outages stop a run without blaming the email, but not for ever.
const MAX_OUTAGES: u32 = 20;
const MAX_OUTAGE_SECONDS: i64 = 12 * 3600;

#[derive(Clone, Copy)]
struct Pass {
    from: i64,
    reached: i64,
}

/// Kept while the app runs.
#[derive(Default)]
pub(super) struct Memory {
    processed: HashMap<String, i64>,
    failures: HashMap<String, u32>,
    outages: HashMap<String, (u32, i64)>,
    dry_run: bool,
    /// Spam that answers no invitation of this account. (Not "processed": taken out of Spam, it is read after all.)
    spam: HashMap<String, i64>,
    /// How far a pass over older emails, and one over Spam, got.
    look_back: Option<Pass>,
    spam_pass: Option<Pass>,
}

impl Memory {
    fn finish(&mut self, found: &mut FoundAnswers, id: &str, time: i64, main: bool) {
        self.processed.insert(id.into(), time);
        if main {
            self.failures.remove(id);
            self.outages.remove(id);
            found.cursor = found.cursor.max(time);
        }
    }
}

#[derive(Clone, Copy)]
struct Scan {
    label: &'static str,
    from: i64,
    /// The cursor follows this pass.
    main: bool,
    until: Option<i64>,
}

enum Stop {
    Limit,
    Failed(Failure),
}

impl From<Failure> for Stop {
    fn from(failure: Failure) -> Self {
        Stop::Failed(failure)
    }
}

fn answers_one_of(message: &Json, ids: &HashSet<String>) -> bool {
    static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^<>\s]+>|[^<>\s,]+@[^<>\s,]+").expect("pattern"));
    ["In-Reply-To", "References"].iter().any(|header| {
        let value = &message["ParsedHeaders"][*header];
        let texts = value.as_array().map_or_else(|| vec![value], |list| list.iter().collect());
        texts.iter().filter_map(|text| text.as_str()).flat_map(|text| ID.find_iter(text)).any(|id| ids.contains(&bare(id.as_str())))
    })
}

fn bare(id: &str) -> String {
    id.trim_start_matches('<').trim_end_matches('>').to_lowercase()
}

impl Client {
    /// Looks at the emails with a calendar file that arrived since the last time, and writes the answers of guests outside
    /// Proton into the meetings you organize. In a dry run they are only reported.
    pub async fn apply_emailed_answers(&self, wanted: &AnswersToLookFor) -> crate::error::Result<FoundAnswers> {
        self.account()?;
        let memory = &mut *self.answers.lock().await;
        let now = self.control.now().div_euclid(1000);
        // What a dry run only reported is applied once it is switched off.
        let dry_run = self.mode() == Mode::DryRun;
        if memory.dry_run != dry_run {
            *memory = Memory { dry_run, ..Default::default() };
        }
        memory.processed.retain(|_, time| *time >= now - REMEMBERED_SECONDS);
        memory.spam.retain(|_, time| *time >= now - REMEMBERED_SECONDS);
        let processed = &memory.processed;
        memory.failures.retain(|id, _| !processed.contains_key(id));
        memory.outages.retain(|id, _| !processed.contains_key(id));

        let mut found = FoundAnswers { cursor: wanted.since, ..Default::default() };
        let run = async {
            let mut calendars = None;
            let ids: HashSet<String> = wanted.replies_to.iter().map(|id| bare(id)).filter(|id| !id.is_empty()).collect();
            let started = self.control.now();
            let mut reached = wanted.since;
            self.scan(memory, &mut found, &mut calendars, wanted, &ids, started, Scan { label: ALL_MAIL, from: wanted.since, main: true, until: None }, &mut reached).await?;
            // Then Spam, and what left it since. A pass cut short goes on where it was.
            let back = wanted.look_back_from.filter(|&from| from < wanted.since);
            if !ids.is_empty() {
                let from = wanted.look_back_from.map_or(wanted.since, |from| from.min(wanted.since));
                let mut pass = memory.spam_pass.filter(|pass| pass.from == from).unwrap_or(Pass { from, reached: from });
                let scan = Scan { label: SPAM, from: pass.reached, main: false, until: None };
                let result = self.scan(memory, &mut found, &mut calendars, wanted, &ids, started, scan, &mut pass.reached).await;
                memory.spam_pass = result.is_err().then_some(pass);
                result?;
            }
            if let Some(from) = back {
                let mut pass = memory.look_back.filter(|pass| pass.from == from).unwrap_or(Pass { from, reached: from });
                let scan = Scan { label: ALL_MAIL, from: pass.reached, main: false, until: Some(wanted.since) };
                let result = self.scan(memory, &mut found, &mut calendars, wanted, &ids, started, scan, &mut pass.reached).await;
                memory.look_back = result.is_err().then_some(pass);
                result?;
            }
            Ok::<_, Stop>(())
        };
        if let Err(stop) = run.await {
            match stop {
                Stop::Limit => found.more = true,
                Stop::Failed(failure) => found.error = Some(failure.to_string()),
            }
        }
        Ok(found)
    }

    async fn scan(&self, memory: &mut Memory, found: &mut FoundAnswers, calendars: &mut Option<Calendars>, wanted: &AnswersToLookFor, ids: &HashSet<String>, started: i64, scan: Scan, reached: &mut i64) -> Result<(), Stop> {
        let spam = scan.label == SPAM;
        let now = started.div_euclid(1000);
        // Each list starts at the newest email seen, so that one moved meanwhile cannot shift another out of view. Only a
        // whole page from the same second takes a page number.
        let (mut begin, mut page) = (scan.from, 0);
        for _ in 0..wanted.max_pages {
            let messages = self.list_messages(scan.label, begin, false, page).await?;
            for listed in &messages {
                let (id, time) = (listed["ID"].as_str().unwrap_or(""), arrived(listed));
                if scan.until.is_some_and(|until| time >= until) {
                    return Ok(());
                }
                let before = std::mem::replace(reached, (*reached).max(time));
                if memory.processed.contains_key(id) || spam && memory.spam.contains_key(id) {
                    continue;
                }
                let early = if may_have_calendar_file(listed) { skip_reason(listed, spam) } else { Some("") };
                let unopened = |reason: String| EmailedAnswer::new(EmailInfo { to: String::new(), ..info(listed) }, AnswerOutcome::Skipped, Some(reason));
                if let Some(reason) = early {
                    if !reason.is_empty() {
                        found.answers.push(unopened(reason.into()));
                    }
                    memory.finish(found, id, time, scan.main);
                    continue;
                }
                if found.opened >= wanted.max_opened || found.opened > 0 && self.control.now() - started > wanted.budget_ms {
                    *reached = before;
                    return Err(Stop::Limit);
                }
                let open = async {
                    let message = self.message(id).await?;
                    found.opened += 1;
                    if spam && !answers_one_of(&message, ids) {
                        return Ok(false);
                    }
                    if calendars.is_none() {
                        *calendars = Some(self.own_calendars().await?);
                    }
                    let (answers, ignored) = self.answers_in(calendars.as_ref().unwrap_or(&Calendars::new()), &message, spam).await?;
                    found.answers.extend(answers);
                    found.ignored.extend(ignored);
                    Acted::Ok(true)
                };
                match open.await {
                    Ok(true) => {}
                    Ok(false) => {
                        memory.spam.insert(id.into(), time);
                        continue;
                    }
                    Err(failure) if is_outage(&failure) => {
                        let (runs, since) = memory.outages.entry(id.into()).or_insert((0, now));
                        *runs += 1;
                        if *runs < MAX_OUTAGES || now - *since < MAX_OUTAGE_SECONDS {
                            *reached = before;
                            return Err(failure.into()); // tried again next time
                        }
                        found.answers.push(unopened(format!("could not be processed ({failure}), given up after {runs} tries over {} h", (now - *since + 1800) / 3600)));
                    }
                    Err(failure) => {
                        let failures = memory.failures.entry(id.into()).or_default();
                        *failures += 1;
                        if *failures < MAX_FAILURES {
                            *reached = before;
                            return Err(failure.into());
                        }
                        found.answers.push(unopened(format!("could not be processed ({}), given up after {failures} tries", without_content(&failure.to_string()))));
                    }
                }
                memory.finish(found, id, time, scan.main);
            }
            if messages.len() < PAGE_SIZE {
                return Ok(());
            }
            let newest = messages.last().map_or(begin, arrived);
            (begin, page) = if newest > begin { (newest, 0) } else { (begin, page + 1) };
        }
        Err(Stop::Limit)
    }

    /// The answers in one email: one for each calendar file that is one.
    async fn answers_in(&self, calendars: &Calendars, message: &Json, spam: bool) -> Acted<(Vec<EmailedAnswer>, Vec<IgnoredEmail>)> {
        let email = info(message);
        let skipped = |reason: String| EmailedAnswer::new(email.clone(), AnswerOutcome::Skipped, Some(reason));
        let ignored = |why: String| IgnoredEmail { message_id: email.message_id.clone(), from: email.from.clone(), subject: email.subject.clone(), why };
        let (mut answers, mut others) = (Vec::new(), Vec::new());
        if let Some(reason) = skip_reason(message, spam) {
            return Ok((if reason.is_empty() { answers } else { vec![skipped(reason.into())] }, others));
        }
        if email.to.is_empty() {
            return Ok((vec![skipped("the email does not say which of your addresses it was sent to".into())], others));
        }
        let mut seen = HashSet::new();
        for attachment in Self::calendar_attachments(message) {
            let file = match self.calendar_file(message, &attachment, &[FileMethod::Reply, FileMethod::Counter], "answer").await {
                Ok(Found::File(file)) => file,
                Ok(Found::Other(method)) => {
                    others.push(ignored(format!("not an answer ({method})")));
                    continue;
                }
                Ok(Found::Refused(reason)) => {
                    answers.push(skipped(reason));
                    continue;
                }
                Err(failure) if is_transient(&failure) => return Err(failure),
                Err(failure) => {
                    answers.push(skipped(format!("the calendar file could not be read ({})", without_content(&failure.to_string()))));
                    continue;
                }
            };
            // (the same answer again, as invite.ics next to a text/calendar part)
            if !file.event.uid().is_empty() && !seen.insert(file.event.uid().to_string()) {
                continue;
            }
            match self.check_reply(calendars, arrived(message), &file, &email, true, &HashMap::new()).await?.answer {
                Ok(answer) => answers.push(EmailedAnswer { comment: note_of(&file.event, None), ..answer }),
                Err(why) => others.push(ignored(why)),
            }
        }
        Ok((answers, others))
    }
}
