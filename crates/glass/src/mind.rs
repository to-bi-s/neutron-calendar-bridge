//! What Herbert makes of what happens, in the window of glass: his mood, his reactions and what he says.
//!
//! What the app's state means for him is decided by the same code as in the simple window
//! (crates/ui/src/herbert/bridge.rs: a finished sync, an error, a sign-in, changes waiting), and his reactions and
//! his lines are the same (reactions.rs, texts.rs). What is written here anew is small: his mood and the reaction
//! that plays, as the words his drawing wears; and his speech bubble, typed letter by letter.
//!
//! Touches are here too, as in the simple window (mod.rs: `on_pointer_down`, `touch`; nature.rs: `tell`): a short
//! touch on a part of him, a long one (petting), a double click (he dances), the pointer resting on him (he gets
//! shy), and a click on a thing around him, about which he then tells something.
//!
//! His small life is here as well (mod.rs: `every_minute`, `live_a_little`, `schedule_encouragement`, `activity`):
//! a stretch on the hour, lunch, the evening, the weekend, a wish at night, something little every few minutes,
//! something kind every minute in which nothing else happens, heavy eyes when nobody is there, a welcome back,
//! dizziness from a swirling pointer, his birthday and the seasons' lines. A line he has said stays for up to a
//! minute and goes with a click elsewhere, and lines wait their turn.
//!
//! The app tells him no name and sets him neither silent nor quiet hours (crates/ui/src/pro.rs), so there is
//! none of that here. (What flies and falls across his card, and what he says about his garden: world.rs.)

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use neutron_ui::herbert::almanac;

use neutron_ui::herbert::bridge::{Bridge, Clock, Local, Mascot, facts_from_bridge_state};
use neutron_ui::herbert::reactions::{self, Reaction, STATES, State};
use neutron_ui::herbert::texts::{self, Entry};
use serde_json::Value as Json;

use crate::texts::Texts;

/// The computer's own clock.
struct Now;

impl Clock for Now {
    fn now(&self) -> f64 {
        chrono::Utc::now().timestamp_millis() as f64
    }
    fn local(&self, at: f64) -> Local {
        use chrono::{Datelike, TimeZone, Timelike};
        let at = chrono::Local.timestamp_millis_opt(at as i64).single().unwrap_or_else(chrono::Local::now);
        Local { year: at.year(), month: at.month(), day: at.day(), hour: at.hour() }
    }
}

/// What the event code asks of him. It is written down and done at the next frame.
enum Asked {
    React(&'static str),
    Mood(State, bool),
    /// A short touch on a part of him ("nose", "ear", "horn", "bag", "tail", "belly", "face").
    Touch(String),
    /// A click on a thing around him: he tells about it.
    Tell(String),
    /// The long touch is over.
    PetEnds,
    /// A reaction with one of his lines under another key than its own, or for another time than its own, or
    /// with numbers for the line's blanks.
    ReactFor(&'static str, Option<String>, Option<f64>, Vec<(String, String)>),
}

#[derive(Default)]
struct Heard {
    asked: RefCell<Vec<Asked>>,
    pending: Cell<f64>,
    busy: Cell<bool>,
}

/// The event code's side of what is heard.
struct Ear(Rc<Heard>);

impl Mascot for Ear {
    fn set_state(&self, state: State, quiet: bool) {
        self.0.asked.borrow_mut().push(Asked::Mood(state, quiet));
    }
    fn react(&self, name: &str) {
        if let Some(reaction) = reactions::reaction(name) {
            self.0.asked.borrow_mut().push(Asked::React(reaction.name));
        }
    }
    fn set_pending(&self, count: f64) {
        self.0.pending.set(count);
    }
    fn set_busy(&self, busy: bool) {
        self.0.busy.set(busy);
    }
}

/// What he says at the moment.
pub struct Bubble {
    pub text: String,
    /// When it was begun, when he has finished saying it, and when it goes, in the window's seconds. Between the
    /// last two it only lingers: he no longer moves his mouth, and a click elsewhere takes it away.
    pub since: f64,
    pub read: f64,
    pub until: f64,
}

impl Bubble {
    /// As much of it as is typed by now: a letter every sixtieth of a second, as in the simple window.
    pub fn typed(&self, now: f64) -> String {
        let letters = ((now - self.since) * 60.0).max(1.0) as usize;
        self.text.chars().take(letters).collect()
    }
}

/// The day and time he lives by: the day, the weekday (0 is Sunday), the hour and the minute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wall {
    pub date: (i32, u32, u32),
    pub weekday: u32,
    pub hour: u32,
    pub minute: u32,
}

impl Wall {
    pub fn now() -> Wall {
        use chrono::{Datelike, Timelike};
        let now = chrono::Local::now();
        Wall { date: (now.year(), now.month(), now.day()), weekday: now.weekday().num_days_from_sunday(), hour: now.hour(), minute: now.minute() }
    }
}

/// What he has done since he appeared. (mod.rs: `Stats`)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub deliveries: u32,
    pub pokes: u32,
    pub coffees: u32,
    pub encouragements: u32,
    pub reactions: u32,
}

/// How the app sets him up (crates/ui/src/pro.rs): when nothing happens he says something kind every minute, a
/// line stays up to a minute, and his small life does something every four minutes or so. With nobody at the
/// computer for ten minutes his eyes get heavy; after fifteen he welcomes the person back. In seconds.
const ENCOURAGE_EVERY: f64 = 60.0;
const BUBBLE_HOLD: f64 = 60.0;
const LIFE_EVERY: f64 = 240.0;
const DROWSY_AFTER: f64 = 600.0;
const AWAY_AFTER: f64 = 900.0;
/// Herbert's own birthday, month and day.
const BIRTHDAY: (u32, u32) = (10, 28);

pub struct Mind {
    heard: Rc<Heard>,
    events: Bridge<Ear>,
    mood: State,
    /// The reaction that plays, and when it is over.
    reaction: Option<(&'static Reaction, f64)>,
    pub bubble: Option<Bubble>,
    /// The pointer rests on his speech bubble (said anew in every frame it does): until then it stays.
    held_until: f64,
    /// Lines waiting behind the one he is saying (at most three), each with the time it takes to say; and when
    /// the next of them comes.
    queue: VecDeque<(String, f64)>,
    next_line: Option<f64>,
    /// His lines, each list shuffled and dealt out one by one, so that none comes twice in a row.
    bags: HashMap<String, Vec<&'static str>>,
    greeted: bool,
    seed: u64,
    /// Since when the pointer rests on him, and whether he has become shy of it already.
    hovered: Option<(f64, bool)>,
    /// What he has done today that he does once a day: the day, and the things. `once_changed`: something was
    /// added since somebody last asked (the window keeps the list between two runs).
    once: (String, std::collections::HashSet<String>),
    pub once_changed: bool,
    /// Short one-off words on his drawing (a hop when his mood changes, ears up when he notices something), each
    /// with the moment it is taken off again.
    pulses: Vec<(&'static str, f64)>,
    /// His eyes are heavy (nobody at the computer for a while); sparkles round him (he has just said something kind).
    drowsy: bool,
    sparkling: bool,
    /// Below zero after trouble; relief when it is fine again.
    spirits: i32,
    pub stats: Stats,
    /// When somebody was last at the computer; the minute that was last looked at; when his small life does
    /// something next, and when he next says something kind; a milestone that is due.
    last_activity: Option<f64>,
    last_minute: Option<(u32, u32)>,
    next_life: Option<f64>,
    /// His next blink, and when the last one began; his next glance at nothing in particular; and when the
    /// pointer last moved.
    next_blink: Option<f64>,
    blinked: f64,
    next_wander: Option<f64>,
    pointer_moved: f64,
    next_encouragement: Option<f64>,
    milestone: Option<(f64, u32)>,
    /// Where the pointer was over him lately (across, when), for dizziness; and when he was last dizzy.
    swirl: Vec<(f32, f64)>,
    last_dizzy: f64,
    /// The letters typed lately, for the secret word.
    typed: String,
    /// How many letters were typed in one go, when the last one was, and when he last cheered such a burst.
    burst: (u32, f64),
    last_typing_cheer: Option<f64>,
    /// Whether the Pro Version was unlocked when the bridge last said.
    unlocked: Option<bool>,
    /// A place in the window he looks at for a while (somebody clicked there), and until when.
    looks_at: Option<((f32, f32), f64)>,
    /// The time he lives by instead of the computer's (for trying a day, and for the tests).
    pub wall: Option<Wall>,
    time: f64,
}

impl Default for Mind {
    fn default() -> Mind {
        let heard = Rc::new(Heard::default());
        let seed = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(1) as u64 | 1;
        Mind {
            events: Bridge::with_clock(Ear(heard.clone()), Now),
            heard,
            mood: State::Idle,
            reaction: None,
            bubble: None,
            held_until: 0.0,
            queue: VecDeque::new(),
            next_line: None,
            bags: HashMap::new(),
            greeted: false,
            seed,
            hovered: None,
            once: (String::new(), std::collections::HashSet::new()),
            once_changed: false,
            pulses: Vec::new(),
            drowsy: false,
            sparkling: false,
            spirits: 0,
            stats: Stats::default(),
            last_activity: None,
            last_minute: None,
            next_life: None,
            next_blink: None,
            blinked: -1e9,
            next_wander: None,
            pointer_moved: -1e9,
            next_encouragement: None,
            milestone: None,
            swirl: Vec::new(),
            last_dizzy: -1e9,
            typed: String::new(),
            burst: (0, 0.0),
            last_typing_cheer: None,
            unlocked: None,
            looks_at: None,
            wall: None,
            time: 0.0,
        }
    }
}

/// How long a line takes to say: longer for a longer one (mod.rs: `bubble_duration`), in seconds.
fn stays(text: &str) -> f64 {
    (2600.0 + text.chars().count() as f64 * 60.0).clamp(3200.0, 10000.0) / 1000.0
}

impl Mind {
    fn thrown(&mut self, below: usize) -> usize {
        // (xorshift: any order will do, as long as it is not the same every time)
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed % below.max(1) as u64) as usize
    }

    /// A number from 0 up to (not including) 1.
    fn random(&mut self) -> f64 {
        self.thrown(1 << 24) as f64 / (1u64 << 24) as f64
    }

    /// One of his lines under a key, in the window's language, with its blanks filled.
    fn line(&mut self, key: &str, blanks: &[(&str, String)], texts: &Texts) -> String {
        let english = match texts::lookup(key) {
            Some(Entry::One(text)) => *text,
            Some(Entry::Many(list)) if !list.is_empty() => {
                if self.bags.get(key).is_none_or(Vec::is_empty) {
                    let mut bag = list.to_vec();
                    for last in (1..bag.len()).rev() {
                        let other = self.thrown(last + 1);
                        bag.swap(last, other);
                    }
                    self.bags.insert(key.to_string(), bag);
                }
                self.bags.get_mut(key).and_then(Vec::pop).unwrap_or_default()
            }
            _ => "",
        };
        self.filled(english, blanks, texts)
    }

    /// A line in the window's language, with the name and the numbers in it. (He knows no name: the app tells
    /// him none. ", {name}" goes, a bare {name} is "you".)
    fn filled(&self, english: &str, blanks: &[(&str, String)], texts: &Texts) -> String {
        let mut text = texts.t(english).replace(", {name}", "").replace("{name}", "you");
        for (name, value) in blanks {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        text
    }

    /// Is he saying something right now (the line's reading time has not passed)? A line that only lingers does
    /// not count. (mod.rs: `talking`)
    fn talking(&self) -> bool {
        self.bubble.as_ref().is_some_and(|bubble| self.time < bubble.read)
    }

    fn hush(&mut self) {
        self.queue.clear();
        self.next_line = None;
        self.bubble = None;
        self.sparkling = false;
    }

    /// He says a line: at once (instead of what he is saying), or after it. `takes`: how long, in seconds (by its
    /// length when left out). (mod.rs: `say`)
    fn say(&mut self, text: String, takes: Option<f64>, at_once: bool, in_sleep: bool) {
        if text.is_empty() {
            return self.hush();
        }
        if self.mood == State::Asleep && !in_sleep {
            return; // he sleeps
        }
        let takes = takes.unwrap_or_else(|| stays(&text));
        if self.talking() && !at_once {
            // (a lingering line is simply replaced)
            if self.queue.len() < 3 {
                self.queue.push_back((text, takes));
            }
            return;
        }
        let now = self.time;
        self.bubble = Some(Bubble { text, since: now, read: now + takes, until: (now + takes).max(now + BUBBLE_HOLD) });
    }

    /// A short one-off word on his drawing. (mod.rs: `pulse`)
    fn pulse(&mut self, class: &'static str, seconds: f64) {
        self.pulses.retain(|(known, _)| *known != class);
        self.pulses.push((class, self.time + seconds));
    }

    fn react(&mut self, name: &str, now: f64, texts: &Texts) {
        self.react_lasting(name, None, None, now, texts);
    }

    /// The time of day as he reads it off the sun: hours and minutes.
    fn clock(&self) -> String {
        let wall = self.wall.unwrap_or_else(Wall::now);
        format!("{:02}:{:02}", wall.hour, wall.minute)
    }

    /// Nothing is going on with him: no reaction, he is not speaking, nobody's pointer is on him. (mod.rs: `calm`)
    pub fn at_rest(&self) -> bool {
        self.reaction.is_none() && !self.talking() && self.hovered.is_none() && self.heard.asked.borrow().is_empty() && matches!(self.mood, State::Idle | State::Content | State::Curious)
    }

    /// May he say something nobody asked for right now? (Always: the app sets him neither silent nor quiet hours.)
    pub fn may_speak(&self) -> bool {
        true
    }

    fn today(&self) -> String {
        let (year, month, day) = self.wall.unwrap_or_else(Wall::now).date;
        format!("{year}-{month}-{day}")
    }

    /// True the first time it is asked on a day, and then not again that day.
    pub fn once(&mut self, key: &str) -> bool {
        let today = self.today();
        if self.once.0 != today {
            self.once = (today, std::collections::HashSet::new());
        }
        let first = self.once.1.insert(key.to_string());
        self.once_changed |= first;
        first
    }

    /// What he has done today, to keep between two runs; and taking it back.
    pub fn done_today(&self) -> (String, Vec<String>) {
        let mut list: Vec<String> = self.once.1.iter().cloned().collect();
        list.sort();
        (self.once.0.clone(), list)
    }

    pub fn was_done_today(&mut self, day: &str, list: &[String]) {
        if day == self.today() {
            self.once = (day.to_string(), list.iter().cloned().collect());
        }
    }

    /// Whether he has a line under this key.
    pub fn knows(&self, key: &str) -> bool {
        match texts::lookup(key) {
            Some(Entry::One(text)) => !text.is_empty(),
            Some(Entry::Many(list)) => !list.is_empty(),
            _ => false,
        }
    }

    /// The minute of the hour he lives by.
    pub fn minute(&self) -> u32 {
        self.wall.unwrap_or_else(Wall::now).minute
    }

    /// The reaction that plays, by its name.
    pub fn reacting(&self) -> Option<&'static str> {
        self.reaction.map(|(reaction, _)| reaction.name)
    }

    /// One of his reactions, with a line of another key than its own (`says`) or for so many seconds (`lasts`).
    pub fn react_for(&mut self, name: &str, says: Option<&str>, lasts: Option<f64>) {
        if let Some(reaction) = reactions::reaction(name) {
            self.heard.asked.borrow_mut().push(Asked::ReactFor(reaction.name, says.map(str::to_string), lasts, Vec::new()));
        }
    }

    /// The same, with a number for the line's `{n}`.
    pub fn react_counting(&mut self, name: &str, says: Option<&str>, count: u32) {
        if let Some(reaction) = reactions::reaction(name) {
            self.heard.asked.borrow_mut().push(Asked::ReactFor(reaction.name, says.map(str::to_string), None, vec![("n".to_string(), count.to_string())]));
        }
    }

    /// A reaction, with words of somebody else's choosing instead of one of its own lines.
    fn react_with(&mut self, name: &str, says: Option<String>, now: f64, texts: &Texts) {
        self.react_lasting(name, says, None, now, texts);
    }

    /// (mod.rs: `react`)
    fn react_lasting(&mut self, name: &str, says: Option<String>, for_seconds: Option<f64>, now: f64, texts: &Texts) {
        let Some(reaction) = reactions::reaction(name) else { return };
        if self.mood == State::Asleep {
            if reaction.wakes {
                self.mood = State::Idle;
            } else if !reaction.in_sleep {
                self.pulse("did-notice", 0.9); // a stir in his sleep, nothing more
                return;
            }
        }
        let count = if name == "bagPeek" { format!("{:.0}", self.heard.pending.get()) } else { self.stats.deliveries.to_string() };
        let text = match says {
            Some(says) => says,
            None if reaction.quiet => String::new(),
            None => self.line(&format!("reactions.{name}"), &[("n", count)], texts),
        };
        let lasts = for_seconds.or(reaction.duration.map(|ms| ms / 1000.0)).unwrap_or_else(|| if text.is_empty() { 3.2 } else { stays(&text) });
        self.reaction = Some((reaction, now + lasts));
        self.stats.reactions += 1;
        match name {
            "delivered" => self.stats.deliveries += 1,
            "poke" => self.stats.pokes += 1,
            "coffee" => self.stats.coffees += 1,
            _ => {}
        }
        if text.is_empty() {
            self.hush();
        } else {
            self.say(text, Some(lasts), true, reaction.in_sleep);
        }
        // (a round number of deliveries is worth a word, a moment after)
        if name == "delivered" && [10, 25, 50, 100, 250].contains(&self.stats.deliveries) {
            self.milestone = Some((now + lasts + 0.4, self.stats.deliveries));
        }
    }

    /// His mood changes. (mod.rs: `set_state`)
    fn set_mood(&mut self, mood: State, quiet: bool, now: f64, texts: &Texts) {
        self.reaction = None;
        let before = std::mem::replace(&mut self.mood, mood);
        (self.sparkling, self.drowsy) = (false, false);
        if mood == State::Asleep {
            self.hush();
        } else if mood != before {
            self.pulse("did-change", 0.6);
        }
        if mood == State::Worried {
            self.spirits -= 1;
        }
        if quiet {
            return;
        }
        if mood == State::Worried {
            let line = self.line("worried", &[], texts);
            self.say(line, None, true, false);
        } else if mood == State::Content {
            if self.spirits < 0 {
                self.spirits = 0;
                self.react("relief", now, texts);
            } else {
                let line = self.line("content", &[], texts);
                self.say(line, None, true, false);
            }
        }
    }

    /// The app's state, whenever it arrives: what has happened since the last one makes him react.
    pub fn feed(&mut self, state: &Json) {
        self.events.update(facts_from_bridge_state(state));
        // An update is on its way or ready: he says so, once per run. (settings.rs: `render_update`)
        if matches!(state["update"]["status"].as_str(), Some("downloading" | "downloaded")) {
            self.events.update_available();
        }
        // The Pro Version was unlocked just now: his thanks. (settings.rs, after `unlockPro`)
        if let Some(unlocked) = state["accounts"][0]["proUnlocked"].as_bool() {
            if unlocked && self.unlocked == Some(false) {
                self.events.pro_unlocked();
            }
            self.unlocked = Some(unlocked);
        }
    }

    /// He is calmed: the reaction that plays is over at once, and so is what he was saying with it. True if one
    /// was playing.
    pub fn calm(&mut self) -> bool {
        let was = self.reaction.take().is_some();
        if was {
            self.hush();
        }
        was
    }

    /// How long ago his last blink began, in seconds (long ago, if he has not blinked yet).
    pub fn since_blink(&self) -> f32 {
        (self.time - self.blinked).min(crate::herbert::NO_BLINK as f64) as f32
    }

    /// The pointer moved somewhere in the window: his eyes follow it, and do not wander meanwhile.
    pub fn pointer_moves(&mut self, now: f64) {
        self.pointer_moved = now;
    }

    /// The pointer rests on his speech bubble: it does not go while it does. (mod.rs: `bubble_held`)
    pub fn hold_bubble(&mut self, now: f64) {
        self.held_until = now + 0.3;
    }

    /// Whether the pointer rests on his speech bubble at the moment (for the tests).
    #[cfg(test)]
    pub fn held(&self) -> bool {
        self.held_until > self.time
    }

    /// A click on his speech bubble: it goes at once, and what waited behind it. (mod.rs: `on_pointer_down`)
    pub fn dismiss_bubble(&mut self) {
        self.held_until = 0.0;
        self.hush();
    }

    /// A short touch on a part of him.
    pub fn touch(&mut self, part: &str) {
        self.heard.asked.borrow_mut().push(Asked::Touch(part.to_string()));
    }

    /// A click on a thing around him.
    pub fn tell(&mut self, thing: &str) {
        self.heard.asked.borrow_mut().push(Asked::Tell(thing.to_string()));
    }

    /// A touch that has lasted half a second: he is being petted. And its end.
    pub fn pet(&mut self) {
        if self.mood != State::Asleep {
            self.play("pet");
        }
    }

    pub fn pet_ends(&mut self) {
        self.heard.asked.borrow_mut().push(Asked::PetEnds);
    }

    /// A double click on him.
    pub fn dance(&mut self) {
        if self.mood != State::Asleep {
            self.play("dance");
        }
    }

    /// The pointer is on him, or no longer.
    pub fn hover(&mut self, on: bool, now: f64) {
        match (on, self.hovered) {
            (true, None) => self.hovered = Some((now, false)),
            (false, Some(_)) => self.hovered = None,
            _ => {}
        }
    }

    /// Somebody is at the computer: the pointer moved, something was pressed or typed. After a quarter of an
    /// hour without, he welcomes the person back; heavy eyes open. (mod.rs: `activity`)
    pub fn activity(&mut self, now: f64) {
        if self.last_activity.is_some_and(|last| now - last > AWAY_AFTER) && self.at_rest() && self.may_speak() {
            self.play("welcomeBack");
        }
        self.last_activity = Some(now);
        if self.drowsy {
            self.drowsy = false;
            self.pulse("did-notice", 0.9);
        }
    }

    /// The pointer moves over him, at `x`: swirled to and fro often enough, he gets dizzy. (mod.rs:
    /// `on_pointer_move`)
    pub fn stroke(&mut self, x: f32, now: f64) {
        self.swirl.push((x, now));
        self.swirl.retain(|(_, at)| now - at < 1.5);
        let turns = self.swirl.windows(3).filter(|three| (three[2].0 - three[1].0) * (three[1].0 - three[0].0) < 0.0).count();
        if turns >= 10 && now - self.last_dizzy > 20.0 && self.mood != State::Asleep && self.reaction.is_none_or(|(reaction, _)| reaction.name == "poke") {
            self.swirl.clear();
            self.last_dizzy = now;
            self.play("dizzy");
        }
    }

    /// A press somewhere else in the window: what he said goes, once it has been up long enough to be seen, and
    /// he looks there for a moment and pricks his ears. (mod.rs: `on_pointer_down`, `dismiss_bubble`) `at`: the
    /// place in his drawing's units.
    pub fn pressed_elsewhere(&mut self, at: (f32, f32), now: f64) {
        self.queue.clear();
        self.next_line = None;
        if let Some(bubble) = &mut self.bubble {
            let gone = bubble.since + 1.5;
            if now >= gone {
                self.bubble = None;
                self.sparkling = false;
            } else {
                (bubble.read, bubble.until) = (bubble.read.min(gone), gone);
            }
        }
        if self.mood != State::Asleep {
            self.looks_at = Some((at, now + 2.6));
            self.pulse("did-notice", 0.9);
        }
    }

    /// Letters typed in the window: a long burst gets a cheer (forty letters with no pause of a second and a
    /// half, at most every five minutes), and his name is the secret word. (mod.rs: `on_key_down`)
    pub fn typed(&mut self, letters: &str, now: f64) {
        for letter in letters.chars().filter(|letter| !letter.is_control()) {
            self.typed.extend(letter.to_lowercase());
            self.burst = (if now - self.burst.1 > 1.5 { 1 } else { self.burst.0 + 1 }, now);
        }
        if self.burst.0 >= 40 && self.last_typing_cheer.is_none_or(|last| now - last > 300.0) && self.at_rest() && self.may_speak() {
            self.last_typing_cheer = Some(now);
            self.burst.0 = 0;
            self.play("typing");
        }
        let count = self.typed.chars().count();
        if count > 7 {
            self.typed = self.typed.chars().skip(count - 7).collect();
        }
        if self.typed == "herbert" {
            self.typed.clear();
            if self.mood == State::Asleep {
                self.heard.asked.borrow_mut().push(Asked::Mood(State::Idle, true));
            }
            self.play("party");
        }
    }

    /// One of his reactions, by its name (nothing, if he knows none of that name).
    pub fn play(&mut self, name: &str) {
        if let Some(reaction) = reactions::reaction(name) {
            self.heard.asked.borrow_mut().push(Asked::React(reaction.name));
        }
    }

    /// What the day is for him beyond what stands in his garden: the seasons he dresses up for that the garden
    /// does not know (New Year's Day, Valentine's Day, his birthday).
    fn seasons(wall: &Wall) -> Vec<&'static str> {
        let (_, month, day) = wall.date;
        let mut list = Vec::new();
        if month == 12 && day >= 6 {
            list.push("christmas");
        }
        if (month, day) == (1, 1) {
            list.push("newyear");
        }
        if month == 10 && day >= 25 {
            list.push("halloween");
        }
        if (month, day) == (2, 14) {
            list.push("valentine");
        }
        if (month, day) == BIRTHDAY {
            list.push("birthday");
        }
        list
    }

    /// Once a minute: the hour, meals, the evening, the weekend, the season, the night. (mod.rs: `every_minute`,
    /// `apply_season`)
    fn every_minute(&mut self, wall: &Wall, now: f64, texts: &Texts) {
        let seasons = Mind::seasons(wall);
        if self.may_speak() {
            if seasons.contains(&"birthday") && self.once("birthday") {
                self.react("birthday", now, texts);
            } else if let Some(name) = ["christmas", "newyear", "halloween", "valentine"].into_iter().find(|name| seasons.contains(name)) {
                // (Christmas Eve has a greeting of its own, which his garden says: "Merry Christmas" and not "A hat
                // for the season")
                let (year, month, day) = wall.date;
                let feast = name == "christmas" && almanac::occasions(almanac::Date::new(year, month, day), wall.hour).iter().any(|occasion| occasion.name == "christmas" && occasion.greets);
                if !feast && self.once(&format!("season-{name}")) {
                    let line = self.filled(texts::season(name).unwrap_or(""), &[], texts);
                    self.say(line, None, false, false);
                }
            }
        }
        if !self.at_rest() || !self.may_speak() {
            return;
        }
        let night = !(6..21).contains(&wall.hour);
        if wall.minute == 0 && self.once(&format!("hour-{}", wall.hour)) {
            return self.react("stretch", now, texts);
        }
        if wall.hour == 12 && wall.minute >= 15 && self.once("lunch") {
            return self.react("lunch", now, texts);
        }
        if wall.hour == 18 && self.once("evening") {
            return self.react("evening", now, texts);
        }
        if matches!(wall.weekday, 0 | 6) && wall.hour >= 9 && self.once("weekend") {
            return self.react("weekend", now, texts);
        }
        if night && self.random() < 0.08 && self.once(&format!("wish-{}-{}", wall.hour, wall.minute / 20)) {
            return self.react("wish", now, texts);
        }
        if self.last_activity.is_some_and(|last| now - last > DROWSY_AFTER) && !self.drowsy && self.mood == State::Idle {
            self.drowsy = true;
        }
    }

    /// His small life: something little, now and then. (mod.rs: `live_a_little`)
    fn live_a_little(&mut self, now: f64, texts: &Texts) {
        if !self.at_rest() || !self.may_speak() {
            return;
        }
        let total: f64 = reactions::LIFE.iter().map(|(_, weight)| weight).sum();
        let mut pick = self.random() * total;
        let mut chosen = reactions::LIFE[0].0;
        for (name, weight) in reactions::LIFE {
            pick -= weight;
            if pick <= 0.0 {
                chosen = name;
                break;
            }
        }
        match chosen {
            "earTwitch" => self.pulse("did-eartwitch", 0.5),
            "tailFlick" => self.pulse("did-tailflick", 0.7),
            other => self.react(other, now, texts),
        }
    }

    /// Once a frame: what was asked of him is done, what is over ends, and what is due by the clock happens.
    /// `hour`: the hour of the day his card is for.
    pub fn tick(&mut self, now: f64, hour: u32, texts: &Texts) {
        self.time = now;
        let wall = self.wall.unwrap_or_else(|| Wall { hour, ..Wall::now() });
        if self.reaction.is_some_and(|(_, until)| now >= until) {
            self.reaction = None;
        }
        self.pulses.retain(|(_, until)| now < *until);
        // His line: once he has said it he stops moving his mouth; the next one waiting comes, or it lingers.
        if let Some(bubble) = &self.bubble {
            if now >= bubble.read {
                self.sparkling = false;
            }
            // (while the pointer rests on it, it stays: somebody is reading)
            if now >= self.held_until && (now >= bubble.until || (now >= bubble.read && !self.queue.is_empty())) {
                self.bubble = None;
                if !self.queue.is_empty() {
                    self.next_line = Some(now + 0.35);
                }
            }
        }
        if self.next_line.is_some_and(|at| now >= at) {
            self.next_line = None;
            if let Some((text, takes)) = self.queue.pop_front() {
                self.say(text, Some(takes), true, false);
            }
        }
        if !self.greeted && !texts.language.is_empty() {
            // (when the window opens, as in the simple one)
            self.greeted = true;
            (self.last_activity, self.next_life, self.next_encouragement) = (Some(now), Some(now + LIFE_EVERY * (0.6 + 0.8 * self.random())), Some(now + ENCOURAGE_EVERY + 2.5));
            // (his kind words come a moment after the full minute, so that what the minute itself brings, a remark
            // on his garden or his coffee break, has its turn first; in the simple window the two timers drift
            // apart the same way)
            // (not at night: he does not speak up between nine in the evening and six in the morning)
            if self.mood != State::Asleep && (6..21).contains(&wall.hour) {
                let key = match wall.hour {
                    5..=10 => "greetingMorning",
                    11..=16 => "greetingAfternoon",
                    17..=21 => "greetingEvening",
                    _ => "greetingNight",
                };
                self.pulse("did-notice", 0.9);
                let line = self.line(key, &[], texts);
                self.say(line, None, true, false);
                // (the first greeting of the day adds the weekday)
                if self.once("weekday")
                    && let Some(weekday) = texts::weekday(wall.weekday).filter(|line| !line.is_empty())
                {
                    let line = self.filled(weekday, &[], texts);
                    self.say(line, None, false, false);
                }
            }
        }
        // (five seconds under the pointer with nothing else going on: he gets shy, once)
        if let Some((since, false)) = self.hovered
            && now - since >= 5.0
            && self.reaction.is_none()
            && !self.talking()
            && matches!(self.mood, State::Idle | State::Content | State::Curious)
        {
            self.hovered = Some((since, true));
            self.react("shy", now, texts);
        }
        let asked: Vec<Asked> = self.heard.asked.borrow_mut().drain(..).collect();
        for one in asked {
            match one {
                Asked::React(name) => self.react(name, now, texts),
                Asked::ReactFor(name, key, lasts, numbers) => {
                    let numbers: Vec<(&str, String)> = numbers.iter().map(|(name, value)| (name.as_str(), value.clone())).collect();
                    let says = key.map(|key| self.line(&key, &numbers, texts));
                    // (a line that was asked for and is not there: nothing happens, as in the simple window)
                    if says.as_ref().is_none_or(|says| !says.is_empty()) {
                        match (says, numbers.first()) {
                            (None, Some((_, count))) => {
                                // (the reaction's own line, with this number in it)
                                let line = self.line(&format!("reactions.{name}"), &[("n", count.clone())], texts);
                                self.react_lasting(name, Some(line), lasts, now, texts);
                            }
                            (says, _) => self.react_lasting(name, says, lasts, now, texts),
                        }
                    }
                }
                Asked::Touch(part) => {
                    if self.mood == State::Asleep {
                        // (the internet is gone, so he cannot tell you how amazing you are. Unless you poke him.)
                        let says = (self.thrown(2) == 0).then(|| format!("Mmh… {} …zzz.", self.line("encouragements", &[], texts)));
                        self.react_with("sleepyLove", says, now, texts);
                    } else {
                        let reaction = match part.as_str() {
                            "nose" => "boop",
                            "ear" => "earTickle",
                            "horn" => "hornTap",
                            "bag" => "bagPeek",
                            "tail" => "tailPull",
                            "belly" => "belly",
                            _ => "poke",
                        };
                        self.react(reaction, now, texts);
                    }
                }
                Asked::Tell(thing) => {
                    if self.mood == State::Asleep {
                        self.react_with("sleepyLove", None, now, texts);
                    } else {
                        // (asked about the sun, he reads the time off it)
                        let says = self.line(&format!("tell.{thing}"), &[("n", if thing == "sun" { self.clock() } else { String::new() })], texts);
                        if says.is_empty() { self.react("poke", now, texts) } else { self.react_with("tell", Some(says), now, texts) }
                    }
                }
                Asked::PetEnds => {
                    if self.reaction.is_some_and(|(reaction, _)| reaction.name == "pet") {
                        self.reaction = None;
                        self.hush();
                    }
                }
                Asked::Mood(mood, quiet) => self.set_mood(mood, quiet, now, texts),
            }
        }
        if let Some((at, deliveries)) = self.milestone.filter(|(at, _)| now >= *at) {
            let _ = at;
            self.milestone = None;
            let line = self.line("reactions.milestone", &[("n", deliveries.to_string())], texts);
            self.react_with("milestone", Some(line), now, texts);
        }
        // What is due by the clock (only once the window has its texts: before that he says nothing).
        if !self.greeted {
            return;
        }
        if self.last_minute != Some((wall.hour, wall.minute)) {
            let first = self.last_minute.is_none();
            self.last_minute = Some((wall.hour, wall.minute));
            if !first {
                self.every_minute(&wall, now, texts);
            }
        }
        if self.next_life.is_some_and(|at| now >= at) {
            self.next_life = Some(now + LIFE_EVERY * (0.6 + 0.8 * self.random()));
            self.live_a_little(now, texts);
        }
        // He blinks, at no fixed pace: every two to five seconds, more often when he is curious or somebody's
        // pointer rests on him, seldom when his eyes are heavy; not asleep. (mod.rs: `schedule_blink`)
        if self.next_blink.is_none_or(|at| now >= at) {
            if self.next_blink.is_some() && self.mood != State::Asleep {
                self.blinked = now;
            }
            let (least, most) = if self.drowsy { (4.0, 9.0) } else if self.mood == State::Curious || self.hovered.is_some() { (0.9, 2.6) } else { (1.8, 5.2) };
            self.next_blink = Some(now + least + (most - least) * self.random());
        }
        // Every few seconds, when nothing else is going on, a small glance somewhere. (mod.rs: `schedule_wander`)
        if self.next_wander.is_none_or(|at| now >= at) {
            let idle = self.mood != State::Asleep && self.reaction.is_none() && self.looks_at.is_none_or(|(_, until)| now >= until) && now - self.pointer_moved > 4.0;
            if self.next_wander.is_some() && idle {
                let (x, y, hold) = (100.0 - 110.0 + 220.0 * self.random(), 68.0 - 60.0 + 140.0 * self.random(), 0.9 + 0.9 * self.random());
                self.looks_at = Some(((x as f32, y as f32), now + hold));
            }
            self.next_wander = Some(now + 3.5 + 4.5 * self.random());
        }
        // Something kind, every minute in which nothing else is going on.
        if self.next_encouragement.is_some_and(|at| now >= at) {
            self.next_encouragement = Some(now + ENCOURAGE_EVERY);
            if matches!(self.mood, State::Idle | State::Content | State::Curious) && !self.talking() && self.reaction.is_none() && self.may_speak() {
                let line = self.line("encouragements", &[], texts);
                if !line.is_empty() {
                    self.stats.encouragements += 1;
                    self.say(line, None, true, false);
                    self.sparkling = true;
                }
            }
        }
    }

    /// Where he looks of his own accord, if anywhere: where the reaction that plays turns his eyes (a point in
    /// his own drawing), or where somebody just clicked.
    pub fn glance(&self) -> Option<(f32, f32)> {
        self.reaction.and_then(|(reaction, _)| reaction.gaze).map(|[x, y]| (x as f32, y as f32)).or(self.looks_at.filter(|(_, until)| self.time < *until).map(|(at, _)| at))
    }

    /// Nothing happens by the clock any more: for a test of something else.
    #[cfg(test)]
    pub fn without_small_life(&mut self) {
        (self.next_life, self.next_encouragement, self.last_activity) = (None, None, None);
        (self.next_blink, self.next_wander) = (Some(f64::MAX), Some(f64::MAX));
        self.last_minute = Some((99, 99));
        self.wall = Some(Wall { date: (2027, 3, 3), weekday: 3, hour: 12, minute: 99 });
    }

    /// The number on his bag: how many changes wait.
    pub fn waiting(&self) -> u32 {
        self.heard.pending.get().max(0.0) as u32
    }

    /// The words his drawing wears at the moment: his mood or the face of the reaction that plays, its prop and
    /// its motion, and whether something waits in his bag, whether he is busy, whether he speaks.
    pub fn classes(&self) -> String {
        let mut classes: Vec<String> = Vec::new();
        match self.reaction {
            Some((reaction, _)) => {
                if self.mood == State::Asleep {
                    classes.push("is-asleep".into());
                }
                classes.extend(reaction.classes());
            }
            None => classes.push(format!("is-{}", self.mood.name())),
        }
        if self.heard.pending.get() > 0.0 {
            classes.push("has-pending".into());
        }
        if self.heard.busy.get() {
            classes.push("is-busy".into());
        }
        if self.talking() && self.mood != State::Asleep {
            classes.push("is-speaking".into());
        }
        if self.hovered.is_some() {
            classes.push("is-hovered".into());
        }
        if self.drowsy && self.reaction.is_none() {
            classes.push("is-drowsy".into());
        }
        if self.sparkling {
            classes.push("is-sparkling".into());
        }
        classes.extend(self.pulses.iter().map(|(class, _)| class.to_string()));
        // (the seasons his garden does not know)
        let wall = self.wall.unwrap_or_else(Wall::now);
        for season in Mind::seasons(&wall).into_iter().filter(|season| matches!(*season, "newyear" | "valentine" | "birthday")) {
            classes.push(format!("season-{season}"));
        }
        classes.join(" ")
    }
}

/// The words of a card that say his mood (`is-idle` and its kin): the mind's own take their place.
pub fn without_mood(classes: &str) -> String {
    classes.split_ascii_whitespace().filter(|class| !STATES.iter().any(|state| *class == format!("is-{}", state.name()))).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn account(patch: Json) -> Json {
        let mut account = json!({ "accountId": "a", "signedIn": true, "health": "healthy", "username": "tobi@proton.test", "lastSuccessfulSyncAt": 1000, "pendingChanges": 0, "syncStats": {} });
        for (key, value) in patch.as_object().into_iter().flatten() {
            account[key] = value.clone();
        }
        json!({ "accounts": [account] })
    }

    /// An error in the app makes him worried and he says so; when it is over he is content again. What his
    /// drawing wears follows.
    #[test]
    fn an_error_worries_him_and_he_says_so() {
        let (mut mind, texts) = (Mind::default(), Texts::from(&json!({ "language": "en", "catalog": {} })));
        mind.feed(&account(json!({})));
        // (the weekday's line has been said today already: only the greeting comes)
        mind.once("weekday");
        mind.tick(0.0, 12, &texts);
        mind.without_small_life();
        // (his greeting, at noon)
        assert!(mind.bubble.as_ref().is_some_and(|bubble| !bubble.text.is_empty()) && mind.classes().contains("is-speaking"));
        mind.feed(&account(json!({ "health": "error" })));
        mind.tick(20.0, 12, &texts);
        assert!(mind.classes().contains("is-worried"), "{}", mind.classes());
        let worried = mind.bubble.as_ref().expect("he says he is worried");
        // (one of his lines for it, whichever was drawn; where a line has room for a name, it is filled as he fills it)
        let filled = |line: &str| line.replace(", {name}", "").replace("{name}", "you");
        assert!(matches!(texts::lookup("worried"), Some(Entry::Many(lines)) if lines.iter().any(|line| filled(line) == worried.text)), "{}", worried.text);
        // it is typed letter by letter; said after a few seconds, it lingers for up to a minute
        assert_eq!(worried.typed(20.05).chars().count(), 3);
        assert!(worried.read > 23.0 && worried.read < 31.0 && worried.until == 80.0, "{} {}", worried.read, worried.until);
        mind.tick(40.0, 12, &texts);
        assert!(mind.bubble.is_some() && !mind.classes().contains("is-speaking"), "it lingers, and his mouth is still");
        mind.tick(81.0, 12, &texts);
        assert!(mind.bubble.is_none());
        mind.feed(&account(json!({ "lastSuccessfulSyncAt": 2000 })));
        mind.tick(82.0, 12, &texts);
        assert!(!mind.classes().contains("is-worried"), "{}", mind.classes());
    }

    /// Touches: each part of him has its own reaction; a thing around him makes him tell about it; a long touch
    /// is petting and ends with the touch; a double click makes him dance; the pointer resting on him makes him
    /// shy, once.
    #[test]
    fn touches_mean_what_they_mean_in_the_simple_window() {
        let (mut mind, texts) = (Mind::default(), Texts::from(&json!({ "language": "en", "catalog": {} })));
        let mut now = 100.0;
        let mut after = |mind: &mut Mind, seconds: f64| {
            now += seconds;
            mind.tick(now, 12, &texts);
            now
        };
        after(&mut mind, 0.0);
        mind.without_small_life();
        after(&mut mind, 90.0);
        for (part, reaction) in [("nose", "boop"), ("ear", "earTickle"), ("horn", "hornTap"), ("bag", "bagPeek"), ("tail", "tailPull"), ("belly", "belly"), ("face", "poke"), ("anything", "poke")] {
            mind.touch(part);
            after(&mut mind, 0.1);
            assert!(mind.classes().contains(&format!("react-{reaction}")), "{part}: {}", mind.classes());
            let later = after(&mut mind, 30.0);
            assert_eq!(mind.classes(), "is-idle", "after {part}");
            assert!(mind.bubble.as_ref().is_none_or(|bubble| bubble.read <= later), "what he said only lingers");
        }
        // A thing around him: one of his lines about it, and no reaction's own line.
        mind.tell("bee");
        after(&mut mind, 0.1);
        let said = mind.bubble.as_ref().expect("he tells about the bee").text.clone();
        assert!(matches!(texts::lookup("tell.bee"), Some(Entry::Many(lines)) if lines.contains(&said.as_str())), "{said}");
        assert!(mind.classes().contains("react-tell"));
        after(&mut mind, 30.0);
        // About the sun he says the time.
        mind.tell("sun");
        after(&mut mind, 0.1);
        assert!(mind.bubble.as_ref().is_some_and(|bubble| bubble.text.contains(':') && !bubble.text.contains("{n}")), "{:?}", mind.bubble.as_ref().map(|bubble| bubble.text.clone()));
        after(&mut mind, 30.0);
        // A thing he has no line for: a poke.
        mind.tell("no such thing");
        after(&mut mind, 0.1);
        assert!(mind.classes().contains("react-poke"));
        after(&mut mind, 30.0);
        // Petting lasts as long as the touch.
        mind.pet();
        after(&mut mind, 0.1);
        assert!(mind.classes().contains("react-pet"));
        mind.pet_ends();
        after(&mut mind, 0.1);
        assert_eq!(mind.classes(), "is-idle");
        mind.dance();
        after(&mut mind, 0.1);
        assert!(mind.classes().contains("react-dance"));
        after(&mut mind, 30.0);
        // The pointer on him: he wears it at once, and after five seconds he is shy, once.
        let since = after(&mut mind, 0.0);
        mind.hover(true, since);
        after(&mut mind, 1.0);
        assert_eq!(mind.classes(), "is-idle is-hovered");
        after(&mut mind, 4.5);
        assert!(mind.classes().contains("react-shy"), "{}", mind.classes());
        after(&mut mind, 30.0);
        after(&mut mind, 30.0);
        assert_eq!(mind.classes(), "is-idle is-hovered", "not shy a second time");
        let gone = after(&mut mind, 0.0);
        mind.hover(false, gone);
        assert_eq!(mind.classes(), "is-idle");
    }

    /// A click on him: the reaction "poke", with its face and its line, for as long as it lasts.
    #[test]
    fn a_poke_plays_its_reaction() {
        let (mut mind, texts) = (Mind::default(), Texts::from(&json!({ "language": "en", "catalog": {} })));
        mind.tick(0.0, 12, &texts);
        // (an ordinary day: on New Year's Day, on Valentine's Day and on his birthday he wears the day as well,
        // and this test failed on 2027-01-01)
        mind.without_small_life();
        mind.touch("face");
        mind.tick(1.0, 12, &texts);
        let poke = reactions::reaction("poke").expect("he knows a poke");
        assert!(poke.classes().iter().all(|class| mind.classes().contains(class.as_str())), "{}", mind.classes());
        assert!(!mind.classes().contains("is-idle"));
        mind.tick(30.0, 12, &texts);
        assert_eq!(mind.classes(), "is-idle");
    }

    /// His small life, by the clock: a stretch on the hour, lunch, the evening, the weekend, each once a day;
    /// something kind every minute in which nothing else happens; heavy eyes after ten minutes alone, and a
    /// welcome back after fifteen.
    #[test]
    fn his_small_life_goes_by_the_clock() {
        let (mut mind, texts) = (Mind::default(), Texts::from(&json!({ "language": "en", "catalog": {} })));
        // (his dice are thrown from this number on, not from the clock's: which little thing he does when is then the
        // same in every run. Thrown from the clock, a daydream once fell on six o'clock and his evening stretch was
        // not seen: the test failed on GitHub on 2026-12-25 and nowhere else.)
        mind.seed = 20_270_303;
        // (a Wednesday, a quarter to twelve)
        mind.wall = Some(Wall { date: (2027, 3, 3), weekday: 3, hour: 11, minute: 45 });
        let mut now = 0.0;
        mind.tick(now, 11, &texts);
        assert!(mind.bubble.is_some(), "his greeting");
        // (the weekday's line waits behind the greeting, and comes when it has been said)
        let greeting = mind.bubble.as_ref().map(|bubble| bubble.text.clone());
        for _ in 0..40 {
            now += 0.5;
            mind.tick(now, 11, &texts);
        }
        assert!(mind.bubble.as_ref().map(|bubble| bubble.text.clone()) != greeting, "a second line has followed the greeting");
        // A minute on with nothing going on: something kind, with sparkles while he says it.
        let mut kind = 0;
        let mut seen = Vec::new();
        for (hour, minute) in [(11, 59), (12, 0), (12, 1), (12, 15), (12, 16), (18, 0), (18, 1)] {
            mind.wall = Some(Wall { date: (2027, 3, 3), weekday: 3, hour, minute });
            for _ in 0..140 {
                now += 0.5;
                // (somebody is there all the time)
                mind.activity(now);
                mind.tick(now, hour, &texts);
                if let Some(reaction) = mind.reacting().filter(|reaction| !seen.contains(reaction)) {
                    seen.push(reaction);
                }
                kind = kind.max(mind.stats.encouragements);
            }
        }
        assert!(kind >= 3, "kind words: {kind}");
        for wanted in ["stretch", "lunch", "evening"] {
            assert!(seen.contains(&wanted), "{wanted} is missing: {seen:?}");
        }
        assert_eq!(seen.iter().filter(|reaction| **reaction == "lunch").count(), 1);
        assert!(!mind.once("lunch") && !mind.once("evening"), "each once a day");
        let (day, done) = mind.done_today();
        assert!(day == "2027-3-3" && done.iter().any(|one| one == "lunch"), "{day} {done:?}");
        // Nobody there for ten minutes: his eyes get heavy. Somebody comes back: they open, and after a quarter
        // of an hour away he says welcome.
        mind.wall = Some(Wall { date: (2027, 3, 3), weekday: 3, hour: 20, minute: 10 });
        for step in 0..(17 * 60) {
            now += 1.0;
            mind.wall = Some(Wall { date: (2027, 3, 3), weekday: 3, hour: 20, minute: 10 + step / 60 });
            mind.tick(now, 20, &texts);
        }
        assert!(mind.classes().contains("is-drowsy") || mind.reacting().is_some() || mind.classes().contains("is-speaking"), "{}", mind.classes());
        // (wait until he is doing nothing, then come back)
        let mut welcomed = false;
        for _ in 0..600 {
            now += 0.5;
            mind.tick(now, 20, &texts);
            if mind.at_rest() {
                mind.activity(now);
                mind.tick(now, 20, &texts);
                welcomed = mind.reacting() == Some("welcomeBack");
                break;
            }
        }
        assert!(welcomed, "{}", mind.classes());
        assert!(!mind.classes().contains("is-drowsy"));
    }

    /// What he has said stays for up to a minute and goes with a click elsewhere, once it has been up for a
    /// second and a half; swirling the pointer over him makes him dizzy; his name is the secret word.
    #[test]
    fn a_click_elsewhere_takes_his_line_away_and_a_swirl_makes_him_dizzy() {
        let (mut mind, texts) = (Mind::default(), Texts::from(&json!({ "language": "en", "catalog": {} })));
        mind.tick(0.0, 12, &texts);
        mind.without_small_life();
        mind.tick(20.0, 12, &texts);
        mind.touch("face");
        mind.tick(100.0, 12, &texts);
        assert!(mind.bubble.is_some());
        // (half a second after it came: it stays another second)
        mind.pressed_elsewhere((40.0, 20.0), 100.5);
        mind.tick(100.6, 12, &texts);
        assert!(mind.bubble.is_some() && mind.classes().contains("did-notice"));
        mind.tick(101.6, 12, &texts);
        assert!(mind.bubble.is_none());
        // (he looks where the click was, for a little while)
        assert_eq!(mind.glance(), Some((40.0, 20.0)));
        mind.tick(140.0, 12, &texts);
        assert_eq!(mind.glance(), None);
        // The pointer to and fro over him, a dozen turns within a second and a half.
        for turn in 0..14 {
            mind.stroke(if turn % 2 == 0 { 100.0 } else { 160.0 }, 140.0 + turn as f64 * 0.08);
        }
        mind.tick(141.5, 12, &texts);
        assert!(mind.classes().contains("react-dizzy"), "{}", mind.classes());
        mind.tick(200.0, 12, &texts);
        mind.typed("oh herb", 1.0);
        mind.typed("ert", 1.2);
        mind.tick(200.1, 12, &texts);
        assert!(mind.classes().contains("react-party"), "{}", mind.classes());
    }

    /// A long burst of typing gets a cheer; an update on its way is announced once; and the unlock is thanked for.
    #[test]
    fn he_cheers_typing_tells_of_an_update_and_thanks_for_the_unlock() {
        let (mut mind, texts) = (Mind::default(), Texts::from(&json!({ "language": "en", "catalog": {} })));
        mind.tick(0.0, 12, &texts);
        mind.without_small_life();
        mind.tick(100.0, 12, &texts);
        // (thirty letters, a pause, thirty more: no burst of forty)
        for letter in 0..30 {
            mind.typed("a", 100.0 + f64::from(letter) * 0.1);
        }
        for letter in 0..30 {
            mind.typed("a", 110.0 + f64::from(letter) * 0.1);
        }
        mind.tick(114.0, 12, &texts);
        assert!(!mind.classes().contains("react-typing"), "{}", mind.classes());
        for letter in 0..45 {
            mind.typed("a", 120.0 + f64::from(letter) * 0.1);
        }
        mind.tick(125.0, 12, &texts);
        assert!(mind.classes().contains("react-typing"), "{}", mind.classes());
        // An update is being fetched: he says so, and not again when it is there.
        mind.tick(300.0, 12, &texts);
        let account = json!({ "accountId": "a", "health": "healthy", "signedIn": true, "proUnlocked": false });
        mind.feed(&json!({ "accounts": [account], "update": { "status": "downloading", "version": "2.0.1" } }));
        mind.tick(300.1, 12, &texts);
        assert!(mind.classes().contains("react-updateAvailable"), "{}", mind.classes());
        mind.tick(400.0, 12, &texts);
        mind.feed(&json!({ "accounts": [account], "update": { "status": "downloaded", "version": "2.0.1" } }));
        mind.tick(400.1, 12, &texts);
        assert!(!mind.classes().contains("react-updateAvailable"), "{}", mind.classes());
        // The Pro Version is unlocked.
        let mut unlocked = account.clone();
        unlocked["proUnlocked"] = json!(true);
        mind.feed(&json!({ "accounts": [unlocked] }));
        mind.tick(400.2, 12, &texts);
        assert!(mind.classes().contains("react-thanks"), "{}", mind.classes());
    }

    /// His speech bubble stays while the pointer rests on it, past the time it lingers by itself; when the pointer
    /// has left it goes; and a click on it takes it away at once.
    #[test]
    fn the_pointer_holds_his_bubble_and_a_click_takes_it_away() {
        let (mut mind, texts) = (Mind::default(), Texts::from(&json!({ "language": "en", "catalog": {} })));
        mind.tick(0.0, 12, &texts);
        mind.without_small_life();
        // (what he says when the window opens, and what waits behind it, has had its time)
        for second in 1..200 {
            mind.tick(f64::from(second), 12, &texts);
        }
        mind.tick(200.0, 12, &texts);
        mind.touch("face");
        mind.tick(200.1, 12, &texts);
        let said = mind.bubble.as_ref().map(|said| said.text.clone()).expect("a line");
        // (its time is over: it has been said, and it has lingered)
        if let Some(bubble) = &mut mind.bubble {
            (bubble.read, bubble.until) = (200.2, 200.3);
        }
        for tenth in 0..20 {
            let now = 200.4 + f64::from(tenth) * 0.1;
            mind.hold_bubble(now);
            mind.tick(now, 12, &texts);
        }
        assert_eq!(mind.bubble.as_ref().map(|said| said.text.clone()), Some(said), "its time is over, and it is still there");
        assert!(mind.held());
        mind.tick(203.0, 12, &texts);
        assert!(mind.bubble.is_none() && !mind.held(), "the pointer has left: it goes");
        mind.touch("face");
        mind.tick(600.0, 12, &texts);
        assert!(mind.bubble.is_some());
        mind.hold_bubble(600.1);
        mind.dismiss_bubble();
        mind.tick(600.1, 12, &texts);
        assert!(mind.bubble.is_none());
    }

    /// He blinks at no fixed pace, every two to five seconds, more often with the pointer on him; and when
    /// nothing else is going on his eyes wander, a second or two at a time, and not while the pointer moves.
    #[test]
    fn he_blinks_now_and_then_and_his_eyes_wander() {
        let (mut mind, texts) = (Mind::default(), Texts::from(&json!({ "language": "en", "catalog": {} })));
        mind.tick(0.0, 12, &texts);
        mind.without_small_life();
        (mind.next_blink, mind.next_wander) = (None, None);
        let (mut blinks, mut last, mut gaps, mut glances, mut looked) = (0, 0.0, Vec::new(), 0, false);
        for tenth in 1..3000 {
            let now = 300.0 + f64::from(tenth) * 0.1;
            mind.tick(now, 12, &texts);
            if mind.since_blink() < 0.05 {
                if blinks > 0 {
                    gaps.push(now - last);
                }
                (blinks, last) = (blinks + 1, now);
            }
            let looks = mind.looks_at.is_some_and(|(_, until)| now < until);
            if looks && !looked {
                glances += 1;
            }
            looked = looks;
        }
        assert!(blinks > 60 && blinks < 170, "{blinks} blinks in five minutes");
        assert!(gaps.iter().all(|gap| (1.7..5.4).contains(gap)), "{gaps:?}");
        assert!(gaps.iter().any(|gap| *gap < 3.0) && gaps.iter().any(|gap| *gap > 4.0), "no two alike");
        assert!(glances > 25 && glances < 90, "{glances} glances in five minutes");
        // (while the pointer moves, his eyes are on it: they do not wander)
        mind.looks_at = None;
        for tenth in 1..600 {
            let now = 700.0 + f64::from(tenth) * 0.1;
            mind.pointer_moves(now);
            mind.tick(now, 12, &texts);
            assert!(mind.looks_at.is_none_or(|(_, until)| now >= until), "at {now}");
        }
        // (asleep he does not blink)
        mind.mood = State::Asleep;
        let before = mind.blinked;
        for second in 0..60 {
            mind.tick(800.0 + f64::from(second), 12, &texts);
        }
        assert_eq!(mind.blinked, before);
    }

    #[test]
    fn a_card_s_own_mood_makes_room_for_his() {
        assert_eq!(without_mood("is-idle is-night sky-dark season-winter"), "is-night sky-dark season-winter");
    }
}
