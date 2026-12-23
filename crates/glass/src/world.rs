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

use neutron_ui::herbert::almanac::{self, Butterfly, Windfall};
use neutron_ui::herbert::nature_art::{self as art, Flight, Hedgehog};

use crate::herbert::{Moment, Part};
use crate::mind::Mind;

/// Every so often something may come by, in seconds.
const BREATH: f64 = 4.0;
/// At most so many bees and butterflies at once.
const ALOFT: usize = 3;
/// How fast the hedgehog trots, in his frame's units a second; and where it is off his card on either side.
const HEDGEHOG_PACE: f64 = 20.0;
const OFF_THE_CARD: (f64, f64) = (-104.0, 304.0);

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
    /// It has lain there a while: he eats it, or the squirrel comes for it.
    Fetch { kind: Windfall, x: f64, lying: u64 },
    /// The squirrel is there: it takes it and runs to its seat.
    Taken { kind: Windfall, x: f64, lying: u64, coming: u64 },
    /// It is at its seat, and sits down to chew.
    Seated { kind: Windfall, going: u64 },
    /// It has finished and runs off.
    Leaves { sitting: u64 },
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
}

impl Default for World {
    fn default() -> World {
        let seed = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(7) as u64 | 1;
        World { visitors: Vec::new(), steps: Vec::new(), next_breath: 0.0, next_key: 1, seed, squirrel_busy: false, hedgehog: None, last_watch: -1e9, watching: None, looking: None, drawn_for: None }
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
        if self.drawn_for.as_ref().is_none_or(|(drawn, was_dark)| drawn != moment || *was_dark != dark) {
            // (another hour, or the card has another width: what stands on it was drawn for the old one)
            let fresh = self.drawn_for.is_none();
            self.drawn_for = Some((moment.clone(), dark));
            if !fresh {
                self.visitors.retain(|visitor| visitor.until.is_some());
            }
        }
        self.visitors.retain(|visitor| visitor.until.is_none_or(|until| now < until));
        let due: Vec<Step> = self.steps.iter().filter(|(at, _)| now >= *at).map(|(_, step)| *step).collect();
        self.steps.retain(|(at, _)| now < *at);
        for step in due {
            self.step(step, now, mind);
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

    /// A hedgehog trots across his card, from one side to the other, and is gone, unless somebody catches it.
    fn trot_hedgehog(&mut self, now: f64) {
        let way = if self.random() < 0.5 { OFF_THE_CARD } else { (OFF_THE_CARD.1, OFF_THE_CARD.0) };
        let seconds = (way.1 - way.0).abs() / HEDGEHOG_PACE;
        let key = self.put(&art::runner(&art::telling("hedgehog", 7.0, &art::hedgehog(Hedgehog::Trotting)), way.0, way.1, seconds), false, now, None, false);
        self.hedgehog = Some(Hog { key, way, since: now, seconds, caught: false });
        self.later(now, seconds + 0.3, Step::HogLeft { key });
    }

    /// Somebody caught the hedgehog (a click on it while it trots): it rolls up where it is. He offers it a nut,
    /// which he puts down at his side; it uncurls, fetches the nut, stands a moment with it, and runs off to the
    /// right, to the walnut tree. Says whether there was one to catch. (nature.rs: `catch_hedgehog`)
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

    fn step(&mut self, step: Step, now: f64, mind: &mut Mind) {
        let ground = art::GROUND + 1.0;
        let hedgehog = |how: Hedgehog| art::telling("hedgehog", 7.0, &art::hedgehog(how));
        let (pace, seat, far) = (48.0, art::SQUIRREL_SEAT, 270.0);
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
                let (there, back) = ((far - x - 9.0) / pace, (seat - x - 9.0) / pace);
                let coming = self.put(&art::runner(&art::telling("squirrel", 0.0, &art::squirrel(false, None)), far, x + 9.0, there), false, now, None, false);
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
                self.later(now, chews, Step::Leaves { sitting });
            }
            Step::Leaves { sitting } => {
                self.take(sitting);
                self.put(&art::runner(&art::telling("squirrel", 0.0, &art::squirrel(false, None)), seat, far + 20.0, 1.2), false, now, Some(1.2), false);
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
        Moment { date, hour, place: (50.9, 10.0), ahead: 1.0, width: 223, glass_from: 4.8 }
    }

    /// A winter day with snow in the air: after a while flakes are on his card, each for the time its fall takes,
    /// and they are gone again after it.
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
        let way = world.hedgehog.as_ref().map(|hog| hog.way).expect("a hedgehog");
        // (its way takes 20.4 seconds: after 10.2 it is half way)
        assert!(world.catch_hedgehog(40.2, &mut mind));
        mind.tick(40.3, 20, &texts);
        assert!(mind.classes().contains("react-hedgehog"), "{}", mind.classes());
        // (it was half way: it lies rolled up in the middle, and he looks there)
        assert_eq!(world.glance(41.0, Some("hedgehog")), Some((100.0, 156.0)), "{way:?}");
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
