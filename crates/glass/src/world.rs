//! What comes and goes around Herbert by itself, in the window of glass: snow, petals and leaves that fall, bees,
//! butterflies, swallows, a stork, cranes, bats and dandelion seeds that fly by, a shooting star, a hedgehog that
//! trots through, and what falls from the trees and is fetched by the squirrel or eaten by him.
//!
//! How often each comes is the almanac's word (`almanac::air`), and what it looks like is the drawing's
//! (`nature_art`); both are the simple window's. What is written here anew is what the simple window's nature.rs
//! does with its page: every four seconds something may come by (`breathe`), each thing is put on his card for as
//! long as its way takes, and the longer stories (the squirrel's errand, the hedgehog that somebody caught) go
//! step by step. He takes part as there: he watches a butterfly, is amazed by a queen bee, makes a wish.

use std::sync::Arc;

use neutron_ui::herbert::almanac::{self, Butterfly, Head, Plant, Stage, Windfall};
use neutron_ui::herbert::nature_art::{self as art, Flight, Hedgehog};
use neutron_ui::herbert::sky;

use crate::herbert::{Moment, Part};
use crate::mind::Mind;

/// Every so often something may come by, in seconds.
const BREATH: f64 = 4.0;
/// Between two remarks of his about what is around him (a flower, the stars), in seconds.
const BETWEEN_REMARKS: f64 = 20.0 * 60.0;
/// At most so many bees and butterflies at once.
const ALOFT: usize = 3;
/// How fast the hedgehog trots, in his frame's units a second; and the two ends of its way: off his card at the
/// left, and its hole at the foot of the walnut tree at the right.
const HEDGEHOG_PACE: f64 = 20.0;
const OFF_THE_CARD: (f64, f64) = (-104.0, art::HEDGEHOG_HOLE);

/// Something on his card that is not part of the hour's standing garden.
pub struct Visitor {
    key: u64,
    pub part: Arc<Part>,
    /// When it came and when it is taken away again, in the window's seconds (`None`: until somebody takes it).
    pub born: f64,
    until: Option<f64>,
    /// It is drawn behind him, not in front of him.
    pub behind: bool,
    /// It counts as one of the bees and butterflies in the air.
    aloft: bool,
}

/// What a longer story does next.
#[derive(Clone, Copy)]
enum Step {
    /// What fell has landed: it lies there now.
    Landed { kind: Windfall, x: f64 },
    /// It has lain there a while: he eats it, or the squirrel comes down its tree for it.
    Fetch { kind: Windfall, x: f64, lying: u64 },
    /// The squirrel is down the trunk: it runs over.
    Comes { kind: Windfall, x: f64, lying: u64, climbing: u64 },
    /// The squirrel is there: it takes it and runs to its seat.
    Taken { kind: Windfall, x: f64, lying: u64, coming: u64 },
    /// It is at its seat, and sits down to chew.
    Seated { kind: Windfall, going: u64 },
    /// It has sat long enough: to the trunk with it.
    Leaves { kind: Windfall, sitting: u64 },
    /// And up the trunk, into its hole.
    Up { kind: Windfall, running: u64 },
    /// A hedgehog that nobody caught has left the card.
    HogLeft { key: u64 },
    /// Somebody caught it: he puts a nut down for it.
    HogNut { caught: f64, rolled: u64 },
    /// It uncurls and comes for the nut.
    HogComes { caught: f64, rolled: u64, nut: u64, nut_at: f64 },
    /// It has the nut and stands a moment with it.
    HogHasNut { coming: u64, nut: u64, stop: f64 },
    /// It runs home with it.
    HogRunsHome { happy: u64, stop: f64 },
    HogGone,
}

/// The hedgehog on his card: its way (from where to where, since when, in how many seconds), by which it is known
/// where it is when somebody catches it.
struct Hog {
    key: u64,
    way: (f64, f64),
    since: f64,
    seconds: f64,
    caught: bool,
}

pub struct World {
    pub visitors: Vec<Visitor>,
    steps: Vec<(f64, Step)>,
    next_breath: f64,
    next_key: u64,
    seed: u64,
    squirrel_busy: bool,
    hedgehog: Option<Hog>,
    last_watch: f64,
    /// What he watches on its way: the reaction it started, the flight, and when it began.
    watching: Option<(&'static str, Flight, f64)>,
    /// A place in his drawing he looks at for a while (where something fell, where the hedgehog is), and until when.
    looking: Option<((f64, f64), f64)>,
    /// The moment and the words his card had when the world last drew something: what comes by is drawn for them.
    drawn_for: Option<(Moment, bool)>,
    /// When he last remarked on what is around him; and the minute that was last looked at.
    last_remark: Option<f64>,
    last_minute: Option<u32>,
    /// The feasts he has greeted for (kept by the window, so that an evening's greeting is not said again next
    /// morning), and whether one was added since somebody last asked.
    pub greeted: Vec<String>,
    pub greeted_changed: bool,
    /// The eggs of the Easter days: the day they were found on and which of them were (kept by the window as
    /// well); and those that lie on his card, each with its thing's key.
    pub found: (String, Vec<u32>),
    eggs: Vec<(u32, u64)>,
    /// The egg the pointer is on, which wobbled when the pointer came.
    wobbling: Option<u32>,
}

impl Default for World {
    fn default() -> World {
        let seed = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(7) as u64 | 1;
        World { visitors: Vec::new(), steps: Vec::new(), next_breath: 0.0, next_key: 1, seed, squirrel_busy: false, hedgehog: None, last_watch: -1e9, watching: None, looking: None, drawn_for: None, last_remark: None, last_minute: None, greeted: Vec::new(), greeted_changed: false, found: (String::new(), Vec::new()), eggs: Vec::new(), wobbling: None }
    }
}

impl World {
    /// A number from 0 up to (not including) 1: any will do, as long as it is not the same every time.
    fn random(&mut self) -> f64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 11) as f64 / (1u64 << 53) as f64
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + self.random() * (high - low)
    }

    /// A flight from one side to the other. (nature.rs: `flight`)
    fn flight(&mut self, low: f64, high: f64, seconds: (f64, f64), bob: (f64, f64), size: f64) -> Flight {
        let rightwards = self.random() < 0.5;
        let y = self.between(low, high);
        Flight {
            from: if rightwards { -14.0 } else { 214.0 },
            to: if rightwards { 214.0 } else { -14.0 },
            y,
            y2: (y + self.between(-28.0, 28.0)).clamp(low, high),
            seconds: self.between(seconds.0, seconds.1),
            bob: bob.0,
            bob_seconds: bob.1,
            size: size * self.between(0.9, 1.1),
        }
    }

    /// Puts something on his card: for `seconds`, or until it is taken away. Gives back what it is known by.
    fn put(&mut self, markup: &str, behind: bool, now: f64, seconds: Option<f64>, aloft: bool) -> u64 {
        let key = self.next_key;
        self.next_key += 1;
        let Some((moment, dark)) = &self.drawn_for else { return key };
        let classes = if *dark { "has-nature is-idle is-night sky-dark" } else { "has-nature is-idle" };
        let layer = art::layer(if behind { "back" } else { "front" }, &format!(r#"<g class="hn-static"></g><g class="hn-moving">{markup}</g>"#));
        if let Ok(part) = crate::herbert::part(moment, classes, &layer) {
            self.visitors.push(Visitor { key, part: Arc::new(part), born: now, until: seconds.map(|seconds| now + seconds + 0.3), behind, aloft });
        }
        key
    }

    /// From Maundy Thursday to Easter Monday six eggs lie on his card, badly hidden, three of them behind him and
    /// his rainbow. They are laid out again whenever his card is drawn anew, and yesterday's finds are forgotten.
    /// (nature.rs: `eggs` of the scene)
    fn lay_eggs(&mut self, now: f64, moment: &Moment) {
        let date = almanac::Date::new(moment.date.0, moment.date.1, moment.date.2);
        if !almanac::occasions(date, moment.hour).iter().any(|occasion| occasion.eggs) {
            for (_, key) in std::mem::take(&mut self.eggs) {
                self.take(key);
            }
            return;
        }
        let day = format!("{}-{}-{}", moment.date.0, moment.date.1, moment.date.2);
        if self.found.0 != day {
            self.found = (day, Vec::new());
        }
        let visitors = &self.visitors;
        self.eggs.retain(|(_, key)| visitors.iter().any(|visitor| visitor.key == *key));
        for index in 0..art::EGG_PLACES.len() as u32 {
            if !self.eggs.iter().any(|(egg, _)| *egg == index) {
                // (one that was found before lies there as found, without its hop)
                self.lay_egg(index, now, false, false);
            }
        }
    }

    fn lay_egg(&mut self, index: u32, now: f64, just_found: bool, wobbles: bool) {
        let (x, y, behind, tilt) = art::EGG_PLACES[index as usize];
        let mut egg = art::egg(index);
        if self.found.1.contains(&index) {
            egg = egg.replacen("hn-egg\"", "hn-egg is-found\"", 1);
        } else if wobbles {
            egg = egg.replacen("hn-egg\"", "hn-egg is-wobbling\"", 1);
        }
        let key = self.put(&format!(r#"<g transform="translate({x} {y}) rotate({tilt})">{egg}</g>"#), behind, now, None, false);
        if !just_found && !wobbles && let Some(laid) = self.visitors.iter_mut().find(|visitor| visitor.key == key) {
            laid.born = now - 60.0;
        }
        self.eggs.retain(|(egg, _)| *egg != index);
        self.eggs.push((index, key));
    }

    /// The egg that lies at a place of his card and has not been found yet.
    fn egg_at(&self, at: (f64, f64)) -> Option<u32> {
        if self.eggs.is_empty() {
            return None;
        }
        art::EGG_PLACES.iter().enumerate().find(|(index, (x, y, _, _))| !self.found.1.contains(&(*index as u32)) && (at.0 - x).hypot(at.1 - (y - 5.5)) <= 7.5).map(|(index, _)| index as u32)
    }

    /// The pointer is at a place of his card (or nowhere on it): an egg it comes onto wobbles, twice to and fro.
    /// Says whether it is on an egg. (nature.css: `.hn-egg:hover`)
    pub fn point_at(&mut self, at: Option<(f64, f64)>, now: f64) -> bool {
        let egg = at.and_then(|at| self.egg_at(at));
        if egg != self.wobbling {
            self.wobbling = egg;
            if let Some(index) = egg {
                if let Some((_, key)) = self.eggs.iter().find(|(laid, _)| *laid == index).copied() {
                    self.take(key);
                }
                self.lay_egg(index, now, false, true);
            }
        }
        egg.is_some()
    }

    /// A click on his card at a place, in his drawing's units: an egg, if one lies there that was not found yet.
    /// It hops and gets a golden rim, and he counts; with the sixth he celebrates. Says whether there was one.
    /// (nature.rs: `clicked`)
    pub fn find_egg(&mut self, at: (f64, f64), now: f64, mind: &mut Mind) -> bool {
        if self.eggs.is_empty() {
            return false;
        }
        let Some(index) = self.egg_at(at).map(|index| index as usize) else { return false };
        self.wobbling = None;
        self.found.1.push(index as u32);
        if let Some((_, key)) = self.eggs.iter().find(|(egg, _)| *egg == index as u32).copied() {
            self.take(key);
        }
        self.lay_egg(index as u32, now, true, false);
        let count = self.found.1.len();
        mind.react_counting(if count >= art::EGG_PLACES.len() { "eggsAll" } else { "eggFound" }, None, count as u32);
        self.greeted_changed = true; // (the window writes down what it keeps)
        true
    }

    fn take(&mut self, key: u64) {
        self.visitors.retain(|visitor| visitor.key != key);
    }

    fn later(&mut self, now: f64, seconds: f64, step: Step) {
        self.steps.push((now + seconds, step));
    }

    /// Where he looks because of what comes by, in his drawing's units: at what he watches on its way, or at a
    /// place something happened at. Only while the reaction it belongs to plays.
    pub fn glance(&self, now: f64, reacting: Option<&'static str>) -> Option<(f32, f32)> {
        if let Some((reaction, flight, since)) = &self.watching
            && reacting == Some(*reaction)
            && now - since < flight.seconds
        {
            let (x, y) = flight.at(now - since);
            return Some((x.clamp(4.0, 196.0) as f32, y as f32));
        }
        self.looking.filter(|(_, until)| now < *until).map(|((x, y), _)| (x as f32, y as f32))
    }

    /// Once a frame: what is over is taken away, the stories go on, and every four seconds something may come by.
    /// `dark`: the stars are out. Nothing comes while his card is not shown (`moment` is the card's).
    pub fn tick(&mut self, now: f64, moment: &Moment, dark: bool, mind: &mut Mind) {
        // (what comes by is drawn for the hour and the card's width: the minutes, by which only the sun goes on,
        // change nothing of it)
        let moment = &Moment { minute: 0, ..moment.clone() };
        if self.drawn_for.as_ref().is_none_or(|(drawn, was_dark)| drawn != moment || *was_dark != dark) {
            // (another hour, or the card has another width: what stands on it was drawn for the old one)
            let fresh = self.drawn_for.is_none();
            self.drawn_for = Some((moment.clone(), dark));
            if !fresh {
                self.visitors.retain(|visitor| visitor.until.is_some());
            }
        }
        self.visitors.retain(|visitor| visitor.until.is_none_or(|until| now < until));
        self.lay_eggs(now, moment);
        let due: Vec<Step> = self.steps.iter().filter(|(at, _)| now >= *at).map(|(_, step)| *step).collect();
        self.steps.retain(|(at, _)| now < *at);
        for step in due {
            self.step(step, now, mind);
        }
        // Once a minute he may say something about what the day brings and what stands around him.
        let minute = (now / 60.0) as u32;
        if self.last_minute != Some(minute) {
            let first = self.last_minute.is_none();
            self.last_minute = Some(minute);
            // (the first remark a minute and a half after he appears, not twenty)
            self.last_remark.get_or_insert(now - BETWEEN_REMARKS + 90.0);
            if !first {
                self.speak(now, moment, dark, mind);
            }
        }
        if now >= self.next_breath {
            // (the first breath a little after the window opens, not with it)
            let first = self.next_breath == 0.0;
            self.next_breath = now + BREATH;
            if !first {
                self.breathe(now, moment, dark, mind);
            }
        }
    }

    /// Every four seconds: what may come by now. (nature.rs: `breathe`)
    fn breathe(&mut self, now: f64, moment: &Moment, dark: bool, mind: &mut Mind) {
        let air = almanac::air(almanac::Date::new(moment.date.0, moment.date.1, moment.date.2), moment.hour);
        let may_remark = |mind: &Mind| mind.at_rest() && mind.may_speak();
        macro_rules! chance {
            ($a_minute:expr) => {
                self.random() < $a_minute * BREATH / 60.0
            };
        }
        macro_rules! some {
            ($a_minute:expr) => {{
                let expected: f64 = $a_minute * BREATH / 60.0;
                expected.floor() as u32 + u32::from(self.random() < expected.fract())
            }};
        }
        for _ in 0..some!(air.snow.falling) {
            let behind = self.random() < 0.45;
            // (from the top of his card)
            let seconds = self.between(7.0, 12.0) * 1.4;
            let (kind, x, drift, swing, size) = ((self.random() * 3.0) as u32, self.between(-4.0, 204.0), self.between(-12.0, 16.0), self.between(2.0, 3.4), self.between(0.7, 1.3));
            let flake = art::faller(&art::telling("snow", 0.0, &art::flake(kind)), x, drift, seconds, swing, size, if behind { 158.0 } else { 164.0 }, "");
            self.put(&flake, behind, now, Some(seconds), false);
        }
        for _ in 0..some!(air.petals) {
            // (from the branch, which comes down from the card's left edge to a little into his frame)
            let x = self.between(-84.0, 6.0);
            let seconds = self.between(5.0, 8.0);
            let (drift, swing, size) = (self.between(4.0, 30.0), self.between(1.2, 2.0), self.between(0.8, 1.2));
            self.put(&art::falling_petal(x, -15.0 + (x + 84.0) * 0.3, drift, seconds, swing, size), false, now, Some(seconds), false);
        }
        for _ in 0..some!(air.leaves) {
            let seconds = self.between(7.0, 11.0) * 1.4;
            let (kind, x, drift, swing, size) = ((self.random() * 15.0) as u32, self.between(0.0, 200.0), self.between(-26.0, 26.0), self.between(1.4, 2.2), self.between(0.8, 1.1));
            self.put(&art::faller(&art::telling("leaf", 0.0, &art::leaf(kind)), x, drift, seconds, swing, size, 163.0, ""), false, now, Some(seconds), false);
            if may_remark(mind) && self.random() < 0.3 && mind.once("leaves") {
                mind.react_for("leaves", None, None);
            }
        }
        let free = self.visitors.iter().filter(|visitor| visitor.aloft).count() < ALOFT;
        if free && chance!(air.bees) {
            let queen = self.random() < air.queen;
            let flight = if queen { self.flight(56.0, 120.0, (12.0, 15.0), (3.0, 0.9), art::BEE * 1.25) } else { self.flight(44.0, 132.0, (6.0, 10.0), (3.0, 0.5), art::BEE) };
            self.put(&art::flier(&art::telling(if queen { "queenBee" } else { "bee" }, 5.0, &art::bee(queen)), &flight, ""), false, now, Some(flight.seconds), true);
            if queen && may_remark(mind) {
                mind.react_for("queenBee", None, Some(flight.seconds));
                self.watching = Some(("queenBee", flight, now));
            }
        }
        if free && !air.butterflies.is_empty() && chance!(air.butterfly_rate) {
            let kind: Butterfly = air.butterflies[(self.random() * air.butterflies.len() as f64) as usize % air.butterflies.len()];
            let flight = self.flight(34.0, 124.0, (9.0, 15.0), (6.0, 1.3), art::BUTTERFLY);
            self.put(&art::flier(&art::telling(art::butterfly_thing(kind), 5.0, &art::butterfly(kind)), &flight, ""), false, now, Some(flight.seconds), true);
            if may_remark(mind) && self.random() < 0.3 && now - self.last_watch > 180.0 {
                self.last_watch = now;
                mind.react_for("butterfly", None, Some(flight.seconds.min(9.0)));
                self.watching = Some(("butterfly", flight, now));
            }
        }
        if chance!(air.swallows) {
            // (one, or two after each other; fast, high and low)
            for late in 0..=u32::from(self.random() < 0.4) {
                let flight = self.flight(-36.0, 96.0, (3.6, 5.6), (9.0, 1.1), 1.0);
                let markup = art::flier(&art::telling("swallow", 7.0, &art::swallow()), &flight, "").replacen("--dur:", &format!("animation-delay:{}ms;--dur:", late * 700), 1);
                self.put(&markup, false, now, Some(flight.seconds + 0.7), false);
            }
            if may_remark(mind) && self.random() < 0.3 && mind.once("swallows") {
                mind.react_for("swallows", None, None);
            }
        }
        if chance!(air.storks) {
            let flight = Flight { y2: -20.0, ..self.flight(-34.0, 12.0, (18.0, 24.0), (2.0, 2.6), 1.0) };
            self.put(&art::flier(&art::telling("stork", 6.0, &art::stork()), &flight, ""), true, now, Some(flight.seconds), false);
            if may_remark(mind) && mind.once("stork") {
                mind.react_for("stork", None, Some(8.0));
                self.watching = Some(("stork", flight, now));
            }
        }
        if chance!(air.cranes) {
            let flight = Flight { bob: 1.0, bob_seconds: 3.0, ..self.flight(-40.0, 10.0, (24.0, 30.0), (1.0, 3.0), 1.0) };
            let flight = Flight { from: flight.from * 3.0 - if flight.from < 0.0 { 0.0 } else { 400.0 }, y2: flight.y, ..flight };
            self.put(&art::flier(&art::telling("cranes", 10.0, &art::cranes()), &flight, ""), true, now, Some(flight.seconds), false);
        }
        if chance!(air.bats) {
            let flight = self.flight(-40.0, 80.0, (4.0, 7.0), (7.0, 0.7), 1.0);
            self.put(&art::flier(&art::telling("bat", 7.0, &art::bat()), &flight, ""), true, now, Some(flight.seconds), false);
        }
        for _ in 0..some!(air.seeds) {
            let flight = Flight { bob_seconds: 2.6, ..self.flight(10.0, 110.0, (14.0, 22.0), (8.0, 2.6), 1.0) };
            self.put(&art::flier(&art::telling("seed", 4.0, &art::seed()), &flight, ""), false, now, Some(flight.seconds), false);
        }
        for (kind, a_minute) in &air.windfall {
            if chance!(*a_minute) && !self.squirrel_busy {
                self.drop_windfall(*kind, now, mind);
            }
        }
        if chance!(air.hedgehogs) && self.hedgehog.is_none() {
            self.trot_hedgehog(now);
        }
        // A shooting star: very rarely on any dark, dry night (one in three hours or so), and about one a minute
        // in the nights of the Perseids and the Geminids. It crosses the sky above him, and if he has the leisure
        // he makes a wish.
        if dark && air.rain == 0.0 && chance!(if air.shooting_stars { 1.0 } else { 1.0 / 200.0 }) {
            let (x, y) = (self.between(24.0, 176.0), self.between(-60.0, -12.0));
            let turn = if self.random() < 0.5 { self.between(16.0, 40.0) } else { self.between(140.0, 164.0) };
            self.put(&art::shooting_star(x, y, turn), true, now, Some(1.4), false);
            if may_remark(mind) {
                mind.react_for("stars", Some("reactions.wish"), None);
                self.looking = Some(((x, y), now + 2.5));
            }
        }
    }

    /// What he says by himself about the day and about what stands around him: a feast's greeting, his coffee
    /// break, the first snow, rain, an eclipse; and every twenty minutes at most one remark on the stars or on
    /// his garden, each thing once a day. (nature.rs: `speak`)
    fn speak(&mut self, now: f64, moment: &Moment, dark: bool, mind: &mut Mind) {
        if !mind.at_rest() || !mind.may_speak() {
            return;
        }
        let date = almanac::Date::new(moment.date.0, moment.date.1, moment.date.2);
        let (hour, minute) = (moment.hour, mind.minute());
        // A feast first.
        let token = |occasion: &almanac::Occasion| {
            if occasion.count > 0 {
                format!("{}:{}:{}", occasion.name, occasion.count, if date.month < 6 { date.year - 1 } else { date.year })
            } else {
                format!("{}:{}-{}-{}", occasion.name, date.year, date.month, date.day)
            }
        };
        let occasions = almanac::occasions(date, hour);
        if let Some(occasion) = occasions.iter().find(|occasion| occasion.greets && !self.greeted.contains(&token(occasion))) {
            self.greeted.push(token(occasion));
            let from = self.greeted.len().saturating_sub(40);
            self.greeted.drain(..from);
            self.greeted_changed = true;
            let key = format!("occasions.{}", occasion.name);
            if mind.knows(&key) {
                return mind.react_counting("feast", Some(&key), occasion.count);
            }
        }
        // His coffee break: in the late morning and in the afternoon, once each.
        let coffee = match (hour, minute) {
            (10, 30..) | (11, _) => Some("coffee-morning"),
            (15, _) => Some("coffee-afternoon"),
            _ => None,
        };
        if let Some(key) = coffee
            && mind.once(key)
        {
            return mind.react_for("coffeeBreak", None, None);
        }
        let air = almanac::air(date, hour);
        if air.snow.falling > 0.0 && mind.once("snow") {
            return mind.react_for("firstSnow", None, None);
        }
        if air.rain > 0.0 && mind.once("rain") {
            return mind.react_for("rain", None, None);
        }
        // (the sky of this hour, as his card has it: nature_art.rs, `still`)
        let days = (date.number() - 730_120) as f64 + (f64::from(hour) - moment.ahead - 12.0) / 24.0;
        let heaven = sky::heaven(days, moment.place.0, moment.place.1);
        // An eclipse does not wait for his next remark (the sun is gone for minutes only): the moon before the sun
        // by day, the Earth's shadow on the moon by night. Once a day each kind.
        if air.rain == 0.0 {
            let found = if let Some(bite) = heaven.bite.filter(|bite| bite.deep > 0.03 && heaven.sun.height > 1.0) {
                Some((if bite.whole && bite.size >= 1.0 { "totalEclipse" } else if bite.whole { "annularEclipse" } else { "solarEclipse" }, heaven.sun))
            } else {
                heaven.shadow.filter(|_| heaven.moon.height > 3.0 && dark).map(|shadow| (if shadow.whole { "bloodMoon" } else { "lunarEclipse" }, heaven.moon))
            };
            if let Some((key, stand)) = found
                && mind.knows(&format!("sky.{key}"))
                && mind.once(key)
            {
                self.last_remark = Some(now);
                mind.react_for("stars", Some(&format!("sky.{key}")), None);
                self.looking = Some((sky::spot(stand, heaven.latitude), now + 4.0));
                return;
            }
        }
        if self.last_remark.is_some_and(|last| now - last < BETWEEN_REMARKS) {
            return;
        }
        // Then what stands around him: the stars at night, else a flower that is out.
        macro_rules! remark {
            ($reaction:expr, $key:expr, $gaze:expr) => {{
                let key: String = $key;
                let known = mind.knows(&key);
                if known {
                    self.last_remark = Some(now);
                    mind.react_for($reaction, Some(&key), None);
                    let gaze: Option<(f64, f64)> = $gaze;
                    if let Some(at) = gaze {
                        self.looking = Some((at, now + 4.0));
                    }
                }
                known
            }};
        }
        if dark {
            // (a full moon first, when it stands in the sky)
            if heaven.lit > 0.97 && heaven.moon.height > 8.0 && mind.once("full-moon") {
                let (x, y) = sky::spot(heaven.moon, heaven.latitude);
                if remark!("stars", "sky.fullMoon".to_string(), Some((x, y.max(4.0)))) {
                    return;
                }
            }
            // (then a planet that is up, each once a night)
            if air.rain == 0.0 {
                for (planet, stand) in sky::PLANETS.iter().zip(heaven.planets) {
                    if let Some(stand) = stand
                        && mind.once(&format!("sky-{}", planet.name()))
                        && remark!("stars", format!("sky.{}", planet.name()), Some(sky::spot(stand, heaven.latitude)))
                    {
                        return;
                    }
                }
            }
            for (index, name) in sky::names(days, moment.place.0, moment.place.1).iter().enumerate() {
                if mind.once(&format!("sky-{name}")) && remark!("stars", format!("sky.{name}"), Some(sky::SPOTS[index.min(1)])) {
                    return;
                }
            }
            return;
        }
        if air.ladybirds && mind.once("ladybird") {
            self.last_remark = Some(now);
            return mind.react_for("ladybird", None, None);
        }
        let garden = almanac::garden(date);
        // He keeps his garden in shape. A round with the watering can, mornings and evenings when it is dry and
        // something grows:
        let grows = garden.flowers.iter().any(|one| !matches!(one.stage, Stage::Fading(_)));
        if grows && air.rain == 0.0 && matches!(hour, 7..=9 | 17..=19) && mind.once(if hour < 12 { "watering-morning" } else { "watering-evening" }) {
            self.last_remark = Some(now);
            return mind.react_for("tend", None, None);
        }
        // what he is picking these days (it lies in the crate beside him), and the flowers he cut for the vase:
        for plant in &garden.crate_of {
            if mind.once(&format!("harvest-{}", plant.name())) && remark!("bloom", format!("harvest.{}", plant.name()), Some((152.0, 150.0))) {
                return;
            }
        }
        if !garden.vase.is_empty() && mind.once("vase") && remark!("bloom", "garden.vase".to_string(), Some((57.0, 148.0))) {
            return;
        }
        // what is out or ripe (of the flowers, those beside him; what stands beyond his frame he leaves to be found):
        let beside: Vec<Plant> = garden.flowers.iter().take(3).chain(&garden.branch).chain(&garden.vine).chain(&garden.plums).filter(|one| one.bears()).map(|one| one.plant).chain(garden.small.iter().copied()).collect();
        for plant in beside {
            if mind.once(&format!("bloom-{}", plant.name())) && remark!("bloom", format!("blooms.{}", plant.name()), None) {
                return;
            }
        }
        // (mushrooms: wherever they have come up)
        if !garden.mushrooms.is_empty() && mind.once("bloom-mushroom") && remark!("bloom", "blooms.mushroom".to_string(), None) {
            return;
        }
        // his winter stock (it lies beyond his frame: a word about it tells where to look)
        if almanac::winter_stock(date) && mind.once("stock") && remark!("bloom", "garden.stock".to_string(), Some((0.0, 150.0))) {
            return;
        }
        // the wind is emptying one of the dandelion's clocks:
        let blowing = garden.flowers.iter().any(|one| one.plant == Plant::Dandelion && matches!(one.stage, Stage::Prime(through) if almanac::dandelion_heads(through).contains(&Head::Blowing)));
        if blowing && mind.once("dandelion-seeds") && remark!("bloom", "garden.seeds".to_string(), None) {
            return;
        }
        // and what is coming up, and what he has cut back:
        if garden.flowers.iter().any(|one| matches!(one.stage, Stage::Growing(grown) if grown < 0.5)) && mind.once("sprout") && remark!("bloom", "garden.sprout".to_string(), None) {
            return;
        }
        if garden.flowers.iter().any(|one| matches!(one.stage, Stage::Fading(_))) && mind.once("tidy") {
            remark!("bloom", "garden.tidy".to_string(), None);
        }
    }

    /// A hedgehog trots across his card, from one side to the other, and is gone, unless somebody catches it.
    fn trot_hedgehog(&mut self, now: f64) {
        let way = if self.random() < 0.5 { OFF_THE_CARD } else { (OFF_THE_CARD.1, OFF_THE_CARD.0) };
        self.trot_along(way, now);
    }

    fn trot_along(&mut self, way: (f64, f64), now: f64) {
        let seconds = (way.1 - way.0).abs() / HEDGEHOG_PACE;
        let key = self.put(&art::runner(&art::telling("hedgehog", 7.0, &art::hedgehog(Hedgehog::Trotting)), way.0, way.1, seconds), false, now, None, false);
        self.hedgehog = Some(Hog { key, way, since: now, seconds, caught: false });
        self.later(now, seconds + 0.3, Step::HogLeft { key });
    }

    /// Somebody caught the hedgehog (a click on it while it trots): it rolls up where it is. He offers it a nut,
    /// which he puts down at his side; it uncurls, fetches the nut, stands a moment with it, and runs home with
    /// it, to its hole at the foot of the walnut tree. Says whether there was one to catch. (nature.rs:
    /// `catch_hedgehog`)
    pub fn catch_hedgehog(&mut self, now: f64, mind: &mut Mind) -> bool {
        let Some(hog) = self.hedgehog.as_mut().filter(|hog| !hog.caught) else { return false };
        hog.caught = true;
        let (key, caught) = (hog.key, hog.way.0 + (hog.way.1 - hog.way.0) * ((now - hog.since) / hog.seconds).clamp(0.0, 1.0));
        self.take(key);
        let rolled = self.put(&art::placed(caught, art::GROUND + 1.0, &art::telling("hedgehog", 7.0, &art::hedgehog(Hedgehog::Rolled))), false, now, None, false);
        mind.react_for("hedgehog", None, None);
        self.looking = Some(((caught.clamp(4.0, 196.0), 156.0), now + 5.0));
        self.later(now, 1.5, Step::HogNut { caught, rolled });
        true
    }

    /// Something falls from the trees and lies there, and then it goes, one way or the other. (nature.rs:
    /// `drop_windfall`)
    fn drop_windfall(&mut self, kind: Windfall, now: f64, mind: &mut Mind) {
        self.squirrel_busy = true;
        // (an apple under the branch it hung on; a plum or a nut wherever there is ground to see)
        let x = if kind == Windfall::Apple {
            self.between(-24.0, 2.0)
        } else if self.random() < 0.5 {
            self.between(24.0, 54.0)
        } else {
            self.between(172.0, 194.0)
        };
        let falling = if kind == Windfall::Apple { 1.5 } else { 2.4 };
        let dropped = art::faller(&art::telling(art::windfall_thing(kind), 4.0, &art::windfall(kind)), x, 0.0, falling, 1.2, 1.0, art::GROUND + 2.0, if kind == Windfall::Apple { "hn-from-branch" } else { "" });
        self.put(&dropped, false, now, Some(falling), false);
        if mind.at_rest() && mind.may_speak() && self.random() < 0.5 && mind.once("windfall") {
            mind.react_for("windfall", None, None);
            self.looking = Some(((x, 150.0), now + 3.0));
        }
        self.later(now, falling, Step::Landed { kind, x });
    }

    /// For a picture of one of the two errands, without waiting for chance (`--rehearse`): a walnut lies at the
    /// right and the squirrel sets out for it at once, or the hedgehog leaves its hole. Nothing else comes meanwhile.
    pub fn rehearse(&mut self, what: &str, now: f64) {
        self.next_breath = f64::MAX;
        match what {
            "squirrel" => {
                self.squirrel_busy = true;
                let (kind, x) = (Windfall::Walnut, 180.0);
                let lying = self.put(&art::placed(x, art::GROUND + 2.0, &art::telling(art::windfall_thing(kind), 4.0, &art::windfall(kind))), false, now, None, false);
                self.later(now, 0.0, Step::Fetch { kind, x, lying });
            }
            "hedgehog" => self.trot_along((OFF_THE_CARD.1, OFF_THE_CARD.0), now),
            _ => {}
        }
    }

    fn step(&mut self, step: Step, now: f64, mind: &mut Mind) {
        let ground = art::GROUND + 1.0;
        let hedgehog = |how: Hedgehog| art::telling("hedgehog", 7.0, &art::hedgehog(how));
        let (pace, seat, far) = (48.0, art::SQUIRREL_SEAT, art::TRUNK_SIDE);
        let squirrel = |taken: Option<Windfall>| art::telling("squirrel", 0.0, &art::squirrel(false, taken));
        match step {
            Step::Landed { kind, x } => {
                let lying = self.put(&art::placed(x, art::GROUND + 2.0, &art::telling(art::windfall_thing(kind), 4.0, &art::windfall(kind))), false, now, None, false);
                // (it lies there for a while first)
                let wait = self.between(15.0, 45.0);
                self.later(now, wait, Step::Fetch { kind, x, lying });
            }
            Step::Fetch { kind, x, lying } => {
                if matches!(kind, Windfall::Apple | Windfall::Plum) && mind.at_rest() && mind.may_speak() {
                    // his snack (the reaction of 1.0.x, with the apple he holds)
                    self.take(lying);
                    self.squirrel_busy = false;
                    mind.react_for("snack", None, None);
                    return;
                }
                // (down the trunk from its hole first, a second's climb; then it runs)
                let climbing = self.put(&art::climber(&squirrel(None), art::SQUIRREL_HOLE.1, ground, 1.0), false, now, None, false);
                self.later(now, 1.0, Step::Comes { kind, x, lying, climbing });
            }
            Step::Comes { kind, x, lying, climbing } => {
                self.take(climbing);
                let (there, back) = ((far - x - 9.0) / pace, (seat - x - 9.0) / pace);
                let coming = self.put(&art::runner(&squirrel(None), far, x + 9.0, there), false, now, None, false);
                if mind.at_rest() && mind.may_speak() {
                    mind.react_for("squirrel", None, Some((there + back).max(4.0)));
                    // (his eyes go with it: to where it fetches, and back to its seat)
                    self.watching = Some(("squirrel", Flight { from: far.min(196.0), to: x + 9.0, y: 156.0, y2: 156.0, seconds: there, bob: 0.0, bob_seconds: 1.0, size: 1.0 }, now));
                }
                self.later(now, there + 0.5, Step::Taken { kind, x, lying, coming });
            }
            Step::Taken { kind, x, lying, coming } => {
                self.take(lying);
                self.take(coming);
                let back = (seat - x - 9.0) / pace;
                let going = self.put(&art::runner(&art::telling("squirrel", 0.0, &art::squirrel(false, Some(kind))), x + 9.0, seat, back), false, now, None, false);
                if self.watching.as_ref().is_some_and(|(reaction, ..)| *reaction == "squirrel") {
                    self.watching = Some(("squirrel", Flight { from: x + 9.0, to: seat.min(196.0), y: 156.0, y2: 156.0, seconds: back, bob: 0.0, bob_seconds: 1.0, size: 1.0 }, now));
                }
                self.later(now, back, Step::Seated { kind, going });
            }
            Step::Seated { kind, going } => {
                self.take(going);
                let sitting = self.put(&art::placed(seat, ground, &art::telling("squirrel", 0.0, &art::squirrel(true, Some(kind)))), false, now, None, false);
                let chews = self.between(150.0, 260.0);
                self.later(now, chews, Step::Leaves { kind, sitting });
            }
            Step::Leaves { kind, sitting } => {
                self.take(sitting);
                let to_the_trunk = (far - seat) / pace;
                let running = self.put(&art::runner(&squirrel(Some(kind)), seat, far, to_the_trunk), false, now, None, false);
                self.later(now, to_the_trunk, Step::Up { kind, running });
            }
            Step::Up { kind, running } => {
                self.take(running);
                self.put(&art::climber(&squirrel(Some(kind)), ground, art::SQUIRREL_HOLE.1, 1.1), false, now, Some(1.1), false);
                self.squirrel_busy = false;
            }
            Step::HogLeft { key } => {
                // (still the same one, and nobody caught it: it has left)
                if self.hedgehog.as_ref().is_some_and(|hog| hog.key == key && !hog.caught) {
                    self.take(key);
                    self.hedgehog = None;
                }
            }
            Step::HogNut { caught, rolled } => {
                // (the nut lies at the side of him the hedgehog is on; it stops just before it, its nose at the nut)
                let nut_at = if caught < 100.0 { 58.0 } else { 150.0 };
                let nut = self.put(&art::placed(nut_at, art::GROUND + 2.0, &art::windfall(Windfall::Walnut)), false, now, None, false);
                self.later(now, 1.3, Step::HogComes { caught, rolled, nut, nut_at });
            }
            Step::HogComes { caught, rolled, nut, nut_at } => {
                self.take(rolled);
                let stop = if caught < nut_at { nut_at - 15.0 } else { nut_at + 15.0 };
                let to_the_nut = ((stop - caught).abs() / 30.0).max(0.4);
                let coming = self.put(&art::runner(&hedgehog(Hedgehog::Trotting), caught, stop, to_the_nut), false, now, None, false);
                self.looking = Some(((nut_at, 158.0), now + 3.0));
                self.later(now, to_the_nut + 0.15, Step::HogHasNut { coming, nut, stop });
            }
            Step::HogHasNut { coming, nut, stop } => {
                self.take(coming);
                self.take(nut);
                // (it has the nut, and turns to the right, where the walnut tree is)
                let happy = self.put(&art::placed(stop, ground, &format!(r#"<g class="hn-hop"><g transform="scale(-1 1)">{}</g></g>"#, hedgehog(Hedgehog::WithNut))), false, now, None, false);
                self.later(now, 1.1, Step::HogRunsHome { happy, stop });
            }
            Step::HogRunsHome { happy, stop } => {
                self.take(happy);
                let home = (OFF_THE_CARD.1 - stop) / (HEDGEHOG_PACE * 1.7);
                self.put(&art::runner(&hedgehog(Hedgehog::WithNut), stop, OFF_THE_CARD.1, home), false, now, Some(home), false);
                self.looking = Some(((196.0, 156.0), now + 2.5));
                self.later(now, home, Step::HogGone);
            }
            Step::HogGone => self.hedgehog = None,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::drops::Item;
    use crate::texts::Texts;

    fn moment(date: (i32, u32, u32), hour: u32) -> Moment {
        Moment { date, hour, minute: 0, place: (50.9, 10.0), ahead: 1.0, width: 223, glass_from: 4.8 }
    }

    /// A winter day with snow in the air: after a while flakes are on his card, each for the time its fall takes,
    /// and they are gone again after it.
    /// The eggs of the Easter days: six lie on his card, one under the pointer wobbles (once, when the pointer
    /// comes), a click finds it and he counts, the sixth is a celebration, and the minute going on changes nothing.
    #[test]
    fn the_eggs_are_laid_wobble_and_are_found() {
        let texts = Texts::from(&json!({ "language": "en", "catalog": {} }));
        let easter = moment((2027, 3, 28), 12);
        let (mut world, mut mind) = (World::default(), Mind::default());
        mind.tick(0.0, 12, &texts);
        mind.without_small_life();
        world.next_breath = f64::MAX;
        world.tick(1.0, &easter, false, &mut mind);
        assert_eq!(world.eggs.len(), 6);
        let keys: Vec<u64> = world.eggs.iter().map(|(_, key)| *key).collect();
        // (a minute later: the same eggs, not laid anew)
        world.tick(2.0, &Moment { minute: 1, ..easter.clone() }, false, &mut mind);
        assert_eq!(world.eggs.iter().map(|(_, key)| *key).collect::<Vec<_>>(), keys);
        let (x, y, _, _) = art::EGG_PLACES[3];
        assert!(!world.point_at(Some((100.0, 60.0)), 3.0) && world.point_at(Some((x, y - 5.5)), 3.0));
        let wobbling = world.eggs.iter().find(|(egg, _)| *egg == 3).map(|(_, key)| *key);
        assert_ne!(wobbling, Some(keys[3]), "it is drawn anew, wobbling");
        assert!(world.point_at(Some((x, y - 5.5)), 3.5));
        assert_eq!(world.eggs.iter().find(|(egg, _)| *egg == 3).map(|(_, key)| *key), wobbling, "once, not again while the pointer stays");
        for (index, (x, y, _, _)) in art::EGG_PLACES.iter().enumerate() {
            assert!(world.find_egg((*x, y - 5.5), 10.0 + index as f64 * 10.0, &mut mind), "egg {index}");
            assert!(!world.find_egg((*x, y - 5.5), 11.0 + index as f64 * 10.0, &mut mind), "not twice");
            mind.tick(12.0 + index as f64 * 10.0, 12, &texts);
            assert!(mind.classes().contains(if index == 5 { "react-eggsAll" } else { "react-eggFound" }), "{index}: {}", mind.classes());
        }
        assert_eq!(world.found.1.len(), 6);
        // (the day after Easter Monday they are gone)
        world.tick(100.0, &moment((2027, 3, 30), 12), false, &mut mind);
        assert!(world.eggs.is_empty());
    }

    #[test]
    fn snow_falls_and_is_gone_again() {
        let texts = Texts::from(&json!({ "language": "en", "catalog": {} }));
        // (a day in January on which the almanac lets it snow)
        let snowy = (1..=31).map(|day| (2027, 1, day)).find(|date| almanac::air(almanac::Date::new(date.0, date.1, date.2), 12).snow.falling > 0.0).expect("a day with snow in January");
        let (mut world, mut mind, moment) = (World::default(), Mind::default(), moment(snowy, 12));
        let mut most = 0;
        for frame in 0..(120 * 4) {
            let now = frame as f64 * 0.25;
            mind.tick(now, 12, &texts);
            world.tick(now, &moment, false, &mut mind);
            most = most.max(world.visitors.len());
            assert!(world.visitors.iter().all(|visitor| visitor.until.is_some_and(|until| until - visitor.born < 20.0)));
        }
        assert!(most >= 2, "flakes at once: {most}");
        // (what is on his card is drawn: a flake has something to paint)
        assert!(world.visitors.iter().all(|visitor| visitor.part.things.iter().any(|thing| !matches!(thing.item, Item::Hit { .. }))));
        // (no more breaths: everything that fell is taken away when its time is over)
        world.next_breath = f64::MAX;
        world.tick(200.0, &moment, false, &mut mind);
        assert!(world.visitors.is_empty());
    }

    /// A hedgehog that nobody catches crosses his card and is gone; one that is caught rolls up, is given a nut,
    /// fetches it and runs home with it. He reacts when it is caught.
    #[test]
    fn a_hedgehog_trots_through_or_is_caught() {
        let texts = Texts::from(&json!({ "language": "en", "catalog": {} }));
        let moment = moment((2027, 6, 10), 20);
        let (mut world, mut mind) = (World::default(), Mind::default());
        mind.tick(0.0, 20, &texts);
        world.next_breath = f64::MAX;
        world.tick(1.0, &moment, false, &mut mind);
        world.trot_hedgehog(1.0);
        assert_eq!(world.visitors.len(), 1);
        // (twenty seconds for the four hundred units of its way)
        world.tick(15.0, &moment, false, &mut mind);
        assert!(world.hedgehog.is_some());
        world.tick(22.0, &moment, false, &mut mind);
        assert!(world.hedgehog.is_none() && world.visitors.is_empty(), "it has left");
        assert!(!world.catch_hedgehog(22.0, &mut mind), "none to catch");
        // Another one, caught in the middle of his card.
        world.trot_hedgehog(30.0);
        let (way, seconds) = world.hedgehog.as_ref().map(|hog| (hog.way, hog.seconds)).expect("a hedgehog");
        // (its way, between the card's left edge and its hole in the walnut tree, takes a good eighteen seconds:
        // after half of them it is half way, whichever way it goes; to a tenth of a second, as the clock below counts)
        let half = (seconds * 5.0).round() / 10.0;
        assert!(world.catch_hedgehog(30.0 + half, &mut mind));
        mind.tick(40.3, 20, &texts);
        assert!(mind.classes().contains("react-hedgehog"), "{}", mind.classes());
        // (it was half way: it lies rolled up there, and he looks there)
        let there = way.0 + (way.1 - way.0) * half / seconds;
        let looks = world.glance(41.0, Some("hedgehog")).expect("he looks at it");
        assert!((f64::from(looks.0) - there).abs() < 0.5 && looks.1 == 156.0, "{way:?}: {looks:?}, not {there}");
        assert!(!world.catch_hedgehog(41.0, &mut mind), "not a second time");
        let mut seen = Vec::new();
        for frame in 0..400 {
            let now = 40.3 + frame as f64 * 0.1;
            mind.tick(now, 20, &texts);
            world.tick(now, &moment, false, &mut mind);
            seen.push(world.visitors.len());
        }
        // rolled up; then the nut beside it; then it comes; then it stands with the nut; then it runs; then nothing
        assert!(seen.contains(&2) && seen.contains(&1) && seen.last() == Some(&0), "{seen:?}");
        assert!(world.hedgehog.is_none());
    }

    /// What he says by himself: his coffee break in the late morning, once; a feast's greeting, once, and
    /// remembered; a remark on his garden a minute and a half after he appears, and the next one twenty minutes
    /// later at the earliest.
    #[test]
    fn he_speaks_of_the_day_and_of_his_garden() {
        use crate::mind::Wall;
        let texts = Texts::from(&json!({ "language": "en", "catalog": {} }));
        let run = |date: (i32, u32, u32), hour: u32, minute: u32, seconds: usize, world: &mut World| -> Vec<&'static str> {
            let moment = moment(date, hour);
            let mut mind = Mind::default();
            mind.wall = Some(Wall { date, weekday: 3, hour, minute });
            mind.once("weekday");
            world.next_breath = f64::MAX;
            let mut seen = Vec::new();
            for step in 0..seconds * 2 {
                let now = step as f64 * 0.5;
                mind.activity(now);
                mind.tick(now, hour, &texts);
                world.tick(now, &moment, false, &mut mind);
                if let Some(reaction) = mind.reacting().filter(|reaction| !seen.contains(reaction)) {
                    seen.push(reaction);
                }
            }
            seen
        };
        // A summer morning at a quarter to eleven: his coffee break, and a remark on what is out or ripe.
        let mut world = World::default();
        let seen = run((2027, 8, 8), 10, 45, 400, &mut world);
        assert!(seen.contains(&"coffeeBreak"), "{seen:?}");
        assert!(seen.iter().any(|reaction| matches!(*reaction, "bloom" | "ladybird" | "tend")), "{seen:?}");
        assert_eq!(seen.iter().filter(|reaction| matches!(**reaction, "bloom" | "ladybird" | "tend")).count(), 1, "one remark in twenty minutes: {seen:?}");
        // Christmas Eve, in the evening: his greeting for the feast, which is remembered.
        let mut world = World::default();
        let seen = run((2026, 12, 24), 18, 20, 200, &mut world);
        assert!(seen.contains(&"feast"), "{seen:?}");
        assert!(world.greeted.iter().any(|token| token.starts_with("christmas")) && world.greeted_changed, "{:?}", world.greeted);
        let greeted = world.greeted.clone();
        let mut again = World { greeted, ..World::default() };
        let seen = run((2026, 12, 24), 19, 20, 200, &mut again);
        assert!(!seen.contains(&"feast"), "not a second time: {seen:?}");
    }

    /// A nut falls, lies, and the squirrel fetches it and sits down with it; then the next thing may fall.
    #[test]
    fn the_squirrel_fetches_what_falls() {
        let texts = Texts::from(&json!({ "language": "en", "catalog": {} }));
        let moment = moment((2027, 10, 5), 14);
        let (mut world, mut mind) = (World::default(), Mind::default());
        mind.tick(0.0, 14, &texts);
        world.next_breath = f64::MAX;
        world.tick(1.0, &moment, false, &mut mind);
        world.drop_windfall(Windfall::Walnut, 1.0, &mut mind);
        assert!(world.squirrel_busy);
        let mut most = 0;
        let mut now = 1.0;
        while world.squirrel_busy && now < 500.0 {
            now += 0.25;
            mind.tick(now, 14, &texts);
            world.tick(now, &moment, false, &mut mind);
            most = most.max(world.visitors.len());
        }
        assert!(!world.squirrel_busy, "its errand ends");
        assert!(now > 150.0, "it sat and chewed for a few minutes: {now}");
        assert!(most == 2, "the nut and the squirrel that comes for it: {most}");
        // (it runs off, and then nothing is left)
        world.tick(now + 5.0, &moment, false, &mut mind);
        assert!(world.visitors.is_empty());
    }
}
