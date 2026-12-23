//! The window's pages beside Settings: Overview, an account's calendars, the page a calendar app is set up on, and
//! the one about the app. Each shows what the simple window's page of that name shows, from the same state, and
//! does what it does by the same calls (crates/ui/src/window/, whose texts these are, so that the catalogs
//! translate them here too).

use super::*;

/// The colours of what is well, what is working, what needs a look, what is wrong, and what is off.
pub(super) const GREEN: u32 = 0x10b981;
pub(super) const BLUE: u32 = 0x4b9dff;
pub(super) const YELLOW: u32 = 0xf5b83d;
pub(super) const RED: u32 = 0xdc3f63;
pub(super) const GREY: u32 = 0x9aa0b0;

/// A moment as the state gives it: thousandths of a second since 1970, or (the emails' log) a written date.
fn moment(at: &Json) -> Option<chrono::DateTime<chrono::Local>> {
    match at {
        Json::Number(number) => number.as_f64().filter(|at| *at > 0.0).and_then(|at| chrono::DateTime::from_timestamp_millis(at as i64)).map(|at| at.with_timezone(&chrono::Local)),
        Json::String(text) => chrono::DateTime::parse_from_rfc3339(text).ok().map(|at| at.with_timezone(&chrono::Local)),
        _ => None,
    }
}

/// How an account stands, as the dot beside its name says it (accounts.rs of the simple window: `account_dot`):
/// its colour, its name, and whether it turns. Only calendars that are synced and still there count.
pub(super) fn account_dot(account: &Json) -> (u32, &'static str, bool) {
    let health = account["health"].as_str().unwrap_or("");
    let calendars: Vec<&Json> = account["calendars"].as_array().into_iter().flatten().filter(|calendar| calendar["syncEnabled"] != false && calendar["removed"] != true).collect();
    let any = |status: &str| calendars.iter().any(|calendar| calendar["status"] == status);
    if account["signedIn"] != true {
        return if health == "connecting" { (BLUE, "Connecting", true) } else { (GREY, "Signed Out", false) };
    }
    if health == "error" || any("error") {
        (RED, "Problem", false)
    } else if health == "syncing" || health == "connecting" {
        if any("warning") {
            (YELLOW, "Syncing — Needs Attention", true)
        } else if account["verifiedThisRun"] == false {
            (BLUE, "Connecting", true)
        } else {
            (GREEN, "Syncing", true)
        }
    } else if any("warning") {
        (YELLOW, "Needs Attention", false)
    } else {
        (GREEN, "In Sync", false)
    }
}

/// A dot of a state's colour; one that turns is a ring with a gap.
pub(super) fn dot(ui: &mut Ui, middle: Vec2, size: f32, colour: u32, turning: bool) {
    let rect = Rect::from_center_size(middle, vec2(size, size));
    if turning {
        let turn = ui.ctx.time as f32 * 5.0;
        ui.painter().fill(rect, Corner::Capsule, Color::hex(colour).alpha(0.3));
        let at = vec2(middle.x + turn.cos() * size * 0.36, middle.y + turn.sin() * size * 0.36);
        ui.painter().fill(Rect::from_center_size(at, vec2(size * 0.42, size * 0.42)), Corner::Capsule, Color::hex(colour));
        ui.ctx.request_repaint_after(std::time::Duration::from_millis(33));
    } else {
        ui.painter().fill(rect, Corner::Capsule, Color::hex(colour));
    }
}

/// A small round button with one of the window's own signs: 0 the two arrows of "sync", 1 a clock ("queued").
fn sign_button(ui: &mut Ui, id: Id, sign: usize, hint: &str) -> bool {
    let rect = ui.allocate(vec2(28.0, 28.0));
    let touched = ui.interact(id, rect, Sense::Click);
    let ink = ui.surface.text_color();
    if touched.hovered {
        ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
        ui.painter().fill(rect, Corner::Capsule, ink.alpha(0.1));
        tooltip(ui.ctx, touched.id, rect, hint);
    }
    match sign {
        0 => foot_icon(ui, 0, rect.center(), ink.alpha(if touched.hovered { 1.0 } else { 0.7 })),
        _ => {
            let (middle, ink) = (rect.center(), ink.alpha(0.7));
            let face = if ui.ctx.theme.dark { Color::hex(0x1b1830) } else { Color::WHITE };
            ui.painter().fill(Rect::from_center_size(middle, vec2(16.0, 16.0)), Corner::Capsule, ink);
            ui.painter().fill(Rect::from_center_size(middle, vec2(13.0, 13.0)), Corner::Capsule, face);
            ui.painter().line(middle, vec2(middle.x, middle.y - 4.4), 1.5, ink);
            ui.painter().line(middle, vec2(middle.x + 3.2, middle.y + 1.6), 1.5, ink);
        }
    }
    touched.clicked
}

impl Window {
    pub(super) fn accounts(&self) -> Vec<Json> {
        self.state["accounts"].as_array().cloned().unwrap_or_default()
    }

    /// The account whose calendars, setup and emails are shown: the one chosen, or the first.
    pub(super) fn shown_account(&self) -> Option<Json> {
        let accounts = self.accounts();
        self.selected.as_ref().and_then(|id| accounts.iter().find(|account| account["accountId"] == id.as_str())).or(accounts.first()).cloned()
    }

    /// An account's name: its label, else its address, else a word for it.
    pub(super) fn name_of(&self, account: &Json) -> String {
        ["accountLabel", "username"].iter().find_map(|key| account[*key].as_str().filter(|name| !name.is_empty())).map_or_else(|| self.t("Proton Account"), str::to_string)
    }

    /// A setting of one account: shown as changed at once, then saved by the app.
    pub(super) fn set_for(&mut self, id: &str, key: &str, value: Json) {
        for account in self.state["accounts"].as_array_mut().into_iter().flatten().filter(|account| account["accountId"] == id) {
            account[key] = value.clone();
        }
        self.change("updateConfig", vec![json!({ key: value }), json!(id)]);
    }

    /// A day as the window's language writes it.
    fn day(&self, at: chrono::DateTime<chrono::Local>) -> String {
        match self.texts.language.as_str() {
            "de" => at.format("%-d.%-m.%Y").to_string(),
            "nl" => at.format("%-d-%-m-%Y").to_string(),
            "fr" | "es" | "it" => at.format("%-d/%-m/%Y").to_string(),
            _ => at.format("%b %-d, %Y").to_string(),
        }
    }

    /// "Never", "Just now", "3m ago", or from a day on the day; `mid`: as it stands in the middle of a sentence.
    /// (util.rs of the simple window: `relative_time`)
    pub(super) fn relative(&self, at: &Json, mid: bool) -> String {
        let Some(at) = moment(at) else { return self.t(if mid { "never" } else { "Never" }) };
        let seconds = (chrono::Local::now() - at).num_seconds().max(0) as f64;
        let number = |value: f64| format!("{value:.0}");
        if seconds < 5.0 {
            self.t(if mid { "just now" } else { "Just now" })
        } else if seconds < 60.0 {
            self.texts.with("{seconds}s ago", &[("seconds", &number(seconds))])
        } else if seconds < 3600.0 {
            self.texts.with("{minutes}m ago", &[("minutes", &number((seconds / 60.0).floor()))])
        } else if seconds < 86_400.0 {
            self.texts.with("{hours}h ago", &[("hours", &number((seconds / 3600.0).floor()))])
        } else {
            self.day(at)
        }
    }

    /// The time of day; and for the logs: the time today, the day and the time before.
    pub(super) fn clock(&self, at: &Json) -> String {
        moment(at).map_or_else(String::new, |at| at.format("%H:%M").to_string())
    }

    pub(super) fn log_time(&self, at: &Json) -> String {
        match moment(at) {
            Some(at) if at.date_naive() == chrono::Local::now().date_naive() => at.format("%H:%M").to_string(),
            Some(at) => format!("{} {}", self.day(at), at.format("%H:%M")),
            None => String::new(),
        }
    }

    /// An account's state in a word and its colour (accounts.rs: `health_pill`).
    pub(super) fn status(&self, account: &Json) -> (String, u32) {
        let health = account["health"].as_str().unwrap_or("");
        if account["signedIn"] != true && health == "connecting" {
            return (self.t("Signing In"), BLUE);
        }
        let (label, colour) = match health {
            "healthy" => ("Healthy", GREEN),
            "syncing" => ("Syncing", BLUE),
            "connecting" => ("Connecting", BLUE),
            "error" => ("Error", RED),
            _ => ("Disconnected", GREY),
        };
        (self.t(label), colour)
    }

    /// The accounts to choose from, where a page shows one of several.
    pub(super) fn account_chips(&mut self, ui: &mut Ui) {
        let accounts = self.accounts();
        if accounts.len() < 2 {
            return;
        }
        let shown = self.shown_account().and_then(|account| account["accountId"].as_str().map(str::to_string));
        ui.horizontal(|ui| {
            for account in &accounts {
                let id = account["accountId"].as_str().unwrap_or("").to_string();
                let chosen = shown.as_deref() == Some(id.as_str());
                if ui.add(Button::new(&self.name_of(account)).small().selected(chosen).id(Id::new(("chip", &id)))).clicked() && !chosen {
                    self.selected = Some(id);
                    self.connection = Json::Null;
                    let state = std::mem::take(&mut self.state);
                    self.take_state(state);
                    ui.ctx.request_relayout();
                }
            }
        });
        ui.space(6.0);
    }

    /// A part of an account's card that says something is the matter: its title, what it is, and a word more.
    fn section(&self, ui: &mut Ui, title: &str, text: &str, hint: &str) {
        ui.separator();
        ui.strong(title);
        if !text.is_empty() {
            ui.label(text);
        }
        if !hint.is_empty() {
            ui.secondary(hint);
        }
    }

    /// What a calendar app that cannot sign in to the bridge did (overview.rs: `caldav_login_overview_text`).
    pub(super) fn login_trouble(&self, trouble: &Json) -> (String, String) {
        let app = trouble["app"].as_str().filter(|app| !app.is_empty()).map_or_else(|| self.t("A calendar app"), str::to_string);
        let tries = self.texts.counted("once", "{count} times", trouble["attempts"].as_f64().unwrap_or(0.0));
        let blanks = [("app", app.as_str()), ("tries", tries.as_str()), ("since", &self.clock(&trouble["since"]))];
        let text = if trouble["savedPasswordUnreadable"] == true {
            self.texts.with("{app} sent a password the bridge does not know ({tries} since {since}). macOS did not let the app read its saved login (Keychain), which holds the password {app} was given. Quit and reopen the app and choose \"Always Allow\" when macOS asks; {app} then signs in again by itself.", &blanks)
        } else {
            self.texts.with("{app} sent a wrong password for the bridge {tries} since {since}. The Setup page shows the password to enter.", &blanks)
        };
        (app, text)
    }

    /// What a failed request of a calendar app was doing (overview.rs: `describe_caldav_error`).
    fn failed_request(&self, entry: &Json, calendars: &[Json]) -> String {
        let path = entry["path"].as_str().unwrap_or("");
        let parts: Vec<&str> = path.split('/').collect();
        let part = |index: usize| parts.get(index).copied().filter(|part| !part.is_empty());
        let (root, slug, resource) = (part(1), part(3), part(4));
        let method = entry["method"].as_str().unwrap_or("");
        let what = match (if ["PROPFIND", "REPORT", "GET"].contains(&method) { "READ" } else { method }, resource.is_some()) {
            ("PUT", true) => self.t("Saving an event"),
            ("PUT", false) => self.t("Saving the calendar"),
            ("DELETE", true) => self.t("Deleting an event"),
            ("DELETE", false) => self.t("Deleting the calendar"),
            ("READ", true) => self.t("Reading an event"),
            ("READ", false) => self.t("Reading the calendar"),
            (_, event) => format!("{method} {}", self.t(if event { "an event" } else { "the calendar" })),
        };
        let name = slug.filter(|_| root == Some("calendars")).map(|slug| calendars.iter().find(|calendar| calendar["slug"] == slug).and_then(|calendar| calendar["displayName"].as_str()).unwrap_or(slug));
        let place = name.map_or_else(String::new, |name| format!(" {}", self.texts.with("in “{name}”", &[("name", name)])));
        let status = entry["status"].as_f64().map_or_else(|| entry["status"].as_str().unwrap_or("").to_string(), |status| format!("{status:.0}"));
        self.texts.with("{time} · {what}{where} failed ({status}): {message}", &[("time", &self.log_time(&entry["at"])), ("what", &what), ("where", &place), ("status", &status), ("message", entry["message"].as_str().unwrap_or(""))])
    }

    /// One line of the emails' log (overview.rs: `invitation_log_html`): how it went, and what went where.
    fn email_line(&self, entry: &Json) -> (String, u32, String) {
        let answers = |answer: &str| match answer {
            "ACCEPTED" => Some("Accepted"),
            "TENTATIVE" => Some("Maybe"),
            "DECLINED" => Some("Declined"),
            "NEEDS-ACTION" => Some("No answer yet"),
            _ => None,
        };
        let (kind, answer, title) = (entry["kind"].as_str().unwrap_or(""), entry["answer"].as_str().unwrap_or(""), entry["eventTitle"].as_str().unwrap_or(""));
        let time = self.log_time(&entry["at"]);
        let line = if kind == "received" {
            let answer = answers(answer).map_or_else(|| if answer.is_empty() { self.t("Answer") } else { answer.to_string() }, |known| self.t(known));
            self.texts.with("{time} · {answer} by email “{title}” ← {from}", &[("time", &time), ("answer", &answer), ("title", title), ("from", entry["from"].as_str().unwrap_or(""))])
        } else {
            let what = match kind {
                "invitation" => self.t("Invitation"),
                "update" => self.t("Update"),
                "cancellation" => self.t("Cancellation"),
                _ => answers(answer).map_or_else(|| self.t(if answer.is_empty() { entry["method"].as_str().unwrap_or("") } else { answer }), |known| self.t(known)),
            };
            let recipients: Vec<String> = entry["to"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|recipient| {
                    let email = recipient["email"].as_str().unwrap_or("");
                    match recipient["delivery"].as_str() {
                        Some("proton") => format!("{email} ({})", self.t("Proton, end-to-end")),
                        Some("pgp") => format!("{email} ({})", self.t("PGP")),
                        Some("plain") => format!("{email} ({})", self.t("normal email")),
                        _ => email.to_string(),
                    }
                })
                .collect();
            format!("{time} · {what} “{title}” → {}", recipients.join(", "))
        };
        let (outcome, colour) = match entry["outcome"].as_str().unwrap_or("") {
            "sent" => ("Sent", GREEN),
            "blocked" => ("Blocked", YELLOW),
            "dry-run" => ("Dry run", BLUE),
            "failed" => ("Failed", RED),
            "applied" => ("Applied", GREEN),
            "skipped" => ("Not applied", GREY),
            _ => ("Note", GREY),
        };
        let line = match entry["detail"].as_str().filter(|detail| !detail.is_empty()) {
            Some(detail) => format!("{line}\n{detail}"),
            None => line,
        };
        (self.t(outcome), colour, line)
    }

    // ─── Overview ──────────────────────────────────────────────────

    pub(super) fn overview(&mut self, ui: &mut Ui) {
        ui.heading(&self.t("Overview"));
        ui.space(6.0);
        let accounts = self.accounts();
        let several = accounts.len() > 1;
        for account in &accounts {
            let (label, colour) = self.status(account);
            let colour = Color::hex(colour);
            let id = account["accountId"].as_str().unwrap_or("").to_string();
            let signed_in = account["signedIn"] == true;
            ui.scope_id(Id::new(("account", &id)), |ui| {
                tile(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(ui.available_width() - 150.0, |ui| {
                            ui.caption(&self.t(if several { "Account" } else { "Status" }).to_uppercase());
                            ui.strong(&self.name_of(account));
                            ui.secondary(account["message"].as_str().unwrap_or(""));
                        });
                        ui.vertical(140.0, |ui| ui.horizontal_right(|ui| pill(ui, &label.to_uppercase(), colour.alpha(0.2), colour)));
                    });
                    ui.space(4.0);
                    row(ui, &self.t("Last Sync"), &self.relative(&account["lastSuccessfulSyncAt"], false));
                    let detail = self.sync_detail(account);
                    if !detail.is_empty() {
                        row(ui, &self.t("Last Sync Detail"), &detail);
                    }
                    if !signed_in && account["health"] != "connecting" {
                        ui.space(4.0);
                        if ui.prominent_button(&self.t("Sign In Again")).clicked() {
                            self.reauth = Some(id.clone());
                            ui.ctx.request_relayout();
                        }
                    }
                    // What is the matter, if anything.
                    if let Some(note) = account["localCopyNote"].as_str().filter(|note| !note.is_empty()) {
                        self.section(ui, &self.t("Local Copy"), note, "");
                    }
                    if account["caldavLogin"].is_object() {
                        let (app, text) = self.login_trouble(&account["caldavLogin"]);
                        self.section(ui, &self.texts.with("{app} Cannot Sign In", &[("app", &app)]), &text, "");
                        if ui.button(&self.t("Open Setup")).clicked() {
                            self.selected = Some(id.clone());
                            self.page = Page::Setup;
                            ui.ctx.request_relayout();
                        }
                    }
                    let waiting = account["pendingChanges"].as_f64().unwrap_or(0.0);
                    if waiting > 0.0 {
                        self.section(
                            ui,
                            &self.t("Changes Waiting for Proton"),
                            &self.texts.counted("{count} change waits to be sent to Proton.", "{count} changes wait to be sent to Proton.", waiting),
                            &self.t("Made in Calendar.app while Proton could not be reached. They are sent, in order, as soon as it answers again; a change Proton then refuses is undone here and reported."),
                        );
                    }
                    let emails = account["waitingEmails"].as_f64().unwrap_or(0.0);
                    if emails > 0.0 {
                        self.section(
                            ui,
                            &self.t("Emails Waiting for Proton"),
                            &self.texts.counted("{count} email to your guests waits for Proton.", "{count} emails to your guests wait for Proton.", emails),
                            &self.t("Proton asked to slow down while a change was being emailed. The change is saved; the email goes out as soon as the pause is over."),
                        );
                    }
                    let errors = account["recentCalDAVErrors"].as_array().cloned().unwrap_or_default();
                    if let Some(last) = errors.first() {
                        let app = last["app"].as_str().filter(|app| !app.is_empty()).map_or_else(|| self.t("A calendar app"), str::to_string);
                        let calendars = account["calendars"].as_array().cloned().unwrap_or_default();
                        let mut text = self.failed_request(last, &calendars);
                        if errors.len() > 1 {
                            text += &format!(" (+{} earlier)", errors.len() - 1);
                        }
                        self.section(ui, &self.texts.with("Last Failed Request from {app}", &[("app", &app)]), &text, &self.t("Full history: ~/Library/Logs/neutron-calendar-bridge/bridge.log"));
                    }
                    if signed_in && account["invitationsSupported"] == true {
                        ui.separator();
                        let mode = account["invitationEmailMode"].as_str().unwrap_or("live");
                        let allowed = account["invitationEmailAllowlist"].as_array().map_or(0, Vec::len) as f64;
                        let (badge, colour) = match mode {
                            "test" => (self.texts.counted("Test · {count} address allowed", "Test · {count} addresses allowed", allowed), YELLOW),
                            "dry-run" => (self.t("Dry run"), BLUE),
                            _ => (self.t("Live"), GREEN),
                        };
                        ui.horizontal(|ui| {
                            ui.strong(&self.t("Invitation Emails"));
                            pill(ui, &badge.to_uppercase(), Color::hex(colour).alpha(0.2), Color::hex(colour));
                        });
                        let entries = account["recentInvitationEmails"].as_array().cloned().unwrap_or_default();
                        if entries.is_empty() {
                            ui.secondary(&self.t("No invitation emails from Calendar.app or guests' emailed answers since the app started."));
                        }
                        for entry in entries.iter().take(8) {
                            let (outcome, colour, line) = self.email_line(entry);
                            ui.horizontal(|ui| {
                                ui.vertical(104.0, |ui| pill(ui, &outcome.to_uppercase(), Color::hex(colour).alpha(0.2), Color::hex(colour)));
                                ui.vertical(ui.available_width(), |ui| {
                                    ui.secondary(&line);
                                });
                            });
                        }
                    }
                });
            });
            ui.space(6.0);
        }
        // (the times on this page grow old: it is drawn anew now and then)
        ui.ctx.request_repaint_after(std::time::Duration::from_secs(15));
    }

    // ─── An account's calendars ────────────────────────────────────

    pub(super) fn calendars(&mut self, ui: &mut Ui) {
        ui.heading(&self.t("Calendars"));
        let Some(account) = self.shown_account() else {
            ui.space(6.0);
            ui.secondary(&self.t("No calendars mirrored yet."));
            return;
        };
        let id = account["accountId"].as_str().unwrap_or("").to_string();
        if self.accounts().len() > 1 {
            ui.secondary(&self.name_of(&account));
        }
        ui.space(6.0);
        let signed_in = account["signedIn"] == true;
        if !signed_in && account["health"] != "connecting" {
            tile(ui, |ui| {
                ui.label(&self.t("This account is signed out. Its calendars are listed again once you sign in."));
                if ui.prominent_button(&self.t("Sign In Again")).clicked() {
                    self.reauth = Some(id.clone());
                    ui.ctx.request_relayout();
                }
            });
            ui.space(6.0);
        } else {
            ui.secondary(&self.t("Select the calendars to be synced by Neutron Calendar Bridge."));
            ui.space(6.0);
        }
        let calendars = account["calendars"].as_array().cloned().unwrap_or_default();
        if calendars.is_empty() {
            ui.secondary(&self.t("No calendars mirrored yet."));
        }
        for (kind, title) in [("own", "My Calendars"), ("shared", "Shared with Me"), ("subscribed", "Subscribed Calendars"), ("holidays", "Public Holidays")] {
            let group: Vec<&Json> = calendars.iter().filter(|calendar| calendar["kind"].as_str().unwrap_or("own") == kind).collect();
            if group.is_empty() {
                continue;
            }
            let title = self.t(title);
            let ticked = group.iter().any(|calendar| calendar["syncEnabled"] != false && calendar["removed"] != true);
            ui.horizontal(|ui| {
                ui.vertical(ui.available_width() - 40.0, |ui| ui.caption(&title.to_uppercase()));
                if kind != "holidays" && signed_in && ticked {
                    if group.iter().any(|calendar| calendar["syncState"] == "syncing") {
                        ui.add(Spinner::new().size(18.0));
                    } else if sign_button(ui, Id::new(("sync group", kind)), 0, &self.texts.with("Sync every ticked calendar in {group}", &[("group", &title)])) {
                        self.change("syncCategory", vec![json!(id), json!(kind)]);
                    }
                }
            });
            tile(ui, |ui| {
                for (index, calendar) in group.iter().enumerate() {
                    if index > 0 {
                        ui.separator();
                    }
                    self.calendar_row(ui, &id, signed_in, calendar);
                }
            });
            if kind == "holidays" {
                ui.secondary(&self.t("Synced when the bridge signs in and every day at midnight; the arrows sync one now."));
            }
            ui.space(8.0);
        }
        // The address new calendars belong to, where the account has several.
        let addresses: Vec<String> = account["addresses"].as_array().into_iter().flatten().filter_map(|address| address.as_str().or(address["email"].as_str()).map(str::to_string)).collect();
        if signed_in && addresses.len() > 1 {
            tile(ui, |ui| {
                let first = self.texts.with("First active address ({address})", &[("address", &addresses[0])]);
                let labels: Vec<&str> = std::iter::once(first.as_str()).chain(addresses.iter().map(String::as_str)).collect();
                let chosen = account["newCalendarAddress"].as_str().unwrap_or("");
                let was = addresses.iter().position(|address| address == chosen).map_or(0, |at| at + 1);
                let mut now = was;
                ui.label(&self.t("Address for calendars created in Calendar.app"));
                ComboBox::new(&mut now, &labels).width(ui.available_width().min(420.0)).show(ui);
                if now != was {
                    self.set_for(&id, "newCalendarAddress", json!(if now == 0 { "" } else { addresses[now - 1].as_str() }));
                }
                ui.secondary(&self.t("A calendar made with File → New Calendar belongs to this address in Proton (its key, its invitations). Calendar.app cannot say which one, so it is set here."));
            });
        }
        ui.ctx.request_repaint_after(std::time::Duration::from_secs(15));
    }

    /// One calendar: whether it is synced, its colour and name, what is known of it, a way to sync it now, and
    /// how it stands. (calendars.rs: `calendar_row`)
    fn calendar_row(&mut self, ui: &mut Ui, account: &str, signed_in: bool, calendar: &Json) {
        let calendar_id = calendar["protonCalendarId"].as_str().unwrap_or("").to_string();
        let name = calendar["displayName"].as_str().unwrap_or("").to_string();
        let (synced, removed) = (calendar["syncEnabled"] != false, calendar["removed"] == true);
        ui.scope_id(Id::new(("calendar", &calendar_id)), |ui| {
            ui.horizontal(|ui| {
                let mut ticked = synced;
                ui.add_enabled(!removed, |ui| {
                    let box_ = ui.checkbox(&mut ticked, "");
                    if box_.hovered {
                        tooltip(ui.ctx, box_.id, box_.rect, &self.t(if synced { "Untick to stop syncing this calendar" } else { "Tick to sync this calendar" }));
                    }
                });
                if ticked != synced {
                    self.change("setCalendarSyncEnabled", vec![json!(account), json!(calendar_id), json!(ticked)]);
                }
                let swatch = ui.allocate(vec2(18.0, 28.0));
                let colour = calendar["color"].as_str().and_then(|colour| u32::from_str_radix(colour.trim_start_matches('#'), 16).ok()).unwrap_or(VIOLET);
                ui.painter().fill(Rect::from_center_size(swatch.center(), vec2(12.0, 12.0)), Corner::Capsule, Color::hex(colour));
                ui.vertical((ui.available_width() - 76.0).max(80.0), |ui| {
                    if synced { ui.strong(&name) } else { ui.secondary(&name) };
                    let mut meta = vec![calendar["slug"].as_str().unwrap_or("").to_string()];
                    meta.push(if removed {
                        self.t("Removed in Proton")
                    } else if calendar["readOnly"] == true {
                        let reason = calendar["readOnlyReason"].as_str().filter(|reason| !reason.is_empty()).map_or_else(|| self.t("in Proton"), str::to_string);
                        self.texts.with("Read-only ({reason})", &[("reason", &reason)])
                    } else {
                        self.t("Active")
                    });
                    if !synced {
                        meta.push(self.t("Excluded from Sync"));
                    } else {
                        meta.push(self.texts.with("Checked {when}", &[("when", &self.relative(&calendar["lastPolledAt"], true))]));
                        if calendar["lastSyncedAt"].as_f64().unwrap_or(0.0) > 0.0 {
                            meta.push(self.texts.with("last change {when}", &[("when", &self.relative(&calendar["lastSyncedAt"], true))]));
                        }
                    }
                    ui.secondary(&meta.join(" · "));
                });
                // The way to sync it now, or what it is doing.
                let state = calendar["syncState"].as_str().unwrap_or("idle");
                if state == "syncing" {
                    let spinner = ui.add(Spinner::new().size(18.0));
                    if spinner.hovered {
                        tooltip(ui.ctx, spinner.id, spinner.rect, &self.texts.with("Syncing {name}…", &[("name", &name)]));
                    }
                    ui.space(4.0);
                } else if state == "queued" {
                    let hint = if calendar["queuedManually"] == true { self.texts.with("Queued — click to take {name} off the queue", &[("name", &name)]) } else { self.t("Queued by the regular sync") };
                    if sign_button(ui, Id::new("queued"), 1, &hint) && calendar["queuedManually"] == true {
                        self.change("syncCalendar", vec![json!(account), json!(calendar_id)]);
                    }
                } else if signed_in && synced && !removed {
                    if sign_button(ui, Id::new("sync"), 0, &self.texts.with("Sync {name} now", &[("name", &name)])) {
                        self.change("syncCalendar", vec![json!(account), json!(calendar_id)]);
                    }
                } else {
                    ui.allocate(vec2(28.0, 28.0));
                }
                // How it stands: a dot, and under the pointer the words.
                let (colour, label) = match calendar["status"].as_str().unwrap_or("ok") {
                    _ if !synced => (GREY, "Not Synced"),
                    "error" => (RED, "Problem"),
                    "warning" => (YELLOW, "Needs Attention"),
                    "off" => (GREY, "Not Synced"),
                    _ => (GREEN, "In Sync"),
                };
                let place = ui.allocate(vec2(22.0, 28.0));
                dot(ui, place.center(), 10.0, colour, false);
                let over = ui.interact(Id::new("status"), place, Sense::Hover);
                if over.hovered {
                    let more = match calendar["statusMessage"].as_str().filter(|message| !message.is_empty() && colour != GREEN) {
                        Some(message) => format!("{message} ({})", self.log_time(&calendar["statusAt"])),
                        None => self.texts.with("Checked {when}.", &[("when", &self.relative(&calendar["lastPolledAt"], true))]),
                    };
                    tooltip(ui.ctx, over.id, place, &format!("{name} · {}\n{more}", self.t(label)));
                }
            });
        });
    }
}
