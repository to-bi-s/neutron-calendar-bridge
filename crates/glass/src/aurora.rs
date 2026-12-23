//! The page's ground in the dark window: a night sky, nearly black above and navy below, with a purple aurora.
//!
//! The picture is worked out here, point by point, when the window opens: nothing is loaded and nothing is taken
//! from anybody's photograph. An aurora is a curtain: a lower rim that swings across the sky, bright where the
//! light is densest, and rays that rise from it and fade. A sky has two or three of them over each other. The
//! picture is small and soft and is stretched over the page; the stars are drawn sharp by the window itself. At
//! the sky's foot stands a front of black mountains, a picture of its own.

/// The picture's size in points of its own. (It has no fine detail: it is drawn larger than this.)
pub const SIZE: (usize, usize) = (960, 600);

/// A number between 0 and 1 for a place and a seed: always the same one.
fn chance(place: u32, seed: u32) -> f32 {
    let mut n = place.wrapping_mul(0x9e37_79b9) ^ seed.wrapping_mul(0x85eb_ca6b);
    n ^= n >> 15;
    n = n.wrapping_mul(0x2c1b_3c6d);
    n ^= n >> 12;
    n = n.wrapping_mul(0x297a_2d39);
    n ^= n >> 15;
    (n >> 8) as f32 / (1u32 << 24) as f32
}

/// Soft unevenness along a line: `cells` ups and downs between 0 and 1, and finer ones on top (`fine` times).
fn uneven(along: f32, seed: u32, cells: u32, fine: u32) -> f32 {
    let (mut sum, mut all) = (0.0, 0.0);
    for step in 0..fine {
        let (count, part) = (cells << step, 1.0 / (1 << step) as f32);
        let at = along.clamp(0.0, 1.0) * count as f32;
        let (cell, within) = (at.floor(), at.fract());
        let soft = within * within * (3.0 - 2.0 * within);
        let (a, b) = (chance(cell as u32, seed + 101 * step), chance(cell as u32 + 1, seed + 101 * step));
        sum += (a + (b - a) * soft) * part;
        all += part;
    }
    sum / all
}

/// One curtain: where its rim is at the left and at the right edge of the picture (0 the top, 1 the bottom), how
/// it bends and swings between them, how high its rays reach, how they lean and how they fan out from the
/// picture's middle, how many rays there are across the picture and how sharply they are told apart, its colour at
/// the rim and at the rays' top, how much green its rim has, and how bright it is.
pub struct Curtain {
    rim: (f32, f32),
    bend: f32,
    swing: f32,
    high: f32,
    lean: f32,
    fan: f32,
    rays: u32,
    sharp: f32,
    low: [f32; 3],
    top: [f32; 3],
    green: f32,
    bright: f32,
    seed: u32,
}

/// A curtain as most are, to change a few things of.
const PLAIN: Curtain = Curtain { rim: (0.9, 0.5), bend: 0.0, swing: 0.16, high: 0.5, lean: 0.0, fan: 0.0, rays: 26, sharp: 2.3, low: MAGENTA, top: VIOLET, green: 0.0, bright: 1.0, seed: 1 };

const MAGENTA: [f32; 3] = [255.0, 70.0, 200.0];
const PINK: [f32; 3] = [255.0, 110.0, 190.0];
const ORCHID: [f32; 3] = [230.0, 90.0, 255.0];
const VIOLET: [f32; 3] = [110.0, 60.0, 255.0];
const INDIGO: [f32; 3] = [60.0, 80.0, 255.0];
const BLUE: [f32; 3] = [50.0, 120.0, 255.0];
const TEAL: [f32; 3] = [110.0, 255.0, 200.0];

/// A whole sky: its name, its three colours from the top down, its curtains, and the colour and strength of the
/// light that hangs low in it.
pub struct Design {
    pub name: &'static str,
    sky: [[f32; 3]; 3],
    curtains: &'static [Curtain],
    haze: ([f32; 3], f32),
}

const NIGHT: [[f32; 3]; 3] = [[3.0, 3.0, 10.0], [7.0, 9.0, 30.0], [18.0, 13.0, 48.0]];
const BLACK: [[f32; 3]; 3] = [[2.0, 2.0, 6.0], [4.0, 5.0, 16.0], [10.0, 8.0, 28.0]];
const NAVY: [[f32; 3]; 3] = [[3.0, 5.0, 16.0], [8.0, 14.0, 44.0], [18.0, 20.0, 66.0]];

/// The skies there are. (Ten were made for Tobi to choose one from, 2026-12-25; `CHOSEN` is the one the window
/// shows, `neutron-glass --picture … --aurora <number>` shows another, and `--auroras <folder>` draws them all.)
pub const DESIGNS: [Design; 10] = [
    // 1: one large curtain sweeping up to the right, a smaller one across it
    Design {
        name: "Sweep",
        sky: NIGHT,
        curtains: &[
            Curtain { rim: (0.92, 0.40), bend: 0.16, high: 0.64, lean: 0.10, bright: 1.05, seed: 11, ..PLAIN },
            Curtain { rim: (0.60, 0.80), bend: -0.10, swing: 0.20, high: 0.42, lean: -0.06, low: ORCHID, top: INDIGO, bright: 0.5, seed: 23, ..PLAIN },
            Curtain { rim: (0.97, 0.99), bend: 0.04, swing: 0.10, high: 0.30, lean: 0.04, low: TEAL, top: VIOLET, bright: 0.16, seed: 37, ..PLAIN },
        ],
        haze: ([60.0, 20.0, 100.0], 0.25),
    },
    // 2: an arch over the whole sky
    Design {
        name: "Arch",
        sky: NIGHT,
        curtains: &[
            Curtain { rim: (0.95, 0.95), bend: -0.52, swing: 0.08, high: 0.46, fan: 0.22, low: ORCHID, bright: 1.0, seed: 51, ..PLAIN },
            Curtain { rim: (1.02, 1.02), bend: -0.30, swing: 0.10, high: 0.34, fan: 0.16, low: PINK, top: INDIGO, bright: 0.45, seed: 52, ..PLAIN },
        ],
        haze: ([50.0, 20.0, 110.0], 0.2),
    },
    // 3: two ribbons that cross
    Design {
        name: "Twin ribbons",
        sky: NIGHT,
        curtains: &[
            Curtain { rim: (0.95, 0.42), bend: 0.10, high: 0.40, lean: 0.12, low: PINK, top: VIOLET, bright: 0.9, seed: 61, ..PLAIN },
            Curtain { rim: (0.46, 0.92), bend: 0.08, high: 0.40, lean: -0.12, low: ORCHID, top: BLUE, bright: 0.8, seed: 62, ..PLAIN },
        ],
        haze: ([50.0, 24.0, 100.0], 0.15),
    },
    // 4: a broad, calm veil, its rays soft
    Design {
        name: "Veil",
        sky: NAVY,
        curtains: &[
            Curtain { rim: (0.86, 0.78), bend: -0.06, swing: 0.10, high: 0.80, rays: 9, sharp: 1.2, low: ORCHID, top: INDIGO, bright: 0.62, seed: 71, ..PLAIN },
            Curtain { rim: (0.98, 0.94), bend: 0.0, swing: 0.08, high: 0.50, rays: 7, sharp: 1.1, low: MAGENTA, top: VIOLET, bright: 0.4, seed: 72, ..PLAIN },
        ],
        haze: ([70.0, 30.0, 120.0], 0.4),
    },
    // 5: tall, narrow rays, like pillars of light
    Design {
        name: "Pillars",
        sky: BLACK,
        curtains: &[
            Curtain { rim: (0.97, 0.90), bend: 0.02, swing: 0.06, high: 0.95, rays: 44, sharp: 4.2, low: MAGENTA, top: INDIGO, bright: 1.15, seed: 81, ..PLAIN },
            Curtain { rim: (1.0, 1.0), bend: 0.0, swing: 0.05, high: 0.6, rays: 30, sharp: 3.2, low: PINK, top: VIOLET, bright: 0.5, seed: 82, ..PLAIN },
        ],
        haze: ([60.0, 20.0, 100.0], 0.3),
    },
    // 6: a crown: rays fanning out from low in the middle
    Design {
        name: "Crown",
        sky: NIGHT,
        curtains: &[
            Curtain { rim: (0.80, 0.80), bend: 0.14, swing: 0.06, high: 0.85, fan: 0.9, rays: 34, sharp: 3.0, low: ORCHID, top: VIOLET, bright: 1.0, seed: 91, ..PLAIN },
            Curtain { rim: (0.94, 0.94), bend: 0.08, swing: 0.05, high: 0.5, fan: 0.7, rays: 22, low: PINK, top: INDIGO, bright: 0.5, seed: 92, ..PLAIN },
        ],
        haze: ([70.0, 26.0, 110.0], 0.3),
    },
    // 7: strong magenta with a green rim, as the brightest nights have it
    Design {
        name: "Magenta storm",
        sky: NIGHT,
        curtains: &[
            Curtain { rim: (0.80, 0.52), bend: 0.20, swing: 0.22, high: 0.60, lean: 0.14, low: MAGENTA, top: VIOLET, green: 0.9, bright: 1.35, seed: 101, ..PLAIN },
            Curtain { rim: (0.55, 0.95), bend: -0.06, swing: 0.24, high: 0.50, lean: -0.10, low: PINK, top: ORCHID, green: 0.6, bright: 0.85, seed: 102, ..PLAIN },
            Curtain { rim: (1.0, 0.96), bend: 0.0, swing: 0.10, high: 0.36, low: MAGENTA, top: INDIGO, bright: 0.5, seed: 103, ..PLAIN },
        ],
        haze: ([90.0, 24.0, 110.0], 0.4),
    },
    // 8: nearly dark: a deep indigo glow with a few rays
    Design {
        name: "Deep indigo",
        sky: BLACK,
        curtains: &[
            Curtain { rim: (0.96, 0.70), bend: 0.06, swing: 0.12, high: 0.62, lean: 0.06, rays: 18, sharp: 1.8, low: VIOLET, top: INDIGO, bright: 0.6, seed: 111, ..PLAIN },
            Curtain { rim: (0.78, 0.98), bend: 0.0, swing: 0.14, high: 0.40, rays: 14, sharp: 1.6, low: ORCHID, top: BLUE, bright: 0.3, seed: 112, ..PLAIN },
        ],
        haze: ([36.0, 22.0, 100.0], 0.3),
    },
    // 9: a narrow, bright ribbon winding through the sky
    Design {
        name: "Ribbon",
        sky: NIGHT,
        curtains: &[
            Curtain { rim: (0.70, 0.62), bend: 0.0, swing: 0.62, high: 0.22, lean: 0.05, rays: 40, sharp: 2.6, low: PINK, top: VIOLET, green: 0.7, bright: 1.3, seed: 121, ..PLAIN },
            Curtain { rim: (0.92, 0.86), bend: 0.0, swing: 0.40, high: 0.26, rays: 30, low: ORCHID, top: INDIGO, bright: 0.55, seed: 122, ..PLAIN },
        ],
        haze: ([50.0, 20.0, 100.0], 0.2),
    },
    // 10: violet and teal, coming down from the top right
    Design {
        name: "Teal and violet",
        sky: NAVY,
        curtains: &[
            Curtain { rim: (0.98, 0.34), bend: 0.22, swing: 0.14, high: 0.52, lean: 0.16, low: ORCHID, top: VIOLET, green: 0.6, bright: 1.0, seed: 131, ..PLAIN },
            Curtain { rim: (0.70, 0.70), bend: -0.12, swing: 0.18, high: 0.46, lean: -0.04, low: TEAL, top: BLUE, bright: 0.42, seed: 132, ..PLAIN },
            Curtain { rim: (1.0, 0.92), bend: 0.0, swing: 0.10, high: 0.34, low: MAGENTA, top: INDIGO, bright: 0.4, seed: 133, ..PLAIN },
        ],
        haze: ([40.0, 30.0, 110.0], 0.3),
    },
];

/// The sky the window shows: its place in `DESIGNS`. (Tobi chose the fourth of the ten, "Veil", 2026-12-25. The
/// others stay, for another choice some day.)
pub const CHOSEN: usize = 3;

impl Curtain {
    /// Its light at a place: how much, and of which colour.
    fn light(&self, x: f32, y: f32) -> (f32, [f32; 3]) {
        let rim = self.rim.0 + (self.rim.1 - self.rim.0) * x + self.bend * (x * std::f32::consts::PI).sin() + self.swing * (uneven(x, self.seed, 3, 3) - 0.5);
        // (the place along the curtain this point's ray stands on: rays lean, and they fan out from the middle)
        let along = x + (rim - y) * (self.lean - self.fan * (x - 0.5));
        let rays = ((uneven(along, self.seed + 1, self.rays, 4) - 0.30) * self.sharp).clamp(0.0, 1.0).powf(1.4);
        let swell = 0.25 + 0.75 * uneven(along, self.seed + 3, 4, 2).powf(1.3);
        let up = (rim - y) / (self.high * (0.55 + 0.9 * uneven(along, self.seed + 2, 7, 2)));
        // (above the rim the rays fade out slowly; below it the light ends soon, but softly)
        let fades = if up >= 0.0 { (-up * 2.6).exp() * (1.0 - up).clamp(0.0, 1.0).powf(0.8) } else { (up * 11.0).exp() };
        let mix = (up * 1.15).clamp(0.0, 1.0).powf(0.8);
        // (the green of a bright aurora's rim: only right at the rim)
        let green = self.green * (-(up.max(0.0)) * 16.0).exp();
        let colour = [0, 1, 2].map(|part| {
            let own = self.low[part] + (self.top[part] - self.low[part]) * mix;
            own + ([90.0, 255.0, 150.0][part] - own) * green
        });
        (fades * (0.25 + 0.75 * rays) * swell * self.bright, colour)
    }
}

/// The colour of a place in a sky's picture, each part 0 to 255: `x` from the left, `y` from the top, both 0 to 1.
pub fn colour(design: &Design, x: f32, y: f32) -> [f32; 3] {
    // The sky: nearly black at the top, navy further down, a breath of violet at the horizon.
    let [top, middle, low] = design.sky;
    let mut all: [f32; 3] = [0, 1, 2].map(|part| if y < 0.55 { top[part] + (middle[part] - top[part]) * (y / 0.55) } else { middle[part] + (low[part] - middle[part]) * ((y - 0.55) / 0.45) });
    for curtain in design.curtains {
        let (much, of) = curtain.light(x, y);
        all = [0, 1, 2].map(|part| all[part] + of[part] * much);
    }
    // (a little of its light hangs low in the sky)
    let haze = (-((y - 0.92) / 0.25).powi(2)).exp() * (0.5 + 0.5 * uneven(x, 5, 3, 2)) * design.haze.1;
    // (darker towards the top left, where the page's heading stands)
    let shade = 0.45 + 0.55 * (x * 0.55 + y * 0.85).clamp(0.0, 1.0);
    // (bright places roll off softly instead of burning out)
    [0, 1, 2].map(|part| 255.0 * (1.0 - (-(all[part] + design.haze.0[part] * haze) * shade / 255.0 * 1.5).exp()))
}

/// The whole picture: red, green, blue and cover for each point, row by row.
pub fn picture(design: &Design) -> Vec<u8> {
    let mut out = Vec::with_capacity(SIZE.0 * SIZE.1 * 4);
    for row in 0..SIZE.1 {
        for column in 0..SIZE.0 {
            let [r, g, b] = colour(design, column as f32 / (SIZE.0 - 1) as f32, row as f32 / (SIZE.1 - 1) as f32);
            out.extend_from_slice(&[r as u8, g as u8, b as u8, 255]);
        }
    }
    out
}

/// The mountains' picture: a strip for the sky's foot, much wider than high, and sharper than the sky (a ridge
/// has an edge, an aurora has none).
pub const MOUNTAINS: (usize, usize) = (2000, 270);

/// How high a range stands at a place across the picture, 0 to 1 of the strip: a few large peaks with sharp
/// ridges, and small ones on their flanks.
fn ridge(x: f32, seed: u32, low: f32, high: f32) -> f32 {
    let peaks = (1.0 - (2.0 * uneven(x, seed, 5, 2) - 1.0).abs()).powf(1.7);
    // (the flanks are ridged too: small sharp crests, not waves)
    let flanks = (1.0 - (2.0 * uneven(x, seed + 1, 26, 3) - 1.0).abs()) - 0.5;
    low + (high - low) * peaks + 0.12 * flanks
}

/// The mountains: a far range, nearly black with a little of the night's blue, and a black one in front of it.
/// Red, green, blue and cover for each point, row by row; clear above the ridges. They stand high at the left,
/// where the page meets the side panel: black beside the panel's purple. (Tobi, 2026-12-25: "a black mountain
/// front … so that there is a clear colour gradient on the very bottom between side bar and tab".)
pub fn mountains() -> Vec<u8> {
    let (wide, high) = MOUNTAINS;
    let mut out = vec![0u8; wide * high * 4];
    for column in 0..wide {
        let x = column as f32 / (wide - 1) as f32;
        // (towards the left edge both ranges rise a little)
        let lift = 0.16 * (1.0 - x * 4.0).clamp(0.0, 1.0);
        // (the far one stays below the strip's top edge: a peak cut off there would be a table)
        let ranges = [(ridge(x, 301, 0.40, 0.80) + lift * 0.5, [13.0, 11.0, 30.0]), (ridge(x, 307, 0.20, 0.64) + lift, [4.0, 3.0, 9.0])];
        for row in 0..high {
            // (how far up the strip this point is, 0 at its foot)
            let up = (high - 1 - row) as f32 / (high - 1) as f32;
            let (mut colour, mut cover) = ([0.0f32; 3], 0.0f32);
            for (top, of) in ranges {
                // (soft over one point of the picture, so the ridge has no steps)
                let here = ((top.min(1.0) - up) * high as f32 + 0.5).clamp(0.0, 1.0);
                // (a range is a shade lighter at its ridge than at its foot)
                let lit = 1.0 + 0.5 * (up / top.max(0.01)).clamp(0.0, 1.0).powi(3);
                colour = [0, 1, 2].map(|part| colour[part] * (1.0 - here) + of[part] * lit * here);
                cover = cover * (1.0 - here) + here;
            }
            let at = (row * wide + column) * 4;
            // (colours as they are: the cover is kept beside them, not multiplied in)
            let unmixed = if cover > 0.0 { colour.map(|part| part / cover) } else { colour };
            out[at..at + 4].copy_from_slice(&[unmixed[0] as u8, unmixed[1] as u8, unmixed[2] as u8, (cover * 255.0) as u8]);
        }
    }
    out
}

/// The stars: where each stands in the page (0 to 1 each way), how large it is in points, and how bright. More of
/// them high in the sky than near the aurora, and none where the page's heading stands (a star beside it reads as
/// a full stop).
pub fn stars() -> Vec<(f32, f32, f32, f32)> {
    (0..170u32)
        .map(|star| {
            let (x, y) = (chance(star, 71), chance(star, 72).powf(1.7) * 0.9);
            let size = 0.7 + 1.4 * chance(star, 73).powi(4);
            (x, y, size, 0.25 + 0.65 * chance(star, 74))
        })
        .filter(|(x, y, ..)| !(*x < 0.5 && *y < 0.14))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sky_is_dark_above_and_its_aurora_is_purple() {
        for design in &DESIGNS {
            // The top of the sky: dark, everywhere.
            for step in 0..20 {
                let [r, g, b] = colour(design, step as f32 / 19.0, 0.02);
                assert!(r < 40.0 && g < 40.0 && b < 70.0, "{}: {r} {g} {b}", design.name);
            }
            // The aurora: somewhere in the picture a bright place, more red and blue than green.
            let places = (0..SIZE.1).step_by(4).flat_map(|row| (0..SIZE.0).step_by(4).map(move |column| (column as f32 / (SIZE.0 - 1) as f32, row as f32 / (SIZE.1 - 1) as f32)));
            let brightest = places.map(|(x, y)| colour(design, x, y)).max_by(|a, b| (a[0] + a[2]).total_cmp(&(b[0] + b[2]))).expect("a picture");
            assert!(brightest[2] > 120.0 && brightest[1] < brightest[2], "{}: {brightest:?}", design.name);
            // The top left, where the heading stands, stays dark enough for white writing.
            for (x, y) in [(0.05, 0.05), (0.2, 0.1), (0.35, 0.08)] {
                let [r, g, b] = colour(design, x, y);
                assert!(0.3 * r + 0.6 * g + 0.1 * b < 60.0, "{}: {r} {g} {b} at {x}, {y}", design.name);
            }
        }
    }

    #[test]
    fn the_picture_is_the_same_every_time() {
        let chosen = &DESIGNS[CHOSEN];
        assert_eq!(picture(chosen), picture(chosen));
        assert_eq!(picture(chosen).len(), SIZE.0 * SIZE.1 * 4);
        assert!(stars().len() > 120 && stars().iter().all(|(x, y, ..)| !(*x < 0.5 && *y < 0.14)));
    }

    #[test]
    fn the_mountains_are_black_stand_along_the_whole_foot_and_leave_the_sky_clear() {
        let (wide, high) = MOUNTAINS;
        let picture = mountains();
        let at = |column: usize, row: usize| &picture[(row * wide + column) * 4..(row * wide + column) * 4 + 4];
        for column in (0..wide).step_by(10) {
            // At the foot there is mountain everywhere, and it is black.
            let foot = at(column, high - 1);
            assert!(foot[3] == 255 && foot[0] < 12 && foot[1] < 12 && foot[2] < 20, "{column}: {foot:?}");
            // And from the ridge down nothing is clear again.
            let ridge = (0..high).find(|row| at(column, *row)[3] > 0).expect("a ridge");
            assert!((ridge + 2..high).all(|row| at(column, row)[3] == 255), "{column}");
        }
        // The sky above is clear somewhere in every part of the picture: these are peaks, not a wall.
        for part in 0..8 {
            assert!((part * wide / 8..(part + 1) * wide / 8).any(|column| at(column, high / 6)[3] == 0), "part {part}");
        }
        // No peak is cut off at the picture's top edge.
        assert!((0..wide).all(|column| at(column, 0)[3] == 0 && at(column, 4)[3] == 0));
        // Beside the side panel they stand high.
        let left = (0..high).find(|row| at(4, *row)[3] > 0).expect("a ridge");
        assert!(left < high * 3 / 4, "{left}");
    }
}
