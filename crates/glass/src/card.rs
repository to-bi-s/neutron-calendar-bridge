//! Herbert's card in glass, for the simple window's side panel (2.0.0).
//!
//! The window of glass is gone (Tobi, 2026-12-24: "Roll back everything to Simple view … Keep the glass Design of
//! Herbert. Herberts window is the only one that can optionally be displayed in glass design."). What is left of it
//! is this: a strip of the side panel, as wide as the panel and a little higher than his card, drawn by rust-glass
//! without a window of its own. The simple window's page says where the card stands and where the pointer is; the
//! pictures go back to it and are shown there, in the card's place (crates/ui/src/glass_card.rs). What is drawn is
//! the panel's own purple, his tile of glass on it, he and his surroundings, his speech bubble and what has left
//! the card over its corners; everything that is only the panel's purple is left clear, so that the page shows
//! through there.
//!
//! The words of the two programs are in crates/app/src/glass.rs.

use std::collections::HashMap;
use std::io::Write;

use rust_glass::headless::Headless;
use rust_glass::input::Event;
use rust_glass::prelude::*;
use serde_json::{Value as Json, json};

use crate::link::{Heard, Link};
use crate::texts::Texts;

/// How wide the side panel can be dragged, in points (styles.css: --sidebar-max), and how wide his card then is
/// (16 points of the panel on each side of it).
const WIDEST: f32 = 420.0;
const BESIDE: f32 = 16.0;
/// How much of the panel above his card belongs to the strip (his speech bubble rises there when the card is
/// low), and how much below it (the tile's shadow).
pub const HEAD: f32 = 96.0;
pub const FOOT: f32 = 24.0;
/// The side panel's purple, from its top to its foot (styles.css: --sidebar-top, --sidebar-bottom).
const PURPLE: (u32, u32) = (0x22114d, 0x2d1668);
/// Pictures follow each other no faster than this: thirty a second is enough for wind and breath.
const PACE: f64 = 1.0 / 30.0;
/// How far a picture's point may be from the panel's purple and still count as nothing but the purple.
const NEAR: u8 = 2;

/// Where his card stands, as the page says it.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// Which place this is, counted by the page: every picture says which place it was drawn for.
    pub number: u64,
    /// The strip, in points: as wide as the side panel, from HEAD above his card to FOOT below it.
    pub width: f32,
    pub height: f32,
    /// His card in the strip.
    pub tile: Rect,
    /// Where the strip begins in the side panel, from the panel's top, and how high the panel is: the purple
    /// runs from the panel's top to its foot.
    pub panel: (f32, f32),
    /// How many pixels a point is.
    pub pixels: f32,
    /// The window is dark (his speech bubble is, then).
    pub dark: bool,
}

impl Place {
    /// From the page's words: `{"number": 3, "width": 338, "tile": [16, 96, 306, 250], "panel": [314, 720], "pixels": 2, "dark": true}`.
    pub fn from(said: &Json) -> Option<Place> {
        let number = |value: &Json| value.as_f64().map(|value| value as f32);
        let tile: Vec<f32> = said["tile"].as_array()?.iter().filter_map(number).collect();
        let [x, y, wide, high] = tile[..] else { return None };
        let (width, pixels) = (number(&said["width"])?.clamp(1.0, WIDEST), number(&said["pixels"]).unwrap_or(1.0).clamp(0.5, 4.0));
        if wide < 1.0 || high < 1.0 {
            return None;
        }
        Some(Place {
            number: said["number"].as_u64().unwrap_or(0),
            width,
            height: (y + high + FOOT).min(HEAD + crate::herbert::CARD_HEIGHT + FOOT + 16.0),
            tile: Rect::from_min_size(vec2(x, y), vec2(wide, high)),
            panel: (number(&said["panel"][0]).unwrap_or(0.0), number(&said["panel"][1]).unwrap_or(720.0)),
            pixels,
            dark: said["dark"] == true,
        })
    }

    /// The strip's size in pixels.
    fn size(&self) -> (u32, u32) {
        ((self.width * self.pixels).round() as u32, (self.height * self.pixels).round() as u32)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Asked {
    State,
    Texts,
}

pub struct Card {
    pub link: Link,
    /// What the app last said there is (its answer to "getBridgeState").
    pub state: Json,
    pub texts: Texts,
    asked: HashMap<u64, Asked>,
    started: bool,
    pub herbert: crate::herbert::Herbert,
    /// What he makes of what happens: his mood, his reactions, what he says.
    pub mind: crate::mind::Mind,
    /// What comes and goes around him by itself.
    pub world: crate::world::World,
    /// The file in which he keeps what he has done today (the app says where).
    keep: Option<std::path::PathBuf>,
    /// A press on his card that has not been let go: what it lies on, when it began, whether it has become
    /// petting, and whether it is the second of a double click.
    press: Option<(crate::herbert::Under, f64, bool, bool)>,
    /// Where his card stands; none while the page shows none.
    pub place: Option<Place>,
    /// Only the panel's purple is drawn (to know it point by point: `ground`).
    blank: bool,
    /// Where his speech bubble stands in the strip, and whether the pointer is on something that answers a
    /// click: the page is told both.
    pub bubble: Option<Rect>,
    pub points: bool,
}

impl Card {
    pub fn new(link: Link) -> Card {
        Card { link, state: Json::Null, texts: Texts::default(), asked: HashMap::new(), started: false, herbert: crate::herbert::Herbert::default(), mind: crate::mind::Mind::default(), world: crate::world::World::default(), keep: None, press: None, place: None, blank: false, bubble: None, points: false }
    }

    /// What he does once a day and whom he has greeted is kept in this file between two runs.
    pub fn keeping(mut self, file: Option<std::path::PathBuf>) -> Card {
        let kept = file.as_ref().and_then(|file| std::fs::read_to_string(file).ok()).and_then(|text| serde_json::from_str::<Json>(&text).ok()).unwrap_or(Json::Null);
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

    fn remember(&self) {
        if let Some(file) = &self.keep {
            let (day, once) = self.mind.done_today();
            let mut kept = json!({ "herbert": { "day": day, "once": once, "greeted": self.world.greeted } });
            if !self.world.found.1.is_empty() {
                kept["herbert"]["eggs"] = json!({ "day": self.world.found.0, "found": self.world.found.1 });
            }
            let _ = std::fs::write(file, kept.to_string());
        }
    }

    fn ask(&mut self, name: &str, what: Asked) {
        let id = self.link.call(name, vec![]);
        self.asked.insert(id, what);
    }

    /// The first things asked of the app: what there is, and the texts.
    pub fn begin(&mut self) {
        if !std::mem::replace(&mut self.started, true) {
            self.ask("getBridgeState", Asked::State);
            self.ask("getTranslations", Asked::Texts);
        }
    }

    /// What the app said. False: it is time to end.
    pub fn hear(&mut self, heard: Heard) -> bool {
        match heard {
            Heard::Answer(id, answer) => match (self.asked.remove(&id), answer) {
                (Some(Asked::Texts), Ok(answer)) => self.texts = Texts::from(&answer),
                (Some(Asked::State), Ok(answer)) if answer["accounts"].is_array() => self.take_state(answer),
                _ => {}
            },
            Heard::Changed => self.ask("getBridgeState", Asked::State),
            Heard::Quit => return false,
            Heard::Said(_) => {}
        }
        true
    }

    /// The app's state has come: what has happened since the last one makes him react.
    pub fn take_state(&mut self, state: Json) {
        self.state = state;
        self.mind.feed(&self.state);
        let language = self.state["accounts"].get(0).unwrap_or(&self.state["signingIn"])["language"].as_str().unwrap_or("");
        if !language.is_empty() && language != self.texts.language {
            self.ask("getTranslations", Asked::Texts);
        }
    }

    /// He and everything on his card, as the glass window had it in its side panel: what the pointer and the
    /// keys mean to him, what comes by itself, his tile, his speech bubble.
    fn card(&mut self, ui: &mut Ui, place: &Place) {
        use crate::herbert::Under;
        // (herbert.rs takes its place with 8 points above and below the tile)
        let card = place.tile.shrink2(vec2(0.0, -8.0));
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
        // (the page leaves out what is typed into a password field: that is nobody's business, not even his)
        if !typed.is_empty() {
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
            Some(at) if pressed && !card.contains(at) && matches!(self.herbert.under(at), Some(Under::Thing(_))) => {
                if let Some(Under::Thing(thing)) = self.herbert.under(at) {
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
        // (his garden is built for the card of the widest panel, so that nothing is built while its edge is dragged)
        self.herbert.widest = WIDEST - 2.0 * BESIDE;
        self.world.tick(now, &self.herbert.moment(card), self.herbert.night(), &mut self.mind);
        let visitors: Vec<_> = self.world.visitors.iter().map(|visitor| (visitor.part.clone(), (now - visitor.born) as f32, visitor.behind)).collect();
        let glance = self.world.glance(now, self.mind.reacting()).or(self.mind.glance());
        self.herbert.card(ui, card, &self.mind.classes(), glance, self.mind.since_blink(), &visitors);
        // The pointer is a hand over what answers a click: his speech bubble, an egg (which wobbles when the
        // pointer comes), and everything he can tell about, on his card and beside it. (nature.css: `cursor`)
        let on_egg = self.world.point_at(pointer.filter(|at| card.contains(*at) && !on_bubble).and_then(|at| self.herbert.in_his_units(at)).map(|(x, y)| (f64::from(x), f64::from(y))), now);
        self.points = on_bubble || on_egg || pointer.is_some_and(|at| matches!(self.herbert.under(at), Some(Under::Thing(_))));
        // Touches, as in the simple window's own card. A press on his card is remembered with what it lies on: a
        // thing around him that he can tell about, or a part of him (his face, where it lies on nothing else).
        // Let go within half a second it is a touch; held longer on him it is petting, for as long as it is
        // held. A double click on him makes him dance. And the pointer resting on him is something he notices.
        let touched = ui.interact(Id::new("herbert"), card, Sense::Click);
        // (what happens on his speech bubble is the bubble's: no touch, and no pointer resting on him)
        let touched = if on_bubble { Response { hovered: false, held: false, pressed: false, released: false, clicked: false, double_clicked: false, ..touched } } else { touched };
        self.mind.hover(touched.hovered, now);
        // (an egg of the Easter days, wherever it hides: found with the press, and the press is over)
        let egg = touched.pressed && pointer.and_then(|at| self.herbert.in_his_units(at)).is_some_and(|(x, y)| self.world.find_egg((f64::from(x), f64::from(y)), now, &mut self.mind));
        if touched.pressed && !egg {
            let what = pointer.and_then(|at| self.herbert.under(at)).unwrap_or(Under::Part("face".into()));
            self.press = Some((what, now, false, touched.double_clicked));
        }
        if let Some((what, since, petting, second)) = &mut self.press {
            if touched.held && !*petting && now - *since >= 0.5 && matches!(what, Under::Part(_)) {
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
                    (false, Under::Thing(thing)) if thing == "hedgehog" && self.world.catch_hedgehog(now, &mut self.mind) => {}
                    (false, Under::Thing(thing)) => self.mind.tell(thing),
                    // (the second click of a double click on him: he dances)
                    (false, Under::Part(_)) if *second => self.mind.dance(),
                    (false, Under::Part(part)) => self.mind.touch(part),
                }
                self.press = None;
            }
        }
        // A double click anywhere in the window but on him calms him down: whatever reaction he is in the middle
        // of (wiggling for joy after a sync, say) is over, and he is his quiet self again. (Tobi, 2026-12-25: "I
        // want it so".)
        if ui.ctx.input.double_clicked && ui.ctx.input.pointer.is_some_and(|at| !card.contains(at)) && self.mind.calm() {
            ui.ctx.request_repaint();
        }
        // (the number on his bag: how many changes wait)
        self.herbert.badge(ui, self.mind.waiting());
        self.bubble = None;
        if let Some(said) = &self.mind.bubble {
            crate::herbert::bubble(ui, card.shrink2(vec2(0.0, 8.0)), &said.typed(now), &said.text, place.dark);
            self.bubble = bubble;
            // (it is typed, and it goes when its time is over)
            ui.ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
    }
}

impl App for Card {
    fn setup(&mut self, ctx: &mut Context) {
        // The writing of his speech bubble. On the Mac rust-glass takes the system's own typeface; everywhere else
        // it would take whatever of a list of its own happens to be installed: there he writes in Inter, which
        // comes with the app (resources/fonts, its licence beside it), as the window around him does.
        // NEUTRON_GLASS_FONT=inter tries that on a Mac.
        if cfg!(not(target_os = "macos")) || std::env::var("NEUTRON_GLASS_FONT").is_ok_and(|font| font == "inter") {
            for face in [&include_bytes!("../../../resources/fonts/Inter-Regular.ttf")[..], include_bytes!("../../../resources/fonts/Inter-Medium.ttf"), include_bytes!("../../../resources/fonts/Inter-SemiBold.ttf"), include_bytes!("../../../resources/fonts/Inter-Bold.ttf")] {
                ctx.text.add_font(face.to_vec());
            }
            ctx.text.sans = "Inter".into();
        }
    }

    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        // (the side panel is dark in a light window too: light writing on purple)
        ctx.theme.dark = true;
        ctx.theme.accent = Color::hex(0x8f76ff);
        let Some(place) = self.place.clone() else { return };
        // The side panel's purple, as the page has it behind the strip: from the panel's top to its foot.
        let screen = ctx.screen;
        let ground = Rect { min: vec2(-64.0, -place.panel.0), max: vec2(screen.max.x + 64.0, place.panel.1 - place.panel.0) };
        ctx.background().fill(screen.expand(64.0), 0.0, Color::hex(PURPLE.1));
        ctx.background().gradient(ground, 0.0, Color::hex(PURPLE.0), Color::hex(PURPLE.1), vec2(0.0, 1.0));
        if self.blank {
            return;
        }
        let strip = Rect::from_min_size(vec2(0.0, 0.0), vec2(place.width, place.height));
        region(ctx, "card", strip, |ui| self.card(ui, &place));
    }
}

/// The pictures as they go to the app: of each only the part that is another than in the one before.
#[derive(Default)]
struct Sent {
    size: (u32, u32),
    number: u64,
    pixels: Vec<u8>,
}

impl Sent {
    /// The smallest box that holds every pixel that is another than before: x, y, width, height. None: nothing
    /// has changed.
    fn changed(&self, size: (u32, u32), number: u64, pixels: &[u8]) -> Option<(u32, u32, u32, u32)> {
        if self.size != size || self.number != number || self.pixels.len() != pixels.len() {
            return Some((0, 0, size.0, size.1));
        }
        let row = size.0 as usize * 4;
        let (mut left, mut right, mut top, mut bottom) = (usize::MAX, 0usize, usize::MAX, 0usize);
        for (y, (new, old)) in pixels.chunks_exact(row).zip(self.pixels.chunks_exact(row)).enumerate() {
            if new == old {
                continue;
            }
            let first = new.iter().zip(old).position(|(a, b)| a != b).unwrap_or(0) / 4;
            let last = (row - 1 - new.iter().rev().zip(old.iter().rev()).position(|(a, b)| a != b).unwrap_or(0)) / 4;
            (left, right, top, bottom) = (left.min(first), right.max(last), top.min(y), y);
        }
        (top != usize::MAX).then(|| (left as u32, top as u32, (right - left + 1) as u32, (bottom - top + 1) as u32))
    }
}

/// The strip's part of what the renderer drew (its picture is as large as the widest panel's strip), with every
/// point that is nothing but the panel's purple made clear. `ground`: the purple of each row.
fn cut(whole: &[u8], whole_wide: u32, size: (u32, u32), ground: &[[u8; 3]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(size.0 as usize * size.1 as usize * 4);
    for y in 0..size.1 as usize {
        let from = y * whole_wide as usize * 4;
        let purple = ground.get(y).copied().unwrap_or([0, 0, 0]);
        for pixel in whole[from..from + size.0 as usize * 4].as_chunks::<4>().0 {
            let plain = pixel[..3].iter().zip(purple).all(|(drawn, purple)| drawn.abs_diff(purple) <= NEAR);
            out.extend_from_slice(&if plain { [0, 0, 0, 0] } else { [pixel[0], pixel[1], pixel[2], 255] });
        }
    }
    out
}

/// The renderer, for strips of this many pixels to the point: its picture is as large as the widest panel's strip,
/// so that it is made once and not for every width the panel is dragged to.
fn renderer(app: &mut Card, pixels: f32) -> Result<Headless, String> {
    let (wide, high) = ((WIDEST * pixels).ceil() as u32, ((HEAD + crate::herbert::CARD_HEIGHT + FOOT + 16.0) * pixels).ceil() as u32);
    let mut host = Headless::new(wide, high, pixels)?;
    app.setup(&mut host.ctx);
    Ok(host)
}

/// One picture of the strip as it stands: the renderer's picture cut to the strip, clear where there is only purple.
fn picture(host: &mut Headless, app: &mut Card, place: &Place, ground: &mut (Option<Place>, Vec<[u8; 3]>)) -> Vec<u8> {
    let whole_wide = (WIDEST * place.pixels).ceil() as u32;
    // The panel's purple row by row, drawn once for each place the strip has in the panel.
    let same = ground.0.as_ref().is_some_and(|before| before.panel == place.panel && before.pixels == place.pixels && before.height == place.height);
    if !same {
        app.blank = true;
        host.step(app, 0.0, &[]);
        app.blank = false;
        let blank = host.pixels();
        ground.1 = blank.chunks_exact(whole_wide as usize * 4).map(|row| [row[0], row[1], row[2]]).collect();
        ground.0 = Some(place.clone());
        host.step(app, 0.0, &[]);
    }
    cut(&host.pixels(), whole_wide, place.size(), &ground.1)
}

/// The words of the page that are something happening in the window: the pointer, a press, a letter.
fn happened(said: &Json, events: &mut Vec<Event>) {
    let at = |value: &Json| Some(vec2(value.get(0)?.as_f64()? as f32, value.get(1)?.as_f64()? as f32));
    if let Some(at) = at(&said["pointer"]) {
        // (of the pointer's way between two pictures only its end counts)
        if matches!(events.last(), Some(Event::PointerMoved(_))) {
            events.pop();
        }
        events.push(Event::PointerMoved(at));
    } else if let Some(at) = at(&said["down"]) {
        events.extend([Event::PointerMoved(at), Event::PointerDown]);
    } else if said["up"] == true {
        events.push(Event::PointerUp);
    } else if said["left"] == true {
        events.push(Event::PointerLeft);
    } else if let Some(typed) = said["typed"].as_str() {
        events.push(Event::Text(typed.to_string()));
    }
}

/// What happened since the last picture, in the steps it is given to the renderer: a press and its letting go
/// each begin a step of their own, so that a quick click is still a press and then a letting go.
fn steps(events: Vec<Event>) -> Vec<Vec<Event>> {
    let mut steps: Vec<Vec<Event>> = vec![Vec::new()];
    for event in events {
        if matches!(event, Event::PointerDown | Event::PointerUp) && steps.last().is_some_and(|step| step.iter().any(|before| matches!(before, Event::PointerDown | Event::PointerUp))) {
            steps.push(Vec::new());
        }
        if let Some(step) = steps.last_mut() {
            step.push(event);
        }
    }
    steps
}

/// The program's run beside the app: it hears where his card stands and what happens in the window, and says the
/// pictures. Ends when the app says so or is gone.
pub fn run(keep: Option<std::path::PathBuf>) -> Result<(), String> {
    use std::time::{Duration, Instant};
    let mut app = Card::new(Link::start()).keeping(keep);
    app.begin();
    // (the renderer, and how many pixels to the point it draws)
    let mut host: Option<(Headless, f32)> = None;
    let mut ground: (Option<Place>, Vec<[u8; 3]>) = (None, Vec::new());
    let mut events: Vec<Event> = Vec::new();
    let mut sent = Sent::default();
    let (started, mut last) = (Instant::now(), 0.0f64);
    // (what the page was last told beside the pictures)
    let (mut ready, mut moved, mut told): (bool, bool, (Option<Rect>, bool)) = (false, false, (None, false));
    // (NEUTRON_GLASS_FRAMES=1: it says on standard error, once a second, how many pictures it drew and sent in that
    // second and how long drawing, reading and sending them took)
    let counting = std::env::var_os("NEUTRON_GLASS_FRAMES").is_some();
    let mut counted = (0u64, 0u32, 0u32, 0usize, [0.0f64; 3]);
    loop {
        // Until when to wait for the app's next word: until the next picture is due, if one is; a quarter of a
        // second at most (what is built in the background, his garden for a new hour, is seen by then).
        let now = started.elapsed().as_secs_f64();
        let soon = (last + PACE - now).max(0.0);
        let wait = match &host {
            Some((host, _)) if app.place.is_some() => {
                if moved || !events.is_empty() || host.ctx.wants_repaint() {
                    soon
                } else {
                    host.ctx.repaint_deadline().map_or(0.25, |at| (at - host.ctx.time - (now - last)).clamp(soon, 0.25))
                }
            }
            _ if moved => soon,
            _ => 0.5,
        };
        let mut heard: Vec<Heard> = app.link.wait(Duration::from_secs_f64(wait)).into_iter().collect();
        heard.extend(app.link.heard());
        for one in heard {
            match one {
                Heard::Said(said) if said.get("place").is_some() => {
                    app.place = Place::from(&said["place"]);
                    moved = true;
                }
                Heard::Said(said) => happened(&said, &mut events),
                other => {
                    if !app.hear(other) {
                        return Ok(());
                    }
                }
            }
        }
        let now = started.elapsed().as_secs_f64();
        if now - last < PACE {
            continue;
        }
        let Some(place) = app.place.clone() else {
            // (no card is shown: nothing is drawn, and what happened meanwhile is not his to see)
            events.clear();
            moved = false;
            last = now;
            continue;
        };
        // (a renderer for another number of pixels to the point: the window went to another screen)
        if host.as_ref().is_none_or(|(_, pixels)| *pixels != place.pixels) {
            host = Some((renderer(&mut app, place.pixels)?, place.pixels));
            ground = (None, Vec::new());
            sent = Sent::default();
        }
        let Some((host, _)) = host.as_mut() else { continue };
        let mut drawn = moved;
        let began = Instant::now();
        for (index, step) in steps(std::mem::take(&mut events)).into_iter().enumerate() {
            host.step(&mut app, if index == 0 { now - last } else { 0.004 }, &step);
            drawn |= host.info.gpu.redrawn_px > 0;
        }
        last = now;
        counted.1 += 1;
        counted.4[0] += began.elapsed().as_secs_f64();
        if drawn {
            let began = Instant::now();
            let pixels = picture(host, &mut app, &place, &mut ground);
            counted.4[1] += began.elapsed().as_secs_f64();
            let began = Instant::now();
            let size = place.size();
            if let Some((x, y, wide, high)) = sent.changed(size, place.number, &pixels) {
                let row = size.0 as usize * 4;
                let part: Vec<u8> = (y..y + high).flat_map(|line| pixels[line as usize * row + x as usize * 4..line as usize * row + (x + wide) as usize * 4].iter().copied()).collect();
                let mut out = std::io::stdout().lock();
                let head = json!({ "frame": { "place": place.number, "width": size.0, "height": size.1, "x": x, "y": y, "w": wide, "h": high, "bytes": part.len() } });
                if writeln!(out, "{head}").and_then(|()| out.write_all(&part)).and_then(|()| out.flush()).is_err() {
                    return Ok(());
                }
                sent = Sent { size, number: place.number, pixels };
                counted.2 += 1;
                counted.3 += part.len();
            }
            counted.4[2] += began.elapsed().as_secs_f64();
            if !std::mem::replace(&mut ready, true) {
                app.link.tell(&json!({ "ready": true }));
            }
            moved = false;
        }
        if counting && now as u64 != counted.0 {
            eprintln!("second {}: {} pictures drawn, {} sent ({} kB); drawing {:.0} ms, reading {:.0} ms, sending {:.0} ms", counted.0, counted.1, counted.2, counted.3 / 1000, counted.4[0] * 1000.0, counted.4[1] * 1000.0, counted.4[2] * 1000.0);
            counted = (now as u64, 0, 0, 0, [0.0; 3]);
        }
        // (where his speech bubble stands, for the page to keep clicks on it from what lies under it; and whether
        // the pointer is on something that answers a click)
        if told != (app.bubble, app.points) {
            told = (app.bubble, app.points);
            app.link.tell(&json!({ "over": { "place": place.number, "bubble": app.bubble.map(|bubble| [bubble.min.x, bubble.min.y, bubble.width(), bubble.height()]), "points": app.points } }));
        }
    }
}

/// A picture of the strip: its pixels, its size, and what drew it.
pub type Still = (Vec<u8>, (u32, u32), String);

/// A picture of the strip for a state, without the app: for looking at it and for its tests (main.rs, `--picture`).
/// `at`: the pointer; `seconds`: how long he has been there before the picture; `rehearse`: one of the two errands
/// that begins then ("squirrel", "hedgehog").
#[allow(clippy::too_many_arguments)]
pub fn still(state: Json, texts: Texts, place: Place, pinned: Option<((i32, u32, u32), u32)>, react: Option<&str>, rehearse: Option<&str>, seconds: f64, at: Option<Vec2>) -> Result<Still, String> {
    let mut app = Card::new(Link::alone());
    app.texts = texts;
    app.take_state(state);
    app.herbert.pinned = pinned;
    app.place = Some(place.clone());
    if let Some(name) = react {
        app.mind.play(name);
    }
    let mut host = renderer(&mut app, place.pixels)?;
    host.step(&mut app, 0.05, &at.map(Event::PointerMoved).into_iter().collect::<Vec<_>>());
    if let Some(what) = rehearse {
        app.world.rehearse(what, host.ctx.time);
    }
    for _ in 0..(seconds * 20.0) as usize {
        host.step(&mut app, 0.05, &[]);
    }
    let pixels = picture(&mut host, &mut app, &place, &mut (None, Vec::new()));
    Ok((pixels, place.size(), host.describe()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// His card at its full height in a side panel 338 wide and 720 high: the strip begins 96 above it.
    fn place() -> Place {
        Place::from(&json!({ "number": 1, "width": 338, "tile": [16, HEAD, 306, 250], "panel": [300, 720], "pixels": 1, "dark": true })).expect("a place")
    }

    fn card() -> Card {
        let mut card = Card::new(Link::alone());
        card.state = json!({ "accounts": [{ "accountId": "a", "username": "tobi@proton.test", "message": "Bridge connected", "appVersion": "2.0.0", "proUnlocked": true }] });
        card.texts = Texts::from(&json!({ "language": "en", "catalog": {} }));
        card.herbert.pinned = Some(((2027, 8, 8), 11));
        card.place = Some(place());
        card
    }

    #[test]
    fn the_page_s_words_say_where_his_card_stands() {
        let place = place();
        assert_eq!((place.width, place.height, place.tile), (338.0, HEAD + 250.0 + FOOT, Rect::from_min_size(vec2(16.0, HEAD), vec2(306.0, 250.0))));
        assert_eq!(place.size(), (338, 370));
        // (no card: no place)
        assert_eq!(Place::from(&json!(null)), None);
        assert_eq!(Place::from(&json!({ "width": 338, "tile": [16, 96, 306, 0] })), None);
    }

    #[test]
    fn his_eyes_follow_the_pointer_and_then_look_ahead_again() {
        let mut app = card();
        // (without his lines he says nothing: while he speaks he looks straight ahead)
        app.texts = Texts::default();
        let Ok(mut host) = renderer(&mut app, 1.0) else { return };
        host.step(&mut app, 0.1, &[]);
        assert_eq!(app.herbert.looking(), (0.0, 0.0), "nothing to look at: straight ahead");
        // The pointer far to the right of him and above, out on the page: his eyes go there, in a moment and not
        // at once.
        host.step(&mut app, 0.02, &[Event::PointerMoved(vec2(1000.0, -200.0))]);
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
    }

    #[test]
    fn a_double_click_beside_him_calms_him_down() {
        let mut app = card();
        let Ok(mut host) = renderer(&mut app, 1.0) else { return };
        app.mind.without_small_life();
        host.step(&mut app, 0.1, &[]);
        let mut click = |app: &mut Card, at: Vec2, times: usize| {
            host.step(app, 0.02, &[Event::PointerMoved(at)]);
            for _ in 0..times {
                host.step(app, 0.02, &[Event::PointerDown]);
                host.step(app, 0.02, &[Event::PointerUp]);
            }
            for _ in 0..4 {
                host.step(app, 0.033, &[]);
            }
        };
        // (out on the page, right of the side panel; and on him)
        let (page, him) = (vec2(800.0, 100.0), vec2(170.0, HEAD + 150.0));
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
    }

    /// What lies where on his card answers a click, and what has left the card over its corner does too.
    #[test]
    fn a_click_finds_what_lies_there() {
        use crate::herbert::Under;
        let mut app = card();
        let Ok(mut host) = renderer(&mut app, 1.0) else { return };
        app.mind.without_small_life();
        for _ in 0..12 {
            host.step(&mut app, 0.5, &[]);
        }
        let mut places: HashMap<Under, Vec<Vec2>> = HashMap::new();
        for y in (0..370).step_by(3) {
            for x in (0..338).step_by(3) {
                let at = vec2(x as f32, y as f32);
                if let Some(under) = app.herbert.under(at) {
                    places.entry(under).or_default().push(at);
                }
            }
        }
        // (for each, the place of it that is nearest to the middle of all its places: well inside it)
        let found: HashMap<Under, Vec2> = places
            .into_iter()
            .map(|(under, at)| {
                let middle = at.iter().fold(vec2(0.0, 0.0), |sum, one| sum + *one) / at.len() as f32;
                let nearest = at.iter().copied().min_by(|a, b| (*a - middle).length().total_cmp(&(*b - middle).length())).unwrap_or(middle);
                (under, nearest)
            })
            .collect();
        for part in ["nose", "ear", "horn", "bag", "tail", "belly", "face"] {
            assert!(found.contains_key(&Under::Part(part.into())), "{part} is not found on him");
        }
        assert!(found.contains_key(&Under::Thing("sun".into())));
        fn click(host: &mut Headless, app: &mut Card, at: Vec2, held: f64) -> String {
            host.step(app, 0.02, &[Event::PointerMoved(at)]);
            host.step(app, 0.02, &[Event::PointerDown]);
            for _ in 0..(held / 0.05) as usize {
                host.step(app, 0.05, &[]);
            }
            let during = app.mind.classes();
            host.step(app, 0.02, &[Event::PointerUp]);
            for _ in 0..3 {
                host.step(app, 0.033, &[]);
            }
            during
        }
        fn rest(host: &mut Headless, app: &mut Card) {
            // (away from him, until what he was doing is over)
            host.step(app, 0.02, &[Event::PointerMoved(vec2(700.0, 40.0))]);
            for _ in 0..24 {
                host.step(app, 0.5, &[]);
            }
        }
        rest(&mut host, &mut app);
        // A click on his nose: a boop. On the sun: he tells the time, and the page is told where his words stand.
        click(&mut host, &mut app, found[&Under::Part("nose".into())], 0.0);
        assert!(app.mind.classes().contains("react-boop"), "{}", app.mind.classes());
        rest(&mut host, &mut app);
        click(&mut host, &mut app, found[&Under::Thing("sun".into())], 0.0);
        assert!(app.mind.classes().contains("react-tell") && app.mind.bubble.as_ref().is_some_and(|bubble| bubble.text.contains(':')), "{}", app.mind.classes());
        assert!(app.bubble.is_some_and(|bubble| bubble.max.y < HEAD + 120.0 && bubble.center().x > 150.0 && bubble.center().x < 190.0), "{:?}", app.bubble);
        rest(&mut host, &mut app);
        // A long press on his belly: petting while it lasts, over when it ends.
        let during = click(&mut host, &mut app, found[&Under::Part("belly".into())], 0.8);
        assert!(during.contains("react-pet"), "{during}");
        assert!(!app.mind.classes().contains("is-reacting"), "{}", app.mind.classes());
        rest(&mut host, &mut app);
        // A shoot of the vine beside the card's corner: he tells about the vine, and the pointer is a hand there.
        let right = 16.0 + 306.0;
        let beside = (0..370).step_by(2).flat_map(|y| (0..15).map(move |x| vec2(right + 0.5 + x as f32, y as f32))).find(|at| app.herbert.under(*at) == Some(Under::Thing("vine".into())));
        let at = beside.expect("a shoot of the vine beside his card");
        host.step(&mut app, 0.05, &[Event::PointerMoved(at)]);
        assert!(app.points);
        host.step(&mut app, 0.05, &[Event::PointerDown]);
        host.step(&mut app, 0.05, &[Event::PointerUp]);
        host.step(&mut app, 0.1, &[]);
        assert!(app.mind.classes().contains("react-tell") && app.mind.bubble.is_some(), "{}", app.mind.classes());
    }

    /// The picture that goes to the page is clear where there is nothing but the panel's purple, and his tile is
    /// all there; and of a second picture only what is another goes.
    #[test]
    fn the_picture_is_clear_around_his_tile() {
        let mut app = card();
        let Ok(mut host) = renderer(&mut app, 1.0) else { return };
        app.mind.without_small_life();
        for _ in 0..8 {
            host.step(&mut app, 0.25, &[]);
        }
        let place = place();
        let mut ground = (None, Vec::new());
        let pixels = picture(&mut host, &mut app, &place, &mut ground);
        let (wide, high) = place.size();
        assert_eq!(pixels.len(), (wide * high * 4) as usize);
        let alpha = |x: u32, y: u32| pixels[((y * wide + x) * 4 + 3) as usize];
        // (above the card, left of it in the panel's margin high up, and below its shadow: clear)
        assert_eq!((alpha(170, 10), alpha(3, 120), alpha(170, high - 2)), (0, 0, 0));
        // (the tile from edge to edge, a little inside its rounded corners)
        let inside = (HEAD as u32 + 20..HEAD as u32 + 230).step_by(7).flat_map(|y| (22..316).step_by(7).map(move |x| (x, y))).filter(|(x, y)| alpha(*x, *y) == 255).count();
        let all = (HEAD as u32 + 20..HEAD as u32 + 230).step_by(7).count() * (22..316).step_by(7).count();
        assert!(inside * 100 >= all * 97, "{inside} of {all} points of his tile are drawn");
        // The same picture again: nothing to send. Another place for it: all of it.
        let sent = Sent { size: place.size(), number: 1, pixels: pixels.clone() };
        assert_eq!(sent.changed(place.size(), 1, &pixels), None);
        assert_eq!(sent.changed(place.size(), 2, &pixels), Some((0, 0, wide, high)));
        // One point of it another: that point alone.
        let mut other = pixels.clone();
        other[((200 * wide + 100) * 4) as usize] ^= 0x40;
        assert_eq!(sent.changed(place.size(), 1, &other), Some((100, 200, 1, 1)));
    }

    #[test]
    fn a_quick_click_is_a_press_and_then_a_letting_go() {
        let mut events = Vec::new();
        for said in [json!({ "pointer": [1, 2] }), json!({ "pointer": [3, 4] }), json!({ "down": [5, 6] }), json!({ "up": true }), json!({ "typed": "h" }), json!({ "left": true })] {
            happened(&said, &mut events);
        }
        let steps = steps(events);
        assert_eq!(steps.len(), 2);
        assert!(matches!(steps[0][..], [Event::PointerMoved(at), Event::PointerMoved(pressed), Event::PointerDown] if at == vec2(3.0, 4.0) && pressed == vec2(5.0, 6.0)));
        assert!(matches!(steps[1][..], [Event::PointerUp, Event::Text(_), Event::PointerLeft]));
    }
}
