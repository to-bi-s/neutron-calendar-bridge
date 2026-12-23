//! What happens while the bridge runs (and in Herbert's own small life), and how he takes it.
//!
//! Upstream: src/renderer/herbert/herbert.js (STATES, FACES, REACTIONS, LIFE).

/// His moods. Each is a class on his frame (`is-idle`, `is-asleep`, …) with its own face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Curious,
    Talking,
    Asleep,
    Worried,
    Content,
}

pub const STATES: [State; 6] = [State::Idle, State::Curious, State::Talking, State::Asleep, State::Worried, State::Content];

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::Idle => "idle",
            State::Curious => "curious",
            State::Talking => "talking",
            State::Asleep => "asleep",
            State::Worried => "worried",
            State::Content => "content",
        }
    }

    pub fn named(name: &str) -> Option<State> {
        STATES.into_iter().find(|state| state.name() == name)
    }
}

/// The looks that are not a state's face.
pub const FACES: [&str; 6] = ["soft", "yawn", "sleepy", "dizzy", "shy", "scrunch"];

/// One reaction. face: the look he borrows for a moment (a state's face or one of FACES); prop: a small thing that
/// appears; motion: how he moves; gaze: where he looks (viewBox units); wakes: gets him out of 'asleep'; in_sleep:
/// plays without waking him; quiet: no line unless one is passed; duration: ms when not set by the text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reaction {
    pub name: &'static str,
    pub face: &'static str,
    pub prop: Option<&'static str>,
    pub motion: Option<&'static str>,
    pub gaze: Option<[f64; 2]>,
    pub wakes: bool,
    pub in_sleep: bool,
    pub quiet: bool,
    pub duration: Option<f64>,
}

impl Reaction {
    const fn new(name: &'static str, face: &'static str) -> Reaction {
        Reaction { name, face, prop: None, motion: None, gaze: None, wakes: false, in_sleep: false, quiet: false, duration: None }
    }
    const fn prop(mut self, prop: &'static str) -> Reaction {
        self.prop = Some(prop);
        self
    }
    const fn motion(mut self, motion: &'static str) -> Reaction {
        self.motion = Some(motion);
        self
    }
    const fn gaze(mut self, x: f64, y: f64) -> Reaction {
        self.gaze = Some([x, y]);
        self
    }
    const fn wakes(mut self) -> Reaction {
        self.wakes = true;
        self
    }
    const fn in_sleep(mut self) -> Reaction {
        self.in_sleep = true;
        self
    }
    const fn quiet(mut self) -> Reaction {
        self.quiet = true;
        self
    }
    const fn duration(mut self, ms: f64) -> Reaction {
        self.duration = Some(ms);
        self
    }

    /// The classes his frame wears while this plays.
    pub fn classes(&self) -> Vec<String> {
        let mut list = vec!["is-reacting".to_string(), format!("react-{}", self.name)];
        list.push(if FACES.contains(&self.face) { format!("face-{}", self.face) } else { format!("is-{}", self.face) });
        if let Some(prop) = self.prop {
            list.push(format!("prop-{prop}"));
        }
        if let Some(motion) = self.motion {
            list.push(format!("motion-{motion}"));
        }
        list
    }
}

pub static REACTIONS: &[Reaction] = &[
    // the bridge
    Reaction::new("delivered", "content").prop("envelope").motion("hop").gaze(160.0, 110.0),
    Reaction::new("incoming", "curious").prop("mark").gaze(130.0, 140.0),
    Reaction::new("synced", "content").prop("sparkles").motion("wiggle").gaze(30.0, 90.0), // 1.0.6: every finished sync
    Reaction::new("invitation", "content").prop("mark").motion("bounce"),
    Reaction::new("answered", "content").prop("envelope").motion("wave"),
    Reaction::new("cancelled", "soft").motion("tilt"),
    Reaction::new("refused", "soft").prop("sweat").motion("tilt"),
    Reaction::new("slowdown", "idle").prop("clock").motion("sway").gaze(162.0, 46.0),
    Reaction::new("online", "content").motion("stretch").wakes(),
    // (the connection is gone: he says so as he dozes off; and after trouble, while the bridge tries again)
    Reaction::new("offline", "sleepy").in_sleep().duration(7000.0),
    Reaction::new("retrying", "soft").prop("clock").motion("sway"),
    Reaction::new("wake", "yawn").motion("stretch").wakes(),
    Reaction::new("signedIn", "content").prop("confetti").motion("hop"),
    Reaction::new("signInNeeded", "soft").prop("question").motion("tilt"),
    Reaction::new("appConnected", "content").motion("wave"),
    Reaction::new("appMissing", "curious").prop("question").motion("tilt").gaze(20.0, 20.0),
    Reaction::new("updateAvailable", "curious").prop("sparkles").motion("bounce"),
    Reaction::new("refresh", "idle").motion("wiggle").gaze(100.0, 140.0),
    Reaction::new("quiet", "soft").prop("notes").motion("sway"),
    Reaction::new("busyDay", "curious").prop("envelope").motion("shiver"),
    Reaction::new("freeDay", "content").prop("heart").motion("sway"),
    Reaction::new("poke", "content").motion("wiggle"),
    Reaction::new("thanks", "content").prop("heart").motion("hop"),
    Reaction::new("relief", "content").prop("sweat").motion("stretch"),
    Reaction::new("milestone", "content").prop("confetti").motion("hop"),
    // his own small life
    Reaction::new("coffee", "content").prop("coffee").motion("sip").duration(14000.0).gaze(128.0, 118.0),
    Reaction::new("snack", "content").prop("apple").motion("chew").duration(8000.0).gaze(72.0, 118.0),
    Reaction::new("stretch", "yawn").motion("stretch").quiet().duration(2200.0),
    Reaction::new("sneeze", "yawn").motion("sneeze").duration(2600.0),
    Reaction::new("daydream", "soft").prop("thought").motion("sway").duration(9000.0).gaze(40.0, 10.0),
    Reaction::new("hum", "idle").prop("notes").motion("sway").quiet().duration(6000.0),
    Reaction::new("letter", "curious").prop("letter").duration(7000.0).gaze(72.0, 124.0),
    Reaction::new("trivia", "curious").prop("sparkles"),
    Reaction::new("welcomeBack", "content").motion("wave"),
    Reaction::new("sleepyLove", "sleepy").in_sleep().prop("heart").duration(5200.0),
    Reaction::new("wish", "content").prop("shooting").gaze(170.0, 6.0).duration(5000.0),
    // touch
    Reaction::new("dance", "content").prop("notes").motion("dance").duration(5000.0),
    Reaction::new("pet", "content").prop("heart").motion("sway").duration(4000.0),
    Reaction::new("boop", "scrunch").motion("scrunch").duration(2400.0),
    Reaction::new("earTickle", "content").motion("earflick").duration(2400.0),
    Reaction::new("hornTap", "soft").prop("sparkles").motion("shiver").duration(2600.0),
    Reaction::new("bagPeek", "curious").prop("envelope").gaze(128.0, 142.0),
    Reaction::new("tailPull", "curious").prop("mark").motion("tilt").gaze(190.0, 150.0),
    Reaction::new("belly", "content").motion("wiggle").duration(2600.0),
    Reaction::new("dizzy", "dizzy").motion("wobble").duration(4200.0),
    Reaction::new("shy", "shy").motion("tilt").gaze(10.0, 120.0),
    Reaction::new("typing", "content").motion("bounce"),
    Reaction::new("party", "content").prop("confetti").motion("dance").duration(6500.0),
    // the day
    Reaction::new("lunch", "content").prop("apple").motion("sway"),
    Reaction::new("evening", "soft").motion("sway"),
    Reaction::new("weekend", "content").motion("sway"),
    Reaction::new("birthday", "content").prop("confetti").motion("dance").duration(7000.0),
    Reaction::new("userBirthday", "content").prop("confetti").motion("dance").duration(7000.0),
    // 2.0.0: what is around him (nature.rs). The first three get their line passed: a feast's, a flower's, a star's.
    Reaction::new("feast", "content").prop("sparkles").motion("hop").quiet(),
    Reaction::new("bloom", "content").motion("sway").quiet(),
    Reaction::new("stars", "soft").motion("sway").quiet(),
    Reaction::new("butterfly", "curious"),
    Reaction::new("queenBee", "content").prop("sparkles").motion("bounce"),
    Reaction::new("firstSnow", "content").motion("wiggle").gaze(100.0, 0.0),
    Reaction::new("leaves", "soft").motion("sway").gaze(40.0, 60.0),
    Reaction::new("eggFound", "content").motion("hop"),
    Reaction::new("eggsAll", "content").prop("confetti").motion("dance").duration(6500.0),
    Reaction::new("coffeeBreak", "content").prop("coffee").motion("sip").duration(30000.0).gaze(128.0, 118.0),
    Reaction::new("rain", "soft").motion("sway").gaze(100.0, 0.0),
    Reaction::new("swallows", "content").motion("wiggle").gaze(150.0, 20.0),
    Reaction::new("stork", "curious"),
    Reaction::new("ladybird", "curious").gaze(40.0, 150.0),
    Reaction::new("squirrel", "curious").prop("mark"),
    // (a hedgehog was caught: he offers it a nut; nature.rs runs the rest)
    Reaction::new("hedgehog", "idle").duration(6000.0),
    Reaction::new("windfall", "curious"),
    // (with the watering can at his hoof: nature_art.rs draws it, nature.css shows it for this prop)
    Reaction::new("tend", "content").prop("can").motion("sway").duration(9000.0).gaze(52.0, 150.0),
    // (asked about something around him, by a click on it; the line is passed: nature.rs `tell`)
    // (his eyes are open while he explains, and on what he explains: with the closed, laughing eyes of "content" he
    // told a whole line about the Plough without once looking at it. 2.0.0, at Tobi's wish.)
    Reaction::new("tell", "idle").quiet(),
];

/// The reaction of this name, if he knows it.
pub fn reaction(name: &str) -> Option<&'static Reaction> {
    REACTIONS.iter().find(|reaction| reaction.name == name)
}

/// Things in his small life, with how likely each is when the moment comes.
pub const LIFE: [(&str, f64); 10] =
    [("stretch", 5.0), ("hum", 4.0), ("daydream", 3.0), ("letter", 3.0), ("trivia", 2.0), ("sneeze", 2.0), ("snack", 2.0), ("coffee", 3.0), ("earTwitch", 6.0), ("tailFlick", 6.0)];

/// The seasons he dresses up for (each a class `season-…` on his frame).
pub const SEASONS: [&str; 8] = ["christmas", "newyear", "halloween", "valentine", "birthday", "userbirthday", "winter", "summer"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reaction_wears_its_classes() {
        assert_eq!(reaction("delivered").unwrap().classes(), ["is-reacting", "react-delivered", "is-content", "prop-envelope", "motion-hop"]);
        assert_eq!(reaction("boop").unwrap().classes(), ["is-reacting", "react-boop", "face-scrunch", "motion-scrunch"]);
        assert_eq!(reaction("letter").unwrap().classes(), ["is-reacting", "react-letter", "is-curious", "prop-letter"]);
        assert!(reaction("season").is_none());
    }

    #[test]
    fn no_reaction_is_there_twice_and_his_small_life_knows_its_reactions() {
        for (index, one) in REACTIONS.iter().enumerate() {
            assert!(REACTIONS[..index].iter().all(|other| other.name != one.name), "{} twice", one.name);
            assert!(FACES.contains(&one.face) || State::named(one.face).is_some(), "{} has an unknown face", one.name);
        }
        for (name, _) in LIFE {
            assert!(name == "earTwitch" || name == "tailFlick" || reaction(name).is_some(), "{name}");
        }
        assert_eq!(REACTIONS.len(), 72);
        // (he looks at what he explains, and at the hedgehog he speaks to)
        assert!(reaction("tell").is_some_and(|told| told.face == "idle") && reaction("hedgehog").is_some_and(|caught| caught.face == "idle"));
    }
}
