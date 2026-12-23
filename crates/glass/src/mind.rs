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
//! Not here yet, of what his own code does in the simple window: his small life between events (stretching,
//! coffee, looking around), what he says about his garden by himself, the person's name in his lines, how
//! talkative he is set to be, and the statistics. (What flies and falls across his card: world.rs.)

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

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
    /// A reaction with one of his lines under another key than its own, or for another time than its own.
    ReactFor(&'static str, Option<String>, Option<f64>),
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
    /// When it was begun and when it goes, in the window's seconds.
    pub since: f64,
    pub until: f64,
}

impl Bubble {
    /// As much of it as is typed by now: a letter every sixtieth of a second, as in the simple window.
    pub fn typed(&self, now: f64) -> String {
        let letters = ((now - self.since) * 60.0).max(1.0) as usize;
        self.text.chars().take(letters).collect()
    }
}

pub struct Mind {
    heard: Rc<Heard>,
    events: Bridge<Ear>,
    mood: State,
    /// The reaction that plays, and when it is over.
    reaction: Option<(&'static Reaction, f64)>,
    pub bubble: Option<Bubble>,
    /// His lines, each list shuffled and dealt out one by one, so that none comes twice in a row.
    bags: HashMap<String, Vec<&'static str>>,
    greeted: bool,
    seed: u64,
    /// Since when the pointer rests on him, and whether he has become shy of it already.
    hovered: Option<(f64, bool)>,
    /// What he has done today that he does once a day: the day, and the things.
    once: (String, std::collections::HashSet<String>),
}

impl Default for Mind {
    fn default() -> Mind {
        let heard = Rc::new(Heard::default());
        let seed = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(1) as u64 | 1;
        Mind { events: Bridge::with_clock(Ear(heard.clone()), Now), heard, mood: State::Idle, reaction: None, bubble: None, bags: HashMap::new(), greeted: false, seed, hovered: None, once: (String::new(), std::collections::HashSet::new()) }
    }
}

/// How long a line stays: longer for a longer one (mod.rs: `bubble_duration`), in seconds.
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
        // (he knows no name here yet: ", {name}" goes, a bare {name} is "you")
        let mut text = texts.t(english).replace(", {name}", "").replace("{name}", "you");
        for (name, value) in blanks {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        text
    }

    fn say(&mut self, text: String, now: f64, stays_for: Option<f64>) {
        if text.is_empty() {
            self.bubble = None;
        } else {
            let until = now + stays_for.unwrap_or_else(|| stays(&text));
            self.bubble = Some(Bubble { text, since: now, until });
        }
    }

    fn react(&mut self, name: &str, now: f64, texts: &Texts) {
        self.react_with(name, None, now, texts);
    }

    /// The time of day as he reads it off the sun: hours and minutes.
    fn clock() -> String {
        chrono::Local::now().format("%H:%M").to_string()
    }

    /// Nothing is going on with him: no reaction, no words, nobody's pointer on him. (mod.rs: `calm`)
    pub fn at_rest(&self) -> bool {
        self.reaction.is_none() && self.bubble.is_none() && self.hovered.is_none() && self.heard.asked.borrow().is_empty() && matches!(self.mood, State::Idle | State::Content | State::Curious)
    }

    /// May he say something nobody asked for right now? (Always, so far: how talkative he is and his quiet hours
    /// are not set here yet.)
    pub fn may_speak(&self) -> bool {
        true
    }

    /// True the first time it is asked on a day, and then not again that day.
    pub fn once(&mut self, key: &str) -> bool {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        if self.once.0 != today {
            self.once = (today, std::collections::HashSet::new());
        }
        self.once.1.insert(key.to_string())
    }

    /// The reaction that plays, by its name.
    pub fn reacting(&self) -> Option<&'static str> {
        self.reaction.map(|(reaction, _)| reaction.name)
    }

    /// One of his reactions, with a line of another key than its own (`says`) or for so many seconds (`lasts`).
    pub fn react_for(&mut self, name: &str, says: Option<&str>, lasts: Option<f64>) {
        if let Some(reaction) = reactions::reaction(name) {
            self.heard.asked.borrow_mut().push(Asked::ReactFor(reaction.name, says.map(str::to_string), lasts));
        }
    }

    /// A reaction, with words of somebody else's choosing instead of one of its own lines.
    fn react_with(&mut self, name: &str, says: Option<String>, now: f64, texts: &Texts) {
        self.react_lasting(name, says, None, now, texts);
    }

    fn react_lasting(&mut self, name: &str, says: Option<String>, for_seconds: Option<f64>, now: f64, texts: &Texts) {
        let Some(reaction) = reactions::reaction(name) else { return };
        if self.mood == State::Asleep {
            if reaction.wakes {
                self.mood = State::Idle;
            } else if !reaction.in_sleep {
                return;
            }
        }
        let count = if name == "bagPeek" { format!("{:.0}", self.heard.pending.get()) } else { "0".to_string() };
        let text = match says {
            Some(says) => says,
            None if reaction.quiet => String::new(),
            None => self.line(&format!("reactions.{name}"), &[("n", count)], texts),
        };
        let lasts = for_seconds.or(reaction.duration.map(|ms| ms / 1000.0)).unwrap_or_else(|| if text.is_empty() { 3.2 } else { stays(&text) });
        self.reaction = Some((reaction, now + lasts));
        self.say(text, now, Some(lasts));
    }

    /// The app's state, whenever it arrives: what has happened since the last one makes him react.
    pub fn feed(&mut self, state: &Json) {
        self.events.update(facts_from_bridge_state(state));
    }

    /// He is calmed: the reaction that plays is over at once, and so is what he was saying with it. True if one
    /// was playing.
    pub fn calm(&mut self) -> bool {
        let was = self.reaction.take().is_some();
        if was {
            self.bubble = None;
        }
        was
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

    /// One of his reactions, by its name (nothing, if he knows none of that name).
    pub fn play(&mut self, name: &str) {
        if let Some(reaction) = reactions::reaction(name) {
            self.heard.asked.borrow_mut().push(Asked::React(reaction.name));
        }
    }

    /// Once a frame: what was asked of him is done, and what is over ends. `hour`: the hour of the day, for his
    /// greeting.
    pub fn tick(&mut self, now: f64, hour: u32, texts: &Texts) {
        if self.reaction.is_some_and(|(_, until)| now >= until) {
            self.reaction = None;
        }
        if self.bubble.as_ref().is_some_and(|bubble| now >= bubble.until) {
            self.bubble = None;
        }
        if !self.greeted && !texts.language.is_empty() {
            // (when the window opens, as in the simple one)
            self.greeted = true;
            // (not at night: he does not speak up between nine in the evening and six in the morning)
            if self.mood != State::Asleep && (6..21).contains(&hour) {
                let key = match hour {
                    5..=10 => "greetingMorning",
                    11..=16 => "greetingAfternoon",
                    17..=21 => "greetingEvening",
                    _ => "greetingNight",
                };
                let line = self.line(key, &[], texts);
                self.say(line, now, None);
            }
        }
        // (five seconds under the pointer with nothing else going on: he gets shy, once)
        if let Some((since, false)) = self.hovered
            && now - since >= 5.0
            && self.reaction.is_none()
            && self.bubble.is_none()
            && matches!(self.mood, State::Idle | State::Content | State::Curious)
        {
            self.hovered = Some((since, true));
            self.react("shy", now, texts);
        }
        let asked: Vec<Asked> = self.heard.asked.borrow_mut().drain(..).collect();
        for one in asked {
            match one {
                Asked::React(name) => self.react(name, now, texts),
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
                        let says = self.line(&format!("tell.{thing}"), &[("n", if thing == "sun" { Mind::clock() } else { String::new() })], texts);
                        if says.is_empty() { self.react("poke", now, texts) } else { self.react_with("tell", Some(says), now, texts) }
                    }
                }
                Asked::ReactFor(name, key, lasts) => {
                    let says = key.map(|key| self.line(&key, &[], texts));
                    // (a line that was asked for and is not there: nothing happens, as in the simple window)
                    if says.as_ref().is_none_or(|says| !says.is_empty()) {
                        self.react_lasting(name, says, lasts, now, texts);
                    }
                }
                Asked::PetEnds => {
                    if self.reaction.is_some_and(|(reaction, _)| reaction.name == "pet") {
                        self.reaction = None;
                        self.bubble = None;
                    }
                }
                Asked::Mood(mood, quiet) => {
                    let before = std::mem::replace(&mut self.mood, mood);
                    self.reaction = None;
                    if mood == State::Asleep {
                        self.bubble = None;
                    } else if !quiet && mood != before && matches!(mood, State::Worried | State::Content) {
                        let line = self.line(mood.name(), &[], texts);
                        self.say(line, now, None);
                    }
                }
            }
        }
    }

    /// The words his drawing wears at the moment: his mood or the face of the reaction that plays, its prop and
    /// its motion, and whether something waits in his bag, whether he is busy, whether he speaks.
    /// Where the reaction that plays turns his eyes, if it turns them: a point in his own drawing.
    pub fn glance(&self) -> Option<(f32, f32)> {
        self.reaction.and_then(|(reaction, _)| reaction.gaze).map(|[x, y]| (x as f32, y as f32))
    }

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
        if self.bubble.is_some() && self.mood != State::Asleep {
            classes.push("is-speaking".into());
        }
        if self.hovered.is_some() {
            classes.push("is-hovered".into());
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
        mind.tick(0.0, 12, &texts);
        // (his greeting, at noon)
        assert!(mind.bubble.as_ref().is_some_and(|bubble| !bubble.text.is_empty()) && mind.classes().contains("is-speaking"));
        mind.feed(&account(json!({ "health": "error" })));
        mind.tick(20.0, 12, &texts);
        assert!(mind.classes().contains("is-worried"), "{}", mind.classes());
        let worried = mind.bubble.as_ref().expect("he says he is worried");
        // (one of his lines for it, whichever was drawn; where a line has room for a name, it is filled as he fills it)
        let filled = |line: &str| line.replace(", {name}", "").replace("{name}", "you");
        assert!(matches!(texts::lookup("worried"), Some(Entry::Many(lines)) if lines.iter().any(|line| filled(line) == worried.text)), "{}", worried.text);
        // it is typed letter by letter, and gone after its time
        assert_eq!(worried.typed(20.05).chars().count(), 3);
        assert!(worried.until > 23.0);
        mind.tick(40.0, 12, &texts);
        assert!(mind.bubble.is_none());
        mind.feed(&account(json!({ "lastSuccessfulSyncAt": 2000 })));
        mind.tick(41.0, 12, &texts);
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
        after(&mut mind, 30.0);
        for (part, reaction) in [("nose", "boop"), ("ear", "earTickle"), ("horn", "hornTap"), ("bag", "bagPeek"), ("tail", "tailPull"), ("belly", "belly"), ("face", "poke"), ("anything", "poke")] {
            mind.touch(part);
            after(&mut mind, 0.1);
            assert!(mind.classes().contains(&format!("react-{reaction}")), "{part}: {}", mind.classes());
            after(&mut mind, 30.0);
            assert_eq!(mind.classes(), "is-idle", "after {part}");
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
        mind.touch("face");
        mind.tick(1.0, 12, &texts);
        let poke = reactions::reaction("poke").expect("he knows a poke");
        assert!(poke.classes().iter().all(|class| mind.classes().contains(class.as_str())), "{}", mind.classes());
        assert!(!mind.classes().contains("is-idle"));
        mind.tick(30.0, 12, &texts);
        assert_eq!(mind.classes(), "is-idle");
    }

    #[test]
    fn a_card_s_own_mood_makes_room_for_his() {
        assert_eq!(without_mood("is-idle is-night sky-dark season-winter"), "is-night sky-dark season-winter");
    }
}
