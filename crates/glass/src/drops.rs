//! Shapes into drops of glass: every drawn shape keeps its outline, rebuilt from upright drops (circles, and one
//! oval or bar where the shape is one) that run together. What is too fine for glass at the size it is shown
//! (a nostril, a stalk, a petal of a small flower) stays paint.
//!
//! First tried as a script outside the app (Python, on screenshots of a browser), with Tobi judging the pictures:
//! what it settled is here: glass has no ink round it but Herbert's own shapes keep a fine edge of theirs; leaf
//! green is deep and quiet, ripe fruit and flowers are lit; the black of his eyes is black under a clear lens.

use std::collections::BinaryHeap;

use crate::shapes::{Names, Paint, Shape};

/// The outline of a piece. All are upright: the glass has no turned shapes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    Oval,
    /// A rectangle with corners of this radius.
    Bar(f32),
}

/// One piece of glass: its middle, its size, its colour (0 to 255), and how strongly it is coloured.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub form: Form,
    pub colour: [f32; 3],
    pub strength: f32,
}

/// What a body of glass is like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glassy {
    /// His white coat: solid porcelain.
    Milk,
    /// Herbert's own colours, strong and nearly solid.
    Vivid,
    /// Coloured and see-through.
    Tinted,
    /// The deep green of leaves.
    Leaf,
    /// A clear lens: over each eye.
    Clear,
    /// Lit from inside: his horn, the sun, every flower.
    Lit,
    /// Fruit that is perfectly ripe: it lights up.
    Ripe,
}

pub enum Item {
    /// Pieces of one glass; those nearer than `fuse` to each other run together.
    Body { pieces: Vec<Piece>, glass: Glassy, fuse: f32 },
    /// A glow.
    Halo { x: f32, y: f32, w: f32, h: f32, colour: [f32; 3], alpha: f32, soft: f32 },
    Line { from: (f32, f32), to: (f32, f32), width: f32, colour: [f32; 3], alpha: f32 },
    Dot { x: f32, y: f32, w: f32, h: f32, colour: [f32; 3], alpha: f32 },
    /// A painted area, top colour to bottom colour: the sky's wash.
    Wash { x: f32, y: f32, w: f32, h: f32, top: ([f32; 3], f32), bottom: ([f32; 3], f32) },
    /// Nothing to see: the room round a small thing in which a click still counts as a click on it (the
    /// drawing's unseen discs, `.hn-hit`). An oval.
    Hit { x: f32, y: f32, w: f32, h: f32 },
}

/// The outline something is cut to while it is painted (what moves behind a cut that stands still: an eyelid
/// behind the eye's round opening). Upright, like everything here.
#[derive(Clone, Copy, Debug)]
pub struct Cut {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub oval: bool,
}

/// What of him leans when he looks somewhere: his head, with everything on it, and on it his ears a little more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lean {
    #[default]
    No,
    Head,
    EarLeft,
    EarRight,
}

/// One thing of the card to paint, with the motions it takes part in.
pub struct Thing {
    pub item: Item,
    /// Their numbers in the card's list of motions, the outermost first.
    pub moves: std::sync::Arc<[usize]>,
    pub cut: Option<Cut>,
    /// It is part of a pupil: it goes where he looks.
    pub pupil: bool,
    /// It is part of his head or of one of his ears: they lean after what he looks at.
    pub lean: Lean,
    /// What a click on it means: a thing around him that he can tell about, or a part of him.
    pub tell: Option<std::sync::Arc<str>>,
    pub part: Option<std::sync::Arc<str>>,
}

/// Points of the picture a shape is measured in, to one unit of the card.
const FINE: f32 = 4.0;
/// The thinnest end a piece of glass has, as a part of its thickest place: thinner ends are rounded off there. (The
/// glass's edge can only be as deep as its thinnest place is thick: a needle's point would make all of it flat.)
const THINNEST: f32 = 0.14;
/// How much wider circles that run together are than each alone, as a part of the distance they run together at.
/// (The glass joins them smoothly, and the smoother, the more it fills between them: that is what makes one even
/// surface of many circles, without ribs.)
const SWELL: f32 = 0.3;
/// Fruit, by the class of its shape; and what marks its plant as not ripe.
const FRUIT: [&str; 10] = ["hn-grape", "hn-cherry", "hn-apple-ripe", "hn-plum", "hn-tomato", "hn-raspberry", "hn-blackberry", "hn-squash", "hn-zucchini", "hn-ripe"];
const NOT_RIPE: [&str; 3] = ["hn-unripe", "hn-growing", "hn-fading"];
/// What shines by itself.
/// (Of the classes that end in "-light" only the lamps and the bee's shine: the others are the light side of a
/// tree's crown, of a rose, of the squirrel's tail, which are no lights. Taken for lights, the crowns stood on
/// his card as bright green lumps.)
const LIT: [&str; 14] = ["horn", "sun", "moon", "star", "flame", "lantern", "candle", "firefly", "spark", "glow", "bee-light", "fanous-light", "paper-light", "planet"];

/// One shape's filling or line, painted alone: how much each point is covered, and its colour.
struct Picture {
    left: f32,
    top: f32,
    width: usize,
    height: usize,
    cover: Vec<f32>,
    colour: Vec<[f32; 3]>,
}

impl Picture {
    fn at(&self, x: usize, y: usize) -> usize {
        y * self.width + x
    }
    /// A point of the picture in the card's units.
    fn unit(&self, x: f32, y: f32) -> (f32, f32) {
        (self.left + x / FINE, self.top + y / FINE)
    }
}

fn painted(shape: &Shape, line: bool, card: (f32, f32, f32, f32)) -> Option<Picture> {
    let (paint, width) = if line { shape.line.as_ref().map(|(paint, width, _)| (paint, *width))? } else { (shape.fill.as_ref().map(|(paint, _)| paint)?, 0.0) };
    let bounds = shape.path.bounds();
    let grow = width / 2.0 + 0.75;
    let (left, top) = ((bounds.left() - grow).max(card.0), (bounds.top() - grow).max(card.1));
    let (right, bottom) = ((bounds.right() + grow).min(card.0 + card.2), (bounds.bottom() + grow).min(card.1 + card.3));
    let (w, h) = (((right - left) * FINE).ceil() as i64, ((bottom - top) * FINE).ceil() as i64);
    if w < 2 || h < 2 || w > 4000 || h > 4000 {
        return None;
    }
    let mut pixmap = tiny_skia::Pixmap::new(w as u32, h as u32)?;
    let to_picture = tiny_skia::Transform::from_translate(-left, -top).post_scale(FINE, FINE);
    let mut with = tiny_skia::Paint { anti_alias: true, ..tiny_skia::Paint::default() };
    match paint {
        Paint::Colour(colour) => with.set_color_rgba8(colour[0] as u8, colour[1] as u8, colour[2] as u8, 255),
        Paint::Shaded(shader) => with.shader = shader.clone(),
    }
    if line {
        let stroke = tiny_skia::Stroke { width, line_cap: tiny_skia::LineCap::Round, line_join: tiny_skia::LineJoin::Round, ..tiny_skia::Stroke::default() };
        pixmap.stroke_path(&shape.path, &with, &stroke, to_picture, None);
    } else {
        pixmap.fill_path(&shape.path, &with, tiny_skia::FillRule::Winding, to_picture, None);
    }
    // What it is cut to: only where every cut's outline covers it.
    let mut inside: Option<Vec<f32>> = None;
    // (a cut that the shape moves behind is made when it is painted, not here)
    for (cut, _) in shape.cuts.iter().filter(|(_, shared)| *shared >= shape.motions.len()) {
        let mut mask = tiny_skia::Pixmap::new(w as u32, h as u32)?;
        let mut white = tiny_skia::Paint { anti_alias: true, ..tiny_skia::Paint::default() };
        white.set_color_rgba8(255, 255, 255, 255);
        mask.fill_path(cut, &white, tiny_skia::FillRule::Winding, to_picture, None);
        let part: Vec<f32> = mask.pixels().iter().map(|pixel| f32::from(pixel.alpha()) / 255.0).collect();
        inside = Some(match inside {
            Some(so_far) => so_far.iter().zip(&part).map(|(a, b)| a * b).collect(),
            None => part,
        });
    }
    let (mut cover, mut colour) = (Vec::with_capacity((w * h) as usize), Vec::with_capacity((w * h) as usize));
    for (index, pixel) in pixmap.pixels().iter().enumerate() {
        let alpha = f32::from(pixel.alpha()) / 255.0 * inside.as_ref().map_or(1.0, |inside| inside[index]);
        cover.push(alpha);
        let whole = f32::from(pixel.alpha()) / 255.0;
        let plain = |value: u8| if whole > 0.0 { (f32::from(value) / whole).min(255.0) } else { 0.0 };
        colour.push([plain(pixel.red()), plain(pixel.green()), plain(pixel.blue())]);
    }
    Some(Picture { left, top, width: w as usize, height: h as usize, cover, colour })
}

/// How far each point inside the mask is from its edge (in points of the picture; 0 outside).
fn depth(mask: &[bool], width: usize, height: usize) -> Vec<f32> {
    // The squared distance to the nearest point outside, one direction after the other (Felzenszwalb, Huttenlocher).
    const FAR: f32 = 1e12;
    fn along(line: &[f32], out: &mut [f32], hull: &mut Vec<usize>, breaks: &mut Vec<f32>) {
        let n = line.len();
        hull.clear();
        breaks.clear();
        hull.push(0);
        breaks.push(-FAR);
        breaks.push(FAR);
        for q in 1..n {
            loop {
                let v = *hull.last().unwrap_or(&0);
                let s = ((line[q] + (q * q) as f32) - (line[v] + (v * v) as f32)) / (2.0 * q as f32 - 2.0 * v as f32);
                if s <= breaks[hull.len() - 1] && hull.len() > 1 {
                    hull.pop();
                    breaks.pop();
                } else {
                    let at = hull.len();
                    hull.push(q);
                    breaks[at] = s;
                    breaks.push(FAR);
                    break;
                }
            }
        }
        let mut k = 0;
        for (q, slot) in out.iter_mut().enumerate().take(n) {
            while breaks[k + 1] < q as f32 {
                k += 1;
            }
            let v = hull[k];
            *slot = (q as f32 - v as f32).powi(2) + line[v];
        }
    }
    // (a rim of "outside" all round, so that a shape cut by the card's edge has an edge there)
    let (w, h) = (width + 2, height + 2);
    let mut grid = vec![0.0f32; w * h];
    for y in 0..height {
        for x in 0..width {
            if mask[y * width + x] {
                grid[(y + 1) * w + x + 1] = FAR;
            }
        }
    }
    let (mut hull, mut breaks) = (Vec::new(), Vec::new());
    let (mut line, mut out) = (vec![0.0; w.max(h)], vec![0.0; w.max(h)]);
    for x in 0..w {
        for y in 0..h {
            line[y] = grid[y * w + x];
        }
        along(&line[..h], &mut out[..h], &mut hull, &mut breaks);
        for y in 0..h {
            grid[y * w + x] = out[y];
        }
    }
    for y in 0..h {
        line[..w].copy_from_slice(&grid[y * w..(y + 1) * w]);
        along(&line[..w], &mut out[..w], &mut hull, &mut breaks);
        grid[y * w..(y + 1) * w].copy_from_slice(&out[..w]);
    }
    (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).map(|(x, y)| grid[(y + 1) * w + x + 1].sqrt()).collect()
}

/// How far outside a circle of this radius a point still counts as covered by it, in points of the picture: the
/// dents left between two circles are at most this deep, and the glass closes them when its pieces run together.
fn slack(radius: f32) -> f32 {
    (0.008 * radius).clamp(0.1, 0.5)
}

/// Circles inside the mask that together are the mask, to within `slack`: each time the one that covers most of
/// what is still bare, until nothing is bare that a circle can reach. They stand close along the shape's middle
/// line, so that their common outline is the shape's own and no single circle shows: a piece of glass with a clean
/// edge, not a row of drops. (Tobi, 2026-12-24: "the pieces Herbert is composed of shall remain cleanly shaped
/// pieces of glass".)
fn pack(mask: &[bool], deep: &[f32], width: usize, height: usize, smallest: f32, most: usize) -> Vec<(f32, f32, f32)> {
    let at = |x: i64, y: i64| if x < 0 || y < 0 || x >= width as i64 || y >= height as i64 { 0.0 } else { deep[y as usize * width + x as usize] };
    // The middle line: where the distance to the edge is highest across at least one direction.
    let mut spots: Vec<(usize, usize, f32)> = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let here = deep[y * width + x];
            if here < smallest {
                continue;
            }
            let (x, y) = (x as i64, y as i64);
            let ridge = [((0, -1), (0, 1)), ((-1, 0), (1, 0)), ((-1, -1), (1, 1)), ((1, -1), (-1, 1))].iter().any(|((ax, ay), (bx, by))| {
                let (a, b) = (at(x + ax, y + ay), at(x + bx, y + by));
                here >= a && here >= b && (here > a || here > b)
            });
            if ridge {
                spots.push((x as usize, y as usize, here));
            }
        }
    }
    if spots.len() > 5000 {
        // (the widest, and of the rest an even pick)
        spots.sort_by(|a, b| b.2.total_cmp(&a.2));
        let rest: Vec<_> = spots[1500..].iter().step_by((spots.len() - 1500).div_ceil(3500)).copied().collect();
        spots.truncate(1500);
        spots.extend(rest);
    }
    let mut bare = mask.to_vec();
    let area = mask.iter().filter(|inside| **inside).count() as f32;
    let gain = |bare: &[bool], spot: (usize, usize, f32), take: Option<&mut Vec<bool>>| {
        let (cx, cy, r) = (spot.0 as i64, spot.1 as i64, spot.2);
        let reach = (r + 1.0).ceil() as i64;
        let (mut won, mut taken) = (0u32, take);
        for y in (cy - reach).max(0)..=(cy + reach).min(height as i64 - 1) {
            for x in (cx - reach).max(0)..=(cx + reach).min(width as i64 - 1) {
                let index = y as usize * width + x as usize;
                if bare[index] && ((x - cx).pow(2) + (y - cy).pow(2)) as f32 <= (r + slack(r)).powi(2) {
                    won += 1;
                    if let Some(taken) = taken.as_deref_mut() {
                        taken[index] = false;
                    }
                }
            }
        }
        won
    };
    let mut queue: BinaryHeap<(u32, usize)> = spots.iter().enumerate().map(|(index, spot)| ((std::f32::consts::PI * (spot.2 + 1.0).powi(2)) as u32 + 1, index)).collect();
    let (mut chosen, mut covered) = (Vec::new(), 0.0f32);
    while let Some((_, index)) = queue.pop() {
        if chosen.len() >= most {
            break;
        }
        let won = gain(&bare, spots[index], None);
        if queue.peek().is_some_and(|(next, _)| won < *next) {
            if won > 0 {
                queue.push((won, index));
            }
            continue;
        }
        if won == 0 {
            break;
        }
        let mut after = std::mem::take(&mut bare);
        gain(&after.clone(), spots[index], Some(&mut after));
        bare = after;
        covered += won as f32;
        chosen.push((spots[index].0 as f32 + 0.5, spots[index].1 as f32 + 0.5, spots[index].2));
        if covered >= area {
            break;
        }
    }
    chosen
}

/// The mask as one upright oval or one bar, if it is one (within a few percent): form, middle, size, corner.
fn one_shape(mask: &[bool], width: usize, height: usize) -> Option<(Form, f32, f32, f32, f32)> {
    let inside: Vec<(usize, usize)> = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).filter(|(x, y)| mask[y * width + x]).collect();
    let (x0, x1) = (inside.iter().map(|point| point.0).min()?, inside.iter().map(|point| point.0).max()? + 1);
    let (y0, y1) = (inside.iter().map(|point| point.1).min()?, inside.iter().map(|point| point.1).max()? + 1);
    let (w, h) = ((x1 - x0) as f32, (y1 - y0) as f32);
    if w < 2.0 || h < 2.0 {
        return None;
    }
    let (cx, cy) = ((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0);
    let score = |test: &dyn Fn(f32, f32) -> bool| {
        let (mut both, mut either) = (0u32, 0u32);
        for y in y0.saturating_sub(1)..(y1 + 1).min(height) {
            for x in x0.saturating_sub(1)..(x1 + 1).min(width) {
                let (a, b) = (mask[y * width + x], test((x as f32 + 0.5 - cx).abs(), (y as f32 + 0.5 - cy).abs()));
                both += u32::from(a && b);
                either += u32::from(a || b);
            }
        }
        both as f32 / either.max(1) as f32
    };
    let mut best = (score(&|px, py| (px / (w / 2.0)).powi(2) + (py / (h / 2.0)).powi(2) <= 1.0), Form::Oval);
    for part in [0.0, 0.12, 0.25, 0.38, 0.5] {
        let r = part * w.min(h);
        let fits = score(&|px, py| {
            let (qx, qy) = ((px - (w / 2.0 - r)).max(0.0), (py - (h / 2.0 - r)).max(0.0));
            px <= w / 2.0 && py <= h / 2.0 && qx * qx + qy * qy <= r * r + 1e-6
        });
        if fits > best.0 {
            best = (fits, Form::Bar(r));
        }
    }
    let needed = if inside.len() > 600 { 0.978 } else { 0.92 };
    (best.0 >= needed).then_some((best.1, cx, cy, w, h))
}

/// Which glass a shape is of.
fn glass_of(names: &Names, colour: [f32; 3]) -> Glassy {
    // (its own names and those of what it stands in, but not the words the whole card wears: "prop-sparkles" on
    // the card does not make all of him a light)
    let all = names.chain.iter().filter(|one| one.split('.').next() != Some("herbert")).map(String::as_str).collect::<Vec<_>>().join(" ").to_lowercase();
    if LIT.iter().any(|word| all.contains(word)) {
        return Glassy::Lit;
    }
    let [r, g, b] = colour;
    if FRUIT.iter().any(|class| names.is(class)) {
        return if NOT_RIPE.iter().any(|class| names.within(class)) { Glassy::Tinted } else { Glassy::Ripe };
    }
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    if least > 205.0 && most - least < 34.0 {
        return Glassy::Milk;
    }
    if names.layer == "herbert" {
        return Glassy::Vivid;
    }
    // (hue in degrees, how strong, how bright)
    let hue = if most == least {
        0.0
    } else if most == r {
        60.0 * ((g - b) / (most - least)).rem_euclid(6.0)
    } else if most == g {
        60.0 * ((b - r) / (most - least) + 2.0)
    } else {
        60.0 * ((r - g) / (most - least) + 4.0)
    };
    let (strong, bright) = (if most > 0.0 { (most - least) / most } else { 0.0 }, most / 255.0);
    if (62.0..=170.0).contains(&hue) && strong > 0.15 {
        return Glassy::Leaf;
    }
    let wood = (10.0..=45.0).contains(&hue) && (bright < 0.72 || strong < 0.45);
    if strong > 0.3 && bright > 0.5 && !wood { Glassy::Lit } else { Glassy::Tinted }
}

/// A line as painted strokes between the points it goes through.
fn strokes(shape: &Shape, width: f32, colour: [f32; 3], alpha: f32, items: &mut Vec<Item>) {
    let mut points: Vec<(f32, f32)> = Vec::new();
    let flush = |points: &mut Vec<(f32, f32)>, items: &mut Vec<Item>| {
        if points.len() == 1 {
            items.push(Item::Dot { x: points[0].0, y: points[0].1, w: width, h: width, colour, alpha });
        }
        for pair in points.windows(2) {
            items.push(Item::Line { from: pair[0], to: pair[1], width, colour, alpha });
        }
        points.clear();
    };
    let mut start = (0.0, 0.0);
    // (a curve as a few straight steps: at this size nobody sees them)
    let curve = |points: &mut Vec<(f32, f32)>, control: &[(f32, f32)], to: (f32, f32)| {
        let from = points.last().copied().unwrap_or(to);
        let long = control.iter().chain([&to]).fold((0.0, from), |(sum, last), next| (sum + (next.0 - last.0).hypot(next.1 - last.1), *next)).0;
        let steps = ((long / 1.6).ceil() as usize).clamp(2, 64);
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            let u = 1.0 - t;
            let at = match control {
                [a] => (u * u * from.0 + 2.0 * u * t * a.0 + t * t * to.0, u * u * from.1 + 2.0 * u * t * a.1 + t * t * to.1),
                [a, b] => (u * u * u * from.0 + 3.0 * u * u * t * a.0 + 3.0 * u * t * t * b.0 + t * t * t * to.0, u * u * u * from.1 + 3.0 * u * u * t * a.1 + 3.0 * u * t * t * b.1 + t * t * t * to.1),
                _ => to,
            };
            points.push(at);
        }
    };
    for segment in shape.path.segments() {
        match segment {
            tiny_skia::PathSegment::MoveTo(to) => {
                flush(&mut points, items);
                start = (to.x, to.y);
                points.push(start);
            }
            tiny_skia::PathSegment::LineTo(to) => points.push((to.x, to.y)),
            tiny_skia::PathSegment::QuadTo(a, to) => curve(&mut points, &[(a.x, a.y)], (to.x, to.y)),
            tiny_skia::PathSegment::CubicTo(a, b, to) => curve(&mut points, &[(a.x, a.y), (b.x, b.y)], (to.x, to.y)),
            tiny_skia::PathSegment::Close => points.push(start),
        }
    }
    flush(&mut points, items);
}

/// What of him a shape leans with.
fn leaning(names: &crate::shapes::Names) -> Lean {
    if names.layer != "herbert" || !names.within("head") {
        Lean::No
    } else if names.within("ear-left") {
        Lean::EarLeft
    } else if names.within("ear-right") {
        Lean::EarRight
    } else {
        Lean::Head
    }
}

/// How wide his surroundings are drawn at most, in his units (nature_art.rs: from 104 left of his frame to 104
/// right of it).
const DRAWN_WIDE: f32 = 408.0;

/// The card's shapes as things to paint. `glass_from`: how thick (in the card's units) a thing in his surroundings
/// has to be to be glass at the size the card is shown; Herbert's own shapes are glass from 2 units.
pub fn of(shapes: &[Shape], card: (f32, f32, f32, f32), glass_from: f32) -> Vec<Thing> {
    let mut things: Vec<Thing> = Vec::new();
    let none: std::sync::Arc<[usize]> = std::sync::Arc::from(Vec::new());
    // The oval of the eye we are in, for the clear lens over it once its pupil and glints are drawn.
    let mut eye: Option<(f32, f32, f32, f32)> = None;
    // (the motions of the eye's white: its lens goes with it)
    let mut eye_moves = none.clone();
    let lens = |eye: &mut Option<(f32, f32, f32, f32)>, moves: &std::sync::Arc<[usize]>, things: &mut Vec<Thing>| {
        if let Some((x, y, w, h)) = eye.take() {
            let item = Item::Body { pieces: vec![Piece { x, y, w, h, form: Form::Oval, colour: [255.0; 3], strength: 0.0 }], glass: Glassy::Clear, fuse: 0.0 };
            // (an eye is on his head)
            things.push(Thing { item, moves: moves.clone(), cut: None, pupil: false, lean: Lean::Head, tell: None, part: None });
        }
    };
    for shape in shapes {
        let in_eye = ["eye", "eye-left", "eye-right", "pupil", "pupil-core", "iris", "glint", "lid"].iter().any(|class| shape.names.within(class));
        if !in_eye {
            lens(&mut eye, &eye_moves, &mut things);
        }
        // (an eyelid that lies over its eye: the eye is closed, and a closed eye has no lens over it)
        if shape.names.is("lid") && eye.is_some_and(|(x, y, _, _)| {
            let bounds = shape.path.bounds();
            (bounds.x() + bounds.width() / 2.0 - x).abs() < 4.0 && (bounds.y() + bounds.height() / 2.0 - y).abs() < 4.0
        }) {
            eye = None;
        }
        let moves: std::sync::Arc<[usize]> = if shape.motions.is_empty() { none.clone() } else { std::sync::Arc::from(shape.motions.clone()) };
        // (what it is cut to while it moves: the first cut that does not move with it)
        let cut = shape.cuts.iter().find(|(_, shared)| *shared < shape.motions.len()).map(|(outline, _)| {
            let bounds = outline.bounds();
            Cut { x: bounds.x() + bounds.width() / 2.0, y: bounds.y() + bounds.height() / 2.0, w: bounds.width(), h: bounds.height(), oval: outline.segments().any(|segment| matches!(segment, tiny_skia::PathSegment::QuadTo(..) | tiny_skia::PathSegment::CubicTo(..))) }
        });
        // (the unseen disc round a small thing: kept for clicks, never painted)
        if shape.names.is("hn-hit") {
            let bounds = shape.path.bounds();
            let item = Item::Hit { x: bounds.x() + bounds.width() / 2.0, y: bounds.y() + bounds.height() / 2.0, w: bounds.width(), h: bounds.height() };
            things.push(Thing { item, moves, cut: None, pupil: false, lean: Lean::No, tell: shape.names.tell.clone(), part: None });
            continue;
        }
        // What this shape becomes, in the order it is painted.
        let mut items: Vec<Item> = Vec::new();
        let mut became_glass = false;
        let before = 0;
        if shape.names.is("eye-white") {
            eye_moves = moves.clone();
        }
        if let Some(picture) = painted(shape, false, card) {
            became_glass = filling(shape, &picture, card, glass_from, in_eye, &mut eye, &mut items);
        }
        'line: {
            let Some((_, width, strength)) = &shape.line else { break 'line };
            let ink = shape.opacity * strength;
            if ink < 0.04 || *width <= 0.0 {
                break 'line;
            }
            let Some(picture) = painted(shape, true, card) else { break 'line };
            let covered: Vec<usize> = (0..picture.cover.len()).filter(|index| picture.cover[*index] > 0.5).collect();
            if covered.is_empty() {
                break 'line;
            }
            let colour = covered.iter().fold([0.0; 3], |sum, index| [sum[0] + picture.colour[*index][0], sum[1] + picture.colour[*index][1], sum[2] + picture.colour[*index][2]]).map(|sum| sum / covered.len() as f32);
            if became_glass && !in_eye {
                // Glass has no ink round it: its own edge is the outline. Herbert's own shapes keep a fine edge of
                // theirs all the same, behind the glass, or he looks like a ghost.
                if shape.names.layer == "herbert" {
                    let mut behind = Vec::new();
                    strokes(shape, *width, colour, ink, &mut behind);
                    items.splice(before..before, behind);
                }
            } else if *width >= glass_from.max(3.0) {
                // A broad line of glass: circles along it, so close that their common outline is one smooth band.
                let glass = glass_of(&shape.names, colour);
                let mut along = Vec::new();
                strokes(shape, *width, colour, ink, &mut along);
                let mut pieces: Vec<Piece> = Vec::new();
                // (circles that run together are wider together than each alone: they are made that much narrower)
                let fuse = 0.3 * width;
                let across = width - 2.0 * SWELL * fuse;
                for item in &along {
                    let Item::Line { from, to, .. } = item else { continue };
                    let steps = (((to.0 - from.0).hypot(to.1 - from.1)) / (0.2 * width)).ceil().max(1.0) as usize;
                    for step in 0..=steps {
                        let t = step as f32 / steps as f32;
                        let at = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
                        if pieces.last().is_none_or(|last| (last.x - at.0).hypot(last.y - at.1) >= 0.2 * width) {
                            pieces.push(Piece { x: at.0, y: at.1, w: across, h: across, form: Form::Oval, colour, strength: strength_of(glass) * (ink / 0.9).min(1.0) });
                        }
                    }
                }
                if !pieces.is_empty() {
                    items.push(Item::Body { pieces, glass, fuse });
                }
            } else {
                strokes(shape, *width, colour, ink, &mut items);
            }
        }
        let pupil = shape.names.within("pupil");
        let lean = leaning(&shape.names);
        // (everything of him is a part of him: where the drawing names none, his face)
        let part = if shape.names.layer == "herbert" { shape.names.part.clone().or_else(|| Some(std::sync::Arc::from("face"))) } else { None };
        things.extend(items.into_iter().map(|item| Thing { item, moves: moves.clone(), cut, pupil, lean, tell: shape.names.tell.clone(), part: part.clone() }));
    }
    lens(&mut eye, &eye_moves, &mut things);
    things
}

fn strength_of(glass: Glassy) -> f32 {
    match glass {
        Glassy::Milk => 1.0,
        Glassy::Tinted => 0.82,
        Glassy::Leaf => 0.9,
        Glassy::Clear => 0.0,
        Glassy::Lit => 0.95,
        Glassy::Vivid | Glassy::Ripe => 0.97,
    }
}

/// A shape's filling: glass where it is thick enough, paint where it is not, a wash or a glow where it is one.
/// True if it became glass.
fn filling(shape: &Shape, picture: &Picture, card: (f32, f32, f32, f32), glass_from: f32, in_eye: bool, eye: &mut Option<(f32, f32, f32, f32)>, items: &mut Vec<Item>) -> bool {
    let (width, height) = (picture.width, picture.height);
    let shows = shape.opacity * shape.fill.as_ref().map_or(1.0, |(_, strength)| *strength);
    let top = picture.cover.iter().copied().fold(0.0, f32::max);
    if top * shows < 0.04 {
        return false;
    }
    let mask: Vec<bool> = picture.cover.iter().map(|cover| *cover > 0.5 * top).collect();
    let core: Vec<usize> = (0..mask.len()).filter(|index| mask[*index]).collect();
    if core.len() < 3 {
        return false;
    }
    let level = (top * shows).min(1.0);
    let mean = |points: &mut dyn Iterator<Item = usize>| {
        let (sum, weight) = points.fold(([0.0f32; 3], 0.0f32), |(sum, weight), index| {
            let cover = picture.cover[index];
            ([sum[0] + picture.colour[index][0] * cover, sum[1] + picture.colour[index][1] * cover, sum[2] + picture.colour[index][2] * cover], weight + cover)
        });
        sum.map(|sum| sum / weight.max(1e-6))
    };
    let mut tone = mean(&mut core.iter().copied());
    // (the black of his eyes is black: the drawing's is a dark purple)
    if shape.names.is("iris") {
        tone = [6.0, 4.0, 12.0];
    }
    // (the walnut tree's crown is drawn a good deal lighter than its dark green)
    if shape.names.is("hn-walnut-crown") {
        tone = tone.map(|value| (value * 1.45).min(255.0));
    }
    let (x0, x1) = (core.iter().map(|index| index % width).min().unwrap_or(0), core.iter().map(|index| index % width).max().unwrap_or(0) + 1);
    let (y0, y1) = (core[0] / width, core[core.len() - 1] / width + 1);
    let ((left, upper), (right, lower)) = (picture.unit(x0 as f32, y0 as f32), picture.unit(x1 as f32, y1 as f32));
    // A wash over the whole card (the sky's colour): paint, top to bottom. "The whole card" is the whole of what
    // the drawing has: it is 408 units wide at most, and a low card is wider than that in his units (a card a
    // third as high shows three times as many of them from side to side). Measured against such a card's own
    // width the sky was no wash any more but a shape with edges, a lighter block behind him with the sun's and
    // the moon's glow as discs on it. (Tobi, 2026-12-23: "when the card resizes with the height of the window,
    // ghosting artifacts are visible".)
    if (right - left) * (lower - upper) > 0.6 * card.2.min(DRAWN_WIDE) * card.3 {
        let middle = (x0 + x1) / 2;
        let (a, b) = (picture.at(middle, (y0 + 2).min(height - 1)), picture.at(middle, y1.saturating_sub(3)));
        items.push(Item::Wash { x: left, y: upper, w: right - left, h: lower - upper, top: (picture.colour[a], picture.cover[a] * shows), bottom: (picture.colour[b], picture.cover[b] * shows) });
        return true;
    }
    // What fades out towards its edge, blurred or by its own colours: a glow.
    let wide = picture.cover.iter().filter(|cover| **cover > 0.12 * top).count() as f32;
    if shape.names.blurred || wide > 1.6 * core.len() as f32 {
        let soft = if shape.names.blurred { (right - left).min(lower - upper) * 0.35 } else { (wide.sqrt() - (core.len() as f32).sqrt()) / FINE };
        items.push(Item::Halo { x: (left + right) / 2.0, y: (upper + lower) / 2.0, w: right - left, h: lower - upper, colour: tone, alpha: level, soft: soft.max(0.5) });
        return true;
    }
    let deep = depth(&mask, width, height);
    let thick = 2.0 * deep.iter().copied().fold(0.0, f32::max) / FINE;
    let area = core.len() as f32 / FINE / FINE;
    let limit = if shape.names.layer == "herbert" { 2.0 } else { glass_from.max(2.0) };
    // (the hedgehog's pile is dry leaves, laid flat: painted, not glass)
    let glass = thick >= limit && area >= limit * limit && !in_eye && level > 0.5 && !shape.names.within("hn-leafpile");
    let shine = shape.names.is("hn-bee-body");
    let whole = if shine { None } else { one_shape(&mask, width, height) };
    let pieces: Vec<Piece> = match whole {
        Some((form, cx, cy, w, h)) => {
            let (x, y) = picture.unit(cx, cy);
            let form = match form {
                Form::Bar(radius) => Form::Bar(radius / FINE),
                oval => oval,
            };
            vec![Piece { x, y, w: w / FINE, h: h / FINE, form, colour: tone, strength: 0.0 }]
        }
        None => pack(&mask, &deep, width, height, if glass { (0.3 * FINE).max(THINNEST * 0.5 * thick * FINE) } else { 0.22 * FINE }, if glass { 420 } else { 160 })
            .into_iter()
            .map(|(cx, cy, r)| {
                let (x, y) = picture.unit(cx, cy);
                let reach = r.ceil() as i64;
                let mut near = (cy as i64 - reach).max(0)..=(cy as i64 + reach).min(height as i64 - 1);
                let colour = mean(&mut near.by_ref().flat_map(|py| ((cx as i64 - reach).max(0)..=(cx as i64 + reach).min(width as i64 - 1)).map(move |px| (px, py))).filter(|(px, py)| ((*px as f32 + 0.5 - cx).powi(2) + (*py as f32 + 0.5 - cy).powi(2)) <= r * r && mask[*py as usize * width + *px as usize]).map(|(px, py)| py as usize * width + px as usize));
                Piece { x, y, w: 2.0 * r / FINE, h: 2.0 * r / FINE, form: Form::Oval, colour: if shape.names.is("iris") { tone } else { colour }, strength: 0.0 }
            })
            .collect(),
    };
    if pieces.is_empty() {
        return false;
    }
    if shape.names.is("eye-white") && whole.is_some() {
        if let Some((x, y, w, h)) = eye.take() {
            items.push(Item::Body { pieces: vec![Piece { x, y, w, h, form: Form::Oval, colour: [255.0; 3], strength: 0.0 }], glass: Glassy::Clear, fuse: 0.0 });
        }
        *eye = Some((pieces[0].x, pieces[0].y, pieces[0].w + 0.8, pieces[0].h + 0.8));
    }
    if glass {
        let kind = if shine { Glassy::Lit } else { glass_of(&shape.names, tone) };
        let strength = strength_of(kind) * (level / 0.9).min(1.0);
        let biggest = pieces.iter().map(|piece| piece.w.min(piece.h)).fold(0.0, f32::max);
        let fuse = if pieces.len() == 1 { 0.0 } else { (0.14 * biggest).clamp(0.3, 2.0) };
        // (circles that run together are wider together than each alone: each is made that much smaller, but no
        // smaller than two thirds of itself)
        let less = if pieces.len() == 1 { 0.0 } else { 2.0 * SWELL * fuse };
        let slim = |size: f32| (size - less).max(size * 0.66);
        items.push(Item::Body { pieces: pieces.into_iter().map(|piece| Piece { strength, w: slim(piece.w), h: slim(piece.h), ..piece }).collect(), glass: kind, fuse });
    } else {
        for piece in pieces {
            match piece.form {
                // (paint knows ovals only: a painted bar becomes a row of dots)
                Form::Bar(_) if piece.w.max(piece.h) > 1.6 * piece.w.min(piece.h) => {
                    let (small, long, across) = (piece.w.min(piece.h), piece.w.max(piece.h), piece.w >= piece.h);
                    let steps = ((long / (small * 0.6)).ceil() as usize).max(2);
                    for step in 0..steps {
                        let along = (step as f32 / (steps - 1) as f32 - 0.5) * (long - small);
                        items.push(Item::Dot { x: piece.x + if across { along } else { 0.0 }, y: piece.y + if across { 0.0 } else { along }, w: small, h: small, colour: piece.colour, alpha: level });
                    }
                }
                _ => items.push(Item::Dot { x: piece.x, y: piece.y, w: piece.w, h: piece.h, colour: piece.colour, alpha: level }),
            }
        }
    }
    glass
}

/// How many bodies and pieces of glass a list holds.
pub fn count(things: &[Thing]) -> (usize, usize) {
    things.iter().fold((0, 0), |(bodies, pieces), thing| match &thing.item {
        Item::Body { pieces: its, .. } => (bodies + 1, pieces + its.len()),
        _ => (bodies, pieces),
    })
}
