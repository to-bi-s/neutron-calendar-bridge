//! The page's ground in the dark window: a night sky, nearly black above and navy below, with a purple aurora.
//!
//! The picture is worked out here, point by point, when the window opens: nothing is loaded and nothing is taken
//! from anybody's photograph. An aurora is a curtain: a lower rim that swings across the sky, bright where the
//! light is densest, and rays that rise from it and fade. Three of them lie over each other, the large one in
//! magenta and violet. The picture is small and soft and is stretched over the page; the stars are drawn sharp
//! by the window itself.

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
/// it bends and swings between them, how high its rays reach and how they lean, its colour at the rim and at the
/// rays' top, and how bright it is.
struct Curtain {
    rim: (f32, f32),
    bend: f32,
    swing: f32,
    high: f32,
    lean: f32,
    low: [f32; 3],
    top: [f32; 3],
    bright: f32,
    seed: u32,
}

const CURTAINS: [Curtain; 3] = [
    Curtain { rim: (0.92, 0.40), bend: 0.16, swing: 0.16, high: 0.64, lean: 0.10, low: [255.0, 70.0, 200.0], top: [110.0, 60.0, 255.0], bright: 1.05, seed: 11 },
    Curtain { rim: (0.60, 0.80), bend: -0.10, swing: 0.20, high: 0.42, lean: -0.06, low: [230.0, 90.0, 255.0], top: [60.0, 80.0, 255.0], bright: 0.5, seed: 23 },
    Curtain { rim: (0.97, 0.99), bend: 0.04, swing: 0.10, high: 0.30, lean: 0.04, low: [110.0, 255.0, 200.0], top: [120.0, 80.0, 255.0], bright: 0.16, seed: 37 },
];

impl Curtain {
    /// Its light at a place: how much, and of which colour.
    fn light(&self, x: f32, y: f32) -> (f32, [f32; 3]) {
        let rim = self.rim.0 + (self.rim.1 - self.rim.0) * x + self.bend * (x * std::f32::consts::PI).sin() + self.swing * (uneven(x, self.seed, 3, 3) - 0.5);
        // (the place along the curtain this point's ray stands on)
        let along = x + (rim - y) * self.lean;
        let rays = ((uneven(along, self.seed + 1, 26, 4) - 0.30) * 2.3).clamp(0.0, 1.0).powf(1.4);
        let swell = 0.25 + 0.75 * uneven(along, self.seed + 3, 4, 2).powf(1.3);
        let up = (rim - y) / (self.high * (0.55 + 0.9 * uneven(along, self.seed + 2, 7, 2)));
        // (above the rim the rays fade out slowly; below it the light ends soon, but softly)
        let fades = if up >= 0.0 { (-up * 2.6).exp() * (1.0 - up).clamp(0.0, 1.0).powf(0.8) } else { (up * 11.0).exp() };
        let mix = (up * 1.15).clamp(0.0, 1.0).powf(0.8);
        (fades * (0.25 + 0.75 * rays) * swell * self.bright, [0, 1, 2].map(|part| self.low[part] + (self.top[part] - self.low[part]) * mix))
    }
}

/// The colour of a place in the picture, each part 0 to 255: `x` from the left, `y` from the top, both 0 to 1.
pub fn colour(x: f32, y: f32) -> [f32; 3] {
    // The sky: nearly black at the top, navy further down, a breath of violet at the horizon.
    let (top, middle, low) = ([3.0, 3.0, 10.0], [7.0, 9.0, 30.0], [18.0, 13.0, 48.0]);
    let mut all: [f32; 3] = [0, 1, 2].map(|part| if y < 0.55 { top[part] + (middle[part] - top[part]) * (y / 0.55) } else { middle[part] + (low[part] - middle[part]) * ((y - 0.55) / 0.45) });
    for curtain in &CURTAINS {
        let (much, of) = curtain.light(x, y);
        all = [0, 1, 2].map(|part| all[part] + of[part] * much);
    }
    // (a little of its light hangs low in the sky)
    let haze = (-((y - 0.92) / 0.25).powi(2)).exp() * (0.5 + 0.5 * uneven(x, 5, 3, 2)) * 0.25;
    // (darker towards the top left, where the page's heading stands)
    let shade = 0.45 + 0.55 * (x * 0.55 + y * 0.85).clamp(0.0, 1.0);
    let hazy = [60.0, 20.0, 100.0];
    // (bright places roll off softly instead of burning out)
    [0, 1, 2].map(|part| 255.0 * (1.0 - (-(all[part] + hazy[part] * haze) * shade / 255.0 * 1.3).exp()))
}

/// The whole picture: red, green, blue and cover for each point, row by row.
pub fn picture() -> Vec<u8> {
    let mut out = Vec::with_capacity(SIZE.0 * SIZE.1 * 4);
    for row in 0..SIZE.1 {
        for column in 0..SIZE.0 {
            let [r, g, b] = colour(column as f32 / (SIZE.0 - 1) as f32, row as f32 / (SIZE.1 - 1) as f32);
            out.extend_from_slice(&[r as u8, g as u8, b as u8, 255]);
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
    fn the_sky_is_dark_above_and_the_aurora_is_purple() {
        // The top of the sky: nearly black, everywhere.
        for step in 0..20 {
            let [r, g, b] = colour(step as f32 / 19.0, 0.02);
            assert!(r < 24.0 && g < 24.0 && b < 40.0, "{r} {g} {b}");
        }
        // The aurora: somewhere in the picture a bright place, more red and blue than green.
        let brightest = (0..SIZE.1).step_by(3).flat_map(|row| (0..SIZE.0).step_by(3).map(move |column| colour(column as f32 / (SIZE.0 - 1) as f32, row as f32 / (SIZE.1 - 1) as f32))).max_by(|a, b| (a[0] + a[2]).total_cmp(&(b[0] + b[2]))).expect("a picture");
        assert!(brightest[0] > 150.0 && brightest[2] > 150.0 && brightest[1] < brightest[0] * 0.8, "{brightest:?}");
        // The top left, where the heading stands, stays dark enough for white writing.
        for (x, y) in [(0.05, 0.05), (0.2, 0.1), (0.35, 0.08)] {
            let [r, g, b] = colour(x, y);
            assert!(0.3 * r + 0.6 * g + 0.1 * b < 40.0);
        }
    }

    #[test]
    fn the_picture_is_the_same_every_time() {
        assert_eq!(picture(), picture());
        assert_eq!(picture().len(), SIZE.0 * SIZE.1 * 4);
        assert!(stars().len() > 120 && stars().iter().all(|(x, y, ..)| !(*x < 0.5 && *y < 0.14)));
    }
}
