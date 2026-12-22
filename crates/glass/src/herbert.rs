//! Herbert's card in the side panel: he and his garden as they stand at this hour, built from drops of glass.
//!
//! The drawing is the one his card in the simple window shows (crates/ui/src/herbert: `nature_art::still`, his own
//! frame, and the two style sheets). It is read into shapes (shapes.rs) and the shapes are turned into drops
//! (drops.rs), away from the window's thread, once for each hour. He stands still so far: nothing of his card moves
//! in glass yet.

use std::sync::{Arc, Mutex};

use neutron_ui::herbert::{almanac, frame, nature_art, sky};
use rust_glass::Waker;
use rust_glass::prelude::*;

use crate::drops::{self, Form, Glassy, Item, Piece};
use crate::shapes;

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

/// The moment a card is for, and how wide it is (in his units, rounded).
#[derive(Clone, PartialEq, Debug)]
pub struct Moment {
    pub date: (i32, u32, u32),
    pub hour: u32,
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
            place: sky::place_of(&zone),
            ahead: f64::from(now.offset().fix().local_minus_utc()) / 3600.0,
            width: width.round() as u32,
            // (glass thinner than about three points on the screen is not seen as glass)
            glass_from: 3.2 / points_per_unit,
        }
    }
}

/// The card of a moment as things to paint.
pub fn build(moment: &Moment) -> Result<Vec<Item>, String> {
    let date = almanac::Date::new(moment.date.0, moment.date.1, moment.date.2);
    let still = nature_art::still(date, moment.hour, moment.place, moment.ahead);
    let stage = format!(r#"<g class="herbert-stage">{}</g>"#, frame::SVG);
    let shapes = shapes::of_card(&still.classes, &[&still.back, &stage, &still.front], &[HERBERT_CSS, NATURE_CSS])?;
    let width = moment.width as f32;
    Ok(drops::of(&shapes, (100.0 - width / 2.0, TOP, width, HEIGHT), moment.glass_from))
}

#[derive(Default)]
struct Made {
    /// The moment that is being built or was built last.
    wanted: Option<Moment>,
    card: Option<(Moment, Arc<Vec<Item>>)>,
}

/// His card, kept between frames: what was built, and what is being built.
#[derive(Default)]
pub struct Herbert {
    made: Arc<Mutex<Made>>,
    /// A day and an hour to show instead of now (for a picture): then the card is built at once, not in the background.
    pub pinned: Option<((i32, u32, u32), u32)>,
}

impl Herbert {
    /// Draws his card into its place. Whenever the hour or the card's width is another, the card is built anew in
    /// the background, and the one before stays until it is there.
    pub fn card(&self, ui: &mut Ui, place: Rect) {
        let card = place.shrink2(vec2(0.0, 8.0));
        let scale = card.height() / HEIGHT;
        let width = card.width() / scale;
        let mut made = self.made.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let moment = match self.pinned {
            Some((date, hour)) => Moment { date, hour, place: (50.9, 10.0), ahead: 1.0, width: width.round() as u32, glass_from: 3.2 / scale },
            None => Moment::now(width, scale),
        };
        if made.wanted.as_ref() != Some(&moment) {
            made.wanted = Some(moment.clone());
            if self.pinned.is_some() {
                if let Ok(items) = build(&moment) {
                    made.card = Some((moment, Arc::new(items)));
                }
            } else {
                let (shared, waker): (Arc<Mutex<Made>>, Option<Waker>) = (self.made.clone(), ui.ctx.waker());
                std::thread::spawn(move || {
                    if let Ok(items) = build(&moment) {
                        if let Ok(mut made) = shared.lock() {
                            // (only if nobody has asked for another one meanwhile)
                            if made.wanted.as_ref() == Some(&moment) {
                                made.card = Some((moment, Arc::new(items)));
                            }
                        }
                        if let Some(waker) = waker {
                            waker.wake();
                        }
                    }
                });
            }
        }
        let items = made.card.as_ref().map(|(_, items)| items.clone());
        drop(made);
        // The card's ground: the purple of his card in the simple window. His sky's own colour is washed over it.
        ui.painter().gradient(card, 16.0, colour([0x34 as f32, 0x24 as f32, 0x6f as f32], 1.0), colour([0x24 as f32, 0x16 as f32, 0x50 as f32], 1.0), vec2(0.0, 1.0));
        let Some(items) = items else { return };
        paint(ui, card, &items, scale);
    }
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

/// Paints the card's things into its place: `scale` points to one of his units, his middle in the card's middle.
pub fn paint(ui: &mut Ui, card: Rect, items: &[Item], scale: f32) {
    let origin = vec2(card.center().x - 100.0 * scale, card.min.y - TOP * scale);
    let place = |x: f32, y: f32, w: f32, h: f32| Rect::from_center_size(vec2(origin.x + x * scale, origin.y + y * scale), vec2(w * scale, h * scale));
    let oval = |rect: Rect| {
        let small = rect.width().min(rect.height());
        Corner::Stretched { base: vec2(small, small), power: 2.0 }
    };
    let shape = |piece: &Piece, glass: Glassy| {
        let rect = place(piece.x, piece.y, piece.w, piece.h);
        let corner = match piece.form {
            Form::Oval => oval(rect),
            Form::Bar(radius) => Corner::Radius(radius * scale),
        };
        let (more, brighter) = tuning(glass);
        GlassShape::new(rect, corner).tint((piece.strength > 0.0).then(|| colour(tuned(piece.colour, more, brighter), piece.strength.min(1.0))))
    };
    // The bodies of glass are made ready first (each is told what lies behind it), then everything is painted, cut
    // to the card's rounded shape.
    let mut bodies: Vec<Option<Glass>> = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        bodies.push(match item {
            Item::Body { pieces, glass, fuse } if !pieces.is_empty() => {
                let size = pieces.iter().map(|piece| piece.w.min(piece.h)).fold(0.0, f32::max) * scale;
                let mut made = Glass::group(pieces.iter().map(|piece| shape(piece, *glass)).collect(), material(*glass, size)).fuse(fuse * scale);
                ui.ctx.prepare_glass(Id::new(("herbert", index)), &mut made, false);
                Some(made)
            }
            _ => None,
        });
    }
    let mut painter = ui.painter();
    let mask = painter.add_mask(card, 16.0, false, rust_glass::paint::Feather { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 });
    painter.with_mask(mask, |painter| {
        for (item, body) in items.iter().zip(&bodies) {
            match item {
                Item::Body { pieces, glass, .. } => {
                    let Some(body) = body else { continue };
                    if matches!(glass, Glassy::Lit | Glassy::Ripe) {
                        // (what is lit throws a little of its light around itself; ripe fruit more, and further)
                        let (reach, bright, more) = if *glass == Glassy::Ripe { (0.55, 0.4, 1.05) } else { (0.45, 0.5, 1.1) };
                        let (mut left, mut top, mut right, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                        let (mut sum, mut weight) = ([0.0f32; 3], 0.0f32);
                        for piece in pieces {
                            (left, top) = (left.min(piece.x - piece.w / 2.0), top.min(piece.y - piece.h / 2.0));
                            (right, bottom) = (right.max(piece.x + piece.w / 2.0), bottom.max(piece.y + piece.h / 2.0));
                            let (area, rgb) = (piece.w * piece.h, tuned(piece.colour, 1.5, more));
                            (sum, weight) = ([sum[0] + rgb[0] * area, sum[1] + rgb[1] * area, sum[2] + rgb[2] * area], weight + area);
                        }
                        let small = (right - left).min(bottom - top);
                        painter.shadow(place((left + right) / 2.0, (top + bottom) / 2.0, right - left, bottom - top), Corner::Capsule, (small * reach).clamp(1.2, 9.0) * scale, colour(sum.map(|sum| sum / weight.max(1e-6)), bright));
                    }
                    painter.glass(body);
                }
                Item::Halo { x, y, w, h, colour: rgb, alpha, soft } => painter.shadow(place(*x, *y, *w, *h), Corner::Capsule, soft * scale, colour(*rgb, *alpha)),
                Item::Line { from, to, width, colour: rgb, alpha } => painter.line(vec2(origin.x + from.0 * scale, origin.y + from.1 * scale), vec2(origin.x + to.0 * scale, origin.y + to.1 * scale), width * scale, colour(*rgb, *alpha)),
                Item::Dot { x, y, w, h, colour: rgb, alpha } => {
                    let rect = place(*x, *y, *w, *h);
                    painter.fill(rect, oval(rect), colour(*rgb, *alpha));
                }
                Item::Wash { x, y, w, h, top, bottom } => painter.gradient(place(x + w / 2.0, y + h / 2.0, *w, *h), 0.0, colour(top.0, top.1), colour(bottom.0, bottom.1), vec2(0.0, 1.0)),
            }
        }
    });
}

/// A card alone, as wide as given, for a picture of it (main.rs).
pub struct Alone {
    pub items: Vec<Item>,
}

impl App for Alone {
    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        let screen = ctx.screen;
        ctx.background().gradient(screen.expand(64.0), 0.0, Color::hex(0x34246f), Color::hex(0x241650), vec2(0.0, 1.0));
        region(ctx, "card", screen, |ui| paint(ui, screen, &self.items, screen.height() / HEIGHT));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moment(date: (i32, u32, u32), hour: u32) -> Moment {
        // (the side panel's card: 231 points wide and 250 high)
        let scale = CARD_HEIGHT / HEIGHT;
        Moment { date, hour, place: (50.9, 10.0), ahead: 1.0, width: (231.0 / scale).round() as u32, glass_from: 3.2 / scale }
    }

    /// His card can be built for every season, by day and by night, and he is on it: his white coat (several bodies
    /// of milk glass), his two eyes under their lenses, and the black of his eyes as paint under them.
    #[test]
    fn his_card_is_built_for_every_season() {
        for (date, hour) in [((2027, 1, 15), 9), ((2027, 4, 28), 12), ((2027, 8, 8), 11), ((2027, 9, 8), 15), ((2027, 10, 27), 18), ((2027, 12, 24), 22)] {
            let items = build(&moment(date, hour)).unwrap_or_else(|error| panic!("{date:?} {hour}: {error}"));
            let of = |wanted: Glassy| items.iter().filter(|item| matches!(item, Item::Body { glass, .. } if *glass == wanted)).count();
            assert!(of(Glassy::Milk) >= 5 && of(Glassy::Clear) == 2 && of(Glassy::Vivid) >= 4, "{date:?} {hour}: milk {} clear {} vivid {}", of(Glassy::Milk), of(Glassy::Clear), of(Glassy::Vivid));
            let black = items.iter().any(|item| matches!(item, Item::Dot { colour, .. } if colour.iter().all(|part| *part < 20.0)));
            assert!(black, "{date:?} {hour}: the black of his eyes");
            let (bodies, drops) = drops::count(&items);
            assert!(bodies < 400 && drops < 4000, "{date:?} {hour}: {bodies} bodies, {drops} drops");
        }
    }

    /// Ripe fruit lights up, fruit that still grows does not: the grapes on 8 September and on 8 August.
    #[test]
    fn ripe_fruit_is_lit_and_unripe_fruit_is_not() {
        let ripe = |date| build(&Moment { width: 375, glass_from: 1.2, ..moment(date, 12) }).expect("a card").iter().filter(|item| matches!(item, Item::Body { glass: Glassy::Ripe, .. })).count();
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
