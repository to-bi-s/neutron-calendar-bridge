//! What grows, flies, falls and is put out around Herbert (2.0.0): the drawings, as pieces of SVG in his own
//! 200 × 170 units. Everything here is text; nature.rs puts it into the two layers around his drawing (one behind
//! him, one in front), and nature.css colours and moves it. A plant is drawn standing on the point (0, 0) and placed
//! by a `translate`; a flier is drawn around (0, 0) looking to the right.

use std::fmt::Write as _;

use super::almanac::{self, Butterfly, Foliage, HARVEST, Head, Leafing, Mushroom, Pile, Plant, Popped, Stage, Standing, Stored, Symbol, WalnutTree, Windfall, Yield};

/// Where the ground is.
pub const GROUND: f64 = 162.0;

fn at(x: f64, y: f64, inner: &str) -> String {
    format!(r#"<g transform="translate({x} {y})">{inner}</g>"#)
}

/// A piece at a place.
pub fn placed(x: f64, y: f64, inner: &str) -> String {
    at(x, y, inner)
}

/// Petals around a middle: `count` ellipses of `rx` by `ry`, their middles `out` away from the centre.
fn petals(count: u32, rx: f64, ry: f64, out: f64, class: &str) -> String {
    (0..count).fold(String::new(), |mut all, index| {
        let _ = write!(all, r#"<ellipse class="{class}" rx="{rx}" ry="{ry}" cy="{}" transform="rotate({})"/>"#, -out, f64::from(index) * 360.0 / f64::from(count));
        all
    })
}

// ─── Plants ──────────────────────────────────────────────────────────────────────────────────────────────────────────

fn snowdrop() -> String {
    let bell = |x: f64, y: f64| format!(r#"<path class="hn-white" d="M{} {y} C{} {} {} {} {x} {} C{} {} {} {} {} {y} Z"/><circle class="hn-green" cx="{x}" cy="{}" r="1"/>"#, x - 1.7, x - 2.1, y + 3.0, x - 1.0, y + 4.6, y + 4.6, x + 1.0, y + 4.6, x + 2.1, y + 3.0, x + 1.7, y - 0.2);
    format!(
        r#"<path class="hn-leaf" d="M-1 0 C-4 -4 -5 -7 -4 -9 C-2 -6 -1 -3 0 0 Z"/><path class="hn-leaf" d="M1 0 C4 -3 6 -5 6 -7 C3 -5 2 -3 0 0 Z"/><path class="hn-stem" d="M-2 0 C-2 -7 -4 -10 -6 -11"/><path class="hn-stem" d="M0 0 C0 -9 1 -12 3 -13.5"/><path class="hn-stem" d="M2 0 C3 -5 5 -7 7.5 -8"/>{}{}{}"#,
        bell(-6.4, -10.8),
        bell(3.4, -13.2),
        bell(7.9, -7.8)
    )
}

fn crocus() -> String {
    let flower = |x: f64, top: f64, class: &str| {
        format!(
            r#"<path class="hn-stem" d="M{x} 0 V{}"/><path class="{class}" d="M{} {} C{} {} {} {} {x} {top} C{} {} {} {} {} {} C{} {} {} {} {} {} Z"/><path class="hn-shade" d="M{x} {} V{}"/><circle class="hn-orange" cx="{x}" cy="{}" r="0.8"/>"#,
            top + 6.0,
            x - 2.8, top + 5.0, x - 3.2, top + 1.5, x - 1.2, top + 0.6,
            x + 1.2, top + 0.6, x + 3.2, top + 1.5, x + 2.8, top + 5.0,
            x + 1.6, top + 7.2, x - 1.6, top + 7.2, x - 2.8, top + 5.0,
            top + 1.4, top + 5.6,
            top + 3.0
        )
    };
    format!(r#"<path class="hn-blade" d="M-7 0 L-9 -7 M-2 0 L-2.5 -8 M3 0 L5 -7 M7 0 L9.5 -6"/>{}{}{}"#, flower(-5.0, -10.0, "hn-violet"), flower(0.5, -12.5, "hn-yellow"), flower(6.0, -9.5, "hn-lilac"))
}

fn narcissus() -> String {
    let flower = |x: f64, y: f64, size: f64| at(x, y, &format!(r#"<g transform="scale({size})">{}<circle class="hn-orange" r="2.5"/><circle class="hn-orange-dark" r="1.2"/></g>"#, petals(6, 1.9, 3.6, 3.4, "hn-cream")));
    format!(
        r#"<path class="hn-leaf" d="M-2 0 C-5 -7 -7 -12 -6 -17 C-3 -12 -1 -6 0 0 Z"/><path class="hn-leaf" d="M2 0 C6 -6 8 -10 8 -14 C4 -10 2 -5 0 0 Z"/><path class="hn-stem" d="M-1 0 C-1 -10 -3 -15 -4 -19"/><path class="hn-stem" d="M1 0 C2 -7 4 -10 5 -12"/>{}{}"#,
        flower(-4.2, -19.5, 1.0),
        flower(5.4, -12.5, 0.85)
    )
}

fn tulip() -> String {
    let flower = |x: f64, top: f64, class: &str| {
        format!(
            r#"<path class="{class}" d="M{} {} C{} {} {} {} {} {} C{} {} {} {} {x} {} C{} {} {} {} {} {} C{} {} {} {} {} {} Z"/><path class="hn-shade" d="M{x} {} V{}"/>"#,
            x - 3.6, top,
            x - 4.4, top + 5.0, x - 2.5, top + 8.0, x, top + 8.0,
            x + 2.5, top + 8.0, x + 4.4, top + 5.0, top, // the right corner comes below
            x + 1.2, top + 2.6, x + 2.4, top + 2.6, x + 3.6, top,
            x + 1.8, top - 1.6, x - 1.8, top - 1.6, x - 3.6, top,
            top + 2.2, top + 7.0
        )
    };
    format!(
        r#"<path class="hn-leaf" d="M-3 0 C-9 -5 -10 -11 -8 -15 C-5 -10 -3 -5 -2 0 Z"/><path class="hn-leaf" d="M3 0 C8 -4 10 -8 9 -12 C6 -8 4 -4 2 0 Z"/><path class="hn-stem" d="M-2 0 C-2 -8 -4 -12 -4 -15"/><path class="hn-stem" d="M2 0 C2 -6 4 -8 5 -10"/>{}{}"#,
        flower(-4.0, -23.0, "hn-red"),
        flower(5.2, -17.5, "hn-pink")
    )
}

fn bear_garlic() -> String {
    let umbel = |x: f64, y: f64| {
        let stars = [(-2.6, 0.4), (0.0, -1.6), (2.6, 0.4), (-1.4, 2.2), (1.4, 2.2), (0.0, 0.6)].iter().fold(String::new(), |mut all, (dx, dy)| {
            let _ = write!(all, r#"<g transform="translate({} {})">{}</g>"#, x + dx, y + dy, petals(6, 0.45, 1.1, 1.0, "hn-white"));
            all
        });
        format!(r#"<circle class="hn-white-soft" cx="{x}" cy="{}" r="4.4"/>{stars}"#, y + 0.4)
    };
    format!(
        r#"<path class="hn-leaf-dark" d="M0 0 C-10 -3 -13 -10 -11 -15 C-6 -11 -2 -6 0 0 Z"/><path class="hn-leaf-dark" d="M0 0 C9 -2 13 -8 12 -13 C7 -10 3 -5 0 0 Z"/><path class="hn-leaf" d="M0 0 C-3 -6 -2 -12 1 -15 C3 -10 2 -5 0 0 Z"/><path class="hn-stem" d="M-1 0 C-2 -8 -4 -13 -5 -16"/><path class="hn-stem" d="M1 0 C3 -6 5 -9 7 -11"/>{}{}"#,
        umbel(-5.2, -18.0),
        umbel(7.4, -12.6)
    )
}

fn comfrey() -> String {
    let bell = |x: f64, y: f64, class: &str| format!(r#"<path class="{class}" d="M{} {y} L{} {} Q{x} {} {} {} L{} {y} Z"/>"#, x - 1.1, x - 1.6, y + 4.2, y + 5.4, x + 1.6, y + 4.2, x + 1.1);
    format!(
        r#"<path class="hn-leaf-dark" d="M0 0 C-10 -2 -14 -8 -13 -13 C-7 -11 -2 -6 0 0 Z"/><path class="hn-leaf-dark" d="M0 -6 C8 -8 12 -13 11 -18 C5 -16 1 -11 0 -6 Z"/><path class="hn-leaf" d="M0 -12 C-7 -13 -10 -18 -9 -22 C-4 -20 -1 -16 0 -12 Z"/><path class="hn-stem hn-thick" d="M0 0 C0 -10 0 -18 2 -24 C4 -29 8 -29 9 -26"/><path class="hn-stem" d="M0 -14 C-3 -19 -7 -22 -9 -20"/>{}{}{}{}{}{}"#,
        bell(9.4, -26.4, "hn-pink"),
        bell(7.0, -27.6, "hn-violet"),
        bell(4.4, -26.6, "hn-violet"),
        bell(11.2, -24.0, "hn-pink"),
        bell(-9.0, -20.2, "hn-violet"),
        bell(-6.6, -21.6, "hn-pink")
    )
}

fn rose_head(x: f64, y: f64, size: f64, class: &str) -> String {
    at(
        x,
        y,
        &format!(
            r#"<g transform="scale({size})"><path class="hn-leaf-dark" d="M-5 2 L-7 5 L-3 4 Z M5 2 L7 5 L3 4 Z"/><circle class="{class}" r="5.2"/><path class="hn-petal-line" d="M-3.4 0.6 C-3.4 -3.6 3.4 -3.6 3.4 0.6 M-2 1.4 C-2 -1.6 2 -1.6 2 1.4 M-0.8 1.2 C-0.8 0 0.8 0 0.8 1.2 M-4.4 2.2 C-2 4.6 2 4.6 4.4 2.2"/></g>"#
        ),
    )
}

fn rose() -> String {
    format!(
        r#"<path class="hn-stem hn-thick" d="M0 0 C-1 -9 -5 -16 -6 -25"/><path class="hn-stem hn-thick" d="M1 0 C3 -8 7 -12 8 -18"/><path class="hn-stem" d="M-2 -10 C-6 -11 -9 -13 -10 -15"/><path class="hn-thorn" d="M-1.4 -6 l-2 -0.8 M-3.6 -14 l2 -1 M4.6 -9 l2 -0.4"/><path class="hn-leaf-dark" d="M-10 -15 C-14 -15 -15 -18 -14 -20 C-11 -19 -10 -17 -10 -15 Z M-4 -19 C-1 -20 1 -23 0 -25 C-3 -24 -4 -22 -4 -19 Z M5 -12 C2 -14 2 -17 3 -19 C6 -17 6 -15 5 -12 Z M8 -8 C11 -8 13 -10 13 -12 C10 -12 8 -10 8 -8 Z"/>{}{}{}"#,
        rose_head(-6.2, -28.0, 1.0, "hn-rose"),
        rose_head(8.4, -21.0, 0.9, "hn-rose-light"),
        rose_head(-11.0, -17.0, 0.55, "hn-rose")
    )
}

fn foxglove() -> String {
    // bells down one side of the spike, the largest at the bottom
    let bells = [(-14.0, 1.0), (-18.5, 0.95), (-23.0, 0.85), (-27.0, 0.75), (-30.6, 0.62), (-33.6, 0.5)].iter().enumerate().fold(String::new(), |mut all, (index, (y, size))| {
        let side = if index % 2 == 0 { 1.0 } else { -1.0 };
        let _ = write!(
            all,
            r#"<g transform="translate({} {y}) scale({} {size})"><path class="hn-magenta" d="M0 -1.6 C4 -2.6 7 -1 7.6 2.6 C7.8 4.6 5.8 5.4 4.6 4.4 C3.6 2.4 2 1.6 0 1.4 Z"/><path class="hn-magenta-inside" d="M5 2.2 C6 2 7 2.8 7.2 3.8 C6.6 4.6 5.4 4.6 4.8 4 Z"/><circle class="hn-spot" cx="5.9" cy="3.3" r="0.45"/></g>"#,
            side * 0.6,
            side * size
        );
        all
    });
    format!(
        r#"<path class="hn-leaf-dark" d="M0 0 C-9 -1 -13 -6 -12 -10 C-7 -9 -2 -5 0 0 Z"/><path class="hn-leaf-dark" d="M0 0 C8 -1 12 -5 11 -9 C6 -8 2 -4 0 0 Z"/><path class="hn-leaf" d="M0 -3 C-5 -6 -6 -10 -5 -13 C-2 -11 0 -7 0 -3 Z"/><path class="hn-stem hn-thick" d="M0 0 C0 -14 0 -28 0.6 -37"/>{bells}<path class="hn-bud" d="M0.6 -37 l-1.6 -2.6 l2 0.6 l0.4 -2.4 l1 2.6 Z"/>"#
    )
}

fn mophead(x: f64, y: f64, radius: f64, class: &str) -> String {
    let florets = [(-0.55, -0.35), (0.0, -0.62), (0.55, -0.35), (-0.62, 0.22), (0.0, 0.0), (0.62, 0.22), (-0.3, 0.6), (0.32, 0.6)].iter().fold(String::new(), |mut all, (dx, dy)| {
        let _ = write!(all, r#"<g transform="translate({} {})">{}<circle class="hn-white" r="0.5"/></g>"#, x + dx * radius, y + dy * radius, petals(4, radius * 0.2, radius * 0.24, radius * 0.2, class));
        all
    });
    format!(r#"<circle class="{class} hn-under" cx="{x}" cy="{y}" r="{radius}"/>{florets}"#)
}

fn hydrangea() -> String {
    format!(
        r#"<path class="hn-stem hn-thick" d="M0 0 C-1 -6 -4 -10 -5 -14 M0 0 C2 -5 5 -8 7 -10"/><path class="hn-leaf-dark" d="M-1 -4 C-9 -3 -14 -7 -14 -12 C-8 -12 -3 -9 -1 -4 Z M1 -3 C9 -2 14 -5 15 -10 C9 -10 4 -8 1 -3 Z M-3 -9 C-1 -15 3 -17 7 -16 C6 -11 2 -8 -3 -9 Z"/>{}{}"#,
        mophead(-6.0, -19.0, 7.6, "hn-hydrangea-blue"),
        mophead(8.0, -14.0, 6.2, "hn-hydrangea-pink")
    )
}

fn sunflower() -> String {
    format!(
        r#"<path class="hn-stem hn-stout" d="M0 0 C1 -12 -1 -24 0 -36"/><path class="hn-leaf-dark" d="M0 -10 C-8 -10 -13 -15 -13 -21 C-7 -20 -2 -16 0 -10 Z M0 -17 C8 -17 12 -22 12 -27 C6 -26 2 -22 0 -17 Z"/><g transform="translate(0 -40)"><g class="hn-sun-head">{}<g transform="rotate(12.8)">{}</g><circle class="hn-brown" r="5.4"/><circle class="hn-brown-dark" r="3.2"/><path class="hn-seed" d="M-2 -1 h0.1 M0 -2 h0.1 M2 -1 h0.1 M-1 1 h0.1 M1 1 h0.1 M0 0 h0.1"/></g></g>"#,
        petals(14, 2.0, 4.6, 7.6, "hn-yellow-deep"),
        petals(14, 1.7, 4.0, 6.8, "hn-yellow")
    )
}

/// `standing`: how many of the three are still in the ground; `pulled`: one lies there, just pulled.
fn carrot(standing: usize, pulled: bool) -> String {
    let one = |x: f64, tall: f64| {
        format!(
            r#"<path class="hn-fern" d="M{x} -3.4 C{} -8 {} -11 {} {} M{x} -3.4 C{x} -9 {} -12 {} {} M{x} -3.4 C{} -8 {} -10 {} {} M{} {} l-2 -0.6 M{} {} l2 -0.8 M{} {} l-1.8 -1 M{} {} l1.8 -1"/><path class="hn-carrot-root" d="M{} 0.6 C{} -4.8 {} -4.8 {} 0.6 Z"/><path class="hn-carrot-line" d="M{} -1.2 h1.6 M{} -2.6 h1.4"/>"#,
            x - 1.0, x - 3.6, x - 5.6, -tall,
            x + 1.0, x + 0.6, -tall - 2.0,
            x + 1.0, x + 3.6, x + 5.6, -tall + 1.0,
            x - 2.6, -tall + 5.0, x + 2.6, -tall + 5.6, x + 0.6, -tall + 3.0, x - 3.6, -tall + 2.6,
            x - 2.6, x - 2.6, x + 2.6, x + 2.6,
            x - 1.8, x + 0.2
        )
    };
    let row = [(0.0, 17.0), (-7.0, 15.0), (7.0, 14.0)].iter().take(standing).fold(String::new(), |all, (x, tall)| all + &one(*x, *tall));
    let lying = if pulled {
        r#"<g transform="translate(1 1.6) rotate(8)"><path class="hn-fern" d="M5 -1.6 C8 -3 10 -3.6 12 -3 M5 -1.6 C8 -1.6 10 -1 12 0.4 M5 -1.6 C7 -0.6 8.6 0.6 9.6 2.4"/><path class="hn-carrot-root" d="M5.6 -3.6 C6.8 -2.6 6.8 -0.6 5.6 0.4 L-7 -1.4 Z"/><path class="hn-carrot-line" d="M2.6 -2.9 v1.2 M-0.4 -2.3 v1 M-3.2 -1.9 v0.7"/></g>"#
    } else {
        ""
    };
    format!("{row}{lying}")
}

fn blue_basil() -> String {
    // a bush of dark leaves with purple veins, and many upright spikes of small lilac flowers
    let spike = |x: f64, base: f64, tall: f64, lean: f64| {
        let steps = (tall / 2.2) as u32;
        let flowers = (0..steps).fold(String::new(), |mut all, step| {
            let wide = 2.6 - f64::from(step) * (1.8 / f64::from(steps));
            let _ = write!(all, r#"<ellipse class="{}" cx="{}" cy="{}" rx="{wide:.2}" ry="1.3"/>"#, if step % 2 == 0 { "hn-basil-flower" } else { "hn-basil-bud" }, if step % 2 == 0 { -0.5 } else { 0.5 }, -2.0 - f64::from(step) * 2.2);
            all
        });
        format!(r#"<g transform="translate({x} {base}) rotate({lean})"><path class="hn-basil-stalk" d="M0 0 V{}"/>{flowers}</g>"#, -tall)
    };
    format!(
        r#"<path class="hn-basil-leaf" d="M0 0 C-11 -1 -15 -7 -13 -12 C-7 -11 -2 -6 0 0 Z M0 0 C10 -1 15 -6 14 -11 C8 -10 3 -6 0 0 Z M-2 -3 C-9 -8 -10 -13 -8 -17 C-4 -14 -2 -9 -2 -3 Z M2 -3 C9 -7 11 -12 9 -16 C5 -13 2 -9 2 -3 Z M0 -4 C-3 -9 -2 -14 0 -17 C2 -14 3 -9 0 -4 Z"/><path class="hn-basil-vein" d="M0 0 L-9 -8 M0 0 L9 -7 M-2 -3 L-6 -12 M2 -3 L6 -11 M0 -4 V-13"/>{}{}{}{}{}"#,
        spike(-9.0, -11.0, 11.0, -18.0),
        spike(-4.0, -15.0, 13.0, -7.0),
        spike(1.0, -16.0, 15.0, 2.0),
        spike(6.0, -14.0, 12.0, 10.0),
        spike(11.0, -10.0, 10.0, 20.0)
    )
}

/// The bees that are at the basil while it flowers (around the plant's foot at (0, 0)).
pub fn visiting_bees() -> String {
    [(-9.0, -36.0, 0.0), (4.0, -43.0, 1.3), (13.0, -30.0, 2.4)].iter().fold(String::new(), |mut all, (x, y, late)| {
        let _ = write!(all, r#"<g transform="translate({x} {y})"><g class="hn-visit" style="animation-delay:-{late}s"><circle class="hn-hit" r="4.5"/><g transform="scale(0.95)">{}</g></g></g>"#, bee(false));
        all
    })
}

/// The dandelion with its three heads as they stand (almanac.rs: bud, flower, clock, the wind taking the seeds, bare).
fn dandelion(heads: [Head; 3]) -> String {
    let rays = |from: u32, to: u32| {
        (from..to).fold(String::new(), |mut all, index| {
            let turn = (f64::from(index) * 30.0).to_radians();
            let _ = write!(all, "M{:.1} {:.1} L{:.1} {:.1} ", 1.2 * turn.cos(), 1.2 * turn.sin(), 4.4 * turn.cos(), 4.4 * turn.sin());
            all
        })
    };
    // (what is left on a stalk when the seeds are gone: the small bare knob, and the green that held the flower)
    let knob = r#"<path class="hn-leaf-dark" d="M-0.8 0.4 L-2.9 2.1 L-0.3 1.4 Z M0.8 0.4 L2.9 2.1 L0.3 1.4 Z"/><circle class="hn-clock-heart" r="1.1"/>"#;
    let head = |kind: Head| match kind {
        Head::Bud => r#"<path class="hn-leaf-dark" d="M-1.5 0.8 C-2.2 -1.8 -1.1 -4 0 -4.8 C1.1 -4 2.2 -1.8 1.5 0.8 Z"/><path class="hn-yellow" d="M-0.8 -3.7 L0 -5.6 L0.8 -3.7 Z"/>"#.to_string(),
        Head::Flower => format!(r#"{}{}<circle class="hn-yellow-deep" r="1.5"/>"#, petals(14, 0.7, 2.4, 2.6, "hn-yellow"), petals(9, 0.6, 1.5, 1.3, "hn-yellow-deep")),
        Head::Clock => format!(r#"<circle class="hn-white-soft" r="4.8"/><path class="hn-clock-ray" d="{}"/><circle class="hn-clock-heart" r="1"/>"#, rays(0, 12)),
        // (the wind comes from the left: the seeds on that side still hold, the others are on their way, one after
        // the other, for as long as this head is being emptied)
        Head::Blowing => {
            let leaving = (0..5).fold(String::new(), |mut all, index| {
                let _ = write!(all, r#"<g class="hn-blown hn-blown-{}" style="animation-delay:-{:.1}s"><g transform="scale(0.8)">{}</g></g>"#, index % 3, f64::from(index) * 1.3, seed());
                all
            });
            format!(r#"<path class="hn-white-soft" d="M0 -4.8 A4.8 4.8 0 0 0 0 4.8 Z"/><path class="hn-clock-ray" d="{}"/>{knob}{leaving}"#, rays(3, 10))
        }
        Head::Bare => knob.to_string(),
    };
    let places = [(1.0, -18.6), (5.8, -11.0), (-5.2, -14.0)];
    let all = places.iter().zip(heads).fold(String::new(), |all, ((x, y), kind)| all + &at(*x, *y, &head(kind)));
    format!(
        r#"<path class="hn-leaf-dark" d="M0 0 L-4 -2 L-5 -4.4 L-7.4 -4 L-8.4 -6.6 L-11 -6 L-12.6 -9 C-8 -9 -3 -5 0 0 Z M0 0 L4 -2 L5 -4.4 L7.4 -4 L8.4 -6.6 L11 -6 L12.4 -8.6 C8 -9 3 -5 0 0 Z M0 0 L-1.6 -4 L0.4 -5 L-1 -8 L1.4 -9 L0.6 -12 C3 -9 2.4 -4 0 0 Z"/><path class="hn-stem" d="M-1 0 C-2 -6 -4 -10 -5 -13 M1 0 C2 -5 4 -8 5.4 -10 M0 0 C0 -8 0.6 -13 1 -17"/>{all}"#
    )
}

/// What hangs at one of the tomato vine's four places.
#[derive(Clone, Copy, PartialEq)]
enum Truss {
    Bare,
    Flower,
    Green,
    Red,
}

/// A vine winding up a bamboo rod, tied to it twice, with what each of its four places bears (from the bottom up).
fn tomato(trusses: [Truss; 4]) -> String {
    let places = [(6.0, -9.0, 3.4), (-6.4, -22.0, 3.2), (5.4, -31.0, 3.0), (-4.6, -43.0, 2.6)];
    let hanging = places.iter().zip(trusses).fold(String::new(), |mut all, ((x, y, radius), truss)| {
        let top = y - radius + 0.6;
        match truss {
            Truss::Bare => {}
            Truss::Flower => all += &at(*x, *y, &petals(5, 0.8, 1.6, 1.4, "hn-yellow")),
            Truss::Green | Truss::Red => {
                let _ = write!(all, r#"<circle class="{}" cx="{x}" cy="{y}" r="{radius}"/><path class="hn-tomato-top" d="M{x} {top} l-1.6 -0.6 M{x} {top} l1.6 -0.6 M{x} {top} v-1.4"/>"#, if truss == Truss::Red { "hn-tomato" } else { "hn-tomato-green" });
            }
        }
        all
    });
    format!(
        r#"<path class="hn-bamboo" d="M0 0 V-56"/><path class="hn-bamboo-node" d="M-1.5 -12 h3 M-1.5 -27 h3 M-1.5 -42 h3"/><path class="hn-stem hn-thick" d="M1 0 C5 -8 -5 -14 -1 -22 C3 -30 -4 -36 0 -44 C1 -47 0 -49 0 -51"/><path class="hn-leaf-dark" d="M-1 -10 C-8 -10 -11 -14 -11 -18 C-6 -18 -2 -15 -1 -10 Z M1 -18 C8 -18 11 -22 11 -26 C6 -26 2 -23 1 -18 Z M-1 -30 C-7 -30 -10 -34 -10 -37 C-5 -37 -2 -34 -1 -30 Z M1 -40 C7 -40 9 -44 9 -47 C5 -46 2 -44 1 -40 Z M0 -50 C-4 -52 -4 -56 -2 -58 C1 -56 1 -53 0 -50 Z"/><path class="hn-twine" d="M-2.2 -22.6 h4.4 M-2.2 -36.6 h4.4"/>{hanging}"#
    )
}

/// The tomato on a day of its year: flowers first, then green fruit from the bottom up, then red; and at the end the
/// red ones are picked from the bottom up.
fn tomato_on(plant: Plant, through: f64) -> String {
    use Truss::{Bare, Flower, Green, Red};
    tomato(if plant == Plant::TomatoGreen {
        match through {
            t if t < 0.2 => [Flower, Flower, Bare, Bare],
            t if t < 0.45 => [Green, Flower, Flower, Bare],
            t if t < 0.75 => [Green, Green, Flower, Flower],
            _ => [Green, Green, Green, Flower],
        }
    } else {
        match through {
            t if t < 0.15 => [Red, Green, Green, Green],
            t if t < 0.35 => [Red, Red, Green, Green],
            t if t < HARVEST => [Red, Red, Red, Green],
            t if t < 0.87 => [Bare, Red, Red, Red],
            t if t < 0.94 => [Bare, Bare, Red, Red],
            _ => [Bare, Bare, Bare, Red],
        }
    })
}

/// A ladybird with its seven spots, seen from above, its head upwards.
pub fn ladybird() -> String {
    r#"<g class="hn-crawl"><g class="hn-ladybird"><path class="hn-coal" d="M-1.5 -1.5 A1.7 1.5 0 0 1 1.5 -1.5 Z"/><circle class="hn-ladybird-shell" cy="0.3" r="2.2"/><path class="hn-ladybird-ink" d="M0 -1.9 V2.5"/><circle class="hn-coal" cx="-1.05" cy="-0.5" r="0.45"/><circle class="hn-coal" cx="1.05" cy="-0.5" r="0.45"/><circle class="hn-coal" cx="-1.15" cy="1.05" r="0.45"/><circle class="hn-coal" cx="1.15" cy="1.05" r="0.45"/><circle class="hn-coal" cy="-1.3" r="0.4"/><circle class="hn-coal" cx="-0.5" cy="1.9" r="0.35"/><circle class="hn-coal" cx="0.5" cy="1.9" r="0.35"/></g></g>"#.to_string()
}

/// An acorn, lying on (0, 0).
pub fn acorn() -> String {
    r#"<g class="hn-acorn"><ellipse class="hn-acorn-nut" cy="-2.2" rx="2" ry="2.6"/><path class="hn-acorn-cap" d="M-2.3 -3.4 C-2.3 -6.2 2.3 -6.2 2.3 -3.4 Z"/><path class="hn-acorn-stalk" d="M0 -5.6 v-1.4"/></g>"#.to_string()
}

/// A dandelion seed on its parachute.
pub fn seed() -> String {
    r#"<g class="hn-seed"><path class="hn-clock-ray" d="M0 0 V4.4 M0 0 L-2.4 -1.6 M0 0 L-1.2 -2.6 M0 0 V-3 M0 0 L1.2 -2.6 M0 0 L2.4 -1.6"/><ellipse class="hn-seed-grain" cy="4.9" rx="0.5" ry="1"/></g>"#.to_string()
}

/// The squirrel, looking to the left: running (with the nut in its mouth, or without), or sitting up and chewing.
pub fn squirrel(sitting: bool, taken: Option<Windfall>) -> String {
    let head = |x: f64, y: f64| {
        format!(
            r#"<path class="hn-squirrel-fur" d="M{} {} l-0.6 -3.6 l2.2 2.4 Z M{} {} l0.8 -3.4 l1.4 3 Z"/><circle class="hn-squirrel-fur" cx="{x}" cy="{y}" r="3.8"/><ellipse class="hn-squirrel-belly" cx="{}" cy="{}" rx="1.8" ry="1.4"/><circle class="hn-coal" cx="{}" cy="{}" r="0.75"/><circle class="hn-coal" cx="{}" cy="{}" r="0.5"/>"#,
            x, y - 3.2, x + 2.8, y - 3.4, x - 2.2, y + 1.6, x - 1.0, y - 0.8, x - 3.9, y + 1.0
        )
    };
    if sitting {
        format!(
            r#"<g class="hn-squirrel hn-squirrel-sits"><path class="hn-squirrel-fur hn-squirrel-tail" d="M5 0 C17 -1 19 -15 11 -21 C6 -24.6 1 -21 3.6 -16.6 C6.6 -12 7 -6 3 -2 Z"/><path class="hn-squirrel-light" d="M8 -4 C13 -8 13 -15 9.6 -18.6"/><ellipse class="hn-squirrel-fur" cy="-6.4" rx="5" ry="6.6"/><ellipse class="hn-squirrel-belly" cx="-2.2" cy="-5.4" rx="2.6" ry="4.6"/><ellipse class="hn-squirrel-fur" cx="-2" cy="-0.8" rx="3.6" ry="1.4"/><g class="hn-squirrel-head">{}</g><g transform="translate(-6.8 -8.2) scale(0.8)"><g class="hn-nibble">{}</g></g><path class="hn-squirrel-arm" d="M-1.4 -9.4 C-3.4 -8.8 -4.8 -9.2 -5.8 -9.8"/></g>"#,
            head(-3.4, -14.4),
            taken.map(windfall).unwrap_or_default()
        )
    } else {
        format!(
            r#"<g class="hn-squirrel hn-squirrel-runs"><path class="hn-squirrel-fur" d="M6 -5 C12 -12 20 -11 22 -4 C17 -6 12 -4 7 -2.6 Z"/><path class="hn-squirrel-leg hn-squirrel-leg-a" d="M-4 -2.6 l-2.4 2.6 M4 -2.6 l2.6 2.6"/><path class="hn-squirrel-leg hn-squirrel-leg-b" d="M-2 -2.4 l1.6 2.4 M5.6 -2.8 l-1.4 2.8"/><ellipse class="hn-squirrel-fur" cy="-5" rx="7.4" ry="3.6"/><ellipse class="hn-squirrel-belly" cx="-1" cy="-3.6" rx="4.6" ry="1.6"/>{}{}</g>"#,
            head(-8.4, -7.2),
            taken.map(|kind| format!(r#"<g transform="translate(-12.6 -3.6) scale(0.8)">{}</g>"#, windfall(kind))).unwrap_or_default()
        )
    }
}

/// How the hedgehog is at the moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hedgehog {
    /// Trotting along, its short legs going.
    Trotting,
    /// Caught: rolled up into a ball of spines, the tip of its nose just showing.
    Rolled,
    /// With a walnut in its mouth.
    WithNut,
}

/// The hedgehog, standing on (0, 0) and looking to the left.
pub fn hedgehog(how: Hedgehog) -> String {
    if how == Hedgehog::Rolled {
        let spikes = (0..14u32).fold(String::new(), |mut all, index| {
            let turn = f64::from(index) * 360.0 / 14.0;
            let _ = write!(all, r#"<path class="hn-hedgehog-spike" transform="rotate({turn:.0} 0 -6.4)" d="M0 -12.6 v-2.6"/>"#);
            all
        });
        return format!(
            r#"<g class="hn-hedgehog hn-hedgehog-rolled">{spikes}<circle class="hn-hedgehog-spines" cy="-6.4" r="6.6"/><path class="hn-hedgehog-quill" d="M-3.6 -9 l-1 -1.8 M0 -10 v-2 M3.6 -9 l1 -1.8 M-5 -5.6 l-2 -0.6 M5 -5.6 l2 -0.6 M-2.4 -3.4 l-1 1.6 M2.4 -3.4 l1 1.6 M0 -6.6 v-1.6"/><ellipse class="hn-hedgehog-face" cx="-4.4" cy="-2.6" rx="2" ry="1.3"/><circle class="hn-coal" cx="-6" cy="-2.4" r="0.7"/></g>"#
        );
    }
    let legs = if how == Hedgehog::Trotting {
        r#"<path class="hn-squirrel-leg hn-squirrel-leg-a" d="M-4.6 -1.2 l-1 1.6 M4 -1.2 l1 1.6"/><path class="hn-squirrel-leg hn-squirrel-leg-b" d="M-2 -1.2 l0.8 1.6 M6.4 -1.2 l-0.8 1.6"/>"#
    } else {
        r#"<path class="hn-hedgehog-leg" d="M-4.6 -1.2 l-0.6 1.6 M-2 -1.2 l0.4 1.6 M4 -1.2 l0.4 1.6 M6.4 -1.2 l0.6 1.6"/>"#
    };
    let nut = if how == Hedgehog::WithNut { format!(r#"<g transform="translate(-14 -1.4) scale(0.72)">{}</g>"#, windfall(Windfall::Walnut)) } else { String::new() };
    format!(
        r#"<g class="hn-hedgehog">{legs}<path class="hn-hedgehog-spike" d="M-5.6 -7 l-1.8 -2.2 M-2.8 -9 l-0.8 -2.6 M0.6 -9.8 l0.2 -2.8 M4 -9.2 l1.2 -2.4 M6.8 -7.2 l2 -1.8 M8.4 -4.2 l2.4 -0.8 M8.6 -1.6 l2.2 0.6"/><path class="hn-hedgehog-spines" d="M-6.8 -0.8 C-8 -6.4 -3.2 -10 2 -9.6 C7 -9.2 9.6 -5.2 8.8 -0.8 Z"/><path class="hn-hedgehog-quill" d="M-3.4 -6.4 l-1 -1.6 M-0.4 -7.6 l-0.4 -1.8 M2.8 -7.4 l0.6 -1.8 M5.6 -5.8 l1.4 -1.2 M-1.6 -4.2 l-1 -1.4 M2 -4.8 l0.2 -1.8 M5.2 -3 l1.6 -0.8 M-4.4 -3 l-1.4 -1"/><path class="hn-hedgehog-face" d="M-5.4 -0.8 C-8.4 -1 -11.4 -1.4 -13 -1.8 C-12.2 -4.6 -9.2 -6.4 -5.8 -5.8 C-4.6 -4.2 -4.6 -2.2 -5.4 -0.8 Z"/><ellipse class="hn-hedgehog-face" cx="-6.2" cy="-6" rx="1.3" ry="1.5"/><circle class="hn-coal" cx="-13" cy="-2" r="0.85"/><circle class="hn-coal" cx="-9.2" cy="-3.8" r="0.65"/>{nut}</g>"#
    )
}

/// Somebody running along the ground from one x to another (drawn looking left; turned round when running right).
pub fn runner(inner: &str, from: f64, to: f64, seconds: f64) -> String {
    let facing = if to > from { -1 } else { 1 };
    format!(r#"<g class="hn-run" style="--from:{from:.0}px;--to:{to:.0}px;--dur:{seconds:.2}s"><g class="hn-hop"><g transform="scale({facing} 1)">{inner}</g></g></g>"#)
}

/// Where the squirrel sits and chews: beyond his frame, where only a side panel pulled wide shows it, under his
/// walnut tree.
pub const SQUIRREL_SEAT: f64 = 240.0;

/// Something that climbs the walnut tree's trunk, from one height to another, its head first: the squirrel on its
/// way down from its hole, and back up with what it fetched.
pub fn climber(inner: &str, from: f64, to: f64, seconds: f64) -> String {
    // (drawn running to the left with its feet down: turned so that its head leads and its feet hold the trunk)
    let turned = if to < from { "rotate(90) scale(1 -1)" } else { "rotate(-90)" };
    format!(r#"<g class="hn-climb" style="--x:{TRUNK_SIDE:.0}px;--from:{from:.0}px;--to:{to:.0}px;--dur:{seconds:.2}s"><g transform="{turned}">{inner}</g></g>"#)
}

fn forget_me_not() -> String {
    // a low cushion: many small flowers of five sky-blue petals round a yellow eye, a few buds still pink
    let flower = |x: f64, y: f64, size: f64| format!(r#"<g transform="translate({x} {y}) scale({size})">{}<circle class="hn-yellow" r="0.8"/></g>"#, petals(5, 1.05, 1.25, 1.35, "hn-forget"));
    let flowers = [(-8.6, -6.4, 0.95), (-5.0, -9.6, 1.05), (-1.4, -6.6, 0.9), (1.8, -10.6, 1.1), (5.4, -7.2, 1.0), (8.8, -9.4, 0.9), (-2.6, -11.6, 0.85), (9.6, -5.0, 0.8), (-10.0, -9.6, 0.8), (4.2, -4.4, 0.85)].iter().fold(String::new(), |all, (x, y, size)| all + &flower(*x, *y, *size));
    format!(
        r#"<path class="hn-leaf" d="M0 0 C-7 -1 -11 -4 -12 -7 C-7 -7 -3 -4 0 0 Z M0 0 C7 -1 11 -3 12 -6 C7 -6 3 -4 0 0 Z M0 0 C-2 -4 -1 -7 1 -9 C2 -6 2 -3 0 0 Z"/><path class="hn-stem" d="M-2 0 C-4 -3 -7 -5 -8.6 -6 M-1 0 C-2 -4 -4 -7 -5 -9 M0 0 C1 -4 1.4 -8 1.8 -10 M1 0 C3 -3 4.6 -5 5.4 -7 M2 0 C5 -3 7.6 -6 8.8 -9"/>{flowers}<circle class="hn-forget-bud" cx="-7.4" cy="-11.6" r="0.9"/><circle class="hn-forget-bud" cx="7.2" cy="-11.8" r="0.9"/>"#
    )
}

/// The plum tree, standing on (0, 0), 34 tall: bare wood in winter, white blossom on the wood in April, a green
/// crown with `kept` of its six plums in it, a golden crown in autumn.
fn plum_tree(kept: usize, foliage: Foliage) -> String {
    let plum = |x: f64, y: f64| format!(r#"<g transform="translate({x} {y})"><ellipse class="hn-plum" rx="1.9" ry="2.6"/><path class="hn-plum-seam" d="M0 -2.4 C0.8 -1 0.8 1 0 2.4"/><path class="hn-shine" d="M-1 -1.2 q0.2 -0.8 0.8 -1"/></g>"#);
    let plums = [(-7.4, -17.6), (4.4, -18.4), (1.6, -27.0), (-2.0, -21.4), (8.6, -22.6), (-5.6, -25.6)].iter().take(kept).fold(String::new(), |all, (x, y)| all + &plum(*x, *y));
    let wood = r#"<path class="hn-wood" d="M0 0 C1 -6 -1 -10 0 -15 M0 -11 C-3 -13 -5 -15 -6 -18 M0 -13 C3 -15 5 -16 6 -19"/>"#;
    // (the boughs and twigs that the crown hides in summer)
    let twigs = r#"<path class="hn-wood hn-twigs" d="M0 -15 C0 -20 -1 -25 0 -32 M-6 -18 C-8 -21 -10 -23 -11.6 -26 M-6 -18 C-5 -22 -5 -25 -6.4 -28.6 M6 -19 C8 -21 10 -24 12 -26.4 M6 -19 C6 -23 7 -26 6.2 -29.6 M0 -23 C-2 -26 -3 -28 -3.6 -31.4 M0 -25 C2 -27 4 -29 4.6 -31.6 M-9 -22.4 l-3 -0.6 M9 -22.6 l3.4 -0.2"/>"#;
    let crown = |class: &str| format!(r#"<circle class="{class}" cx="-5.6" cy="-21" r="6.4"/><circle class="{class}" cx="5.6" cy="-21.6" r="6.6"/><circle class="{class}" cy="-27" r="7.4"/><circle class="{class}-light" cx="-2.4" cy="-28.6" r="3.4"/><circle class="{class}-light" cx="6.6" cy="-23.6" r="2.6"/>"#);
    match foliage {
        Foliage::Bare => format!("{wood}{twigs}"),
        Foliage::Blossom => {
            let places = [(-11.4, -26.0), (-8.4, -21.6), (-6.4, -28.4), (-5.4, -24.0), (-3.6, -31.2), (-1.6, -27.0), (0.0, -32.0), (0.4, -21.0), (2.6, -28.6), (4.6, -31.4), (6.2, -29.4), (6.6, -23.6), (9.4, -22.4), (11.8, -26.2), (-3.0, -17.6), (3.6, -18.0)];
            let blossom = places.iter().fold(String::new(), |all, (x, y)| all + &at(*x, *y, &format!(r#"{}<circle class="hn-plum-blossom-heart" r="0.55"/>"#, petals(5, 0.7, 0.95, 0.95, "hn-plum-blossom"))));
            format!("{wood}{twigs}{blossom}")
        }
        Foliage::Green => format!("{wood}{}{plums}", crown("hn-treetop")),
        Foliage::Autumn => format!("{wood}{}", crown("hn-treetop-autumn")),
    }
}

/// Where his plum tree stands: at the far left of his card, most of it beyond his frame.
pub const TREE: f64 = -36.0;

/// His plum tree as it stands on a day, on (0, 0), about 75 tall: in leaf as the season has it, its plums small and
/// green at first, then purple, then fewer as he picks them.
pub fn tree_on(garden: &almanac::Garden) -> String {
    let kept = garden.plums.map_or(0, |plums| 6 - (plums.harvested() * 6.0).floor() as usize);
    let unripe = matches!(garden.plums, Some(Standing { stage: Stage::Growing(_), .. }));
    format!(r#"<g class="hn-tree{}" transform="scale(2.2)"><g class="hn-plant hn-plum">{}</g></g>"#, if unripe { " hn-unripe" } else { "" }, plum_tree(kept, garden.foliage))
}

/// What has just come up: two small leaves on a short stalk, whatever it will be.
fn sprout() -> String {
    r#"<path class="hn-stem" d="M0 0 V-4"/><path class="hn-leaf" d="M0 -4 C-4 -5 -5.4 -8 -4.4 -9.4 C-1.4 -9 0 -6.8 0 -4 Z M0 -4 C4 -5 5.4 -8 4.4 -9.4 C1.4 -9 0 -6.8 0 -4 Z"/>"#.to_string()
}

fn pinecone() -> String {
    r#"<g transform="translate(0 -2) rotate(-62) scale(0.62)"><path class="hn-cone" d="M-4.4 0 C-5 -5 -3 -10 0 -12 C3 -10 5 -5 4.4 0 C2.4 1.4 -2.4 1.4 -4.4 0 Z"/><path class="hn-cone-line" d="M-4.2 -2.4 Q0 -0.4 4.2 -2.4 M-3.8 -5.2 Q0 -3.2 3.8 -5.2 M-2.8 -7.8 Q0 -6 2.8 -7.8 M-1.6 -10 Q0 -8.8 1.6 -10 M0 -12 V0.6 M-2.2 -11 L-2.2 0.8 M2.2 -11 L2.2 0.8"/></g>"#.to_string()
}

/// A clump of mushrooms, standing on (0, 0).
pub fn mushroom(kind: Mushroom) -> String {
    match kind {
        // two penny buns: a fat pale stem under a brown cap like a roll
        Mushroom::Porcini => {
            let one = |x: f64, size: f64| {
                format!(
                    r#"<g transform="translate({x} 0) scale({size})"><path class="hn-porcini-stem" d="M-2.6 0 C-3.8 -2 -3.2 -5 -1.6 -7 H1.6 C3.2 -5 3.8 -2 2.6 0 Z"/><path class="hn-porcini-cap" d="M-6.4 -6.6 C-6.4 -11.8 6.4 -11.8 6.4 -6.6 C4 -5.4 -4 -5.4 -6.4 -6.6 Z"/><path class="hn-porcini-shine" d="M-3.8 -9.2 q1.6 -1.6 3.8 -1.6"/></g>"#
                )
            };
            one(-2.0, 1.0) + &one(6.0, 0.62)
        }
        // a parasol, open like an umbrella on a thin banded stem with a ring, and a young one beside it, still closed
        Mushroom::Parasol => r#"<path class="hn-parasol-stem" d="M-1.5 0 C-0.9 -1 -0.8 -9 -0.6 -15 H0.6 C0.8 -9 0.9 -1 1.5 0 Z"/><path class="hn-parasol-scale" d="M-0.8 -3.4 h1.6 M-0.7 -6 h1.4 M-0.7 -8.4 h1.4"/><path class="hn-parasol-ring" d="M-1.7 -11 H1.7"/><path class="hn-parasol-cap" d="M-9.4 -15 C-7 -19.4 7 -19.4 9.4 -15 C5 -13.8 -5 -13.8 -9.4 -15 Z"/><ellipse class="hn-parasol-umbo" cy="-17.8" rx="2.1" ry="0.9"/><path class="hn-parasol-scale" d="M-6 -16 h1.3 M-3.2 -16.7 h1.1 M2.6 -16.7 h1.1 M5 -16 h1.3 M-0.4 -16 h0.9"/><g transform="translate(7.4 0)"><path class="hn-parasol-stem" d="M-1.2 0 C-0.7 -1 -0.6 -5 -0.5 -8 H0.5 C0.6 -5 0.7 -1 1.2 0 Z"/><ellipse class="hn-parasol-cap" cy="-9.8" rx="2.5" ry="3.1"/><ellipse class="hn-parasol-umbo" cy="-12.2" rx="1.5" ry="0.7"/></g>"#.to_string(),
        // three field mushrooms, white, with rosy gills
        Mushroom::Champignon => {
            let one = |x: f64, size: f64| {
                format!(
                    r#"<g transform="translate({x} 0) scale({size})"><path class="hn-champignon-stem" d="M-1.5 0 C-1.3 -2 -1.3 -3.4 -1.1 -4.6 H1.1 C1.3 -3.4 1.3 -2 1.5 0 Z"/><path class="hn-champignon" d="M-4.7 -4.2 C-4.7 -8.6 4.7 -8.6 4.7 -4.2 C3 -3.4 -3 -3.4 -4.7 -4.2 Z"/><path class="hn-gills" d="M-3.6 -3.8 Q0 -2.9 3.6 -3.8"/></g>"#
                )
            };
            one(-5.4, 1.0) + &one(1.4, 0.72) + &one(6.6, 0.9)
        }
    }
}

/// A clump as it stands on a day: it comes up small and is full-grown after a quarter of its days.
pub fn popped(one: &Popped) -> String {
    format!(r#"<g class="hn-mushroom hn-{}" transform="scale({:.2})">{}</g>"#, one.kind.name(), GROWN * (0.5 + 0.5 * (one.through * 4.0).min(1.0)), mushroom(one.kind))
}

/// Where mushrooms come up (`almanac::MUSHROOM_PLACES` of them): to both sides of him and out into the beds, but not
/// where his vase, his crate, his keepsakes or his pile are.
pub const MUSHROOM_SPOTS: [f64; 12] = [-48.0, -20.0, -5.0, 9.0, 25.0, 41.0, 170.0, 185.0, 200.0, 214.0, 262.0, 272.0];

/// A cherry petal, around (0, 0).
pub fn petal() -> String {
    r#"<path class="hn-petal" d="M0 -1.7 C1.5 -1.3 1.7 0.5 0 1.7 C-1.7 0.5 -1.5 -1.3 0 -1.7 Z"/>"#.to_string()
}

/// The petals that have come down, under the branch: from the card's left edge to a little into his frame.
pub fn petals_on_the_ground() -> String {
    [(-82.0, 163.0, 20.0), (-71.0, 165.0, -60.0), (-64.0, 162.5, 100.0), (-55.0, 164.5, 40.0), (-47.0, 163.0, -20.0), (-38.0, 165.5, 150.0), (-30.0, 162.5, 70.0), (-21.0, 164.0, -80.0), (-13.0, 165.0, 10.0), (-6.0, 162.5, 120.0), (2.0, 164.5, -40.0), (9.0, 163.0, 60.0), (17.0, 165.0, -110.0), (26.0, 163.5, 30.0), (36.0, 165.0, 170.0)]
        .iter()
        .fold(String::from(r#"<g class="hn-lying">"#), |mut all, (x, y, turn)| {
            let _ = write!(all, r#"<g transform="translate({x} {y}) rotate({turn}) scale(0.9 0.6)">{}</g>"#, petal());
            all
        })
        + "</g>"
}

/// A pair of leaves at height `y` on a stalk that stands on x = 0, each `long`.
fn leaf_pair(y: f64, long: f64, class: &str) -> String {
    let one = |side: f64| {
        format!(
            "M0 {y:.1} C{:.1} {:.1} {:.1} {:.1} {:.1} {:.1} C{:.1} {:.1} {:.1} {:.1} 0 {y:.1} Z",
            side * long * 0.3,
            y - long * 0.55,
            side * long * 0.8,
            y - long * 0.6,
            side * long,
            y - long * 0.3,
            side * long * 0.7,
            y + long * 0.12,
            side * long * 0.3,
            y + long * 0.12
        )
    };
    format!(r#"<path class="{class}" d="{} {}"/>"#, one(-1.0), one(1.0))
}

/// A stalk standing on (x, 0), `tall` and leaning by `lean` degrees, with leaves in pairs up its length: `step` apart,
/// the lowest `long`, smaller towards the top. `at_pair` adds what sits where the upper leaves do (small flowers, the
/// nettle's strings), `top` what the stalk ends in, drawn around (0, 0).
fn stalk(x: f64, tall: f64, lean: f64, (step, long, class): (f64, f64, &str), at_pair: impl Fn(f64) -> String, top: &str) -> String {
    let mut inner = String::new();
    let mut up = step * 0.8;
    while up < tall - 1.0 {
        inner += &leaf_pair(-up, long * (1.0 - 0.5 * up / tall), class);
        if up > tall * 0.45 {
            inner += &at_pair(-up);
        }
        up += step;
    }
    format!(r#"<g transform="translate({x} 0) rotate({lean})"><path class="hn-stem" d="M0 0 V{}"/>{inner}<g transform="translate(0 {})">{top}</g></g>"#, -tall, -tall)
}

fn daisy() -> String {
    // a rosette of small leaves, and three flowers on short stalks: white rays round a yellow middle
    let flower = |x: f64, y: f64, size: f64| format!(r#"<g transform="translate({x} {y}) scale({size})">{}<circle class="hn-yellow" r="1"/></g>"#, petals(10, 0.5, 1.45, 1.5, "hn-white"));
    format!(
        r#"<path class="hn-leaf" d="M0 0 C-5 -0.4 -7.4 -2 -7.8 -3.8 C-4.6 -4 -1.6 -2.4 0 0 Z M0 0 C5 -0.4 7.4 -1.8 7.8 -3.4 C4.6 -3.8 1.6 -2.4 0 0 Z M0 0 C-1.8 -2.4 -1.2 -4.6 0.4 -5.6 C1.6 -3.8 1.2 -1.8 0 0 Z"/><path class="hn-stem" d="M-1 0 C-2.4 -3 -3.6 -5.4 -4.6 -7.6 M0.4 0 C0.8 -4 1 -7 1.4 -10 M1.4 0 C3 -2.4 4.4 -4.2 5.8 -6"/>{}{}{}"#,
        flower(-4.6, -7.6, 0.95),
        flower(1.4, -10.0, 1.1),
        flower(5.8, -6.0, 0.85)
    )
}

fn hyacinth() -> String {
    // strap leaves, and a thick stalk dense with small bells, fewer towards its tip
    let bells = (0..7u32).fold(String::new(), |mut all, row| {
        let y = -9.0 - f64::from(row) * 1.9;
        let across: &[f64] = match row {
            0..=3 => &[-2.0, 0.0, 2.0],
            4 | 5 => &[-1.1, 1.1],
            _ => &[0.0],
        };
        for (index, x) in across.iter().enumerate() {
            let _ = write!(all, r#"<circle class="{}" cx="{x}" cy="{y:.1}" r="1.3"/>"#, if (row as usize + index).is_multiple_of(2) { "hn-violet" } else { "hn-lilac" });
        }
        all
    });
    format!(
        r#"<path class="hn-leaf-dark" d="M-1 0 C-5 -5 -6.6 -11 -5.8 -15 C-3 -11 -1.6 -5 -0.2 0 Z M1 0 C5 -5 6.8 -10 6.2 -14 C3.2 -10 1.8 -5 0.2 0 Z"/><path class="hn-leaf" d="M0 0 C-2 -4 -2.4 -8 -1.6 -11 C0 -8 0.4 -4 0 0 Z"/><path class="hn-stem hn-thick" d="M0 0 V-10"/>{bells}"#
    )
}

fn chives() -> String {
    // a tuft of hollow blades, and round lilac heads on three of them
    let head = |x: f64, y: f64| format!(r#"<circle class="hn-lilac" cx="{x}" cy="{y}" r="2.4"/><circle class="hn-violet" cx="{}" cy="{}" r="0.7"/><circle class="hn-violet" cx="{}" cy="{}" r="0.7"/><circle class="hn-violet" cx="{x}" cy="{}" r="0.7"/>"#, x - 1.0, y + 0.5, x + 1.0, y + 0.3, y - 1.1);
    format!(
        r#"<path class="hn-blade" d="M-3 0 C-5 -4 -7 -7 -8.6 -9.6 M-2 0 C-3 -6 -5 -11 -6.2 -15 M-1 0 C-1.4 -6 -2 -12 -2.4 -17 M0 0 C0.2 -7 0.6 -13 1 -18.4 M1 0 C2 -6 3.4 -11 4.8 -15.4 M2 0 C4 -5 6 -8.6 7.8 -11.4"/>{}{}{}"#,
        head(-2.4, -18.6),
        head(1.0, -20.4),
        head(5.0, -16.8)
    )
}

fn thyme() -> String {
    // a low cushion of wiry twigs with tiny leaves, pink where they flower at the tips
    [(-8.6, -4.2), (-5.2, -6.8), (-1.4, -8.0), (2.6, -7.6), (6.0, -6.0), (9.0, -3.8)].iter().fold(String::new(), |mut all, (x, y): &(f64, f64)| {
        let _ = write!(all, r#"<path class="hn-fern" d="M0 0 L{x} {y}"/>"#);
        for part in [0.38, 0.62, 0.86] {
            let _ = write!(all, r#"<ellipse class="hn-leaf-dark" cx="{:.1}" cy="{:.1}" rx="1.3" ry="0.7"/>"#, x * part, y * part - 0.5);
        }
        let _ = write!(all, r#"<circle class="hn-pink" cx="{x}" cy="{:.1}" r="1.25"/><circle class="hn-lilac" cx="{:.1}" cy="{:.1}" r="0.8"/>"#, y - 0.6, x * 0.8 + 1.0, y * 0.84 - 1.2);
        all
    })
}

fn field_clover() -> String {
    // low and sprawling: leaves of three small leaflets, and small round yellow heads
    let leaf = |x: f64, y: f64, turn: f64| {
        format!(
            r#"<g transform="translate({x} {y}) rotate({turn})"><ellipse class="hn-leaf" cy="-1.5" rx="1" ry="1.5"/><ellipse class="hn-leaf" cx="-1.4" cy="-0.3" rx="1" ry="1.4" transform="rotate(-62 -1.4 -0.3)"/><ellipse class="hn-leaf" cx="1.4" cy="-0.3" rx="1" ry="1.4" transform="rotate(62 1.4 -0.3)"/></g>"#
        )
    };
    let head = |x: f64, y: f64| format!(r#"<circle class="hn-yellow" cx="{x}" cy="{y}" r="2"/><circle class="hn-yellow-deep" cx="{x}" cy="{}" r="0.9"/>"#, y + 0.5);
    format!(
        r#"<path class="hn-fern" d="M0 0 C-3 -2 -5.6 -4 -7 -7 M0 0 C-1 -4 -1.6 -7.4 -1.4 -10 M0 0 C2 -3 3.6 -5.6 4.4 -8 M0 0 C4 -1.6 6.4 -2.6 8.6 -4.4 M-4.4 -3.4 l-3 0.4 M2.6 -4.4 l3 -0.4 M-1.2 -5.6 l-2.6 -1"/>{}{}{}{}{}{}{}"#,
        leaf(-7.6, -2.8, -50.0),
        leaf(5.8, -4.8, 60.0),
        leaf(-4.0, -6.8, -40.0),
        leaf(8.8, -4.6, 70.0),
        head(-7.0, -8.6),
        head(-1.4, -11.8),
        head(4.4, -9.8)
    )
}

fn phacelia() -> String {
    // feathery leaves, and stalks that end in curled rows of lavender bells: they uncurl as they open, one by one
    let coil = |x: f64, y: f64, side: f64| {
        [(0.0, 0.0, 1.7), (1.8, -1.5, 1.6), (3.9, -1.9, 1.5), (5.7, -1.0, 1.3), (6.4, 0.8, 1.1), (5.6, 2.3, 0.9), (4.2, 2.3, 0.7)].iter().enumerate().fold(String::new(), |mut all, (index, (dx, dy, radius))| {
            let _ = write!(all, r#"<circle class="{}" cx="{:.1}" cy="{:.1}" r="{radius}"/>"#, if index % 2 == 0 { "hn-violet" } else { "hn-lilac" }, x + side * dx, y + dy);
            all
        })
    };
    format!(
        r#"<path class="hn-thread" d="M0 -3 C-4 -4 -7 -6 -9 -9 M-3 -4.2 l-1 -2.4 M-5.4 -5.6 l-0.6 -2.6 M-7.4 -7.2 l0.2 -2.4 M-3.4 -4 l-2.4 0.6 M-6 -5.8 l-2.4 0.2 M0 -5 C4 -5 7 -6 9.6 -8 M3 -5.2 l0.8 -2.4 M5.6 -5.8 l0.4 -2.6 M3.4 -5 l2 1.4 M6.2 -6 l2.2 1.2"/><path class="hn-stem" d="M0 0 C-1 -8 -3 -15 -5 -20 M0 0 C1 -9 2 -16 3 -23 M1 -8 C4 -11 6 -13 8 -15"/>{}{}{}"#,
        coil(-5.0, -20.0, -1.0),
        coil(3.0, -23.0, 1.0),
        coil(8.0, -15.0, 1.0)
    )
}

fn lemon_balm() -> String {
    // a bush of light green leaves in pairs; tiny white flowers sit where the upper leaves do
    let flowers = |y: f64| format!(r#"<circle class="hn-white" cx="-1.1" cy="{:.1}" r="0.75"/><circle class="hn-white" cx="1.1" cy="{:.1}" r="0.75"/>"#, y - 0.9, y - 0.9);
    format!("{}{}{}", stalk(-3.4, 13.0, -20.0, (3.2, 4.6, "hn-leaf"), flowers, ""), stalk(3.4, 12.0, 21.0, (3.2, 4.4, "hn-leaf"), flowers, ""), stalk(0.0, 16.0, 1.0, (3.4, 5.0, "hn-leaf"), flowers, ""))
}

fn mint() -> String {
    // upright stalks with dark, pointed leaves in pairs, each ending in a spike of pale lilac flowers
    let spike = (0..5u32).fold(String::new(), |mut all, step| {
        let _ = write!(all, r#"<ellipse class="{}" cy="{:.1}" rx="{:.2}" ry="1.2"/>"#, if step % 2 == 0 { "hn-lilac" } else { "hn-pink" }, -0.6 - f64::from(step) * 1.7, 2.0 - f64::from(step) * 0.32);
        all
    });
    let nothing = |_: f64| String::new();
    format!("{}{}{}", stalk(-3.6, 16.0, -11.0, (3.6, 3.8, "hn-leaf-dark"), nothing, &spike), stalk(3.4, 15.0, 12.0, (3.6, 3.6, "hn-leaf-dark"), nothing, &spike), stalk(0.0, 19.0, 0.0, (3.6, 4.0, "hn-leaf-dark"), nothing, &spike))
}

fn dill() -> String {
    // tall and thin, with leaves like threads, and flat yellow umbels: rays from one point, a tiny flower on each
    let umbel = |x: f64, y: f64, wide: f64| {
        (0..7u32).fold(String::new(), |mut all, ray| {
            let out = (f64::from(ray) - 3.0) / 3.0;
            let top = y - 4.2 + out * out * 1.4;
            let _ = write!(all, r#"<path class="hn-ray" d="M{x} {y} L{:.1} {top:.1}"/><circle class="hn-yellow" cx="{:.1}" cy="{top:.1}" r="0.95"/>"#, x + out * wide, x + out * wide);
            all
        })
    };
    format!(
        r#"<path class="hn-thread" d="M-0.2 -5 c3 -1 5 -2.4 6.6 -4.6 M2 -5.8 l1.6 -2.6 M3.8 -7 l0.4 -2.6 M2.4 -6 l2.6 0.2 M-0.4 -8 c-3 -1 -5 -2.6 -6.4 -5 M-2.4 -9 l-1.4 -2.6 M-4.2 -10.4 l-0.2 -2.6 M-2.6 -9.2 l-2.6 0.4 M-0.8 -13 c2.4 -0.6 4 -1.8 5.2 -3.6 M1.4 -13.8 l1 -2.2"/><path class="hn-stem" d="M0 0 C-0.6 -10 -1 -18 -1.6 -25 M-0.6 -11 C-3 -14 -5 -16 -6.4 -19 M-1 -16 C2 -18 4 -20 5.6 -22.4"/>{}{}{}"#,
        umbel(-1.6, -25.0, 5.0),
        umbel(-6.4, -19.0, 3.4),
        umbel(5.6, -22.4, 3.6)
    )
}

fn nettle() -> String {
    // tall, with dark leaves in pairs, and under the upper ones the pale green strings of its flowers
    let strings = |y: f64| format!(r#"<path class="hn-catkin" d="M0 {y:.1} q-2 0.6 -3 3.4 M0 {y:.1} q2 0.6 3 3.4"/>"#);
    format!("{}{}{}", stalk(-4.0, 20.0, -9.0, (4.4, 5.0, "hn-leaf-dark"), strings, ""), stalk(4.0, 18.0, 10.0, (4.4, 4.8, "hn-leaf-dark"), strings, ""), stalk(0.0, 24.0, 0.0, (4.4, 5.4, "hn-leaf-dark"), strings, ""))
}

/// A berry of many small ones, hanging from (0, 0).
fn berry(x: f64, y: f64, class: &str) -> String {
    format!(
        r#"<g transform="translate({x} {y})"><path class="hn-cherry-stalk" d="M0 -2.8 V-1"/><path class="{class}" d="M-1.9 -0.6 C-1.9 -1.7 1.9 -1.7 1.9 -0.6 C1.9 1.4 0.8 2.8 0 2.8 C-0.8 2.8 -1.9 1.4 -1.9 -0.6 Z"/><path class="hn-berry-dots" d="M-0.8 0 h0.01 M0.8 0 h0.01 M0 1.2 h0.01 M0 -0.7 h0.01"/></g>"#
    )
}

fn cane_leaf(x: f64, y: f64, turn: f64, size: f64, class: &str) -> String {
    format!(r#"<path class="{class}" transform="translate({x} {y}) rotate({turn}) scale({size})" d="M0 0 C-2.6 -1.4 -3.2 -4.6 0 -6.8 C3.2 -4.6 2.6 -1.4 0 0 Z"/>"#)
}

/// Raspberry canes, standing on (0, 0) and nodding to the right, with `kept` of their six berries, high on the canes
/// (the zucchini grows before their feet).
fn raspberry(kept: usize) -> String {
    let berries = [(6.6, -24.0), (-4.6, -19.0), (10.6, -19.4), (2.8, -15.0), (-6.4, -13.0), (8.8, -10.2)].iter().take(kept).fold(String::new(), |all, (x, y)| all + &berry(*x, *y, "hn-raspberry"));
    format!(
        r#"<path class="hn-berry-cane" d="M-2 0 C-3 -11 -4 -20 -2 -27 C-1 -30 2 -31 4 -29 M1 0 C2 -10 4 -18 7 -24 C8.4 -26 10.6 -26 11.6 -24 M3 0 C4 -6 6 -10 8.6 -13"/>{}{}{}{}{}{}{}{berries}"#,
        cane_leaf(-3.4, -14.0, -70.0, 1.0, "hn-leaf"),
        cane_leaf(-2.8, -23.0, -50.0, 0.9, "hn-leaf"),
        cane_leaf(3.4, -29.6, 40.0, 0.9, "hn-leaf"),
        cane_leaf(3.2, -11.0, 60.0, 0.9, "hn-leaf"),
        cane_leaf(6.0, -21.0, -30.0, 0.85, "hn-leaf"),
        cane_leaf(11.0, -24.6, 70.0, 0.9, "hn-leaf"),
        cane_leaf(8.0, -12.6, 80.0, 0.8, "hn-leaf")
    )
}

/// A bramble, standing on (0, 0) and arching over to the left, with thorns, and `kept` of its six blackberries,
/// high under the arch (the pumpkin runs before its feet).
fn blackberry(kept: usize) -> String {
    let berries = [(-16.4, -18.6), (-9.0, -24.0), (-1.6, -23.0), (-9.6, -14.0), (-4.4, -18.0), (-6.6, -9.0)].iter().take(kept).fold(String::new(), |all, (x, y)| all + &berry(*x, *y, "hn-blackberry"));
    format!(
        r#"<path class="hn-berry-cane hn-bramble" d="M4 0 C5 -14 2 -24 -6 -28 C-11 -30 -15 -27 -17 -22 M6 0 C8 -10 6 -18 0 -22 C-4 -24 -8 -22 -10 -17 M2 0 C0 -6 -3 -10 -7 -12"/><path class="hn-thorn" d="M4.8 -8 l1.4 -0.8 M3.6 -18 l1.4 -1 M-2 -26.4 l0.2 -1.6 M-12 -28.4 l-0.6 -1.4 M6.9 -11 l1.4 -0.4 M3 -19.6 l0.8 -1.4"/>{}{}{}{}{}{}{}{berries}"#,
        cane_leaf(4.8, -12.0, 70.0, 1.0, "hn-leaf-dark"),
        cane_leaf(1.0, -24.6, 20.0, 1.0, "hn-leaf-dark"),
        cane_leaf(-8.0, -29.4, -10.0, 0.95, "hn-leaf-dark"),
        cane_leaf(-16.0, -25.0, -60.0, 0.9, "hn-leaf-dark"),
        cane_leaf(6.8, -7.0, 80.0, 0.85, "hn-leaf-dark"),
        cane_leaf(-3.0, -22.6, -20.0, 0.85, "hn-leaf-dark"),
        cane_leaf(-5.0, -12.4, -70.0, 0.8, "hn-leaf-dark")
    )
}

/// A round leaf of the nasturtium, like a small shield, and one of its flowers.
fn shield(x: f64, y: f64, size: f64) -> String {
    format!(r#"<g transform="translate({x} {y}) scale({size})"><circle class="hn-shield" r="3.2"/><path class="hn-shield-vein" d="M0 0 L0 -2.6 M0 0 L2.4 -1 M0 0 L1.6 2.2 M0 0 L-1.6 2.2 M0 0 L-2.4 -1"/></g>"#)
}

fn nasturtium_flower(x: f64, y: f64, petal: &str, heart: &str) -> String {
    format!(r#"<g transform="translate({x} {y})">{}<circle class="{heart}" r="0.85"/></g>"#, petals(5, 1.3, 1.65, 1.5, petal))
}

/// The nasturtium, growing from (0, 0): no rod (it stood on one like a stick at first, which Tobi did not like), but
/// rambling as it does. One stem wanders upwards, one runs low to the right through the bed, one makes for the
/// card's edge on the left, and a side shoot leaves the tall one halfway up. Round leaves like small shields all
/// along, and flowers in orange, yellow and red. What leaves the card altogether is `nasturtium_escape`.
fn nasturtium() -> String {
    format!(
        r#"<path class="hn-climber" d="M0 0 C-4 -6 3 -11 -2 -18 C-6 -25 4 -30 0 -38 C-3 -44 3 -48 1 -54 M0 0 C4 -3 7 -1 10 -4 C13 -8 16 -5 19 -9 M0 0 C-3 -3 -7 -2 -9 -6 C-11 -10 -8 -13 -11 -17 M-2 -18 C3 -20 6 -24 10 -24 C13 -24 14 -27 17 -27"/><path class="hn-tendril" d="M1 -54 c2 -3 5 -1 4 2 c-0.6 1.6 -2.6 1 -2.2 -0.6 M17 -27 c2 -1.6 3.6 0.4 2.6 2 M19 -9 c2 1 1.6 3.4 0 3.4"/>{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}"#,
        shield(-3.8, -8.0, 1.0),
        shield(3.2, -13.0, 0.9),
        shield(-4.8, -22.0, 1.0),
        shield(3.8, -31.0, 0.95),
        shield(-3.2, -41.0, 0.9),
        shield(3.2, -49.0, 0.8),
        shield(0.6, -56.0, 0.55),
        shield(6.0, -3.0, 0.9),
        shield(12.6, -7.0, 0.8),
        shield(19.6, -10.4, 0.6),
        shield(-8.0, -4.6, 0.85),
        shield(-11.4, -12.6, 0.8),
        shield(-12.0, -18.4, 0.55),
        shield(6.6, -23.4, 0.8),
        shield(12.6, -25.4, 0.7),
        shield(17.8, -28.4, 0.5),
        nasturtium_flower(-0.6, -15.0, "hn-orange", "hn-yellow"),
        nasturtium_flower(2.4, -25.6, "hn-yellow", "hn-orange-dark"),
        nasturtium_flower(-2.2, -35.6, "hn-red", "hn-yellow"),
        nasturtium_flower(2.2, -44.6, "hn-orange", "hn-yellow"),
        nasturtium_flower(9.4, -1.6, "hn-yellow", "hn-orange-dark"),
        nasturtium_flower(15.6, -5.0, "hn-red", "hn-yellow"),
        nasturtium_flower(-9.6, -8.8, "hn-orange", "hn-yellow"),
        nasturtium_flower(10.0, -26.6, "hn-yellow", "hn-orange-dark")
    )
}

/// What the nasturtium sends out of his card: drawn around the card's bottom left corner at (0, 0), in his frame's
/// units (x grows to the right, into the card; y grows downwards, out of it). One shoot slips over the left edge
/// and climbs the outside of it, and a short one creeps out under the card's bottom edge.
pub fn nasturtium_escape() -> String {
    format!(
        r#"<g class="hn-nasturtium-out"><path class="hn-climber" d="M10 -6 C4 -10 -2 -6 -5 -12 C-9 -20 -2 -26 -6 -34 C-10 -42 -3 -50 -7 -60 C-9 -66 -5 -72 -8 -80 M10 -6 C6 -1 0 3 -6 2 C-10 1.4 -12 4 -10 7"/><path class="hn-tendril" d="M-8 -80 c-2 -3 1 -5 3 -3 c1.2 1.2 0 3 -1.4 2.2 M-10 7 c-2 1 -2 3.6 0 3.6"/>{}{}{}{}{}{}{}{}{}{}{}{}{}{}</g>"#,
        shield(2.6, -9.0, 0.8),
        shield(-6.4, -14.0, 1.0),
        shield(-2.6, -27.0, 0.95),
        shield(-8.2, -38.0, 0.9),
        shield(-3.0, -50.0, 0.9),
        shield(-8.4, -62.0, 0.8),
        shield(-5.6, -73.0, 0.7),
        shield(-8.4, -82.0, 0.5),
        shield(-6.0, 2.6, 0.8),
        nasturtium_flower(-9.4, -22.0, "hn-orange", "hn-yellow"),
        nasturtium_flower(-1.8, -43.0, "hn-yellow", "hn-orange-dark"),
        nasturtium_flower(-9.2, -55.6, "hn-red", "hn-yellow"),
        nasturtium_flower(-4.0, -67.6, "hn-orange", "hn-yellow"),
        nasturtium_flower(-11.0, 5.6, "hn-yellow", "hn-orange-dark")
    )
}

/// The Jerusalem artichoke, standing on (0, 0): tall stalks with dark leaves in pairs, and a small sunflower on each.
fn jerusalem_artichoke() -> String {
    let flower = format!(r#"{}<circle class="hn-yellow-deep" r="1.5"/>"#, petals(11, 0.75, 2.2, 2.5, "hn-yellow"));
    let nothing = |_: f64| String::new();
    format!("{}{}{}", stalk(-4.0, 33.0, -7.0, (5.0, 5.2, "hn-leaf-dark"), nothing, &flower), stalk(4.4, 30.0, 8.0, (5.0, 5.0, "hn-leaf-dark"), nothing, &flower), stalk(0.0, 39.0, 0.0, (5.2, 5.6, "hn-leaf-dark"), nothing, &flower))
}

/// One of its tubers, lying on (0, 0).
fn tuber() -> String {
    r#"<path class="hn-tuber" d="M-3.6 -1.4 C-4.4 -3.4 -2 -4.6 -0.4 -3.6 C0.6 -5 3 -4.6 3.2 -3 C4.8 -2.6 4.6 -0.4 3 -0.2 C2 0.6 -0.4 0.4 -1.2 -0.2 C-2.4 0.6 -3.6 0 -3.6 -1.4 Z"/><path class="hn-tuber-eye" d="M-1.6 -2.2 h0.01 M1.4 -2.8 h0.01 M2.6 -1.4 h0.01"/>"#.to_string()
}

/// Where the hedgehog's hole is, at the foot of the walnut tree's trunk; and the squirrel's, further up it.
pub const HEDGEHOG_HOLE: f64 = 262.0;
pub const SQUIRREL_HOLE: (f64, f64) = (270.0, 131.0);
/// Where the squirrel climbs: the trunk's left side.
pub const TRUNK_SIDE: f64 = 265.0;

/// The walnut tree's trunk, which only a side panel pulled all the way out shows (it stands at 257 to 286 of his
/// frame's units, broad and old, on roots; the card ends at 277 then in the simple window, a little further out in
/// the one of glass): the trunk with its bark, the squirrel's hole half way up (under
/// the crown, which hides the trunk further up), and the hedgehog's at its foot. Before it, in winter, the pile of leaves and branches the hedgehog sleeps in, half of
/// it in view; in summer the nettles that hide the hedgehog's door. (Tobi, 2026-12-25.)
fn walnut_home(tree: &WalnutTree) -> (String, String) {
    let trunk = concat!(
        r#"<path class="hn-walnut-trunk" d="M241 167.4 C250 165.6 255 158 257 147 C259 135 258 124 257 114 C256 107 254 102 250 98 L262 92 L271 88 L281 90 L293 97 C289 103 286 109 286 118 C286 134 287 148 290 157 C292 163 297 166.4 305 167.4 Z"/>"#,
        r#"<path class="hn-walnut-bark" d="M250 166 C254 162 257 156 259 149 M296 166 C292 162 289 156 288 148 M265 160 C266 152 266 144 265 139 M273 164 C273 155 274 148 274 143 M280 160 C280 152 280 146 279 141 M262 126 C262 119 262 112 263 105 M277 124 C278 116 278 108 278 101 M270 116 C270 110 271 104 271 97"/>"#,
        r#"<path class="hn-walnut-ridge" d="M260.4 150 C261.6 139 261.4 127 260.6 116 M282.6 150 C282.4 139 282.4 129 282.6 119 M268 154 C268.6 148 268.6 144 268.2 141"/>"#,
        r#"<ellipse class="hn-walnut-hole-rim" cx="279" cy="147.4" rx="1.9" ry="2.5"/>"#,
    );
    let squirrel = telling("squirrelHole", 4.0, &format!(r#"<g transform="translate({} {})"><ellipse class="hn-walnut-hole-rim" rx="5" ry="6"/><ellipse class="hn-walnut-hole" rx="3.7" ry="4.7"/></g>"#, SQUIRREL_HOLE.0, SQUIRREL_HOLE.1));
    let hedgehog = telling("hedgehogHole", 0.0, &format!(r#"<path class="hn-walnut-hole-rim" d="M{} 166.6 C{} 153 {} 153 {} 166.6 Z"/><path class="hn-walnut-hole" d="M{} 166.6 C{} 155.4 {} 155.4 {} 166.6 Z"/>"#, HEDGEHOG_HOLE - 6.0, HEDGEHOG_HOLE - 6.0, HEDGEHOG_HOLE + 6.0, HEDGEHOG_HOLE + 6.0, HEDGEHOG_HOLE - 4.8, HEDGEHOG_HOLE - 4.8, HEDGEHOG_HOLE + 4.8, HEDGEHOG_HOLE + 4.8));
    // The pile: branches laid across, and leaves heaped over them in rows, neat as he is.
    let pile = if tree.pile {
        let leaves = [(-11.0, -2.0, 0), (-5.0, -2.6, 1), (1.0, -2.2, 2), (7.0, -2.6, 0), (12.5, -2.0, 1), (-8.0, -6.6, 2), (-2.0, -7.2, 0), (4.0, -7.0, 1), (9.5, -6.2, 2), (-4.6, -11.0, 1), (1.4, -11.6, 2), (6.6, -10.6, 0), (1.0, -15.0, 0)]
            .iter()
            .fold(String::new(), |mut all, (x, y, tone)| {
                let _ = write!(all, r#"<ellipse class="hn-pile-leaf hn-pile-leaf-{tone}" cx="{x}" cy="{y}" rx="4.6" ry="2.9"/>"#);
                all
            });
        telling("leafPile", 0.0, &at(HEDGEHOG_HOLE + 9.0, GROUND + 4.0, &format!(r#"<g class="hn-leafpile"><path class="hn-pile-branch" d="M-21 -0.6 L20 -1.6 M-19 -4.6 L21 -3.8 M-15 -8.6 L16 -8 M-11 -12.4 L12 -11.8"/>{leaves}<path class="hn-pile-branch hn-pile-twig" d="M-9 -13.6 L8 -17.4 M-5 -18 L10 -13.2 M-13 -9.4 L-7 -12.6 M15 -8.6 L10 -12"/></g>"#)))
    } else {
        String::new()
    };
    let nettles = if tree.nettles {
        telling("nettle", 0.0, &format!("{}{}", at(HEDGEHOG_HOLE - 7.0, GROUND + 3.0, &format!(r#"<g class="hn-plant" transform="scale(0.8)">{}</g>"#, nettle())), at(HEDGEHOG_HOLE + 5.0, GROUND + 3.0, &format!(r#"<g class="hn-plant" transform="scale(0.66)">{}</g>"#, nettle()))))
    } else {
        String::new()
    };
    // (the trunk with its holes, which stands behind the tree's boughs and leaves; and what stands before all of it)
    (format!(r#"<g class="hn-walnut-home">{trunk}{squirrel}{hedgehog}</g>"#), format!("{pile}{nettles}"))
}

/// The walnut tree's wood above the trunk: seven limbs leave the trunk's head and fork four times, into boughs,
/// branches, twigs and fine twigs. A crown as wide to the left as the one of leaves, taller, and running out far
/// beyond his card's edge at the right. `levels`: how much of it is drawn (all five in winter and under the young
/// leaves; under a full crown only limbs and boughs, of which one sees what reaches out under the leaves).
/// (Tobi, 2026-12-25: a tree with four boughs "looks very sad in winter"; then: bigger, "and despite its age and
/// its hole a little more majestic", the width to the left as it is, extended to the right beyond the tile.)
/// The walnut tree's crown, as circles (x, y, radius): the leaves fill them, and the bare wood grows to their
/// outline, so that the tree has one shape through the year. To the left it reaches as far into his card as it
/// always did; up and to the right it is the giant it is, out beyond his card.
const WALNUT_CROWN: [(f64, f64, f64); 10] = [(270.0, 42.0, 29.0), (246.0, 74.0, 19.0), (292.0, 74.0, 27.0), (262.0, 96.0, 20.0), (240.0, 98.0, 13.0), (290.0, 102.0, 20.0), (249.0, 47.0, 16.0), (297.0, 34.0, 24.0), (318.0, 60.0, 25.0), (314.0, 96.0, 21.0)];

fn walnut_wood(levels: usize) -> String {
    // (where a limb leaves the trunk's head, and its direction in degrees from straight up; it is half as long as
    // the crown has room that way, and what grows from it fills the rest)
    const LIMBS: [(f64, f64, f64); 7] = [(252.0, 100.0, -76.0), (257.0, 95.0, -50.0), (264.0, 91.0, -24.0), (271.0, 89.0, 2.0), (279.0, 91.0, 26.0), (287.0, 95.0, 50.0), (291.0, 100.0, 74.0)];
    // (how thick the wood of each kind is, nature.css)
    const THICK: [f64; 5] = [4.8, 3.0, 1.9, 1.3, 0.8];
    // Whether the crown's outline has room for wood so thick at a place.
    fn within(at: (f64, f64), thick: f64) -> bool {
        WALNUT_CROWN.iter().any(|(x, y, radius)| (at.0 - x).hypot(at.1 - y) <= radius - thick / 2.0 - 0.4)
    }
    const CLASSES: [&str; 5] = ["hn-walnut-limb", "hn-walnut-bough", "hn-walnut-branch", "hn-twig", "hn-walnut-fine"];
    const LAST: usize = CLASSES.len() - 1;
    fn grow(paths: &mut [String; 5], from: (f64, f64), angle: f64, length: f64, level: usize, which: usize) {
        // It grows where the crown's outline leaves it room: the way it set out if it can, else turned a little, or
        // shorter; and a piece that would be a stub is not grown at all.
        let end = |angle: f64, length: f64| (from.0 + length * angle.to_radians().sin(), from.1 - length * angle.to_radians().cos());
        let ways = [1.0, 0.8, 0.62].into_iter().flat_map(|share| [0.0, 14.0, -14.0, 28.0, -28.0, 42.0, -42.0].into_iter().map(move |turn| (angle + turn, length * share)));
        let Some((angle, length)) = ways.into_iter().find(|(angle, length)| within(end(*angle, *length), THICK[level])) else { return };
        let (sin, cos) = angle.to_radians().sin_cos();
        let to = (from.0 + length * sin, from.1 - length * cos);
        // (each piece bends a little, to one side and the next to the other)
        let bend = length * 0.13 * if (which + level).is_multiple_of(2) { 1.0 } else { -1.0 };
        let middle = ((from.0 + to.0) / 2.0 + cos * bend, (from.1 + to.1) / 2.0 + sin * bend);
        let _ = write!(paths[level], "M{:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1} ", from.0, from.1, middle.0, middle.1, to.0, to.1);
        if level == LAST {
            return;
        }
        // Two grow on from its end, and one leaves it half way.
        let wide = [27.0, 34.0, 22.0][(which * 2 + level) % 3];
        let narrow = [19.0, 14.0, 24.0][(which + level * 2) % 3];
        let outward = if angle < 0.0 { -1.0 } else { 1.0 };
        for (index, (turn, share)) in [(-outward * narrow, 0.64), (outward * wide, 0.58)].into_iter().enumerate() {
            grow(paths, to, (angle + turn).clamp(-100.0, 104.0), length * share, level + 1, which * 2 + index + 1);
        }
        let half = ((from.0 + middle.0 * 2.0 + to.0) / 4.0, (from.1 + middle.1 * 2.0 + to.1) / 4.0);
        let side = if which.is_multiple_of(2) { -1.0 } else { 1.0 };
        grow(paths, half, (angle + side * 42.0).clamp(-100.0, 104.0), length * 0.5, (level + 2).min(LAST), which * 3 + 1);
    }
    let mut all = String::new();
    for (which, (x, y, angle)) in LIMBS.into_iter().enumerate() {
        // (limb by limb, so that no piece of the drawing gets too long to be made of glass)
        let mut paths = [String::new(), String::new(), String::new(), String::new(), String::new()];
        let (sin, cos) = angle.to_radians().sin_cos();
        let room = (1..160).map(f64::from).take_while(|far| within((x + far * sin, y - far * cos), THICK[0])).last().unwrap_or(0.0);
        // (the two lowest, which have the least room, are boughs)
        grow(&mut paths, (x, y), angle, room * 0.46, usize::from(which == 0 || which == LIMBS.len() - 1), which);
        for (path, class) in paths.iter().zip(CLASSES).take(levels) {
            let _ = write!(all, r#"<path class="hn-wood {class}" d="{}"/>"#, path.trim_end());
        }
    }
    all
}

/// His walnut tree, in his frame's units: a giant at the right edge of his card. Of its crown, what reaches in:
/// a limb with boughs, and on them, as the season has it, nothing, young leaves with long catkins, a green crown
/// with so many nuts in their husks, or a golden one. Its trunk and who lives in it: `walnut_home`.
pub fn walnut_tree(tree: &WalnutTree) -> String {
    let (trunk, before) = walnut_home(tree);
    if tree.leafing == Leafing::Bare {
        return format!(r#"{trunk}<g class="hn-walnut-tree">{}</g>{before}"#, walnut_wood(5));
    }
    let wood = walnut_wood(if tree.leafing == Leafing::Catkins { 5 } else { 2 });
    let crown = WALNUT_CROWN.iter().fold(String::new(), |mut all, (x, y, radius)| {
        let _ = write!(all, r#"<circle class="hn-walnut-crown" cx="{x}" cy="{y}" r="{radius}"/>"#);
        all
    });
    let light = [(263.0, 35.0, 11.0), (243.0, 70.0, 8.0), (285.0, 66.0, 10.0), (258.0, 92.0, 8.0), (247.0, 44.0, 6.0), (291.0, 27.0, 9.0)].iter().fold(String::new(), |mut all, (x, y, radius)| {
        let _ = write!(all, r#"<circle class="hn-walnut-light" cx="{x}" cy="{y}" r="{radius}"/>"#);
        all
    });
    let catkins = if tree.leafing == Leafing::Catkins {
        [(232.0, 92.0), (238.0, 108.0), (247.0, 112.0), (258.0, 115.0), (270.0, 116.0), (252.0, 92.0), (236.0, 78.0), (266.0, 100.0)].iter().fold(String::new(), |mut all, (x, y)| {
            let _ = write!(all, r#"<path class="hn-walnut-catkin" d="M{x} {y} q-1 4 0 8 q1 3 0 6"/>"#);
            all
        })
    } else {
        String::new()
    };
    let nuts = [(238.0, 97.0), (250.0, 107.0), (262.0, 111.0), (246.0, 85.0), (274.0, 112.0), (234.0, 83.0), (256.0, 70.0), (270.0, 90.0)].iter().take(tree.nuts).fold(String::new(), |mut all, (x, y)| {
        let _ = write!(all, r#"<circle class="hn-walnut-husk{}" cx="{x}" cy="{y}" r="2.8"/>{}"#, if tree.ripe { " hn-ripe" } else { "" }, if tree.ripe { format!(r#"<path class="hn-walnut-split" d="M{} {y} h3.6"/>"#, x - 1.8) } else { String::new() });
        all
    });
    let class = match tree.leafing {
        Leafing::Catkins => " hn-walnut-young",
        Leafing::Autumn => " hn-walnut-autumn",
        _ => "",
    };
    format!(r#"{trunk}<g class="hn-walnut-tree{class}">{wood}{crown}{light}{catkins}{nuts}</g>{before}"#)
}

/// One of the big, lobed leaves of the zucchini and the pumpkin, growing from (x, y).
fn squash_leaf(x: f64, y: f64, turn: f64, size: f64) -> String {
    format!(
        r#"<g transform="translate({x} {y}) rotate({turn}) scale({size})"><path class="hn-leaf-dark" d="M0 0 C-3 -1 -6 -3 -6.4 -6 C-5 -6.4 -4 -6 -3.4 -5 C-3.6 -7.4 -2 -9.4 0 -10 C2 -9.4 3.6 -7.4 3.4 -5 C4 -6 5 -6.4 6.4 -6 C6 -3 3 -1 0 0 Z"/><path class="hn-leaf-vein" d="M0 0 V-8 M0 -3 L-4 -5.4 M0 -3 L4 -5.4"/></g>"#
    )
}

/// A zucchini, lying on (0, 0).
fn marrow() -> String {
    r#"<path class="hn-squash-stalk" d="M-6.4 -1.7 l-1.8 -0.6"/><path class="hn-zucchini" d="M-6.4 -1.7 C-6.4 -3.4 3.6 -3.8 6 -3.2 C7.2 -2.9 7.2 -0.9 6 -0.5 C3.6 0.1 -6.4 0 -6.4 -1.7 Z"/><path class="hn-zucchini-line" d="M-4.6 -2.5 H4.6 M-4.4 -1.2 H4.8"/>"#.to_string()
}

/// A pumpkin, standing on (0, 0).
fn squash(size: f64) -> String {
    format!(
        r#"<g transform="scale({size})"><path class="hn-squash-stalk" d="M0 -10.6 C0.4 -12.4 1.6 -13.4 3 -13.6"/><ellipse class="hn-squash" cy="-5.4" rx="7.2" ry="5.4"/><path class="hn-squash-rib" d="M0 -10.6 V-0.2 M-3.2 -10 C-5 -7 -5 -3.6 -3.2 -0.8 M3.2 -10 C5 -7 5 -3.6 3.2 -0.8"/><path class="hn-shine" d="M-5 -7.6 q0.6 -1.6 2 -2.2"/></g>"#
    )
}

/// A zucchini plant, standing on (0, 0): big leaves on thick stalks, yellow flowers, and `kept` of its three zucchini
/// lying under them.
fn zucchini(kept: usize) -> String {
    let star = |x: f64, y: f64| format!(r#"<g transform="translate({x} {y})">{}<circle class="hn-yellow-deep" r="0.9"/></g>"#, petals(5, 1.2, 2.1, 1.9, "hn-yellow"));
    let fruit = [(-5.0, 0.4), (4.6, 0.4), (0.0, -2.6)].iter().take(kept).fold(String::new(), |all, (x, y)| all + &at(*x, *y, &marrow()));
    // (a low plant: what stands behind it shows over its leaves)
    format!(
        r#"<path class="hn-stem hn-thick" d="M0 0 C-3 -2.6 -6 -3.6 -9 -4.4 M0 0 C-0.6 -3 -0.6 -5 0 -7 M0 0 C3 -2.6 6 -3.4 9.4 -3.8"/>{}{}{}{}{}{fruit}"#,
        squash_leaf(-9.0, -4.4, -58.0, 0.85),
        squash_leaf(0.0, -7.0, 2.0, 0.9),
        squash_leaf(9.4, -3.8, 60.0, 0.85),
        star(4.6, -5.6),
        star(-5.0, -5.0)
    )
}

/// A pumpkin vine, running over the ground to the left of where it stands on (0, 0), with `kept` of its two
/// pumpkins: the small one goes first.
fn pumpkin(kept: usize) -> String {
    let fruit = match kept {
        0 => String::new(),
        1 => at(2.0, 0.0, &squash(0.95)),
        _ => at(-10.6, 0.0, &squash(0.6)) + &at(2.0, 0.0, &squash(0.95)),
    };
    format!(
        r#"<path class="hn-climber hn-runner" d="M9 0 C5 -3 -2 -3 -6 -1.4 C-10 0 -13 -2 -15.4 -4"/><path class="hn-tendril" d="M-15.4 -4 c-1.6 -2 0.6 -3.6 -0.8 -5.4"/>{}{}{}{}<g transform="translate(-13 -6)">{}<circle class="hn-yellow-deep" r="0.9"/></g>{fruit}"#,
        squash_leaf(8.0, -1.6, 28.0, 1.0),
        squash_leaf(-1.0, -3.0, -8.0, 1.05),
        squash_leaf(-8.6, -1.6, -34.0, 0.9),
        squash_leaf(12.6, -0.6, 62.0, 0.75),
        petals(5, 1.2, 2.1, 1.9, "hn-yellow")
    )
}

/// Where a plant of the sides stands (in his frame's units, beyond its 0 to 200), and in which row: 0 at the back
/// (the tall ones), 1 in front of them, 2 before those (what runs low over the ground). Left of him, out from his
/// plum tree to the nasturtium on its rod; right of him, out to the bramble. The card of the widest side panel
/// reaches from -77 to 277.
pub fn side_place(plant: Plant) -> (f64, u8) {
    match plant {
        Plant::Daisy => (-27.0, 1),
        Plant::Hyacinth => (-34.0, 1),
        Plant::LemonBalm => (-36.0, 1),
        Plant::Mint => (-45.0, 0),
        Plant::Phacelia => (-54.0, 0),
        Plant::Zucchini => (-59.0, 2),
        Plant::Raspberry => (-63.0, 0),
        Plant::Nasturtium => (-78.0, 0),
        Plant::Thyme => (231.0, 1),
        Plant::Dill => (238.0, 0),
        Plant::Chives => (243.0, 1),
        Plant::Nettle => (248.0, 0),
        Plant::FieldClover => (253.0, 1),
        Plant::Pumpkin => (263.0, 2),
        Plant::JerusalemArtichoke => (257.0, 0),
        Plant::Blackberry => (268.0, 0),
        _ => (0.0, 1),
    }
}

/// A plant in its time, standing on (0, 0); `through`: how far through its time it is (what it bears goes by that).
pub fn plant(plant: Plant, through: f64) -> String {
    let picked = if through >= HARVEST { ((through - HARVEST) / (1.0 - HARVEST)).clamp(0.0, 1.0) } else { 0.0 };
    let inner = match plant {
        Plant::Snowdrop => snowdrop(),
        Plant::Crocus => crocus(),
        Plant::Narcissus => narcissus(),
        Plant::Tulip => tulip(),
        Plant::BearGarlic => bear_garlic(),
        Plant::Comfrey => comfrey(),
        Plant::Rose => rose(),
        Plant::Foxglove => foxglove(),
        Plant::Hydrangea => hydrangea(),
        Plant::Sunflower => sunflower(),
        // (pulled one by one: three, then two and one lying there, then one, then the last)
        Plant::Carrot => carrot(3 - (picked * 3.0).ceil().min(3.0) as usize, picked > 0.0 && picked < 0.95),
        Plant::BlueBasil => blue_basil(),
        Plant::Dandelion => dandelion(almanac::dandelion_heads(through)),
        Plant::TomatoGreen | Plant::Tomato => tomato_on(plant, through),
        Plant::Plum => plum_tree(6 - (picked * 6.0).floor() as usize, Foliage::Green),
        Plant::ForgetMeNot => forget_me_not(),
        Plant::Pinecone => pinecone(),
        Plant::Daisy => daisy(),
        Plant::Hyacinth => hyacinth(),
        Plant::Chives => chives(),
        Plant::Thyme => thyme(),
        Plant::FieldClover => field_clover(),
        Plant::Phacelia => phacelia(),
        Plant::LemonBalm => lemon_balm(),
        Plant::Mint => mint(),
        Plant::Dill => dill(),
        Plant::Nettle => nettle(),
        Plant::Raspberry => raspberry(6 - (picked * 6.0).floor() as usize),
        Plant::Blackberry => blackberry(6 - (picked * 6.0).floor() as usize),
        Plant::Nasturtium => nasturtium(),
        Plant::Zucchini => zucchini(3 - (picked * 3.0).floor() as usize),
        Plant::Pumpkin => pumpkin(2 - (picked * 2.0).floor() as usize),
        Plant::JerusalemArtichoke => jerusalem_artichoke(),
        Plant::CherryBlossom | Plant::Cherries | Plant::Apples | Plant::Grapes => String::new(), // (these hang on the branch and the vine)
    };
    format!(r#"<g transform="scale({GROWN})"><g class="hn-plant hn-{}">{inner}</g></g>"#, plant.name())
}

/// A plant as it stands on a day of its year: a sprout, then growing without its flowers, then in its time, then (if
/// its flowers are for the vase) cut, then fading and shrinking away. (nature.css takes the flowers and the fruit off
/// a plant that is growing, cut or fading; a sunflower past its time stands as a seed head.)
pub fn standing(one: &Standing) -> String {
    let wrapped = |class: &str, size: f64, inner: &str| format!(r#"<g class="{class}" transform="scale({size:.2})">{inner}</g>"#);
    match one.stage {
        Stage::Growing(grown) if grown < 0.2 && !one.plant.stands_on_wood() => format!(r#"<g transform="scale({GROWN})"><g class="hn-plant hn-sprout">{}</g></g>"#, sprout()),
        // (a tree does not grow from nothing each year, nor do the canes: they stand, and what they bear is small and
        // green)
        Stage::Growing(_) if one.plant.stands_on_wood() => wrapped("hn-unripe", 1.0, &plant(one.plant, 0.0)),
        Stage::Growing(grown) => wrapped("hn-growing", 0.4 + 0.6 * grown, &plant(one.plant, 0.0)),
        Stage::Prime(through) if through >= HARVEST && one.plant.gives() == Yield::Flowers => wrapped("hn-cut", 1.0, &plant(one.plant, through)),
        Stage::Prime(through) if through >= HARVEST && one.plant == Plant::Sunflower => wrapped("hn-seedhead", 1.0, &plant(one.plant, through)),
        Stage::Prime(through) => plant(one.plant, through),
        Stage::Fading(faded) => wrapped("hn-cut hn-fading", 1.0 - 0.3 * faded, &plant(one.plant, 1.0)),
    }
}

/// How much room a plant takes as it stands (a young or a fading one takes less).
pub fn room_of(one: &Standing) -> (f64, f64) {
    let (wide, tall) = room(one.plant);
    let size = match one.stage {
        Stage::Growing(grown) if grown < 0.2 && !one.plant.stands_on_wood() => return (10.0, 12.0),
        Stage::Growing(_) if one.plant.stands_on_wood() => 1.0,
        Stage::Growing(grown) => 0.4 + 0.6 * grown,
        Stage::Prime(_) => 1.0,
        Stage::Fading(faded) => 1.0 - 0.3 * faded,
    };
    (wide * size, tall * size)
}

/// The colour of a plant's flowers (for the vase).
fn flower_colour(plant: Plant) -> &'static str {
    match plant {
        Plant::Snowdrop | Plant::BearGarlic => "hn-white",
        Plant::Crocus | Plant::Comfrey => "hn-violet",
        Plant::Narcissus => "hn-cream",
        Plant::Tulip => "hn-red",
        Plant::Rose => "hn-rose",
        Plant::Foxglove => "hn-magenta",
        Plant::Hydrangea => "hn-hydrangea-blue",
        Plant::BlueBasil => "hn-basil-flower",
        Plant::ForgetMeNot => "hn-forget",
        _ => "hn-yellow",
    }
}

/// The vase with the flowers he cut: three stems, of the kinds that were cut last. Standing on (0, 0).
pub fn vase(flowers: &[Plant]) -> String {
    let stems = [(-3.4, -17.0, -14.0), (0.0, -20.0, 0.0), (3.6, -16.4, 16.0)].iter().enumerate().fold(String::new(), |mut all, (index, (x, y, lean))| {
        let colour = flower_colour(flowers.get(index % flowers.len().max(1)).copied().unwrap_or(Plant::Tulip));
        let _ = write!(all, r#"<path class="hn-stem" d="M{} -7 L{x} {y}"/><g transform="translate({x} {y}) rotate({lean})">{}<circle class="hn-yellow-deep" r="1"/></g>"#, x * 0.3, petals(6, 1.2, 1.9, 1.8, colour));
        all
    });
    format!(r#"<g class="hn-vase">{stems}<path class="hn-vase-glass" d="M-3 -9.4 H3 C2.6 -7.4 4.6 -5.4 4.6 -3 C4.6 -0.8 3 0 0 0 C-3 0 -4.6 -0.8 -4.6 -3 C-4.6 -5.4 -2.6 -7.4 -3 -9.4 Z"/><path class="hn-vase-water" d="M-4.2 -3.6 Q0 -2.4 4.2 -3.6 C4.4 -1 3 0 0 0 C-3 0 -4.4 -1 -4.2 -3.6 Z"/><path class="hn-shine" d="M-2.8 -5 q-0.6 1.4 -0.2 2.8"/></g>"#)
}

/// The crate with what he is picking these days. Standing on (0, 0).
pub fn harvest_crate(picked: &[Plant]) -> String {
    let places = [(-4.4, -5.6), (0.2, -6.2), (4.4, -5.4), (-2.0, -8.6), (2.4, -8.8)];
    let pile = places.iter().enumerate().fold(String::new(), |mut all, (index, (x, y))| {
        let what = picked.get(index % picked.len().max(1)).copied().unwrap_or(Plant::Apples);
        let _ = match what {
            Plant::Carrot => write!(all, r#"<g transform="translate({x} {y}) rotate({})"><path class="hn-carrot-root" d="M-3.4 0 L2.4 -1.5 C3.2 -0.6 3.2 0.6 2.4 1.5 Z"/><path class="hn-fern" d="M2.6 0 l2.2 -1 M2.6 0 l2.4 0.6"/></g>"#, index as i32 * 40 - 70),
            Plant::Tomato => write!(all, r#"<circle class="hn-tomato" cx="{x}" cy="{y}" r="2.3"/>"#),
            Plant::Plum => write!(all, r#"<ellipse class="hn-plum" cx="{x}" cy="{y}" rx="2.4" ry="1.8"/>"#),
            Plant::Cherries => write!(all, r#"<circle class="hn-cherry" cx="{x}" cy="{y}" r="1.8"/>"#),
            Plant::Grapes => write!(all, r#"<circle class="hn-grape" cx="{x}" cy="{y}" r="1.5"/><circle class="hn-grape" cx="{}" cy="{}" r="1.5"/>"#, x + 1.6, y + 1.2),
            Plant::Raspberry => write!(all, r#"<circle class="hn-raspberry" cx="{x}" cy="{y}" r="1.6"/><circle class="hn-raspberry" cx="{}" cy="{}" r="1.6"/>"#, x + 1.8, y + 1.0),
            Plant::Blackberry => write!(all, r#"<circle class="hn-blackberry" cx="{x}" cy="{y}" r="1.6"/><circle class="hn-blackberry" cx="{}" cy="{}" r="1.6"/>"#, x + 1.8, y + 1.0),
            Plant::Zucchini => write!(all, r#"<ellipse class="hn-zucchini" cx="{x}" cy="{y}" rx="3.4" ry="1.5"/>"#),
            Plant::Pumpkin => write!(all, r#"<ellipse class="hn-squash" cx="{x}" cy="{y}" rx="2.9" ry="2.4"/>"#),
            Plant::JerusalemArtichoke => write!(all, r#"<ellipse class="hn-tuber" cx="{x}" cy="{y}" rx="2.6" ry="1.9"/>"#),
            _ => write!(all, r#"<circle class="hn-apple-ripe" cx="{x}" cy="{y}" r="2.3"/>"#),
        };
        all
    });
    format!(r#"<g class="hn-crate">{pile}<path class="hn-crate-wood" d="M-7.4 -5.4 H7.4 L6.4 0 H-6.4 Z"/><path class="hn-crate-line" d="M-7 -3.6 H7 M-6.6 -1.8 H6.6 M-3 -5.4 L-2.6 0 M3 -5.4 L2.6 0"/></g>"#)
}

/// The watering can he tends the garden with (in the front layer, at his left hoof; shown while he waters).
pub fn watering_can() -> &'static str {
    r#"<g class="hn-held hn-held-can" data-tell="can"><g class="hn-held-move"><path class="hn-can-handle" d="M4 -6 C12 -8 12 4 5 3"/><path class="hn-can-body" d="M-6 -6 H5 L4 5 H-5 Z"/><path class="hn-can-spout" d="M-6 -2 L-14 -8 L-13 -9.6 L-5.6 -5 Z"/><path class="hn-can-rose" d="M-15.6 -10.6 l3.4 2.4"/><path class="hn-can-water hn-can-water-a" d="M-16 -7 q-1.6 3 -1.6 6"/><path class="hn-can-water hn-can-water-b" d="M-14.6 -6 q-0.6 3 -0.4 6.4"/><path class="hn-can-water hn-can-water-c" d="M-17.4 -8.4 q-2.6 3 -3.4 6"/></g></g>"#
}

/// How wide a plant stands (so that two do not grow into each other), and how tall.
pub fn room(plant: Plant) -> (f64, f64) {
    let (wide, tall) = drawn(plant);
    (wide * GROWN, tall * GROWN)
}

/// How much larger than drawn the plants stand (they were drawn small; at his size in the side panel, a third more
/// reads better).
const GROWN: f64 = 1.3;

fn drawn(plant: Plant) -> (f64, f64) {
    match plant {
        Plant::Snowdrop => (18.0, 16.0),
        Plant::Crocus => (20.0, 14.0),
        Plant::Narcissus => (18.0, 24.0),
        Plant::Tulip => (20.0, 26.0),
        Plant::BearGarlic => (26.0, 23.0),
        Plant::Comfrey => (26.0, 30.0),
        Plant::Rose => (28.0, 34.0),
        Plant::Foxglove => (24.0, 42.0),
        Plant::Hydrangea => (30.0, 28.0),
        Plant::Sunflower => (26.0, 50.0),
        Plant::Carrot => (24.0, 20.0),
        Plant::BlueBasil => (26.0, 34.0),
        Plant::Dandelion => (24.0, 24.0),
        Plant::TomatoGreen | Plant::Tomato => (22.0, 60.0),
        Plant::Plum => (26.0, 36.0),
        Plant::ForgetMeNot => (26.0, 16.0),
        Plant::Pinecone => (8.0, 9.0),
        Plant::Daisy => (16.0, 12.0),
        Plant::Hyacinth => (14.0, 23.0),
        Plant::Chives => (18.0, 23.0),
        Plant::Thyme => (20.0, 10.0),
        Plant::FieldClover => (20.0, 14.0),
        Plant::Phacelia => (22.0, 26.0),
        Plant::LemonBalm => (16.0, 17.0),
        Plant::Mint => (14.0, 27.0),
        Plant::Dill => (16.0, 30.0),
        Plant::Nettle => (16.0, 25.0),
        Plant::Raspberry => (22.0, 32.0),
        Plant::Blackberry => (28.0, 31.0),
        Plant::Nasturtium => (34.0, 58.0),
        Plant::Zucchini => (26.0, 16.0),
        Plant::Pumpkin => (30.0, 15.0),
        Plant::JerusalemArtichoke => (20.0, 43.0),
        Plant::CherryBlossom | Plant::Cherries | Plant::Apples | Plant::Grapes => (0.0, 0.0),
    }
}

/// The branch as it hangs on a day: its blossom in bud, small green fruit that grows, ripe fruit, and fewer of it as
/// he picks (or, of the blossom, as the petals come down in its last days).
pub fn branch_on(one: &Standing) -> String {
    match one.stage {
        Stage::Growing(_) if one.plant == Plant::CherryBlossom => format!(r#"<g class="hn-in-bud">{}</g>"#, branch(one.plant, false, 2)),
        Stage::Growing(_) => format!(r#"<g class="hn-unripe">{}</g>"#, branch(one.plant, false, 8)),
        _ => branch(one.plant, false, 8 - (one.harvested() * 6.0).floor() as usize),
    }
}

/// The vine as it hangs on a day.
pub fn vine_on(one: &Standing) -> String {
    match one.stage {
        Stage::Growing(_) => format!(r#"<g class="hn-unripe">{}</g>"#, vine(2)),
        _ => vine(if one.harvested() > 0.85 { 0 } else if one.harvested() > 0.4 { 1 } else { 2 }),
    }
}

/// The branch reaching in from the top left (`mirrored`: from the top right), with at most `kept` of every eight
/// things that hang on it (clusters of blossom, or pairs of cherries, or apples).
///
/// It comes from beyond his card: the bough starts 90 units left of his frame, so that in a side panel pulled wide it
/// reaches in from the card's edge with blossom or fruit all along (it used to start at his frame's edge and hung in
/// mid-air there). A narrow panel shows its tip in the corner.
///
/// It grows as a branch does, in a gentle wave with a fork, and ends 6 units into his frame (it ran dead straight
/// for 150 units once and ended at 56, with its fruit before his face; then it ended at 38, still too long for
/// Tobi).
///
/// Its blossom is lavish (2.0.0, at Tobi's wish; before, one small blossom sat in each place): in every place a
/// cluster of three blossoms in three pinks with two buds, in a soft pink haze, and while it is in full bloom
/// single blossoms all along the wood between them. In bud (`hn-in-bud`), the places that are not open yet show
/// their buds.
pub fn branch(what: Plant, mirrored: bool, kept: usize) -> String {
    let places = [
        (-24.0, -1.6), (-18.0, 0.4), (-12.0, 2.2), (-6.0, 4.2), (0.0, 7.0), (-15.0, 7.0), (-21.0, 5.0), (5.0, 12.0),
        // (out on the bough)
        (-34.0, -5.8), (-42.0, -6.8), (-50.0, -7.0), (-58.0, -8.2), (-65.0, -10.0), (-30.0, -16.0), (-73.0, -13.0), (-81.0, -15.4),
    ];
    let blossom = |x: f64, y: f64, size: f64, class: &str| format!(r#"<g transform="translate({x} {y}) scale({size})"><g class="hn-blossom">{}<circle class="hn-blossom-heart" r="1.1"/></g></g>"#, petals(5, 1.7, 2.2, 2.2, class));
    let hanging = places.iter().enumerate().fold(String::new(), |mut all, (index, (x, y))| {
        // (what is picked is gone, and what has shed its petals; the leaves between stay)
        if index % 8 >= kept && (what == Plant::CherryBlossom || index % 2 == 0) {
            if what == Plant::CherryBlossom {
                let _ = write!(all, r#"<g class="hn-bud-only" transform="translate({x} {y})"><circle class="hn-blossom-bud" cx="-1.2" cy="0.4" r="1.2"/><circle class="hn-blossom-bud" cx="1.4" cy="-0.6" r="1"/></g>"#);
            }
            return all;
        }
        if what == Plant::Apples {
            if index % 2 == 0 {
                let _ = write!(all, r#"<g transform="translate({x} {y})"><g class="hn-cherry-pair"><path class="hn-cherry-stalk" d="M0 0 C0.4 2 0.2 3.6 0 5"/>{}</g></g>"#, at(0.0, 11.4, &windfall(Windfall::Apple)));
            } else {
                let _ = write!(all, r#"<path class="hn-leaf-dark" transform="translate({x} {y}) rotate({})" d="M0 0 C3.4 1 5.6 4.4 5.4 9 C2 7.6 0 4.4 0 0 Z"/>"#, f64::from(index as u32) * 37.0 - 40.0);
            }
        } else if what == Plant::Cherries {
            if index % 2 == 0 {
                let _ = write!(
                    all,
                    r#"<g transform="translate({x} {y})"><g class="hn-cherry-pair"><path class="hn-cherry-stalk" d="M0 0 C-1 3 -3 5 -3.4 8 M0 0 C1 3 2.6 5 3 9"/><circle class="hn-cherry" cx="-3.4" cy="10" r="2.7"/><circle class="hn-cherry" cx="3.2" cy="11" r="2.7"/><path class="hn-shine" d="M-4.6 9 q0.6 -1.2 1.6 -1.2 M2 10 q0.6 -1.2 1.6 -1.2"/></g></g>"#
                );
            } else {
                let _ = write!(all, r#"<path class="hn-leaf" transform="translate({x} {y}) rotate({})" d="M0 0 C3 1 5 4 5 8 C2 7 0 4 0 0 Z"/>"#, f64::from(index as u32) * 37.0 - 40.0);
            }
        } else {
            let size = 1.14 + f64::from(index as u32 % 3) * 0.14;
            let _ = write!(
                all,
                r#"<g transform="translate({x} {y}) scale({size})"><circle class="hn-blossom-haze" r="7"/>{}{}{}<circle class="hn-blossom-bud" cx="-4" cy="-2.6" r="0.9"/><circle class="hn-blossom-bud" cx="4.2" cy="-2" r="0.8"/></g>"#,
                blossom(-2.5, 1.5, 0.85, "hn-blossom-petal-deep"),
                blossom(2.5, 1.7, 0.9, "hn-blossom-petal-pale"),
                blossom(0.0, -0.8, 1.1, "hn-blossom-petal")
            );
        }
        all
    });
    // (in full bloom the wood between the clusters is in blossom too)
    let along = if what == Plant::CherryBlossom && kept >= 8 {
        [(-86.0, -16.6), (-77.0, -14.6), (-69.0, -11.8), (-61.5, -9.2), (-54.0, -7.6), (-46.0, -7.0), (-38.0, -6.6), (-28.0, -3.6), (-21.0, -1.0), (-9.0, 3.2), (-3.0, 5.6), (2.6, 9.4), (-36.0, -12.6), (-62.6, -17.4)]
            .iter()
            .enumerate()
            .fold(String::new(), |all, (index, (x, y))| all + &blossom(*x, *y, 0.76 + f64::from(index as u32 % 2) * 0.14, if index % 2 == 0 { "hn-blossom-petal-pale" } else { "hn-blossom-petal" }))
    } else {
        String::new()
    };
    let flip = if mirrored { r#" transform="translate(200 0) scale(-1 1)""# } else { "" };
    format!(
        r#"<g{flip}><g class="hn-branch hn-{}"><path class="hn-wood hn-bough" d="M-90 -16 C-78 -17 -68 -10 -57 -8 C-47 -6 -38 -9 -27 -3"/><path class="hn-wood" d="M-27 -3 C-19 1 -11 2 -4 5 C1 7 4 10 6 13"/><path class="hn-wood hn-twig" d="M-17 0.8 C-16.4 3 -15.6 5 -15 7 M-23 -1.4 C-22 1 -21.4 3 -21 5 M-43 -7 C-39 -10.4 -35 -14 -30 -16 M-50 -7.2 C-49.4 -4.2 -50 -1.6 -51.4 1 M-66 -10.4 C-65 -13.4 -64 -16 -62 -18"/>{along}{hanging}</g></g>"#,
        what.name()
    )
}

fn vine_leaf(x: f64, y: f64, turn: f64, size: f64) -> String {
    format!(r#"<path class="hn-vine-leaf" transform="translate({x} {y}) rotate({turn}) scale({size})" d="M0 0 C-2 -2 -6 -1.6 -7 2 C-9.6 2.4 -10 6.4 -7.6 8 C-8 11 -4.6 12.6 -2.4 11 C-1 13.4 2.4 13 3 10.6 C6 11 7.6 8 6 5.6 C8 3 6 -0.4 3 0.4 C2.4 -1 1 -1 0 0 Z"/>"#)
}

fn grape_bunch(x: f64, y: f64) -> String {
    let grapes = [(0.0, 0.0), (-2.6, 0.4), (2.6, 0.4), (-1.3, 2.8), (1.3, 2.8), (-3.6, 3.0), (3.6, 3.0), (0.0, 5.2), (-2.4, 5.6), (2.4, 5.6), (-1.2, 8.0), (1.2, 8.0), (0.0, 10.6)].iter().fold(String::new(), |mut all, (dx, dy)| {
        let _ = write!(all, r#"<circle class="hn-grape" cx="{dx}" cy="{dy}" r="1.75"/><circle class="hn-grape-shine" cx="{}" cy="{}" r="0.5"/>"#, dx - 0.5, dy - 0.6);
        all
    });
    format!(r#"<g transform="translate({x} {y})"><g class="hn-cherry-pair"><path class="hn-cherry-stalk" d="M0 -4 V-1"/>{grapes}</g></g>"#)
}

/// The vine in the top right corner, with so many of its two bunches of green grapes. Like the branch it comes from
/// beyond his card: its cane starts 90 units right of his frame, with leaves and more bunches along it, for a side
/// panel pulled wide.
///
/// It has gone a little wild (2.0.0, at Tobi's wish): a shoot climbs from the cane towards the top corner of his
/// card, one hangs down, one reaches on past the cane's tip, and there are tendrils wherever one could take hold.
/// What climbs out of the card altogether is `vine_escape`.
///
/// Its tip stays clear of his ear (2.0.0, at Tobi's wish: it had grown right into it): the cane ends at x 152 and
/// its last shoot at 141, his ear reaching to about 135.
pub fn vine(bunches: usize) -> String {
    let (leaf, bunch) = (vine_leaf, grape_bunch);
    format!(
        r#"<g class="hn-vine"><path class="hn-vine-shoot" d="M252 -6.6 C257 -18 250 -28 258 -40 C263 -48 260 -58 268 -68 M222 -1 C218 8 224 16 219 26 C217 30 219 33 217 36 M152 20 C149 22.5 147 21.5 145 24.5 C143.6 26.5 142 25.5 141 28"/><path class="hn-wood hn-vine-wood hn-bough" d="M290 -12 C266 -9 236 -3 204 2"/><path class="hn-wood hn-vine-wood" d="M204 2 C190 4 178 6 166 12 C160 15 156 17 152 20"/><path class="hn-tendril" d="M172 9 c-2 4 2 6 0 9 c-1.6 2.4 1.6 3.6 0.4 6 M158 16 c-3 2 -1 5 -4 6 M232 -2 c-2 4 2 6 0 9 M254 -6 c-3 2 -1 5 -4 6 M274 -9 c2 3 -2 5 0 8 M198 3 c-3 4 2 7 -1 11 c-2 3 1 5 -1 8 M240 -4.4 c2 5 -3 7 0 11 M141 28 c-2 1.6 -3.6 -0.4 -2.6 -2 c0.8 -1.2 2.4 -0.4 1.8 0.8 M268 -68 c2 -3 5 -1 4 2 c-0.6 1.6 -2.6 1 -2.2 -0.6 M217 36 c-2 2 0.6 4 -1 6 M258 -40 c-4 0 -5 -4 -8 -3"/>{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}{}</g>"#,
        leaf(255.0, -20.0, -30.0, 0.6),
        leaf(257.0, -39.0, 25.0, 0.6),
        leaf(264.0, -57.0, -20.0, 0.55),
        leaf(221.0, 11.0, 30.0, 0.6),
        leaf(219.0, 26.0, -24.0, 0.5),
        leaf(212.0, 1.0, -8.0, 0.95),
        leaf(228.0, -2.0, 16.0, 1.0),
        leaf(246.0, -5.5, -12.0, 0.9),
        leaf(264.0, -8.5, 20.0, 1.0),
        leaf(280.0, -11.0, -6.0, 0.9),
        if bunches > 0 { bunch(240.0, 3.5) } else { String::new() },
        if bunches > 1 { bunch(220.0, 7.0) + &bunch(262.0, 0.0) } else { String::new() },
        leaf(190.0, 4.0, 10.0, 0.9),
        leaf(174.0, 8.0, -14.0, 1.0),
        leaf(158.0, 15.0, 24.0, 0.85),
        leaf(148.0, 22.5, -30.0, 0.6),
        if bunches > 0 { bunch(182.0, 14.0) } else { String::new() },
        if bunches > 1 { bunch(164.0, 20.0) } else { String::new() }
    )
}

/// What the vine sends out of his card: drawn around the card's top right corner at (0, 0), in his frame's units
/// (x grows to the right, out of the card; y grows downwards, into it). One shoot climbs the inside of the card's
/// edge from where the cane comes in, goes over the corner and creeps along the outside of the top edge, a bunch of
/// grapes hanging from it back into the card; another slips over the right edge and hangs down outside.
pub fn vine_escape(bunches: usize) -> String {
    format!(
        r#"<g class="hn-vine-out"><path class="hn-vine-shoot" d="M-3 66 C-9 54 1 44 -4 32 C-8 22 -1 12 -5 2 C-7 -5 -4 -9 -12 -9 C-24 -9 -30 -4 -42 -6 C-52 -8 -58 -3 -68 -6 M-5 34 C-1 28 6 28 8 36 C10 44 5 50 8 58 C9 62 7 65 9 68"/><path class="hn-tendril" d="M-20 -9 c-2 -5 4 -6 1 -10 c-2 -2.6 1.6 -4 0.4 -6 M-60 -5.4 c-3 -3 1 -6 -2 -8 M9 68 c2 2 0 5 2 7 c1.4 1.4 -0.4 3 0.6 4.4 M-68 -6 c-3 -1 -5 1 -4 3 c0.8 1.4 2.6 0.6 2 -0.8 M-4 14 c4 -2 6 1 9 -2"/>{}{}{}{}{}{}{}{}{}</g>"#,
        vine_leaf(-5.0, 50.0, 70.0, 0.7),
        vine_leaf(-3.0, 22.0, -110.0, 0.65),
        vine_leaf(-10.0, -10.0, -10.0, 0.8),
        vine_leaf(-28.0, -7.6, 20.0, 0.75),
        vine_leaf(-50.0, -7.4, -15.0, 0.7),
        vine_leaf(-66.0, -6.4, 30.0, 0.5),
        vine_leaf(8.0, 38.0, -70.0, 0.65),
        vine_leaf(8.0, 57.0, -100.0, 0.55),
        if bunches > 0 { grape_bunch(-38.0, -1.0) } else { String::new() }
    )
}

/// A whole card as it stands at one moment: the words his root element carries (the hour, the season, the feasts)
/// and the drawings behind and in front of him. For whoever draws it without a page: the gallery of the tests, and
/// the window of glass (crates/glass), which turns these drawings into drops.
pub struct Still {
    pub classes: String,
    pub back: String,
    pub front: String,
    /// What has left the card: the vine's shoots at its top right corner, the nasturtium's at its bottom left one.
    pub escape: (String, String),
}

/// `place`: latitude and longitude; `ahead`: the hours its clocks are ahead of universal time.
pub fn still(date: almanac::Date, hour: u32, place: (f64, f64), ahead: f64) -> Still {
    still_with(date, hour, place, ahead, true)
}

/// The same; `eggs`: with the eggs of the Easter days lying about (one of them found). Without them for whoever
/// lays them out itself, to have them found (the window of glass).
pub fn still_with(date: almanac::Date, hour: u32, place: (f64, f64), ahead: f64, eggs: bool) -> Still {
    still_at(date, hour, 0, place, ahead, eggs)
}

/// The same at a minute of the hour: the sun, the moon and the stars stand where they stand then (what grows and
/// what comes by goes by the hour).
pub fn still_at(date: almanac::Date, hour: u32, minute: u32, place: (f64, f64), ahead: f64, eggs: bool) -> Still {
    let garden = almanac::garden(date);
    let air = almanac::air(date, hour);
    let occasions = almanac::occasions(date, hour);
    let days = (date.number() - 730_120) as f64 + (f64::from(hour) + f64::from(minute) / 60.0 - ahead - 12.0) / 24.0;
    let heaven = crate::herbert::sky::heaven(days, place.0, place.1);
    let night = crate::herbert::sky::light(heaven.sun.height).dark;
    static CARD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let (heaven_back, tint) = crate::herbert::sky::heaven_markup(&heaven, air.rain > 0.0, &CARD.fetch_add(1, std::sync::atomic::Ordering::Relaxed).to_string());
    let mut classes = String::from(if night { "is-idle is-night sky-dark" } else { "is-idle" });
    if date.month == 12 && date.day >= 6 { classes += " season-christmas" }
    if matches!(date.month, 12 | 1 | 2) { classes += " season-winter" }
    if matches!(date.month, 7 | 8) && (12..17).contains(&hour) { classes += " season-summer" }
    let pumpkin = date.month == 10 && date.day >= 25;
    if pumpkin { classes += " season-halloween" }
    for occasion in &occasions {
        classes += &format!(" occasion-{}", occasion.name);
    }
    let scene = Scene {
        garden: garden.clone(),
        snow: air.snow,
        leaves_lie: air.leaves_lie,
        petals_lie: air.petals_lie,
        fireflies: air.fireflies,
        symbols: occasions.iter().filter_map(|occasion| occasion.symbol).collect(),
        eggs: (eggs && occasions.iter().any(|occasion| occasion.eggs)).then(|| vec![3]),
        pumpkin,
        sky: if night { crate::herbert::sky::markup(days, place.0, place.1) } else { String::new() },
        heaven: heaven_back,
        tint,
        bees_about: air.bees > 0.0,
        raining: air.rain > 0.0,
        ladybirds: air.ladybirds,
        stock: almanac::winter_stock(date),
        pile: almanac::stock(date),
    };
    let (back, front) = layers(&scene);
    Still { classes, back, front, escape: escape(&scene) }
}

/// What has left his card on a day: the vine's shoots at the top right corner, and the nasturtium's at the bottom
/// left one (each nothing while its plant is not there, and as young, as bare or as faded as the plant is).
pub fn escape(scene: &Scene) -> (String, String) {
    let vine = scene.garden.vine.as_ref().map_or_else(String::new, |vine| {
        let out = match vine.stage {
            Stage::Growing(_) => format!(r#"<g class="hn-unripe">{}</g>"#, vine_escape(1)),
            _ => vine_escape(usize::from(vine.harvested() <= 0.85)),
        };
        telling("vine", 0.0, &out)
    });
    let nasturtium = scene.garden.sides.iter().find(|one| one.plant == Plant::Nasturtium).map_or_else(String::new, |one| {
        let out = match one.stage {
            // (it has to grow before it can get out)
            Stage::Growing(grown) if grown < 0.5 => return String::new(),
            Stage::Growing(grown) => format!(r#"<g class="hn-growing" transform="scale({:.2})">{}</g>"#, 2.0 * grown - 1.0 + 0.2 * (2.0 - 2.0 * grown), nasturtium_escape()),
            Stage::Prime(_) => nasturtium_escape(),
            Stage::Fading(faded) => format!(r#"<g class="hn-cut hn-fading" transform="scale({:.2})">{}</g>"#, 1.0 - 0.3 * faded, nasturtium_escape()),
        };
        telling("nasturtium", 0.0, &out)
    });
    (vine, nasturtium)
}

/// A layer for what has left the card (`which`: "vine" or "nasturtium"): a point at one of the card's corners
/// (nature.css puts it there), one unit of his frame to the unit, and nothing cut off.
pub fn escape_layer(which: &str, inner: &str) -> String {
    // (the layers show his 200 by 241.5 units in his 219 by 250 pixels: 1.0352 pixels to the unit)
    format!(r#"<svg class="herbert-escape herbert-escape-{which}" viewBox="0 0 0.966 0.966" xmlns="http://www.w3.org/2000/svg" aria-hidden="true" focusable="false">{inner}</svg>"#)
}

/// Where his pile lies (almanac.rs: `stock`): at the very left of his card, beyond his frame, at the foot of his
/// plum tree. A narrow side panel shows only its inner end; not everything has to be in view at once.
pub const STOCK: f64 = -56.0;

/// The places in the pile, for `almanac::PILE`: the two pumpkins at its outer end, the nuts in a heap in front of
/// the tree (four, three on them, two, one), the apples at the tree's other side, the third on the other two, and
/// the tubers beyond them. The zucchini, which are gone before the nuts come, lie where the nuts will lie.
pub const PLACES: [(f64, f64); 21] = [
    (-13.4, 0.4),
    (4.0, 0.0),
    (9.8, 0.0),
    (15.4, 0.0),
    (21.0, 0.0),
    (6.8, -4.4),
    (12.6, -4.6),
    (18.2, -4.4),
    (28.0, 0.4),
    (35.8, 0.4),
    (9.8, -9.2),
    (15.4, -9.0),
    (31.8, -6.6),
    (12.6, -13.4),
    (-0.9, 0.4),
    (8.0, 0.4),
    (16.0, 0.4),
    (12.0, -3.0),
    (41.6, 0.4),
    (47.2, 0.4),
    (44.4, -3.0),
];

/// A thing of his stock, lying on (0, 0).
pub fn stored(what: Stored) -> String {
    match what {
        Stored::Pumpkin => squash(1.0),
        Stored::Zucchini => marrow(),
        Stored::Apple => format!(r#"<g transform="scale(1.25)">{}</g>"#, windfall(Windfall::Apple)),
        Stored::Walnut => windfall(Windfall::Walnut),
        Stored::Hazelnut => windfall(Windfall::Hazelnut),
        Stored::Chestnut => windfall(Windfall::Chestnut),
        Stored::Acorn => windfall(Windfall::Acorn),
        Stored::Tuber => tuber(),
    }
}

/// His pile, lying around (0, 0): what is there on the day, each thing in its place. He tells about the pile when it
/// is clicked, and about a pumpkin, a zucchini or a tuber in it by itself.
pub fn pile(things: &[(Stored, usize)], places: &[(f64, f64)]) -> String {
    let lying = things.iter().fold(String::new(), |all, (what, place)| {
        let (x, y) = places.get(*place).copied().unwrap_or_default();
        let thing = match what {
            Stored::Pumpkin => "pumpkin",
            Stored::Zucchini => "zucchini",
            Stored::Tuber => "jerusalemArtichoke",
            _ => "stock",
        };
        all + &telling(thing, 0.0, &at(x, y, &stored(*what)))
    });
    format!(r#"<g class="hn-stock">{lying}</g>"#)
}

/// What has fallen, lying on (0, 0).
pub fn windfall(kind: Windfall) -> String {
    let inner = match kind {
        Windfall::Apple => r#"<circle class="hn-apple-ripe" cy="-3.2" r="3.3"/><path class="hn-apple-blush" d="M-2.9 -2 A3.3 3.3 0 0 0 1.4 -0.2 C-0.6 -0.4 -2.2 -1 -2.9 -2 Z"/><path class="hn-acorn-stalk" d="M0 -6.2 q0.4 -1.4 1.4 -1.8"/><path class="hn-shine" d="M-1.9 -4.4 q0.4 -1 1.2 -1.2"/>"#,
        Windfall::Plum => r#"<ellipse class="hn-plum" cy="-2.2" rx="3.1" ry="2.2"/><path class="hn-plum-seam" d="M-2.8 -2.4 C-1 -1.6 1 -1.6 2.8 -2.4"/><path class="hn-shine" d="M-1.9 -3 q0.6 -0.8 1.4 -0.8"/>"#,
        Windfall::Acorn => return acorn(),
        Windfall::Hazelnut => r#"<path class="hn-hazel-husk" d="M-3 -2.4 L-3.8 -5.4 L-2.2 -4.2 L-1.4 -6.2 L0 -4.4 L1.4 -6.2 L2.2 -4.2 L3.8 -5.4 L3 -2.4 Z"/><circle class="hn-hazel" cy="-2.3" r="2.5"/><path class="hn-shine" d="M-1.4 -3.2 q0.4 -0.9 1.2 -1"/>"#,
        Windfall::Walnut => r#"<ellipse class="hn-walnut" cy="-2.8" rx="2.9" ry="3"/><path class="hn-walnut-line" d="M0 -5.8 V0.2 M-1.6 -4.4 q-0.8 1.6 0 3.2 M1.6 -4.4 q0.8 1.6 0 3.2"/>"#,
        Windfall::Chestnut => r#"<path class="hn-chestnut-husk" d="M-4.6 -1 L-6 -2.4 L-4.4 -3 L-5.4 -5.2 L-3.4 -4.8 L-3 -7 L-1.4 -5.4 L0 -7.4 L1.4 -5.4 L3 -7 L3.4 -4.8 L5.4 -5.2 L4.4 -3 L6 -2.4 L4.6 -1 Z"/><ellipse class="hn-chestnut" cy="-2" rx="3.4" ry="2.6"/><ellipse class="hn-chestnut-spot" cy="-0.5" rx="2" ry="0.9"/><path class="hn-shine" d="M-2 -3 q0.6 -1 1.6 -1.1"/>"#,
    };
    format!(r#"<g class="hn-windfall hn-windfall-{}">{inner}</g>"#, kind.name())
}

// ─── What flies ──────────────────────────────────────────────────────────────────────────────────────────────────────

/// A bee, flying to the right. The queen is the same, larger, longer and with a crown.
pub fn bee(queen: bool) -> String {
    let crown = if queen { r#"<path class="hn-crown" d="M2.4 -3.4 l0.4 -2.6 l1.2 1.6 l1 -2.2 l1 2.2 l1.2 -1.6 l0.4 2.6 Z"/>"# } else { "" };
    // Her body is of shining gold (2.0.0, at Tobi's wish, for telling her from the yellow flowers): the gold itself,
    // a darker belly, a paler back and a streak of light on it, with a little of her own light around her. The
    // stripes lie over all of it. She is drawn 15% bigger than her numbers say, for the same reason.
    let gold = |cx: f64, rx: f64, ry: f64| {
        format!(
            r#"<ellipse class="hn-bee-light" cx="{cx}" rx="{}" ry="{}"/><ellipse class="hn-bee-body" cx="{cx}" rx="{rx}" ry="{ry}"/><ellipse class="hn-bee-belly" cx="{cx}" cy="{}" rx="{}" ry="{}"/><ellipse class="hn-bee-back" cx="{cx}" cy="{}" rx="{}" ry="{}"/><ellipse class="hn-bee-shine" cx="{}" cy="{}" rx="{}" ry="{}"/>"#,
            rx + 2.4,
            ry + 2.2,
            ry * 0.5,
            rx * 0.8,
            ry * 0.38,
            -ry * 0.4,
            rx * 0.76,
            ry * 0.42,
            cx - rx * 0.16,
            -ry * 0.56,
            rx * 0.36,
            ry * 0.13
        )
    };
    let (class, body) = if queen { ("hn-bee hn-queen", gold(-1.4, 5.2, 2.5) + r#"<path class="hn-bee-stripe" d="M-4 -1.9 V1.9 M-1.8 -2.4 V2.4 M0.4 -2.4 V2.4"/>"#) } else { ("hn-bee", gold(0.0, 3.6, 2.4) + r#"<path class="hn-bee-stripe" d="M-1.6 -2.1 V2.1 M0.6 -2.3 V2.3"/>"#) };
    format!(
        r#"<g class="{class}"><g transform="scale(1.15)"><g class="hn-wings"><ellipse class="hn-wing" cx="-0.6" cy="-3.4" rx="2.6" ry="1.5" transform="rotate(-24 -0.6 -3.4)"/><ellipse class="hn-wing" cx="1.4" cy="-3.6" rx="2.2" ry="1.3" transform="rotate(18 1.4 -3.6)"/></g>{body}<circle class="hn-bee-head" cx="4" r="1.9"/><circle class="hn-eye-dot" cx="4.7" cy="-0.5" r="0.45"/><path class="hn-bee-sting" d="M-3.4 0 l-2.2 0 M{} 0 h-1.6"/>{crown}</g></g>"#,
        if queen { -6.4 } else { -3.6 }
    )
}

/// A butterfly, seen from above, flying to the right (its head points right).
pub fn butterfly(kind: Butterfly) -> String {
    let extra = match kind {
        Butterfly::Peacock => r#"<circle class="hn-eye-ring" cx="6.6" cy="-5.2" r="1.7"/><circle class="hn-eye-spot" cx="6.6" cy="-5.2" r="0.8"/><circle class="hn-eye-ring" cx="5.2" cy="4.6" r="1.4"/><circle class="hn-eye-spot" cx="5.2" cy="4.6" r="0.6"/>"#,
        Butterfly::Swallowtail => r#"<path class="hn-wing-tip" d="M5.4 7.2 C6.6 9.6 6.4 11.6 5.2 12.6 C5.2 10.6 4.6 9 3.6 7.6 Z"/><path class="hn-band" d="M2 -2 L8.6 -4.6 M2.6 -5 L7 -7.6 M1.8 2.6 L6.4 5"/><circle class="hn-eye-spot hn-red-spot" cx="2.6" cy="6" r="0.9"/>"#,
        Butterfly::Admiral => r#"<path class="hn-band hn-red-band" d="M2.6 -1.4 C5 -3 7 -5.4 8 -7.6 M1.6 5.6 C3.6 6.8 5.6 6.4 6.8 4.8"/><circle class="hn-white-dot" cx="7.6" cy="-3" r="0.8"/><circle class="hn-white-dot" cx="5.4" cy="-6.8" r="0.6"/>"#,
        Butterfly::Tortoiseshell => r#"<path class="hn-band" d="M3 -7.4 l1.4 2 M5.6 -8.2 l1 2.2"/><circle class="hn-dark-dot" cx="4.4" cy="-2.6" r="0.9"/><path class="hn-edge" d="M9.2 -4 C9 -1 7 0.4 5 0.6 M6.8 6 C5.8 8 3.6 7.6 2 5.6"/>"#,
        Butterfly::PaintedLady => r#"<circle class="hn-white-dot" cx="7.6" cy="-6" r="0.7"/><circle class="hn-white-dot" cx="6" cy="-7.4" r="0.5"/><circle class="hn-dark-dot" cx="4" cy="-3" r="0.8"/><circle class="hn-dark-dot" cx="4.4" cy="4.6" r="0.6"/>"#,
        Butterfly::Brimstone => r#"<circle class="hn-orange" cx="5" cy="-4" r="0.7"/><circle class="hn-orange" cx="4" cy="4" r="0.6"/>"#,
        Butterfly::White => r#"<circle class="hn-dark-dot" cx="5.6" cy="-3.6" r="0.7"/>"#,
        Butterfly::Blue => r#"<path class="hn-edge hn-white-edge" d="M9.2 -4 C9 -1 7 0.4 5 0.6 M6.8 6 C5.8 8 3.6 7.6 2 5.6"/>"#,
        Butterfly::OrangeTip => "",
    };
    // One pair of wings (drawn above the body); the other is its mirror image below. Both fold towards the body.
    let pair = format!(
        r#"<path class="hn-fore" d="M0 -0.6 C2 -8 9 -10.4 9.6 -4.6 C9.8 -1.6 5 0.6 0 0 Z"/><path class="hn-hind" d="M0 0 C4 0 8 1.6 7.2 5.6 C6.4 9 2.4 7.6 0 1.6 Z"/><path class="hn-wing-tip" d="M6 -8.6 C9 -9.6 10.2 -6.6 9.4 -3.8 C8.8 -5.8 7.6 -7.4 6 -8.6 Z"/>{extra}"#
    );
    format!(
        r#"<g class="hn-butterfly hn-{}"><g transform="rotate(-90)"><g class="hn-flap hn-flap-a">{pair}</g><g transform="scale(-1 1)"><g class="hn-flap hn-flap-b">{pair}</g></g><ellipse class="hn-insect-body" rx="0.9" ry="4.6" cy="1"/><path class="hn-feeler" d="M-0.4 -3.4 C-1.6 -5.6 -2.4 -6.4 -3.2 -6.6 M0.4 -3.4 C1.6 -5.6 2.4 -6.4 3.2 -6.6"/></g></g>"#,
        kind.name()
    )
}

pub fn firefly() -> String {
    r#"<g class="hn-firefly"><circle class="hn-glow" r="3.4"/><circle class="hn-glow-heart" r="1.1"/></g>"#.to_string()
}

/// Cranes in their V, far up, flying to the right.
pub fn cranes() -> String {
    let birds = [(0.0, 0.0), (-7.0, -4.0), (-7.0, 4.0), (-14.0, -8.0), (-14.0, 8.0), (-21.0, -12.0), (-21.0, 12.0), (-28.0, 16.0)].iter().enumerate().fold(String::new(), |mut all, (index, (x, y))| {
        let _ = write!(all, r#"<g transform="translate({x} {y})"><path class="hn-crane" style="animation-delay:{}ms" d="M-3.4 -1.4 Q-1.6 -2.6 0 0 Q1.6 -2.6 3.4 -1.4"/></g>"#, index * 140);
        all
    });
    format!(r#"<g class="hn-cranes">{birds}</g>"#)
}

/// A swallow, flying to the right: swept wings, a forked tail, a white belly and a red throat.
pub fn swallow() -> String {
    r#"<g class="hn-swallow"><path class="hn-swallow-dark hn-swallow-wing-a" d="M1 -1 C-2 -7 -7 -10 -12 -10 C-8 -6 -5 -3 -3 0 Z"/><path class="hn-swallow-dark hn-swallow-wing-b" d="M1 1 C-1 6 -5 9 -10 10 C-7 6 -5 3 -3 0 Z"/><path class="hn-swallow-dark" d="M7 0 C5 -2.4 0 -2.6 -4 -1.2 L-14 -4.6 L-9 0 L-14 4.6 L-4 1.2 C0 2.6 5 2.4 7 0 Z"/><path class="hn-swallow-belly" d="M5.6 0.9 C3 2.1 0 2.1 -3 1.1 C0 0.7 3 0.5 5.6 0.9 Z"/><circle class="hn-swallow-throat" cx="5.2" cy="0.7" r="1"/><path class="hn-swallow-dark" d="M7 -0.3 l2.2 0.5 l-2.2 0.6 Z"/></g>"#.to_string()
}

/// A stork, gliding to the right: its neck stretched out, its legs trailing, black tips on white wings.
pub fn stork() -> String {
    r#"<g class="hn-stork"><path class="hn-stork-red" d="M-7 0.6 L-19 2.2 L-19 3.2 L-7 2 Z"/><g class="hn-stork-wing hn-stork-wing-far"><path class="hn-stork-black" d="M-2 -1 C0 -7 4 -10 8 -11 C6 -7 5 -4 4 -1 Z"/></g><path class="hn-stork-white" d="M-8 0.4 C-6 -3 3 -3.2 8 -1.8 L15.4 -3 C16.8 -3.2 17.4 -1.8 16.2 -1.2 L9 0.8 C5 3.2 -5 3.2 -8 0.4 Z"/><path class="hn-stork-red" d="M16.4 -2.6 L24 -1.6 L16.4 -1.2 Z"/><circle class="hn-coal" cx="15.4" cy="-2.3" r="0.45"/><g class="hn-stork-wing"><path class="hn-stork-white" d="M-4 -1 C-2 -10 4 -15 10 -16 C8 -9 6 -4 4 -1 Z"/><path class="hn-stork-black" d="M10 -16 C4 -15 -2 -10 -4 -1 L-6 -2.4 C-5 -10 1 -16 10 -16 Z"/></g></g>"#.to_string()
}

/// A drop of a light shower, falling at `x`.
pub fn drop(x: f64, seconds: f64) -> String {
    format!(r#"<g class="hn-fall hn-rain" style="--x:{x:.0}px;--drift:-12px;--dur:{seconds:.2}s;--land:166px;--see:0.7"><path class="hn-drop" d="M0 0 l-1.7 7"/></g>"#)
}

/// A shooting star: a short bright streak with its head, at (x, y) in the sky, flying in the direction `turn`
/// (degrees: 0 is to the right, 90 straight down). nature.css moves it along its line and lets it go out.
pub fn shooting_star(x: f64, y: f64, turn: f64) -> String {
    format!(r#"<g transform="translate({x:.1} {y:.1}) rotate({turn:.0})"><g class="hn-shooting"><path class="hn-shooting-tail" d="M-26 0 H0"/><circle class="hn-shooting-head" r="1.3"/></g></g>"#)
}

pub fn bat() -> String {
    r#"<g class="hn-bat"><path class="hn-bat-wing hn-bat-left" d="M0 0 C-3 -5 -8 -6 -11 -3 C-9 -3 -8.4 -1.6 -8.6 0 C-7 -1.4 -5.6 -1 -5 0.6 C-3.6 -0.8 -2 -0.4 -1 1.4 Z"/><path class="hn-bat-wing hn-bat-right" d="M0 0 C3 -5 8 -6 11 -3 C9 -3 8.4 -1.6 8.6 0 C7 -1.4 5.6 -1 5 0.6 C3.6 -0.8 2 -0.4 1 1.4 Z"/><path class="hn-bat-body" d="M-1.6 -1 L-1.4 -3.4 L-0.4 -2 L0.4 -2 L1.4 -3.4 L1.6 -1 C1.8 1.6 0.8 3 0 3 C-0.8 3 -1.8 1.6 -1.6 -1 Z"/></g>"#.to_string()
}

// ─── What falls and lies ─────────────────────────────────────────────────────────────────────────────────────────────

/// A snowflake of one of three kinds.
pub fn flake(kind: u32) -> String {
    match kind % 3 {
        0 => r#"<circle class="hn-flake hn-flake-dot" r="1.2"/>"#.to_string(),
        1 => r#"<path class="hn-flake hn-flake-star" d="M0 -3 V3 M-2.6 -1.5 L2.6 1.5 M-2.6 1.5 L2.6 -1.5"/>"#.to_string(),
        _ => r#"<path class="hn-flake hn-flake-star hn-flake-fine" d="M0 -3.6 V3.6 M-3.1 -1.8 L3.1 1.8 M-3.1 1.8 L3.1 -1.8 M-1 -2.8 L0 -1.9 L1 -2.8 M-1 2.8 L0 1.9 L1 2.8"/>"#.to_string(),
    }
}

/// A leaf of one of five colours and three shapes.
pub fn leaf(kind: u32) -> String {
    let colour = ["hn-leaf-gold", "hn-leaf-orange", "hn-leaf-red", "hn-leaf-ochre", "hn-leaf-brown"][(kind % 5) as usize];
    let shape = match kind % 3 {
        0 => r#"<path d="M0 -5.4 C3 -4.4 4.4 -1 3.4 2 C2.6 4 1.2 5 0 6 C-1.2 5 -2.6 4 -3.4 2 C-4.4 -1 -3 -4.4 0 -5.4 Z"/><path class="hn-rib" d="M0 -4.6 V7.4 M0 -1.6 L2.2 -3 M0 0.8 L-2.4 -0.8 M0 2.6 L2 1.4"/>"#,
        1 => r#"<path d="M0 -6 L1.4 -2.8 L4.6 -4 L3.4 -0.8 L6 0.6 L3 1.8 L3.6 4.6 L0.8 3.6 L0 6 L-0.8 3.6 L-3.6 4.6 L-3 1.8 L-6 0.6 L-3.4 -0.8 L-4.6 -4 L-1.4 -2.8 Z"/><path class="hn-rib" d="M0 -4.6 V8 M0 1.4 L3.6 -2.4 M0 1.4 L-3.6 -2.4"/>"#,
        _ => r#"<path d="M0 -6 C1.6 -5.2 1 -4 2.4 -3.4 C3.8 -2.8 2.4 -1.4 3.6 -0.4 C4.8 0.6 3 1.6 3.4 3 C3.6 4.4 1.4 4.2 0 6 C-1.4 4.2 -3.6 4.4 -3.4 3 C-3 1.6 -4.8 0.6 -3.6 -0.4 C-2.4 -1.4 -3.8 -2.8 -2.4 -3.4 C-1 -4 -1.6 -5.2 0 -6 Z"/><path class="hn-rib" d="M0 -5 V7.6"/>"#,
    };
    format!(r#"<g class="hn-leaf-fall {colour}">{shape}</g>"#)
}

/// The snow on the ground: behind him a band across, in front small heaps at the sides.
pub fn snow_behind() -> String {
    r#"<path class="hn-snow" d="M-6 166 C10 158 30 157 48 160 C62 162 76 158 100 158.6 C124 158 138 162 152 160 C170 157 190 158 206 166 V174 H-6 Z"/>"#.to_string()
}

pub fn snow_in_front() -> String {
    r#"<path class="hn-snow hn-snow-front" d="M-6 170 C4 162 22 160 40 164 C50 166 58 168 62 170 Z M206 170 C196 162 178 160 160 164 C150 166 142 168 138 170 Z"/><path class="hn-snow-shine" d="M8 164.6 q4 -1.6 9 -1 M172 163.6 q5 -1.4 10 -0.4"/>"#.to_string()
}

/// Standing on (0, 0).
pub fn snowman() -> String {
    r#"<g class="hn-snowman"><path class="hn-twig-arm" d="M-6 -12 L-13 -17 M-10.4 -15 L-12.6 -13.4 M6 -12 L13 -18 M10.6 -15.8 L13.4 -15"/><circle class="hn-snowball" cy="-7" r="8"/><circle class="hn-snowball" cy="-19" r="5.6"/><path class="hn-snow-scarf" d="M-5 -15.6 C-2 -13.6 2 -13.6 5 -15.6 L5.4 -13.4 C2 -11.4 -2 -11.4 -5.4 -13.4 Z M2.6 -13 L4.6 -7.6 L1.8 -8 L1 -12.4 Z"/><circle class="hn-coal" cx="-2" cy="-20.4" r="0.8"/><circle class="hn-coal" cx="2" cy="-20.4" r="0.8"/><path class="hn-carrot" d="M0 -19 L5.4 -17.8 L0 -17.2 Z"/><circle class="hn-coal" cy="-9.6" r="0.8"/><circle class="hn-coal" cy="-6" r="0.8"/><path class="hn-pot" d="M-4.2 -23.4 H4.2 L3.4 -29 H-3.4 Z M-5.6 -23.4 H5.6"/></g>"#.to_string()
}

/// A few leaves lying about (in front of him, at the sides).
pub fn leaves_on_the_ground() -> String {
    [(9.0, 161.0, 30.0, 0u32), (22.0, 164.0, -70.0, 2), (40.0, 163.0, 110.0, 4), (165.0, 164.0, -20.0, 1), (181.0, 161.5, 80.0, 3), (193.0, 164.5, 160.0, 0), (52.0, 165.5, 12.0, 1)].iter().fold(String::from(r#"<g class="hn-lying">"#), |mut all, (x, y, turn, kind)| {
        let _ = write!(all, r#"<g transform="translate({x} {y}) rotate({turn}) scale(0.72)">{}</g>"#, leaf(*kind));
        all
    }) + "</g>"
}

// ─── Easter ──────────────────────────────────────────────────────────────────────────────────────────────────────────

/// An egg of one of six paintings, standing on (0, 0). `index` is the egg's number (the page tells them apart by it).
pub fn egg(index: u32) -> String {
    let (shell, band) = [("#ff9ec4", "#fff3b0"), ("#8ad1ff", "#ffffff"), ("#ffd166", "#ff8fab"), ("#b48cff", "#bff0d4"), ("#7fe0c4", "#ff9ec4"), ("#ffb38a", "#8ad1ff")][(index % 6) as usize];
    let painting = match index % 3 {
        0 => format!(r#"<path fill="{band}" d="M-4.5 -5.4 Q0 -3 4.5 -5.4 L4.3 -3 Q0 -0.8 -4.3 -3 Z"/><circle fill="{band}" cy="-8.2" r="0.9"/><circle fill="{band}" cx="-2" cy="-1.6" r="0.7"/><circle fill="{band}" cx="2" cy="-1.6" r="0.7"/>"#),
        1 => format!(r#"<path fill="none" stroke="{band}" stroke-width="1.1" stroke-linejoin="round" d="M-4.4 -4.4 L-2.6 -6.4 L-0.9 -4.4 L0.9 -6.4 L2.6 -4.4 L4.4 -6.4 M-3.6 -1.6 L-1.8 -3 L0 -1.6 L1.8 -3 L3.6 -1.6"/>"#),
        _ => format!(r#"<circle fill="{band}" cx="-1.8" cy="-7.4" r="1"/><circle fill="{band}" cx="2" cy="-5.2" r="1.2"/><circle fill="{band}" cx="-2.2" cy="-3" r="1.1"/><circle fill="{band}" cx="1.2" cy="-1.4" r="0.8"/><circle fill="{band}" cx="0.4" cy="-9.2" r="0.7"/>"#),
    };
    format!(
        r#"<g class="hn-egg" data-egg="{index}"><g class="hn-egg-inner"><path class="hn-egg-shell" fill="{shell}" d="M0 -11 C3.2 -11 4.9 -6.6 4.9 -4.2 C4.9 -1.4 2.8 0 0 0 C-2.8 0 -4.9 -1.4 -4.9 -4.2 C-4.9 -6.6 -3.2 -11 0 -11 Z"/>{painting}<path class="hn-egg-shine" d="M-2.6 -7.6 q0.4 -1.6 1.6 -2.2"/></g></g>"#
    )
}

/// Where the eggs are hidden, badly: (x, y of the foot, behind him?, tilt).
pub const EGG_PLACES: [(f64, f64, bool, f64); 6] = [
    (57.0, 162.5, true, -14.0),  // peeking out from behind his left side
    (146.0, 163.0, true, 16.0),  // and from under his tail
    (21.0, 150.0, true, -8.0),   // behind the rainbow's foot, which is not much of a wall
    (184.0, 163.5, false, 10.0), // out in the open, between the flowers
    (8.0, 164.0, false, -22.0),  // at the very edge
    (176.0, 152.0, true, 12.0),  // and one behind the rainbow's other foot
];

/// His own drawing with what he wears for a feast and in summer put into it, as nature.rs puts it into the page:
/// the bunny ears and the Day of the Dead's crown among his hats, the serape under his bag's strap, his
/// sunglasses over his eyes. For whoever draws him without a page (the window of glass, the gallery).
pub fn his_drawing() -> String {
    super::frame::SVG
        .replace(r#"<g class="hats">"#, &format!(r#"<g class="hats">{}{}"#, bunny_ears(), calavera()))
        .replace(r#"<path class="strap""#, &format!(r#"{}<path class="strap""#, serape()))
        .replace(r#"<g class="mouth">"#, &format!(r#"{}<g class="mouth">"#, shades()))
}

/// The bunny ears he wears on Easter Sunday (they go into his own drawing, among the hats, and move with his head).
pub fn bunny_ears() -> &'static str {
    r#"<g class="hat hat-bunny"><path class="bunny-band" d="M74 50 C82 38 118 38 126 50"/><path class="bunny-ear" d="M84 42 C76 24 78 4 86 2 C94 4 96 24 92 42 Z"/><path class="bunny-ear-inner" d="M86 38 C81 24 83 10 86 8 C90 10 91 24 89 38 Z"/><path class="bunny-ear" d="M108 42 C104 24 106 4 114 2 C122 4 124 24 116 42 Z"/><path class="bunny-ear-inner" d="M111 38 C108 24 110 10 114 8 C117 10 119 24 114 38 Z"/></g>"#
}

/// His face paint for the Day of the Dead (it goes into his own drawing, among the hats, and moves with his head; his
/// eyes, brows and mouth are drawn after the hats, so they stay on top): dark sockets with petals round his eyes, a
/// marigold on his forehead, swirls on his cheeks and temples, a small pink heart on his nose, coloured dots round his
/// muzzle, and a crown of marigolds. (No painted teeth and no black nose: on his muzzle they looked like a muzzle
/// mask. His own smile shows.)
pub fn calavera() -> String {
    let socket = |x: f64| {
        let petals = (0..10).fold(String::new(), |mut all, index| {
            let turn = (f64::from(index) * 36.0).to_radians();
            let _ = write!(all, r#"<circle class="calavera-petal-{}" cx="{:.1}" cy="{:.1}" r="2.1"/>"#, if index % 2 == 0 { "a" } else { "b" }, x + 12.9 * turn.cos(), 68.0 + 12.9 * turn.sin());
            all
        });
        format!(r#"{petals}<circle class="calavera-ink" cx="{x}" cy="68" r="11.4"/>"#)
    };
    let crown = [(79.0, 44.0, 0.95), (89.0, 38.6, 1.05), (100.0, 36.4, 1.15), (111.0, 38.6, 1.05), (121.0, 44.0, 0.95)].iter().fold(String::new(), |mut all, (x, y, size)| {
        let _ = write!(all, r#"<g transform="translate({x} {y}) scale({size})"><circle class="calavera-marigold" r="5"/><path class="calavera-marigold-line" d="M-3 -1.6 q1.5 -1.6 3 0 q1.5 -1.6 3 0 M-3.6 1.4 q1.8 -1.6 3.6 0 q1.8 -1.6 3.6 0"/><circle class="calavera-marigold-heart" r="1.6"/></g>"#);
        all
    });
    format!(
        r#"<g class="hat hat-calavera">{}{}<g transform="translate(100 53)">{}<circle class="calavera-marigold-heart" r="1.5"/></g><path class="calavera-leaf" d="M94 53 C91 51 90 49 91 47.6 C93 48.4 94 50.4 94 53 Z M106 53 C109 51 110 49 109 47.6 C107 48.4 106 50.4 106 53 Z"/><path class="calavera-petal-b" transform="translate(100 92.4)" d="M0 2.9 C-3.5 -0.5 -1.5 -3.5 0 -1.7 C1.5 -3.5 3.5 -0.5 0 2.9 Z"/><path class="calavera-swirl" d="M70.6 90 c1.6 -5 8.6 -4.4 7.8 0.6 c-0.8 3 -4.8 2.8 -4.6 -0.2 M129.4 90 c-1.6 -5 -8.6 -4.4 -7.8 0.6 c0.8 3 4.8 2.8 4.6 -0.2"/><path class="calavera-swirl calavera-swirl-fine" d="M73.4 57.6 c-0.6 -3.6 4.4 -4.6 4.8 -1.2 c0.2 2 -2.4 2.4 -2.6 0.6 M126.6 57.6 c0.6 -3.6 -4.4 -4.6 -4.8 -1.2 c-0.2 2 2.4 2.4 2.6 0.6"/><circle class="calavera-dot-a" cx="86.2" cy="102.6" r="1"/><circle class="calavera-dot-b" cx="88.8" cy="106.6" r="0.9"/><circle class="calavera-dot-a" cx="113.8" cy="102.6" r="1"/><circle class="calavera-dot-b" cx="111.2" cy="106.6" r="0.9"/><circle class="calavera-dot-b" cx="95" cy="111.6" r="0.9"/><circle class="calavera-dot-b" cx="105" cy="111.6" r="0.9"/><circle class="calavera-dot-a" cx="100" cy="60.6" r="1.3"/><circle class="calavera-dot-b" cx="95.6" cy="61.6" r="1"/><circle class="calavera-dot-b" cx="104.4" cy="61.6" r="1"/><circle class="calavera-dot-a" cx="100" cy="112.4" r="1.2"/>{crown}</g>"#,
        socket(84.0),
        socket(116.0),
        petals(8, 1.5, 2.6, 2.8, "calavera-marigold")
    )
}

/// The serape he wears over his shoulders that day (into his own drawing, where his winter scarf is).
pub fn serape() -> &'static str {
    r#"<g class="hat serape"><path class="serape-base" d="M68 112 C84 124 116 124 132 112 L137 128 C116 141 84 141 63 128 Z"/><path class="serape-stripe-a" d="M67.2 115.4 C84 128 116 128 132.8 115.4"/><path class="serape-stripe-b" d="M66.2 119.2 C84 132 116 132 133.8 119.2"/><path class="serape-stripe-c" d="M65 123.2 C84 136 116 136 135 123.2"/><path class="serape-fringe" d="M65 129 l-1 4 M71 132.4 l-0.7 4 M79 135.4 l-0.4 4 M89 137.6 v4 M100 138.4 v4 M111 137.6 v4 M121 135.4 l0.4 4 M129 132.4 l0.7 4 M135 129 l1 4"/></g>"#
}

/// His sunglasses, in front of his eyes (the ones in his own drawing lie under them, so his eyes showed through
/// and they looked like spectacles): two dark lenses that let a little of his eyes through, a bridge, the arms going
/// back to his ears, and a glint on each lens.
pub fn shades() -> &'static str {
    concat!(
        r#"<g class="hat hat-shades"><path class="hn-shades-frame" d="M72.2 60.4 L66.4 58 M127.8 60.4 L133.6 58 M96 61.2 Q100 58.2 104 61.2"/>"#,
        r#"<path class="hn-shades-lens" d="M72 60.6 C72 58.6 73.6 57.2 75.6 57.2 H93 C95.2 57.2 96.5 58.8 96.2 61 L95 72 C94.4 76.8 91 79.6 86 79.6 H81.6 C76.6 79.6 73.1 76.6 72.6 71.8 Z"/>"#,
        r#"<path class="hn-shades-lens" d="M128 60.6 C128 58.6 126.4 57.2 124.4 57.2 H107 C104.8 57.2 103.5 58.8 103.8 61 L105 72 C105.6 76.8 109 79.6 114 79.6 H118.4 C123.4 79.6 126.9 76.6 127.4 71.8 Z"/>"#,
        r#"<path class="hn-shades-shine" d="M76.6 66.6 l5.4 -5.2 M79.6 70.4 l3 -2.9 M108.6 66.6 l5.4 -5.2 M111.6 70.4 l3 -2.9"/></g>"#,
    )
}

/// What he holds: the large cup of his coffee break, the apple of his snack, a letter. His own drawing has small ones
/// in his hooves, but their place and their turning are written on the same element, the turning replaces the place,
/// and they were drawn outside the frame; and his arms lie behind his head. These lie in the front layer and move in
/// step with his arm (nature.css).
pub fn held_things() -> &'static str {
    concat!(
        r#"<g class="hn-held hn-held-mug" data-tell="mug"><g class="hn-held-move"><g transform="scale(1.22)"><path class="mug-handle" d="M8.6 -4.6 C15 -5.6 15 4.4 8.4 3.8"/><path class="mug-body" d="M-9.6 -8.6 H9.6 L8.2 5.8 C8 8 6.4 9 4.6 9 H-4.6 C-6.4 9 -8 8 -8.2 5.8 Z"/><ellipse class="mug-coffee" cy="-8.6" rx="9.6" ry="2.4"/><path class="mug-heart" d="M0 2.4 C-4.4 -1.2 -1.8 -4.6 0 -2.4 C1.8 -4.6 4.4 -1.2 0 2.4 Z"/><path class="mug-steam mug-steam-a" d="M-4.6 -12.6 C-7 -15.6 -2.4 -17.6 -4.6 -21.2"/><path class="mug-steam mug-steam-b" d="M0 -13.6 C-2.4 -17.2 2.4 -19.6 0 -23.6"/><path class="mug-steam mug-steam-c" d="M4.6 -12.6 C2.4 -15.6 7 -17.6 4.6 -21.2"/></g></g></g>"#,
        r#"<g class="hn-held hn-held-apple" data-tell="apple"><g class="hn-held-move"><path class="hn-held-apple-body" d="M0 -6 C3 -8.6 8.6 -6.6 8.4 -0.6 C8.2 4.6 4.6 8 0 6.6 C-4.6 8 -8.2 4.6 -8.4 -0.6 C-8.6 -6.6 -3 -8.6 0 -6 Z"/><path class="hn-held-apple-bite" d="M8.4 -3.4 A3.4 3.4 0 0 0 8.2 3.2 L11 3 V-3.6 Z"/><path class="hn-stick" d="M0 -6 C0 -8.6 1 -10 2 -11"/><path class="hn-leaf" d="M1 -9 C4 -12 7 -11 8 -9 C5 -7.6 3 -8 1 -9 Z"/><path class="hn-shine" d="M-5.4 -2.6 q0.4 -2.4 2.4 -3.2"/></g></g>"#,
        r#"<g class="hn-held hn-held-letter" data-tell="letter"><g class="hn-held-move"><rect class="hn-held-paper" x="-11" y="-7.6" width="22" height="15.2" rx="1.6"/><path class="hn-held-fold" d="M-11 -7.6 L0 1.6 L11 -7.6"/><path class="mug-heart" d="M0 4.6 C-3.4 2 -1.4 -0.6 0 1 C1.4 -0.6 3.4 2 0 4.6 Z"/></g></g>"#,
    )
}

// ─── Feasts ──────────────────────────────────────────────────────────────────────────────────────────────────────────

/// Where a symbol goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// On the ground to his left; drawn standing on (0, 0).
    Ground,
    /// In the sky; drawn around (0, 0).
    Sky,
    /// All over the sky (fireworks, streamers, colours); drawn in the frame's own units.
    Everywhere,
}

pub fn place(symbol: Symbol) -> Place {
    match symbol {
        Symbol::Fireworks | Symbol::Streamers | Symbol::Colours | Symbol::OrangeBunting => Place::Everywhere,
        Symbol::Star | Symbol::RedLantern | Symbol::CrescentLantern | Symbol::CrescentStar | Symbol::Dove => Place::Sky,
        _ => Place::Ground,
    }
}

fn candle(x: f64, top: f64, height: f64, burning: bool, class: &str) -> String {
    let flame = if burning { format!(r#"<path class="hn-flame" d="M{x} {} C{} {} {} {} {x} {} C{} {} {} {} {x} {} Z"/><path class="hn-flame-heart" d="M{x} {} C{} {} {} {} {x} {} Z"/>"#, top - 6.4, x + 2.0, top - 3.6, x + 1.6, top - 1.0, top - 0.8, x - 1.6, top - 1.0, x - 2.0, top - 3.6, top - 6.4, top - 3.8, x + 0.9, top - 2.4, x - 0.9, top - 2.4, top - 1.2) } else { String::new() };
    format!(r#"<rect class="{class}" x="{}" y="{top}" width="2.4" height="{height}" rx="0.6"/><path class="hn-wick" d="M{x} {top} v-1.2"/>{flame}"#, x - 1.2)
}

fn menorah(burning: u32) -> String {
    // nine arms; the servant candle in the middle stands higher. The candles are set from the right, the newest lit first.
    let mut all = String::from(r#"<path class="hn-gold-line" d="M0 0 V-20 M-16 -20 C-16 -8 16 -8 16 -20 M-12 -20 C-12 -11 12 -11 12 -20 M-8 -20 C-8 -14 8 -14 8 -20 M-4 -20 C-4 -17 4 -17 4 -20"/><path class="hn-gold" d="M-7 0 H7 L5 -2.4 H-5 Z M-3 -2.4 H3 V-4 H-3 Z"/>"#);
    for arm in 0..8u32 {
        let x = [16.0, 12.0, 8.0, 4.0, -4.0, -8.0, -12.0, -16.0][arm as usize];
        all += &candle(x, -27.0, 7.0, arm < burning, "hn-candle-blue");
    }
    all += &candle(0.0, -31.0, 8.0, burning > 0, "hn-candle-white");
    format!(r#"<g class="hn-symbol hn-menorah">{all}</g>"#)
}

fn wreath(burning: u32) -> String {
    let mut all = String::from(r#"<ellipse class="hn-fir" cy="-3.4" rx="17" ry="5.4"/><path class="hn-fir-line" d="M-15 -3 q2 -3 4 0 q2 -3 4 0 q2 -3 4 0 q2 -3 4 0 q2 -3 4 0 q2 -3 4 0 q2 -3 4 0 M-13 0 q2 -2.6 4 0 q2 -2.6 4 0 q2 -2.6 4 0 q2 -2.6 4 0 q2 -2.6 4 0 q2 -2.6 4 0"/><circle class="hn-berry" cx="-10" cy="-1" r="1.2"/><circle class="hn-berry" cx="6" cy="0.4" r="1.2"/><circle class="hn-berry" cx="13" cy="-4.4" r="1.1"/>"#);
    for (index, x) in [-11.0, -4.0, 4.0, 11.0].iter().enumerate() {
        all += &candle(*x, -16.0 + f64::from(index as u32 % 2), 11.0, (index as u32) < burning, "hn-candle-red");
    }
    format!(r#"<g class="hn-symbol hn-wreath">{all}</g>"#)
}

/// A feast's symbol, drawn for its place.
pub fn symbol(symbol: Symbol) -> String {
    let inner = match symbol {
        Symbol::Menorah(burning) => return menorah(burning),
        Symbol::Wreath(burning) => return wreath(burning),
        Symbol::Fireworks => {
            let burst = |x: f64, y: f64, size: f64, class: &str, delay: u32| format!(r#"<g class="hn-burst {class}" style="animation-delay:{delay}ms" transform="translate({x} {y})"><g transform="scale({size})"><path d="M0 -4 V-12 M0 4 V12 M-4 0 H-12 M4 0 H12 M-2.8 -2.8 L-8.4 -8.4 M2.8 -2.8 L8.4 -8.4 M-2.8 2.8 L-8.4 8.4 M2.8 2.8 L8.4 8.4"/><circle r="1.6"/></g></g>"#);
            format!("{}{}{}{}", burst(34.0, 26.0, 1.0, "hn-burst-gold", 0), burst(164.0, 20.0, 1.2, "hn-burst-pink", 900), burst(22.0, 62.0, 0.7, "hn-burst-blue", 1700), burst(180.0, 58.0, 0.8, "hn-burst-green", 2500))
        }
        Symbol::OrangeBunting => bunting(),
        Symbol::Hemp => hemp(),
        Symbol::Streamers => r##"<path class="hn-streamer" stroke="#ff8fab" d="M10 -4 C16 8 4 16 12 28 C18 38 8 44 14 54"/><path class="hn-streamer" stroke="#8ad1ff" d="M186 -4 C178 8 192 18 184 30 C178 40 190 46 184 58"/><path class="hn-streamer" stroke="#ffd166" d="M40 -6 C46 2 36 8 42 18"/><path class="hn-streamer" stroke="#5ad8c2" d="M160 -6 C154 4 164 10 158 20"/><g class="hn-confetti-rain"><rect x="22" y="20" width="4" height="6" rx="1" fill="#ffd166"/><rect x="60" y="6" width="4" height="6" rx="1" fill="#b48cff"/><rect x="140" y="10" width="4" height="6" rx="1" fill="#ff8fab"/><rect x="172" y="30" width="4" height="6" rx="1" fill="#5ad8c2"/><circle cx="30" cy="48" r="2.2" fill="#8ad1ff"/><circle cx="168" cy="50" r="2.2" fill="#ffd166"/></g>"##.to_string(),
        Symbol::Colours => r##"<g class="hn-colours"><circle fill="#ff5fa2" cx="24" cy="34" r="11"/><circle fill="#ffd23f" cx="40" cy="20" r="8"/><circle fill="#3ec1ff" cx="176" cy="30" r="12"/><circle fill="#7be05a" cx="160" cy="16" r="7"/><circle fill="#b06bff" cx="186" cy="62" r="8"/><circle fill="#ff8a3d" cx="14" cy="66" r="7"/><circle fill="#ff5fa2" cx="150" cy="150" r="6"/><circle fill="#3ec1ff" cx="50" cy="152" r="6"/><circle fill="#ffd23f" cx="176" cy="156" r="5"/><circle fill="#7be05a" cx="24" cy="158" r="5"/></g>"##.to_string(),
        Symbol::Star => r#"<g class="hn-big-star"><path class="hn-star-tail" d="M-4 4 C-14 10 -22 18 -26 28 M0 6 C-6 14 -10 22 -11 32"/><path class="hn-gold" d="M0 -11 L2.8 -3.4 L11 -3.4 L4.4 1.6 L7 9.4 L0 4.6 L-7 9.4 L-4.4 1.6 L-11 -3.4 L-2.8 -3.4 Z"/></g>"#.to_string(),
        Symbol::RedLantern => r#"<g class="hn-hanging"><path class="hn-string" d="M0 -22 V-11"/><rect class="hn-gold" x="-4" y="-12" width="8" height="2.4" rx="0.8"/><ellipse class="hn-lantern-red" rx="9.4" ry="8.6"/><path class="hn-lantern-rib" d="M-4.6 -7.4 C-7 -3 -7 3 -4.6 7.4 M0 -8.6 V8.6 M4.6 -7.4 C7 -3 7 3 4.6 7.4"/><rect class="hn-gold" x="-4" y="8" width="8" height="2.4" rx="0.8"/><path class="hn-tassel" d="M-2 10.4 V17 M0 10.4 V19 M2 10.4 V17"/></g>"#.to_string(),
        Symbol::CrescentLantern => r#"<path class="hn-crescent" d="M-10 -12 A12 12 0 1 0 2 8 A9.4 9.4 0 1 1 -10 -12 Z"/><g transform="translate(13 4)"><g class="hn-hanging"><path class="hn-string" d="M0 -16 V-8"/><path class="hn-gold" d="M-3 -8 H3 L4.4 -5.4 H-4.4 Z"/><path class="hn-fanous" d="M-4.4 -5.4 H4.4 L5.6 4.6 H-5.6 Z"/><path class="hn-fanous-light" d="M-2.6 -3.6 H2.6 L3.4 3 H-3.4 Z"/><path class="hn-gold-line" d="M0 -5.4 V4.6 M-5 -0.4 H5"/><path class="hn-gold" d="M-5.6 4.6 H5.6 L4 7.4 H-4 Z"/></g></g>"#.to_string(),
        Symbol::CrescentStar => r#"<path class="hn-crescent" d="M-8 -13 A13 13 0 1 0 5 9 A10.2 10.2 0 1 1 -8 -13 Z"/><g transform="translate(8 -4)"><path class="hn-gold hn-twinkle" d="M0 -5.6 L1.5 -1.8 L5.6 -1.8 L2.3 0.8 L3.5 4.8 L0 2.4 L-3.5 4.8 L-2.3 0.8 L-5.6 -1.8 L-1.5 -1.8 Z"/></g>"#.to_string(),
        Symbol::Dove => r#"<g class="hn-dove"><path class="hn-white" d="M-12 2 C-8 -2 -2 -3 3 -1 C6 -5 10 -5 12 -2 L15 -1 L12 0.6 C11 5 5 8 -2 7 C-6 6.6 -9 5 -12 2 Z"/><path class="hn-white hn-dove-wing" d="M-3 -1 C-6 -9 -2 -15 6 -16 C5 -10 4 -5 3 -1 Z"/><path class="hn-white" d="M-12 2 L-19 0 L-17 4 L-20 7 L-11 5 Z"/><circle class="hn-eye-dot" cx="10" cy="-2" r="0.7"/><path class="hn-olive" d="M14 0 C17 1 19 3 20 6 M17 1.6 l2.6 -1.4 M18.6 3.6 l2.8 -0.6"/></g>"#.to_string(),
        Symbol::Mooncakes => {
            let cake = |x: f64, y: f64| format!(r#"<g transform="translate({x} {y})"><rect class="hn-cake" x="-5.6" y="-7" width="11.2" height="7" rx="2.6"/><path class="hn-cake-line" d="M-3 -3.5 a3 2.2 0 1 1 6 0 a3 2.2 0 1 1 -6 0 M0 -5.7 v4.4 M-3 -3.5 h6"/></g>"#);
            format!(r#"<path class="hn-saucer" d="M-17 0 H17 L13 -3 H-13 Z"/>{}{}{}<path class="hn-teacup" d="M15 -9 h8 c0 5 -2 6.4 -4 6.4 c-2 0 -4 -1.4 -4 -6.4 Z"/><path class="hn-pie-steam" d="M17.6 -11 q1.6 -2 0 -4.4 M20.6 -11 q1.6 -2 0 -4.4"/>"#, cake(-7.0, -3.0), cake(5.4, -3.0), cake(-0.8, -10.0))
        }
        Symbol::Ofrenda => {
            // a table of three steps under an arch of marigolds and a line of cut-paper flags: the photos of those he
            // misses at the top, a sugar skull and the bread of the day in the middle, the harvest at the bottom
            let flag = |x: f64, y: f64, colour: &str| format!(r#"<g transform="translate({x} {y})"><path fill="{colour}" d="M-3.6 0 H3.6 V6 L2.4 7.4 L1.2 6 L0 7.4 L-1.2 6 L-2.4 7.4 L-3.6 6 Z"/><circle class="hn-cut" cy="2.8" r="1.1"/><path class="hn-cut-line" d="M-2.2 1.1 h0.1 M2.2 1.1 h0.1 M-2.2 4.6 h0.1 M2.2 4.6 h0.1"/></g>"#);
            let photo = |x: f64, y: f64, coat: &str, mane: &str| {
                format!(
                    r#"<g transform="translate({x} {y})"><rect class="hn-frame" x="-4.8" y="-6.2" width="9.6" height="11.4" rx="0.9"/><rect class="hn-photo" x="-3.5" y="-4.9" width="7" height="8.8"/><path fill="{mane}" d="M-2.7 -0.8 C-3.1 -4 2.1 -5 2.9 -1.8 L2.5 2.4 H-2.5 Z"/><path fill="{coat}" d="M-1.9 -1.4 C-1.9 -3.5 1.9 -3.5 1.9 -1.4 C1.9 1.2 1 2.8 0 3 C-1 2.8 -1.9 1.2 -1.9 -1.4 Z"/><path class="hn-photo-horn" d="M-0.6 -2.9 L0.6 -2.9 L0 -5 Z"/><circle class="hn-coal" cx="-0.8" cy="-1" r="0.36"/><circle class="hn-coal" cx="0.8" cy="-1" r="0.36"/></g>"#
                )
            };
            let marigold = |x: f64, y: f64, size: f64| format!(r#"<g transform="translate({x:.1} {y:.1}) scale({size})"><circle class="hn-marigold" r="2.7"/><circle class="hn-marigold-heart" r="1.3"/></g>"#);
            let arch = (0..11).fold(String::new(), |all, index| {
                let turn = std::f64::consts::PI * f64::from(index) / 10.0;
                all + &marigold(-15.5 * turn.cos(), -43.0 - 16.0 * turn.sin(), 0.9)
            });
            let flags = [(-18.0, "#ff5fa2"), (-9.0, "#ffd23f"), (0.0, "#3ec1ff"), (9.0, "#7be05a"), (18.0, "#b06bff")].iter().fold(String::new(), |all, (x, colour)| all + &flag(*x, -68.6 + 4.6 * (1.0 - (x / 25.0) * (x / 25.0)), colour));
            format!(
                r##"<g class="hn-lit"><path class="hn-string" d="M-25 -69 Q0 -59.6 25 -69"/>{flags}{arch}<rect class="hn-cloth-purple" x="-12" y="-43" width="24" height="12"/><rect class="hn-cloth-orange" x="-17" y="-31" width="34" height="14"/><rect class="hn-cloth-pink" x="-22" y="-17" width="44" height="17"/><path class="hn-trim" d="M-12 -40.4 H12 M-17 -28.4 H17 M-22 -14.4 H22"/>{}{}{}<g transform="translate(-9 -35)"><path class="hn-skull" d="M-3.6 -1 C-3.6 -6 3.6 -6 3.6 -1 C3.6 0.6 2.6 1.4 2.2 1.6 V3.6 H-2.2 V1.6 C-2.6 1.4 -3.6 0.6 -3.6 -1 Z"/><circle class="hn-coal" cx="-1.5" cy="-1.4" r="1"/><circle class="hn-coal" cx="1.5" cy="-1.4" r="1"/><path class="hn-skull-line" d="M-1.2 2 v1.6 M0 2 v1.6 M1.2 2 v1.6"/><circle fill="#ff5fa2" cy="-4" r="0.7"/></g><g transform="translate(7 -34.4)"><ellipse class="hn-bread" rx="5.6" ry="3.5"/><path class="hn-bread-line" d="M-4.6 0 Q0 -4.4 4.6 0 M0 -3.4 V3"/><circle class="hn-bread" cy="-3.2" r="1.3"/></g>{}{}{}<g transform="translate(-15 -20) rotate(-24)"><ellipse class="hn-corn" rx="5.4" ry="2.3"/><path class="hn-corn-line" d="M-3.6 -1.6 v3.2 M-1.2 -2.2 v4.4 M1.2 -2.2 v4.4 M3.6 -1.6 v3.2"/><path class="hn-leaf" d="M-5.4 0 C-9 -2.6 -10.6 -1 -11 1.4 C-8.6 2 -7 1.2 -5.4 0 Z"/></g><circle fill="#ff8a3d" cx="-5" cy="-20.2" r="3.2"/><circle class="hn-apple-red" cx="1.8" cy="-20.2" r="3.2"/><circle fill="#ffd23f" cx="-1.6" cy="-24.6" r="2.8"/><g transform="translate(13.6 -21)"><ellipse fill="#ff9f43" rx="5" ry="3.8"/><path class="hn-bread-line" d="M-2 -3.4 C-3.4 -1 -3.4 1 -2 3.4 M2 -3.4 C3.4 -1 3.4 1 2 3.4"/><path class="hn-stem hn-thick" d="M0 -3.8 q0.6 -2 2 -2.4"/></g><path class="hn-atole" d="M-3 -6 H3 L2.4 -1 H-2.4 Z"/>{}{}{}{}<path class="hn-petal-trail" d="M26 0.6 h0.1 M30 1.6 h0.1 M34.4 0.4 h0.1 M39 1.4 h0.1 M43.6 0.8 h0.1 M48 1.8 h0.1"/></g>"##,
                photo(-6.0, -49.0, "#e9e4f5", "#b9b3cf"),
                photo(6.0, -49.0, "#c79a6b", "#7a4a2a"),
                candle(0.0, -50.0, 7.0, true, "hn-candle-white"),
                candle(-15.0, -37.0, 6.0, true, "hn-candle-white"),
                candle(15.0, -37.0, 6.0, true, "hn-candle-white"),
                candle(20.0, -23.0, 6.0, true, "hn-candle-white"),
                marigold(-24.0, -2.4, 1.1),
                marigold(24.0, -2.4, 1.1),
                marigold(-19.4, -1.6, 0.9),
                marigold(8.0, -2.0, 0.9)
            )
        }
        Symbol::Mask => r##"<path class="hn-stick" d="M12 -20 L18 0"/><path class="hn-mask" d="M-13 -24 C-8 -29 -3 -26 0 -23 C3 -26 8 -29 13 -24 C15 -18 11 -12 6 -12 C3 -12 1.6 -15 0 -16 C-1.6 -15 -3 -12 -6 -12 C-11 -12 -15 -18 -13 -24 Z"/><path class="hn-mask-eye" d="M-9.6 -21 C-7.6 -23 -4.6 -22 -3.4 -20 C-5 -18 -8 -18 -9.6 -21 Z M9.6 -21 C7.6 -23 4.6 -22 3.4 -20 C5 -18 8 -18 9.6 -21 Z"/><path class="hn-feather" stroke="#ff8fab" d="M-12 -25 C-14 -31 -12 -36 -8 -38"/><path class="hn-feather" stroke="#ffd166" d="M-9 -27 C-9 -33 -6 -37 -2 -39"/><path class="hn-feather" stroke="#8ad1ff" d="M-6 -27 C-4 -32 0 -35 4 -36"/>"##.to_string(),
        Symbol::Pie => r#"<path class="hn-pie-tin" d="M-15 -6 H15 L11 0 H-11 Z"/><path class="hn-pie-crust" d="M-16 -6 C-14 -15 14 -15 16 -6 C12 -4.4 -12 -4.4 -16 -6 Z"/><path class="hn-pie-rim" d="M-16 -6 q2 -2.4 4 0 q2 -2.4 4 0 q2 -2.4 4 0 q2 -2.4 4 0 q2 -2.4 4 0 q2 -2.4 4 0 q2 -2.4 4 0 q2 -2.4 4 0"/><path class="hn-pie-sign" d="M-5 -11.6 H5 M-2.4 -11.6 C-2.4 -9 -3 -8 -4 -7.4 M2.2 -11.6 V-8.4 C2.2 -7.6 3 -7.2 4 -7.6"/><path class="hn-pie-steam" d="M-6 -17 q2 -2.4 0 -5 M0 -18 q2 -2.4 0 -5 M6 -17 q2 -2.4 0 -5"/>"#.to_string(),
        Symbol::Shamrock => r#"<path class="hn-stem hn-thick" d="M0 0 C1 -5 0 -9 0 -12"/><g transform="translate(0 -15)"><path class="hn-clover" d="M0 0 C-5 -2 -6 -9 0 -8.4 C6 -9 5 -2 0 0 Z"/><path class="hn-clover" transform="rotate(120)" d="M0 0 C-5 -2 -6 -9 0 -8.4 C6 -9 5 -2 0 0 Z"/><path class="hn-clover" transform="rotate(240)" d="M0 0 C-5 -2 -6 -9 0 -8.4 C6 -9 5 -2 0 0 Z"/></g>"#.to_string(),
        Symbol::Sprouts => r##"<path class="hn-sprout" d="M-9 -8 C-10 -14 -9 -18 -11 -22 M-6 -8 C-6 -15 -7 -19 -6 -24 M-3 -8 C-3 -16 -2 -20 -3 -25 M0 -8 C0 -16 1 -21 0 -26 M3 -8 C3 -16 2 -20 3 -25 M6 -8 C6 -15 7 -19 6 -24 M9 -8 C10 -14 9 -18 11 -22"/><path class="hn-ribbon" d="M-10 -14 C-4 -12 4 -12 10 -14 L10 -11.6 C4 -9.6 -4 -9.6 -10 -11.6 Z M-1 -12 l-3 5 l3 -1.6 l3 1.6 Z"/><path class="hn-bowl" d="M-13 -8 H13 C12 -2 8 0 0 0 C-8 0 -12 -2 -13 -8 Z"/><circle fill="#ff8a3d" cx="19" cy="-3" r="3"/><circle fill="#e8436f" cx="-19" cy="-2.4" r="2.6"/>"##.to_string(),
        Symbol::Matzah => r#"<g transform="rotate(-8)"><rect class="hn-matzah" x="-12" y="-22" width="22" height="20" rx="1.6"/><path class="hn-matzah-line" d="M-12 -17 H10 M-12 -12 H10 M-12 -7 H10"/><path class="hn-matzah-dot" d="M-8 -19.6 h0.1 M-3 -19.6 h0.1 M2 -19.6 h0.1 M7 -19.6 h0.1 M-6 -14.6 h0.1 M-1 -14.6 h0.1 M4 -14.6 h0.1 M-8 -9.6 h0.1 M-3 -9.6 h0.1 M2 -9.6 h0.1 M7 -9.6 h0.1 M-6 -4.6 h0.1 M-1 -4.6 h0.1 M4 -4.6 h0.1"/></g><path class="hn-cup-wine" d="M10 -14 H20 C20 -8 18 -6 15 -6 C12 -6 10 -8 10 -14 Z"/><path class="hn-gold-line" d="M15 -6 V-1 M11.6 0 H18.4"/>"#.to_string(),
        Symbol::Crown => r##"<path class="hn-cushion" d="M-14 -3 C-14 -8 14 -8 14 -3 C14 1 -14 1 -14 -3 Z"/><path class="hn-gold" d="M-10 -8 L-12 -22 L-6 -15 L0 -25 L6 -15 L12 -22 L10 -8 Z"/><path class="hn-gold-dark" d="M-10 -8 H10 V-11 H-10 Z"/><circle fill="#ff8fab" cy="-12.6" r="1.8"/><circle fill="#8ad1ff" cx="-6" cy="-12" r="1.3"/><circle fill="#5ad8c2" cx="6" cy="-12" r="1.3"/><circle class="hn-gold" cx="-12" cy="-22.6" r="1.4"/><circle class="hn-gold" cy="-25.6" r="1.6"/><circle class="hn-gold" cx="12" cy="-22.6" r="1.4"/>"##.to_string(),
        Symbol::Wheat => {
            let ear = |x: f64, lean: f64| format!(r#"<g transform="translate({x} 0) rotate({lean})"><path class="hn-straw" d="M0 0 V-22"/><path class="hn-grain" d="M0 -22 l-2.4 -3 l2.4 -1.4 l2.4 1.4 Z M0 -26 l-2.4 -3 l2.4 -1.4 l2.4 1.4 Z M0 -30 l-2.2 -3 l2.2 -1.6 l2.2 1.6 Z M0 -34 l-1.6 -3.4 l1.6 -1 l1.6 1 Z"/><path class="hn-awn" d="M-2.4 -25 l-2.4 -4 M2.4 -25 l2.4 -4 M-2.4 -29 l-2.4 -4 M2.4 -29 l2.4 -4 M0 -38 v-4"/></g>"#);
            format!(r#"{}{}{}{}{}<path class="hn-ribbon" d="M-5 -12 H5 V-9 H-5 Z M3 -9 l3 5 l-4 -1.4 Z"/>"#, ear(-4.0, -16.0), ear(-2.0, -7.0), ear(0.0, 0.0), ear(2.0, 8.0), ear(4.0, 17.0))
        }
        Symbol::Globe => r#"<path class="hn-stand" d="M-7 0 H7 M0 0 V-4 M-11 -15 A11.6 11.6 0 0 0 11 -15"/><circle class="hn-sea" cy="-15" r="10"/><path class="hn-land" d="M-6 -22 C-2 -24 2 -22 1 -19 C0 -16 -4 -17 -5 -14 C-6 -12 -9 -13 -9 -16 C-9 -19 -8 -21 -6 -22 Z M3 -14 C6 -15 9 -13 8 -10 C7 -7 4 -6 2 -8 C1 -10 1 -13 3 -14 Z M-3 -9 C-1 -9 0 -7 -1 -5.6 C-3 -5 -5 -6 -4.4 -8 Z"/><path class="hn-heart-small" d="M12 -24 C9 -27 11 -30 12.6 -27.6 C14 -30 16.6 -27 12 -24 Z"/>"#.to_string(),
        Symbol::Maypole => r##"<path class="hn-pole" d="M0 0 V-46"/><ellipse class="hn-fir" cy="-38" rx="9" ry="2.6"/><ellipse class="hn-fir" cy="-30" rx="6.4" ry="2"/><path class="hn-may-ribbon" stroke="#ff8fab" d="M0 -44 C-10 -36 -14 -24 -16 -10"/><path class="hn-may-ribbon" stroke="#ffd166" d="M0 -44 C-5 -34 -7 -22 -7 -8"/><path class="hn-may-ribbon" stroke="#8ad1ff" d="M0 -44 C6 -34 8 -22 8 -8"/><path class="hn-may-ribbon" stroke="#5ad8c2" d="M0 -44 C10 -36 15 -24 17 -10"/><circle class="hn-gold" cy="-47" r="2"/>"##.to_string(),
        Symbol::Lotus => r#"<ellipse class="hn-pond" cy="-1.6" rx="19" ry="4"/><path class="hn-pad" d="M-17 -3 C-17 -6 -8 -6.6 -6 -4 L-10 -3 L-6 -1.6 C-9 0 -17 0 -17 -3 Z"/><path class="hn-lotus-back" d="M0 -3 C-12 -6 -15 -13 -14 -17 C-8 -15 -3 -10 0 -3 Z M0 -3 C12 -6 15 -13 14 -17 C8 -15 3 -10 0 -3 Z"/><path class="hn-lotus" d="M0 -3 C-8 -8 -8 -17 -6 -21 C-2 -17 0 -10 0 -3 Z M0 -3 C8 -8 8 -17 6 -21 C2 -17 0 -10 0 -3 Z"/><path class="hn-lotus-front" d="M0 -3 C-4.4 -9 -3 -19 0 -24 C3 -19 4.4 -9 0 -3 Z"/><circle class="hn-gold" cy="-6" r="1.6"/>"#.to_string(),
        Symbol::Bouquet => format!(
            r#"<path class="hn-stem" d="M-2 -8 L-7 -20 M0 -8 L0 -24 M2 -8 L8 -19"/><path class="hn-wrap" d="M-8 -14 L8 -14 L3 0 H-3 Z"/><path class="hn-ribbon" d="M-4 -6 H4 V-4 H-4 Z"/>{}{}{}<path class="hn-heart-small" d="M0 -31 C-3 -34 -1 -37 0.6 -34.6 C2 -37 4.6 -34 0 -31 Z"/>"#,
            rose_head(-7.4, -21.0, 0.8, "hn-rose"),
            rose_head(0.0, -25.0, 0.8, "hn-rose-light"),
            rose_head(8.0, -20.0, 0.8, "hn-rose")
        ),
        Symbol::Hive => r#"<path class="hn-hive" d="M-12 0 C-14 -6 -12 -10 -10 -12 C-11 -16 -8 -19 -6 -20 C-6 -24 -2 -27 0 -27 C2 -27 6 -24 6 -20 C8 -19 11 -16 10 -12 C12 -10 14 -6 12 0 Z"/><path class="hn-hive-line" d="M-12.6 -6 H12.6 M-10.6 -12 H10.6 M-6.6 -20 H6.6"/><path class="hn-hive-door" d="M-3 0 V-4 C-3 -7 3 -7 3 -4 V0 Z"/>"#.to_string(),
        Symbol::AppleHoney => r#"<path class="hn-honey-pot" d="M4 -15 H18 C20 -9 20 -4 17 0 H5 C2 -4 2 -9 4 -15 Z"/><path class="hn-honey" d="M3.4 -16.6 H18.6 V-14 C16 -12.6 15.6 -10 14 -10 C12.4 -10 12.6 -12.6 10 -12.6 C8 -12.6 8 -11 6.4 -11 C5 -11 4.6 -13 3.4 -14 Z"/><path class="hn-stick" d="M12 -17 L17 -29"/><path class="hn-dipper" d="M15.4 -27.6 l3.4 1.4 M14.8 -25.8 l3.4 1.4 M16 -29.4 l3.4 1.4"/><circle class="hn-apple-red" cx="-9" cy="-7" r="7.4"/><path class="hn-apple-dent" d="M-11 -13.6 Q-9 -12 -7 -13.6"/><path class="hn-stick" d="M-9 -13 C-9 -15.6 -8 -17 -7 -18"/><path class="hn-leaf" d="M-8 -16 C-5 -19 -2 -18 -1 -16 C-4 -14.6 -6 -15 -8 -16 Z"/>"#.to_string(),
        Symbol::Lulav => r#"<path class="hn-palm" d="M0 0 C-1 -14 -1 -30 0 -44 C1 -30 1 -14 0 0 Z"/><path class="hn-palm-line" d="M0 -2 V-42"/><path class="hn-myrtle" d="M-2 -4 C-6 -12 -7 -22 -6 -30 M-6 -30 l-2.6 2 M-6.4 -25 l-2.8 1.6 M-6 -20 l-2.8 1.4 M-5 -15 l-2.8 1 M-6 -30 l2 2.4 M-6.4 -25 l2.2 2 M-6 -20 l2.4 1.6"/><path class="hn-willow" d="M2 -4 C6 -12 7 -20 6 -27 M6 -27 l2.8 3 M6.6 -22 l3 2.4 M6.2 -17 l3 2 M5 -12 l2.8 1.6"/><path class="hn-ribbon" d="M-3 -6 H3 V-3.6 H-3 Z"/><ellipse class="hn-etrog" cx="14" cy="-5.4" rx="5" ry="6" transform="rotate(20 14 -5.4)"/><path class="hn-stick" d="M12 -11 l-0.8 -2.4"/>"#.to_string(),
        Symbol::Mug => r#"<path class="hn-saucer" d="M-14 0 H14 L11 -2.4 H-11 Z"/><path class="mug-handle" d="M9 -15 C17 -16 17 -5 9 -6"/><path class="mug-body" d="M-10 -20 H10 L8.6 -4.6 C8.4 -3 7 -2.4 5 -2.4 H-5 C-7 -2.4 -8.4 -3 -8.6 -4.6 Z"/><ellipse class="mug-coffee" cy="-20" rx="10" ry="2.4"/><path class="mug-heart" d="M0 -8 C-4.4 -11.6 -1.8 -15 0 -12.8 C1.8 -15 4.4 -11.6 0 -8 Z"/><path class="mug-steam mug-steam-a" d="M-4.6 -24 C-7 -27 -2.4 -29 -4.6 -32.6"/><path class="mug-steam mug-steam-b" d="M0 -25 C-2.4 -28.6 2.4 -31 0 -35"/><path class="mug-steam mug-steam-c" d="M4.6 -24 C2.4 -27 7 -29 4.6 -32.6"/>"#.to_string(),
        Symbol::Basket => r##"<circle class="hn-apple-red" cx="-6" cy="-15" r="5"/><circle fill="#ffb347" cx="4" cy="-16" r="5.6"/><path fill="#ff8a3d" d="M9 -12 l10 -3 l-9 6 Z"/><circle fill="#8e5bd6" cx="-12" cy="-12" r="2"/><circle fill="#8e5bd6" cx="-14.4" cy="-13.6" r="2"/><circle fill="#8e5bd6" cx="-13" cy="-15.6" r="2"/><path class="hn-leaf" d="M3 -21 C5 -24 8 -24 9 -22 C7 -20.6 5 -20.6 3 -21 Z"/><path class="hn-basket" d="M-15 -12 H15 L11 0 H-11 Z"/><path class="hn-basket-line" d="M-14 -8 H14 M-12.6 -4 H12.6 M-8 -12 L-6 0 M0 -12 V0 M8 -12 L6 0"/><path class="hn-basket-handle" d="M-13 -12 C-12 -30 12 -30 13 -12"/>"##.to_string(),
        Symbol::Diyas => {
            let lamp = |x: f64, size: f64| format!(r#"<g transform="translate({x} 0) scale({size})"><path class="hn-flame" d="M0 -14 C3 -10.4 2.4 -7 0 -6.4 C-2.4 -7 -3 -10.4 0 -14 Z"/><path class="hn-flame-heart" d="M0 -10.6 C1.2 -9 1 -7.4 0 -7 C-1 -7.4 -1.2 -9 0 -10.6 Z"/><path class="hn-clay" d="M-8 -6 C-4 -4.4 4 -4.4 8 -6 L10.4 -6.6 C9 -1.6 5 0 0 0 C-5 0 -7.6 -2 -8 -6 Z"/><path class="hn-clay-line" d="M-6.6 -3.4 Q0 -0.6 7.4 -3.6"/></g>"#);
            format!(r#"<g class="hn-diyas">{}{}{}</g>"#, lamp(-13.0, 0.8), lamp(0.0, 1.0), lamp(13.0, 0.8))
        }
        Symbol::PaperLantern => r#"<path class="hn-stick" d="M-14 0 L8 -40"/><path class="hn-string" d="M8 -40 V-33"/><g transform="translate(8 -22)"><g class="hn-hanging"><path class="hn-gold" d="M-5 -11 H5 V-8.6 H-5 Z"/><path class="hn-paper" d="M-7 -8.6 H7 C10 -3 10 4 7 9 H-7 C-10 4 -10 -3 -7 -8.6 Z"/><path class="hn-paper-line" d="M-3.4 -8.6 C-5 -3 -5 4 -3.4 9 M3.4 -8.6 C5 -3 5 4 3.4 9"/><circle class="hn-paper-light" r="3.6"/><path class="hn-gold" d="M-5 9 H5 V11.4 H-5 Z"/></g></g>"#.to_string(),
        Symbol::Boot => r##"<path class="hn-boot" d="M-8 -26 H5 L5 -9 C9 -9 14 -7 14 -2 V0 H-8 Z"/><path class="hn-boot-cuff" d="M-9.6 -29 H6.6 V-23.4 H-9.6 Z"/><path class="hn-boot-sole" d="M-8 0 H14"/><circle fill="#ffb347" cx="-4" cy="-31.4" r="3.6"/><path class="hn-leaf" d="M-4 -35 C-2 -37.6 1 -37 2 -35.4 C0 -34.4 -2 -34.4 -4 -35 Z"/><path class="hn-cane" d="M2 -29 V-38 C2 -42 8 -42 8 -38"/><path class="hn-fir-line" d="M-8.6 -30 l-3 -4 M-7 -30 l-1 -5.4"/>"##.to_string(),
        Symbol::Tree => r##"<path class="hn-trunk" d="M-2.4 0 H2.4 V-5 H-2.4 Z"/><path class="hn-fir" d="M0 -46 L10 -30 H5.6 L13 -18 H7.6 L16 -5 H-16 L-7.6 -18 H-13 L-5.6 -30 H-10 Z"/><path class="hn-garland" d="M-8 -28 Q0 -23 8 -28 M-11 -16 Q0 -10 11 -16"/><circle class="hn-ball-light" fill="#ff8fab" cx="-4" cy="-33" r="3.4"/><circle class="hn-ball-light" fill="#8ad1ff" cx="4" cy="-22" r="3.4"/><circle class="hn-ball-light" fill="#ffd166" cx="-7" cy="-11" r="3.4"/><circle class="hn-ball-light" fill="#ff8fab" cx="8" cy="-9" r="3.4"/><circle class="hn-ball-light" fill="#5ad8c2" cx="-1" cy="-15" r="2.9"/><circle fill="#ff8fab" cx="-4" cy="-33" r="1.6"/><circle fill="#8ad1ff" cx="4" cy="-22" r="1.6"/><circle fill="#ffd166" cx="-7" cy="-11" r="1.6"/><circle fill="#ff8fab" cx="8" cy="-9" r="1.6"/><circle fill="#5ad8c2" cx="-1" cy="-15" r="1.4"/><g transform="translate(0 -48)"><circle class="hn-tree-star-light" r="8.5"/><path class="hn-gold hn-tree-star hn-twinkle" d="M0 -5 L1.3 -1.6 L5 -1.6 L2 0.7 L3.1 4.3 L0 2.1 L-3.1 4.3 L-2 0.7 L-5 -1.6 L-1.3 -1.6 Z"/><circle class="hn-tree-star-heart" r="1.1"/></g><rect fill="#ff8fab" x="-19" y="-8" width="9" height="8" rx="1"/><path stroke="#fff3b0" stroke-width="1.2" d="M-14.5 -8 V0 M-19 -4 H-10"/><rect fill="#8ad1ff" x="11" y="-6" width="8" height="6" rx="1"/><path stroke="#ffffff" stroke-width="1.2" d="M15 -6 V0"/>"##.to_string(),
    };
    format!(r#"<g class="hn-symbol hn-symbol-{}">{inner}</g>"#, symbol_name(symbol))
}

/// A small hemp plant, standing on (0, 0): a straight stalk and three fans of narrow, pointed, saw-edged leaflets
/// (seven in the large fan, five in the two below).
fn hemp() -> String {
    // (one leaflet, pointing up from (0, 0), `long`: its edge in small teeth)
    let leaflet = |turn: f64, long: f64| {
        let wide = long * 0.13;
        let teeth = (1..6).fold(String::new(), |mut all, step| {
            let y = -long * f64::from(step) / 6.0;
            let out = wide * (1.0 - (f64::from(step) / 6.0 - 0.45).abs() * 1.4);
            let _ = write!(all, "L{:.2} {:.2} L{:.2} {:.2} ", out + 0.35, y + long / 24.0, out, y);
            all
        });
        let back = (1..6).rev().fold(String::new(), |mut all, step| {
            let y = -long * f64::from(step) / 6.0;
            let out = wide * (1.0 - (f64::from(step) / 6.0 - 0.45).abs() * 1.4);
            let _ = write!(all, "L{:.2} {:.2} L{:.2} {:.2} ", -out, y, -out - 0.35, y + long / 24.0);
            all
        });
        format!(r#"<g transform="rotate({turn})"><path class="hn-hemp" d="M0 0 {teeth}L0 {:.2} {back}Z"/><path class="hn-hemp-vein" d="M0 0 V{:.2}"/></g>"#, -long, -long * 0.9)
    };
    let fan = |x: f64, y: f64, lean: f64, size: f64, leaflets: &[(f64, f64)]| {
        let all = leaflets.iter().fold(String::new(), |all, (turn, long)| all + &leaflet(*turn, *long * size));
        format!(r#"<g transform="translate({x} {y}) rotate({lean})">{all}</g>"#)
    };
    let seven = [(-84.0, 4.6), (-56.0, 7.4), (-28.0, 9.4), (0.0, 10.6), (28.0, 9.4), (56.0, 7.4), (84.0, 4.6)];
    let five = [(-66.0, 5.0), (-33.0, 7.6), (0.0, 9.0), (33.0, 7.6), (66.0, 5.0)];
    format!(
        r#"<g class="hn-plant hn-hemp-plant"><path class="hn-stem hn-thick" d="M0 0 C0.6 -6 -0.4 -12 0 -19 M0 -8 C-2 -9.4 -4 -10.6 -6 -11.4 M0 -11 C2 -12.4 4.4 -13.4 6.4 -14"/>{}{}{}</g>"#,
        fan(-6.0, -11.4, -52.0, 0.8, &five),
        fan(6.4, -14.0, 54.0, 0.74, &five),
        fan(0.0, -19.0, 0.0, 1.0, &seven)
    )
}

/// A line of pennants across the sky above him, sagging between three points: orange, and every fourth one in the
/// red, white and blue of the Dutch flag.
fn bunting() -> String {
    // (the line as two curves; the pennants hang where the curves pass)
    let curve = |from: (f64, f64), over: (f64, f64), to: (f64, f64), t: f64| {
        let along = |a: f64, b: f64, c: f64| (1.0 - t) * (1.0 - t) * a + 2.0 * (1.0 - t) * t * b + t * t * c;
        (along(from.0, over.0, to.0), along(from.1, over.1, to.1))
    };
    let (left, middle, right) = ((-30.0, -62.0), (100.0, -50.0), (230.0, -62.0));
    let (sag_left, sag_right) = ((35.0, -34.0), (165.0, -34.0));
    let mut pennants = String::new();
    for index in 0..16 {
        let t = (f64::from(index % 8) + 0.5) / 8.0;
        let (x, y) = if index < 8 { curve(left, sag_left, middle, t) } else { curve(middle, sag_right, right, t) };
        let _ = if index % 4 == 2 {
            write!(pennants, r##"<g class="hn-pennant" transform="translate({x:.1} {y:.1})"><g class="hn-pennant-sway"><path fill="#ae1c28" d="M-4.6 0 H4.6 L3.07 4 H-3.07 Z"/><path fill="#ffffff" d="M-3.07 4 H3.07 L1.53 8 H-1.53 Z"/><path fill="#21468b" d="M-1.53 8 H1.53 L0 12 Z"/></g></g>"##)
        } else {
            write!(pennants, r#"<g class="hn-pennant" transform="translate({x:.1} {y:.1})"><g class="hn-pennant-sway"><path class="hn-pennant-orange" d="M-4.6 0 H4.6 L0 12 Z"/></g></g>"#)
        };
    }
    format!(
        r#"<path class="hn-bunting-line" d="M{} {} Q{} {} {} {} Q{} {} {} {}"/>{pennants}"#,
        left.0, left.1, sag_left.0, sag_left.1, middle.0, middle.1, sag_right.0, sag_right.1, right.0, right.1
    )
}

pub fn symbol_name(symbol: Symbol) -> &'static str {
    match symbol {
        Symbol::Fireworks => "fireworks",
        Symbol::Star => "star",
        Symbol::RedLantern => "red-lantern",
        Symbol::Streamers => "streamers",
        Symbol::OrangeBunting => "orange-bunting",
        Symbol::Hemp => "hemp",
        Symbol::Mask => "mask",
        Symbol::Colours => "colours",
        Symbol::Pie => "pie",
        Symbol::Shamrock => "shamrock",
        Symbol::Sprouts => "sprouts",
        Symbol::CrescentLantern => "crescent-lantern",
        Symbol::CrescentStar => "crescent-star",
        Symbol::Matzah => "matzah",
        Symbol::Crown => "crown",
        Symbol::Wheat => "wheat",
        Symbol::Globe => "globe",
        Symbol::Maypole => "maypole",
        Symbol::Lotus => "lotus",
        Symbol::Bouquet => "bouquet",
        Symbol::Hive => "hive",
        Symbol::Dove => "dove",
        Symbol::AppleHoney => "apple-honey",
        Symbol::Lulav => "lulav",
        Symbol::Mug => "mug",
        Symbol::Basket => "basket",
        Symbol::Mooncakes => "mooncakes",
        Symbol::Ofrenda => "ofrenda",
        Symbol::Diyas => "diyas",
        Symbol::PaperLantern => "paper-lantern",
        Symbol::Wreath(_) => "wreath",
        Symbol::Boot => "boot",
        Symbol::Menorah(_) => "menorah",
        Symbol::Tree => "tree",
    }
}

// ─── What he can tell about ──────────────────────────────────────────────────────────────────────────────────────────

/// Marks a drawing as something he tells about when it is clicked (nature.rs: `under` and `tell`). `thing` names his
/// lines: `tell.<thing>` in texts.rs. `room` above 0 adds an unseen disc of that radius around (0, 0), so that a small
/// thing (a bee, a firefly) is not that hard to hit.
pub fn telling(thing: &str, room: f64, inner: &str) -> String {
    let hit = if room > 0.0 { format!(r#"<circle class="hn-hit" r="{room}"/>"#) } else { String::new() };
    format!(r#"<g data-tell="{thing}">{hit}{inner}</g>"#)
}

/// What his lines call a plant (green and red tomatoes are one plant; blossom and cherries one tree).
pub fn plant_thing(plant: Plant) -> &'static str {
    match plant {
        Plant::Snowdrop => "snowdrop",
        Plant::Crocus => "crocus",
        Plant::Narcissus => "narcissus",
        Plant::Tulip => "tulip",
        Plant::BearGarlic => "bearGarlic",
        Plant::Comfrey => "comfrey",
        Plant::Rose => "rose",
        Plant::Foxglove => "foxglove",
        Plant::Hydrangea => "hydrangea",
        Plant::Sunflower => "sunflower",
        Plant::Carrot => "carrot",
        Plant::BlueBasil => "blueBasil",
        Plant::Dandelion => "dandelion",
        Plant::TomatoGreen | Plant::Tomato => "tomato",
        Plant::Plum => "plumTree",
        Plant::ForgetMeNot => "forgetMeNot",
        Plant::CherryBlossom | Plant::Cherries => "cherry",
        Plant::Apples => "appleTree",
        Plant::Grapes => "vine",
        Plant::Pinecone => "pinecone",
        Plant::Daisy => "daisy",
        Plant::Hyacinth => "hyacinth",
        Plant::Chives => "chives",
        Plant::Thyme => "thyme",
        Plant::FieldClover => "fieldClover",
        Plant::Phacelia => "phacelia",
        Plant::LemonBalm => "lemonBalm",
        Plant::Mint => "mint",
        Plant::Dill => "dill",
        Plant::Nettle => "nettle",
        Plant::Raspberry => "raspberry",
        Plant::Blackberry => "blackberry",
        Plant::Nasturtium => "nasturtium",
        Plant::Zucchini => "zucchini",
        Plant::Pumpkin => "pumpkin",
        Plant::JerusalemArtichoke => "jerusalemArtichoke",
    }
}

pub fn windfall_thing(kind: Windfall) -> &'static str {
    match kind {
        Windfall::Plum => "plum",
        Windfall::Apple => "apple",
        Windfall::Hazelnut => "hazelnut",
        Windfall::Acorn => "acorn",
        Windfall::Walnut => "walnut",
        Windfall::Chestnut => "chestnut",
    }
}

pub fn butterfly_thing(kind: Butterfly) -> &'static str {
    match kind {
        Butterfly::Brimstone => "brimstone",
        Butterfly::Tortoiseshell => "tortoiseshell",
        Butterfly::Peacock => "peacock",
        Butterfly::OrangeTip => "orangeTip",
        Butterfly::White => "white",
        Butterfly::Blue => "blue",
        Butterfly::Swallowtail => "swallowtail",
        Butterfly::PaintedLady => "paintedLady",
        Butterfly::Admiral => "admiral",
    }
}

pub fn symbol_thing(symbol: Symbol) -> &'static str {
    match symbol {
        Symbol::Fireworks => "fireworks",
        Symbol::Star => "star",
        Symbol::RedLantern => "redLantern",
        Symbol::Streamers => "streamers",
        Symbol::OrangeBunting => "orangeBunting",
        Symbol::Hemp => "hemp",
        Symbol::Mask => "mask",
        Symbol::Colours => "colours",
        Symbol::Pie => "pie",
        Symbol::Shamrock => "shamrock",
        Symbol::Sprouts => "sprouts",
        Symbol::CrescentLantern => "crescentLantern",
        Symbol::CrescentStar => "crescentStar",
        Symbol::Matzah => "matzah",
        Symbol::Crown => "crown",
        Symbol::Wheat => "wheat",
        Symbol::Globe => "globe",
        Symbol::Maypole => "maypole",
        Symbol::Lotus => "lotus",
        Symbol::Bouquet => "bouquet",
        Symbol::Hive => "hive",
        Symbol::Dove => "dove",
        Symbol::AppleHoney => "appleHoney",
        Symbol::Lulav => "lulav",
        Symbol::Mug => "mug",
        Symbol::Basket => "basket",
        Symbol::Mooncakes => "mooncakes",
        Symbol::Ofrenda => "ofrenda",
        Symbol::Diyas => "diyas",
        Symbol::PaperLantern => "paperLantern",
        Symbol::Wreath(_) => "wreath",
        Symbol::Boot => "boot",
        Symbol::Menorah(_) => "menorah",
        Symbol::Tree => "tree",
    }
}

// ─── The whole picture ───────────────────────────────────────────────────────────────────────────────────────────────

/// A flight across the frame: from x to x, at a height that may change, in so many seconds, bobbing up and down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    pub from: f64,
    pub to: f64,
    pub y: f64,
    pub y2: f64,
    pub seconds: f64,
    pub bob: f64,
    pub bob_seconds: f64,
    pub size: f64,
}

impl Flight {
    /// Where the flier is after `seconds` of its flight (without the bobbing).
    pub fn at(&self, seconds: f64) -> (f64, f64) {
        let done = (seconds / self.seconds).clamp(0.0, 1.0);
        (self.from + (self.to - self.from) * done, self.y + (self.y2 - self.y) * done)
    }
}

/// How large the fliers fly (they are drawn small).
pub const BEE: f64 = 1.5;
pub const BUTTERFLY: f64 = 1.45;

/// A flier on its flight (drawn looking right; it is turned round when it flies to the left).
pub fn flier(inner: &str, flight: &Flight, class: &str) -> String {
    let facing = if flight.to < flight.from { -flight.size } else { flight.size };
    format!(
        r#"<g class="hn-flier {class}" style="--from:{}px;--to:{}px;--y:{}px;--y2:{}px;--dur:{}s"><g class="hn-bob" style="--amp:{}px;--bob:{}s"><g transform="scale({facing} {})">{inner}</g></g></g>"#,
        flight.from, flight.to, flight.y, flight.y2, flight.seconds, flight.bob, flight.bob_seconds, flight.size
    )
}

/// Something that falls from the top to the ground at `x`, drifting sideways, swinging as it goes.
pub fn faller(inner: &str, x: f64, drift: f64, seconds: f64, swing_seconds: f64, size: f64, land: f64, class: &str) -> String {
    format!(r#"<g class="hn-fall {class}" style="--x:{x}px;--drift:{drift}px;--dur:{seconds}s;--land:{land}px"><g class="hn-swing" style="--swing:{swing_seconds}s"><g transform="scale({size})">{inner}</g></g></g>"#)
}

/// A cherry petal coming down from the branch: from `from` (the branch's height where it leaves it) at x, drifting by
/// `drift` on its way to the ground.
pub fn falling_petal(x: f64, from: f64, drift: f64, seconds: f64, swing_seconds: f64, size: f64) -> String {
    faller(&telling("petal", 3.0, &petal()), x, drift, seconds, swing_seconds, size, 164.0, "hn-from-blossom").replacen("style=\"", &format!("style=\"--from:{from:.0}px;"), 1)
}

/// What nature.rs draws that does not come and go by itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub garden: super::almanac::Garden,
    pub snow: super::almanac::Snow,
    pub leaves_lie: bool,
    /// Cherry petals lie under the branch.
    pub petals_lie: bool,
    pub fireflies: bool,
    /// The feasts' symbols, the first of each place is shown.
    pub symbols: Vec<Symbol>,
    /// Eggs are hidden; the numbers of those already found.
    pub eggs: Option<Vec<u32>>,
    /// His pumpkin stands at his left (the last week of October).
    pub pumpkin: bool,
    /// The constellations of the hour (sky.rs), as markup.
    pub sky: String,
    /// The sky's colour, the sun, the moon and his shadow (sky.rs: `heaven_markup`), and the tint that lies over all.
    pub heaven: String,
    pub tint: String,
    /// Bees are about (by day, in their season, when it is dry): some are at the basil.
    pub bees_about: bool,
    /// A light shower falls.
    pub raining: bool,
    /// Ladybirds sit on the plants beside him.
    pub ladybirds: bool,
    /// It is the time of his winter stock: he keeps three nuts and a pine cone beside him.
    pub stock: bool,
    /// What lies in his pile (almanac.rs: `stock`).
    pub pile: Pile,
}

/// The two layers: what is behind him, and what is in front.
pub fn layers(scene: &Scene) -> (String, String) {
    let (mut back, mut front) = (scene.heaven.clone(), String::new());
    back += &scene.sky;
    let ground_symbol = scene.symbols.iter().copied().find(|symbol| place(*symbol) == Place::Ground);
    let sky_symbol = scene.symbols.iter().copied().find(|symbol| place(*symbol) == Place::Sky);
    for symbol in scene.symbols.iter().copied().filter(|symbol| place(*symbol) == Place::Everywhere) {
        let drawn = telling(symbol_thing(symbol), 0.0, &self::symbol(symbol));
        if symbol == Symbol::Colours { front += &drawn } else { back += &drawn }
    }
    if scene.snow.lies {
        back += &telling("snow", 0.0, &snow_behind());
        front += &telling("snow", 0.0, &snow_in_front());
    }
    if scene.petals_lie {
        front += &telling("petal", 0.0, &petals_on_the_ground());
    }
    if scene.leaves_lie {
        front += &telling("leaf", 0.0, &leaves_on_the_ground());
    }
    // The ground. Beside him there is room for one plant on his right (his tail is there) and two or three on his left;
    // a feast's symbol stands at his left (unless his pumpkin does), the snowman at his right. What does not fit beside
    // him is planted on outwards, beyond his frame: a side panel pulled wide shows it.
    let symbol_left = ground_symbol.is_some() && !scene.pumpkin;
    let symbol_right = ground_symbol.is_some() && scene.pumpkin;
    let (mut left, mut right) = (if symbol_left || scene.pumpkin { 12.0 } else { 58.0 }, if symbol_right || scene.snow.snowman { 201.0 } else { 169.0 });
    const FAR_LEFT: f64 = -26.0;
    const FAR_RIGHT: f64 = 228.0;
    let mut ladybirds = if scene.ladybirds { 2 } else { 0 };
    // His plum tree first, at the far left: what grows there stands in front of its trunk.
    front += &telling("plumTree", 0.0, &at(TREE, GROUND + 1.0, &tree_on(&scene.garden)));
    // His walnut tree at the far right: of the giant, the crown that reaches into his card. The beds stand under it.
    front += &telling("walnutTree", 0.0, &walnut_tree(&scene.garden.walnut));
    // The beds at the sides of his card, beyond his frame and beyond what is planted on outwards from him: herbs and
    // meadow flowers, each in its own place, in three rows, the tall ones behind; near the edges the raspberries
    // (left) and the blackberries (right), a zucchini and a pumpkin before their feet, and at the very left the
    // nasturtium on its rod. Bees are at the phacelia as they are at his basil.
    for row in 0..3u8 {
        for one in scene.garden.sides.iter().filter(|one| side_place(one.plant).1 == row) {
            let x = side_place(one.plant).0;
            front += &telling(plant_thing(one.plant), 0.0, &at(x, GROUND + 0.9 * f64::from(row), &standing(one)));
            if one.plant == Plant::Phacelia && scene.bees_about && one.bears() {
                front += &telling("bee", 0.0, &at(x, GROUND + 1.0, &visiting_bees()));
            }
        }
    }
    for one in &scene.garden.flowers {
        let plant = &one.plant;
        let (wide, tall) = room_of(one);
        let width = wide * 0.8;
        // (first where it is seen: the right, then the left; then outwards on either side)
        let x = if right + width <= 200.0 {
            right += width;
            right - width / 2.0
        } else if left - width >= 0.0 {
            left -= width;
            left + width / 2.0
        } else if right + width <= FAR_RIGHT {
            right = right.max(200.0) + width;
            right - width / 2.0
        } else if left - width >= FAR_LEFT {
            left = left.min(0.0) - width;
            left + width / 2.0
        } else {
            continue;
        };
        front += &telling(plant_thing(*plant), 0.0, &at(x, GROUND + 1.0, &standing(one)));
        if *plant == Plant::BlueBasil && scene.bees_about && one.bears() {
            front += &telling("bee", 0.0, &at(x, GROUND + 1.0, &visiting_bees()));
        }
        if ladybirds > 0 && (4.0..196.0).contains(&x) && !matches!(plant, Plant::BlueBasil) && tall > 16.0 {
            ladybirds -= 1;
            front += &at(x + if ladybirds == 0 { 2.4 } else { -2.0 }, GROUND - tall * 0.46, &telling("ladybird", 3.0, &ladybird()));
        }
    }
    for small in &scene.garden.small {
        front += &telling(plant_thing(*small), 0.0, &at(163.0, GROUND + 3.0, &plant(*small, 0.5)));
    }
    // Mushrooms, where they have come up today.
    for one in &scene.garden.mushrooms {
        front += &telling(one.kind.name(), 0.0, &at(MUSHROOM_SPOTS[one.place % MUSHROOM_SPOTS.len()], GROUND + 3.0, &popped(one)));
    }
    if !scene.pile.is_empty() {
        front += &at(STOCK, GROUND + 3.0, &pile(&scene.pile, &PLACES));
    }
    if scene.stock {
        // (for decoration he keeps three nuts and a pine cone beside him: the cone lies there from autumn, the
        // garden's own; a chestnut out of its husk and polished, a hazelnut and a walnut join it for the winter)
        if !scene.garden.small.contains(&Plant::Pinecone) {
            front += &telling("pinecone", 0.0, &at(163.0, GROUND + 3.0, &plant(Plant::Pinecone, 0.5)));
        }
        for (x, size, kind) in [(145.6, 1.15, Windfall::Hazelnut), (151.6, 1.25, Windfall::Chestnut), (157.6, 1.15, Windfall::Walnut)] {
            front += &telling(windfall_thing(kind), 0.0, &at(x, GROUND + 3.4, &format!(r#"<g class="hn-keepsake" transform="scale({size})">{}</g>"#, windfall(kind))));
        }
    }
    // What he has cut stands in a vase at his left hoof; what he is picking lies in a crate at his right.
    if !scene.garden.vase.is_empty() {
        front += &at(57.0, GROUND + 3.0, &telling("vase", 0.0, &vase(&scene.garden.vase)));
    }
    if !scene.garden.crate_of.is_empty() {
        front += &at(152.0, GROUND + 4.0, &telling("crate", 0.0, &harvest_crate(&scene.garden.crate_of)));
    }
    if let Some(symbol) = ground_symbol {
        front += &at(if symbol_right { 180.0 } else { 33.0 }, GROUND + 2.0, &telling(symbol_thing(symbol), 0.0, &self::symbol(symbol)));
    }
    if scene.snow.snowman {
        front += &at(182.0, GROUND + 2.0, &telling("snowman", 0.0, &snowman()));
    }
    if let Some(found) = &scene.eggs {
        for (index, (x, y, behind, tilt)) in EGG_PLACES.iter().enumerate() {
            let mut one = egg(index as u32);
            if found.contains(&(index as u32)) {
                one = one.replacen("hn-egg\"", "hn-egg is-found\"", 1);
            }
            let placed = format!(r#"<g transform="translate({x} {y}) rotate({tilt})">{one}</g>"#);
            if *behind { back += &placed } else { front += &placed }
        }
    }
    let branch_there = scene.garden.branch.is_some();
    if let Some(symbol) = sky_symbol {
        // (the branch reaches in from the left; then the sky's symbol hangs on the right)
        back += &at(if branch_there { 170.0 } else { 30.0 }, 34.0, &telling(symbol_thing(symbol), 0.0, &self::symbol(symbol)));
    }
    if let Some(hanging) = &scene.garden.branch {
        front += &telling(plant_thing(hanging.plant), 0.0, &branch_on(hanging));
    }
    if let Some(hanging) = &scene.garden.vine {
        front += &telling("vine", 0.0, &vine_on(hanging));
    }
    front += held_things();
    front += watering_can();
    if scene.fireflies {
        for (x, y) in [(22.0, 120.0), (44.0, 86.0), (170.0, 96.0), (186.0, 132.0), (150.0, 60.0), (12.0, 64.0)] {
            front += &at(x, y, &telling("firefly", 4.0, &firefly()));
        }
    }
    if scene.raining {
        front += &rain();
    }
    front += &scene.tint;
    (back, front)
}

/// A light shower: drops falling one after the other across the whole card, for as long as it is there.
pub fn rain() -> String {
    (0..28).fold(String::from(r#"<g class="hn-shower" data-tell="rain">"#), |mut all, index| {
        let one = drop(2.0 + f64::from(index) * 7.3, 0.9 + f64::from(index % 4) * 0.12).replacen("hn-fall", "hn-fall hn-loop", 1).replace("--dur:", &format!("animation-delay:-{:.2}s;--dur:", f64::from(index * 7 % 10) * 0.11));
        all += &one;
        all
    }) + "</g>"
}

/// A layer (`which`: "back" or "front"). It covers his whole card, not only the stage he stands on, so that there is
/// a sky above him; its units are his frame's own (his frame is the lower 170 of its 241.5 units, from 0 on).
pub fn layer(which: &str, inner: &str) -> String {
    format!(r#"<svg class="herbert-nature herbert-nature-{which}" viewBox="0 {SKY_TOP} 200 {}" xmlns="http://www.w3.org/2000/svg" aria-hidden="true" focusable="false">{inner}</svg>"#, 170.0 - SKY_TOP)
}

/// The top of his card in his frame's units (his frame's own top is 0).
pub const SKY_TOP: f64 = -71.5;

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::herbert::almanac::TIMES;

    /// Every `<g>` is closed, and no number came out as "NaN" or "inf".
    fn sound(markup: &str) {
        assert_eq!(markup.matches("<g").count(), markup.matches("</g>").count(), "{markup}");
        assert!(!markup.contains("NaN") && !markup.contains("inf") && !markup.is_empty(), "{markup}");
        assert_eq!(markup.matches('"').count() % 2, 0, "{markup}");
    }

    #[test]
    fn every_drawing_is_sound() {
        for (plant, _, _) in TIMES {
            match plant {
                Plant::CherryBlossom | Plant::Cherries | Plant::Apples => {
                    for stage in [Stage::Growing(0.5), Stage::Prime(0.3), Stage::Prime(0.95)] {
                        sound(&branch_on(&Standing { plant, stage }));
                    }
                }
                Plant::Grapes => {
                    for stage in [Stage::Growing(0.5), Stage::Prime(0.3), Stage::Prime(0.95)] {
                        sound(&vine_on(&Standing { plant, stage }));
                    }
                }
                _ => {
                    if plant == Plant::Plum {
                        // (the tree on the 15th of every month)
                        for month in 1..=12 {
                            sound(&tree_on(&almanac::garden(almanac::Date::new(2027, month, 15))));
                        }
                    }
                    if plant == Plant::Dandelion {
                        for through in [0.0, 0.2, 0.45, 0.6, 0.75, 0.9, 1.0] {
                            sound(&dandelion(almanac::dandelion_heads(through)));
                        }
                    }
                    // every plant in every part of its year
                    for stage in [Stage::Growing(0.05), Stage::Growing(0.6), Stage::Prime(0.0), Stage::Prime(0.5), Stage::Prime(0.9), Stage::Prime(1.0), Stage::Fading(0.5)] {
                        let one = Standing { plant, stage };
                        sound(&standing(&one));
                        assert!(room_of(&one).0 > 0.0);
                    }
                }
            }
        }
        for kind in [Butterfly::Brimstone, Butterfly::Tortoiseshell, Butterfly::Peacock, Butterfly::OrangeTip, Butterfly::White, Butterfly::Blue, Butterfly::Swallowtail, Butterfly::PaintedLady, Butterfly::Admiral] {
            sound(&butterfly(kind));
        }
        for piece in [bee(false), bee(true), firefly(), cranes(), bat(), flake(0), flake(1), flake(2), leaf(0), leaf(1), leaf(2), snow_behind(), snow_in_front(), snowman(), leaves_on_the_ground(), egg(0), egg(1), egg(2), bunny_ears().to_string(), held_things().to_string(), ladybird(), acorn(), seed(), squirrel(true, Some(Windfall::Acorn)), squirrel(false, Some(Windfall::Apple)), squirrel(false, None), runner(&squirrel(false, None), 260.0, 40.0, 3.0), vine(2), vase(&[Plant::Tulip, Plant::Narcissus]), vase(&[]), harvest_crate(&[Plant::Tomato, Plant::Carrot]), harvest_crate(&[]), vine_escape(1), vine_escape(0), nasturtium_escape(), hedgehog(Hedgehog::Trotting), hedgehog(Hedgehog::Rolled), hedgehog(Hedgehog::WithNut), walnut_tree(&WalnutTree { leafing: Leafing::Bare, nuts: 0, ripe: false, pile: false, nettles: false }), walnut_tree(&WalnutTree { leafing: Leafing::Catkins, nuts: 0, ripe: false, pile: false, nettles: false }), walnut_tree(&WalnutTree { leafing: Leafing::Green, nuts: 8, ripe: false, pile: false, nettles: false }), walnut_tree(&WalnutTree { leafing: Leafing::Autumn, nuts: 3, ripe: true, pile: false, nettles: false }), watering_can().to_string(), pile(&almanac::stock(almanac::Date::new(2027, 11, 20)), &PLACES), pile(&almanac::stock(almanac::Date::new(2027, 9, 25)), &PLACES), shooting_star(100.0, -30.0, 30.0), windfall(Windfall::Apple), windfall(Windfall::Plum), windfall(Windfall::Hazelnut), windfall(Windfall::Walnut), windfall(Windfall::Chestnut), branch(Plant::Apples, false, 8), swallow(), stork(), drop(40.0, 1.0), calavera(), serape().to_string(), visiting_bees()] {
            sound(&piece);
        }
        for one in ALL_SYMBOLS {
            sound(&symbol(one));
        }
        assert!(menorah(3).matches("hn-flame\"").count() == 4 && menorah(8).matches("hn-flame\"").count() == 9 && wreath(2).matches("hn-flame\"").count() == 2);
    }

    pub const ALL_SYMBOLS: [Symbol; 34] = [
        Symbol::Fireworks, Symbol::Star, Symbol::RedLantern, Symbol::Streamers, Symbol::Mask, Symbol::Colours, Symbol::Pie, Symbol::Shamrock, Symbol::Sprouts, Symbol::CrescentLantern, Symbol::CrescentStar,
        Symbol::Matzah, Symbol::Crown, Symbol::Wheat, Symbol::Globe, Symbol::Maypole, Symbol::OrangeBunting, Symbol::Hemp, Symbol::Lotus, Symbol::Bouquet, Symbol::Hive, Symbol::Dove, Symbol::Ofrenda, Symbol::AppleHoney, Symbol::Lulav, Symbol::Mug,
        Symbol::Basket, Symbol::Mooncakes, Symbol::Diyas, Symbol::PaperLantern, Symbol::Wreath(2), Symbol::Boot, Symbol::Menorah(5), Symbol::Tree,
    ];
}

#[cfg(test)]
mod gallery {
    //! `cargo test -p neutron-ui herbert_through_the_year -- --ignored` writes target/herbert-year/index.html: Herbert on
    //! chosen days of the year, with what the almanac gives him, and every drawing by itself. For looking at.

    use super::*;
    use crate::herbert::{almanac, frame};

    fn herbert(classes: &str, back: &str, front: &str, out: &(String, String)) -> String {
        let his = his_drawing();
        assert!(his.contains("hat-bunny") && his.contains("hat-calavera") && his.contains("serape") && his.contains("hat-shades"));
        // (as nature.rs puts them: the layer behind before the stage he stands on, the one in front after it)
        let before = frame::BEFORE.replace(r#"<div class="herbert-stage">"#, &format!(r#"{}<div class="herbert-stage">"#, layer("back", back)));
        let after = frame::AFTER.replacen("</div>", &format!("</div>{}", layer("front", front)), 1);
        assert!(before.contains("herbert-nature-back") && after.contains("herbert-nature-front"));
        format!(r#"<div class="herbert has-nature is-enabled {classes}">{before}{his}{after}{}{}</div>"#, escape_layer("vine", &out.0), escape_layer("nasturtium", &out.1))
    }

    fn day(date: almanac::Date, hour: u32, extra: &str, fliers: &str) -> String {
        day_at(date, hour, extra, fliers, (50.9, 10.0), 1.0)
    }

    /// `place`: latitude and longitude; `ahead`: the hours its clocks are ahead of universal time.
    fn day_at(date: almanac::Date, hour: u32, extra: &str, fliers: &str, place: (f64, f64), ahead: f64) -> String {
        let garden = almanac::garden(date);
        let air = almanac::air(date, hour);
        let occasions = almanac::occasions(date, hour);
        let days = (date.number() - 730_120) as f64 + (f64::from(hour) - ahead - 12.0) / 24.0;
        let heaven = crate::herbert::sky::heaven(days, place.0, place.1);
        let night = crate::herbert::sky::light(heaven.sun.height).dark;
        let Still { mut classes, back, mut front, escape: escaped } = still(date, hour, place, ahead);
        classes += extra;
        front += fliers;
        let said = |one: &Standing| match one.stage {
            Stage::Growing(grown) => format!("{} (growing {:.0}%)", one.plant.name(), grown * 100.0),
            Stage::Prime(through) if through >= HARVEST => format!("{} (harvest)", one.plant.name()),
            Stage::Prime(_) => one.plant.name().to_string(),
            Stage::Fading(_) => format!("{} (fading)", one.plant.name()),
        };
        let mut what: Vec<String> = garden.flowers.iter().chain(&garden.sides).chain(&garden.branch).chain(&garden.vine).chain(&garden.plums).map(said).chain(garden.small.iter().map(|plant| plant.name().to_string())).collect();
        what.extend(garden.mushrooms.iter().map(|one| format!("{} (place {})", one.kind.name(), one.place)));
        if air.petals > 0.0 { what.push(format!("petals {:.1}/min", air.petals)) }
        what.push(format!("walnut tree: {:?}{}", garden.walnut.leafing, if garden.walnut.nuts > 0 { format!(", {} nuts", garden.walnut.nuts) } else { String::new() }));
        if !garden.vase.is_empty() { what.push("a vase".into()) }
        if !garden.crate_of.is_empty() { what.push("a crate".into()) }
        let pile = almanac::stock(date);
        if !pile.is_empty() { what.push(format!("his pile: {} things", pile.len())) }
        what.extend(occasions.iter().map(|occasion| format!("★ {}", occasion.name)));
        if night { what.extend(crate::herbert::sky::names(days, place.0, place.1).iter().map(|name| format!("☆ {name}"))) }
        for (planet, stand) in crate::herbert::sky::PLANETS.iter().zip(heaven.planets) {
            if let Some(stand) = stand {
                what.push(format!("{} {:.0}° up", planet.name(), stand.height));
            }
        }
        if let Some(shadow) = heaven.shadow {
            what.push(format!("the moon {:.0}% in the Earth's shadow", shadow.deep.min(1.0) * 100.0));
        }
        if let Some(bite) = heaven.bite {
            what.push(format!("{:.0}% of the sun's width covered{}", bite.deep.min(1.0) * 100.0, if bite.whole && bite.size >= 1.0 { " (the sun is gone)" } else if bite.whole { " (a ring)" } else { "" }));
        }
        what.push(format!("sun {:.0}°, moon {:.0}° {:.0}%{}", heaven.sun.height, heaven.moon.height, heaven.lit * 100.0, if air.rain > 0.0 { ", rain" } else { "" }));
        if air.snow.falling > 0.0 { what.push("snowfall".into()) }
        if air.leaves > 0.0 { what.push(format!("leaves {:.1}/min", air.leaves)) }
        if air.bees > 0.0 { what.push(format!("bees {:.2}/min", air.bees)) }
        what.extend(air.butterflies.iter().map(|kind| kind.name().to_string()));
        format!(r#"<figure><figcaption><b>{:04}-{:02}-{:02} {hour}:00</b><br>{}</figcaption>{}</figure>"#, date.year, date.month, date.day, what.join(", "), herbert(&classes, &back, &front, &escaped))
    }

    /// The cards around the sun's rising (or its setting) on a day in central Germany: forty and twenty minutes
    /// before the sun crosses the horizon, the moment itself, twenty and forty minutes after. (The clock is the one
    /// without summer time. If the almanac lets it rain then, the next dry day is taken.)
    fn at_the_horizon(date: almanac::Date, rising: bool) -> Vec<String> {
        let height = |date: almanac::Date, minute: u32| crate::herbert::sky::heaven((date.number() - 730_120) as f64 + (f64::from(minute) / 60.0 - 13.0) / 24.0, 50.9, 10.0).sun.height;
        let crossing = |date: almanac::Date| if rising { (0..720).find(|minute| height(date, *minute) > 0.0) } else { (720..1440).find(|minute| height(date, *minute) < 0.0) }.expect("the sun crosses the horizon");
        let date = (0..9).map(|later| date.plus(later)).find(|date| [-40_i32, 40].iter().all(|off| almanac::air(*date, (crossing(*date) as i32 + off) as u32 / 60).rain == 0.0)).expect("a dry day");
        [-40_i32, -20, 0, 20, 40]
            .iter()
            .map(|off| {
                let minute = (crossing(date) as i32 + off) as u32;
                let (hour, past) = (minute / 60, minute % 60);
                // (a later `ahead` is an earlier moment: so many minutes past the hour)
                wide(&day_at(date, hour, "", "", (50.9, 10.0), 1.0 - f64::from(past) / 60.0)).replacen(&format!(" {hour}:00</b>"), &format!(" {hour}:{past:02}</b> · sun {:+.1}° · {}", height(date, minute), if rising { "rising" } else { "setting" }), 1)
            })
            .collect()
    }

    /// The twilight step by step, on a day in central Germany: the cards of the minutes at which the sun stands at
    /// these heights (degrees; below the horizon is negative), on its way up or on its way down. The sky's colours go
    /// by the sun's height, so this shows every shade between night and day. (A dry day, as above.)
    fn by_height(date: almanac::Date, rising: bool) -> Vec<String> {
        const HEIGHTS: [f64; 20] = [-9.0, -7.0, -5.0, -4.0, -3.0, -2.0, -1.5, -1.0, -0.5, 0.0, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0];
        let height = |date: almanac::Date, minute: u32| crate::herbert::sky::heaven((date.number() - 730_120) as f64 + (f64::from(minute) / 60.0 - 13.0) / 24.0, 50.9, 10.0).sun.height;
        // (the minute at which the sun is nearest to a height, in the morning or in the afternoon)
        let minute_of = |date: almanac::Date, wanted: f64| {
            let half = if rising { 0..720 } else { 720..1440 };
            half.min_by(|a, b| (height(date, *a) - wanted).abs().total_cmp(&(height(date, *b) - wanted).abs())).expect("a minute")
        };
        let date = (0..9).map(|later| date.plus(later)).find(|date| [HEIGHTS[0], 0.0, HEIGHTS[19]].iter().all(|wanted| almanac::air(*date, minute_of(*date, *wanted) / 60).rain == 0.0)).expect("a dry day");
        let mut heights = HEIGHTS.to_vec();
        if !rising {
            heights.reverse();
        }
        heights
            .iter()
            .map(|wanted| {
                let minute = minute_of(date, *wanted);
                let (hour, past) = (minute / 60, minute % 60);
                wide(&day_at(date, hour, "", "", (50.9, 10.0), 1.0 - f64::from(past) / 60.0)).replacen(&format!(" {hour}:00</b>"), &format!(" {hour}:{past:02}</b> · sun {:+.1}° · {}", height(date, minute), if rising { "rising" } else { "setting" }), 1)
            })
            .collect()
    }

    /// The card of a moment between the hours at a place. `clock`: the hours its clocks are ahead of universal time;
    /// `note` goes into the caption.
    fn moment(date: almanac::Date, hour: u32, past: u32, place: (f64, f64), clock: f64, note: &str, fliers: &str) -> String {
        day_at(date, hour, "", fliers, place, clock - f64::from(past) / 60.0).replacen(&format!(" {hour}:00</b>"), &format!(" {hour}:{past:02}</b> · {note}"), 1)
    }

    /// The first evening or morning from 2027 on, in central Germany and dry, on which the sky is as asked.
    fn first_night(wanted: impl Fn(&crate::herbert::sky::Heaven) -> bool, note: &str) -> String {
        let found = (0..1500)
            .flat_map(|day| [19, 21, 23, 5].map(|hour| (almanac::Date::new(2027, 1, 1).plus(day), hour)))
            .find(|(date, hour)| almanac::air(*date, *hour).rain == 0.0 && wanted(&crate::herbert::sky::heaven((date.number() - 730_120) as f64 + (f64::from(*hour) - 13.0) / 24.0, 50.9, 10.0)))
            .expect("such a night");
        moment(found.0, found.1, 0, (50.9, 10.0), 1.0, note, "")
    }

    /// A day and hour on which the almanac lets it rain.
    fn rainy() -> String {
        let found = (0..200).flat_map(|day| [9, 12, 15].map(|hour| (almanac::Date::new(2027, 4, 1).plus(day), hour))).find(|(date, hour)| almanac::air(*date, *hour).rain > 0.0).expect("a shower");
        day(found.0, found.1, "", "")
    }

    /// The same card as a side panel pulled to its widest shows it: 388 px wide, he in the middle.
    fn wide(card: &str) -> String {
        card.replacen("<figure>", r#"<figure class="wide">"#, 1)
    }

    fn looping(markup: String) -> String {
        markup.replacen("hn-flier", "hn-flier hn-loop", 1).replacen("hn-fall ", "hn-fall hn-loop ", 1)
    }

    #[test]
    #[ignore]
    fn herbert_through_the_year() {
        use almanac::{Butterfly, Date};
        let flight = |from: f64, to: f64, y: f64, seconds: f64, size: f64| Flight { from, to, y, y2: y - 14.0, seconds, bob: 5.0, bob_seconds: 1.3, size };
        let bees = looping(flier(&bee(false), &flight(-10.0, 210.0, 70.0, 9.0, BEE), "")) + &looping(flier(&bee(true), &flight(210.0, -10.0, 110.0, 13.0, BEE), ""));
        // (petals on their way down from the branch, for the days they fall)
        let petal_fall = [(-70.0, -8.0, 5.0), (-52.0, -4.0, 6.4), (-36.0, -2.0, 4.6), (-20.0, 3.0, 5.8), (-6.0, 8.0, 5.2), (4.0, 12.0, 6.8), (-60.0, -6.0, 7.4), (-28.0, 0.0, 6.0)].iter().enumerate().fold(String::new(), |all, (index, (x, from, seconds))| {
            all + &looping(falling_petal(*x, *from, 10.0 + f64::from(index as u32 % 3) * 9.0, *seconds, 1.4 + f64::from(index as u32 % 2) * 0.5, 1.0)).replacen("--dur:", &format!("animation-delay:-{:.1}s;--dur:", f64::from(index as u32) * 0.7), 1)
        });
        let flutter = |kind: Butterfly, y: f64, seconds: f64, back: bool| looping(flier(&butterfly(kind), &(if back { flight(210.0, -10.0, y, seconds, BUTTERFLY) } else { flight(-10.0, 210.0, y, seconds, BUTTERFLY) }), ""));
        let snow: String = (0..14).map(|index| looping(faller(&flake(index), 8.0 + f64::from(index) * 14.0, 10.0, 7.0 + f64::from(index % 5), 2.4, 1.0, 164.0, "")).replace("--dur:", &format!("animation-delay:-{}s;--dur:", index % 7))).collect();
        let leaves: String = (0..7).map(|index| looping(faller(&leaf(index), 12.0 + f64::from(index) * 27.0, 18.0, 8.0 + f64::from(index % 4), 1.8, 1.0, 164.0, "")).replace("--dur:", &format!("animation-delay:-{}s;--dur:", index * 2 % 9))).collect();
        let mut page = String::from("<!doctype html><html><head><meta charset=\"utf-8\"><title>Herbert through the year</title><style>");
        page += include_str!("../../page/herbert/herbert.css");
        page += include_str!("nature.css");
        page += "body{margin:0;padding:18px;background:#1c1238;color:#e8e6f0;font:12px/1.35 -apple-system,sans-serif}h2{margin:22px 0 8px;font-size:15px}.row{display:flex;flex-wrap:wrap;gap:14px}figure{margin:0;width:219px}figcaption{height:58px;overflow:hidden;color:#b9b2d6}.herbert{background:linear-gradient(180deg,#34206e,#2a1859);border-radius:16px;box-shadow:inset 0 0 0 1px rgba(255,255,255,.08)}.herbert>svg.herbert-nature{clip-path:inset(0 round 16px)}.wide{width:388px}.wide .herbert{padding:0 84.5px;box-sizing:content-box;width:219px}.wide .herbert>svg.herbert-nature{left:84.5px;width:219px;clip-path:inset(0 -84.5px round 16px)}.herbert>svg.herbert-escape{display:block;position:absolute;top:0;right:0;left:auto;width:1px;height:1px;overflow:visible}.herbert>svg.herbert-escape-nasturtium{top:auto;bottom:0;right:auto;left:0}.piece{width:110px;text-align:center}.piece svg{width:110px;height:94px;background:#2a1859;border-radius:10px}</style></head><body><h1>Herbert through the year</h1>";
        let d = Date::new;
        let sections: [(&str, Vec<String>); 17] = [
            ("Winter", vec![
                day(d(2026, 12, 24), 15, "", &snow), day(d(2026, 12, 6), 12, "", ""), day(d(2026, 12, 8), 18, "", ""), day(d(2026, 12, 31), 23, "", ""), day(d(2027, 1, 6), 12, "", ""),
                day(d(2027, 1, 25), 12, "", &snow), day(d(2027, 2, 6), 12, "", ""), day(d(2027, 2, 8), 12, "", ""), day(d(2027, 2, 20), 12, "", ""),
            ]),
            ("Spring", vec![
                day(d(2027, 3, 10), 12, "", &flutter(Butterfly::Brimstone, 60.0, 11.0, false)), day(d(2027, 3, 14), 12, "", ""), day(d(2027, 3, 20), 12, "", ""), day(d(2027, 3, 22), 12, "", ""), day(d(2027, 3, 23), 12, "", ""),
                day(d(2027, 3, 26), 12, "", ""), day(d(2027, 3, 28), 12, "", ""), day(d(2027, 4, 9), 12, "", &bees), day(d(2027, 4, 22), 12, "", &flutter(Butterfly::OrangeTip, 70.0, 10.0, true)),
                day(d(2027, 5, 1), 12, "", &flutter(Butterfly::Peacock, 64.0, 12.0, false)), day(d(2027, 5, 9), 12, "", ""), day(d(2027, 5, 16), 12, "", ""), day(d(2027, 5, 20), 12, "", &bees),
            ]),
            ("Summer", vec![
                day(d(2027, 6, 5), 12, "", &flutter(Butterfly::Swallowtail, 66.0, 12.0, false)), day(d(2027, 6, 21), 12, "", &bees), day(d(2027, 6, 25), 23, "", ""), day(d(2027, 7, 15), 14, " season-summer", &(flutter(Butterfly::Blue, 60.0, 9.0, true) + &flutter(Butterfly::PaintedLady, 96.0, 13.0, false))),
                day(d(2027, 8, 25), 12, "", ""), day(d(2027, 8, 12), 12, "", &(flutter(Butterfly::Tortoiseshell, 58.0, 10.0, false) + &flutter(Butterfly::White, 90.0, 12.0, true))), day(d(2027, 9, 10), 12, " is-reacting prop-coffee motion-sip", ""), day(d(2027, 9, 11), 12, " is-reacting prop-apple motion-chew", ""), day(d(2027, 9, 12), 12, " is-reacting is-curious prop-letter", ""),
            ]),
            ("Autumn", vec![
                day(d(2027, 9, 15), 21, "", ""), day(d(2027, 9, 25), 12, "", &flutter(Butterfly::Admiral, 64.0, 12.0, false)), day(d(2027, 10, 1), 12, "", ""), day(d(2027, 10, 3), 12, "", ""), day(d(2027, 10, 16), 12, "", &leaves),
                day(d(2027, 10, 29), 20, "", &looping(flier(&bat(), &flight(-10.0, 210.0, 40.0, 6.0, 1.0), ""))), day(d(2027, 11, 5), 12, "", &(leaves.clone() + &looping(flier(&cranes(), &flight(-40.0, 240.0, 22.0, 24.0, 1.0), "")))),
                day(d(2027, 11, 11), 18, "", ""), day(d(2027, 11, 28), 12, "", ""),
            ]),
            ("A day in June, a day in December (the sun, the moon, the light)", vec![
                day(d(2027, 6, 18), 5, "", ""), day(d(2027, 6, 18), 8, "", ""), day(d(2027, 6, 18), 13, "", ""), day(d(2027, 6, 18), 18, "", ""), day(d(2027, 6, 18), 21, "", ""), day(d(2027, 6, 18), 23, "", ""),
                day(d(2027, 12, 14), 8, "", ""), day(d(2027, 12, 14), 12, "", ""), day(d(2027, 12, 14), 16, "", ""), day(d(2027, 12, 14), 18, "", ""), day(d(2027, 12, 10), 18, "", ""), day(d(2027, 12, 21), 22, "", ""),
            ]),
            ("Rain, swallows, a stork, the basil, the Day of the Dead", vec![
                rainy(), day(d(2027, 7, 20), 11, "", &(looping(flier(&swallow(), &flight(-12.0, 212.0, 30.0, 5.0, 1.0), "")) + &looping(flier(&swallow(), &flight(212.0, -12.0, 70.0, 6.0, 0.9), "")))),
                day(d(2027, 5, 12), 15, "", &looping(flier(&stork(), &flight(-26.0, 226.0, 8.0, 20.0, 1.0), ""))), day(d(2027, 11, 1), 12, "", ""), day(d(2027, 11, 2), 19, "", ""),
            ]),
            ("With the side panel pulled wide: more of the garden, and the squirrel with its nut", vec![
                wide(&day(d(2027, 8, 3), 12, "", "")), wide(&day(d(2027, 9, 6), 12, "", &at(40.0, GROUND + 2.0, &windfall(Windfall::Plum)))), wide(&day(d(2027, 10, 5), 15, "", &(at(SQUIRREL_SEAT, GROUND + 1.0, &squirrel(true, Some(Windfall::Walnut))) + &at(44.0, GROUND + 2.0, &windfall(Windfall::Apple)) + &at(178.0, GROUND + 2.0, &windfall(Windfall::Chestnut)) + &at(22.0, GROUND + 2.0, &windfall(Windfall::Hazelnut))))), wide(&day(d(2027, 5, 14), 12, "", "")),
            ]),
            ("A tulip's year, and a tomato's (side panel pulled wide; in winter his stock of nuts lies at the far left)", vec![
                wide(&day(d(2027, 1, 12), 12, "", "")), wide(&day(d(2027, 11, 20), 12, "", "")),
                wide(&day(d(2027, 3, 13), 12, "", "")), wide(&day(d(2027, 3, 28), 12, "", "")), wide(&day(d(2027, 4, 8), 12, "", "")), wide(&day(d(2027, 5, 11), 12, "", "")), wide(&day(d(2027, 5, 19), 12, " prop-can", "")),
                wide(&day(d(2027, 5, 20), 12, "", "")), wide(&day(d(2027, 6, 6), 12, "", "")), wide(&day(d(2027, 7, 2), 12, "", "")), wide(&day(d(2027, 8, 20), 12, "", "")), wide(&day(d(2027, 9, 30), 12, "", "")), wide(&day(d(2027, 10, 9), 12, "", "")), wide(&day(d(2027, 10, 16), 12, "", "")),
            ]),
            (
                "Sunrises and sunsets (side panel pulled wide; central Germany, clock without summer time): the equinoxes and the solstices, in steps of twenty minutes around the moment the sun crosses the horizon",
                [(3, 20), (6, 21), (9, 23), (12, 21)].iter().flat_map(|(month, day)| [at_the_horizon(d(2027, *month, *day), true), at_the_horizon(d(2027, *month, *day), false)].concat()).collect(),
            ),
            (
                "Twilight, step by step (side panel pulled wide; central Germany in March and in June): the sun from 9° below the horizon to 10° above it as it rises, and back down as it sets. The colours go by the sun's height",
                [by_height(d(2027, 3, 20), true), by_height(d(2027, 3, 20), false), by_height(d(2027, 6, 21), false)].concat(),
            ),
            ("Eclipses, the planets, a shooting star", vec![
                moment(d(2028, 12, 31), 16, 30, (50.9, 10.0), 1.0, "central Germany: the moon rises with the Earth's shadow on it", ""),
                moment(d(2028, 12, 31), 17, 52, (50.9, 10.0), 1.0, "central Germany: a blood moon", ""),
                moment(d(2028, 12, 31), 18, 55, (50.9, 10.0), 1.0, "central Germany: the moon comes out of the shadow", ""),
                moment(d(2029, 12, 20), 22, 20, (50.9, 10.0), 1.0, "central Germany: the shadow moves over the moon", ""),
                moment(d(2029, 12, 20), 23, 42, (50.9, 10.0), 1.0, "central Germany: a blood moon, high up", ""),
                moment(d(2026, 8, 12), 19, 9, (50.9, 10.0), 1.0, "central Germany: most of the evening sun covered", ""),
                moment(d(2027, 8, 2), 10, 0, (50.9, 10.0), 1.0, "central Germany: a bite out of the morning sun", ""),
                moment(d(2027, 8, 2), 12, 40, (25.69, 32.64), 3.0, "Luxor: a quarter of an hour before the sun is gone", ""),
                moment(d(2027, 8, 2), 13, 5, (25.69, 32.64), 3.0, "Luxor: the sun is gone", ""),
                moment(d(2023, 10, 14), 11, 54, (29.42, -98.49), -5.0, "San Antonio: a ring of sun", ""),
                first_night(|heaven| heaven.planets[1].is_some(), "the first night with Venus"),
                first_night(|heaven| heaven.planets[2].is_some() && heaven.planets[3].is_some(), "the first night with Mars and Jupiter"),
                first_night(|heaven| heaven.planets[4].is_some(), "the first night with Saturn"),
                first_night(|heaven| heaven.planets[0].is_some(), "the first night with Mercury"),
                first_night(|heaven| heaven.planets.iter().flatten().count() >= 3, "the first night with three planets"),
                day(d(2027, 9, 10), 23, "", &shooting_star(128.0, -34.0, 28.0).replacen("hn-shooting", "hn-shooting hn-loop", 1)),
            ]),
            ("A dandelion's year: buds, flowers, clocks, the wind takes the seeds, bare stalks", vec![
                wide(&day(d(2027, 4, 3), 12, "", "")), wide(&day(d(2027, 4, 11), 12, "", "")), wide(&day(d(2027, 4, 26), 12, "", "")), wide(&day(d(2027, 5, 5), 12, "", "")), wide(&day(d(2027, 5, 10), 12, "", "")),
                wide(&day(d(2027, 5, 18), 12, "", "")), wide(&day(d(2027, 5, 26), 12, "", "")), wide(&day(d(2027, 5, 31), 12, "", "")), wide(&day(d(2027, 6, 4), 12, "", "")),
            ]),
            (
                "The beds at the sides, through the year (side panel pulled to its widest): daisies, a hyacinth, lemon balm, mint, phacelia and raspberries on the left; thyme, dill, chives, nettles, field clover and blackberries on the right",
                [(3, 20), (4, 12), (5, 5), (5, 24), (6, 12), (7, 1), (7, 20), (8, 8), (8, 28), (9, 20), (10, 12), (11, 5)].iter().map(|(month, on)| wide(&day(d(2027, *month, *on), 12, "", ""))).collect(),
            ),
            (
                "His pile by the plum tree (side panel pulled to its widest): the zucchini come as they are picked, the tubers and the two pumpkins in late October, apples and nuts in November; then it shrinks, thing by thing, to the end of February",
                [(9, 8), (9, 12), (9, 21), (10, 10), (10, 22), (10, 27), (11, 3), (11, 17), (12, 10), (12, 30), (1, 20), (2, 5), (2, 22), (2, 27)].iter().map(|(month, on)| wide(&day(d(if *month < 3 { 2028 } else { 2027 }, *month, *on), 12, "", ""))).collect(),
            ),
            (
                "Cherry blossom (side panel pulled to its widest): in bud, in full bloom, and coming down, with the petals lying under the branch into May",
                vec![
                    wide(&day(d(2027, 4, 1), 12, "", "")),
                    wide(&day(d(2027, 4, 8), 12, "", "")),
                    wide(&day(d(2027, 4, 18), 12, "", "")),
                    wide(&day(d(2027, 4, 26), 12, "", &petal_fall)),
                    wide(&day(d(2027, 4, 29), 12, "", &petal_fall)),
                    wide(&day(d(2027, 5, 3), 12, "", &petal_fall)),
                    day(d(2027, 4, 14), 12, "", ""),
                    day(d(2027, 4, 28), 12, "", &petal_fall),
                ],
            ),
            (
                "Mushrooms come up where they like (side panel pulled to its widest): champignons from June, porcini from August, parasols from late August",
                [(6, 20), (7, 14), (8, 6), (8, 24), (9, 4), (9, 15), (9, 27), (10, 6), (10, 14), (10, 24), (11, 2)].iter().map(|(month, on)| wide(&day(d(2027, *month, *on), 12, "", ""))).collect(),
            ),
            ("More feasts", vec![day(d(2026, 2, 18), 19, "", ""), day(d(2026, 3, 20), 12, "", ""), day(d(2026, 4, 2), 12, "", ""), day(d(2026, 5, 31), 12, "", ""), day(d(2026, 9, 12), 12, "", ""), day(d(2026, 9, 26), 12, "", ""), day(d(2026, 11, 8), 20, "", ""), day(d(2027, 4, 14), 12, "", ""), day(d(2027, 4, 30), 20, "", ""), day(d(2027, 4, 20), 12, "", ""), day(d(2027, 4, 27), 12, "", ""), day(d(2027, 7, 24), 14, "", ""), day(d(2027, 7, 24), 23, "", "")]),
        ];
        // (the sky's own rows go to a second page, sky.html: together they are more than a viewer likes to open)
        let mut sky = page.clone();
        let page_head = page.clone();
        let mut sides = page.clone();
        for (title, days) in sections {
            let row = format!("<h2>{title}</h2><div class=\"row\">{}</div>", days.concat());
            if title.starts_with("Twilight") {
                // (a page of its own, twilight.html: sixty wide cards)
                std::fs::create_dir_all(format!("{}/../../target/herbert-year", env!("CARGO_MANIFEST_DIR"))).unwrap();
                std::fs::write(format!("{}/../../target/herbert-year/twilight.html", env!("CARGO_MANIFEST_DIR")), format!("{}{row}</body></html>", page_head)).unwrap();
            } else if ["The beds at the sides", "His pile by the plum tree", "Cherry blossom", "Mushrooms come up"].iter().any(|start| title.starts_with(start)) {
                // (in the first page, and the two by themselves in sides.html)
                sides += &row;
                std::fs::write(format!("{}/../../target/herbert-year/sides.html", env!("CARGO_MANIFEST_DIR")), format!("{sides}</body></html>")).unwrap();
                page += &row;
            } else if ["A day in June", "Sunrises", "Eclipses"].iter().any(|start| title.starts_with(start)) { sky += &row } else { page += &row }
        }
        sky += "</body></html>";
        let piece = |name: &str, inner: String, x: f64, y: f64, scale: f64| format!(r#"<figure class="piece"><svg viewBox="0 0 110 94"><g transform="translate({x} {y}) scale({scale})">{inner}</g></svg><figcaption>{name}</figcaption></figure>"#);
        page += "<h2>Every plant</h2><div class=\"row\">";
        for (plant, _, _) in almanac::TIMES {
            page += &match plant {
                almanac::Plant::CherryBlossom | almanac::Plant::Cherries | almanac::Plant::Apples => piece(plant.name(), branch(plant, false, 8), 14.0, 16.0, 1.5),
                almanac::Plant::Grapes => piece(plant.name(), vine(2), -196.0, 10.0, 1.7),
                _ => piece(plant.name(), self::plant(plant, 0.5), 55.0, 88.0, 1.7),
            };
        }
        for kind in [Mushroom::Porcini, Mushroom::Parasol, Mushroom::Champignon] {
            page += &piece(kind.name(), popped(&Popped { kind, place: 0, through: 1.0 }), 55.0, 88.0, 2.4);
        }
        page += "</div><h2>Every flier</h2><div class=\"row\">";
        for kind in [Butterfly::Brimstone, Butterfly::Tortoiseshell, Butterfly::Peacock, Butterfly::OrangeTip, Butterfly::White, Butterfly::Blue, Butterfly::Swallowtail, Butterfly::PaintedLady, Butterfly::Admiral] {
            page += &piece(kind.name(), butterfly(kind), 55.0, 50.0, 3.0);
        }
        for (name, inner, scale) in [("bee", bee(false), 5.0), ("queen", bee(true), 5.0), ("bat", bat(), 3.0), ("cranes", cranes(), 2.0), ("firefly", firefly(), 4.0), ("flakes", flake(0) + &at(10.0, 0.0, &flake(1)) + &at(-10.0, 0.0, &flake(2)), 3.0), ("leaves", leaf(0) + &at(14.0, 0.0, &leaf(1)) + &at(-14.0, 0.0, &leaf(2)), 2.4), ("eggs", (0..6).map(|index| at(f64::from(index) * 11.0 - 27.0, 6.0, &egg(index))).collect::<String>(), 1.6), ("snowman", at(0.0, 14.0, &snowman()), 2.2), ("swallow", swallow(), 3.4), ("stork", stork(), 2.6), ("ladybird", ladybird(), 8.0), ("acorn", at(0.0, 3.0, &acorn()), 6.0), ("seed", seed(), 6.0), ("squirrel sits", at(-4.0, 10.0, &squirrel(true, Some(Windfall::Acorn))), 3.0), ("squirrel runs", at(-4.0, 6.0, &squirrel(false, Some(Windfall::Apple))), 3.0),
            ("windfall", [Windfall::Plum, Windfall::Apple, Windfall::Hazelnut, Windfall::Acorn, Windfall::Walnut, Windfall::Chestnut].iter().enumerate().map(|(index, kind)| at(f64::from(index as u32) * 8.0 - 20.0, 4.0, &windfall(*kind))).collect::<String>(), 2.6)] {
            page += &piece(name, inner, 55.0, 50.0, scale);
        }
        for (name, how) in [("hedgehog", Hedgehog::Trotting), ("hedgehog, caught", Hedgehog::Rolled), ("hedgehog with its nut", Hedgehog::WithNut)] {
            page += &piece(name, hedgehog(how), 60.0, 62.0, 3.4);
        }
        page += "</div><h2>The night sky (Germany at 23:00 through the year, then Sydney)</h2><div class=\"row\">";
        for month in [1, 3, 5, 7, 9, 11] {
            page += &day_at(d(2027, month, 14), 23, "", "", (50.9, 10.0), 1.0);
        }
        for month in [1, 5, 9] {
            page += &day_at(d(2027, month, 14), 23, "", "", (-33.9, 151.2), 10.0);
        }
        page += "</div><h2>Every constellation, upright</h2><div class=\"row\">";
        for index in 0..crate::herbert::sky::CONSTELLATIONS.len() {
            let seen = crate::herbert::sky::Seen { index, height: 60.0, west: 0.0, turned: 0.0 };
            page += &piece(crate::herbert::sky::CONSTELLATIONS[index].name, format!(r#"<g class="hn-sky" style="opacity:1">{}</g>"#, crate::herbert::sky::drawing(&seen, 42.0)), 55.0, 47.0, 1.9);
        }
        page += "</div><h2>Every symbol</h2><div class=\"row\">";
        for one in super::tests::ALL_SYMBOLS {
            let (x, y, scale) = match (one, place(one)) { (Symbol::Ofrenda, _) => (55.0, 90.0, 1.2), (Symbol::OrangeBunting, _) => (0.0, 62.0, 0.55), (_, Place::Ground) => (55.0, 86.0, 1.6), (_, Place::Sky) => (55.0, 48.0, 1.8), (_, Place::Everywhere) => (0.0, 0.0, 0.55) };
            page += &piece(symbol_name(one), symbol(one), x, y, scale);
        }
        // (for a closer look: index.html#2 shows the third part alone, larger and without the captions' second line)
        page += "</div><script>const part=()=>{const n=location.hash.slice(1);if(n==='')return;const rows=[...document.querySelectorAll('.row')],heads=[...document.querySelectorAll('h2')];rows.forEach((r,i)=>{r.style.display=i==n?'flex':'none';heads[i].style.display=i==n?'block':'none'});document.body.classList.add('close')};addEventListener('hashchange',part);part()</script><style>.close h1{display:none}.close{zoom:1.3}.close figcaption{height:14px;white-space:nowrap;font-size:9px}.close figcaption br{display:none}.close .herbert{margin-top:-62px;clip-path:inset(62px 0 0 0 round 16px)}.close .row{gap:6px}</style></body></html>";
        let folder = format!("{}/../../target/herbert-year", env!("CARGO_MANIFEST_DIR"));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(format!("{folder}/index.html"), page).unwrap();
        std::fs::write(format!("{folder}/sky.html"), sky).unwrap();
    }
}
