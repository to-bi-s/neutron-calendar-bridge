//! The part of CSS that Herbert's two style sheets use, resolved the way a browser does it: which rules reach an
//! element, which of them wins, what is handed down from its parents, and what `var(…)` stands for. The result is
//! written into the drawing as plain attributes, so that what reads its shapes (shapes.rs) needs no style sheet.
//!
//! Left out on purpose: animations and transitions (the card is drawn still, as it stands before anything moves),
//! everything about laying out a page, and the states only a pointer brings (:hover, :focus).

use std::collections::HashMap;

use usvg::roxmltree::Node;

/// One `name: value`, and whether it carries `!important`.
type Declaration = (String, String, bool);

/// A selector as it is matched: the element's own part first, each part with how it hangs on the one before.
type Selector = Vec<(Compound, Link)>;

struct Rule {
    selector: Selector,
    /// How much its selector weighs: ids, then classes and the like, then tag names.
    weight: (u32, u32, u32),
    declarations: Vec<Declaration>,
}

/// How a part of a selector hangs on the part to its right.
#[derive(Clone, Copy, PartialEq)]
enum Link {
    /// The rightmost part: the element itself.
    Own,
    Inside,
    Child,
}

#[derive(Default, Clone)]
struct Compound {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    attributes: Vec<(String, Option<String>)>,
    /// Each `:is(a, b)`: the selectors of which one has to be true. Each `:not(a, b)`: those of which none may be.
    is: Vec<Vec<Selector>>,
    not: Vec<Vec<Selector>>,
    /// `:nth-child(an + b)` and `:first-child`: its place among its parent's elements, counted from 1, is b, b + a,
    /// b + 2a and so on (a plain number: a is 0).
    nth_child: Option<(usize, usize)>,
    nth_of_type: Option<(usize, usize)>,
    root: bool,
    /// Something that is never true of a still drawing (:hover, ::before).
    never: bool,
}

/// The animations of a sheet by name: each step's place (0 to 1) and what it sets.
type Keyframes = HashMap<String, Vec<(f32, Vec<(String, String)>)>>;

pub struct Sheet {
    rules: Vec<Rule>,
    /// The animations by name: each step's place (0 to 1) and what it sets (`transform`, `opacity`).
    keyframes: Keyframes,
}

/// The properties that an element takes from its parent when no rule gives it one.
const HANDED_DOWN: [&str; 11] = ["fill", "stroke", "stroke-width", "stroke-linecap", "stroke-linejoin", "stroke-dasharray", "fill-opacity", "stroke-opacity", "visibility", "color", "fill-rule"];
/// The others this module resolves.
const OWN: [&str; 13] = [
    "opacity",
    "display",
    "transform",
    "transform-origin",
    "transform-box",
    "filter",
    "animation",
    "animation-name",
    "animation-duration",
    "animation-delay",
    "animation-iteration-count",
    "animation-direction",
    "animation-timing-function",
];

impl Sheet {
    pub fn parse(css: &str) -> Sheet {
        let mut clean = String::with_capacity(css.len());
        let mut rest = css;
        while let Some(start) = rest.find("/*") {
            clean.push_str(&rest[..start]);
            rest = rest[start..].find("*/").map_or("", |end| &rest[start + end + 2..]);
        }
        clean.push_str(rest);
        let (mut rules, mut keyframes) = (Vec::new(), HashMap::new());
        read_rules(&clean, &mut rules, &mut keyframes);
        Sheet { rules, keyframes }
    }
}

/// The end of a block that opens at `open` (the place of its `{`): the place of its `}`.
fn block_end(text: &str, open: usize) -> usize {
    let mut depth = 0;
    for (at, character) in text[open..].char_indices() {
        match character {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return open + at;
                }
            }
            _ => {}
        }
    }
    text.len()
}

fn read_rules(text: &str, rules: &mut Vec<Rule>, keyframes: &mut Keyframes) {
    let mut at = 0;
    while let Some(open) = text[at..].find('{').map(|found| at + found) {
        let (prelude, close) = (text[at..open].trim(), block_end(text, open));
        let body = &text[open + 1..close.min(text.len())];
        at = (close + 1).min(text.len());
        if let Some(rule) = prelude.strip_prefix('@') {
            // (what a page that can show the card supports, it supports; nothing else of the at-rules is for a still card)
            if rule.starts_with("supports") {
                read_rules(body, rules, keyframes);
            } else if let Some(name) = rule.strip_prefix("keyframes") {
                keyframes.insert(name.trim().to_string(), read_keyframes(body));
            }
            continue;
        }
        let declarations = read_declarations(body);
        for selector in split_top(prelude, ',') {
            let selector = read_selector(selector.trim());
            let weight = weight_of(&selector);
            rules.push(Rule { selector, weight, declarations: declarations.clone() });
        }
    }
}

/// The steps of an animation: `from`, `to` and percentages, several to a block; only what moves or fades a shape.
fn read_keyframes(body: &str) -> Vec<(f32, Vec<(String, String)>)> {
    let (mut steps, mut at) = (Vec::new(), 0);
    while let Some(open) = body[at..].find('{').map(|found| at + found) {
        let close = block_end(body, open);
        let sets: Vec<(String, String)> = split_top(&body[open + 1..close.min(body.len())], ';')
            .into_iter()
            .filter_map(|one| one.split_once(':'))
            .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string()))
            .filter(|(name, _)| matches!(name.as_str(), "transform" | "opacity"))
            .collect();
        for place in body[at..open].split(',') {
            let place = match place.trim() {
                "from" => Some(0.0),
                "to" => Some(1.0),
                percent => percent.strip_suffix('%').and_then(|number| number.trim().parse::<f32>().ok()).map(|number| number / 100.0),
            };
            if let Some(place) = place {
                steps.push((place, sets.clone()));
            }
        }
        at = (close + 1).min(body.len());
    }
    steps.sort_by(|a, b| a.0.total_cmp(&b.0));
    steps
}

/// Splits at a character that is not inside brackets.
fn split_top(text: &str, at: char) -> Vec<&str> {
    let (mut parts, mut depth, mut start) = (Vec::new(), 0, 0);
    for (place, character) in text.char_indices() {
        match character {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            found if found == at && depth == 0 => {
                parts.push(&text[start..place]);
                start = place + character.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts
}

fn read_declarations(body: &str) -> Vec<Declaration> {
    split_top(body, ';')
        .into_iter()
        .filter_map(|one| {
            let (name, value) = one.split_once(':')?;
            let (name, value) = (name.trim().to_ascii_lowercase(), value.trim());
            let (value, important) = value.strip_suffix("!important").map_or((value, false), |value| (value.trim(), true));
            (HANDED_DOWN.contains(&name.as_str()) || OWN.contains(&name.as_str()) || name.starts_with("--")).then(|| (name, value.to_string(), important))
        })
        .collect()
}

fn read_selector(text: &str) -> Selector {
    // The parts, left to right, each with how it hangs on the next; then turned round, the element's own part first.
    let (mut parts, mut depth, mut start) = (Vec::new(), 0, 0);
    let mut pending = Link::Inside;
    let bytes: Vec<(usize, char)> = text.char_indices().collect();
    let mut index = 0;
    let push = |from: usize, to: usize, how: Link, parts: &mut Vec<(Compound, Link)>| {
        let part = text[from..to].trim();
        if !part.is_empty() {
            parts.push((read_compound(part), how));
        }
    };
    while index < bytes.len() {
        let (place, character) = bytes[index];
        match character {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ' ' | '>' if depth == 0 => {
                push(start, place, pending, &mut parts);
                // (a run of spaces with a `>` in it is a child link)
                let mut child = character == '>';
                let mut next = index + 1;
                while next < bytes.len() && matches!(bytes[next].1, ' ' | '>') {
                    child |= bytes[next].1 == '>';
                    next += 1;
                }
                pending = if child { Link::Child } else { Link::Inside };
                start = bytes.get(next).map_or(text.len(), |found| found.0);
                index = next;
                continue;
            }
            _ => {}
        }
        index += 1;
    }
    push(start, text.len(), pending, &mut parts);
    // Each part's link says how the part BEFORE it relates to it: move the links one to the left, and reverse.
    let mut turned: Vec<(Compound, Link)> = Vec::with_capacity(parts.len());
    let count = parts.len();
    for (place, (compound, _)) in parts.iter().enumerate().rev() {
        let how = if place + 1 == count { Link::Own } else { parts[place + 1].1 };
        turned.push((compound.clone(), how));
    }
    turned
}

fn read_compound(text: &str) -> Compound {
    let mut compound = Compound::default();
    let characters: Vec<char> = text.chars().collect();
    let mut at = 0;
    let name = |from: usize| {
        let mut end = from;
        while end < characters.len() && (characters[end].is_alphanumeric() || matches!(characters[end], '-' | '_')) {
            end += 1;
        }
        (characters[from..end].iter().collect::<String>(), end)
    };
    let bracket = |open: usize, close: char| {
        let (mut depth, mut end) = (0, open);
        while end < characters.len() {
            match characters[end] {
                '(' | '[' => depth += 1,
                ')' | ']' => {
                    depth -= 1;
                    if depth == 0 && characters[end] == close {
                        break;
                    }
                }
                _ => {}
            }
            end += 1;
        }
        (characters[open + 1..end.min(characters.len())].iter().collect::<String>(), (end + 1).min(characters.len()))
    };
    while at < characters.len() {
        match characters[at] {
            '.' => {
                let (found, end) = name(at + 1);
                compound.classes.push(found);
                at = end;
            }
            '#' => {
                let (found, end) = name(at + 1);
                compound.id = Some(found);
                at = end;
            }
            '[' => {
                let (inside, end) = bracket(at, ']');
                let (key, value) = inside.split_once('=').map_or((inside.as_str(), None), |(key, value)| (key, Some(value.trim_matches(['"', '\'']).to_string())));
                compound.attributes.push((key.trim().to_string(), value));
                at = end;
            }
            ':' => {
                let double = characters.get(at + 1) == Some(&':');
                let (found, end) = name(at + if double { 2 } else { 1 });
                let (argument, end) = if characters.get(end) == Some(&'(') { bracket(end, ')') } else { (String::new(), end) };
                let list = |argument: &str| split_top(argument, ',').into_iter().map(|one| read_selector(one.trim())).collect::<Vec<Selector>>();
                match found.as_str() {
                    _ if double => compound.never = true,
                    "is" | "where" => compound.is.push(list(&argument)),
                    "not" => compound.not.push(list(&argument)),
                    "nth-child" => compound.nth_child = Some(nth(&argument)),
                    "nth-of-type" => compound.nth_of_type = Some(nth(&argument)),
                    "first-child" => compound.nth_child = Some((0, 1)),
                    "root" => compound.root = true,
                    _ => compound.never = true,
                }
                at = end;
            }
            '*' => at += 1,
            _ => {
                let (found, end) = name(at);
                if end == at {
                    at += 1;
                } else {
                    compound.tag = Some(found.to_ascii_lowercase());
                    at = end;
                }
            }
        }
    }
    compound
}

/// `2n`, `3n+1`, `odd`, `even` or a number, as (a, b).
fn nth(argument: &str) -> (usize, usize) {
    let text: String = argument.chars().filter(|character| !character.is_whitespace()).collect();
    match text.as_str() {
        "odd" => (2, 1),
        "even" => (2, 0),
        text => match text.split_once('n') {
            Some((a, b)) => (if a.is_empty() { 1 } else { a.parse().unwrap_or(0) }, b.trim_start_matches('+').parse().unwrap_or(0)),
            None => (0, text.parse().unwrap_or(usize::MAX)),
        },
    }
}

fn weight_of(selector: &[(Compound, Link)]) -> (u32, u32, u32) {
    selector.iter().fold((0, 0, 0), |(ids, classes, tags), (compound, _)| {
        let inner = |lists: &Vec<Vec<Selector>>| lists.iter().map(|list| list.iter().map(|one| weight_of(one)).max().unwrap_or((0, 0, 0))).fold((0, 0, 0), |sum, one| (sum.0 + one.0, sum.1 + one.1, sum.2 + one.2));
        let (is, not) = (inner(&compound.is), inner(&compound.not));
        (
            ids + u32::from(compound.id.is_some()) + is.0 + not.0,
            classes + compound.classes.len() as u32 + compound.attributes.len() as u32 + u32::from(compound.nth_child.is_some()) + u32::from(compound.nth_of_type.is_some()) + u32::from(compound.root) + is.1 + not.1,
            tags + u32::from(compound.tag.is_some()) + is.2 + not.2,
        )
    })
}

fn has_class(node: Node, class: &str) -> bool {
    node.attribute("class").is_some_and(|classes| classes.split_ascii_whitespace().any(|one| one == class))
}

/// Whether the place (from 1) is one of b, b + a, b + 2a …
fn counts(place: usize, a: usize, b: usize) -> bool {
    if a == 0 { place == b } else { place >= b && (place - b).is_multiple_of(a) }
}

fn matches_compound(node: Node, compound: &Compound) -> bool {
    if compound.never {
        return false;
    }
    // (its place among its parent's elements, from 1: `prev_siblings` begins with the node itself)
    let place = |same_tag: bool| node.prev_siblings().filter(|sibling| sibling.is_element() && (!same_tag || sibling.tag_name().name() == node.tag_name().name())).count();
    compound.tag.as_deref().is_none_or(|tag| node.tag_name().name().eq_ignore_ascii_case(tag))
        && compound.id.as_deref().is_none_or(|id| node.attribute("id") == Some(id))
        && compound.classes.iter().all(|class| has_class(node, class))
        && compound.attributes.iter().all(|(key, value)| node.attribute(key.as_str()).is_some_and(|found| value.as_deref().is_none_or(|value| found == value)))
        && compound.nth_child.is_none_or(|(a, b)| counts(place(false), a, b))
        && compound.nth_of_type.is_none_or(|(a, b)| counts(place(true), a, b))
        && (!compound.root || node.parent_element().is_none())
        && compound.is.iter().all(|list| list.iter().any(|one| matches(node, one)))
        && compound.not.iter().all(|list| !list.iter().any(|one| matches(node, one)))
}

/// Whether a selector (the element's own part first) is true of an element.
fn matches(node: Node, selector: &[(Compound, Link)]) -> bool {
    let Some(((own, _), rest)) = selector.split_first() else { return true };
    if !matches_compound(node, own) {
        return false;
    }
    let Some((_, link)) = rest.first() else { return true };
    match link {
        Link::Child => node.parent_element().is_some_and(|parent| matches(parent, rest)),
        _ => {
            let mut up = node.parent_element();
            while let Some(parent) = up {
                if matches(parent, rest) {
                    return true;
                }
                up = parent.parent_element();
            }
            false
        }
    }
}

/// What `var(--name, otherwise)` stands for, with the custom properties that reach the element.
fn without_var(value: &str, custom: &HashMap<String, String>, depth: usize) -> String {
    let Some(start) = value.find("var(") else { return value.to_string() };
    if depth > 8 {
        return value.to_string();
    }
    let (mut level, mut end) = (0, value.len());
    for (at, character) in value[start..].char_indices() {
        match character {
            '(' => level += 1,
            ')' => {
                level -= 1;
                if level == 0 {
                    end = start + at;
                    break;
                }
            }
            _ => {}
        }
    }
    let inside = &value[start + 4..end];
    let (name, otherwise) = inside.split_once(',').map_or((inside.trim(), ""), |(name, otherwise)| (name.trim(), otherwise.trim()));
    let stands_for = custom.get(name).cloned().unwrap_or_else(|| otherwise.to_string());
    without_var(&format!("{}{}{}", &value[..start], stands_for, &value[(end + 1).min(value.len())..]), custom, depth + 1)
}

/// A declaration that reaches an element: whether it is `!important`, its rule's weight and place, and itself.
type Reaching<'a> = (bool, (u32, u32, u32), usize, &'a Declaration);

/// What an element has after the rules, its own attributes and its parents have had their say.
#[derive(Clone, Default)]
pub struct Resolved {
    pub values: HashMap<String, String>,
    custom: HashMap<String, String>,
}

impl Sheet {
    /// The style of an element, given its parent's.
    pub fn resolve(&self, node: Node, parent: &Resolved) -> Resolved {
        // The rules that reach it, the lightest first; a later one of the same weight wins, `!important` over all.
        let mut reaching: Vec<Reaching> = Vec::new();
        for (order, rule) in self.rules.iter().enumerate() {
            if matches(node, &rule.selector) {
                reaching.extend(rule.declarations.iter().map(|declaration| (declaration.2, rule.weight, order, declaration)));
            }
        }
        reaching.sort_by_key(|(important, weight, order, _)| (*important, *weight, *order));
        let mut own: HashMap<String, String> = HashMap::new();
        // (an attribute like fill="…" is the weakest rule of all; a style="…" the strongest)
        for name in HANDED_DOWN.iter().chain(&["opacity", "display", "transform"]) {
            if let Some(value) = node.attribute(*name) {
                own.insert((*name).to_string(), value.to_string());
            }
        }
        let has_css_transform = reaching.iter().any(|(_, _, _, declaration)| declaration.0 == "transform");
        let mut custom = parent.custom.clone();
        for (_, _, _, (name, value, _)) in &reaching {
            if name.starts_with("--") {
                custom.insert(name.clone(), value.clone());
            } else {
                // (`animation: …` says all of it: what a weaker rule said of its parts is gone)
                if name == "animation" {
                    own.retain(|key, _| !key.starts_with("animation-"));
                }
                own.insert(name.clone(), value.clone());
            }
        }
        for one in node.attribute("style").map(read_declarations).unwrap_or_default() {
            if one.0.starts_with("--") {
                custom.insert(one.0, one.1);
            } else {
                own.insert(one.0, one.1);
            }
        }
        let mut values = HashMap::new();
        for name in HANDED_DOWN {
            let value = own.get(name).filter(|value| value.as_str() != "inherit").or_else(|| parent.values.get(name));
            if let Some(value) = value {
                values.insert(name.to_string(), without_var(value, &custom, 0));
            }
        }
        for name in OWN {
            // (not handed down, unless a rule says `inherit`)
            let value = own.get(name).and_then(|value| if value == "inherit" { parent.values.get(name) } else { Some(value) });
            if let Some(value) = value {
                values.insert(name.to_string(), without_var(value, &custom, 0));
            }
        }
        if has_css_transform {
            values.insert("css-transform".into(), "yes".into());
        }
        Resolved { values, custom }
    }
}

/// A length or an angle as a number: `4px`, `-2.2deg`, `0.5turn`, and the little arithmetic the sheets use,
/// `calc(6px * -1)`.
fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    if let Some(inside) = text.strip_prefix("calc(").and_then(|rest| rest.strip_suffix(')')) {
        // (a sum or a difference: its signs stand between spaces, as CSS wants them; `40px + 10px`)
        for sign in [" + ", " - "] {
            if let Some((a, b)) = inside.rsplit_once(sign) {
                let (a, b) = (number(&format!("calc({a})"))?, number(&format!("calc({b})"))?);
                return Some(if sign == " + " { a + b } else { a - b });
            }
        }
        for sign in ['*', '/'] {
            if let Some((a, b)) = inside.split_once(sign) {
                let (a, b) = (number(a)?, number(b)?);
                return Some(if sign == '*' { a * b } else { a / b });
            }
        }
        return number(inside);
    }
    let (digits, turn) = text.strip_suffix("turn").map_or((text, 1.0), |digits| (digits, 360.0));
    digits.trim_end_matches(|character: char| character.is_ascii_alphabetic() || character == '%').parse::<f64>().ok().map(|value| value * turn)
}

/// A time: `180ms`, `3.4s`, in seconds.
fn seconds(text: &str) -> Option<f32> {
    let text = text.trim();
    text.strip_suffix("ms").map_or_else(|| text.strip_suffix('s').and_then(|digits| digits.parse::<f32>().ok()), |digits| digits.parse::<f32>().ok().map(|value| value / 1000.0))
}

/// Where a transform puts a shape, as the numbers it is made of: moved, turned (degrees), grown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub turn: f32,
    pub wide: f32,
    pub high: f32,
}

impl Pose {
    pub const REST: Pose = Pose { x: 0.0, y: 0.0, turn: 0.0, wide: 1.0, high: 1.0 };

    /// A CSS transform (`translate(4px, 2px) rotate(10deg) scale(.6)`).
    pub fn of(css: &str) -> Pose {
        let mut pose = Pose::REST;
        for (name, numbers) in functions(css) {
            let numbers: Vec<f32> = numbers.into_iter().map(|value| value as f32).collect();
            let get = |at: usize, otherwise: f32| numbers.get(at).copied().unwrap_or(otherwise);
            match name.as_str() {
                "translate" => (pose.x, pose.y) = (pose.x + get(0, 0.0), pose.y + get(1, 0.0)),
                "translateX" => pose.x += get(0, 0.0),
                "translateY" => pose.y += get(0, 0.0),
                "scale" => (pose.wide, pose.high) = (pose.wide * get(0, 1.0), pose.high * get(1, get(0, 1.0))),
                "scaleX" => pose.wide *= get(0, 1.0),
                "scaleY" => pose.high *= get(0, 1.0),
                "rotate" => pose.turn += get(0, 0.0),
                _ => {}
            }
        }
        pose
    }

    fn between(self, other: Pose, part: f32) -> Pose {
        let mix = |a: f32, b: f32| a + (b - a) * part;
        Pose { x: mix(self.x, other.x), y: mix(self.y, other.y), turn: mix(self.turn, other.turn), wide: mix(self.wide, other.wide), high: mix(self.high, other.high) }
    }
}

/// How an animation runs between two of its steps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace {
    Even,
    /// Slow at both ends (`ease`, `ease-in-out` and their kin: near enough at this size).
    Eased,
    /// It jumps: the step before holds until the next one.
    Held,
}

/// An animation of an element: how it stands at each step, and how the steps follow each other in time.
#[derive(Clone, Debug)]
pub struct Animation {
    /// Each step's place (0 to 1), its pose (if it sets one) and how much of the element shows (if it says).
    pub steps: Vec<(f32, Option<Pose>, Option<f32>)>,
    /// One run, in seconds.
    pub lasts: f32,
    /// When it begins, in seconds (before now, if negative).
    pub delay: f32,
    /// How many runs; forever if none.
    pub runs: Option<f32>,
    /// Every other run goes backwards.
    pub there_and_back: bool,
    pub pace: Pace,
    /// It runs once every so many seconds and rests in between (his blinking, which his own code starts in the
    /// simple window).
    pub every: Option<f32>,
    /// The element's pose while nothing runs.
    pub rest: Pose,
    /// When its runs are over it stays as its last step left it (`forwards`): what flew across is gone, not back
    /// at its start.
    pub stays: bool,
    /// How much of the element shows while nothing runs, where the animation itself says how much shows (a thing
    /// that fades in and out: nothing of it before it comes, as its own style says). All of it otherwise.
    pub rest_shows: f32,
}

impl Animation {
    /// The pose and how much shows, so many seconds after the card was made.
    pub fn at(&self, time: f32) -> (Pose, f32) {
        let since = time - self.delay;
        let resting = (self.rest, self.rest_shows);
        if since < 0.0 || self.lasts <= 0.0 {
            return resting;
        }
        // (over, and it stays: as its last step left it)
        if self.stays
            && self.runs.is_some_and(|runs| since / self.lasts >= runs)
            && let Some(last) = self.steps.iter().rev().find(|step| step.0 >= 1.0)
        {
            return (last.1.unwrap_or(self.rest), last.2.unwrap_or(1.0));
        }
        let (run, mut part) = match self.every {
            Some(every) => {
                let within = since % every.max(self.lasts);
                if within > self.lasts {
                    return resting;
                }
                (0.0, within / self.lasts)
            }
            None => ((since / self.lasts).floor(), (since / self.lasts).fract()),
        };
        if self.runs.is_some_and(|runs| since / self.lasts >= runs) {
            // (over, and the sheet does not say `forwards`: back to rest)
            return resting;
        }
        if self.there_and_back && run as i64 % 2 == 1 {
            part = 1.0 - part;
        }
        // The steps on either side of this moment, for the pose and for how much shows each by itself: a step that
        // says nothing about one of them is passed over for it (a flight's steps at 6% and 94% only say how much
        // shows; its way goes from the first step to the last). Where there is none before or none after, the
        // rest stands in.
        let eased = |from: f32, to: f32| {
            let local = if to > from { (part - from) / (to - from) } else { 0.0 };
            match self.pace {
                Pace::Even => local,
                Pace::Eased => local * local * (3.0 - 2.0 * local),
                Pace::Held => 0.0,
            }
        };
        let poses = (self.steps.iter().rev().find(|step| step.0 <= part && step.1.is_some()), self.steps.iter().find(|step| step.0 > part && step.1.is_some()));
        let shown = (self.steps.iter().rev().find(|step| step.0 <= part && step.2.is_some()), self.steps.iter().find(|step| step.0 > part && step.2.is_some()));
        let pose = poses.0.and_then(|step| step.1).unwrap_or(self.rest).between(poses.1.and_then(|step| step.1).unwrap_or(self.rest), eased(poses.0.map_or(0.0, |step| step.0), poses.1.map_or(1.0, |step| step.0)));
        let (from, to) = (shown.0.and_then(|step| step.2).unwrap_or(1.0), shown.1.and_then(|step| step.2).unwrap_or(1.0));
        (pose, from + (to - from) * eased(shown.0.map_or(0.0, |step| step.0), shown.1.map_or(1.0, |step| step.0)))
    }
}

impl Sheet {
    /// The animation an element's style names, if it is one this sheet knows and it moves or fades anything.
    pub fn animation(&self, resolved: &Resolved) -> Option<Animation> {
        let value = |name: &str| resolved.values.get(name).map(String::as_str);
        // What the words of `animation` (and of its parts said one by one) say.
        struct Said {
            name: Option<String>,
            times: Vec<f32>,
            runs: Option<f32>,
            there_and_back: bool,
            pace: Pace,
            stays: bool,
        }
        impl Said {
            fn word(&mut self, word: &str, shorthand: bool) {
                match word {
                    "infinite" => self.runs = None,
                    "alternate" => self.there_and_back = true,
                    "linear" => self.pace = Pace::Even,
                    "ease" | "ease-in" | "ease-out" | "ease-in-out" => self.pace = Pace::Eased,
                    "forwards" | "both" => self.stays = true,
                    "normal" | "backwards" | "running" | "paused" | "reverse" => {}
                    word if word.starts_with("steps(") => self.pace = Pace::Held,
                    word if word.starts_with("cubic-bezier(") => self.pace = Pace::Eased,
                    word => match (seconds(word), word.parse::<f32>()) {
                        (Some(time), _) => self.times.push(time),
                        (None, Ok(count)) => self.runs = Some(count),
                        _ if shorthand => self.name = Some(word.to_string()),
                        _ => {}
                    },
                }
            }
        }
        let mut said = Said { name: None, times: Vec::new(), runs: Some(1.0), there_and_back: false, pace: Pace::Eased, stays: false };
        for part in value("animation").map(|all| split_top(all, ' ')).unwrap_or_default() {
            said.word(part.trim(), true);
        }
        let (mut lasts, mut delay) = (said.times.first().copied(), said.times.get(1).copied());
        // (the parts said one by one win over the shorthand: the resolver has dropped those the shorthand replaced)
        if let Some(named) = value("animation-name") {
            said.name = Some(named.trim().to_string());
        }
        lasts = value("animation-duration").and_then(seconds).or(lasts);
        delay = value("animation-delay").and_then(seconds).or(delay);
        for part in ["animation-iteration-count", "animation-direction", "animation-timing-function", "animation-fill-mode"].into_iter().filter_map(value) {
            said.word(part.trim(), false);
        }
        let Said { name, runs, there_and_back, pace, stays, .. } = said;
        let name = name.filter(|name| name != "none")?;
        let rest = value("transform").map_or(Pose::REST, Pose::of);
        let steps: Vec<(f32, Option<Pose>, Option<f32>)> = self
            .keyframes
            .get(&name)?
            .iter()
            .map(|(place, sets)| {
                let set = |wanted: &str| sets.iter().find(|(name, _)| name == wanted).map(|(_, value)| without_var(value, &resolved.custom, 0));
                (*place, set("transform").map(|transform| Pose::of(&transform)), set("opacity").and_then(|opacity| opacity.trim().parse().ok()))
            })
            .collect();
        if steps.iter().all(|step| step.1.is_none() && step.2.is_none()) {
            return None;
        }
        let every = resolved.custom.get("--glass-every").and_then(|every| seconds(every));
        // (a beat of this module's own, his blinking: only from where the animation itself begins. Eyelids that a mood
        // has closed stay closed; a blink would open them for a moment.)
        if every.is_some() && steps.first().and_then(|step| step.1).is_some_and(|first| first != rest) {
            return None;
        }
        // (where the steps say how much shows, the element's own opacity is what shows while nothing runs)
        let rest_shows = if steps.iter().any(|step| step.2.is_some()) { value("opacity").and_then(|opacity| opacity.trim().parse().ok()).unwrap_or(1.0) } else { 1.0 };
        Some(Animation { steps, lasts: lasts.filter(|lasts| *lasts > 0.0)?, delay: delay.unwrap_or(0.0), runs, there_and_back, pace, every, rest, stays, rest_shows })
    }
}

/// A transform as CSS writes it (`translate(4px, 2px) rotate(10deg) scale(.6)`) as SVG's attribute wants it.
pub fn svg_transform(css: &str) -> String {
    let mut out = String::new();
    for (name, numbers) in functions(css) {
        let get = |at: usize, otherwise: f64| numbers.get(at).copied().unwrap_or(otherwise);
        let one = match name.as_str() {
            "translate" => format!("translate({} {})", get(0, 0.0), get(1, 0.0)),
            "translateX" => format!("translate({} 0)", get(0, 0.0)),
            "translateY" => format!("translate(0 {})", get(0, 0.0)),
            "scale" => format!("scale({} {})", get(0, 1.0), get(1, get(0, 1.0))),
            "scaleX" => format!("scale({} 1)", get(0, 1.0)),
            "scaleY" => format!("scale(1 {})", get(0, 1.0)),
            "rotate" => format!("rotate({})", get(0, 0.0)),
            _ => continue,
        };
        out.push_str(&one);
        out.push(' ');
    }
    out.trim().to_string()
}

/// The functions of a CSS transform, each with its numbers: `translate(4px, calc(6px * -1)) rotate(10deg)`.
fn functions(css: &str) -> Vec<(String, Vec<f64>)> {
    let (mut found, mut rest) = (Vec::new(), css.trim());
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim().to_string();
        let (mut depth, mut close) = (0, rest.len());
        for (at, character) in rest[open..].char_indices() {
            match character {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        close = open + at;
                        break;
                    }
                }
                _ => {}
            }
        }
        let inside = &rest[open + 1..close.min(rest.len())];
        // (numbers apart by commas, or by spaces where nothing is worked out inside)
        let parts: Vec<&str> = if inside.contains(',') || inside.contains("calc(") { split_top(inside, ',') } else { inside.split_ascii_whitespace().collect() };
        found.push((name, parts.into_iter().filter_map(number).collect()));
        rest = rest.get(close + 1..).unwrap_or("").trim_start();
    }
    found
}

/// Where a transform turns and grows from: two lengths, or two parts (0 to 1) of the element's own box.
pub enum Origin {
    Place(f64, f64),
    OfBox(f64, f64),
}

pub fn origin(resolved: &Resolved) -> Origin {
    let text = resolved.values.get("transform-origin").map_or("", String::as_str);
    let of_box = resolved.values.get("transform-box").is_some_and(|value| value == "fill-box");
    let one = |word: &str, otherwise: f64| match word {
        "center" => (0.5, true),
        "left" | "top" => (0.0, true),
        "right" | "bottom" => (1.0, true),
        "" => (otherwise, of_box),
        word => word.strip_suffix('%').map_or_else(|| (word.trim_end_matches("px").parse().unwrap_or(0.0), false), |part| (part.parse::<f64>().unwrap_or(50.0) / 100.0, true)),
    };
    let mut words = text.split_ascii_whitespace();
    let (first, second) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
    // ("top center" names the side first)
    let (first, second) = if matches!(first, "top" | "bottom") { (second, first) } else { (first, second) };
    let (x, x_part) = one(if first.is_empty() && of_box { "center" } else { first }, 0.0);
    let (y, y_part) = one(if second.is_empty() && (of_box || x_part) { "center" } else { second }, 0.0);
    if of_box && (x_part || y_part) { Origin::OfBox(x, y) } else { Origin::Place(x, y) }
}

#[cfg(test)]
mod tests {
    use usvg::roxmltree::Document;

    use super::*;

    fn fill_of(css: &str, svg: &str, id: &str) -> Option<String> {
        let sheet = Sheet::parse(css);
        let document = Document::parse(svg).expect("a drawing");
        fn find<'a>(sheet: &Sheet, node: Node<'a, 'a>, parent: &Resolved, id: &str) -> Option<Resolved> {
            let resolved = sheet.resolve(node, parent);
            if node.attribute("id") == Some(id) {
                return Some(resolved);
            }
            node.children().filter(Node::is_element).find_map(|child| find(sheet, child, &resolved, id))
        }
        find(&sheet, document.root_element(), &Resolved::default(), id).and_then(|resolved| resolved.values.get("fill").cloned())
    }

    #[test]
    fn the_rules_reach_whom_they_should_and_the_heavier_wins() {
        let svg = r#"<svg><g class="herbert is-idle"><g class="hn-unripe"><circle id="a" class="hn-grape" fill="red"/><circle id="b" class="hn-leaf"/></g><g class="ripe"><circle id="c" class="hn-grape"/><path id="d"/><path id="e"/></g></g></svg>"#;
        let css = ".hn-grape { fill: #b7d84a; } .hn-unripe :is(.hn-cherry, .hn-grape) { fill: #a9d46c; } /* a note */ .herbert > .ripe path:nth-child(3) { fill: blue; } .hn-leaf:hover { fill: black; } @keyframes x { from { fill: pink; } to { fill: white; } } .herbert:not(.is-night) .hn-leaf { fill: green; }";
        // a rule beats the attribute; the rule with more to its selector beats the one with less
        assert_eq!(fill_of(css, svg, "a").as_deref(), Some("#a9d46c"));
        assert_eq!(fill_of(css, svg, "c").as_deref(), Some("#b7d84a"));
        // the third child, and only it; nothing from :hover or from an animation; :not
        assert_eq!((fill_of(css, svg, "d"), fill_of(css, svg, "e").as_deref()), (None, Some("blue")));
        assert_eq!(fill_of(css, svg, "b").as_deref(), Some("green"));
        assert_eq!(fill_of(&css.replace("is-night", "is-idle"), svg, "b"), None);
    }

    #[test]
    fn what_is_handed_down_and_what_a_variable_stands_for() {
        let svg = r#"<svg><g class="herbert"><g class="coat"><path id="a"/><path id="b" class="own"/></g></g></svg>"#;
        let css = ".herbert { --ink: #241a45; --pale: var(--missing, #fff6f9); } .coat { fill: var(--ink); opacity: 0.5; } .own { fill: var(--pale) !important; } .herbert .coat .own { fill: red; }";
        assert_eq!(fill_of(css, svg, "a").as_deref(), Some("#241a45"));
        // (!important beats the heavier rule; a variable without a value takes what stands after the comma)
        assert_eq!(fill_of(css, svg, "b").as_deref(), Some("#fff6f9"));
    }

    #[test]
    fn an_animation_is_read_with_its_steps_and_its_timing() {
        let css = ".plant { animation: sway 4s ease-in-out infinite alternate; transform-box: fill-box; } g:nth-of-type(2n) > .plant { animation-duration: 6s; animation-delay: -1.5s; } .bee { --amp: 3px; animation: bob 1s linear infinite; } .still .plant { animation: none; } @keyframes sway { from { transform: rotate(-2deg); } to { transform: rotate(2deg); } } @keyframes bob { 50% { transform: translateY(calc(var(--amp, 6px) * -1)); opacity: 0.5; } }";
        let svg = r#"<svg><g><path id="a" class="plant"/></g><g><path id="b" class="plant"/></g><g class="still"><path id="c" class="plant"/></g><path id="d" class="bee"/></svg>"#;
        let sheet = Sheet::parse(css);
        let document = Document::parse(svg).expect("a drawing");
        let animation = |id: &str| {
            fn find<'a>(sheet: &Sheet, node: Node<'a, 'a>, parent: &Resolved, id: &str) -> Option<Resolved> {
                let resolved = sheet.resolve(node, parent);
                if node.attribute("id") == Some(id) {
                    return Some(resolved);
                }
                node.children().filter(Node::is_element).find_map(|child| find(sheet, child, &resolved, id))
            }
            find(&sheet, document.root_element(), &Resolved::default(), id).and_then(|resolved| sheet.animation(&resolved))
        };
        let (a, b) = (animation("a").expect("a sways"), animation("b").expect("b sways"));
        assert_eq!((a.lasts, a.delay, a.runs, a.there_and_back, a.pace), (4.0, 0.0, None, true, Pace::Eased));
        // (every second one: slower, and already on its way)
        assert_eq!((b.lasts, b.delay), (6.0, -1.5));
        assert!(animation("c").is_none());
        // from -2 to 2 degrees and back: in the middle of a run it stands upright
        assert!((a.at(0.0).0.turn + 2.0).abs() < 1e-4 && a.at(2.0).0.turn.abs() < 1e-4 && (a.at(4.0).0.turn - 2.0).abs() < 0.01 && a.at(6.0).0.turn.abs() < 1e-3);
        // a step in the middle only: it starts and ends at rest; the variable and the arithmetic are worked out
        let d = animation("d").expect("d bobs");
        assert_eq!((d.at(0.0).0, d.at(0.0).1), (Pose::REST, 1.0));
        assert!((d.at(0.5).0.y + 3.0).abs() < 1e-4 && (d.at(0.5).1 - 0.5).abs() < 1e-4 && (d.at(0.25).0.y + 1.5).abs() < 1e-4);
    }

    #[test]
    fn a_css_transform_as_the_drawing_writes_them() {
        assert_eq!(svg_transform("translate(4px, -2px) rotate(10deg) scale(0.62)"), "translate(4 -2) rotate(10) scale(0.62 0.62)");
        assert_eq!(svg_transform("none"), "");
        assert_eq!(Pose::of("translateY(calc(6px * -1)) scale(0.5, 2)"), Pose { x: 0.0, y: -6.0, turn: 0.0, wide: 0.5, high: 2.0 });
    }
}
