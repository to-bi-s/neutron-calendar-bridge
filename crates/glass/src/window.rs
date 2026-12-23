//! The window: the side panel on the app's purple, as in the simple window, and beside it the page on tiles of glass.
//!
//! Everything it shows comes from the app, as the same state the simple window's page gets ("getBridgeState"), and
//! everything it changes goes to the app by the same calls. It keeps nothing of its own.

use std::collections::HashMap;

use rust_glass::context::HostCommand;
use rust_glass::prelude::*;
use serde_json::{Value as Json, json};

use crate::link::{Heard, Link};
use crate::texts::Texts;

#[path = "pages.rs"]
mod pages;
#[path = "pages_more.rs"]
mod pages_more;

/// The side panel's width in points: as it comes, and how narrow and wide it can be dragged (the limits are the
/// simple window's: styles.css, --sidebar-min, --sidebar-max). As it comes it is wider than the simple window's
/// 283: the width Tobi dragged it to (2026-12-24, three times: 292, then 311, then 338), with the panel's writing
/// and icons larger to fill it.
const SIDE: f32 = 338.0;
const SIDE_LIMITS: (f32, f32) = (235.0, 420.0);
/// The app's violet (styles.css: --primary), a little lighter where the window is dark.
const VIOLET: u32 = 0x6d4aff;
const VIOLET_ON_DARK: u32 = 0x8f76ff;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Overview,
    Calendars,
    Setup,
    Settings,
    Info,
}

impl Page {
    pub fn named(name: &str) -> Option<Page> {
        match name {
            "overview" => Some(Page::Overview),
            "calendars" => Some(Page::Calendars),
            "setup" => Some(Page::Setup),
            "settings" => Some(Page::Settings),
            "info" => Some(Page::Info),
            _ => None,
        }
    }
}

/// A page in the side panel's list: one the glass window has (`page`), or one that opens in the simple window.
struct NavRow {
    icon: Icon,
    /// For the Calendars rows, whose icon is a calendar's page: the account's number on it, or none (0) where
    /// there is one account only, or none yet.
    number: Option<usize>,
    label: String,
    /// A second, smaller line: the account's address under "Calendars".
    below: Option<String>,
    page: Option<Page>,
    simple: &'static str,
    account: Option<String>,
}

/// A setting with a list of choices: its key, its name, and each value with its name.
type Choice = (&'static str, &'static str, &'static [(i64, &'static str)]);

/// What an answer of the app's is for.
#[derive(Clone, Copy, PartialEq)]
enum Asked {
    /// The state, or something that answers with the state.
    State,
    Texts,
    /// The address, port and password a calendar app needs ("getCalDAVConfig").
    Connection,
    Changelog,
    /// Whether the password for the Pro Version was the right one ("unlockPro").
    Unlock,
    /// Whether macOS took the profile for Calendar.app ("setUpCalendarApp").
    Profile,
    /// The updater's state ("checkForUpdates").
    Update,
    /// A sign-in: its error is shown at the form, not as a note.
    SignIn,
    /// Something whose answer says nothing (the app sends "changed" when there is news).
    Nothing,
}

/// A question the window asks before it does something that cannot be taken back.
#[derive(Clone, PartialEq)]
enum Confirm {
    SignOut(String),
    Remove(String),
    /// Invitation emails go to the real organizers from now on.
    Live,
}

/// What somebody is typing into the window's own fields, and what the pages remember between two frames.
#[derive(Default)]
struct Forms {
    username: String,
    password: String,
    /// The sign-in is on its way; and what Proton said when it failed.
    signing_in: bool,
    sign_in_error: Option<String>,
    /// The code of the second factor, or the mailbox password; and the prompt it was last emptied for.
    code: String,
    code_for: String,
    /// The folder for dealt-with emails, as typed, and the account and saved name it was taken from.
    folder: String,
    folder_of: (String, String),
    /// The Pro Version's password field: open, what is typed, and whether the last try was wrong.
    unlocking: bool,
    pro_password: String,
    pro_wrong: bool,
    /// Setup: the manual instructions are open; the profile was handed to macOS, or what macOS said instead;
    /// the bridge's password is shown.
    manual: bool,
    profile_opened: bool,
    profile_error: Option<String>,
    show_password: bool,
    /// What was last copied, and until when it says so.
    copied: Option<(String, f64)>,
    /// The logs were deleted, shown until then.
    deleted_until: f64,
    /// The verification window was opened for this challenge; and a sign-in was started here, whose challenge
    /// opens the window by itself, once.
    verification_opened: Option<String>,
    verify_by_itself: bool,
}

pub struct Window {
    link: Link,
    /// What the app last said there is (its answer to "getBridgeState").
    pub state: Json,
    pub texts: Texts,
    pub page: Page,
    /// The account whose calendars, setup and emails are shown (none: the first), and the one that is being
    /// signed in again.
    pub selected: Option<String>,
    reauth: Option<String>,
    /// What the app last said a calendar app needs to connect, and for which account.
    connection: Json,
    connection_of: Option<String>,
    /// The changelog, once it was asked for, and whether it is open.
    changelog: Option<String>,
    changelog_open: bool,
    confirm: Option<Confirm>,
    forms: Forms,
    asked: HashMap<u64, Asked>,
    started: bool,
    /// The system is set to dark (asked when the window is made).
    system_dark: bool,
    /// A picture is asked to be dark or light whatever the state says.
    pub forced_dark: Option<bool>,
    problem: Option<String>,
    /// His card in the side panel.
    pub herbert: crate::herbert::Herbert,
    /// What he makes of what happens: his mood, his reactions, what he says.
    pub mind: crate::mind::Mind,
    /// What comes and goes around him by itself.
    pub world: crate::world::World,
    /// How wide the side panel is, and the file that width is kept in between two runs (the app says where).
    pub side: f32,
    pub keep: Option<std::path::PathBuf>,
    /// Somebody dragged the panel to its width (or it was kept from an earlier run): only then is it kept.
    side_chosen: bool,
    /// The width the panel had when its edge was taken hold of, and where the pointer was.
    dragging: Option<(f32, f32)>,
    /// The window has no title bar of its own (the Mac): its three buttons stand in the side panel's top, and
    /// everything begins a little lower.
    pub seamless: bool,
    /// A press on Herbert's card that has not been let go: what it lies on, when it began, whether it has
    /// become petting, and whether it is the second of a double click.
    press: Option<(crate::herbert::Under, f64, bool, bool)>,
    /// The night sky with its aurora, the dark window's ground (aurora.rs): made when the window opens. And
    /// which of the skies there are it is.
    sky: Option<rust_glass::paint::ImageId>,
    pub aurora: usize,
    /// The black mountains at the sky's foot.
    mountains: Option<rust_glass::paint::ImageId>,
    /// The light window's sky and the clouds at its foot, and which of the day skies it is.
    day_sky: Option<rust_glass::paint::ImageId>,
    clouds: Option<rust_glass::paint::ImageId>,
    pub day: usize,
    /// Frames that come faster than any screen shows them.
    hurry: Hurry,
    /// The second that is being counted, and its frames so far (NEUTRON_GLASS_FRAMES).
    counted: (u64, u32),
}

/// A window that another window covers has nothing to draw on, and rust-glass then asks for its next frame at once,
/// again and again: 3500 frames a second were counted on such a window, none of them seen, one processor busy with
/// nothing. Frames that follow each other faster than a screen could show them are told apart here, and from the
/// thirtieth on each one waits a little, until frames come at a screen's pace again.
#[derive(Default)]
struct Hurry {
    last: Option<std::time::Instant>,
    in_a_row: u32,
}

impl Hurry {
    /// Closer together than this, two frames were not both shown: the fastest screens show one every four
    /// thousandths of a second.
    const TOO_SOON: std::time::Duration = std::time::Duration::from_millis(2);
    const REST: std::time::Duration = std::time::Duration::from_millis(33);

    /// A frame begins at `now`: how long it should wait first.
    fn rest(&mut self, now: std::time::Instant) -> Option<std::time::Duration> {
        let hurried = self.last.is_some_and(|last| now.saturating_duration_since(last) < Self::TOO_SOON);
        self.in_a_row = if hurried { self.in_a_row + 1 } else { 0 };
        let rest = (self.in_a_row >= 30).then_some(Self::REST);
        // (the time it rests does not count as time between two frames)
        self.last = Some(now + rest.unwrap_or_default());
        rest
    }
}

impl Window {
    pub fn new(link: Link) -> Window {
        Window { link, state: Json::Null, texts: Texts::default(), page: Page::Overview, selected: None, reauth: None, connection: Json::Null, connection_of: None, changelog: None, changelog_open: false, confirm: None, forms: Forms::default(), asked: HashMap::new(), started: false, system_dark: false, forced_dark: None, problem: None, herbert: crate::herbert::Herbert::default(), mind: crate::mind::Mind::default(), world: crate::world::World::default(), side: SIDE, keep: None, side_chosen: false, dragging: None, seamless: false, press: None, sky: None, aurora: crate::aurora::CHOSEN, mountains: None, day_sky: None, clouds: None, day: crate::aurora::DAY, hurry: Hurry::default(), counted: (0, 0) }
    }

    /// The window's own things are kept in this file: so far the side panel's width.
    pub fn keeping(mut self, file: Option<std::path::PathBuf>) -> Window {
        let kept = file.as_ref().and_then(|file| std::fs::read_to_string(file).ok()).and_then(|text| serde_json::from_str::<Json>(&text).ok()).unwrap_or(Json::Null);
        if let Some(side) = kept["side"].as_f64() {
            self.side = (side as f32).clamp(SIDE_LIMITS.0, SIDE_LIMITS.1);
            self.side_chosen = true;
        }
        // (what Herbert has done today that he does once a day: he does not say "lunch" again after a restart)
        if let (Some(day), Some(done)) = (kept["herbert"]["day"].as_str(), kept["herbert"]["once"].as_array()) {
            self.mind.was_done_today(day, &done.iter().filter_map(|one| one.as_str().map(str::to_string)).collect::<Vec<_>>());
        }
        if let Some(greeted) = kept["herbert"]["greeted"].as_array() {
            self.world.greeted = greeted.iter().filter_map(|one| one.as_str().map(str::to_string)).collect();
        }
        // (the eggs found today, in the Easter days)
        if let (Some(day), Some(found)) = (kept["herbert"]["eggs"]["day"].as_str(), kept["herbert"]["eggs"]["found"].as_array()) {
            self.world.found = (day.to_string(), found.iter().filter_map(|egg| egg.as_u64().map(|egg| egg as u32)).collect());
        }
        self.keep = file;
        self
    }

    /// Writes down what the window keeps between two runs: the side panel's width, if somebody chose one, and
    /// what Herbert has done today.
    fn remember(&self) {
        if let Some(file) = &self.keep {
            let (day, once) = self.mind.done_today();
            let mut kept = json!({ "herbert": { "day": day, "once": once, "greeted": self.world.greeted } });
            if !self.world.found.1.is_empty() {
                kept["herbert"]["eggs"] = json!({ "day": self.world.found.0, "found": self.world.found.1 });
            }
            if self.side_chosen {
                kept["side"] = json!(self.side.round());
            }
            let _ = std::fs::write(file, kept.to_string());
        }
    }

    fn remember_side(&mut self) {
        self.side_chosen = true;
        self.remember();
    }

    fn ask(&mut self, name: &str, args: Vec<Json>, what: Asked) {
        let id = self.link.call(name, args);
        self.asked.insert(id, what);
    }

    /// A call that changes something and is answered with the new state.
    fn change(&mut self, name: &str, args: Vec<Json>) {
        self.ask(name, args, Asked::State);
    }

    /// A setting of the app's: shown as changed at once, then saved by the app.
    fn set(&mut self, key: &str, value: Json) {
        for account in self.state["accounts"].as_array_mut().into_iter().flatten() {
            account[key] = value.clone();
        }
        if self.state["signingIn"].is_object() {
            self.state["signingIn"][key] = value.clone();
        }
        self.change("updateConfig", vec![json!({ key: value })]);
    }

    /// The account whose copy of the app's settings is shown: the first, or the one being signed in.
    fn app(&self) -> &Json {
        self.state["accounts"].get(0).unwrap_or(&self.state["signingIn"])
    }

    fn t(&self, english: &str) -> String {
        self.texts.t(english)
    }

    fn dark(&self) -> bool {
        self.forced_dark.unwrap_or(match self.app()["theme"].as_str() {
            Some("dark") => true,
            Some("light") => false,
            _ => self.system_dark,
        })
    }

    /// What the app said since the last frame.
    fn listen(&mut self, ctx: &mut Context) {
        if !self.started {
            self.started = true;
            self.link.wake_with(ctx.waker());
            self.ask("getBridgeState", vec![], Asked::State);
            self.ask("getTranslations", vec![], Asked::Texts);
            // (it draws: the app may close the simple window now)
            self.link.tell(&json!({ "ready": true }));
        }
        for heard in self.link.heard() {
            match heard {
                Heard::Answer(id, answer) => {
                    let what = self.asked.remove(&id);
                    if what == Some(Asked::SignIn) {
                        self.forms.signing_in = false;
                    }
                    match (what, answer) {
                        (Some(Asked::Texts), Ok(answer)) => self.texts = Texts::from(&answer),
                        (Some(Asked::Connection), Ok(answer)) => self.connection = answer,
                        (Some(Asked::Changelog), Ok(answer)) => {
                            self.changelog = answer.as_str().map(str::to_string);
                            self.changelog_open = self.changelog.is_some();
                        }
                        (Some(Asked::Unlock), Ok(answer)) => {
                            if answer == true {
                                self.forms.unlocking = false;
                                self.forms.pro_wrong = false;
                                self.ask("getBridgeState", vec![], Asked::State);
                            } else {
                                self.forms.pro_wrong = true;
                            }
                            self.forms.pro_password.clear();
                        }
                        (Some(Asked::Profile), Ok(answer)) => {
                            self.forms.profile_opened = answer["opened"] == true;
                            self.forms.profile_error = (answer["opened"] != true).then(|| answer["error"].as_str().unwrap_or("").to_string());
                            self.forms.manual |= answer["opened"] != true;
                        }
                        (Some(Asked::Update), Ok(answer)) if answer.is_object() => self.state["update"] = answer,
                        (Some(Asked::Nothing | Asked::Update), Ok(_)) => {}
                        (_, Ok(answer)) if answer["accounts"].is_array() => self.take_state(answer),
                        (_, Ok(_)) => self.ask("getBridgeState", vec![], Asked::State),
                        // (a sign-in that Proton stops for a verification is no failure: the state says what is asked)
                        (Some(Asked::SignIn), Err(error)) => {
                            self.forms.sign_in_error = Some(error);
                            self.ask("getBridgeState", vec![], Asked::State);
                        }
                        (_, Err(error)) => {
                            self.problem = Some(error);
                            self.ask("getBridgeState", vec![], Asked::State);
                        }
                    }
                }
                Heard::Changed => self.ask("getBridgeState", vec![], Asked::State),
                Heard::Show(page, account) => {
                    if let Some(page) = page.as_deref().and_then(Page::named) {
                        self.page = page;
                    }
                    if account.is_some() {
                        self.selected = account;
                    }
                    ctx.host_commands.push(HostCommand::Show);
                }
                Heard::Quit => ctx.host_commands.push(HostCommand::Close),
            }
            ctx.request_repaint();
        }
        if let Some(problem) = self.problem.take() {
            ctx.toast(Some(Icon::Warning), &problem);
        }
    }

    /// The app's state has come: what it means for what the window remembers.
    fn take_state(&mut self, state: Json) {
        self.state = state;
        // (what has happened since the last state makes Herbert react)
        self.mind.feed(&self.state);
        if self.app()["language"].as_str().is_some_and(|language| language != self.texts.language) {
            self.ask("getTranslations", vec![], Asked::Texts);
        }
        let accounts = self.state["accounts"].as_array().cloned().unwrap_or_default();
        let there = |id: &Option<String>| id.as_ref().is_some_and(|id| accounts.iter().any(|account| account["accountId"] == id.as_str()));
        if !there(&self.selected) {
            self.selected = None;
        }
        // (the account that was being signed in again is signed in, or gone)
        if self.reauth.as_ref().is_some_and(|id| !accounts.iter().any(|account| account["accountId"] == id.as_str() && account["signedIn"] != true)) {
            self.reauth = None;
        }
        // (what a calendar app needs to connect, for the account that is shown)
        let shown = self.selected.clone().or_else(|| accounts.first().and_then(|account| account["accountId"].as_str().map(str::to_string)));
        if shown.is_some() && (self.connection_of != shown || self.connection.is_null()) {
            self.connection_of = shown.clone();
            self.ask("getCalDAVConfig", vec![json!(shown)], Asked::Connection);
        }
        // (a sign-in that went through, or whose page is gone: its password is forgotten)
        if self.signing_in().is_none() {
            self.forms.password.clear();
            self.forms.sign_in_error = None;
        }
    }

    pub fn page_name(&self) -> String {
        format!("{:?}", self.page)
    }

    /// A page the glass window does not have yet opens in the simple window.
    fn open_simple(&self, page: &str, account: Option<&str>) {
        self.link.tell(&json!({ "simple": { "page": page, "account": account } }));
    }

    // ─── The side panel ─────────────────────────────────────────────

    /// The side panel, drawn straight onto the window's purple: the app's name, the pages, Herbert on his tile
    /// of glass, the accounts, and at its foot the bar with the three buttons.
    fn side(&mut self, ui: &mut Ui, panel: Rect) {
        let app = self.app().clone();
        let accounts: Vec<Json> = self.state["accounts"].as_array().cloned().unwrap_or_default();
        let white = Color::hex(0xf5f3ff);
        let (left, right) = (panel.min.x + 18.0, panel.max.x - 18.0);
        // (in a window without a title bar the window's three buttons stand above the name, as in the simple window)
        let mut y = panel.min.y + if self.seamless { 50.0 } else { 22.0 };

        // The app's name with its version, and the Pro Version's mark: beside the name where there is room.
        let name = ui.layout_text("NEUTRON CALENDAR BRIDGE", &TextStyle::new(12.0).weight(Weight::Bold));
        ui.painter().text(vec2(left, y), &name, white.alpha(0.74));
        let mut marks = vec![(format!("V{}", app["appVersion"].as_str().unwrap_or("")), white.alpha(0.16), white.alpha(0.86))];
        if app["proUnlocked"] == true {
            marks.push(("PRO".to_string(), Color::hex(0xffcf4a), Color::hex(0x3a2a00)));
        }
        let marks: Vec<_> = marks.into_iter().map(|(text, ground, ink)| (ui.layout_text(&text, &TextStyle::new(11.5).weight(Weight::Bold)), ground, ink)).collect();
        let wide: f32 = marks.iter().map(|(text, ..)| text.size.x + 16.0 + 6.0).sum();
        let (mut x, beside) = if left + name.size.x + 8.0 + wide <= right + 6.0 { (left + name.size.x + 8.0, true) } else { (left, false) };
        let line = if beside { y + name.size.y / 2.0 } else { y + name.size.y + 15.0 };
        for (text, ground, ink) in &marks {
            let mark = Rect::from_min_size(vec2(x, line - 10.0), vec2(text.size.x + 16.0, 20.0));
            ui.painter().fill(mark, Corner::Capsule, *ground);
            ui.painter().text_centered(mark, text, *ink, 1.0);
            x = mark.max.x + 6.0;
        }
        y = if beside { y + name.size.y + 16.0 } else { line + 9.0 + 14.0 };

        // The pages: those the glass window has, and the others, which open in the simple window.
        let row = |icon, label: String, below: Option<String>, page, simple, account| NavRow { icon, number: None, label, below, page, simple, account };
        let mut rows = vec![row(Icon::Home, self.t("Overview"), None, Some(Page::Overview), "overview", None)];
        for account in &accounts {
            let address = account["username"].as_str().filter(|name| !name.is_empty() && accounts.len() > 1).map(str::to_string);
            // (one account needs no number: Tobi, 2026-12-23)
            rows.push(NavRow { number: Some(if accounts.len() > 1 { rows.len() } else { 0 }), ..row(Icon::Calendar, self.t("Calendars"), address, Some(Page::Calendars), "calendars", account["accountId"].as_str().map(str::to_string)) });
        }
        if accounts.is_empty() {
            rows.push(NavRow { number: Some(0), ..row(Icon::Calendar, self.t("Calendars"), None, Some(Page::Calendars), "calendars", None) });
        }
        rows.push(row(Icon::Layers, self.t("Setup"), None, Some(Page::Setup), "setup", None));
        rows.push(row(Icon::Gear, self.t("Settings"), None, Some(Page::Settings), "settings", None));
        rows.push(row(Icon::Info, self.t("Info"), None, Some(Page::Info), "info", None));
        // (an account's Calendars row is the page that is open only if it is that account's)
        let shown = self.shown_account().and_then(|account| account["accountId"].as_str().map(str::to_string));
        for (index, one) in rows.iter().enumerate() {
            let place = Rect::from_min_size(vec2(panel.min.x + 10.0, y), vec2(panel.width() - 20.0, if one.below.is_some() { 54.0 } else { 40.0 }));
            let here = one.page == Some(self.page) && (one.page != Some(Page::Calendars) || one.account.is_none() || one.account == shown);
            let touched = ui.interact(Id::new(("page", index)), place, Sense::Press);
            if touched.hovered {
                ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
            }
            if here || touched.hovered {
                ui.painter().fill(place, 10.0, Color::WHITE.alpha(if here { 0.15 } else { 0.08 }));
            }
            let ink = if here { Color::WHITE } else { white.alpha(if touched.hovered { 0.9 } else { 0.65 }) };
            match one.number {
                Some(number) => account_icon(ui, vec2(place.min.x + 25.0, place.center().y), 21.0, number, ink, if here { 0.15 } else if touched.hovered { 0.08 } else { 0.0 }),
                None => ui.painter().icon(vec2(place.min.x + 25.0, place.center().y), 21.0, one.icon, ink),
            }
            let (from, room) = (place.min.x + 48.0, place.width() - 48.0 - 12.0);
            let label = fitted(ui, &one.label, &TextStyle::new(17.0).weight(Weight::Bold), room);
            match &one.below {
                Some(below) => {
                    let below = fitted(ui, below, &TextStyle::new(14.0), room);
                    let top = place.center().y - (label.size.y + 1.0 + below.size.y) / 2.0;
                    ui.painter().text(vec2(from, top), &label, ink);
                    ui.painter().text(vec2(from, top + label.size.y + 1.0), &below, white.alpha(if here { 0.7 } else { 0.5 }));
                }
                None => ui.painter().text(vec2(from, place.center().y - label.size.y / 2.0), &label, ink),
            }
            if touched.clicked && !here {
                match one.page {
                    Some(page) => {
                        self.page = page;
                        if one.account.is_some() && one.account != shown {
                            self.selected = one.account.clone();
                            self.connection = Json::Null;
                            let state = std::mem::take(&mut self.state);
                            self.take_state(state);
                        }
                    }
                    None => self.open_simple(one.simple, one.account.as_deref()),
                }
                ui.ctx.request_relayout();
            }
            y = place.max.y + 2.0;
        }

        // The panel's foot, from below: the bar with the three buttons, the accounts above it, a fine line.
        let bar = Rect { min: vec2(panel.min.x + 14.0, panel.max.y - 16.0 - 44.0), max: vec2(panel.max.x - 14.0, panel.max.y - 16.0) };
        let lines = accounts.len().max(1) as f32;
        let foot = bar.min.y - 12.0 - 44.0 * lines - 12.0;
        ui.painter().fill(Rect { min: vec2(panel.min.x, foot), max: vec2(panel.max.x, foot + 1.0) }, 0.0, Color::WHITE.alpha(0.08));
        let mut at = foot + 12.0;
        for account in &accounts {
            let (colour, state, turning) = pages::account_dot(account);
            pages::dot(ui, vec2(left + 5.0, at + 22.0), 10.0, colour, turning);
            let line = Rect { min: vec2(panel.min.x + 8.0, at + 2.0), max: vec2(panel.max.x - 8.0, at + 42.0) };
            let touched = ui.interact(Id::new(("foot account", account["accountId"].as_str().unwrap_or(""))), line, Sense::Click);
            if touched.hovered {
                ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
                ui.painter().fill(line, 10.0, Color::WHITE.alpha(0.06));
                tooltip(ui.ctx, touched.id, line, &self.t(state));
            }
            if touched.clicked {
                self.page = Page::Calendars;
                self.selected = account["accountId"].as_str().map(str::to_string);
                self.connection = Json::Null;
                let state = std::mem::take(&mut self.state);
                self.take_state(state);
                ui.ctx.request_relayout();
            }
            let room = right - left - 22.0;
            let who = fitted(ui, &self.name_of(account), &TextStyle::new(15.0).weight(Weight::Semibold), room);
            let how = fitted(ui, account["message"].as_str().unwrap_or(""), &TextStyle::new(13.5), room);
            let top = at + 22.0 - (who.size.y + 2.0 + how.size.y) / 2.0;
            ui.painter().text(vec2(left + 22.0, top), &who, Color::WHITE);
            ui.painter().text(vec2(left + 22.0, top + who.size.y + 2.0), &how, white.alpha(0.55));
            at += 44.0;
        }
        if accounts.is_empty() {
            let none = fitted(ui, &self.t("No Account Yet"), &TextStyle::new(14.5), right - left);
            ui.painter().text(vec2(left, at + 22.0 - none.size.y / 2.0), &none, white.alpha(0.7));
        }

        // Herbert, on a tile of glass of his own that shades the purple: down at the accounts, as high as in the
        // simple window where there is room. (herbert.rs draws him when the Pro Version is unlocked.)
        let room = foot - 12.0 - (y + 10.0);
        if room > 60.0 && app["proUnlocked"] == true {
            let high = room.min(crate::herbert::CARD_HEIGHT + 16.0);
            let card = Rect { min: vec2(panel.min.x + 14.0, foot - 12.0 - high), max: vec2(panel.max.x - 14.0, foot - 12.0) };
            let now = ui.ctx.time;
            // Somebody is at the computer: the pointer moved, something was pressed or typed.
            let input = &ui.ctx.input;
            let (pointer, moved, pressed, typed) = (input.pointer, input.delta != vec2(0.0, 0.0), input.pressed, input.text.clone());
            if moved || pressed || !typed.is_empty() {
                self.mind.activity(now);
            }
            if moved {
                self.mind.pointer_moves(now);
            }
            // (what is typed into a password field is nobody's business, not even his)
            if !typed.is_empty() && self.signing_in().is_none() && !self.forms.unlocking {
                self.mind.typed(&typed, now);
            }
            // His speech bubble, where there is one: the pointer resting on it holds it (somebody is reading), and
            // a click on it takes it away at once. What happens on it does not reach what lies under it.
            let said = self.mind.bubble.as_ref().map(|said| said.text.clone());
            let bubble = said.map(|text| crate::herbert::bubble_place(ui, card.shrink2(vec2(0.0, 8.0)), &text));
            let on_bubble = pointer.is_some_and(|at| bubble.is_some_and(|bubble| bubble.contains(at)));
            if on_bubble {
                self.mind.hold_bubble(now);
                if pressed {
                    self.mind.dismiss_bubble();
                }
            }
            match pointer {
                _ if on_bubble => {}
                // (the pointer swirling over him makes him dizzy)
                Some(at) if card.contains(at) && moved => self.mind.stroke(at.x, now),
                // (a press beside his card on what has left it, a shoot of the vine or of the nasturtium: he tells
                // about it, as about what stands on his card)
                Some(at) if pressed && !card.contains(at) && matches!(self.herbert.under(at), Some(crate::herbert::Under::Thing(_))) => {
                    if let Some(crate::herbert::Under::Thing(thing)) = self.herbert.under(at) {
                        self.mind.tell(&thing);
                    }
                }
                // (a press elsewhere in the window: what he said goes, and he looks there)
                Some(at) if pressed && !card.contains(at) => {
                    let there = self.herbert.in_his_units(at).unwrap_or((100.0, 68.0));
                    self.mind.pressed_elsewhere(there, now);
                }
                _ => {}
            }
            self.mind.tick(now, self.herbert.hour(), &self.texts);
            if std::mem::take(&mut self.mind.once_changed) | std::mem::take(&mut self.world.greeted_changed) {
                self.remember();
            }
            // (what comes and goes around him by itself: world.rs)
            // (his garden is built for the card of the widest panel)
            self.herbert.widest = SIDE_LIMITS.1 - (panel.width() - card.width());
            self.world.tick(now, &self.herbert.moment(card), self.herbert.night(), &mut self.mind);
            let visitors: Vec<_> = self.world.visitors.iter().map(|visitor| (visitor.part.clone(), (now - visitor.born) as f32, visitor.behind)).collect();
            let glance = self.world.glance(now, self.mind.reacting()).or(self.mind.glance());
            self.herbert.card(ui, card, &self.mind.classes(), glance, self.mind.since_blink(), &visitors);
            // The pointer is a hand over what answers a click: his speech bubble, an egg (which wobbles when the
            // pointer comes), and everything he can tell about, on his card and beside it. (nature.css: `cursor`)
            let on_egg = self.world.point_at(pointer.filter(|at| card.contains(*at) && !on_bubble).and_then(|at| self.herbert.in_his_units(at)).map(|(x, y)| (f64::from(x), f64::from(y))), now);
            if on_bubble || on_egg || pointer.is_some_and(|at| matches!(self.herbert.under(at), Some(crate::herbert::Under::Thing(_)))) {
                ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
            }
            // Touches, as in the simple window. A press on his card is remembered with what it lies on: a thing
            // around him that he can tell about, or a part of him (his face, where it lies on nothing else). Let
            // go within half a second it is a touch; held longer on him it is petting, for as long as it is held.
            // A double click on him makes him dance. And the pointer resting on him is something he notices.
            let touched = ui.interact(Id::new("herbert"), card, Sense::Click);
            // (what happens on his speech bubble is the bubble's: no touch, and no pointer resting on him)
            let touched = if on_bubble { Response { hovered: false, held: false, pressed: false, released: false, clicked: false, double_clicked: false, ..touched } } else { touched };
            self.mind.hover(touched.hovered, now);
            // (an egg of the Easter days, wherever it hides: found with the press, and the press is over)
            let egg = touched.pressed && pointer.and_then(|at| self.herbert.in_his_units(at)).is_some_and(|(x, y)| self.world.find_egg((f64::from(x), f64::from(y)), now, &mut self.mind));
            if touched.pressed && !egg {
                let what = pointer.and_then(|at| self.herbert.under(at)).unwrap_or(crate::herbert::Under::Part("face".into()));
                self.press = Some((what, now, false, touched.double_clicked));
            }
            if let Some((what, since, petting, second)) = &mut self.press {
                if touched.held && !*petting && now - *since >= 0.5 && matches!(what, crate::herbert::Under::Part(_)) {
                    *petting = true;
                    self.mind.pet();
                }
                if touched.held {
                    ui.ctx.request_repaint_after(std::time::Duration::from_millis(50));
                } else {
                    match (std::mem::replace(petting, false), &*what) {
                        (true, _) => self.mind.pet_ends(),
                        (false, _) if !touched.clicked && !touched.released => {} // (let go beside him: no touch)
                        // (a hedgehog on its way is caught, not told about)
                        (false, crate::herbert::Under::Thing(thing)) if thing == "hedgehog" && self.world.catch_hedgehog(now, &mut self.mind) => {}
                        (false, crate::herbert::Under::Thing(thing)) => self.mind.tell(thing),
                        // (the second click of a double click on him: he dances)
                        (false, crate::herbert::Under::Part(_)) if *second => self.mind.dance(),
                        (false, crate::herbert::Under::Part(part)) => self.mind.touch(part),
                    }
                    self.press = None;
                }
            }
            // A double click anywhere in the window but on him calms him down: whatever reaction he is in the
            // middle of (wiggling for joy after a sync, say) is over, and he is his quiet self again. (Tobi,
            // 2026-12-25: "I want it so".)
            if ui.ctx.input.double_clicked && ui.ctx.input.pointer.is_some_and(|at| !card.contains(at)) && self.mind.calm() {
                ui.ctx.request_repaint();
            }
            // (the number on his bag: how many changes wait)
            self.herbert.badge(ui, self.mind.waiting());
            if let Some(said) = &self.mind.bubble {
                crate::herbert::bubble(ui, card.shrink2(vec2(0.0, 8.0)), &said.typed(now), &said.text, self.dark());
                // (it is typed, and it goes when its time is over)
                ui.ctx.request_repaint_after(std::time::Duration::from_millis(33));
            }
        }

        // The bar: one piece of glass as wide as the panel, a third of it for each button.
        let mut glass = Glass::new(bar, Corner::Capsule, Material { shadow: 0.2, ..ui.ctx.theme.regular.tinted(Color::hex(0x3a2390).alpha(0.3)) });
        ui.ctx.prepare_glass(Id::new("side bar"), &mut glass, false);
        ui.painter().glass(&glass);
        let labels = [self.t("Refresh"), self.t("Add Account"), self.t("Quit Bridge")];
        let third = bar.width() / 3.0;
        for (index, label) in labels.iter().enumerate() {
            let place = Rect::from_min_size(vec2(bar.min.x + third * index as f32, bar.min.y), vec2(third, bar.height()));
            let touched = ui.interact(Id::new(("side button", index)), place, Sense::Click);
            if touched.hovered {
                ui.ctx.cursor = rust_glass::context::Cursor::Pointer;
                ui.painter().fill(place.shrink(4.0), Corner::Capsule, Color::WHITE.alpha(if touched.held { 0.2 } else { 0.1 }));
                rust_glass::widgets::popup::tooltip(ui.ctx, touched.id, place, label);
            }
            if index > 0 {
                ui.painter().fill(Rect::from_center_size(vec2(place.min.x, place.center().y), vec2(1.0, 16.0)), 0.0, Color::WHITE.alpha(0.12));
            }
            foot_icon(ui, index, place.center(), Color::WHITE.alpha(if touched.hovered { 1.0 } else { 0.82 }));
            if touched.clicked {
                match index {
                    0 => self.ask("refreshNow", vec![Json::Null], Asked::Nothing),
                    1 => {
                        self.forms.username.clear();
                        self.forms.password.clear();
                        self.change("addAccount", vec![]);
                    }
                    _ => self.ask("quit", vec![], Asked::Nothing),
                }
            }
        }

        // The panel's right edge can be taken hold of, to make it narrower or wider; a double click: as it comes.
        let edge = Rect { min: vec2(panel.max.x - 4.0, panel.min.y), max: vec2(panel.max.x + 4.0, panel.max.y) };
        let held = ui.interact(Id::new("side edge"), edge, Sense::Drag);
        if held.hovered || held.held {
            ui.ctx.cursor = rust_glass::context::Cursor::ResizeHorizontal;
            ui.painter().fill(Rect::from_center_size(vec2(panel.max.x, panel.center().y), vec2(2.0, panel.height())), 0.0, Color::WHITE.alpha(if held.held { 0.3 } else { 0.16 }));
        }
        let pointer = ui.ctx.pointer_or(vec2(panel.max.x, 0.0)).x;
        if held.double_clicked {
            // (back to how it comes: nothing is kept for it any more, so a later version's width applies)
            self.side = SIDE;
            self.dragging = None;
            self.side_chosen = false;
            self.remember();
            ui.ctx.request_relayout();
        } else if held.held {
            let (width, from) = *self.dragging.get_or_insert((self.side, pointer));
            let wanted = (width + pointer - from).clamp(SIDE_LIMITS.0, SIDE_LIMITS.1).round();
            if wanted != self.side {
                self.side = wanted;
                ui.ctx.request_relayout();
            }
        } else if self.dragging.take().is_some() {
            self.remember_side();
        }
    }

    fn sync_detail(&self, account: &Json) -> String {
        let stats = &account["syncStats"];
        if stats["totalEvents"].as_f64().unwrap_or(0.0) <= 0.0 {
            return String::new();
        }
        let mut parts = vec![self.t(if stats["lastDirection"] == "push" { "Pushed to Proton" } else { "Pulled from Proton" }), self.texts.counted("{count} event synced", "{count} events synced", stats["syncedEvents"].as_f64().unwrap_or(0.0))];
        let failed = stats["failedEvents"].as_f64().unwrap_or(0.0);
        if failed > 0.0 {
            parts.push(self.texts.with("{count} failed to decrypt", &[("count", &format!("{failed:.0}"))]));
        }
        parts.join(" · ")
    }

    // ─── Settings ──────────────────────────────────────────────────

    fn settings(&mut self, ui: &mut Ui) {
        ui.heading(&self.t("Settings"));
        ui.space(6.0);
        let app = self.app().clone();

        self.settings_accounts(ui);

        // Checks & Window
        ui.caption(&self.t("Sync Schedule").to_uppercase());
        titled(ui, &self.t("Checks & Window"), |ui| {
            let choices: [Choice; 3] = [
                ("pollIntervalMs", "Check for changes every", &[(30_000, "30 seconds"), (60_000, "1 minute"), (300_000, "5 minutes"), (600_000, "10 minutes"), (900_000, "15 minutes")]),
                ("eventLookbackDays", "Lookback", &[(30, "30 days"), (90, "90 days"), (180, "6 months"), (365, "1 year"), (730, "2 years")]),
                ("eventLookaheadDays", "Lookahead", &[(90, "90 days"), (180, "6 months"), (365, "1 year"), (730, "2 years"), (1095, "3 years")]),
            ];
            for (key, title, options) in choices {
                let labels: Vec<String> = options.iter().map(|(_, label)| self.t(label)).collect();
                let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
                let was = options.iter().position(|(value, _)| app[key].as_i64() == Some(*value)).unwrap_or(0);
                let mut now = was;
                SettingsRow::new(&self.t(title)).show(ui, |ui| {
                    ComboBox::new(&mut now, &labels).width(170.0).show(ui);
                });
                if now != was {
                    self.set(key, json!(options[now].0));
                }
            }
        });
        ui.secondary(&self.t("How often the bridge looks for changes while things are happening; after 10 quiet minutes it checks every 5 minutes. It also checks right away when your Mac wakes up or you change something in Calendar.app."));
        ui.space(10.0);

        self.settings_emails(ui);

        // General
        ui.caption(&self.t("System").to_uppercase());
        titled(ui, &self.t("General"), |ui| {
            // Appearance
            let themes = ["system", "light", "dark"];
            let labels = [self.t("Follow system"), self.t("Light"), self.t("Dark")];
            let was = themes.iter().position(|theme| app["theme"] == *theme).unwrap_or(0);
            let mut now = was;
            tabs(ui, &self.t("Appearance"), &mut now, &labels);
            if now != was {
                self.set("theme", json!(themes[now]));
            }
            // Interface
            let kinds = ["automatic", "glass", "simple"];
            let labels = [self.t("Automatic"), self.t("Liquid Glass"), self.t("Simple")];
            let was = kinds.iter().position(|kind| app["interface"] == *kind).unwrap_or(1);
            let mut now = was;
            tabs(ui, &self.t("Interface"), &mut now, &labels);
            if now != was {
                // (anything but Liquid Glass closes this window: the app opens the simple one on this page)
                self.set("interface", json!(kinds[now]));
            }
            // Language
            // (while the system's language is the one in use, it is named)
            let system = match app["appLanguages"].as_array().into_iter().flatten().find(|language| language["code"] == app["language"]).and_then(|language| language["name"].as_str()) {
                Some(name) if app["appLanguage"].as_str().unwrap_or("system") == "system" => self.texts.with("Same as macOS ({language})", &[("language", name)]),
                _ => self.t("Same as macOS"),
            };
            let languages: Vec<(String, String)> = std::iter::once(("system".to_string(), system))
                .chain(app["appLanguages"].as_array().into_iter().flatten().filter_map(|language| Some((language["code"].as_str()?.to_string(), language["name"].as_str()?.to_string()))))
                .collect();
            let labels: Vec<&str> = languages.iter().map(|(_, name)| name.as_str()).collect();
            let was = languages.iter().position(|(code, _)| app["appLanguage"] == code.as_str()).unwrap_or(0);
            let mut now = was;
            SettingsRow::new(&self.t("Language")).show(ui, |ui| {
                ComboBox::new(&mut now, &labels).width(210.0).show(ui);
            });
            if now != was {
                self.set("appLanguage", json!(languages[now].0));
            }
            // The switches
            let mut at_login = app["openAtLogin"] == true;
            SettingsRow::new(&self.t("Open on startup")).show(ui, |ui| {
                ui.add(Toggle::new(&mut at_login).tint(ui.ctx.theme.accent));
            });
            if at_login != (app["openAtLogin"] == true) {
                self.change("setOpenAtLogin", vec![json!(at_login)]);
            }
            if let Some(note) = app["openAtLoginNote"].as_str().filter(|note| !note.is_empty()) {
                ui.secondary(note);
            }
            let hints = [
                "When a change from Calendar.app could not be saved, when Proton cannot be reached for 5 minutes, and for mailbox problems.",
                "Off: notifications show no event names, calendars or addresses — useful if others can see your screen.",
                "A minute after the app starts and then once a day, the app asks GitHub for a newer version and downloads it in the background; you choose when to restart. Off: only the button on the Info page checks.",
            ];
            for (index, (key, title)) in [("notifications", "Show notifications"), ("notificationTitles", "Show event titles in notifications"), ("autoUpdate", "Check for updates automatically")].into_iter().enumerate() {
                let was = app[key] != false;
                let mut now = was;
                let enabled = key != "notificationTitles" || app["notifications"] != false;
                ui.add_enabled(enabled, |ui| {
                    SettingsRow::new(&self.t(title)).show(ui, |ui| {
                        ui.add(Toggle::new(&mut now).tint(ui.ctx.theme.accent));
                    });
                });
                if now != was {
                    self.set(key, json!(now));
                }
                ui.secondary(&self.t(hints[index]));
            }
        });
        ui.secondary(&self.t("Liquid Glass is drawn by the graphics card. Automatic opens it where the computer can draw it, and the simple window elsewhere."));
        ui.space(10.0);

        self.settings_pro(ui);
        self.settings_developer(ui);
    }
}

/// A text on one line that fits a width: what does not fit ends in "…".
fn fitted(ui: &mut Ui, text: &str, style: &TextStyle, width: f32) -> std::rc::Rc<rust_glass::text::TextLayout> {
    let whole = ui.layout_text(text, style);
    if whole.size.x <= width {
        return whole;
    }
    let letters: Vec<char> = text.chars().collect();
    let (mut fits, mut too_long) = (0, letters.len());
    while too_long - fits > 1 {
        let middle = (fits + too_long) / 2;
        let tried: String = letters[..middle].iter().chain(std::iter::once(&'…')).collect();
        if ui.layout_text(&tried, style).size.x <= width { fits = middle } else { too_long = middle }
    }
    let shown: String = letters[..fits].iter().chain(std::iter::once(&'…')).collect();
    ui.layout_text(&shown, style)
}

/// The icon of an account's calendars: a calendar's page in outline, with its two rings, and on its lower right
/// corner a small rounded square with the account's number. (Tobi, 2026-12-23, of four designs: "Design 2, but use
/// a rounded square to show the number instead of a circle". Before it was the app's menu-bar mark with the
/// number in it, which he did not like: what he had meant was only "an icon that displays a number".) Without a
/// number (0: there is one account only) it is the page alone, in the middle. Drawn in a box of twenty-four
/// units, as the other icons are.
///
/// `lit`: how much lighter than the panel the row is that the icon stands on (the chosen row, a row under the
/// pointer): the square is set off from the page by a rim of the row's own colour.
fn account_icon(ui: &mut Ui, middle: Vec2, size: f32, number: usize, ink: Color, lit: f32) {
    let unit = size / 24.0;
    // (the page alone stands in the middle of the box; with the square on its corner it makes room for it)
    // (and a little larger, as large as the icons of the other pages)
    let (shift, grown) = if number == 0 { ((2.0, 1.5), 1.2) } else { ((0.0, 0.0), 1.0) };
    let at = |x: f32, y: f32| vec2(middle.x + (x + shift.0 - 12.0) * unit * grown, middle.y + (y + shift.1 - 12.0) * unit * grown);
    let digits = ui.layout_text(&number.to_string(), &TextStyle::new(if number < 10 { 8.8 } else { 6.8 } * size / 21.0).weight(Weight::Bold));
    // (pieces lie over each other, and the number is cut out of its square: the ink is mixed with the panel's
    // purple into one solid colour first, and what is cut out is the row's own colour)
    let panel = Color::rgb(0.157, 0.075, 0.33);
    let ink = panel.lerp(Color::rgb(ink.r, ink.g, ink.b), ink.a);
    let ground = panel.lerp(Color::WHITE, lit);
    let width = 1.7 * unit;
    let mut painter = ui.painter();
    // The page, the line under its head, and the two rings.
    painter.stroke(Rect { min: at(2.4, 4.4), max: at(17.6, 18.6) }, 3.0 * unit * grown, width, ink);
    painter.line(at(2.8, 8.6), at(17.2, 8.6), width, ink);
    painter.line(at(6.6, 2.4), at(6.6, 6.0), width, ink);
    painter.line(at(13.4, 2.4), at(13.4, 6.0), width, ink);
    if number == 0 {
        return;
    }
    // The number's square on the corner, with a rim of the row's colour round it.
    let square = Rect::from_center_size(at(17.5, 17.7), vec2(10.8 * unit, 10.8 * unit));
    painter.fill(square.expand(1.5 * unit), 4.2 * unit, ground);
    painter.fill(square, 3.0 * unit, ink);
    painter.text(vec2(square.center().x - digits.size.x / 2.0, square.center().y - digits.size.y / 2.0 - 0.1 * unit), &digits, ground);
}

/// The icons of the three buttons at the side panel's foot, as the simple window draws them (index.html: twenty
/// units each way): refresh, add an account, quit.
fn foot_icon(ui: &mut Ui, which: usize, middle: Vec2, ink: Color) {
    let (unit, width) = (1.05, 1.7);
    let at = |x: f32, y: f32| vec2(middle.x + (x - 10.0) * unit, middle.y + (y - 10.0) * unit);
    let mut painter = ui.painter();
    let mut lines = |points: &[(f32, f32)]| {
        for pair in points.windows(2) {
            painter.line(at(pair[0].0, pair[0].1), at(pair[1].0, pair[1].1), width, ink);
        }
    };
    let degrees = f32::to_radians;
    match which {
        0 => {
            lines(&[(15.0, 2.5), (15.0, 5.9), (11.6, 5.9)]);
            lines(&[(5.0, 17.5), (5.0, 14.1), (8.4, 14.1)]);
            painter.arc(at(10.0, 10.0), 6.5 * unit, width, degrees(0.0), degrees(138.7), ink, ink);
            painter.arc(at(10.0, 10.0), 6.5 * unit, width, degrees(180.0), degrees(138.7), ink, ink);
        }
        1 => {
            // (his shoulders: the drawing's two curves, in short lines)
            let curve = |from: (f32, f32), a: (f32, f32), b: (f32, f32), to: (f32, f32)| -> Vec<(f32, f32)> {
                (0..=8).map(|step| step as f32 / 8.0).map(|t| {
                    let u = 1.0 - t;
                    (u * u * u * from.0 + 3.0 * u * u * t * a.0 + 3.0 * u * t * t * b.0 + t * t * t * to.0, u * u * u * from.1 + 3.0 * u * u * t * a.1 + 3.0 * u * t * t * b.1 + t * t * t * to.1)
                }).collect()
            };
            lines(&curve((2.5, 16.5), (2.5, 13.5), (5.0, 11.5), (8.0, 11.5)));
            lines(&curve((8.0, 11.5), (9.0, 11.5), (9.9, 11.7), (10.7, 12.1)));
            lines(&[(15.0, 11.5), (15.0, 17.5)]);
            lines(&[(12.0, 14.5), (18.0, 14.5)]);
            painter.arc(at(8.0, 6.5), 3.2 * unit, width, 0.0, std::f32::consts::TAU, ink, ink);
        }
        _ => {
            lines(&[(10.0, 2.5), (10.0, 9.5)]);
            painter.arc(at(10.0, 10.32), 6.5 * unit, width, degrees(308.0), degrees(284.0), ink, ink);
        }
    }
}

/// The glass of the page's tiles: real glass, but flat. Its edge bends the light only a little and is lit evenly
/// all round, so a tile lifts off the page without the deep, round edge a button has. (Tobi, 2026-12-24: glass
/// tiles, "the 3D effect less extreme" than the buttons and than the side panel's first tile.)
fn tile_glass(dark: bool) -> Material {
    // (in the dark window: dark glass that lets little through, not milky; Tobi, 2026-12-25)
    // (in the light window: clear glass with a breath of white, so that the sky and its clouds show through; as it
    // was, with white at 0.6 and everything behind it lifted to near white, a tile was a white sheet: Tobi,
    // 2026-12-23, "they appear entirely white like this")
    let light: (f32, (f32, f32)) = (0.14, (0.3, 1.0));
    let tint = if dark { Color::hex(0x100e1c).alpha(0.6) } else { Color::WHITE.alpha(light.0) };
    Material {
        refraction: 5.0,
        depth: 5.0,
        outer_refraction: 0.0,
        dispersion: 0.0,
        blur: if dark { 16.0 } else { 9.0 },
        light_range: if dark { (0.9, 1.0) } else { light.1 },
        dark_range: (0.02, 0.4),
        rim: 0.42,
        rim_base: 0.6,
        dark_edge: 0.0,
        light_spill: 0.0,
        inner_glow: 0.03,
        inner_shadow: 0.0,
        shadow: if dark { 0.3 } else { 0.14 },
        shadow_radius: 14.0,
        shadow_y: 4.0,
        shadow_tint: 0.0,
        glass_tint_response: 0.0,
        ..Material::REGULAR
    }
    .tinted(tint)
}

/// A tile of the page.
fn tile(ui: &mut Ui, inside: impl FnOnce(&mut Ui)) {
    let glass = tile_glass(ui.ctx.theme.dark);
    ui.glass_panel(glass, inside);
}

/// A tile with its title.
fn titled(ui: &mut Ui, title: &str, inside: impl FnOnce(&mut Ui)) {
    tile(ui, |ui| {
        let style = TextStyle::new(ui.ctx.theme.body_size + 1.0).weight(Weight::Semibold);
        let colour = ui.surface.text_color();
        ui.styled_text(title, style, colour);
        inside(ui);
    });
}

/// A small rounded label: the version, PRO, an account's state.
fn pill(ui: &mut Ui, text: &str, fill: Color, ink: Color) {
    let layout = ui.layout_text(text, &TextStyle::new(11.0).weight(Weight::Bold));
    let size = layout.size;
    let rect = ui.allocate(vec2(size.x + 16.0, 20.0));
    ui.painter().fill(rect, Corner::Capsule, fill);
    ui.painter().text_centered(rect, &layout, ink, 1.0);
}

/// A setting with three choices, all in sight: its name, and under it a row of tabs.
fn tabs(ui: &mut Ui, name: &str, chosen: &mut usize, labels: &[String; 3]) {
    ui.padded(vec2(0.0, 6.0), |ui| {
        ui.label(name);
        ui.add(Segmented::new(chosen, &[labels[0].as_str(), labels[1].as_str(), labels[2].as_str()]).width(ui.available_width().min(460.0)));
    });
}

/// A name and what it has: "Last Sync   1m ago".
fn row(ui: &mut Ui, name: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.vertical(150.0, |ui| ui.secondary(name));
        ui.label(value);
    });
}

/// The glass window is a program of its own, and it stands in the Dock while it is open, as the simple window
/// does. Inside the app's package macOS counts it as the app, and the app is a menu-bar app (Info.plist,
/// LSUIElement), which the window library leaves as the package says: so the glass window had no place in the
/// Dock at all and was not among the apps to switch to. (Tobi, 2026-12-23: "Only when in 'Simple' appearance, the
/// Neutron app icon pops up in the doc, but not when in 'Glass'.") It says itself that it is a regular app. The
/// Dock then shows the package's icon and name; outside a package (a developer's run) it would show the picture
/// of a bare program, and is given the app's icon.
#[cfg(target_os = "macos")]
fn in_the_dock() {
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSImage};
    let Some(main) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(main);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    if objc2_foundation::NSBundle::mainBundle().bundleIdentifier().is_none() {
        let data = objc2_foundation::NSData::with_bytes(include_bytes!("../../../resources/icons/app-icon.icns"));
        if let Some(icon) = NSImage::initWithData(NSImage::alloc(), &data) {
            #[allow(unsafe_code)]
            // SAFETY: on the main thread (the marker says so), with an image that lives through the call; the
            // application keeps its own reference.
            unsafe {
                app.setApplicationIconImage(Some(&icon));
            }
        }
    }
    // (an app that has just become a regular one is put in front once more: its window is there, and so is its
    // name in the menu bar)
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
}

/// The window without a title bar of its own, as the simple window is on the Mac (crates/app/src/window.rs: the
/// title bar lies over the page, the title is hidden, the three buttons stand at 19, 28 in the side panel). What is
/// drawn reaches to the window's top edge; the strip the buttons stand in still moves the window.
#[cfg(target_os = "macos")]
mod seamless {
    use objc2::rc::Retained;
    use objc2_app_kit::{NSView, NSWindow, NSWindowButton, NSWindowStyleMask, NSWindowTitleVisibility};
    use rust_glass::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    /// Where the first button stands, from the window's left and top edge (the simple window's numbers).
    const BUTTONS: (f64, f64) = (19.0, 28.0);

    thread_local! {
        /// The window, for placing its buttons again: the system puts them back whenever it lays the window out.
        static WINDOW: std::cell::RefCell<Option<Retained<NSWindow>>> = const { std::cell::RefCell::new(None) };
    }

    /// True if the window is seamless now: then the side panel leaves room for the buttons.
    pub fn made(window: &rust_glass::winit::window::Window) -> bool {
        let Ok(handle) = window.window_handle() else { return false };
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return false };
        #[allow(unsafe_code)]
        // SAFETY: winit hands out the pointer to its own view, which lives as long as the window; this runs on the
        // main thread, where the window was just made.
        let view: &NSView = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
        let Some(native) = view.window() else { return false };
        native.setStyleMask(native.styleMask() | NSWindowStyleMask::FullSizeContentView);
        native.setTitlebarAppearsTransparent(true);
        native.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        WINDOW.with(|window| *window.borrow_mut() = Some(native));
        place_buttons();
        true
    }

    /// Puts the three buttons where they belong, if they are not there. (Once a frame: cheap, and the system moves
    /// them back to its own places on every resize.)
    pub fn place_buttons() {
        WINDOW.with(|window| {
            let window = window.borrow();
            let Some(window) = window.as_ref() else { return };
            // (a window that fills the screen has its buttons in the system's own bar)
            if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
                return;
            }
            let buttons = [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton].map(|which| window.standardWindowButton(which));
            let [Some(close), Some(miniaturize), Some(zoom)] = buttons else { return };
            #[allow(unsafe_code)]
            // SAFETY: the buttons' view and the view it stands in belong to the window, which is alive.
            let Some(bar) = (unsafe { close.superview().and_then(|inner| inner.superview()) }) else { return };
            // The bar the buttons stand in is made as high as they need to stand lower.
            let high = close.frame().size.height + BUTTONS.1;
            let mut frame = bar.frame();
            if (frame.size.height - high).abs() > 0.5 {
                frame.size.height = high;
                frame.origin.y = window.frame().size.height - high;
                bar.setFrame(frame);
            }
            let step = miniaturize.frame().origin.x - close.frame().origin.x;
            let step = if step > 4.0 { step } else { 20.0 };
            for (index, button) in [close, miniaturize, zoom].iter().enumerate() {
                let mut origin = button.frame().origin;
                let x = BUTTONS.0 + index as f64 * step;
                if (origin.x - x).abs() > 0.5 {
                    origin.x = x;
                    button.setFrameOrigin(origin);
                }
            }
        });
    }
}

impl App for Window {
    fn setup(&mut self, ctx: &mut Context) {
        // The writing. On the Mac rust-glass takes the system's own typeface (San Francisco), which is what the
        // window was drawn and measured with. Everywhere else it would take whatever of a list of its own happens to
        // be installed (Segoe UI, Cantarell, Noto Sans, …): there the window is written in Inter, which comes with
        // the app (resources/fonts, its licence beside it), so that it looks the same on every computer.
        // NEUTRON_GLASS_FONT=inter tries that on a Mac. (Tobi, 2026-12-25: Inter everywhere, "on mac, SF Pro is
        // perfectly fine".)
        if cfg!(not(target_os = "macos")) || std::env::var("NEUTRON_GLASS_FONT").is_ok_and(|font| font == "inter") {
            for face in [&include_bytes!("../../../resources/fonts/Inter-Regular.ttf")[..], include_bytes!("../../../resources/fonts/Inter-Medium.ttf"), include_bytes!("../../../resources/fonts/Inter-SemiBold.ttf"), include_bytes!("../../../resources/fonts/Inter-Bold.ttf")] {
                ctx.text.add_font(face.to_vec());
            }
            ctx.text.sans = "Inter".into();
        }
        let design = &crate::aurora::DESIGNS[self.aurora.min(crate::aurora::DESIGNS.len() - 1)];
        self.sky = Some(ctx.add_image(crate::aurora::SIZE.0 as u32, crate::aurora::SIZE.1 as u32, crate::aurora::picture(design)));
        let foot = (crate::aurora::MOUNTAINS.0 as u32, crate::aurora::MOUNTAINS.1 as u32);
        self.mountains = Some(ctx.add_image(foot.0, foot.1, crate::aurora::mountains()));
        // (the light window's sky, with clouds at its foot)
        let day = &crate::aurora::DAYS[self.day.min(crate::aurora::DAYS.len() - 1)];
        self.day_sky = Some(ctx.add_image(crate::aurora::SIZE.0 as u32, crate::aurora::SIZE.1 as u32, crate::aurora::day_picture(day)));
        self.clouds = Some(ctx.add_image(foot.0, foot.1, crate::aurora::clouds(day)));
    }

    fn window_created(&mut self, window: &rust_glass::winit::window::Window) {
        self.system_dark = window.theme() == Some(rust_glass::winit::window::Theme::Dark);
        #[cfg(target_os = "macos")]
        {
            in_the_dock();
            self.seamless = seamless::made(window);
        }
    }

    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        // (only a real window is ever covered: pictures and tests have no waker)
        if ctx.waker().is_some() {
            if let Some(rest) = self.hurry.rest(std::time::Instant::now()) {
                std::thread::sleep(rest);
            }
            // (how many frames a second the window draws, said once a second: NEUTRON_GLASS_FRAMES=1)
            if std::env::var_os("NEUTRON_GLASS_FRAMES").is_some() {
                self.counted.1 += 1;
                let second = ctx.time as u64;
                if second != self.counted.0 {
                    eprintln!("second {second}: {} frames", self.counted.1);
                    self.counted = (second, 0);
                }
            }
        }
        #[cfg(target_os = "macos")]
        if self.seamless {
            seamless::place_buttons();
        }
        self.listen(ctx);
        let dark = self.dark();
        ctx.theme.dark = dark;
        ctx.theme.accent = Color::hex(if dark { VIOLET_ON_DARK } else { VIOLET });
        let screen = ctx.screen;
        let side = Rect { min: screen.min, max: vec2(screen.min.x + self.side.min(screen.width() * 0.5), screen.max.y) };
        // The page's ground: by night a sky with a purple aurora over black mountains (Tobi, 2026-12-24), by day a
        // light sky made of the same curtains over clouds (2026-12-25), both drawn by aurora.rs. The picture fills
        // the page beside the side panel, cut at its edges where the page is wider or higher than it.
        let ground = if dark { self.sky.map(|sky| (sky, self.mountains, 0x04040c)) } else { self.day_sky.map(|sky| (sky, self.clouds, 0xfbfaff)) };
        match ground {
            Some((sky, mountains, under)) => {
                let page = Rect { min: vec2(side.max.x, screen.min.y), max: screen.max };
                ctx.background().fill(screen.expand(64.0), 0.0, Color::hex(under));
                let (wide, high) = (crate::aurora::SIZE.0 as f32, crate::aurora::SIZE.1 as f32);
                let (shown_wide, shown_high) = if page.width() / page.height() > wide / high { (1.0, (page.height() / page.width()) * (wide / high)) } else { ((page.width() / page.height()) * (high / wide), 1.0) };
                // (cut evenly left and right; from the top when it has to be, for the aurora stands low)
                let part = Rect { min: vec2((1.0 - shown_wide) / 2.0, 1.0 - shown_high), max: vec2((1.0 + shown_wide) / 2.0, 1.0) };
                ctx.background().image(page, 0.0, sky, part, Color::WHITE);
                // (the stars are drawn here, sharp at any size; by day there are none)
                if dark {
                    for (x, y, size, bright) in crate::aurora::stars() {
                        let at = vec2(page.min.x + x * page.width(), page.min.y + y * page.height());
                        ctx.background().fill(Rect::from_center_size(at, vec2(size, size)), Corner::Capsule, Color::hex(0xe9e4ff).alpha(bright));
                    }
                }
                // The mountains (by day the clouds) along the page's foot, over sky and stars: as wide as the page,
                // and as high as their picture is for that width (within bounds, so a very wide or a narrow page
                // keeps its peaks).
                if let Some(mountains) = mountains {
                    let high = (page.width() * crate::aurora::MOUNTAINS.1 as f32 / crate::aurora::MOUNTAINS.0 as f32).clamp(84.0, 170.0);
                    let foot = Rect { min: vec2(page.min.x, page.max.y - high), max: page.max };
                    ctx.background().image(foot, 0.0, mountains, Rect { min: vec2(0.0, 0.0), max: vec2(1.0, 1.0) }, Color::WHITE);
                }
            }
            // (a plain ground where there is no picture: a window that has not been set up, as in some tests)
            None => {
                let (top, bottom) = if dark { (0x1d1a29, 0x15131d) } else { (0xfbfaff, 0xf1edff) };
                ctx.background().gradient(screen.expand(64.0), 0.0, Color::hex(top), Color::hex(bottom), vec2(0.0, 1.0));
                let glow = Color::hex(VIOLET).alpha(if dark { 0.2 } else { 0.1 });
                ctx.background().shadow(Rect::from_center_size(vec2(side.max.x + 120.0, screen.min.y - 40.0), vec2(360.0, 200.0)), Corner::Capsule, 170.0, glow);
                ctx.background().shadow(Rect::from_center_size(vec2(screen.max.x - 60.0, screen.max.y + 60.0), vec2(420.0, 240.0)), Corner::Capsule, 190.0, glow);
            }
        }
        // The side panel's ground: the simple window's purple (styles.css: --sidebar-top, --sidebar-bottom), a
        // little light from its top left corner, and a fine line where the page begins.
        let ground = Rect { min: vec2(-64.0, -64.0), max: vec2(side.max.x, screen.max.y + 64.0) };
        ctx.background().gradient(ground, 0.0, Color::hex(0x22114d), Color::hex(0x2d1668), vec2(0.0, 1.0));
        let corner = ctx.background().add_mask(ground, 0.0, false, rust_glass::paint::Feather { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 });
        ctx.background().with_mask(corner, |painter| painter.shadow(Rect::from_center_size(side.min, vec2(40.0, 40.0)), Corner::Capsule, 150.0, Color::WHITE.alpha(0.12)));
        ctx.background().fill(Rect { min: vec2(side.max.x - 1.0, -64.0), max: vec2(side.max.x, screen.max.y + 64.0) }, 0.0, Color::WHITE.alpha(0.07));
        // The page reaches to the window's right edge, so that its scroll bar stands there and not on the tiles;
        // what is on it keeps a margin on both sides.
        let main = Rect { min: vec2(side.max.x, 0.0), max: screen.max };
        let page = self.page;
        region(ctx, "page", main, |ui| {
            // (a sign-in takes the place of every page, as in the simple window)
            let signing_in = self.signing_in();
            ScrollArea::new().insets(if self.seamless { 44.0 } else { 18.0 }, 24.0).content_width((main.width() - 48.0).clamp(1.0, 720.0)).show(ui, |ui| match (signing_in, page) {
                (Some(account), _) => self.sign_in(ui, &account),
                (None, Page::Overview) => self.overview(ui),
                (None, Page::Calendars) => self.calendars(ui),
                (None, Page::Setup) => self.setup_page(ui),
                (None, Page::Settings) => self.settings(ui),
                (None, Page::Info) => self.info(ui),
            });
        });
        self.dialogs(ctx);
        // (the side panel is dark in a light window too, as in the simple one: light writing on purple)
        ctx.theme.dark = true;
        region(ctx, "side", side, |ui| self.side(ui, side));
        ctx.theme.dark = dark;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_glass::headless::Headless;
    use rust_glass::input::Event;

    fn window(keep: Option<std::path::PathBuf>) -> Window {
        let mut window = Window::new(Link::alone()).keeping(keep);
        window.state = json!({ "accounts": [{ "accountId": "a", "username": "tobi@proton.test", "message": "Bridge connected", "appVersion": "2.0.0" }] });
        window
    }

    /// Every text the window shows is in every catalog: the texts are taken from the window's sources, where they
    /// stand as written words (whatever begins with a capital letter or has a space in it and is not a name the
    /// window uses for itself). The two forms of a counted text are one entry there ("one|other").
    #[test]
    fn every_text_of_the_window_is_translated() {
        use std::collections::HashSet;
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        // (of each source what stands before its tests, and no comment)
        let before_tests = |file: &&str| std::fs::read_to_string(folder.join(file)).expect("a source").split("\n#[cfg(test)]\nmod tests").next().unwrap_or("").to_string();
        let sources: String = ["src/window.rs", "src/pages.rs", "src/pages_more.rs"].iter().map(before_tests).collect::<Vec<_>>().join("\n").lines().filter(|line| !line.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
        let written = regex::Regex::new(r####"r##"(.*?)"##|"((?:[^"\\]|\\.)*)""####).expect("pattern");
        let texts: Vec<String> = written.captures_iter(&sources).map(|found| found.get(1).map_or_else(|| found[2].replace("\\\"", "\"").replace("\\n", "\n"), |raw| raw.as_str().to_string())).collect();
        // Names and words that are the same in every language, and what is no text at all.
        let not_texts: HashSet<&str> = [
            "NEUTRON CALENDAR BRIDGE", "PRO", "Calendar.app", "Thunderbird", "Proton", "Calendar", "GPL-3.0-only", "GNU General Public License v3", "Support me on Ko-fi", "github.com/TactlessAutist",
            "Neutron Calendar Bridge  v{version}", "Inter", "{key} {value}", " ({error})", "# Changelog", "side bar", "side edge", "side button", "foot account", "settings account", "sync group", "herbert's tile", "the side panel", "neutron-glass-test-{}.json",
        ]
        .into_iter()
        .collect();
        let is_text = |text: &str| {
            let letters = text.chars().filter(|letter| letter.is_alphabetic()).count();
            let capital = text.chars().next().is_some_and(char::is_uppercase) && text.chars().any(char::is_lowercase);
            letters >= 3 && (capital || text.contains(' ')) && !text.contains("{}") && !text.contains("{:") && !text.starts_with("http") && !text.contains("%") && !not_texts.contains(text) && text.chars().any(char::is_lowercase)
        };
        let texts: Vec<&String> = texts.iter().filter(|text| is_text(text)).collect();
        assert!(texts.len() > 200, "{} texts", texts.len());
        for language in ["de", "nl", "fr", "es", "it"] {
            let catalog: HashMap<String, Json> = serde_json::from_str(&std::fs::read_to_string(folder.join(format!("../../locales/{language}.json"))).expect("a catalog")).expect("a catalog of texts");
            let forms: HashSet<&str> = catalog.keys().flat_map(|key| key.split('|')).collect();
            let collapsed = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
            let own = Texts::own();
            let missing: Vec<&&String> = texts.iter().filter(|text| !catalog.contains_key(text.as_str()) && !forms.contains(text.as_str()) && !catalog.contains_key(&collapsed(text)) && !own.contains(&text.as_str())).collect();
            assert!(missing.is_empty(), "{language}: {missing:#?}");
        }
    }

    /// An account with everything the pages can show.
    fn full_state() -> Json {
        let calendar = |id: &str, kind: &str, state: &str| json!({ "protonCalendarId": id, "slug": id, "displayName": id, "color": "#8f76ff", "kind": kind, "syncEnabled": true, "status": "warning", "statusMessage": "Proton could not be reached.", "syncState": state, "queuedManually": true, "lastPolledAt": 1.0e12, "lastSyncedAt": 1.0e12 });
        json!({
            "accounts": [{
                "accountId": "a", "username": "tobi@proton.test", "accountLabel": "tobi@proton.test", "message": "Bridge connected", "appVersion": "2.0.0", "health": "healthy", "signedIn": true, "proUnlocked": true,
                "calendars": [calendar("private", "own", "idle"), calendar("work", "own", "syncing"), calendar("team", "shared", "queued"), calendar("holidays", "holidays", "idle")],
                "addresses": ["tobi@proton.test", "t.alias@proton.test"], "caldav": { "host": "127.0.0.1", "port": 31876, "username": "tobi", "serverPath": "/principals/tobi/" },
                "calendarApp": { "lastRequestAt": 1.0e12 }, "thunderbird": {}, "otherClient": {}, "pendingChanges": 2, "waitingEmails": 1, "localCopyNote": "The local copy was made anew.",
                "caldavLogin": { "since": 1.0e12, "lastAt": 1.0e12, "attempts": 3, "app": "Calendar.app" },
                "recentCalDAVErrors": [{ "at": 1.0e12, "method": "PUT", "path": "/calendars/tobi/work/abc.ics", "status": 412, "message": "Changed meanwhile." }],
                "invitationsSupported": true, "invitationEmailMode": "test", "invitationEmailAllowlist": ["ada@example.org"], "invitationEmailLanguages": [{ "code": "de", "name": "Deutsch" }],
                "recentInvitationEmails": [{ "at": "2026-12-23T10:00:00Z", "kind": "invitation", "eventTitle": "Planning", "to": [{ "email": "ada@example.org", "delivery": "proton" }], "outcome": "sent" }, { "at": "2026-12-23T11:00:00Z", "kind": "received", "answer": "ACCEPTED", "eventTitle": "Planning", "from": "ada@example.org", "outcome": "applied", "detail": "Noted." }],
                "calendarEmailsSupported": true, "calendarEmailsAfter": "folder", "calendarEmailsFolder": "Calendar", "calendarEmailsStatus": { "moved": 4, "waiting": 2, "left": 1, "destination": "Calendar", "problem": "The folder is full." },
                "developerMode": true, "detailedLogging": "24h", "detailedLoggingUntil": 1.0e12, "requestStats": { "lastHour": 42 }, "invitationEmailModeSetting": "dry-run",
            }, { "accountId": "b", "username": "work@proton.test", "message": "Signed out", "health": "disconnected", "signedIn": false, "calendars": [] }],
            "update": { "status": "downloaded", "version": "2.0.1" },
        })
    }

    /// Every page is drawn, light and dark, for an account that has everything and for none; and a sign-in takes
    /// the place of the pages: for a new account, for one that Proton asks a code of, and for one it wants to
    /// verify.
    #[test]
    fn every_page_is_drawn_and_a_sign_in_takes_their_place() {
        let Ok(mut host) = Headless::new(1100, 900, 1.0) else { return };
        let mut app = window(None);
        <Window as App>::setup(&mut app, &mut host.ctx);
        for state in [full_state(), json!({ "accounts": [] })] {
            app.state = state;
            for dark in [true, false] {
                app.forced_dark = Some(dark);
                for page in [Page::Overview, Page::Calendars, Page::Setup, Page::Settings, Page::Info] {
                    app.page = page;
                    app.forms.manual = true;
                    app.forms.unlocking = true;
                    host.step(&mut app, 0.05, &[]);
                    host.step(&mut app, 0.05, &[]);
                }
            }
        }
        // (no account: the sign-in for a new one)
        assert!(app.signing_in().is_some());
        app.state = full_state();
        assert!(app.signing_in().is_none());
        app.reauth = Some("b".into());
        assert_eq!(app.signing_in().map(|account| account["accountId"].clone()), Some(json!("b")));
        app.state["accounts"][0]["signInPrompt"] = json!({ "kind": "second-factor", "wrong": true, "expiresAt": 1 });
        assert_eq!(app.signing_in().map(|account| account["accountId"].clone()), Some(json!("a")), "an account that is asked something comes first");
        host.step(&mut app, 0.05, &[]);
        app.state["accounts"][0]["signInPrompt"] = json!({ "kind": "mailbox-password", "background": true });
        host.step(&mut app, 0.05, &[]);
        app.state["accounts"][0]["signInPrompt"] = Json::Null;
        app.state["accounts"][0]["pendingHumanVerification"] = json!({ "methods": ["captcha"], "expiresAt": 1_800_000_000 });
        host.step(&mut app, 0.05, &[]);
        app.state["accounts"][0]["pendingHumanVerification"] = json!({ "methods": ["email"], "title": "Check your email" });
        host.step(&mut app, 0.05, &[]);
        // The questions and the changelog.
        app.state = full_state();
        app.reauth = None;
        for confirm in [Confirm::SignOut("a".into()), Confirm::Remove("b".into()), Confirm::Live] {
            app.confirm = Some(confirm);
            host.step(&mut app, 0.05, &[]);
        }
        app.confirm = None;
        app.changelog = Some("# Changelog\n\n## 2.0.0 (the Rust rewrite)\n\n- **A new window.** Drawn in `glass`.\n\nUpdating: nothing to do.".into());
        app.changelog_open = true;
        host.step(&mut app, 0.05, &[]);
        host.step(&mut app, 0.05, &[Event::Key(rust_glass::input::Key::Escape)]);
        host.step(&mut app, 0.05, &[]);
        assert!(!app.changelog_open, "Escape closes it");
    }

    /// The dot beside an account's name follows the simple window's rules.
    #[test]
    fn an_account_s_dot_says_how_it_stands() {
        let account = |health: &str, signed_in: bool, status: &str| json!({ "health": health, "signedIn": signed_in, "verifiedThisRun": true, "calendars": [{ "syncEnabled": true, "status": status }, { "syncEnabled": false, "status": "error" }] });
        let label = |account: Json| pages::account_dot(&account).1;
        assert_eq!(label(account("healthy", true, "ok")), "In Sync", "a calendar that is not synced does not count");
        assert_eq!(label(account("healthy", true, "warning")), "Needs Attention");
        assert_eq!(label(account("healthy", true, "error")), "Problem");
        assert_eq!(label(account("syncing", true, "warning")), "Syncing — Needs Attention");
        assert_eq!(label(account("syncing", true, "ok")), "Syncing");
        assert_eq!(label(account("connecting", false, "ok")), "Connecting");
        assert_eq!(label(account("disconnected", false, "ok")), "Signed Out");
    }

    #[test]
    fn the_side_panel_is_dragged_by_its_edge_and_its_width_is_kept() {
        // (a window needs a graphics card, which a machine that only builds may not have)
        let Ok(mut host) = Headless::new(1000, 700, 1.0) else { return };
        let file = std::env::temp_dir().join(format!("neutron-glass-test-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let mut app = window(Some(file.clone()));
        assert_eq!(app.side, SIDE);
        app.setup(&mut host.ctx);
        host.step(&mut app, 0.1, &[]);
        let mut then = |app: &mut Window, events: &[Event]| {
            host.step(app, 0.02, events);
            host.step(app, 0.02, &[]);
        };
        then(&mut app, &[Event::PointerMoved(vec2(SIDE, 300.0))]);
        then(&mut app, &[Event::PointerDown]);
        then(&mut app, &[Event::PointerMoved(vec2(SIDE + 60.0, 300.0))]);
        assert_eq!(app.side, SIDE + 60.0, "it follows the pointer");
        then(&mut app, &[Event::PointerMoved(vec2(900.0, 300.0))]);
        assert_eq!(app.side, SIDE_LIMITS.1, "and is no wider than the simple window's");
        then(&mut app, &[Event::PointerMoved(vec2(20.0, 300.0))]);
        assert_eq!(app.side, SIDE_LIMITS.0, "and no narrower");
        then(&mut app, &[Event::PointerMoved(vec2(300.0, 300.0))]);
        then(&mut app, &[Event::PointerUp]);
        assert_eq!(app.side, 300.0);
        assert_eq!(window(Some(file.clone())).side, 300.0, "the next window is as wide");
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn his_eyes_follow_the_pointer_and_then_look_ahead_again() {
        let Ok(mut host) = Headless::new(1060, 820, 1.0) else { return };
        let mut app = window(None);
        app.state["accounts"][0]["proUnlocked"] = json!(true);
        app.herbert.pinned = Some(((2027, 8, 8), 11));
        app.setup(&mut host.ctx);
        host.step(&mut app, 0.1, &[]);
        assert_eq!(app.herbert.looking(), (0.0, 0.0), "nothing to look at: straight ahead");
        // The pointer far to the right of him and above: his eyes go there, in a moment and not at once.
        host.step(&mut app, 0.02, &[Event::PointerMoved(vec2(1000.0, 60.0))]);
        host.step(&mut app, 0.02, &[]);
        let first = app.herbert.looking();
        assert!(first.0 > 0.05 && first.0 < 0.9 && first.1 < -0.05, "on their way: {first:?}");
        for _ in 0..30 {
            host.step(&mut app, 0.033, &[]);
        }
        assert_eq!(app.herbert.looking(), (1.0, -1.0), "all the way to the right and up");
        // The pointer rests: after four seconds he looks ahead again.
        for _ in 0..150 {
            host.step(&mut app, 0.033, &[]);
        }
        assert_eq!(app.herbert.looking(), (0.0, 0.0));
        // Below him and to the left.
        host.step(&mut app, 0.02, &[Event::PointerMoved(vec2(10.0, 810.0))]);
        for _ in 0..30 {
            host.step(&mut app, 0.033, &[]);
        }
        let (x, y) = app.herbert.looking();
        assert!(x < -0.3 && y > 0.5, "{x} {y}");
    }

    #[test]
    fn a_double_click_beside_him_calms_him_down() {
        let Ok(mut host) = Headless::new(1060, 820, 1.0) else { return };
        let mut app = window(None);
        app.state["accounts"][0]["proUnlocked"] = json!(true);
        app.herbert.pinned = Some(((2027, 8, 8), 11));
        app.texts = Texts::from(&json!({ "language": "en", "catalog": {} }));
        app.setup(&mut host.ctx);
        app.mind.without_small_life();
        host.step(&mut app, 0.1, &[]);
        let mut click = |app: &mut Window, at: Vec2, times: usize| {
            host.step(app, 0.02, &[Event::PointerMoved(at)]);
            for _ in 0..times {
                host.step(app, 0.02, &[Event::PointerDown]);
                host.step(app, 0.02, &[Event::PointerUp]);
            }
            for _ in 0..4 {
                host.step(app, 0.033, &[]);
            }
        };
        let (page, him) = (vec2(800.0, 700.0), vec2(170.0, 560.0));
        // He wiggles after a sync, and says something. One click beside him: he goes on.
        app.mind.play("synced");
        click(&mut app, page, 0);
        assert!(app.mind.classes().contains("motion-wiggle") && app.mind.bubble.is_some(), "{}", app.mind.classes());
        click(&mut app, page, 1);
        assert!(app.mind.classes().contains("motion-wiggle"), "one click is not enough");
        // A double click beside him: he is calm, and quiet.
        click(&mut app, page, 2);
        assert!(!app.mind.classes().contains("is-reacting") && app.mind.bubble.is_none(), "{}", app.mind.classes());
        // A double click on him is not that: he dances.
        click(&mut app, him, 2);
        assert!(app.mind.classes().contains("react-dance"), "{}", app.mind.classes());
        // With nothing going on, a double click beside him does nothing.
        click(&mut app, page, 2);
        click(&mut app, page, 2);
        assert!(!app.mind.classes().contains("is-reacting"));
    }

    /// What has left his card can be asked about: a click on a shoot of the vine beside the card's corner makes
    /// him tell about the vine.
    #[test]
    fn a_shoot_beside_his_card_tells() {
        use crate::herbert::Under;
        let Ok(mut host) = Headless::new(1060, 820, 1.0) else { return };
        let mut app = window(None);
        app.state["accounts"][0]["proUnlocked"] = json!(true);
        app.herbert.pinned = Some(((2027, 8, 8), 11));
        app.texts = Texts::from(&json!({ "language": "en", "catalog": {} }));
        <Window as App>::setup(&mut app, &mut host.ctx);
        app.mind.without_small_life();
        for _ in 0..12 {
            host.step(&mut app, 0.5, &[]);
        }
        // (his card ends 14 points before the panel's edge: the shoots are looked for beyond it)
        let right = app.side - 14.0;
        let beside = (300..560).step_by(2).flat_map(|y| (0..13).map(move |x| vec2(right + 0.5 + x as f32, y as f32))).find(|at| app.herbert.under(*at) == Some(Under::Thing("vine".into())));
        let at = beside.expect("a shoot of the vine beside his card");
        host.step(&mut app, 0.05, &[Event::PointerMoved(at)]);
        host.step(&mut app, 0.05, &[Event::PointerDown]);
        host.step(&mut app, 0.05, &[Event::PointerUp]);
        host.step(&mut app, 0.1, &[]);
        assert!(app.mind.classes().contains("react-tell") && app.mind.bubble.is_some(), "{}", app.mind.classes());
    }

    #[test]
    fn a_click_on_his_card_finds_what_lies_there() {
        use crate::herbert::Under;
        let Ok(mut host) = Headless::new(1060, 820, 1.0) else { return };
        let mut app = window(None);
        app.state["accounts"][0]["proUnlocked"] = json!(true);
        // (a summer morning: the sun is up, bees are about, flowers stand beside him)
        app.herbert.pinned = Some(((2027, 8, 8), 11));
        app.texts = Texts::from(&json!({ "language": "en", "catalog": {} }));
        app.setup(&mut host.ctx);
        app.mind.without_small_life();
        for _ in 0..12 {
            host.step(&mut app, 0.5, &[]);
        }
        // What lies where on his card, looked up point by point.
        let mut places: std::collections::HashMap<Under, Vec<Vec2>> = std::collections::HashMap::new();
        for y in (300..810).step_by(3) {
            for x in (16..336).step_by(3) {
                let at = vec2(x as f32, y as f32);
                if let Some(under) = app.herbert.under(at) {
                    places.entry(under).or_default().push(at);
                }
            }
        }
        // (for each, the place of it that is nearest to the middle of all its places: well inside it)
        let found: std::collections::HashMap<Under, Vec2> = places
            .into_iter()
            .map(|(under, at)| {
                let middle = at.iter().fold(vec2(0.0, 0.0), |sum, one| sum + *one) / at.len() as f32;
                let nearest = at.iter().copied().min_by(|a, b| (*a - middle).length().total_cmp(&(*b - middle).length())).unwrap_or(middle);
                (under, nearest)
            })
            .collect();
        let parts: Vec<&str> = found.keys().filter_map(|under| if let Under::Part(part) = under { Some(part.as_str()) } else { None }).collect();
        for part in ["nose", "ear", "horn", "bag", "tail", "belly", "face"] {
            assert!(parts.contains(&part), "{part} is not found on him: {parts:?}");
        }
        let things: Vec<&str> = found.keys().filter_map(|under| if let Under::Thing(thing) = under { Some(thing.as_str()) } else { None }).collect();
        assert!(things.contains(&"sun") && things.len() >= 4, "{things:?}");
        assert_eq!(app.herbert.under(vec2(700.0, 400.0)), None, "the page is not his card");
        fn click(host: &mut Headless, app: &mut Window, at: Vec2, held: f64) -> String {
            host.step(app, 0.02, &[Event::PointerMoved(at)]);
            host.step(app, 0.02, &[Event::PointerDown]);
            if held > 0.0 {
                for _ in 0..(held / 0.05) as usize {
                    host.step(app, 0.05, &[]);
                }
            }
            let during = app.mind.classes();
            host.step(app, 0.02, &[Event::PointerUp]);
            for _ in 0..3 {
                host.step(app, 0.033, &[]);
            }
            during
        }
        fn rest(host: &mut Headless, app: &mut Window) {
            // (away from him, until what he was doing is over)
            host.step(app, 0.02, &[Event::PointerMoved(vec2(700.0, 400.0))]);
            for _ in 0..24 {
                host.step(app, 0.5, &[]);
            }
        }
        rest(&mut host, &mut app);
        // A click on his nose: a boop. On the sun: he tells the time.
        click(&mut host, &mut app, found[&Under::Part("nose".into())], 0.0);
        assert!(app.mind.classes().contains("react-boop"), "{}", app.mind.classes());
        rest(&mut host, &mut app);
        click(&mut host, &mut app, found[&Under::Thing("sun".into())], 0.0);
        assert!(app.mind.classes().contains("react-tell") && app.mind.bubble.as_ref().is_some_and(|bubble| bubble.text.contains(':')), "{}", app.mind.classes());
        rest(&mut host, &mut app);
        // A long press on his belly: petting while it lasts, over when it ends, and no touch after it.
        let during = click(&mut host, &mut app, found[&Under::Part("belly".into())], 0.8);
        assert!(during.contains("react-pet"), "{during}");
        assert!(!app.mind.classes().contains("is-reacting"), "{}", app.mind.classes());
        // A long press on the sun is no petting: a thing is told about when it is let go.
        let during = click(&mut host, &mut app, found[&Under::Thing("sun".into())], 0.8);
        assert!(!during.contains("react-pet"), "{during}");
        assert!(app.mind.classes().contains("react-tell"));
    }

    #[test]
    fn frames_nobody_sees_are_slowed_down_and_seen_ones_are_not() {
        use std::time::{Duration, Instant};
        let start = Instant::now();
        // A screen's pace, sixty and a hundred and twenty frames a second: never a rest.
        for every in [16_667, 8_333] {
            let mut hurry = Hurry::default();
            assert!((0..600).all(|frame| hurry.rest(start + Duration::from_micros(every * frame)).is_none()));
        }
        // A second pass over the same frame now and then (the layout changed): no rest either.
        let mut hurry = Hurry::default();
        let mut now = start;
        for frame in 0..600 {
            now += Duration::from_micros(if frame % 2 == 0 { 8_000 } else { 300 });
            assert!(hurry.rest(now).is_none());
        }
        // A covered window, a frame every third of a thousandth of a second: from the thirtieth on each one rests,
        // and goes on resting for as long as they come like that.
        let mut hurry = Hurry::default();
        let (mut now, mut rested) = (start, 0);
        for frame in 0..200 {
            now += Duration::from_micros(300);
            if let Some(rest) = hurry.rest(now) {
                assert!(frame >= 30);
                now += rest;
                rested += 1;
            }
        }
        assert_eq!(rested, 170);
        // Seen again: at once at the screen's pace.
        now += Duration::from_millis(8);
        assert!(hurry.rest(now).is_none());
    }

    #[test]
    fn a_long_address_ends_in_dots_where_the_panel_is_narrow() {
        let Ok(mut host) = Headless::new(600, 400, 1.0) else { return };
        struct Probe(Vec<f32>);
        impl App for Probe {
            fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
                let screen = ctx.screen;
                region(ctx, "probe", screen, |ui| {
                    let style = TextStyle::new(11.5);
                    self.0 = vec![fitted(ui, "a-very-long-name-of-somebody@proton.test", &style, 120.0).size.x, fitted(ui, "short@proton.test", &style, 120.0).size.x, ui.layout_text("short@proton.test", &style).size.x];
                });
            }
        }
        let mut probe = Probe(Vec::new());
        host.step(&mut probe, 0.1, &[]);
        assert!(probe.0[0] <= 120.0 && probe.0[0] > 90.0, "cut to fit, and not more than needed: {:?}", probe.0);
        assert_eq!(probe.0[1], probe.0[2], "what fits is left alone");
    }
}
