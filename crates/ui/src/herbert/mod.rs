//! Herbert the unicorn, the courier in the side panel.
//!
//! `Herbert::create(home, options)` draws him into `home` and gives back the handle the window calls:
//!
//! - `set_state(state, { quiet, text })`: idle, curious, talking, asleep, worried, content
//! - `say(text, { duration, now })`: speech bubble; stays up to `bubble_hold`; queues behind what he is saying
//! - `think(text, …)`: thought bubble
//! - `react(name, { text, duration, vars })`: a short reaction (reactions.rs)
//! - `look_at(x, y, hold_ms)`: page coordinates
//! - `greet(hour)`, `encourage(in_sleep)`, `hush()`, `touch(part)`, `live_a_little()`
//! - `set_pending(n)`, `set_busy(bool)`, `set_enabled(bool)`, `set_fit(scale)`
//! - `set_chattiness(0 | 1 | 2)`, `set_quiet_hours([from, to])`, `set_user_name(name)`, `set_season(name)`
//! - `on("state" | "say" | "react" | "milestone" | "enabled", listener)`, `off`, `stats()`, `destroy()`
//!
//! Everything that moves is CSS (herbert.css); this code flips classes, sets a few custom properties for the gaze,
//! and runs the timers (blink, idle glances, his small life, the greeting, the occasional encouragement). Texts:
//! texts.rs; the app's state becomes calls on this handle through bridge.rs.
//!
//! Upstream: src/renderer/herbert/herbert.js (createHerbert).
//!
//! Licence: his files are offered under MIT as well as under the app's GPL-3.0-only (README.md and LICENSE-MIT in
//! this folder). The folder uses nothing else of the app: web.rs has the few things he needs of the page.

pub mod almanac;
pub mod bridge;
pub mod frame;
mod js;
mod nature;
pub mod nature_art;
pub mod reactions;
pub mod sky;
pub mod texts;
mod web;

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    rc::Rc,
};

use serde_json::Value as Json;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{Element, EventTarget, HtmlElement, Node, SvgElement, VisibilityState};

pub use self::bridge::{Bridge, Facts};
pub use self::reactions::{FACES, LIFE, REACTIONS, Reaction, SEASONS, STATES, State};
use self::js::{clamp, replace_all, to_fixed2, to_int32};
use web::{after, clear_timeout, document, is_truthy, js_get, now, store, stored, window};

/// How he is set up. `Default` is what herbert.js took when an option was left out.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// The person's name, for "{name}" in his lines ("" when the app does not know it).
    pub user_name: String,
    /// 0 silent, 1 normal, 2 chatty.
    pub chattiness: i32,
    /// E.g. `[22.0, 7.0]`: no spontaneous lines between 22:00 and 07:00.
    pub quiet_hours: Option<[f64; 2]>,
    /// Milliseconds between two encouragements.
    pub encourage_every: f64,
    /// Milliseconds a line stays after he has said it (0: it goes at once); a click elsewhere takes it away.
    pub bubble_hold: f64,
    /// How often his small life may do something.
    pub life_every: f64,
    /// With nobody at the computer for this long, his eyes get heavy.
    pub drowsy_after: f64,
    /// With nobody at the computer for this long, he welcomes the person back.
    pub away_after: f64,
    /// The person's birthday, "MM-DD".
    pub user_birthday: Option<String>,
    /// "auto", or one of: none, christmas, newyear, halloween, valentine, birthday, winter, summer.
    pub season: String,
    /// His lines appear letter by letter.
    pub typewriter: bool,
    /// He greets the person a moment after he appears.
    pub greet: bool,
    /// That moment, in milliseconds.
    pub greet_delay: f64,
    /// 2.0.0: what grows, flies, falls and is put out around him (nature.rs). Off, he is as he was in 1.0.x.
    pub nature: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            user_name: String::new(),
            chattiness: 1,
            quiet_hours: None,
            encourage_every: 20.0 * 60.0 * 1000.0,
            bubble_hold: 0.0,
            life_every: 4.0 * 60.0 * 1000.0,
            drowsy_after: 10.0 * 60.0 * 1000.0,
            away_after: 15.0 * 60.0 * 1000.0,
            user_birthday: None,
            season: "auto".into(),
            typewriter: true,
            greet: true,
            greet_delay: 900.0,
            nature: true,
        }
    }
}

/// What he goes by while he lives (the options, and what the setters changed since).
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub user_name: String,
    pub chattiness: i32,
    pub quiet_hours: Option<[f64; 2]>,
    pub encourage_every: f64,
    pub bubble_hold: f64,
    pub life_every: f64,
    pub drowsy_after: f64,
    pub away_after: f64,
    pub user_birthday: Option<String>,
    pub season: String,
    pub typewriter: bool,
    /// Herbert's own, "MM-DD".
    pub birthday: &'static str,
}

/// What he has done since he appeared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub deliveries: u32,
    pub pokes: u32,
    pub coffees: u32,
    pub encouragements: u32,
    pub reactions: u32,
}

/// What he tells whoever listens (`Herbert::on`).
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    State { state: State, previous: State },
    Say { text: String, duration: f64, thought: bool },
    React { reaction: &'static str, text: String, duration: f64 },
    Milestone { deliveries: u32 },
    Enabled { enabled: bool },
}

impl Event {
    /// The name to listen for.
    pub fn name(&self) -> &'static str {
        match self {
            Event::State { .. } => "state",
            Event::Say { .. } => "say",
            Event::React { .. } => "react",
            Event::Milestone { .. } => "milestone",
            Event::Enabled { .. } => "enabled",
        }
    }
}

/// What `on` gives back, for `off`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListenerId(u32);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StateOptions {
    /// He changes his mood without saying anything.
    pub quiet: bool,
    /// What he says instead of the state's own line.
    pub text: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SayOptions {
    /// How long he takes to say it, in milliseconds (by its length when left out).
    pub duration: Option<f64>,
    /// Instead of what he is saying, not after it.
    pub now: bool,
    /// A thought bubble.
    pub thought: bool,
    /// Also while he sleeps.
    pub in_sleep: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReactOptions {
    /// What he says instead of one of the reaction's own lines ("" for nothing).
    pub text: Option<String>,
    pub duration: Option<f64>,
    /// What goes into the line's placeholders ("n" for "{n}").
    pub vars: Vec<(String, String)>,
}

/// A cheap handle on him: clones are the same Herbert.
#[derive(Clone)]
pub struct Herbert {
    inner: Rc<Inner>,
}

/// A point he was told to look at (page coordinates).
#[derive(Clone, Copy)]
struct Gaze {
    x: f64,
    y: f64,
    until: f64,
}

/// Where the pointer last was.
#[derive(Clone, Copy)]
struct Pointer {
    x: f64,
    y: f64,
    at: f64,
}

/// A line waiting behind the one on screen.
struct Queued {
    text: String,
    duration: f64,
    thought: bool,
}

/// His timers that are set once and stopped by name.
#[derive(Clone, Copy)]
enum Slot {
    Bubble,
    Blink,
    Wander,
    Gaze,
    Encourage,
    Reaction,
    Life,
    Hold,
    Typing,
    Shy,
}

const SLOTS: usize = 10;

/// A timer that comes again and again, until it is stopped or let go.
struct Interval {
    id: i32,
    _run: Closure<dyn FnMut()>,
}

impl Interval {
    fn every(ms: i32, run: impl FnMut() + 'static) -> Interval {
        let run = Closure::<dyn FnMut()>::new(run);
        let id = window().set_interval_with_callback_and_timeout_and_arguments_0(run.as_ref().unchecked_ref(), ms).unwrap_or(0);
        Interval { id, _run: run }
    }
    fn stop(&self) {
        window().clear_interval_with_handle(self.id);
    }
}

impl Drop for Interval {
    fn drop(&mut self) {
        self.stop();
    }
}

/// One of his listeners on the page, kept so that it can be taken off again.
struct Listening {
    target: EventTarget,
    kind: &'static str,
    capture: bool,
    listener: Closure<dyn FnMut(web_sys::Event)>,
}

type Listener = Rc<dyn Fn(&Event)>;

struct Inner {
    root: HtmlElement,
    svg: Element,
    bubble: HtmlElement,
    bubble_text: HtmlElement,
    head: SvgElement,
    pupils: Vec<SvgElement>,
    lids: Vec<Element>,
    badge: Element,

    settings: RefCell<Settings>,
    state: Cell<State>,
    listeners: RefCell<Vec<(ListenerId, String, Listener)>>,
    next_listener: Cell<u32>,
    gaze: Cell<Option<Gaze>>,
    pointer: Cell<Option<Pointer>>,
    last_activity: Cell<f64>,
    /// The reaction playing right now, if any.
    reaction: Cell<Option<&'static Reaction>>,
    /// Per text key: the lines not yet said this round.
    bags: RefCell<HashMap<String, Vec<&'static str>>>,
    last_line: RefCell<HashMap<String, &'static str>>,
    /// Below zero after trouble; relief when it is fine again.
    mood: Cell<i32>,
    pending: Cell<i32>,
    enabled: Cell<bool>,
    /// Lines waiting behind the one on screen.
    queue: RefCell<VecDeque<Queued>>,
    bubble_held: Cell<bool>,
    /// When the line on screen appeared.
    bubble_shown_at: Cell<f64>,
    /// He has finished saying it; the bubble only lingers now.
    bubble_read: Cell<bool>,
    /// Lunch / evening / weekend / weekday / birthdays, per day.
    once_today: RefCell<serde_json::Map<String, Json>>,
    stats: Cell<Stats>,
    destroyed: Cell<bool>,

    timers: [Cell<Option<i32>>; SLOTS],
    /// The short one-off classes, each with the timer that takes it off again.
    pulses: RefCell<HashMap<&'static str, i32>>,
    /// Timers nobody stops by name (the end of a blink, the second blink, the milestone, the greeting).
    loose: RefCell<Vec<i32>>,
    minute: RefCell<Option<Interval>>,
    type_chars: RefCell<Option<Interval>>,
    listening: RefCell<Vec<Listening>>,

    /// The look at the pointer that is due before the next picture, if one is.
    frame: Cell<Option<i32>>,
    /// Recent pointer positions over him (x, when), for dizziness.
    moves: RefCell<Vec<(f64, f64)>>,
    typed: RefCell<String>,
    typing_burst: Cell<u32>,
    last_typing_cheer: Cell<f64>,
    last_dizzy: Cell<f64>,
    /// 2.0.0: his surroundings, when he has them.
    nature: RefCell<Option<Rc<nature::Nature>>>,
}

/// Once, after this many milliseconds; the number stops it (`clear_timeout`). The page gets the delay as herbert.js
/// gave it, decimals and all (a browser cuts it to whole milliseconds itself; the comparison's clock does not).
fn timeout(ms: f64, run: impl FnOnce() + 'static) -> i32 {
    let run = Closure::once_into_js(run);
    let window = window();
    let timer = js_get(&window, "setTimeout").dyn_ref::<js_sys::Function>().and_then(|set| set.call2(&window, &run, &ms.into()).ok());
    timer.and_then(|timer| timer.as_f64()).map_or(0, |timer| timer as i32)
}

fn between(low: f64, high: f64) -> f64 {
    low + js_sys::Math::random() * (high - low)
}

/// A copy in random order. As herbert.js did it, by sorting with a comparison that answers at random; the browser's
/// own sort does it, so the order and the number of random numbers taken are the same as there.
fn shuffle(list: &[&'static str]) -> Vec<&'static str> {
    let order = js_sys::Array::new();
    for index in 0..list.len() {
        order.push(&JsValue::from_f64(index as f64));
    }
    let order = order.sort_by(&mut |_, _| {
        let side = js_sys::Math::random() - 0.5;
        if side < 0.0 {
            -1
        } else if side > 0.0 {
            1
        } else {
            0
        }
    });
    order.iter().filter_map(|index| index.as_f64()).filter_map(|index| list.get(index as usize).copied()).collect()
}

fn day_key(day: &js_sys::Date) -> String {
    format!("{}-{}-{}", day.get_full_year(), day.get_month() + 1, day.get_date())
}

fn bubble_duration(text: &str) -> f64 {
    clamp(2600.0 + js::length(text) as f64 * 60.0, 3200.0, 10000.0)
}

fn greeting_key(hour: f64) -> &'static str {
    if (5.0..11.0).contains(&hour) {
        "greetingMorning"
    } else if (11.0..17.0).contains(&hour) {
        "greetingAfternoon"
    } else if (17.0..22.0).contains(&hour) {
        "greetingEvening"
    } else {
        "greetingNight"
    }
}

/// A number given as an option, the way `duration || …` took it: none when it is 0 or no number.
fn given(value: Option<f64>) -> Option<f64> {
    value.filter(|value| *value != 0.0 && !value.is_nan())
}

fn target_node(event: &web_sys::Event) -> Option<Node> {
    event.target()?.dyn_into().ok()
}

/// Whether what an event happened on is an edge to drag (the page gives such a thing a resizing pointer).
fn on_a_handle(event: &web_sys::Event) -> bool {
    let Some(element) = event.target().and_then(|target| target.dyn_into::<Element>().ok()) else { return false };
    let pointer = web_sys::window().and_then(|window| window.get_computed_style(&element).ok().flatten()).and_then(|style| style.get_property_value("cursor").ok()).unwrap_or_default();
    pointer.ends_with("-resize")
}

fn night(hour: u32) -> bool {
    !(6..21).contains(&hour)
}

impl Inner {
    // --- classes on his frame ---------------------------------------------------
    fn add(&self, class: &str) {
        let _ = self.root.class_list().add_1(class);
    }
    fn remove(&self, class: &str) {
        let _ = self.root.class_list().remove_1(class);
    }
    fn toggle(&self, class: &str, on: bool) {
        let _ = self.root.class_list().toggle_with_force(class, on);
    }
    fn has(&self, class: &str) -> bool {
        self.root.class_list().contains(class)
    }

    // --- timers ---------------------------------------------------------------
    fn stop(&self, slot: Slot) {
        if let Some(timer) = self.timers[slot as usize].take() {
            clear_timeout(timer);
        }
    }

    /// Sets the timer of this name. (Whoever sets it stops the one before, where herbert.js did.)
    fn start(self: &Rc<Self>, slot: Slot, ms: f64, run: impl FnOnce(&Rc<Inner>) + 'static) {
        let herbert = Rc::downgrade(self);
        let timer = timeout(ms, move || {
            if let Some(herbert) = herbert.upgrade() {
                run(&herbert);
            }
        });
        self.timers[slot as usize].set(Some(timer));
    }

    /// A timer nobody stops by name. (herbert.js let these run on after destroy(); here they end with him.)
    fn later(self: &Rc<Self>, ms: f64, run: impl FnOnce(&Rc<Inner>) + 'static) {
        let herbert = Rc::downgrade(self);
        let own = Rc::new(Cell::new(0));
        let timer = timeout(ms, {
            let own = own.clone();
            move || {
                let Some(herbert) = herbert.upgrade() else { return };
                herbert.loose.borrow_mut().retain(|timer| *timer != own.get());
                run(&herbert);
            }
        });
        own.set(timer);
        self.loose.borrow_mut().push(timer);
    }

    // --- events -----------------------------------------------------------------
    fn emit(&self, event: Event) {
        // (the listeners as they are now: one of them may add or take off another)
        let listeners: Vec<Listener> = self.listeners.borrow().iter().filter(|(_, name, _)| name == event.name()).map(|(_, _, listener)| listener.clone()).collect();
        for listener in listeners {
            listener(&event);
        }
    }

    /// A short one-off class, e.g. a hop when the state changes, ears up on a click.
    fn pulse(self: &Rc<Self>, class: &'static str, ms: f64) {
        let running = self.pulses.borrow_mut().remove(class);
        if let Some(timer) = running {
            clear_timeout(timer);
        }
        self.remove(class);
        let _ = self.root.offset_width(); // restart the CSS animation
        self.add(class);
        let herbert = Rc::downgrade(self);
        let timer = timeout(ms, move || {
            if let Some(herbert) = herbert.upgrade() {
                herbert.remove(class);
            }
        });
        self.pulses.borrow_mut().insert(class, timer);
    }

    // --- texts ------------------------------------------------------------------
    /// One line for a key: from a list every line once, in random order, before any repeats, never the same line
    /// twice in a row. {name} is the person's name.
    fn line(&self, key: &str, vars: &[(String, String)]) -> String {
        let mut value = texts::lookup(key);
        if let Some(group @ texts::Entry::Group(_)) = value {
            value = vars.iter().find(|(name, _)| name == "sub").and_then(|(_, sub)| group.get(sub));
        }
        let text = match value {
            Some(texts::Entry::Many(list)) => {
                if list.is_empty() {
                    return String::new();
                }
                let mut bags = self.bags.borrow_mut();
                let bag = bags.entry(key.to_string()).or_default();
                if bag.is_empty() {
                    *bag = shuffle(list);
                    if bag.len() > 1 && bag.last().copied() == self.last_line.borrow().get(key).copied() {
                        let last = bag.pop().unwrap_or_default();
                        bag.insert(0, last);
                    }
                }
                bag.pop().unwrap_or_default()
            }
            Some(texts::Entry::One(text)) => text,
            _ => "",
        };
        self.last_line.borrow_mut().insert(key.to_string(), text);
        self.fill(text, vars)
    }

    /// The line in the person's language, with the name and the numbers in it.
    fn fill(&self, text: &str, vars: &[(String, String)]) -> String {
        let mut text = crate::i18n::translate(text, &[]);
        let name = self.settings.borrow().user_name.clone();
        if name.is_empty() {
            text = replace_all(&replace_all(&text, ", {name}", ""), "{name}", "you");
        } else {
            text = replace_all(&text, "{name}", &name);
        }
        for (key, value) in vars {
            text = replace_all(&text, &format!("{{{key}}}"), value);
        }
        text
    }

    fn in_quiet_hours(&self) -> bool {
        let Some([from, to]) = self.settings.borrow().quiet_hours else { return false };
        let hour = f64::from(js_sys::Date::new_0().get_hours());
        if from <= to { hour >= from && hour < to } else { hour >= from || hour < to }
    }

    /// May he say something nobody asked for right now?
    fn may_speak_up(&self) -> bool {
        self.settings.borrow().chattiness > 0 && !self.in_quiet_hours() && self.enabled.get() && document().visibility_state() == VisibilityState::Visible
    }

    // --- gaze -------------------------------------------------------------------
    fn eye_center(&self) -> (f64, f64) {
        let frame = self.svg.get_bounding_client_rect();
        (frame.left() + frame.width() * 0.5, frame.top() + frame.height() * (68.0 / 170.0))
    }

    /// Point the pupils and tilt the head (and ears) toward a page coordinate, or straight ahead.
    fn look(&self, target: Option<(f64, f64)>) {
        let (mut nx, mut ny) = (0.0, 0.0);
        if let Some((x, y)) = target {
            let (center_x, center_y) = self.eye_center();
            nx = clamp((x - center_x) / 240.0, -1.0, 1.0);
            ny = clamp((y - center_y) / 180.0, -1.0, 1.0);
        }
        let eager = if self.state.get() == State::Curious || self.has("is-hovered") {
            1.2
        } else if self.state.get() == State::Worried {
            0.6
        } else {
            1.0
        };
        let (px, py) = (to_fixed2(nx * 3.2 * eager), to_fixed2(ny * 2.6 * eager));
        for pupil in &self.pupils {
            let _ = pupil.style().set_property("transform", &format!("translate({px}px,{py}px)"));
        }
        let head = self.head.style();
        let _ = head.set_property("--hx", &format!("{}px", to_fixed2(nx * 2.6)));
        let _ = head.set_property("--hy", &format!("{}px", to_fixed2(ny * 1.6)));
        let _ = head.set_property("--hr", &format!("{}deg", to_fixed2(nx * 4.0)));
        let _ = self.root.style().set_property("--ear", &format!("{}deg", to_fixed2(nx * 6.0)));
    }

    fn refresh_gaze(&self) {
        if self.destroyed.get() {
            return;
        }
        if self.state.get() == State::Asleep {
            self.look(None);
            return;
        }
        let now = now();
        if let Some(gaze) = self.gaze.get()
            && gaze.until > now
        {
            self.look(Some((gaze.x, gaze.y)));
            return;
        }
        self.gaze.set(None);
        if let Some(pointer) = self.pointer.get()
            && now - pointer.at < 4000.0
        {
            self.look(Some((pointer.x, pointer.y)));
            return;
        }
        self.look(None);
    }

    fn look_at(self: &Rc<Self>, x: f64, y: f64, hold_ms: f64) {
        if self.state.get() == State::Asleep {
            return;
        }
        let hold = js::or(hold_ms, 2200.0);
        self.gaze.set(Some(Gaze { x, y, until: now() + hold }));
        self.stop(Slot::Gaze);
        self.start(Slot::Gaze, hold + 30.0, |herbert| herbert.refresh_gaze());
        self.refresh_gaze();
    }

    /// The same, for a point in Herbert's own drawing (viewBox units).
    fn look_at_svg(self: &Rc<Self>, x: f64, y: f64, hold_ms: f64) {
        let frame = self.svg.get_bounding_client_rect();
        self.look_at(frame.left() + (x / 200.0) * frame.width(), frame.top() + (y / 170.0) * frame.height(), hold_ms);
    }

    /// Every few seconds, when nothing else is going on, a small glance somewhere.
    fn schedule_wander(self: &Rc<Self>) {
        self.stop(Slot::Wander);
        self.start(Slot::Wander, between(3500.0, 8000.0), |herbert| {
            let idle_pointer = herbert.pointer.get().is_none_or(|pointer| now() - pointer.at > 4000.0);
            if herbert.state.get() != State::Asleep && herbert.gaze.get().is_none() && idle_pointer && herbert.reaction.get().is_none() {
                // (the random numbers in the order herbert.js took them: across, down, how long)
                let x = 100.0 + between(-110.0, 110.0);
                let y = 68.0 + between(-60.0, 80.0);
                let hold = between(900.0, 1800.0);
                herbert.look_at_svg(x, y, hold);
            }
            herbert.schedule_wander();
        });
    }

    // --- blinking ---------------------------------------------------------------
    fn blink(self: &Rc<Self>) {
        if self.state.get() == State::Asleep || self.state.get() == State::Content || self.has("is-content") {
            return;
        }
        for lid in &self.lids {
            let _ = lid.class_list().remove_1("blink");
            // (asking for its box restarts the CSS animation)
            if let Some(get_box) = js_get(lid, "getBBox").dyn_ref::<js_sys::Function>() {
                let _ = get_box.call0(lid);
            }
            let _ = lid.class_list().add_1("blink");
        }
        self.later(260.0, |herbert| {
            for lid in &herbert.lids {
                let _ = lid.class_list().remove_1("blink");
            }
        });
    }

    fn schedule_blink(self: &Rc<Self>) {
        self.stop(Slot::Blink);
        let curious = self.state.get() == State::Curious || self.has("is-hovered");
        let sleepy = self.has("is-drowsy");
        let wait = if sleepy {
            between(4000.0, 9000.0)
        } else if curious {
            between(900.0, 2600.0)
        } else {
            between(1800.0, 5200.0)
        };
        self.start(Slot::Blink, wait, |herbert| {
            herbert.blink();
            if js_sys::Math::random() < 0.2 {
                herbert.later(280.0, |herbert| herbert.blink()); // a double blink now and then
            }
            herbert.schedule_blink();
        });
    }

    // --- speech -----------------------------------------------------------------
    fn stop_typing(&self) {
        let typing = self.type_chars.borrow_mut().take();
        drop(typing);
    }

    fn show_bubble(self: &Rc<Self>, text: &str, thought: bool) {
        let _ = self.bubble.class_list().toggle_with_force("is-thought", thought);
        let _ = self.bubble.class_list().add_1("is-visible");
        self.toggle("is-speaking", !thought && self.state.get() != State::Asleep);
        self.stop_typing();
        let reduced_motion = window().match_media("(prefers-reduced-motion: reduce)").ok().flatten().is_some_and(|query| query.matches());
        if self.settings.borrow().typewriter && !reduced_motion && js::length(text) > 1 {
            // (letter by letter as JavaScript counts letters, so the text goes to the page as JavaScript's own)
            let text = js_sys::JsString::from(text);
            let length = text.length();
            let mut shown = 0;
            self.bubble_text.set_text_content(Some(""));
            let herbert = Rc::downgrade(self);
            let typing = Interval::every(16, move || {
                let Some(herbert) = herbert.upgrade() else { return };
                shown = length.min(shown + 1);
                let _ = js_sys::Reflect::set(&herbert.bubble_text, &"textContent".into(), &text.slice(0, shown));
                if shown >= length
                    && let Some(typing) = herbert.type_chars.borrow().as_ref()
                {
                    typing.stop();
                }
            });
            *self.type_chars.borrow_mut() = Some(typing);
        } else {
            self.bubble_text.set_text_content(Some(text));
        }
        // he glances up at the bubble first
        if self.state.get() != State::Asleep && self.reaction.get().is_none() {
            self.look_at_svg(100.0, -20.0, 700.0);
        }
    }

    fn hide_bubble(self: &Rc<Self>) {
        self.stop(Slot::Bubble);
        self.stop_typing();
        let _ = self.bubble.class_list().remove_1("is-visible");
        let _ = self.root.class_list().remove_2("is-speaking", "is-sparkling");
        self.bubble_read.set(false);
        let next = self.queue.borrow_mut().pop_front();
        if let Some(next) = next {
            self.start(Slot::Bubble, 350.0, move |herbert| herbert.say(&next.text, SayOptions { duration: Some(next.duration), now: true, thought: next.thought, in_sleep: false }));
        }
    }

    fn hush(self: &Rc<Self>) {
        self.queue.borrow_mut().clear();
        self.hide_bubble();
    }

    /// Is he saying something right now (the line's reading time has not passed)? A lingering line does not count.
    fn talking(&self) -> bool {
        self.bubble.class_list().contains("is-visible") && !self.bubble_read.get()
    }

    /// The reading time is over: he stops moving his mouth; the next queued line comes, or the line lingers for
    /// bubble_hold (a click elsewhere in the window takes it away) and then goes.
    fn after_read(self: &Rc<Self>) {
        self.bubble_read.set(true);
        let _ = self.root.class_list().remove_2("is-speaking", "is-sparkling");
        if !self.queue.borrow().is_empty() {
            self.hide_bubble();
            return;
        }
        let linger = self.settings.borrow().bubble_hold - (now() - self.bubble_shown_at.get());
        if linger > 0.0 {
            self.start(Slot::Bubble, linger, |herbert| herbert.finish_bubble());
            return;
        }
        self.finish_bubble();
    }

    fn finish_bubble(self: &Rc<Self>) {
        if self.bubble_held.get() {
            self.start(Slot::Bubble, 1500.0, |herbert| herbert.finish_bubble()); // the pointer rests on it: not yet
            return;
        }
        self.hide_bubble();
    }

    /// A click somewhere else in the window: the line goes, once it has been up long enough to be seen.
    fn dismiss_bubble(self: &Rc<Self>) {
        if !self.bubble.class_list().contains("is-visible") {
            return;
        }
        self.queue.borrow_mut().clear();
        let shown = now() - self.bubble_shown_at.get();
        if shown >= 1500.0 {
            self.hide_bubble();
            return;
        }
        self.stop(Slot::Bubble);
        self.start(Slot::Bubble, 1500.0 - shown, |herbert| herbert.hide_bubble());
    }

    fn say(self: &Rc<Self>, text: &str, options: SayOptions) {
        if text.is_empty() {
            self.hush();
            return;
        }
        if self.state.get() == State::Asleep && !options.in_sleep {
            return; // he sleeps; the app wakes him with set_state first
        }
        if !self.enabled.get() {
            return;
        }
        let duration = given(options.duration).unwrap_or_else(|| bubble_duration(text));
        if self.talking() && !options.now {
            // a lingering line is simply replaced
            let mut queue = self.queue.borrow_mut();
            if queue.len() < 3 {
                queue.push_back(Queued { text: text.to_string(), duration, thought: options.thought });
            }
            return;
        }
        self.stop(Slot::Bubble);
        self.bubble_shown_at.set(now());
        self.bubble_read.set(false);
        self.show_bubble(text, options.thought);
        self.start(Slot::Bubble, duration, |herbert| herbert.after_read());
        self.emit(Event::Say { text: text.to_string(), duration, thought: options.thought });
    }

    // --- states -----------------------------------------------------------------
    fn set_state_class(&self, state: State) {
        for one in STATES {
            self.toggle(&format!("is-{}", one.name()), one == state);
        }
        let _ = self.root.set_attribute("aria-label", &format!("Herbert the unicorn, {}", state.name()));
    }

    fn set_state(self: &Rc<Self>, state: State, options: StateOptions) {
        self.clear_reaction();
        let previous = self.state.replace(state);
        self.set_state_class(state);
        let _ = self.root.class_list().remove_2("is-sparkling", "is-drowsy");
        if state == State::Asleep {
            self.hush();
            self.gaze.set(None);
        } else if state != previous {
            self.pulse("did-change", 600.0);
        }
        if state == State::Worried {
            self.mood.set(self.mood.get() - 1);
        }
        if !options.quiet {
            let at_once = SayOptions { now: true, ..SayOptions::default() };
            if let Some(text) = options.text.filter(|text| !text.is_empty()) {
                self.say(&text, at_once);
            } else if state == State::Worried {
                let line = self.line("worried", &[]);
                self.say(&line, at_once);
            } else if state == State::Content {
                if self.mood.get() < 0 {
                    self.mood.set(0);
                    self.react("relief", ReactOptions::default());
                } else {
                    let line = self.line("content", &[]);
                    self.say(&line, at_once);
                }
            }
        }
        self.refresh_gaze();
        self.emit(Event::State { state, previous });
    }

    fn greet(self: &Rc<Self>, hour: Option<f64>) {
        if self.state.get() == State::Asleep || !self.enabled.get() {
            return;
        }
        let now = js_sys::Date::new_0();
        let at = hour.unwrap_or_else(|| f64::from(now.get_hours()));
        self.pulse("did-notice", 900.0);
        let line = self.line(greeting_key(at), &[]);
        self.say(&line, SayOptions { now: true, ..SayOptions::default() });
        // the first greeting of the day adds the weekday
        if hour.is_none()
            && self.once("weekday")
            && let Some(weekday) = texts::weekday(now.get_day()).filter(|line| !line.is_empty())
        {
            let line = self.fill(weekday, &[]);
            self.say(&line, SayOptions::default());
        }
    }

    fn encourage(self: &Rc<Self>, in_sleep: bool) {
        if !self.enabled.get() {
            return;
        }
        if self.state.get() == State::Asleep && !in_sleep {
            return;
        }
        let text = self.line("encouragements", &[]);
        if text.is_empty() {
            return;
        }
        let mut stats = self.stats.get();
        stats.encouragements += 1;
        self.stats.set(stats);
        self.say(&text, SayOptions { now: true, in_sleep, ..SayOptions::default() });
        self.add("is-sparkling");
    }

    /// Unobtrusive: only when he is idle, calm or content, nothing else is being said, the window is visible and it
    /// is not his quiet hours. Otherwise a minute later.
    fn schedule_encouragement(self: &Rc<Self>, ms: f64) {
        self.stop(Slot::Encourage);
        self.start(Slot::Encourage, ms, |herbert| {
            let calm = matches!(herbert.state.get(), State::Idle | State::Content | State::Curious);
            let quiet = !herbert.talking() && herbert.reaction.get().is_none();
            if calm && quiet && herbert.may_speak_up() {
                herbert.encourage(false);
                let (every, chattiness) = {
                    let settings = herbert.settings.borrow();
                    (settings.encourage_every, settings.chattiness)
                };
                herbert.schedule_encouragement(every / if chattiness == 2 { 2.0 } else { 1.0 });
            } else {
                herbert.schedule_encouragement(60000.0);
            }
        });
    }

    // --- reactions --------------------------------------------------------------
    fn clear_reaction(&self) {
        self.stop(Slot::Reaction);
        let Some(reaction) = self.reaction.take() else { return };
        for class in reaction.classes() {
            self.remove(&class);
        }
        self.set_state_class(self.state.get()); // the borrowed face goes, his own state's face comes back
    }

    fn react(self: &Rc<Self>, name: &str, options: ReactOptions) {
        let Some(reaction) = reactions::reaction(name) else { panic!("Herbert does not know the reaction \"{name}\"") };
        if !self.enabled.get() {
            return;
        }
        if self.state.get() == State::Asleep {
            if reaction.wakes {
                self.set_state(State::Idle, StateOptions { quiet: true, text: None });
            } else if !reaction.in_sleep {
                self.pulse("did-notice", 900.0); // a stir in his sleep, nothing more
                return;
            }
        }
        self.clear_reaction();
        // {n} in the line
        let count = if name == "bagPeek" { self.pending.get().to_string() } else { self.stats.get().deliveries.to_string() };
        let mut vars = vec![("n".to_string(), count)];
        for (key, value) in options.vars {
            match vars.iter_mut().find(|(known, _)| *known == key) {
                Some(known) => known.1 = value,
                None => vars.push((key, value)),
            }
        }
        let mut text = match options.text {
            Some(text) => text,
            None if reaction.quiet => String::new(),
            None => self.line(&format!("reactions.{name}"), &vars),
        };
        if self.settings.borrow().chattiness == 0 {
            text.clear();
        }
        let duration = given(options.duration).or(reaction.duration).unwrap_or_else(|| if text.is_empty() { 3200.0 } else { bubble_duration(&text) });
        self.reaction.set(Some(reaction));
        let mut stats = self.stats.get();
        stats.reactions += 1;
        match name {
            "delivered" => stats.deliveries += 1,
            "poke" => stats.pokes += 1,
            "coffee" => stats.coffees += 1,
            _ => {}
        }
        self.stats.set(stats);
        if self.state.get() != State::Asleep {
            // (asleep, he keeps sleeping underneath)
            for state in STATES {
                self.remove(&format!("is-{}", state.name()));
            }
        }
        let _ = self.root.offset_width(); // restart the motion's animation
        for class in reaction.classes() {
            self.add(&class);
        }
        if let Some([x, y]) = reaction.gaze {
            self.look_at_svg(x, y, duration);
        }
        if text.is_empty() {
            self.hide_bubble();
        } else {
            self.say(&text, SayOptions { duration: Some(duration), now: true, thought: false, in_sleep: reaction.in_sleep });
        }
        self.start(Slot::Reaction, duration, |herbert| herbert.clear_reaction());
        self.emit(Event::React { reaction: reaction.name, text, duration });
        let deliveries = self.stats.get().deliveries;
        if name == "delivered" && [10, 25, 50, 100, 250].contains(&deliveries) {
            self.later(duration + 400.0, move |herbert| {
                herbert.react("milestone", ReactOptions { vars: vec![("n".to_string(), deliveries.to_string())], ..ReactOptions::default() });
                herbert.emit(Event::Milestone { deliveries });
            });
        }
    }

    // --- his small life ---------------------------------------------------------
    /// True the first time it is asked on a day, and then not again that day (the page's storage remembers).
    fn once(&self, key: &str) -> bool {
        let today = day_key(&js_sys::Date::new_0());
        let key = format!("{today}:{key}");
        let mut once = self.once_today.borrow_mut();
        if once.get(&key).is_some_and(is_truthy) {
            return false;
        }
        let today = format!("{today}:");
        once.retain(|known, _| known.starts_with(&today)); // yesterday's are done
        once.insert(key, Json::Bool(true));
        store("herbert-once", Some(&Json::Object(once.clone()).to_string())); // (no storage, no matter)
        true
    }

    fn calm(&self) -> bool {
        self.enabled.get() && self.reaction.get().is_none() && !self.talking() && !self.has("is-hovered") && matches!(self.state.get(), State::Idle | State::Content | State::Curious)
    }

    fn live_a_little(self: &Rc<Self>) {
        if !self.calm() || !self.may_speak_up() {
            return;
        }
        let total: f64 = LIFE.iter().map(|(_, weight)| weight).sum();
        let mut pick = js_sys::Math::random() * total;
        let mut chosen = LIFE[0].0;
        for (name, weight) in LIFE {
            pick -= weight;
            if pick <= 0.0 {
                chosen = name;
                break;
            }
        }
        match chosen {
            "earTwitch" => self.pulse("did-eartwitch", 500.0),
            "tailFlick" => self.pulse("did-tailflick", 700.0),
            other => self.react(other, ReactOptions::default()),
        }
    }

    fn schedule_life(self: &Rc<Self>) {
        self.stop(Slot::Life);
        let every = {
            let settings = self.settings.borrow();
            settings.life_every / if settings.chattiness == 2 { 2.0 } else { 1.0 }
        };
        self.start(Slot::Life, every * between(0.6, 1.4), |herbert| {
            herbert.live_a_little();
            herbert.schedule_life();
        });
    }

    /// Once a minute: the hour, meals, the evening, the weekend, the season, the night.
    fn every_minute(self: &Rc<Self>) {
        let now = js_sys::Date::new_0();
        let (hour, minute, weekday) = (now.get_hours(), now.get_minutes(), now.get_day());
        let night = night(hour);
        self.toggle("is-night", night);
        self.apply_season(&now);
        nature::tick(self, true);
        if !self.calm() || !self.may_speak_up() {
            return;
        }
        let react = |name: &str| self.react(name, ReactOptions::default());
        if minute == 0 && self.once(&format!("hour-{hour}")) {
            return react("stretch");
        }
        if hour == 12 && minute >= 15 && self.once("lunch") {
            return react("lunch");
        }
        if hour == 18 && self.once("evening") {
            return react("evening");
        }
        if (weekday == 0 || weekday == 6) && hour >= 9 && self.once("weekend") {
            return react("weekend");
        }
        if night && js_sys::Math::random() < 0.08 && self.once(&format!("wish-{hour}-{}", minute / 20)) {
            return react("wish");
        }
        if now.get_time() - self.last_activity.get() > self.settings.borrow().drowsy_after && !self.has("is-drowsy") && self.state.get() == State::Idle {
            self.add("is-drowsy");
        }
    }

    fn season_for(&self, now: &js_sys::Date) -> Vec<String> {
        let (month, day, hour) = (now.get_month() + 1, now.get_date(), now.get_hours());
        let month_day = format!("{month:02}-{day:02}");
        let settings = self.settings.borrow();
        let mut list = Vec::new();
        if month == 12 && day >= 6 {
            list.push("christmas");
        }
        if month == 1 && day == 1 {
            list.push("newyear");
        }
        if month == 10 && day >= 25 {
            list.push("halloween");
        }
        if month_day == "02-14" {
            list.push("valentine");
        }
        if month_day == settings.birthday {
            list.push("birthday");
        }
        if settings.user_birthday.as_deref().is_some_and(|birthday| !birthday.is_empty() && birthday == month_day) {
            list.push("userbirthday");
        }
        if month == 12 || month == 1 || month == 2 {
            list.push("winter");
        }
        if (month == 7 || month == 8) && (12..17).contains(&hour) {
            list.push("summer");
        }
        list.into_iter().map(String::from).collect()
    }

    fn apply_season(self: &Rc<Self>, now: &js_sys::Date) {
        let season = self.settings.borrow().season.clone();
        let list = match season.as_str() {
            "auto" => self.season_for(now),
            "none" => Vec::new(),
            other => vec![other.to_string()],
        };
        let has = |name: &str| list.iter().any(|one| one == name);
        for name in SEASONS {
            self.toggle(&format!("season-{name}"), has(name));
        }
        if season != "auto" || !self.may_speak_up() {
            return;
        }
        if has("birthday") && self.once("birthday") {
            self.react("birthday", ReactOptions::default());
        } else if has("userbirthday") && self.once("userbirthday") {
            self.react("userBirthday", ReactOptions::default());
        } else if let Some(name) = ["christmas", "newyear", "halloween", "valentine"].into_iter().find(|name| has(name))
            && !nature::greets_for(self, name)
            && self.once(&format!("season-{name}"))
        {
            let line = self.fill(texts::season(name).unwrap_or(""), &[]);
            self.say(&line, SayOptions::default());
        }
    }

    // --- the bridge's numbers ---------------------------------------------------
    fn set_pending(&self, count: f64) {
        let pending = to_int32(count).max(0);
        self.pending.set(pending);
        self.badge.set_text_content(Some(&if pending > 99 { "99".to_string() } else { pending.to_string() }));
        self.toggle("has-pending", pending > 0);
    }

    fn set_enabled(self: &Rc<Self>, on: bool) {
        self.enabled.set(on);
        self.toggle("is-hidden", !on);
        if on {
            self.pulse("did-change", 600.0);
        } else {
            self.hush();
            self.clear_reaction();
        }
        self.emit(Event::Enabled { enabled: on });
    }

    // --- listeners --------------------------------------------------------------
    /// Somebody is at the computer.
    fn activity(self: &Rc<Self>) {
        let now = now();
        if now - self.last_activity.get() > self.settings.borrow().away_after && self.calm() && self.may_speak_up() {
            self.react("welcomeBack", ReactOptions::default());
        }
        self.last_activity.set(now);
        if self.has("is-drowsy") {
            self.remove("is-drowsy");
            self.pulse("did-notice", 900.0);
        }
    }

    /// Whether the event happened on him (his frame, the bubble included).
    fn on_him(&self, event: &web_sys::Event) -> bool {
        target_node(event).is_some_and(|target| self.root.contains(Some(&target)))
    }

    fn on_bubble(&self, event: &web_sys::Event) -> bool {
        target_node(event).is_some_and(|target| self.bubble.contains(Some(&target)))
    }

    fn on_pointer_move(self: &Rc<Self>, event: &web_sys::Event) {
        let x = js_get(event, "clientX").as_f64().unwrap_or(f64::NAN);
        let y = js_get(event, "clientY").as_f64().unwrap_or(f64::NAN);
        self.pointer.set(Some(Pointer { x, y, at: now() }));
        self.activity();
        if self.frame.get().is_none() {
            let herbert = Rc::downgrade(self);
            let look = Closure::once_into_js(move || {
                if let Some(herbert) = herbert.upgrade() {
                    herbert.frame.set(None);
                    herbert.refresh_gaze();
                }
            });
            self.frame.set(window().request_animation_frame(look.unchecked_ref()).ok());
        }
        if self.on_him(event) && !self.on_bubble(event) {
            // swirling the pointer over him makes him dizzy
            let now = now();
            let dizzy = {
                let mut moves = self.moves.borrow_mut();
                moves.push((x, now));
                moves.retain(|(_, at)| now - at < 1500.0);
                let turns = moves.windows(3).filter(|three| (three[2].0 - three[1].0) * (three[1].0 - three[0].0) < 0.0).count();
                let dizzy = turns >= 10 && now - self.last_dizzy.get() > 20000.0 && self.state.get() != State::Asleep && self.reaction.get().is_none_or(|reaction| reaction.name == "poke");
                if dizzy {
                    moves.clear();
                }
                dizzy
            };
            if dizzy {
                self.last_dizzy.set(now);
                self.react("dizzy", ReactOptions::default());
            }
        }
    }

    fn on_pointer_leave(&self) {
        self.pointer.set(None);
        self.refresh_gaze();
    }

    fn on_pointer_down(self: &Rc<Self>, event: &web_sys::Event) {
        self.activity();
        if self.on_bubble(event) {
            self.hush();
            return;
        }
        if self.on_him(event) {
            if !self.enabled.get() {
                return;
            }
            // press and hold is petting; a short press is a touch on a part of him
            self.stop(Slot::Hold);
            // (2.0.0: with his surroundings, a thing around him takes the touch when it lies on top, and he tells
            // about it; a part of him under a snowflake stays a part of him)
            let part = match nature::under(self, event) {
                Some(nature::Under::Thing(thing)) => format!("tell:{thing}"),
                found => {
                    let part = match found {
                        Some(nature::Under::Part(part)) => Some(part),
                        _ => target_node(event).and_then(|target| target.dyn_into::<Element>().ok()).and_then(|target| target.closest(".part").ok().flatten()),
                    };
                    match part {
                        Some(part) => part.get_attribute("data-part").unwrap_or_else(|| "null".into()),
                        None => "face".into(),
                    }
                }
            };
            self.start(Slot::Hold, 500.0, |herbert| {
                herbert.timers[Slot::Hold as usize].set(None);
                if herbert.state.get() != State::Asleep {
                    herbert.react("pet", ReactOptions::default());
                }
            });
            let _ = self.root.set_attribute("data-press", &part);
            return;
        }
        self.dismiss_bubble(); // clicking around in the window: what he said goes
        if self.state.get() == State::Asleep {
            return;
        }
        let x = js_get(event, "clientX").as_f64().unwrap_or(f64::NAN);
        let y = js_get(event, "clientY").as_f64().unwrap_or(f64::NAN);
        self.look_at(x, y, 2600.0);
        self.pulse("did-notice", 900.0);
    }

    fn on_pointer_up(self: &Rc<Self>) {
        let Some(part) = self.root.get_attribute("data-press") else { return };
        let _ = self.root.remove_attribute("data-press");
        if let Some(hold) = self.timers[Slot::Hold as usize].take() {
            clear_timeout(hold);
            self.touch(&part);
        } else if self.reaction.get().is_some_and(|reaction| reaction.name == "pet") {
            self.clear_reaction();
        }
    }

    /// A short touch on a part of him.
    fn touch(self: &Rc<Self>, part: &str) {
        if self.state.get() == State::Asleep {
            // The internet is gone, so he cannot tell you how amazing you are. Unless you poke him.
            if js_sys::Math::random() < 0.5 {
                self.react("sleepyLove", ReactOptions::default());
            } else {
                let text = format!("Mmh… {} …zzz.", self.line("encouragements", &[]));
                self.react("sleepyLove", ReactOptions { text: Some(text), ..ReactOptions::default() });
            }
            return;
        }
        if let Some(thing) = part.strip_prefix("tell:") {
            return nature::tell(self, thing);
        }
        match part {
            "nose" => self.react("boop", ReactOptions::default()),
            "ear" => self.react("earTickle", ReactOptions::default()),
            "horn" => self.react("hornTap", ReactOptions::default()),
            "bag" => self.react("bagPeek", ReactOptions { vars: vec![("n".to_string(), self.pending.get().to_string())], ..ReactOptions::default() }),
            "tail" => self.react("tailPull", ReactOptions::default()),
            "belly" => self.react("belly", ReactOptions::default()),
            _ => self.react("poke", ReactOptions::default()),
        }
    }

    fn on_double_click(self: &Rc<Self>, event: &web_sys::Event) {
        if self.on_him(event) && !self.on_bubble(event) && self.state.get() != State::Asleep && self.enabled.get() {
            self.react("dance", ReactOptions::default());
        } else if !self.on_him(event) && self.reaction.get().is_some() && !on_a_handle(event) {
            // A double click anywhere in the window but on him calms him down: whatever reaction he is in the
            // middle of (wiggling for joy after a sync, say) is over, and what he was saying with it. As in the
            // window of glass, where Tobi found it and wanted it kept (2026-12-25: "I want it so"). Not a double
            // click on an edge that is there to be dragged: that one has its own meaning (it puts the edge back).
            self.clear_reaction();
            self.hush();
        }
    }

    fn on_pointer_enter(self: &Rc<Self>) {
        if !self.enabled.get() {
            return;
        }
        self.add("is-hovered");
        self.schedule_blink();
        self.stop(Slot::Shy);
        self.start(Slot::Shy, 5000.0, |herbert| {
            if herbert.has("is-hovered") && herbert.calm() && herbert.state.get() != State::Asleep {
                herbert.react("shy", ReactOptions::default());
            }
        });
    }

    fn on_pointer_out(self: &Rc<Self>, event: &web_sys::Event) {
        // (from one part of him to another: he is still under the pointer)
        if js_get(event, "relatedTarget").dyn_into::<Node>().is_ok_and(|to| self.root.contains(Some(&to))) {
            return;
        }
        self.remove("is-hovered");
        self.stop(Slot::Shy);
        self.schedule_blink();
    }

    fn on_key_down(self: &Rc<Self>, event: &web_sys::Event) {
        self.activity();
        let Some(key) = js_get(event, "key").as_string() else { return };
        let to_him = event.target().is_some_and(|target| AsRef::<JsValue>::as_ref(&target) == AsRef::<JsValue>::as_ref(&self.root));
        if to_him && (key == "Enter" || key == " ") {
            event.prevent_default();
            self.touch("face");
            return;
        }
        if js::length(&key) != 1 {
            return;
        }
        // he watches you type, and cheers a long burst
        if self.state.get() != State::Asleep && self.reaction.get().is_none() {
            self.look_at_svg(100.0, 230.0, 1200.0);
        }
        self.typing_burst.set(self.typing_burst.get() + 1);
        self.stop(Slot::Typing);
        self.start(Slot::Typing, 1500.0, |herbert| herbert.typing_burst.set(0));
        if self.typing_burst.get() >= 40 && now() - self.last_typing_cheer.get() > 5.0 * 60.0 * 1000.0 && self.calm() && self.may_speak_up() {
            self.last_typing_cheer.set(now());
            self.typing_burst.set(0);
            self.react("typing", ReactOptions::default());
        }
        // the secret word
        let word = {
            let mut typed = self.typed.borrow_mut();
            typed.push_str(&key.to_lowercase());
            let letters = typed.chars().count();
            if letters > 7 {
                *typed = typed.chars().skip(letters - 7).collect();
            }
            *typed == "herbert"
        };
        if word && self.enabled.get() {
            self.typed.borrow_mut().clear();
            if self.state.get() == State::Asleep {
                self.set_state(State::Idle, StateOptions { quiet: true, text: None });
            }
            self.react("party", ReactOptions::default());
        }
    }

    fn on_visibility(self: &Rc<Self>) {
        if document().visibility_state() == VisibilityState::Visible {
            self.activity();
        }
    }

    /// Listens until destroy(). The listener keeps him: without destroy() he stays, as he did in JavaScript.
    fn listen(self: &Rc<Self>, target: &EventTarget, kind: &'static str, capture: bool, run: impl Fn(&Rc<Inner>, &web_sys::Event) + 'static) {
        let herbert = self.clone();
        let listener = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| run(&herbert, &event));
        let _ = target.add_event_listener_with_callback_and_bool(kind, listener.as_ref().unchecked_ref(), capture);
        self.listening.borrow_mut().push(Listening { target: target.clone(), kind, capture, listener });
    }

    fn destroy(&self) {
        self.destroyed.set(true);
        self.nature.borrow_mut().take();
        let listening = std::mem::take(&mut *self.listening.borrow_mut());
        for one in &listening {
            let _ = one.target.remove_event_listener_with_callback_and_bool(one.kind, one.listener.as_ref().unchecked_ref(), one.capture);
        }
        for timer in &self.timers {
            if let Some(timer) = timer.take() {
                clear_timeout(timer);
            }
        }
        let pulses: Vec<i32> = self.pulses.borrow_mut().drain().map(|(_, timer)| timer).collect();
        let loose = std::mem::take(&mut *self.loose.borrow_mut());
        for timer in pulses.into_iter().chain(loose) {
            clear_timeout(timer);
        }
        if let Some(frame) = self.frame.take() {
            let _ = window().cancel_animation_frame(frame);
        }
        let minute = self.minute.borrow_mut().take();
        let typing = self.type_chars.borrow_mut().take();
        for interval in [&minute, &typing].into_iter().flatten() {
            interval.stop();
        }
        if let Some(parent) = self.root.parent_node() {
            let _ = parent.remove_child(&self.root);
        }
        // What the page called is let go a moment later, not now: destroy() may be called from inside one of them (a
        // listener of the app that he is telling something right now).
        if !listening.is_empty() || minute.is_some() || typing.is_some() {
            after(0, move || drop((listening, minute, typing)));
        }
    }
}

impl Herbert {
    /// Draws him into `home` and starts his life.
    pub fn create(home: &HtmlElement, options: Options) -> Herbert {
        let settings = Settings {
            user_name: options.user_name,
            chattiness: options.chattiness,
            quiet_hours: options.quiet_hours,
            encourage_every: js::or(options.encourage_every, 20.0 * 60.0 * 1000.0),
            bubble_hold: js::or(options.bubble_hold, 0.0),
            life_every: js::or(options.life_every, 4.0 * 60.0 * 1000.0),
            drowsy_after: js::or(options.drowsy_after, 10.0 * 60.0 * 1000.0),
            away_after: js::or(options.away_after, 15.0 * 60.0 * 1000.0),
            user_birthday: options.user_birthday.filter(|birthday| !birthday.is_empty()),
            season: if options.season.is_empty() { "auto".into() } else { options.season },
            typewriter: options.typewriter,
            birthday: "10-28",
        };

        let root: HtmlElement = document().create_element("div").expect("a div").unchecked_into();
        root.set_class_name("herbert is-idle");
        let _ = root.set_attribute("role", "img");
        let _ = root.set_attribute("tabindex", "0");
        root.set_inner_html(&[frame::BEFORE, frame::SVG, frame::AFTER].concat());
        let _ = home.append_child(&root);

        let part = |within: &Element, selector: &str| within.query_selector(selector).ok().flatten().unwrap_or_else(|| panic!("Herbert's frame has no {selector}"));
        let parts = |within: &Element, selector: &str| -> Vec<Element> {
            let Ok(found) = within.query_selector_all(selector) else { return Vec::new() };
            (0..found.length()).filter_map(|index| found.item(index)?.dyn_into().ok()).collect()
        };
        let svg = part(&root, ".herbert-stage svg");
        let bubble: HtmlElement = part(&root, ".herbert-bubble").unchecked_into();
        let return_button = part(&root, ".herbert-return");

        let once_today = match stored("herbert-once").filter(|kept| !kept.is_empty()).map(|kept| serde_json::from_str(&kept)) {
            Some(Ok(Json::Object(kept))) => kept,
            _ => serde_json::Map::new(),
        };

        let inner = Rc::new(Inner {
            bubble_text: part(&root, ".herbert-bubble-text").unchecked_into(),
            head: part(&svg, ".head").unchecked_into(),
            pupils: parts(&svg, ".pupil").into_iter().map(JsCast::unchecked_into).collect(),
            lids: parts(&svg, ".lid"),
            badge: part(&svg, ".badge text"),
            root,
            svg,
            bubble,
            settings: RefCell::new(settings),
            state: Cell::new(State::Idle),
            listeners: RefCell::new(Vec::new()),
            next_listener: Cell::new(0),
            gaze: Cell::new(None),
            pointer: Cell::new(None),
            last_activity: Cell::new(now()),
            reaction: Cell::new(None),
            bags: RefCell::new(HashMap::new()),
            last_line: RefCell::new(HashMap::new()),
            mood: Cell::new(0),
            pending: Cell::new(0),
            enabled: Cell::new(true),
            queue: RefCell::new(VecDeque::new()),
            bubble_held: Cell::new(false),
            bubble_shown_at: Cell::new(0.0),
            bubble_read: Cell::new(false),
            once_today: RefCell::new(once_today),
            stats: Cell::new(Stats::default()),
            destroyed: Cell::new(false),
            timers: Default::default(),
            pulses: RefCell::new(HashMap::new()),
            loose: RefCell::new(Vec::new()),
            minute: RefCell::new(None),
            type_chars: RefCell::new(None),
            listening: RefCell::new(Vec::new()),
            frame: Cell::new(None),
            moves: RefCell::new(Vec::new()),
            typed: RefCell::new(String::new()),
            typing_burst: Cell::new(0),
            last_typing_cheer: Cell::new(0.0),
            last_dizzy: Cell::new(0.0),
            nature: RefCell::new(None),
        });

        let page: EventTarget = document().into();
        inner.listen(&page, "pointermove", false, |herbert, event| herbert.on_pointer_move(event));
        inner.listen(&page, "pointerleave", false, |herbert, _| herbert.on_pointer_leave());
        inner.listen(&page, "pointerdown", true, |herbert, event| herbert.on_pointer_down(event));
        inner.listen(&page, "pointerup", true, |herbert, _| herbert.on_pointer_up());
        inner.listen(&page, "dblclick", true, |herbert, event| herbert.on_double_click(event));
        inner.listen(&page, "keydown", false, |herbert, event| herbert.on_key_down(event));
        inner.listen(&page, "visibilitychange", false, |herbert, _| herbert.on_visibility());
        inner.listen(&inner.root, "pointerenter", false, |herbert, _| herbert.on_pointer_enter());
        inner.listen(&inner.root, "pointerout", false, |herbert, event| herbert.on_pointer_out(event));
        inner.listen(&inner.bubble, "pointerenter", false, |herbert, _| herbert.bubble_held.set(true));
        inner.listen(&inner.bubble, "pointerleave", false, |herbert, _| herbert.bubble_held.set(false));
        inner.listen(&return_button, "click", false, |herbert, event| {
            event.stop_propagation();
            herbert.set_enabled(true);
        });

        // --- go ---
        inner.schedule_blink();
        inner.schedule_wander();
        inner.schedule_life();
        let encourage_every = inner.settings.borrow().encourage_every;
        inner.schedule_encouragement(encourage_every);
        let herbert = Rc::downgrade(&inner);
        *inner.minute.borrow_mut() = Some(Interval::every(60000, move || {
            if let Some(herbert) = herbert.upgrade() {
                herbert.every_minute();
            }
        }));
        let now = js_sys::Date::new_0();
        inner.toggle("is-night", night(now.get_hours()));
        if options.nature {
            nature::attach(&inner);
        }
        inner.apply_season(&now);
        // (once more, now that his season is set: the pumpkin has its place)
        nature::tick(&inner, false);
        if options.greet {
            inner.later(js::or(options.greet_delay, 900.0), |herbert| {
                if !herbert.destroyed.get() {
                    herbert.greet(None);
                }
            });
        }
        Herbert { inner }
    }

    /// His frame on the page.
    pub fn element(&self) -> HtmlElement {
        self.inner.root.clone()
    }

    /// What he goes by right now.
    pub fn settings(&self) -> Settings {
        self.inner.settings.borrow().clone()
    }

    pub fn stats(&self) -> Stats {
        self.inner.stats.get()
    }

    /// The names of the reactions he knows.
    pub fn reactions() -> impl Iterator<Item = &'static str> {
        REACTIONS.iter().map(|reaction| reaction.name)
    }

    /// What `set_season` takes.
    pub fn seasons() -> impl Iterator<Item = &'static str> {
        ["auto", "none"].into_iter().chain(SEASONS)
    }

    /// His mood. Unless `quiet`, he says a word about it: the text given, or the state's own line when he is worried
    /// or content (relief, when he was worried before).
    pub fn set_state(&self, state: State, options: StateOptions) -> &Self {
        self.inner.set_state(state, options);
        self
    }

    pub fn state(&self) -> State {
        self.inner.state.get()
    }

    /// A speech bubble. Behind what he is saying unless `now`; nothing while he sleeps or is sent away; no text hushes.
    pub fn say(&self, text: &str, options: SayOptions) -> &Self {
        self.inner.say(text, options);
        self
    }

    /// A thought bubble.
    pub fn think(&self, text: &str, options: SayOptions) -> &Self {
        self.inner.say(text, SayOptions { thought: true, ..options });
        self
    }

    /// Stops talking and forgets what was waiting.
    pub fn hush(&self) -> &Self {
        self.inner.hush();
        self
    }

    /// Looks at a point of the page for a while (2.2 s when no time is given). Not while he sleeps.
    pub fn look_at(&self, x: f64, y: f64, hold_ms: Option<f64>) -> &Self {
        self.inner.look_at(x, y, hold_ms.unwrap_or(0.0));
        self
    }

    /// The greeting for the hour (the clock's when none is given; then the first of the day adds the weekday).
    pub fn greet(&self, hour: Option<f64>) -> &Self {
        self.inner.greet(hour);
        self
    }

    /// Something kind, right now. `in_sleep`: also while he sleeps.
    pub fn encourage(&self, in_sleep: bool) -> &Self {
        self.inner.encourage(in_sleep);
        self
    }

    /// A short reaction, by its name in reactions.rs. Panics on a name he does not know (herbert.js threw).
    pub fn react(&self, name: &str, options: ReactOptions) -> &Self {
        self.inner.react(name, options);
        self
    }

    /// A short touch on a part of him: nose, ear, horn, bag, tail, belly, or anything else for a poke.
    pub fn touch(&self, part: &str) -> &Self {
        self.inner.touch(part);
        self
    }

    /// The changes waiting to go to Proton: the badge on his bag.
    pub fn set_pending(&self, count: f64) -> &Self {
        self.inner.set_pending(count);
        self
    }

    /// The spinner on his bag.
    pub fn set_busy(&self, on: bool) -> &Self {
        self.inner.toggle("is-busy", on);
        self
    }

    /// Sends him away (the small button brings him back) or brings him back.
    pub fn set_enabled(&self, on: bool) -> &Self {
        self.inner.set_enabled(on);
        self
    }

    /// His card as high as the side panel has room for: `scale` of its full 250 px (1: all of it), and he and
    /// everything around him smaller by the same. (2.0.0, Tobi, 2026-12-23: as the glass window does it. Until
    /// then there were two sizes, 250 px and 150 px, and below that he was gone: "the card disappears too fast".)
    /// While the room changes the card follows at once, without the slow change of height it has when he is
    /// sent away and comes back.
    pub fn set_fit(&self, scale: f64) -> &Self {
        thread_local! {
            static FOLLOWING: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
        }
        let scale = scale.clamp(0.0, 1.0);
        let fitted = scale < 0.999;
        let style = self.inner.root.style();
        // (what his card has is read from the card itself: taken away and made anew, he starts at full height)
        let (now, before) = (if fitted { format!("{scale:.3}") } else { String::new() }, style.get_property_value("--herbert-fit").unwrap_or_default());
        if now == before.trim() {
            return self;
        }
        self.inner.toggle("is-fitted", fitted);
        self.inner.toggle("is-small", scale < 0.8);
        let _ = if fitted { style.set_property("--herbert-fit", &now) } else { style.remove_property("--herbert-fit").map(|_| ()) };
        self.inner.add("is-following");
        web::clear_timeout(FOLLOWING.get());
        let root = self.inner.root.clone();
        FOLLOWING.set(web::after(300, move || {
            let _ = root.class_list().remove_1("is-following");
        }));
        self
    }

    /// 0 silent, 1 normal, 2 chatty.
    pub fn set_chattiness(&self, level: i32) -> &Self {
        self.inner.settings.borrow_mut().chattiness = level.clamp(0, 2);
        self
    }

    pub fn set_quiet_hours(&self, range: Option<[f64; 2]>) -> &Self {
        self.inner.settings.borrow_mut().quiet_hours = range;
        self
    }

    pub fn set_user_name(&self, name: &str) -> &Self {
        self.inner.settings.borrow_mut().user_name = name.to_string();
        self
    }

    /// "auto" (also for ""), "none", or one of the seasons.
    pub fn set_season(&self, season: &str) -> &Self {
        self.inner.settings.borrow_mut().season = if season.is_empty() { "auto" } else { season }.to_string();
        self.inner.apply_season(&js_sys::Date::new_0());
        self
    }

    /// One thing of his small life, if the moment allows it.
    pub fn live_a_little(&self) -> &Self {
        self.inner.live_a_little();
        self
    }

    /// Listens for "state", "say", "react", "milestone" or "enabled".
    pub fn on(&self, name: &str, listener: impl Fn(&Event) + 'static) -> ListenerId {
        let id = ListenerId(self.inner.next_listener.replace(self.inner.next_listener.get() + 1));
        self.inner.listeners.borrow_mut().push((id, name.to_string(), Rc::new(listener)));
        id
    }

    pub fn off(&self, name: &str, listener: ListenerId) -> &Self {
        self.inner.listeners.borrow_mut().retain(|(id, known, _)| !(*id == listener && known == name));
        self
    }

    /// Takes him off the page, with his listeners and timers.
    pub fn destroy(&self) {
        self.inner.destroy();
    }
}
