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
    /// `:nth-child(n)` and `:first-child`: its place among its parent's elements, counted from 1.
    nth_child: Option<usize>,
    nth_of_type: Option<usize>,
    root: bool,
    /// Something that is never true of a still drawing (:hover, ::before).
    never: bool,
}

pub struct Sheet {
    rules: Vec<Rule>,
}

/// The properties that an element takes from its parent when no rule gives it one.
const HANDED_DOWN: [&str; 11] = ["fill", "stroke", "stroke-width", "stroke-linecap", "stroke-linejoin", "stroke-dasharray", "fill-opacity", "stroke-opacity", "visibility", "color", "fill-rule"];
/// The others this module resolves.
const OWN: [&str; 6] = ["opacity", "display", "transform", "transform-origin", "transform-box", "filter"];

impl Sheet {
    pub fn parse(css: &str) -> Sheet {
        let mut clean = String::with_capacity(css.len());
        let mut rest = css;
        while let Some(start) = rest.find("/*") {
            clean.push_str(&rest[..start]);
            rest = rest[start..].find("*/").map_or("", |end| &rest[start + end + 2..]);
        }
        clean.push_str(rest);
        let mut rules = Vec::new();
        read_rules(&clean, &mut rules);
        Sheet { rules }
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

fn read_rules(text: &str, rules: &mut Vec<Rule>) {
    let mut at = 0;
    while let Some(open) = text[at..].find('{').map(|found| at + found) {
        let (prelude, close) = (text[at..open].trim(), block_end(text, open));
        let body = &text[open + 1..close.min(text.len())];
        at = (close + 1).min(text.len());
        if let Some(rule) = prelude.strip_prefix('@') {
            // (what a page that can show the card supports, it supports; nothing else of the at-rules is for a still card)
            if rule.starts_with("supports") {
                read_rules(body, rules);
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
                    "nth-child" => compound.nth_child = argument.trim().parse().ok().or(Some(usize::MAX)),
                    "nth-of-type" => compound.nth_of_type = argument.trim().parse().ok().or(Some(usize::MAX)),
                    "first-child" => compound.nth_child = Some(1),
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

fn matches_compound(node: Node, compound: &Compound) -> bool {
    if compound.never {
        return false;
    }
    let place = |same_tag: bool| node.prev_siblings().filter(|sibling| sibling.is_element() && (!same_tag || sibling.tag_name().name() == node.tag_name().name())).count();
    compound.tag.as_deref().is_none_or(|tag| node.tag_name().name().eq_ignore_ascii_case(tag))
        && compound.id.as_deref().is_none_or(|id| node.attribute("id") == Some(id))
        && compound.classes.iter().all(|class| has_class(node, class))
        && compound.attributes.iter().all(|(key, value)| node.attribute(key.as_str()).is_some_and(|found| value.as_deref().is_none_or(|value| found == value)))
        && compound.nth_child.is_none_or(|nth| place(false) == nth)
        && compound.nth_of_type.is_none_or(|nth| place(true) == nth)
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
            if let Some(value) = own.get(name) {
                values.insert(name.to_string(), without_var(value, &custom, 0));
            }
        }
        if has_css_transform {
            values.insert("css-transform".into(), "yes".into());
        }
        Resolved { values, custom }
    }
}

/// A transform as CSS writes it (`translate(4px, 2px) rotate(10deg) scale(.6)`) as SVG's attribute wants it.
pub fn svg_transform(css: &str) -> String {
    if css.trim() == "none" {
        return String::new();
    }
    let mut out = String::new();
    for part in css.split(')').map(str::trim).filter(|part| !part.is_empty()) {
        let Some((name, arguments)) = part.split_once('(') else { continue };
        let numbers: Vec<f64> = arguments
            .split([',', ' '])
            .filter(|one| !one.is_empty())
            .filter_map(|one| {
                let one = one.trim();
                let (number, turn) = one.strip_suffix("turn").map_or((one, 1.0), |number| (number, 360.0));
                number.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%').parse::<f64>().ok().map(|value| value * turn)
            })
            .collect();
        let get = |at: usize, otherwise: f64| numbers.get(at).copied().unwrap_or(otherwise);
        let one = match name.trim() {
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
    fn a_css_transform_as_the_drawing_writes_them() {
        assert_eq!(svg_transform("translate(4px, -2px) rotate(10deg) scale(0.62)"), "translate(4 -2) rotate(10) scale(0.62 0.62)");
        assert_eq!(svg_transform("none"), "");
    }
}
