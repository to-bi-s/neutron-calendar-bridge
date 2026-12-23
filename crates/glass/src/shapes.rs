//! A card's drawing as a list of plain shapes: each with its outline in the card's own units, its paint, and the
//! names it goes by (the classes of its element and of what it stands in), in the order they are drawn.
//!
//! The drawing comes as SVG with two style sheets. The styles are resolved first and written into the drawing
//! (styles.rs), then usvg reads the shapes.

use std::collections::HashMap;
use std::fmt::Write as _;

use usvg::roxmltree::{Document, Node};

use crate::styles::{Animation, Origin, Pose, Resolved, Sheet, origin, svg_transform};

/// What a shape's element was called: its own classes first, then those of each thing it stands in.
#[derive(Clone, Default, Debug)]
pub struct Names {
    pub chain: Vec<String>,
    /// "back", "herbert" or "front": the drawing behind him, himself, the drawing in front of him.
    pub layer: &'static str,
    /// It, or something it stands in, is blurred: a glow, not a thing.
    pub blurred: bool,
    /// What a click on it means: the thing around him it belongs to, which he can tell about (`data-tell` on it or
    /// on something it stands in), and the part of him it belongs to (`data-part`).
    pub tell: Option<std::sync::Arc<str>>,
    pub part: Option<std::sync::Arc<str>>,
    shape: bool,
}

impl Names {
    /// One of its own classes is this.
    pub fn is(&self, class: &str) -> bool {
        self.chain.first().is_some_and(|own| own.split('.').any(|one| one == class))
    }

    /// It, or something it stands in, has this class.
    pub fn within(&self, class: &str) -> bool {
        self.chain.iter().any(|names| names.split('.').any(|one| one == class))
    }
}

/// Something that moves: an element with an animation, and how its poses (which are in its own numbers, round its
/// own turning point) become movements on the card.
pub struct Motion {
    pub animation: Animation,
    /// From the turning point's numbers to the card's.
    before: tiny_skia::Transform,
    /// From the card, as the still drawing has the element, back to the turning point's numbers.
    after: tiny_skia::Transform,
}

impl Motion {
    /// What a pose does to a point of the still card.
    pub fn moved(&self, pose: Pose) -> tiny_skia::Transform {
        self.before.pre_concat(posed(pose)).pre_concat(self.after)
    }
}

/// A pose as a transform: grown, then turned, then moved.
fn posed(pose: Pose) -> tiny_skia::Transform {
    tiny_skia::Transform::from_translate(pose.x, pose.y).pre_concat(tiny_skia::Transform::from_rotate(pose.turn)).pre_scale(pose.wide, pose.high)
}

pub enum Paint {
    Colour([f32; 3]),
    Shaded(tiny_skia::Shader<'static>),
}

pub struct Shape {
    pub names: Names,
    /// Its outline, in the card's units.
    pub path: tiny_skia::Path,
    pub fill: Option<(Paint, f32)>,
    /// Its line: paint, width in the card's units, strength.
    pub line: Option<(Paint, f32, f32)>,
    /// How much of it shows (its own opacity and that of everything it stands in).
    pub opacity: f32,
    /// Outlines it is cut to (a `clip-path` on something it stands in): only what lies inside all of them shows.
    /// With each, how many of the shape's motions it shares (a cut that stands still while the shape moves behind
    /// it has fewer than the shape).
    pub cuts: Vec<(std::sync::Arc<tiny_skia::Path>, usize)>,
    /// The motions it takes part in (their numbers in the card's list), the outermost first.
    pub motions: Vec<usize>,
}

const SHAPES: [&str; 7] = ["path", "rect", "circle", "ellipse", "line", "polyline", "polygon"];
/// What is kept as it is: definitions that shapes point at.
const DEFINITIONS: [&str; 7] = ["defs", "clipPath", "mask", "linearGradient", "radialGradient", "pattern", "filter"];
const WRITTEN: [&str; 12] = ["fill", "stroke", "stroke-width", "stroke-linecap", "stroke-linejoin", "stroke-dasharray", "fill-opacity", "stroke-opacity", "visibility", "color", "fill-rule", "opacity"];

fn escaped(value: &str) -> String {
    value.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;")
}

struct Writer<'a> {
    sheet: &'a Sheet,
    out: String,
    names: HashMap<String, Names>,
    next: usize,
    /// The transforms that turn round a part of the element's own box: its id, the transform, the part.
    pending: Vec<(String, String, f64, f64)>,
    /// Their transforms, once the boxes are known.
    settled: &'a HashMap<String, String>,
    /// The elements that have an animation: their id, the animation, and where they turn round.
    animated: Vec<(String, Animation, Origin)>,
}

impl Writer<'_> {
    fn verbatim(&mut self, node: Node) {
        let _ = write!(self.out, "<{}", node.tag_name().name());
        for attribute in node.attributes() {
            let _ = write!(self.out, r#" {}="{}""#, attribute.name(), escaped(attribute.value()));
        }
        self.out.push('>');
        for child in node.children().filter(Node::is_element) {
            self.verbatim(child);
        }
        let _ = write!(self.out, "</{}>", node.tag_name().name());
    }

    #[allow(clippy::too_many_arguments)]
    fn element(&mut self, node: Node, parent: &Resolved, chain: &[String], layer: &'static str, blurred: bool, touch: (&Option<std::sync::Arc<str>>, &Option<std::sync::Arc<str>>), depth: usize) {
        let tag = node.tag_name().name();
        if DEFINITIONS.contains(&tag) {
            return self.verbatim(node);
        }
        if matches!(tag, "text" | "title" | "desc" | "style") {
            return;
        }
        let resolved = self.sheet.resolve(node, parent);
        if resolved.values.get("display").is_some_and(|value| value == "none") {
            return;
        }
        let classes = node.attribute("class").unwrap_or("").split_ascii_whitespace().collect::<Vec<_>>().join(".");
        let layer = if tag == "svg" && classes.contains("herbert-nature-back") {
            "back"
        } else if tag == "svg" && classes.contains("herbert-nature-front") {
            "front"
        } else if tag == "svg" && depth > 0 && !classes.contains("herbert-nature") {
            "herbert"
        } else {
            layer
        };
        let blurred = blurred || resolved.values.get("filter").is_some_and(|value| value.contains("blur"));
        let mut chain_here = Vec::with_capacity(chain.len() + 1);
        if !classes.is_empty() {
            chain_here.push(classes);
        }
        chain_here.extend_from_slice(chain);
        let id = node.attribute("id").map_or_else(
            || {
                self.next += 1;
                format!("n{}", self.next)
            },
            str::to_string,
        );
        let tell = node.attribute("data-tell").map(std::sync::Arc::from).or_else(|| touch.0.clone());
        let part = node.attribute("data-part").map(std::sync::Arc::from).or_else(|| touch.1.clone());
        self.names.insert(id.clone(), Names { chain: chain_here.clone(), layer, blurred, tell: tell.clone(), part: part.clone(), shape: SHAPES.contains(&tag) });

        // (an animation that says how much of the element shows: the still drawing has all of it, and the
        // animation says at each moment how much there is, also while it rests)
        let mut fades = false;
        if let Some(animation) = self.sheet.animation(&resolved) {
            fades = animation.steps.iter().any(|step| step.2.is_some());
            self.animated.push((id.clone(), animation, origin(&resolved)));
        }
        let _ = write!(self.out, r#"<{tag} id="{}""#, escaped(&id));
        let css_transform = resolved.values.contains_key("css-transform");
        for attribute in node.attributes() {
            let name = attribute.name();
            if matches!(name, "id" | "style" | "class" | "display" | "data-tell" | "data-part") || WRITTEN.contains(&name) || (name == "transform" && css_transform) {
                continue;
            }
            let _ = write!(self.out, r#" {name}="{}""#, escaped(attribute.value()));
        }
        for name in WRITTEN {
            if let Some(value) = resolved.values.get(name).filter(|_| !(fades && name == "opacity")) {
                let _ = write!(self.out, r#" {name}="{}""#, escaped(value));
            }
        }
        if css_transform {
            let transform = svg_transform(resolved.values.get("transform").map_or("", String::as_str));
            if !transform.is_empty() {
                match origin(&resolved) {
                    Origin::Place(x, y) if x == 0.0 && y == 0.0 => {
                        let _ = write!(self.out, r#" transform="{transform}""#);
                    }
                    Origin::Place(x, y) => {
                        let _ = write!(self.out, r#" transform="translate({x} {y}) {transform} translate({} {})""#, -x, -y);
                    }
                    Origin::OfBox(x, y) => match self.settled.get(&id) {
                        Some(settled) => {
                            let _ = write!(self.out, r#" transform="{settled}""#);
                        }
                        None => self.pending.push((id.clone(), transform, x, y)),
                    },
                }
            }
        }
        // (a drawing inside the card's drawing lies where its own numbers say, and nothing of it is cut off)
        if tag == "svg" && depth > 0 {
            let numbers: Vec<f64> = node.attribute("viewBox").unwrap_or("").split([' ', ',']).filter_map(|one| one.parse().ok()).collect();
            if let [x, y, width, height] = numbers[..] {
                let _ = write!(self.out, r#" x="{x}" y="{y}" width="{width}" height="{height}" overflow="visible""#);
            }
        }
        self.out.push('>');
        for child in node.children().filter(Node::is_element) {
            self.element(child, &resolved, &chain_here, layer, blurred, (&tell, &part), depth + 1);
        }
        let _ = write!(self.out, "</{tag}>");
    }
}

/// The drawing's own numbers begin at (LEFT, UP); usvg counts from the corner of its picture.
const LEFT: f32 = -100.0;
const UP: f32 = -72.0;

fn paint_of(paint: &usvg::Paint, over: tiny_skia::Transform, opacity: f32) -> Option<Paint> {
    let stops = |stops: &[usvg::Stop]| stops.iter().map(|stop| tiny_skia::GradientStop::new(stop.offset().get(), tiny_skia::Color::from_rgba8(stop.color().red, stop.color().green, stop.color().blue, (stop.opacity().get() * opacity * 255.0) as u8))).collect::<Vec<_>>();
    match paint {
        usvg::Paint::Color(colour) => Some(Paint::Colour([f32::from(colour.red), f32::from(colour.green), f32::from(colour.blue)])),
        usvg::Paint::LinearGradient(shade) => {
            tiny_skia::LinearGradient::new((shade.x1(), shade.y1()).into(), (shade.x2(), shade.y2()).into(), stops(shade.stops()), tiny_skia::SpreadMode::Pad, over.pre_concat(shade.transform())).map(Paint::Shaded)
        }
        usvg::Paint::RadialGradient(shade) => {
            tiny_skia::RadialGradient::new((shade.fx(), shade.fy()).into(), (shade.cx(), shade.cy()).into(), shade.r().get(), stops(shade.stops()), tiny_skia::SpreadMode::Pad, over.pre_concat(shade.transform())).map(Paint::Shaded)
        }
        usvg::Paint::Pattern(_) => None,
    }
}

/// What `gather` carries down the drawing.
struct Down<'a> {
    named: &'a HashMap<String, Names>,
    /// Which motion an element (by its id) has.
    moving: &'a HashMap<String, usize>,
}

fn gather(group: &usvg::Group, opacity: f32, down: &Down, within: Option<&Names>, cuts: &[(std::sync::Arc<tiny_skia::Path>, usize)], motions: &[usize], shapes: &mut Vec<Shape>) {
    let named = down.named;
    let here = named.get(group.id()).or(within);
    let opacity = opacity * group.opacity().get();
    let to_card = tiny_skia::Transform::from_translate(LEFT, UP);
    let mut motions = motions.to_vec();
    if let Some(motion) = down.moving.get(group.id()) {
        motions.push(*motion);
    }
    // What this group is cut to: the shapes of its clip path, as one outline, in the card's units.
    let mut cuts = cuts.to_vec();
    if let Some(clip) = group.clip_path() {
        let mut outline = tiny_skia::PathBuilder::new();
        fn add(group: &usvg::Group, over: tiny_skia::Transform, outline: &mut tiny_skia::PathBuilder) {
            for child in group.children() {
                match child {
                    usvg::Node::Group(inner) => add(inner, over, outline),
                    usvg::Node::Path(path) => {
                        if let Some(moved) = path.data().clone().transform(over.pre_concat(path.abs_transform())) {
                            outline.push_path(&moved);
                        }
                    }
                    _ => {}
                }
            }
        }
        add(clip.root(), group.abs_transform().pre_concat(clip.transform()).post_concat(to_card), &mut outline);
        if let Some(outline) = outline.finish() {
            cuts.push((std::sync::Arc::new(outline), motions.len()));
        }
    }
    for child in group.children() {
        match child {
            usvg::Node::Group(inner) => gather(inner, opacity, down, here, &cuts, &motions, shapes),
            usvg::Node::Path(path) if path.is_visible() => {
                // (its own name; where usvg has moved that to a group around it, the group's)
                let names = named.get(path.id()).or_else(|| named.get(group.id()).filter(|names| names.shape)).or(here).cloned().unwrap_or_default();
                let over = path.abs_transform().post_concat(to_card);
                let Some(outline) = path.data().clone().transform(over) else { continue };
                // (how much a line's width grows with the shape)
                let grown = f64::from(over.sx * over.sy - over.kx * over.ky).abs().sqrt() as f32;
                shapes.push(Shape {
                    names,
                    path: outline,
                    fill: path.fill().and_then(|fill| Some((paint_of(fill.paint(), over, 1.0)?, fill.opacity().get()))),
                    line: path.stroke().and_then(|stroke| Some((paint_of(stroke.paint(), over, 1.0)?, stroke.width().get() * grown, stroke.opacity().get()))),
                    opacity,
                    cuts: cuts.clone(),
                    motions: motions.iter().copied().chain(down.moving.get(path.id()).copied()).collect(),
                });
            }
            _ => {}
        }
    }
}

/// The shapes of a card: `classes` are the words its root carries (the hour, the season, the feasts), `layers` the
/// drawings from back to front, `sheets` the style sheets that dress them.
pub fn of_card(classes: &str, layers: &[&str], sheets: &[&str]) -> Result<(Vec<Shape>, Vec<Motion>), String> {
    let sheet = Sheet::parse(&sheets.join("\n"));
    let source = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-100 -72 400 243" width="400" height="243"><g class="herbert has-nature is-enabled {classes}">{}</g></svg>"#, layers.concat());
    let document = Document::parse(&source).map_err(|error| format!("the drawing cannot be read: {error}"))?;
    let options = usvg::Options::default();
    let mut settled: HashMap<String, String> = HashMap::new();
    let mut last = None;
    // Twice where a shape grows or turns round a part of its own box: its box has to be known first.
    for _ in 0..2 {
        let mut writer = Writer { sheet: &sheet, out: String::with_capacity(source.len() * 2), names: HashMap::new(), next: 0, pending: Vec::new(), settled: &settled, animated: Vec::new() };
        writer.element(document.root_element(), &Resolved::default(), &[], "back", false, (&None, &None), 0);
        let tree = usvg::Tree::from_str(&writer.out, &options).map_err(|error| format!("the drawing's shapes cannot be read: {error}"))?;
        let pending = std::mem::take(&mut writer.pending);
        let names = std::mem::take(&mut writer.names);
        let animated = std::mem::take(&mut writer.animated);
        if pending.is_empty() {
            last = Some((tree, names, animated));
            break;
        }
        let mut found = settled.clone();
        for (id, transform, x, y) in pending {
            let transform = tree.node_by_id(&id).map(usvg::Node::bounding_box).map_or(transform.clone(), |bounds| {
                let (ox, oy) = (f64::from(bounds.x()) + x * f64::from(bounds.width()), f64::from(bounds.y()) + y * f64::from(bounds.height()));
                format!("translate({ox} {oy}) {transform} translate({} {})", -ox, -oy)
            });
            found.insert(id, transform);
        }
        settled = found;
        last = Some((tree, names, animated));
    }
    let (tree, names, animated) = last.ok_or("no drawing")?;
    // What moves: each animated element's place on the card, and its turning point.
    let to_card = tiny_skia::Transform::from_translate(LEFT, UP);
    let (mut motions, mut moving) = (Vec::new(), HashMap::new());
    for (id, animation, origin) in animated {
        let (on_card, bounds) = match tree.node_by_id(&id) {
            Some(usvg::Node::Group(group)) => (group.abs_transform(), group.bounding_box()),
            Some(usvg::Node::Path(path)) => (path.abs_transform(), path.bounding_box()),
            _ => continue,
        };
        let (x, y) = match origin {
            Origin::Place(x, y) => (x as f32, y as f32),
            Origin::OfBox(x, y) => (bounds.x() + x as f32 * bounds.width(), bounds.y() + y as f32 * bounds.height()),
        };
        let on_card = on_card.post_concat(to_card);
        // (the element's own transform while it rests, round its turning point: the still drawing has it in)
        let own = tiny_skia::Transform::from_translate(x, y).pre_concat(posed(animation.rest)).pre_translate(-x, -y);
        let (Some(without_own), Some(back)) = (own.invert(), on_card.invert()) else { continue };
        moving.insert(id, motions.len());
        motions.push(Motion { animation, before: on_card.pre_concat(without_own).pre_translate(x, y), after: tiny_skia::Transform::from_translate(-x, -y).pre_concat(back) });
    }
    let mut shapes = Vec::new();
    gather(tree.root(), 1.0, &Down { named: &names, moving: &moving }, None, &[], &[], &mut shapes);
    Ok((shapes, motions))
}
