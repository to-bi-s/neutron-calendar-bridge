//! The window: a side panel of glass over the app's purple, and beside it the page.
//!
//! Everything it shows comes from the app, as the same state the simple window's page gets ("getBridgeState"), and
//! everything it changes goes to the app by the same calls. It keeps nothing of its own.

use std::collections::HashMap;

use rust_glass::context::HostCommand;
use rust_glass::prelude::*;
use serde_json::{Value as Json, json};

use crate::link::{Heard, Link};
use crate::texts::Texts;

/// The side panel's width and the room around it, in points.
const SIDE: f32 = 259.0;
const EDGE: f32 = 12.0;
/// The app's violet (styles.css: --primary), a little lighter where the window is dark.
const VIOLET: u32 = 0x6d4aff;
const VIOLET_ON_DARK: u32 = 0x8f76ff;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Overview,
    Settings,
}

impl Page {
    fn named(name: &str) -> Option<Page> {
        match name {
            "overview" => Some(Page::Overview),
            "settings" => Some(Page::Settings),
            _ => None,
        }
    }
}

/// A page in the side panel's list: one the glass window has (`page`), or one that opens in the simple window.
struct NavRow {
    icon: Icon,
    label: String,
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
}

pub struct Window {
    link: Link,
    /// What the app last said there is (its answer to "getBridgeState").
    pub state: Json,
    pub texts: Texts,
    pub page: Page,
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
}

impl Window {
    pub fn new(link: Link) -> Window {
        Window { link, state: Json::Null, texts: Texts::default(), page: Page::Overview, asked: HashMap::new(), started: false, system_dark: false, forced_dark: None, problem: None, herbert: crate::herbert::Herbert::default(), mind: crate::mind::Mind::default() }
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
                Heard::Answer(id, answer) => match (self.asked.remove(&id), answer) {
                    (Some(Asked::Texts), Ok(answer)) => self.texts = Texts::from(&answer),
                    (_, Ok(answer)) if answer["accounts"].is_array() => {
                        self.state = answer;
                        // (what has happened since the last state makes Herbert react)
                        self.mind.feed(&self.state);
                        if self.app()["language"].as_str().is_some_and(|language| language != self.texts.language) {
                            self.ask("getTranslations", vec![], Asked::Texts);
                        }
                    }
                    (_, Ok(_)) => self.ask("getBridgeState", vec![], Asked::State),
                    (_, Err(error)) => {
                        self.problem = Some(error);
                        self.ask("getBridgeState", vec![], Asked::State);
                    }
                },
                Heard::Changed => self.ask("getBridgeState", vec![], Asked::State),
                Heard::Show(page, _account) => {
                    if let Some(page) = page.as_deref().and_then(Page::named) {
                        self.page = page;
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

    pub fn page_name(&self) -> String {
        format!("{:?}", self.page)
    }

    /// A page the glass window does not have yet opens in the simple window.
    fn open_simple(&self, page: &str, account: Option<&str>) {
        self.link.tell(&json!({ "simple": { "page": page, "account": account } }));
    }

    // ─── The side panel ─────────────────────────────────────────────

    fn side(&mut self, ui: &mut Ui) {
        let app = self.app().clone();
        let accounts: Vec<Json> = self.state["accounts"].as_array().cloned().unwrap_or_default();
        let white = Color::WHITE;
        ui.space(26.0); // (the window's own buttons sit above this on the Mac)
        ui.styled_text("NEUTRON CALENDAR BRIDGE", TextStyle::new(11.0).weight(Weight::Bold), white.alpha(0.74));
        ui.horizontal(|ui| {
            pill(ui, &format!("V{}", app["appVersion"].as_str().unwrap_or("")), white.alpha(0.16), white.alpha(0.86));
            if app["proUnlocked"] == true {
                pill(ui, "PRO", Color::hex(0xffcf4a), Color::hex(0x3a2a00));
            }
        });
        ui.space(8.0);
        // The pages: those the glass window has, and the others, which open in the simple window.
        let row = |icon, label: String, page, simple, account| NavRow { icon, label, page, simple, account };
        let mut rows = vec![row(Icon::Home, self.t("Overview"), Some(Page::Overview), "overview", None)];
        for account in &accounts {
            let name = account["username"].as_str().filter(|name| !name.is_empty() && accounts.len() > 1);
            let label = name.map_or_else(|| self.t("Calendars"), |name| format!("{} · {name}", self.t("Calendars")));
            rows.push(row(Icon::Calendar, label, None, "calendars", account["accountId"].as_str().map(str::to_string)));
        }
        if accounts.is_empty() {
            rows.push(row(Icon::Calendar, self.t("Calendars"), None, "calendars", None));
        }
        rows.push(row(Icon::Layers, self.t("Setup"), None, "setup", None));
        rows.push(row(Icon::Gear, self.t("Settings"), Some(Page::Settings), "settings", None));
        rows.push(row(Icon::Info, self.t("Info"), None, "info", None));
        let items: Vec<(Icon, &str)> = rows.iter().map(|row| (row.icon, row.label.as_str())).collect();
        let was = rows.iter().position(|row| row.page == Some(self.page)).unwrap_or(0);
        let mut now = was;
        if nav_list(ui, &mut now, &items) && now != was {
            match rows[now].page {
                Some(page) => self.page = page,
                None => self.open_simple(rows[now].simple, rows[now].account.as_deref()),
            }
            ui.ctx.request_relayout();
        }

        // His card has its place here (herbert.rs draws it when the Pro Version is unlocked); the accounts and the
        // three buttons stand at the panel's foot.
        let foot = 58.0 * accounts.len().max(1) as f32 + 56.0;
        let room = ui.available_height() - foot;
        if room > 60.0 {
            // (as high as in the simple window where there is room, and down at the accounts)
            let high = room.min(crate::herbert::CARD_HEIGHT + 16.0);
            ui.space(room - high);
            let card = ui.allocate(vec2(ui.available_width(), high));
            if app["proUnlocked"] == true {
                let now = ui.ctx.time;
                self.mind.tick(now, self.herbert.hour(), &self.texts);
                self.herbert.card(ui, card, &self.mind.classes());
                // (a click on him)
                if ui.interact(Id::new("herbert"), card, rust_glass::Sense::Click).clicked() {
                    self.mind.poke();
                }
                if let Some(said) = &self.mind.bubble {
                    crate::herbert::bubble(ui, card.shrink2(vec2(0.0, 8.0)), &said.typed(now), &said.text, self.dark());
                    // (it is typed, and it goes when its time is over)
                    ui.ctx.request_repaint_after(std::time::Duration::from_millis(33));
                }
            }
        }
        ui.separator();
        for account in &accounts {
            let (dot, _) = health_colour(account);
            ui.horizontal(|ui| {
                let spot = ui.allocate(vec2(14.0, 34.0));
                ui.painter().fill(Rect::from_center_size(spot.center(), vec2(9.0, 9.0)), Corner::Capsule, dot);
                ui.vertical(ui.available_width(), |ui| {
                    ui.spacing = 1.0;
                    ui.styled_text(account["username"].as_str().unwrap_or(""), TextStyle::new(13.0).weight(Weight::Semibold), white);
                    ui.styled_text(account["message"].as_str().unwrap_or(""), TextStyle::new(12.0), white.alpha(0.66));
                });
            });
        }
        if accounts.is_empty() {
            ui.styled_text(&self.t("No Account Yet"), TextStyle::new(13.0), white.alpha(0.7));
        }
        ui.space(4.0);
        let labels = [self.t("Refresh"), self.t("Add Account"), self.t("Quit Bridge")];
        if let Some(pressed) = ButtonGroup::new(&[(Icon::Download, labels[0].as_str()), (Icon::User, labels[1].as_str()), (Icon::Close, labels[2].as_str())]).show(ui) {
            match pressed {
                0 => self.ask("refreshNow", vec![], Asked::State),
                1 => {
                    self.change("addAccount", vec![]);
                    self.open_simple("setup", None);
                }
                _ => self.ask("quit", vec![], Asked::State),
            }
        }
    }

    // ─── Overview ──────────────────────────────────────────────────

    fn overview(&mut self, ui: &mut Ui) {
        ui.heading(&self.t("Overview"));
        ui.space(6.0);
        let accounts: Vec<Json> = self.state["accounts"].as_array().cloned().unwrap_or_default();
        if accounts.is_empty() {
            ui.card(|ui| {
                ui.strong(&self.t("No Account Yet"));
                ui.secondary(&self.t("Sign in on the Setup page."));
                if ui.button(&self.t("Open Setup")).clicked() {
                    self.open_simple("setup", None);
                }
            });
        }
        for account in &accounts {
            let (colour, label) = health_colour(account);
            let id = account["accountId"].as_str().unwrap_or("").to_string();
            ui.scope_id(Id::new(("account", &id)), |ui| {
                ui.card(|ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(ui.available_width() - 150.0, |ui| {
                            ui.caption(&self.t("Status").to_uppercase());
                            ui.strong(account["username"].as_str().unwrap_or(""));
                            ui.secondary(account["message"].as_str().unwrap_or(""));
                        });
                        ui.vertical(140.0, |ui| ui.horizontal_right(|ui| pill(ui, &self.t(label).to_uppercase(), colour.alpha(0.2), colour)));
                    });
                    ui.space(4.0);
                    row(ui, &self.t("Last Sync"), &self.ago(&account["lastSuccessfulSyncAt"]));
                    let detail = self.sync_detail(account);
                    if !detail.is_empty() {
                        row(ui, &self.t("Last Sync Detail"), &detail);
                    }
                    let waiting = account["pendingChanges"].as_f64().unwrap_or(0.0);
                    if waiting > 0.0 {
                        ui.separator();
                        ui.strong(&self.t("Changes Waiting for Proton"));
                        ui.label(&self.texts.counted("{count} change waits to be sent to Proton.", "{count} changes wait to be sent to Proton.", waiting));
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button(&self.t("Calendars")).clicked() {
                            self.open_simple("calendars", Some(&id));
                        }
                        if ui.button(&self.t("Setup")).clicked() {
                            self.open_simple("setup", Some(&id));
                        }
                    });
                });
            });
            ui.space(6.0);
        }
        ui.secondary(&self.t("Invitation emails, calendar errors and the other details of this page are in the simple window for now."));
        if ui.add(Button::new(&self.t("Open the Simple Window")).plain()).clicked() {
            self.open_simple("overview", None);
        }
    }

    /// "Never", "Just now", "3m ago", or the day.
    fn ago(&self, at: &Json) -> String {
        let Some(at) = at.as_f64().filter(|at| *at > 0.0) else { return self.t("Never") };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |since| since.as_millis() as f64);
        let seconds = ((now - at) / 1000.0).floor();
        let number = |value: f64| format!("{value:.0}");
        if seconds < 5.0 {
            self.t("Just now")
        } else if seconds < 60.0 {
            self.texts.with("{seconds}s ago", &[("seconds", &number(seconds))])
        } else if seconds < 3600.0 {
            self.texts.with("{minutes}m ago", &[("minutes", &number((seconds / 60.0).floor()))])
        } else if seconds < 86_400.0 {
            self.texts.with("{hours}h ago", &[("hours", &number((seconds / 3600.0).floor()))])
        } else {
            self.texts.with("{days}d ago", &[("days", &number((seconds / 86_400.0).floor()))])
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

        // Checks & Window
        ui.caption(&self.t("Sync Schedule").to_uppercase());
        section(ui, &self.t("Checks & Window"), |ui| {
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

        // General
        ui.caption(&self.t("System").to_uppercase());
        section(ui, &self.t("General"), |ui| {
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
            let languages: Vec<(String, String)> = std::iter::once(("system".to_string(), self.t("Same as macOS")))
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
            for (key, title) in [("notifications", "Show notifications"), ("notificationTitles", "Show event titles in notifications"), ("autoUpdate", "Check for updates automatically")] {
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
            }
        });
        ui.secondary(&self.t("Liquid Glass is drawn by the graphics card and is still being built: so far it has the side panel, Overview and Settings. Until it is complete, Automatic opens the simple window."));
        ui.space(10.0);
        ui.secondary(&self.t("Accounts, invitation emails, the Pro Version and the developer options are in the simple window for now."));
        if ui.add(Button::new(&self.t("Open the Simple Window")).plain()).clicked() {
            self.open_simple("settings", None);
        }
    }
}

/// The colour of an account's state, and its name (accounts.rs of the simple window: HEALTH_LABELS).
fn health_colour(account: &Json) -> (Color, &'static str) {
    match account["health"].as_str().unwrap_or("") {
        "healthy" => (Color::hex(0x10b981), "Healthy"),
        "syncing" => (Color::hex(0x4b9dff), "Syncing"),
        "connecting" => (Color::hex(0x4b9dff), "Connecting"),
        "error" => (Color::hex(0xdc3f63), "Error"),
        _ => (Color::hex(0x9aa0b0), "Disconnected"),
    }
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

/// The glass window is a program of its own, without an app around it: in the Dock it would stand with the
/// picture of a bare program. It is given the app's icon.
#[cfg(target_os = "macos")]
fn dock_icon() {
    use objc2::{AnyThread, MainThreadMarker};
    let Some(main) = MainThreadMarker::new() else { return };
    let data = objc2_foundation::NSData::with_bytes(include_bytes!("../../../resources/icons/app-icon.icns"));
    if let Some(icon) = objc2_app_kit::NSImage::initWithData(objc2_app_kit::NSImage::alloc(), &data) {
        #[allow(unsafe_code)]
        // SAFETY: on the main thread (the marker says so), with an image that lives through the call; the
        // application keeps its own reference.
        unsafe {
            objc2_app_kit::NSApplication::sharedApplication(main).setApplicationIconImage(Some(&icon));
        }
    }
}

impl App for Window {
    fn window_created(&mut self, window: &rust_glass::winit::window::Window) {
        self.system_dark = window.theme() == Some(rust_glass::winit::window::Theme::Dark);
        #[cfg(target_os = "macos")]
        dock_icon();
    }

    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        self.listen(ctx);
        let dark = self.dark();
        ctx.theme.dark = dark;
        ctx.theme.accent = Color::hex(if dark { VIOLET_ON_DARK } else { VIOLET });
        let screen = ctx.screen;
        // The page's ground, and under the side panel the app's deep purple, for the glass to bend.
        let (top, bottom) = if dark { (0x1d1a29, 0x15131d) } else { (0xfbfaff, 0xf1edff) };
        ctx.background().gradient(screen.expand(64.0), 0.0, Color::hex(top), Color::hex(bottom), vec2(0.0, 1.0));
        let side = rect(EDGE, EDGE, SIDE, screen.height() - 2.0 * EDGE);
        ctx.background().gradient(Rect { min: vec2(-64.0, -64.0), max: vec2(side.max.x + EDGE * 0.5, screen.max.y + 64.0) }, 0.0, Color::hex(0x3b2296), Color::hex(0x1f0f47), vec2(0.25, 1.0));
        let main = Rect { min: vec2(side.max.x + EDGE, 0.0), max: screen.max };
        let page = self.page;
        region(ctx, "page", main, |ui| {
            ScrollArea::new().insets(18.0, 24.0).content_width(720.0).show(ui, |ui| match page {
                Page::Overview => self.overview(ui),
                Page::Settings => self.settings(ui),
            });
        });
        // (the side panel is dark in a light window too, as in the simple one: purple glass with light writing)
        ctx.theme.dark = true;
        let glass = ctx.theme.regular.tinted(Color::hex(0x2b1670).alpha(if dark { 0.35 } else { 0.62 }));
        Panel::new("side", side).padding(14.0).material(glass).show(ctx, |ui| self.side(ui));
        ctx.theme.dark = dark;
    }
}
