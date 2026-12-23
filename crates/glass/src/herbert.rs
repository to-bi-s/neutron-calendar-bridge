//! Herbert's card in the side panel: he and his garden as they stand at this hour, built from drops of glass.
//!
//! The drawing is the one his card in the simple window shows (crates/ui/src/herbert: `nature_art::still`, his own
//! frame, and the two style sheets). It is read into shapes (shapes.rs) and the shapes are turned into drops
//! (drops.rs), away from the window's thread, once for each hour.
//!
//! What moves by itself in the simple window moves here: his breathing, his tail, the plants in the wind, the sun's
//! rays, a bee's wings, the stars. Those are animations of his style sheets, which are read with the styles; when
//! the card is painted, each drop is put where its shape's animations have it at that moment. His blinking, which
//! his own code starts in the simple window, is given a beat here. What his code does beyond that (things flying
//! across, his reactions, his speech) is not here yet.

use std::sync::{Arc, Mutex};

use neutron_ui::herbert::{almanac, nature_art, sky};
use rust_glass::Waker;
use rust_glass::prelude::*;

use crate::drops::{self, Form, Glassy, Item, Piece, Thing};
use crate::shapes::{self, Motion};

const HERBERT_CSS: &str = include_str!("../../ui/page/herbert/herbert.css");
const NATURE_CSS: &str = include_str!("../../ui/src/herbert/nature.css");

/// The card in his own units: his frame is 200 wide and 170 high and begins at (0, 0); the card around it is as
/// high as his surroundings' drawing, 241.5 from -71.5, and as wide as the panel allows.
const TOP: f32 = -71.5;
const HEIGHT: f32 = 241.5;
/// His card's height in the simple window, in points.
pub const CARD_HEIGHT: f32 = 250.0;
/// Tobi's colour correction of the glass card (2026-12-22): a curve that pulls the middle down and deepens the dark
/// (at 0, 1/4, 1/2, 3/4 and 1), 10% more saturation, and up to 31% more for colours that are dull.
const CURVE: [f32; 5] = [0.0, 0.195, 0.376, 0.628, 0.991];
const SATURATION: f32 = 0.10;
const VIBRANCE: f32 = 0.31;
/// What the correction gets on top where it is made on the colours instead of on a finished picture: the glass
/// adds light of its own (more colour, less light).
const EXTRA: (f32, f32) = (1.13, 0.93);

/// How thick, in points on the screen, a thing of his surroundings has to be to be glass. Thinner glass is not
/// seen as glass, and every body of glass costs drawing time in every frame in which his card moves: measured on a
/// September card in the side panel (M4 Max), a moving frame takes 19 ms with glass from 3.2 points, 8 ms from 5,
/// 7 ms from 7, and the card looks the same. (NEUTRON_GLASS_FROM tries another number.)
fn thinnest_glass() -> f32 {
    std::env::var("NEUTRON_GLASS_FROM").ok().and_then(|points| points.parse().ok()).unwrap_or(THINNEST_GLASS)
}

const THINNEST_GLASS: f32 = 5.0;

/// The moment a card is for, and how wide it is (in his units, rounded).
#[derive(Clone, PartialEq, Debug)]
pub struct Moment {
    pub date: (i32, u32, u32),
    pub hour: u32,
    /// The minute: the sun and the moon go on between two hours, as in the simple window, which goes by the
    /// minute too. (At first the card stood for the full hour, and a sun that had set at twenty past four was still
    /// up until five: Tobi, 2026-12-23, "why is the sun hiding in glass view, but has disappeared in simple view?";
    /// then for five minutes, to build his garden anew less often, which he would not have: "I want the sun to
    /// be replaced every minute. And beyond, NO compromises for Herbert in glass!")
    pub minute: u32,
    pub place: (f64, f64),
    pub ahead: f64,
    pub width: u32,
    /// How thick, in his units, a thing of his surroundings has to be to be glass at the card's size.
    pub glass_from: f32,
}

impl Moment {
    /// Now, where this computer is.
    pub fn now(width: f32, points_per_unit: f32) -> Moment {
        use chrono::{Datelike, Offset, Timelike};
        let now = chrono::Local::now();
        let zone = iana_time_zone::get_timezone().unwrap_or_default();
        Moment {
            date: (now.year(), now.month(), now.day()),
            hour: now.hour(),
            minute: now.minute(),
            place: sky::place_of(&zone),
            ahead: f64::from(now.offset().fix().local_minus_utc()) / 3600.0,
            width: width.round() as u32,
            glass_from: thinnest_glass() / points_per_unit,
        }
    }
}

/// A part of a card: its things in the order they are painted, and what moves.
pub struct Part {
    pub things: Vec<Thing>,
    pub motions: Vec<Motion>,
    /// The sky is dark in it.
    pub night: bool,
}

/// A card: what is behind him, he himself, what is in front of him. In parts, because he changes with every
/// reaction and his garden only with the hour.
pub struct Card {
    pub parts: [Arc<Part>; 3],
}

/// The ground of a dark sky, top and bottom: a night blue of its own.
const NIGHT: (u32, u32) = (0x0b0a24, 0x191340);

/// How strong the light is that he has round himself under a dark sky.
const SHINE: f32 = 0.28;

/// His blinking: in the simple window his code gives his eyelids the animation for a moment, every few seconds,
/// at no fixed pace. Here the sheet gives the lids an animation that runs once in a very long while
/// (`--glass-every` is this module's own word), and the lids have a clock of their own, which his mind sets to
/// nought whenever he blinks (mind.rs: `since_blink`).
const BLINKING: &str = ".herbert .lid { animation: herbert-blink 180ms ease-in-out infinite; --glass-every: 100000s; }";

/// The lids' own clock while he is not blinking: far from the beginning of a run of their animation.
pub const NO_BLINK: f32 = 50_000.0;

/// Where his glass drawing differs from the simple window's on purpose. His pupils: with the pointer on him, and
/// when he is curious, they grow in the simple window by a tenth and a seventh. Under the lens of glass over his
/// eye the same growth swallows the white of the eye (the lens bends the dark of the pupil out to its rim), so
/// here they grow by as much as takes the same share of the white away: measured, 1.5 and 1.8 hundredths.
/// His happy face: in the simple window he
/// shuts his eyes and smiles; in glass, eyes that are shut look blind, so here they stay open and shine, their
/// highlights larger (Tobi's choice of two, 2026-12-23: "Open, shining eyes").
const IN_GLASS: &str = ".hn-hit { fill: #000000; fill-opacity: 0.02; stroke: none; } .herbert.is-hovered:not(.is-asleep) .pupil-core { transform: scale(1.015); } .herbert.is-curious .pupil-core { transform: scale(1.018); } .hn-egg.is-wobbling .hn-egg-inner { animation: hn-wobble 500ms ease-in-out 2; } .herbert.is-content .lid { transform: translateY(-21px); } .herbert.is-content .eye-happy { opacity: 0; } .herbert.is-content .glint { transform-box: fill-box; transform-origin: center; transform: scale(1.7); }";

/// One drawing of a card as things to paint, under the words the card's root wears.
pub fn part(moment: &Moment, classes: &str, drawing: &str) -> Result<Part, String> {
    // (NEUTRON_GLASS_CSS: more rules, for trying how something could look)
    let tried = std::env::var("NEUTRON_GLASS_CSS").unwrap_or_default();
    let (shapes, motions) = shapes::of_card(classes, &[drawing], &[HERBERT_CSS, NATURE_CSS, BLINKING, IN_GLASS, &tried])?;
    let width = moment.width as f32;
    Ok(Part { things: drops::of(&shapes, (100.0 - width / 2.0, TOP, width, HEIGHT), moment.glass_from), motions, night: classes.split_whitespace().any(|class| class == "sky-dark") })
}

fn still_of(moment: &Moment) -> nature_art::Still {
    // (without the eggs of the Easter days: those lie on his card as things of their own, to be found, world.rs)
    nature_art::still_at(almanac::Date::new(moment.date.0, moment.date.1, moment.date.2), moment.hour, moment.minute, moment.place, moment.ahead, false)
}

/// What has left his card: the vine's shoots round its top right corner, the nasturtium's round its bottom left
/// one. Each is drawn from its corner, one of his units to the unit, and nothing of it is cut off.
type Escaped = (Option<Arc<Part>>, Option<Arc<Part>>);

/// What is behind and in front of him at a moment, and what has left his card.
fn garden(moment: &Moment) -> Result<(Part, Part, Escaped), String> {
    let still = still_of(moment);
    let (mut back, mut front) = (part(moment, &still.classes, &still.back)?, part(moment, &still.classes, &still.front)?);
    if back.night {
        by_night(&mut back, &mut front);
    }
    let out = |drawing: &str| (!drawing.is_empty()).then(|| part(moment, &still.classes, &format!(r#"<g class="herbert-escape">{drawing}</g>"#)).ok().map(Arc::new)).flatten();
    Ok((back, front, (out(&still.escape.0), out(&still.escape.1))))
}

/// Under a dark sky he shines a little: he is a unicorn. In the simple window the night's dark tint lies over the
/// whole card, him too, and his glass turns grey under it. Here the tint lies behind him: what stands in front of
/// him takes it into its own colours, and behind him is a soft light of his own. (Tobi, 2026-12-24: "he should
/// also shine a bit at night".)
fn by_night(back: &mut Part, front: &mut Part) {
    let mut tints: Vec<Thing> = Vec::new();
    let mut rest: Vec<Thing> = Vec::new();
    for thing in std::mem::take(&mut front.things) {
        if matches!(thing.item, Item::Wash { .. }) { tints.push(thing) } else { rest.push(thing) }
    }
    for tint in &tints {
        let Item::Wash { top, bottom, .. } = &tint.item else { continue };
        let (dark, part) = ([0, 1, 2].map(|index| (top.0[index] + bottom.0[index]) / 2.0), (top.1 + bottom.1) / 2.0);
        let tinted = |colour: &mut [f32; 3]| *colour = [0, 1, 2].map(|index| colour[index] + (dark[index] - colour[index]) * part);
        for thing in &mut rest {
            match &mut thing.item {
                Item::Body { pieces, .. } => pieces.iter_mut().for_each(|piece| tinted(&mut piece.colour)),
                Item::Halo { colour, .. } | Item::Line { colour, .. } | Item::Dot { colour, .. } => tinted(colour),
                Item::Wash { .. } | Item::Hit { .. } => {}
            }
        }
    }
    front.things = rest;
    back.things.extend(tints);
    let none: Arc<[usize]> = Arc::from(Vec::new());
    for (y, w, h, alpha) in [(84.0, 96.0, 112.0, SHINE), (128.0, 84.0, 60.0, SHINE * 0.6)] {
        back.things.push(Thing { item: Item::Halo { x: 100.0, y, w, h, colour: [226.0, 214.0, 255.0], alpha, soft: 20.0 }, moves: none.clone(), cut: None, pupil: false, lean: crate::drops::Lean::No, tell: None, part: None });
    }
}

/// He himself at a moment. `mood`: the words his mind gives his drawing (his mood, a reaction's face, prop and
/// motion); they take the place of the mood the card has by itself.
fn himself(moment: &Moment, mood: &str) -> Result<Part, String> {
    let still = still_of(moment);
    let classes = if mood.is_empty() { still.classes.clone() } else { format!("{} {mood}", crate::mind::without_mood(&still.classes)) };
    // (with what he wears for a feast and in summer: bunny ears, the Day of the Dead's crown and serape, sunglasses)
    part(moment, &classes, &format!(r#"<g class="herbert-stage">{}</g>"#, nature_art::his_drawing()))
}

/// The whole card of a moment.
pub fn build(moment: &Moment, mood: &str) -> Result<Card, String> {
    let (back, front, _) = garden(moment)?;
    Ok(Card { parts: [Arc::new(back), Arc::new(himself(moment, mood)?), Arc::new(front)] })
}

#[derive(Default)]
struct Made {
    /// The garden that is being built or was built last, and the one that is there.
    garden_wanted: Option<Moment>,
    garden: Option<(Arc<Part>, Arc<Part>)>,
    escaped: Escaped,
    /// The same for him: the moment and the words of his mood.
    him_wanted: Option<(Moment, String)>,
    him: Option<Arc<Part>>,
    /// A new him has come since the last frame: his movements begin anew.
    him_is_new: bool,
}

/// His card, kept between frames: what was built, and what is being built.
#[derive(Default)]
pub struct Herbert {
    made: Arc<Mutex<Made>>,
    /// A day and an hour to show instead of now (for a picture): then the card is built at once, not in the background.
    pub pinned: Option<((i32, u32, u32), u32)>,
    /// And the minute of that hour.
    pub pinned_minute: u32,
    /// The moment of its movements to show, in seconds (for a picture); else the window's own time.
    pub frozen: Option<f32>,
    /// When the him that is shown came, in the window's seconds: his reaction's movements count from there.
    him_since: std::cell::Cell<f32>,
    /// How wide his card can get, in points (the side panel pulled all the way out): his garden is built for that
    /// width at once, so that nothing has to be built anew while the panel's edge is dragged. As it was, every
    /// new width started a new garden, a quarter of a second's work each, and what came into view stood there
    /// late. (Tobi, 2026-12-23: "objects in herbert's world build up with a delay".)
    pub widest: f32,
    /// Where his eyes are turned (-1 to 1 each way), and when that was last worked out.
    looks: std::cell::Cell<((f32, f32), f32)>,
    /// How far his head leans after his eyes (-1 to 1 each way): it follows them more slowly.
    leans: std::cell::Cell<(f32, f32)>,
    /// Where the pointer was last seen, and when it last moved.
    pointer: std::cell::Cell<Option<(Vec2, f32)>>,
    night: std::cell::Cell<bool>,
    /// What the last frame showed: the card's parts from the back to the front, each with the moment of its
    /// movements, and where the card stood and how large.
    shown: std::cell::RefCell<Option<Shown>>,
    /// What has left the card and where each drawing's (0, 0) lies in the window: the card's corners.
    left: std::cell::RefCell<Vec<(Arc<Part>, Vec2, f32)>>,
}

type Shown = (Vec<(Arc<Part>, f32)>, Rect, f32);

/// What a point of his card lies on.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Under {
    /// A thing around him that he can tell about: its name in his lines (`tell.<thing>`).
    Thing(String),
    /// A part of him ("nose", "ear", "horn", "bag", "tail", "belly", "face").
    Part(String),
}

/// Things that drift over him or lie about his hooves: under one of them, a part of him takes the touch.
/// (nature.rs: `LIGHT`)
const LIGHT: [&str; 6] = ["snow", "leaf", "rain", "seed", "colours", "petal"];

/// How long after the pointer's last move he still looks at it, in seconds; then he looks ahead again. (The simple
/// window's numbers, here and below: crates/ui/src/herbert/mod.rs, `look` and `refresh_gaze`.)
const LOOKS_FOR: f32 = 4.0;
/// How far the pointer is from his eyes when they are turned all the way, in points across and down.
const FAR: (f32, f32) = (240.0, 180.0);
/// How far his pupils go, in his units across and down, and the farthest they are ever from the eye's middle. The
/// simple window lets them go 3.2 and 2.6 (and a fifth more when he is eager); in glass that looked creepy: the
/// black of the eye slid to the white's very rim and left a bare white eye (Tobi, 2026-12-25: "decrease the max
/// radius for how far his eyes can roll"). Here the pupil stays well inside the white: the black has a radius of
/// 5.6 in a white of 8.5.
const PUPILS_GO: (f32, f32) = (1.6, 1.3);
const PUPILS_FARTHEST: f32 = 1.7;

impl Herbert {
    /// Where his eyes are turned at the moment, -1 to 1 across and down.
    #[cfg(test)]
    pub fn looking(&self) -> (f32, f32) {
        self.looks.get().0
    }

    /// The moment his card is for when it stands in this place: now (or the day and hour somebody pinned), and
    /// as wide as the place is.
    pub fn moment(&self, place: Rect) -> Moment {
        let card = place.shrink2(vec2(0.0, 8.0));
        let scale = card.height() / HEIGHT;
        let width = card.width().max(self.widest) / scale;
        match self.pinned {
            Some((date, hour)) => Moment { date, hour, minute: self.pinned_minute, place: (50.9, 10.0), ahead: 1.0, width: width.round() as u32, glass_from: thinnest_glass() / scale },
            None => Moment::now(width, scale),
        }
    }

    /// The stars are out on his card (as it was last drawn).
    pub fn night(&self) -> bool {
        self.night.get()
    }

    /// The hour his card is for.
    pub fn hour(&self) -> u32 {
        use chrono::Timelike;
        self.pinned.map_or_else(|| chrono::Local::now().hour(), |(_, hour)| hour)
    }

    /// Draws his card into its place, him under the words of his mood. Whenever the hour or the card's width is
    /// another, his garden is built anew in the background, and whenever his mood is, he is; what was there
    /// before stays until the new is.
    ///
    /// While nothing else is going on, his eyes follow the pointer wherever it is in the window, for a few seconds
    /// after it last moved. While he speaks he looks straight ahead; in a reaction without words they look where
    /// it turns them (`glance`: a point in his own drawing).
    ///
    /// `visitors`: what has come onto his card by itself (world.rs), each with the seconds since it came and
    /// whether it is behind him.
    pub fn card(&self, ui: &mut Ui, place: Rect, mood: &str, glance: Option<(f32, f32)>, blink: f32, visitors: &[(Arc<Part>, f32, bool)]) {
        let card = place.shrink2(vec2(0.0, 8.0));
        let scale = card.height() / HEIGHT;
        let mut made = self.made.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let moment = self.moment(place);
        let in_background = self.pinned.is_none();
        if made.garden_wanted.as_ref() != Some(&moment) {
            made.garden_wanted = Some(moment.clone());
            let (shared, waker, moment): (Arc<Mutex<Made>>, Option<Waker>, Moment) = (self.made.clone(), ui.ctx.waker(), moment.clone());
            let work = move |made: Option<&mut Made>| {
                let Ok((back, front, escaped)) = garden(&moment) else { return };
                let store = |made: &mut Made| {
                    // (only if nobody has asked for another one meanwhile)
                    if made.garden_wanted.as_ref() == Some(&moment) {
                        made.garden = Some((Arc::new(back), Arc::new(front)));
                        made.escaped = escaped;
                    }
                };
                match made {
                    Some(made) => store(made),
                    None => {
                        if let Ok(mut made) = shared.lock() {
                            store(&mut made);
                        }
                        if let Some(waker) = waker {
                            waker.wake();
                        }
                    }
                }
            };
            if in_background {
                std::thread::spawn(move || work(None));
            } else {
                work(Some(&mut made));
            }
        }
        // (he himself is built anew for another hour, another mood, and when night falls or ends: not every
        // minute with the sun, or his movements would begin anew each time; nothing of him goes by the minute)
        let wanted = (Moment { minute: if self.night.get() { 1 } else { 0 }, ..moment.clone() }, mood.to_string());
        if made.him_wanted.as_ref() != Some(&wanted) {
            made.him_wanted = Some(wanted.clone());
            let (shared, waker): (Arc<Mutex<Made>>, Option<Waker>) = (self.made.clone(), ui.ctx.waker());
            let work = move |made: Option<&mut Made>| {
                let Ok(him) = himself(&Moment { minute: moment.minute, ..wanted.0.clone() }, &wanted.1) else { return };
                let store = |made: &mut Made| {
                    if made.him_wanted.as_ref() == Some(&wanted) {
                        made.him = Some(Arc::new(him));
                        made.him_is_new = true;
                    }
                };
                match made {
                    Some(made) => store(made),
                    None => {
                        if let Ok(mut made) = shared.lock() {
                            store(&mut made);
                        }
                        if let Some(waker) = waker {
                            waker.wake();
                        }
                    }
                }
            };
            if in_background {
                std::thread::spawn(move || work(None));
            } else {
                work(Some(&mut made));
            }
        }
        let time = self.frozen.unwrap_or(ui.ctx.time as f32);
        if std::mem::take(&mut made.him_is_new) {
            self.him_since.set(time);
        }
        let (garden, him, escaped) = (made.garden.clone(), made.him.clone(), made.escaped.clone());
        drop(made);
        // The card's ground: a tile of glass of his own, which shades the panel's purple. His sky's own colour is
        // washed over it; and a dark sky has a dark ground of its own under it, not the panel's purple.
        let mut tile = Glass::new(card, 16.0, Material { refraction: 9.0, depth: 8.0, rim: 0.5, rim_base: 0.5, dark_edge: 0.1, shadow: 0.3, shadow_radius: 12.0, shadow_y: 4.0, ..Material::REGULAR.tinted(Color::hex(0x4a34a8).alpha(0.3)) });
        ui.ctx.prepare_glass(Id::new("herbert's tile"), &mut tile, false);
        ui.painter().glass(&tile);
        if garden.as_ref().is_some_and(|(back, _)| back.night) {
            ui.painter().gradient(card.shrink(1.0), 15.0, Color::hex(NIGHT.0).alpha(0.9), Color::hex(NIGHT.1).alpha(0.9), vec2(0.0, 1.0));
        }
        // From the back to the front: the garden behind him, what has come behind him, he himself, the garden in
        // front of him, what has come in front of him.
        let mut shown: Vec<(Arc<Part>, f32)> = Vec::new();
        if let Some((back, _)) = &garden {
            shown.push((back.clone(), time));
            shown.extend(visitors.iter().filter(|visitor| visitor.2).map(|visitor| (visitor.0.clone(), visitor.1)));
        }
        if let Some(him) = &him {
            shown.push((him.clone(), time - self.him_since.get()));
        }
        if let Some((_, front)) = &garden {
            shown.push((front.clone(), time));
            shown.extend(visitors.iter().filter(|visitor| !visitor.2).map(|visitor| (visitor.0.clone(), visitor.1)));
        }
        let parts: Vec<(&Part, f32)> = shown.iter().map(|(part, time)| (&**part, *time)).collect();
        let look = self.look(ui, card, scale, mood, glance, time);
        // (his ears lean with his head only while he is his quiet self: in a mood or a reaction they have their own way)
        let quiet = mood.split_whitespace().any(|one| one == "is-idle") && !mood.split_whitespace().any(|one| one == "is-reacting");
        paint(ui, card, &parts, scale, look, Leaning { head: self.leans.get(), ears: quiet, blink });
        // What has left the card, over its edge: the vine round the top right corner, the nasturtium round the
        // bottom left one.
        let mut left = Vec::new();
        for (out, corner) in [(&escaped.0, vec2(card.max.x, card.min.y)), (&escaped.1, vec2(card.min.x, card.max.y))] {
            if let Some(out) = out {
                paint_from(ui, corner, None, &[(&**out, time)], scale, (0.0, 0.0), Leaning::default());
                left.push((out.clone(), corner, scale));
            }
        }
        *self.left.borrow_mut() = left;
        // (what is shown and where, for whoever asks what lies under a point of it)
        let moves = parts.iter().any(|(part, _)| !part.motions.is_empty());
        self.night.set(garden.as_ref().is_some_and(|(back, _)| back.night));
        *self.shown.borrow_mut() = Some((shown, card, scale));
        // (what moves is painted again: thirty times a second is enough for wind and breath)
        if self.frozen.is_none() && moves {
            ui.ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
        // (and when the next minute begins: the sun has gone on)
        if self.pinned.is_none() {
            use chrono::Timelike;
            ui.ctx.request_repaint_after(std::time::Duration::from_secs(u64::from(61 - chrono::Local::now().second().min(60))));
        }
    }
}

/// Whether a thing, moved as it is at the moment, covers a point of the card (in his units).
fn covers(thing: &Thing, over: &Option<tiny_skia::Transform>, x: f32, y: f32) -> bool {
    let point = |px: f32, py: f32| over.map_or((px, py), |over| (over.sx * px + over.kx * py + over.tx, over.ky * px + over.sy * py + over.ty));
    let size = |w: f32, h: f32| over.map_or((w, h), |over| (w * over.sx.hypot(over.ky), h * over.kx.hypot(over.sy)));
    let oval = |cx: f32, cy: f32, w: f32, h: f32| {
        let ((cx, cy), (w, h)) = (point(cx, cy), size(w, h));
        w > 0.0 && h > 0.0 && ((x - cx) / (w / 2.0)).powi(2) + ((y - cy) / (h / 2.0)).powi(2) <= 1.0
    };
    match &thing.item {
        Item::Body { pieces, .. } => pieces.iter().any(|piece| match piece.form {
            Form::Oval => oval(piece.x, piece.y, piece.w, piece.h),
            Form::Bar(_) => {
                let ((cx, cy), (w, h)) = (point(piece.x, piece.y), size(piece.w, piece.h));
                (x - cx).abs() <= w / 2.0 && (y - cy).abs() <= h / 2.0
            }
        }),
        Item::Dot { x: cx, y: cy, w, h, .. } | Item::Hit { x: cx, y: cy, w, h } => oval(*cx, *cy, *w, *h),
        Item::Line { from, to, width, .. } => {
            let (a, b, (width, _)) = (point(from.0, from.1), point(to.0, to.1), size(*width, *width));
            let (along, across) = ((b.0 - a.0, b.1 - a.1), (x - a.0, y - a.1));
            let long = along.0 * along.0 + along.1 * along.1;
            let t = if long > 0.0 { ((across.0 * along.0 + across.1 * along.1) / long).clamp(0.0, 1.0) } else { 0.0 };
            (x - a.0 - along.0 * t).hypot(y - a.1 - along.1 * t) <= width / 2.0 + 0.8
        }
        Item::Halo { .. } | Item::Wash { .. } => false,
    }
}

impl Herbert {
    /// A point of the window in his drawing's units, where his card was last drawn.
    pub fn in_his_units(&self, at: Vec2) -> Option<(f32, f32)> {
        let shown = self.shown.borrow();
        let (_, card, scale) = shown.as_ref()?;
        Some((100.0 + (at.x - card.center().x) / scale, TOP + (at.y - card.min.y) / scale))
    }

    /// The number on his bag: written onto the red dot his drawing has there (it stands at 136, 136, and goes
    /// with his body as he breathes and wiggles). Up to 99.
    pub fn badge(&self, ui: &mut Ui, waiting: u32) {
        if waiting == 0 {
            return;
        }
        let shown = self.shown.borrow();
        let Some((parts, card, scale)) = shown.as_ref() else { return };
        // (the dot itself, among his things: the piece of his bag that stands there)
        let dot = parts.iter().find_map(|(part, time)| {
            part.things.iter().filter(|thing| thing.part.as_deref() == Some("bag")).find_map(|thing| {
                let (x, y) = match &thing.item {
                    Item::Dot { x, y, .. } => (*x, *y),
                    Item::Body { pieces, .. } if pieces.len() == 1 => (pieces[0].x, pieces[0].y),
                    _ => return None,
                };
                ((x - 136.0).abs() < 2.0 && (y - 136.0).abs() < 2.0).then(|| {
                    let (over, _) = moved(thing, &part.motions, *time);
                    over.map_or((x, y), |over| (over.sx * x + over.kx * y + over.tx, over.ky * x + over.sy * y + over.ty))
                })
            })
        });
        let Some((x, y)) = dot else { return };
        let at = vec2(card.center().x + (x - 100.0) * scale, card.min.y + (y - TOP) * scale);
        let number = ui.layout_text(&waiting.min(99).to_string(), &TextStyle::new((if waiting < 10 { 7.4 } else { 6.2 }) * *scale).weight(Weight::Bold));
        ui.painter().text(vec2(at.x - number.size.x / 2.0, at.y - number.size.y / 2.0), &number, Color::WHITE);
    }

    /// What a point of the window lies on, from the top down: the first thing around him that he can tell about,
    /// or the first part of him. What only drifts by (a snowflake) and a constellation's wide patch of sky give
    /// way to whatever else lies there: a part of him under the flake, the moon in the constellation. `None`:
    /// the point is not on his card, or on nothing of either. (nature.rs: `under`)
    pub fn under(&self, at: Vec2) -> Option<Under> {
        let shown = self.shown.borrow();
        let (parts, card, scale) = shown.as_ref()?;
        if !card.contains(at) {
            // (beside his card: what has left it, the vine's shoots and the nasturtium's, can be asked about too)
            let time = self.frozen.unwrap_or(0.0);
            return self.left.borrow().iter().find_map(|(part, corner, scale)| {
                let (x, y) = ((at.x - corner.x) / scale, (at.y - corner.y) / scale);
                part.things.iter().rev().filter(|thing| thing.tell.is_some()).find(|thing| {
                    let (over, shows) = moved(thing, &part.motions, time);
                    shows >= 0.05 && covers(thing, &over, x, y)
                })
            }).and_then(|thing| thing.tell.as_ref().map(|told| Under::Thing(told.to_string())));
        }
        let (x, y) = (100.0 + (at.x - card.center().x) / scale, TOP + (at.y - card.min.y) / scale);
        let mut faint = None;
        for (part, time) in parts.iter().rev() {
            for thing in part.things.iter().rev().filter(|thing| thing.tell.is_some() || thing.part.is_some()) {
                let (over, shows) = moved(thing, &part.motions, *time);
                if shows < 0.05 || !covers(thing, &over, x, y) {
                    continue;
                }
                match (&thing.tell, &thing.part) {
                    (Some(thing), _) if LIGHT.contains(&&**thing) || sky::CONSTELLATIONS.iter().any(|one| one.name == &**thing) => {
                        faint.get_or_insert_with(|| thing.to_string());
                    }
                    (Some(thing), _) => return Some(Under::Thing(thing.to_string())),
                    (None, Some(part)) => return Some(Under::Part(part.to_string())),
                    (None, None) => {}
                }
            }
        }
        faint.map(Under::Thing)
    }

    /// How far his pupils are moved at this moment, in his units: towards the pointer or the place a reaction
    /// turns them to, and there in a sixth of a second, not at once.
    fn look(&self, ui: &mut Ui, card: Rect, scale: f32, mood: &str, glance: Option<(f32, f32)>, time: f32) -> (f32, f32) {
        let is = |word: &str| mood.split_whitespace().any(|one| one == word);
        // (his eyes in the window: in his drawing they are at 100, 68)
        let eyes = vec2(card.center().x, card.min.y + (68.0 - TOP) * scale);
        let outside = vec2(f32::NAN, f32::NAN);
        let pointer = Some(ui.ctx.pointer_or(outside)).filter(|at| at.x.is_finite());
        let seen = match (pointer, self.pointer.get()) {
            (Some(at), Some((was, since))) if at == was => Some((at, since)),
            (Some(at), _) => Some((at, time)),
            (None, _) => None,
        };
        self.pointer.set(seen);
        // He follows the pointer only while nothing else is going on. While he says something (an announcement,
        // an explanation) he looks straight at whoever reads it; in a reaction without words his eyes go where the
        // reaction turns them, if it turns them. (Tobi, 2026-12-25: "Herbert shall only follow the cursor when in
        // idle, but when he is announcing or explaining something, he looks straight".)
        // And while he is his quiet self: a place he was given to look at comes first (somebody clicked there; his
        // eyes wander there), then the pointer, for a few seconds after it last moved. (mod.rs: `refresh_gaze`)
        let given = glance.map(|(x, y)| vec2(card.center().x + (x - 100.0) * scale, card.min.y + (y - TOP) * scale));
        let towards = if is("is-asleep") || is("is-speaking") {
            None
        } else if is("is-reacting") {
            given
        } else {
            given.or(seen.filter(|(_, since)| time - since < LOOKS_FOR).map(|(at, _)| at))
        };
        let wanted = towards.map_or((0.0, 0.0), |at| (((at.x - eyes.x) / FAR.0).clamp(-1.0, 1.0), ((at.y - eyes.y) / FAR.1).clamp(-1.0, 1.0)));
        let ((x, y), last) = self.looks.get();
        // (in a picture of one moment they are there at once)
        let near = if self.frozen.is_some() { 1.0 } else { 1.0 - (-((time - last).clamp(0.0, 1.0)) / 0.06).exp() };
        let now = (x + (wanted.0 - x) * near, y + (wanted.1 - y) * near);
        let there = (now.0 - wanted.0).abs() < 0.004 && (now.1 - wanted.1).abs() < 0.004;
        self.looks.set((if there { wanted } else { now }, time));
        // His head leans after his eyes, more slowly (the simple window's 420 ms).
        let (head_x, head_y) = self.leans.get();
        let slower = if self.frozen.is_some() { 1.0 } else { 1.0 - (-((time - last).clamp(0.0, 1.0)) / 0.14).exp() };
        let head = (head_x + (wanted.0 - head_x) * slower, head_y + (wanted.1 - head_y) * slower);
        let rests = (head.0 - wanted.0).abs() < 0.004 && (head.1 - wanted.1).abs() < 0.004;
        self.leans.set(if rests { wanted } else { head });
        let there = there && rests;
        if !there || towards.is_some() && !is("is-reacting") {
            // (his eyes are on their way; or the moment comes at which he looks ahead again)
            ui.ctx.request_repaint_after(std::time::Duration::from_millis(if there { 500 } else { 33 }));
        }
        // (curious, or with the pointer on him, he looks harder; worried, less)
        let eager = if is("is-curious") || pointer.is_some_and(|at| card.contains(at)) { 1.2 } else if is("is-worried") { 0.6 } else { 1.0 };
        pupils(now, eager)
    }
}

/// How far his pupils are moved, in his units, when his eyes are turned so far (-1 to 1 each way) and he looks
/// so hard: never farther from the eye's middle than the farthest, whichever way he looks.
fn pupils(turned: (f32, f32), eager: f32) -> (f32, f32) {
    let (x, y) = (turned.0 * PUPILS_GO.0 * eager, turned.1 * PUPILS_GO.1 * eager);
    let far = x.hypot(y);
    if far > PUPILS_FARTHEST { (x * PUPILS_FARTHEST / far, y * PUPILS_FARTHEST / far) } else { (x, y) }
}

/// One colour (0 to 1 each) after Tobi's correction.
fn graded(rgb: [f32; 3]) -> [f32; 3] {
    let light = |c: [f32; 3]| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
    let was = light(rgb);
    let at = (was.clamp(0.0, 1.0) * 4.0).min(3.999);
    let (low, part) = (at as usize, at.fract());
    let now = CURVE[low] + (CURVE[low + 1] - CURVE[low]) * part;
    let dimmed = rgb.map(|c| c * now / was.max(1e-4));
    let (grey, most, least) = (light(dimmed), dimmed.iter().copied().fold(0.0, f32::max), dimmed.iter().copied().fold(1.0, f32::min));
    let strength = if most > 1e-6 { (most - least) / most } else { 0.0 };
    let more = 1.0 + SATURATION + VIBRANCE * (1.0 - strength);
    let out = dimmed.map(|c| grey + (c - grey) * more);
    let grey = light(out);
    out.map(|c| ((grey + (c - grey) * EXTRA.0) * EXTRA.1).clamp(0.0, 1.0))
}

/// A colour of the drawing (0 to 255 each) as the glass paints it.
fn colour(rgb: [f32; 3], alpha: f32) -> Color {
    let [r, g, b] = graded(rgb.map(|c| c / 255.0));
    Color::rgb(r, g, b).alpha(alpha)
}

/// A colour made stronger (`more` > 1) or quieter, and brighter or darker: for telling fruit from leaf.
fn tuned(rgb: [f32; 3], more: f32, brighter: f32) -> [f32; 3] {
    let grey = 0.299 * rgb[0] + 0.587 * rgb[1] + 0.114 * rgb[2];
    rgb.map(|c| ((grey + (c - grey) * more) * brighter).clamp(0.0, 255.0))
}

/// How a glass changes the colours of its pieces: stronger, and brighter.
fn tuning(glass: Glassy) -> (f32, f32) {
    match glass {
        Glassy::Milk | Glassy::Clear => (1.0, 1.0),
        Glassy::Tinted => (1.25, 1.0),
        Glassy::Vivid => (1.45, 1.0),
        Glassy::Leaf => (1.2, 0.74),
        Glassy::Lit => (1.5, 1.08),
        Glassy::Ripe => (1.45, 1.06),
    }
}

/// The glass of a body, sized for pieces of about `size` points. (The presets lift whatever lies behind the glass
/// towards white, which suits a button over a page but washes a garden out: here the dark behind the glass stays
/// dark, and its colour is its own.)
fn material(glass: Glassy, size: f32) -> Material {
    let k = (size / 44.0).clamp(0.12, 1.2);
    let range = |low: f32, high: f32| ((low, high), (low, high));
    let plain = Material { glass_tint_response: 0.0, ..Material::REGULAR };
    match glass {
        Glassy::Milk => {
            let (light_range, dark_range) = range(0.93, 1.0);
            Material { blur: 6.0, saturation: 0.6, light_range, dark_range, rim: 0.7, rim_base: 0.3, dark_edge: 0.75, inner_glow: 0.1, inner_shadow: 0.34, shadow: 0.5, shadow_radius: 7.0, shadow_y: 2.5, shadow_tint: 0.2, tint_follow: 0.0, dispersion: 0.0, ..plain }.scaled(k)
        }
        Glassy::Vivid => {
            let (light_range, dark_range) = range(0.5, 1.0);
            Material { blur: 3.0, saturation: 1.7, light_range, dark_range, rim: 0.95, rim_base: 0.3, dark_edge: 0.6, inner_glow: 0.22, inner_shadow: 0.22, shadow: 0.42, shadow_radius: 6.0, shadow_y: 2.0, tint_follow: 0.0, dispersion: 0.12, ..plain }.scaled(k)
        }
        Glassy::Tinted => {
            let (light_range, dark_range) = range(0.12, 0.95);
            Material { blur: 2.4, saturation: 1.6, light_range, dark_range, rim: 0.8, rim_base: 0.24, dispersion: 0.22, inner_glow: 0.18, inner_shadow: 0.1, shadow: 0.2, tint_follow: 0.45, ..plain }.scaled(k)
        }
        Glassy::Leaf => {
            let (light_range, dark_range) = range(0.04, 0.7);
            Material { blur: 2.0, saturation: 1.5, light_range, dark_range, rim: 0.5, rim_base: 0.14, dark_edge: 0.34, inner_glow: 0.08, inner_shadow: 0.16, shadow: 0.24, tint_follow: 0.3, ..plain }.scaled(k)
        }
        // (the lens over each eye: black stays black under it)
        Glassy::Clear => Material { light_range: (0.0, 1.0), dark_range: (0.0, 1.0), inner_glow: 0.06, glass_tint_response: 0.0, ..Material::LENS }.scaled(k),
        Glassy::Lit | Glassy::Ripe => {
            let (light_range, dark_range) = range(if glass == Glassy::Ripe { 0.5 } else { 0.55 }, 1.0);
            Material { blur: 2.0, saturation: 1.9, light_range, dark_range, rim: 1.0, rim_base: 0.55, dark_edge: 0.0, inner_glow: 0.3, inner_shadow: 0.0, shadow: 0.0, tint_follow: 0.0, ..plain }.scaled(k)
        }
    }
}

/// A thing as it stands at a moment: moved by the motions it takes part in, and how much of it shows.
fn moved(thing: &Thing, motions: &[Motion], time: f32) -> (Option<tiny_skia::Transform>, f32) {
    moved_blinking(thing, motions, time, NO_BLINK)
}

/// The same; `blink`: how long ago his last blink began (what runs once in a while, his lids, goes by that clock).
fn moved_blinking(thing: &Thing, motions: &[Motion], time: f32, blink: f32) -> (Option<tiny_skia::Transform>, f32) {
    if thing.moves.is_empty() {
        return (None, 1.0);
    }
    let (mut all, mut shows, mut still) = (tiny_skia::Transform::identity(), 1.0, true);
    for index in thing.moves.iter() {
        let Some(motion) = motions.get(*index) else { continue };
        let (pose, part) = motion.animation.at(if motion.animation.every.is_some() { blink } else { time });
        shows *= part;
        if pose != motion.animation.rest {
            // (the outermost first: what stands inside has moved before its surroundings move it along)
            all = all.pre_concat(motion.moved(pose));
            still = false;
        }
    }
    (if still { None } else { Some(all) }, shows)
}

/// Paints a card's parts into its place, each so many seconds into its movements: `scale` points to one of his
/// units, his middle in the card's middle.
///
/// How far his head leans (-1 to 1 each way, after what he looks at), and whether his ears lean with it.
#[derive(Clone, Copy)]
pub struct Leaning {
    pub head: (f32, f32),
    pub ears: bool,
    /// How long ago his last blink began, in seconds.
    pub blink: f32,
}

impl Default for Leaning {
    fn default() -> Leaning {
        Leaning { head: (0.0, 0.0), ears: false, blink: NO_BLINK }
    }
}

/// How far his head goes and turns when it leans all the way, in his units and degrees, and his ears on it; and
/// the points they turn round. (The simple window: herbert.css `.head`, `--hx`, `--hy`, `--hr`, `--ear`.)
const HEAD_GOES: (f32, f32, f32) = (2.6, 1.6, 4.0);
const EARS_TURN: f32 = 3.0;
const HEAD_TURNS_ROUND: (f32, f32) = (100.0, 100.0);
const EARS_TURN_ROUND: [(f32, f32); 2] = [(78.0, 50.0), (122.0, 50.0)];

/// `look`: how far his pupils are moved, in his units. `leaning`: his head and ears after what he looks at.
pub fn paint(ui: &mut Ui, card: Rect, parts: &[(&Part, f32)], scale: f32, look: (f32, f32), leaning: Leaning) {
    paint_from(ui, vec2(card.center().x - 100.0 * scale, card.min.y - TOP * scale), Some(card), parts, scale, look, leaning);
}

/// The same from a point of the window at which the drawing's (0, 0) lies; cut to the card's rounded shape, or
/// (what has left the card) to nothing.
fn paint_from(ui: &mut Ui, origin: Vec2, card: Option<Rect>, parts: &[(&Part, f32)], scale: f32, look: (f32, f32), leaning: Leaning) {
    let place = |x: f32, y: f32, w: f32, h: f32| Rect::from_center_size(vec2(origin.x + x * scale, origin.y + y * scale), vec2(w * scale, h * scale));
    let oval = |rect: Rect| {
        let small = rect.width().min(rect.height());
        Corner::Stretched { base: vec2(small, small), power: 2.0 }
    };
    // A point, and a size, after a thing's movement (sizes grow with it, each way by itself: a wing that folds).
    let point = |over: &Option<tiny_skia::Transform>, x: f32, y: f32| over.map_or((x, y), |over| (over.sx * x + over.kx * y + over.tx, over.ky * x + over.sy * y + over.ty));
    let size = |over: &Option<tiny_skia::Transform>, w: f32, h: f32| over.map_or((w, h), |over| (w * over.sx.hypot(over.ky), h * over.kx.hypot(over.sy)));
    let shape = |piece: &Piece, glass: Glassy, over: &Option<tiny_skia::Transform>| {
        let ((x, y), (w, h)) = (point(over, piece.x, piece.y), size(over, piece.w, piece.h));
        let rect = place(x, y, w, h);
        let corner = match piece.form {
            Form::Oval => oval(rect),
            Form::Bar(radius) => Corner::Radius(radius * scale),
        };
        let (more, brighter) = tuning(glass);
        GlassShape::new(rect, corner).tint((piece.strength > 0.0).then(|| colour(tuned(piece.colour, more, brighter), piece.strength.min(1.0))))
    };
    // Where each thing is at this moment; then the bodies of glass are made ready (each is told what lies behind
    // it); then everything is painted, cut to the card's rounded shape.
    let things: Vec<&Thing> = parts.iter().flat_map(|(part, _)| part.things.iter()).collect();
    // His head's lean: a little towards what he looks at, turned a little round his neck; and each ear a little more.
    let (nx, ny) = leaning.head;
    let leans = (nx, ny) != (0.0, 0.0);
    let round = |(x, y): (f32, f32), degrees: f32| tiny_skia::Transform::from_rotate_at(degrees, x, y);
    let head = round(HEAD_TURNS_ROUND, nx * HEAD_GOES.2).post_translate(nx * HEAD_GOES.0, ny * HEAD_GOES.1);
    let lean_of = |lean: crate::drops::Lean| match lean {
        crate::drops::Lean::No => None,
        _ if !leans => None,
        crate::drops::Lean::Head => Some(head),
        crate::drops::Lean::EarLeft | crate::drops::Lean::EarRight if !leaning.ears => Some(head),
        crate::drops::Lean::EarLeft => Some(round(EARS_TURN_ROUND[0], nx * EARS_TURN).post_concat(head)),
        crate::drops::Lean::EarRight => Some(round(EARS_TURN_ROUND[1], nx * EARS_TURN).post_concat(head)),
    };
    let turned = |thing: &Thing, (over, shows): (Option<tiny_skia::Transform>, f32)| {
        // (a pupil goes where he looks, after whatever else moves it; and then his head leans, with all that is on it)
        let over = if thing.pupil && look != (0.0, 0.0) { Some(over.unwrap_or_default().post_translate(look.0, look.1)) } else { over };
        match lean_of(thing.lean) {
            Some(lean) => (Some(over.unwrap_or_default().post_concat(lean)), shows),
            None => (over, shows),
        }
    };
    let stands: Vec<(Option<tiny_skia::Transform>, f32)> = parts.iter().flat_map(|(part, time)| part.things.iter().map(|thing| turned(thing, moved_blinking(thing, &part.motions, *time, leaning.blink)))).collect();
    // What of it is in view: his garden is built for the widest card, and what stands beyond the card's edges as
    // it is now is neither made ready nor painted.
    let in_view: Vec<bool> = match card {
        None => vec![true; things.len()],
        Some(card) => {
            let (left, right) = ((card.min.x - origin.x) / scale, (card.max.x - origin.x) / scale);
            let within = |x: f32, half: f32| x + half >= left && x - half <= right;
            things
                .iter()
                .zip(&stands)
                .map(|(thing, (over, _))| match &thing.item {
                    Item::Body { pieces, .. } => pieces.iter().any(|piece| within(point(over, piece.x, piece.y).0, size(over, piece.w, piece.h).0 / 2.0 + 3.0)),
                    Item::Halo { x, y, w, h, soft, .. } => within(point(over, *x, *y).0, size(over, *w, *h).0 / 2.0 + soft * 2.0),
                    Item::Dot { x, y, w, h, .. } => within(point(over, *x, *y).0, size(over, *w, *h).0 / 2.0 + 1.0),
                    Item::Line { from, to, width, .. } => {
                        let (from, to) = (point(over, from.0, from.1).0, point(over, to.0, to.1).0);
                        within((from + to) / 2.0, (from - to).abs() / 2.0 + width)
                    }
                    Item::Wash { .. } | Item::Hit { .. } => true,
                })
                .collect()
        }
    };
    let mut bodies: Vec<Option<Glass>> = Vec::with_capacity(things.len());
    for ((thing, (over, _)), in_view) in things.iter().zip(&stands).zip(&in_view) {
        bodies.push(match &thing.item {
            Item::Body { pieces, glass, fuse } if !pieces.is_empty() && *in_view => {
                let size = pieces.iter().map(|piece| piece.w.min(piece.h)).fold(0.0, f32::max) * scale;
                // His pieces are not made ready by rust-glass ("prepare_glass"): that measures what lies behind each
                // piece in every frame and lets its shadow follow the measurement, and because he moves the
                // measurement never comes to rest, so the window was drawn anew as fast as the screen allows (60 to
                // 120 times a second, counted) where 30 are asked for. They are dark glass with an even shadow.
                Some(Glass::group(pieces.iter().map(|piece| shape(piece, *glass, over)).collect(), material(*glass, size)).fuse(fuse * scale).darkness(1.0))
            }
            _ => None,
        });
    }
    let no_fade = rust_glass::paint::Feather { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 };
    let mut painter = ui.painter();
    let all = |painter: &mut rust_glass::paint::Painter| {
        for (((thing, body), (over, shows)), in_view) in things.iter().zip(&bodies).zip(&stands).zip(&in_view) {
            if !in_view {
                continue;
            }
            let one = |painter: &mut rust_glass::paint::Painter| match &thing.item {
                Item::Body { pieces, glass, .. } => {
                    let Some(body) = body else { return };
                    if matches!(glass, Glassy::Lit | Glassy::Ripe) {
                        // (what is lit throws a little of its light around itself; ripe fruit more, and further)
                        let (reach, bright, more) = if *glass == Glassy::Ripe { (0.55, 0.4, 1.05) } else { (0.45, 0.5, 1.1) };
                        let (mut left, mut top, mut right, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                        let (mut sum, mut weight) = ([0.0f32; 3], 0.0f32);
                        for piece in pieces {
                            let ((x, y), (w, h)) = (point(over, piece.x, piece.y), size(over, piece.w, piece.h));
                            (left, top) = (left.min(x - w / 2.0), top.min(y - h / 2.0));
                            (right, bottom) = (right.max(x + w / 2.0), bottom.max(y + h / 2.0));
                            let (area, rgb) = (piece.w * piece.h, tuned(piece.colour, 1.5, more));
                            (sum, weight) = ([sum[0] + rgb[0] * area, sum[1] + rgb[1] * area, sum[2] + rgb[2] * area], weight + area);
                        }
                        let small = (right - left).min(bottom - top);
                        painter.shadow(place((left + right) / 2.0, (top + bottom) / 2.0, right - left, bottom - top), Corner::Capsule, (small * reach).clamp(1.2, 9.0) * scale, colour(sum.map(|sum| sum / weight.max(1e-6)), bright * shows));
                    }
                    painter.glass(body);
                }
                Item::Halo { x, y, w, h, colour: rgb, alpha, soft } => {
                    let ((x, y), (w, h)) = (point(over, *x, *y), size(over, *w, *h));
                    painter.shadow(place(x, y, w, h), Corner::Capsule, soft * scale, colour(*rgb, alpha * shows));
                }
                Item::Line { from, to, width, colour: rgb, alpha } => {
                    let (from, to, (width, _)) = (point(over, from.0, from.1), point(over, to.0, to.1), size(over, *width, *width));
                    painter.line(vec2(origin.x + from.0 * scale, origin.y + from.1 * scale), vec2(origin.x + to.0 * scale, origin.y + to.1 * scale), width * scale, colour(*rgb, alpha * shows));
                }
                Item::Dot { x, y, w, h, colour: rgb, alpha } => {
                    let ((x, y), (w, h)) = (point(over, *x, *y), size(over, *w, *h));
                    let rect = place(x, y, w, h);
                    painter.fill(rect, oval(rect), colour(*rgb, alpha * shows));
                }
                Item::Hit { .. } => {}
                // (a wash is the sky's colour: it reaches from one edge of the card to the other, however much wider
                // than the drawing the card is)
                Item::Wash { x, y, w, h, top, bottom } => {
                    let rect = place(x + w / 2.0, y + h / 2.0, *w, *h);
                    let rect = card.map_or(rect, |card| Rect { min: vec2(card.min.x.min(rect.min.x), rect.min.y), max: vec2(card.max.x.max(rect.max.x), rect.max.y) });
                    painter.gradient(rect, 0.0, colour(top.0, top.1), colour(bottom.0, bottom.1), vec2(0.0, 1.0));
                }
            };
            match thing.cut {
                // (what moves behind a cut that stands still: his eyelid behind the eye's opening)
                Some(cut) => {
                    // (the opening is on his head, and leans with it)
                    let (x, y) = point(&lean_of(thing.lean), cut.x, cut.y);
                    let rect = place(x, y, cut.w, cut.h);
                    let behind = painter.add_mask(rect, if cut.oval { oval(rect) } else { Corner::Radius(0.0) }, false, no_fade);
                    painter.with_mask(behind, one);
                }
                None => one(painter),
            }
        }
    };
    match card {
        Some(card) => {
            let mask = painter.add_mask(card, 16.0, false, no_fade);
            painter.with_mask(mask, all);
        }
        None => all(&mut painter),
    }
}

/// His speech bubble over his card: its foot a little above his horn, as high as its whole text needs (so that it
/// does not grow while it is typed), and higher than the card if it has to be.
pub fn bubble(ui: &mut Ui, card: Rect, typed: &str, whole: &str, dark: bool) {
    let style = TextStyle { wrap: Some(card.width() - 44.0), ..TextStyle::new(12.5).weight(Weight::Medium) };
    let (room, shown) = (ui.layout_text(whole, &style), ui.layout_text(typed, &style));
    let rect = bubble_place(ui, card, whole);
    let (ground, ink, edge) = if dark { (Color::hex(0x211d2e), Color::WHITE.alpha(0.94), Color::hex(0x8f76ff).alpha(0.5)) } else { (Color::WHITE, Color::hex(0x262a33), Color::hex(0x6e59ca).alpha(0.34)) };
    let mut painter = ui.painter();
    painter.shadow(rect, 13.0, 7.0, Color::BLACK.alpha(0.28));
    // (its little point, towards him: a few lines, each shorter than the one above)
    for step in 0..6 {
        let (half, y) = (6.0 - step as f32, rect.max.y - 0.5 + step as f32);
        painter.line(vec2(rect.center().x - half, y), vec2(rect.center().x + half, y), 1.4, if step == 5 { edge } else { ground });
    }
    painter.fill(rect.expand(1.0), 14.0, edge);
    painter.fill(rect, 13.0, ground);
    for step in 0..5 {
        let (half, y) = (5.0 - step as f32, rect.max.y - 0.6 + step as f32);
        painter.line(vec2(rect.center().x - half, y), vec2(rect.center().x + half, y), 1.4, ground);
    }
    painter.text(vec2(rect.center().x - room.size.x / 2.0, rect.center().y - room.size.y / 2.0), &shown, ink);
}

/// Where his speech bubble stands for a text (the pointer on it holds it, a click on it takes it away).
pub fn bubble_place(ui: &mut Ui, card: Rect, whole: &str) -> Rect {
    let style = TextStyle { wrap: Some(card.width() - 44.0), ..TextStyle::new(12.5).weight(Weight::Medium) };
    let room = ui.layout_text(whole, &style);
    let size = vec2((room.size.x + 24.0).max(56.0), room.size.y + 16.0);
    let foot = card.min.y + (2.0 - TOP) * (card.height() / HEIGHT) - 9.0;
    Rect::from_center_size(vec2(card.center().x, foot - size.y / 2.0), size)
}

/// A card alone, as wide as given, for a picture of it (main.rs).
pub struct Alone {
    pub card: Card,
    /// The moment of its movements, in seconds.
    pub time: f32,
    /// How far his eyes are turned and his head leans with them (-1 to 1 each way).
    pub turned: (f32, f32),
}

impl App for Alone {
    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        let screen = ctx.screen;
        ctx.background().gradient(screen.expand(64.0), 0.0, Color::hex(0x34246f), Color::hex(0x241650), vec2(0.0, 1.0));
        let parts: Vec<(&Part, f32)> = self.card.parts.iter().map(|part| (&**part, self.time)).collect();
        region(ctx, "card", screen, |ui| paint(ui, screen, &parts, screen.height() / HEIGHT, pupils(self.turned, 1.0), Leaning { head: self.turned, ears: true, blink: NO_BLINK }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moment(date: (i32, u32, u32), hour: u32) -> Moment {
        // (the side panel's card: 231 points wide and 250 high)
        let scale = CARD_HEIGHT / HEIGHT;
        Moment { date, hour, minute: 0, place: (50.9, 10.0), ahead: 1.0, width: (231.0 / scale).round() as u32, glass_from: THINNEST_GLASS / scale }
    }

    /// His card can be built for every season, by day and by night, and he is on it: his white coat (several bodies
    /// of milk glass), his two eyes under their lenses, and the black of his eyes as paint under them.
    #[test]
    fn his_card_is_built_for_every_season() {
        for (date, hour) in [((2027, 1, 15), 9), ((2027, 4, 28), 12), ((2027, 8, 8), 11), ((2027, 9, 8), 15), ((2027, 10, 27), 18), ((2027, 12, 24), 22)] {
            let card = build(&moment(date, hour), "").unwrap_or_else(|error| panic!("{date:?} {hour}: {error}"));
            let things: Vec<&Thing> = card.parts.iter().flat_map(|part| part.things.iter()).collect();
            let items: Vec<&Item> = things.iter().map(|thing| &thing.item).collect();
            let of = |wanted: Glassy| items.iter().filter(|item| matches!(item, Item::Body { glass, .. } if *glass == wanted)).count();
            assert!(of(Glassy::Milk) >= 5 && of(Glassy::Clear) == 2 && of(Glassy::Vivid) >= 4, "{date:?} {hour}: milk {} clear {} vivid {}", of(Glassy::Milk), of(Glassy::Clear), of(Glassy::Vivid));
            let black = items.iter().any(|item| matches!(item, Item::Dot { colour, .. } if colour.iter().all(|part| *part < 20.0)));
            assert!(black, "{date:?} {hour}: the black of his eyes");
            let (bodies, drops) = card.parts.iter().map(|part| drops::count(&part.things)).fold((0, 0), |sum, one| (sum.0 + one.0, sum.1 + one.1));
            assert!(bodies < 400 && drops < 4000, "{date:?} {hour}: {bodies} bodies, {drops} drops");
        }
    }

    /// Ripe fruit lights up, fruit that still grows does not: the grapes on 8 September and on 8 August.
    #[test]
    fn ripe_fruit_is_lit_and_unripe_fruit_is_not() {
        let ripe = |date| build(&Moment { width: 375, glass_from: 1.2, ..moment(date, 12) }, "").expect("a card").parts.iter().flat_map(|part| part.things.iter()).filter(|thing| matches!(thing.item, Item::Body { glass: Glassy::Ripe, .. })).count();
        let (august, september) = (ripe((2027, 8, 8)), ripe((2027, 9, 8)));
        assert!(september > august + 40, "ripe bodies: {august} in August, {september} in September");
    }

    #[test]
    fn the_correction_deepens_the_middle_and_keeps_white_white() {
        let grey = graded([0.5, 0.5, 0.5]);
        assert!(grey[0] < 0.4 && (grey[0] - grey[2]).abs() < 1e-4);
        assert!(graded([1.0, 1.0, 1.0])[0] > 0.9 && graded([0.0, 0.0, 0.0])[0] < 0.01);
        // (a dull colour gains more than a strong one)
        let gain = |rgb: [f32; 3]| {
            let out = graded(rgb);
            let strength = |c: [f32; 3]| (c.iter().copied().fold(0.0, f32::max) - c.iter().copied().fold(1.0, f32::min)) / c.iter().copied().fold(0.0, f32::max);
            strength(out) / strength(rgb)
        };
        assert!(gain([0.7, 0.6, 0.6]) > gain([0.9, 0.2, 0.2]));
    }
}

#[cfg(test)]
mod moving {
    use super::*;

    /// In a low card, which is much wider than his surroundings are drawn, the sky is still one wash from edge to
    /// edge, and nothing large and round stands in it (the sky had become a block with edges, and the sun's and
    /// the moon's glow discs on it: what looked like ghosts while the window was made lower).
    #[test]
    fn a_low_card_has_its_whole_sky() {
        for width in [223, 400, 900] {
            let card = build(&Moment { date: (2026, 12, 23), hour: 17, minute: 39, place: (50.9, 10.0), ahead: 1.0, width, glass_from: 4.8 }, "").expect("a card");
            let things = || card.parts.iter().flat_map(|part| part.things.iter());
            assert!(things().any(|thing| matches!(thing.item, Item::Wash { .. })), "{width}: no wash");
            let blocks = things().filter(|thing| matches!(&thing.item, Item::Body { pieces, .. } if pieces.iter().any(|piece| piece.w > 150.0 && piece.h > 100.0))).count();
            assert_eq!(blocks, 0, "{width}: the sky as a block");
        }
    }

    /// He blinks: for a moment each eyelid comes down over its eye (21 of his units), and is up again; it is
    /// painted cut to the eye's round opening. When, his mind says (mind.rs). And the plants beside him sway.
    #[test]
    fn he_blinks_and_his_garden_sways() {
        let card = build(&Moment { date: (2027, 8, 8), hour: 11, minute: 0, place: (50.9, 10.0), ahead: 1.0, width: 375, glass_from: 1.2 }, "").expect("a card");
        let him = &card.parts[1];
        let lids: Vec<&Thing> = him.things.iter().filter(|thing| thing.moves.iter().any(|index| him.motions[*index].animation.every.is_some())).collect();
        assert_eq!(lids.len(), 2);
        for lid in lids {
            assert!(lid.cut.is_some_and(|cut| cut.oval && (cut.w - 17.0).abs() < 0.5));
            // (its own movement, apart from his breathing, which moves it along with all of him)
            let blink = lid.moves.iter().map(|index| &him.motions[*index]).find(|motion| motion.animation.every.is_some()).expect("its blink");
            let down = |time: f32| blink.moved(blink.animation.at(time).0).ty;
            // (in the middle of a blink it is down; after it, it is where the still card has it)
            assert!((down(0.09) - 21.0).abs() < 0.1 && down(2.0).abs() < 0.1 && down(NO_BLINK).abs() < 0.1, "{} {} {}", down(0.09), down(2.0), down(NO_BLINK));
            // (the lids go by a clock of their own, which his mind sets: nine hundredths of a second after a blink
            // began they are down, whatever the card's own time is; and without a blink they are up)
            assert!(moved_blinking(lid, &him.motions, 7.0, 0.09).0.is_some_and(|over| over.ty > 15.0));
            assert!(moved(lid, &him.motions, 0.09).0.is_none_or(|over| over.ty.abs() < 0.1));
        }
        // something of the garden is elsewhere a second later, and nothing that has no motion ever is
        let elsewhere: usize = card.parts.iter().map(|part| part.things.iter().filter(|thing| moved(thing, &part.motions, 1.0).0 != moved(thing, &part.motions, 2.0).0).count()).sum();
        assert!(elsewhere > 200, "{elsewhere} things move");
        assert!(card.parts.iter().all(|part| part.things.iter().filter(|thing| thing.moves.is_empty()).all(|thing| moved(thing, &part.motions, 1.7) == (None, 1.0))));
    }

    /// His eyes: happy, they are open under their lenses and shine (in glass on purpose, see IN_GLASS), and he
    /// goes on blinking; asleep, they are shut, with no lens over them and no blink to open them.
    #[test]
    fn happy_eyes_shine_and_sleeping_eyes_are_shut() {
        let moment = Moment { date: (2027, 8, 8), hour: 11, minute: 0, place: (50.9, 10.0), ahead: 1.0, width: 223, glass_from: 4.8 };
        let eyes = |mood: &str| {
            let him = himself(&moment, mood).expect("him");
            let lenses = him.things.iter().filter(|thing| matches!(thing.item, Item::Body { glass: Glassy::Clear, .. })).count();
            let blinks = him.motions.iter().filter(|motion| motion.animation.every.is_some()).count();
            // (how large his eyes' highlights are: the white dots at his eyes, 84 and 116 across, 68 down)
            let shine: f32 = him.things.iter().filter_map(|thing| match thing.item {
                Item::Dot { x, y, w, colour, .. } if colour.iter().all(|part| *part > 250.0) && (y - 68.0).abs() < 9.0 && ((x - 84.0).abs() < 9.0 || (x - 116.0).abs() < 9.0) && w < 8.0 => Some(w),
                _ => None,
            }).sum();
            (lenses, blinks, shine)
        };
        let (resting, happy, asleep) = (eyes("is-idle"), eyes("is-reacting react-delivered is-content prop-envelope"), eyes("is-asleep"));
        assert_eq!((resting.0, resting.1), (2, 2));
        assert_eq!((happy.0, happy.1), (2, 2));
        assert!(happy.2 > resting.2 * 1.4, "his highlights: {} resting, {} happy", resting.2, happy.2);
        assert_eq!((asleep.0, asleep.1), (0, 0));
    }

    /// A reaction changes him: what his drawing wears for "poke" gives him another face than his resting one, and
    /// his garden is not built anew for it.
    #[test]
    fn the_cards_words_do_not_make_all_of_him_a_light() {
        // (after a sync the card wears "prop-sparkles": his sparkles are lights, his coat is not)
        let moment = Moment { date: (2026, 12, 24), hour: 22, minute: 0, place: (50.9, 10.0), ahead: 1.0, width: 223, glass_from: 4.8 };
        let synced = neutron_ui::herbert::reactions::reaction("synced").expect("a sync").classes().join(" ");
        assert!(synced.contains("sparkles"), "{synced}");
        let lit = |part: &Part| part.things.iter().filter(|thing| matches!(&thing.item, Item::Body { glass: Glassy::Lit, .. })).count();
        let coat = |part: &Part| part.things.iter().filter(|thing| matches!(&thing.item, Item::Body { glass: Glassy::Milk, .. })).count();
        let (resting, happy) = (himself(&moment, "is-idle").expect("him"), himself(&moment, &synced).expect("him, after a sync"));
        assert!(coat(&resting) >= 3 && coat(&happy) >= 3, "his white coat stays porcelain: {} resting, {} after a sync", coat(&resting), coat(&happy));
        assert!(lit(&happy) <= lit(&resting) + 6, "only his sparkles are new lights: {} resting, {} after a sync", lit(&resting), lit(&happy));
    }

    #[test]
    fn under_a_dark_sky_the_tint_lies_behind_him_and_he_has_a_light() {
        let washes = |part: &Part| part.things.iter().filter(|thing| matches!(thing.item, Item::Wash { .. })).count();
        let night = Moment { date: (2026, 12, 24), hour: 22, minute: 0, place: (50.9, 10.0), ahead: 1.0, width: 223, glass_from: 4.8 };
        let (back, front, _) = garden(&night).expect("a garden at night");
        assert!(back.night);
        assert_eq!(washes(&front), 0, "nothing dark is washed over him");
        let tints: Vec<f32> = back.things.iter().filter_map(|thing| match &thing.item {
            Item::Wash { top, .. } => Some(top.1),
            _ => None,
        }).collect();
        assert!(tints.iter().any(|part| (0.02..0.5).contains(part)), "the night's tint is behind him: {tints:?}");
        assert!(matches!(back.things.last().map(|thing| &thing.item), Some(Item::Halo { .. })), "and his own light is the last thing behind him");
        // (by day nothing of this)
        let day = Moment { hour: 12, ..night };
        let (back, _, _) = garden(&day).expect("a garden by day");
        assert!(!back.night && !matches!(back.things.last().map(|thing| &thing.item), Some(Item::Halo { alpha, .. }) if *alpha == SHINE * 0.6));
    }

    #[test]
    fn his_pupils_stay_well_inside_the_white_of_his_eyes() {
        // (the white has a radius of 8.5, the black of 5.6: the black's edge keeps more than a unit from the rim)
        for turned in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (0.4, -0.9)] {
            for eager in [0.6, 1.0, 1.2] {
                let (x, y) = pupils(turned, eager);
                assert!(x.hypot(y) <= PUPILS_FARTHEST + 1e-4 && 5.6 + x.hypot(y) < 8.5 - 1.0, "{turned:?} {eager}: {x} {y}");
            }
        }
        // Straight ahead is straight ahead, and a small turn is a small move the same way.
        assert_eq!(pupils((0.0, 0.0), 1.2), (0.0, 0.0));
        let (x, y) = pupils((0.25, -0.25), 1.0);
        assert!(x > 0.0 && y < 0.0 && x.hypot(y) < 1.0);
    }

    #[test]
    fn a_reaction_shows_on_him() {
        let moment = Moment { date: (2027, 8, 8), hour: 11, minute: 0, place: (50.9, 10.0), ahead: 1.0, width: 223, glass_from: 4.8 };
        let poke = neutron_ui::herbert::reactions::reaction("poke").expect("a poke").classes().join(" ");
        let (resting, poked) = (himself(&moment, "is-idle").expect("him"), himself(&moment, &poke).expect("him, poked"));
        let look = |part: &Part| part.things.iter().map(|thing| format!("{:?}", std::mem::discriminant(&thing.item))).collect::<Vec<_>>().len();
        assert!(look(&resting) != look(&poked) || resting.motions.len() != poked.motions.len(), "a poke changes nothing of him");
    }
}
