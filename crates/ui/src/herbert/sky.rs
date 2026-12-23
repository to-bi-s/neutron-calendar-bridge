//! Herbert's night sky (2.0.0): the large constellations that are really up at this hour, for where the computer is,
//! drawn as they stand in the sky there (Orion upright in the north, on his head in the south, the Plough turning
//! round the pole through the night). The place comes from the system's time zone, as no one is asked for their
//! location; a zone this does not know is central Germany.
//!
//! Plain arithmetic: the stars' places are fixed numbers (right ascension in hours, declination in degrees, to about
//! a degree); the hour angle comes from the sidereal time, the height from the usual triangle. No clock is read here.

use std::fmt::Write as _;

/// One star: right ascension (hours), declination (degrees), how bright (0 brightest), its tint.
type Star = (f64, f64, u8, Tint);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tint {
    White,
    Warm,
    Cool,
}

use Tint::{Cool, Warm, White};

pub struct Constellation {
    /// The key of his line (texts: sky.<name>).
    pub name: &'static str,
    stars: &'static [Star],
    /// Pairs of stars joined by a line.
    lines: &'static [(usize, usize)],
}

pub static CONSTELLATIONS: [Constellation; 14] = [
    Constellation {
        name: "orion",
        // Betelgeuse, Bellatrix, Alnitak, Alnilam, Mintaka, Saiph, Rigel, Meissa
        stars: &[(5.92, 7.4, 0, Warm), (5.42, 6.35, 1, White), (5.68, -1.94, 1, White), (5.60, -1.2, 1, White), (5.53, -0.3, 1, White), (5.80, -9.67, 1, White), (5.24, -8.2, 0, Cool), (5.59, 9.93, 2, White)],
        lines: &[(0, 1), (0, 2), (1, 4), (2, 3), (3, 4), (2, 5), (4, 6), (5, 6), (0, 7), (1, 7)],
    },
    Constellation {
        name: "taurus",
        // Aldebaran, Elnath, Zeta, Epsilon, Gamma, Lambda, and four of the Pleiades
        stars: &[(4.60, 16.51, 0, Warm), (5.44, 28.61, 1, White), (5.63, 21.14, 2, White), (4.48, 19.18, 2, White), (4.33, 15.63, 2, White), (4.01, 12.49, 2, White), (3.79, 24.1, 2, Cool), (3.76, 24.4, 2, Cool), (3.82, 24.5, 2, Cool), (3.75, 23.9, 2, Cool)],
        lines: &[(1, 3), (3, 4), (4, 0), (0, 2), (4, 5)],
    },
    Constellation {
        name: "gemini",
        // Castor, Pollux, Alhena, Mebsuta, Tejat, Wasat
        stars: &[(7.58, 31.89, 1, White), (7.76, 28.03, 0, Warm), (6.63, 16.4, 1, White), (6.73, 25.13, 2, White), (6.38, 22.51, 2, White), (7.34, 21.98, 2, White)],
        lines: &[(0, 1), (0, 3), (3, 4), (1, 5), (5, 2)],
    },
    Constellation {
        name: "canisMajor",
        // Sirius, Mirzam, Wezen, Adhara, Aludra
        stars: &[(6.75, -16.72, 0, Cool), (6.38, -17.96, 2, White), (7.14, -26.39, 1, White), (6.98, -28.97, 1, White), (7.40, -29.3, 2, White)],
        lines: &[(1, 0), (0, 2), (2, 4), (2, 3)],
    },
    Constellation {
        name: "leo",
        // Regulus, Eta, Algieba, Adhafera, Mu, Epsilon, Denebola, Zosma, Chertan
        stars: &[(10.14, 11.97, 0, Cool), (10.12, 16.76, 2, White), (10.33, 19.84, 1, Warm), (10.28, 23.42, 2, White), (9.88, 26.0, 2, White), (9.76, 23.77, 2, White), (11.82, 14.57, 1, White), (11.24, 20.52, 2, White), (11.24, 15.43, 2, White)],
        lines: &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (2, 7), (7, 6), (6, 8), (8, 0), (7, 8)],
    },
    Constellation {
        name: "plough",
        // Dubhe, Merak, Phecda, Megrez, Alioth, Mizar, Alkaid (the seven of the Great Bear)
        stars: &[(11.06, 61.75, 1, Warm), (11.03, 56.38, 1, White), (11.90, 53.69, 1, White), (12.26, 57.03, 2, White), (12.90, 55.96, 1, White), (13.40, 54.93, 1, White), (13.79, 49.31, 1, White)],
        lines: &[(0, 1), (1, 2), (2, 3), (3, 0), (3, 4), (4, 5), (5, 6)],
    },
    Constellation {
        name: "bootes",
        // Arcturus, Izar, Delta, Nekkar, Seginus, Rho, Muphrid
        stars: &[(14.26, 19.18, 0, Warm), (14.75, 27.07, 2, White), (15.26, 33.31, 2, White), (15.03, 40.39, 2, White), (14.53, 38.31, 2, White), (14.53, 30.37, 2, White), (13.91, 18.4, 2, White)],
        lines: &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 0), (0, 6)],
    },
    Constellation {
        name: "lyra",
        // Vega, Zeta, Sheliak, Sulafat, Delta
        stars: &[(18.62, 38.78, 0, Cool), (18.75, 37.6, 2, White), (18.83, 33.36, 2, White), (18.98, 32.69, 2, White), (18.91, 36.9, 2, White)],
        lines: &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 1)],
    },
    Constellation {
        name: "cygnus",
        // Deneb, Sadr, Albireo, Gienah, Delta, Eta
        stars: &[(20.69, 45.28, 0, White), (20.37, 40.26, 1, White), (19.51, 27.96, 2, Warm), (20.77, 33.97, 1, White), (19.75, 45.13, 2, White), (19.94, 35.08, 2, White)],
        lines: &[(0, 1), (1, 5), (5, 2), (3, 1), (1, 4)],
    },
    Constellation {
        name: "aquila",
        // Altair, Tarazed, Alshain, Delta, Lambda, Zeta, Theta
        stars: &[(19.85, 8.87, 0, White), (19.77, 10.61, 2, Warm), (19.92, 6.41, 2, White), (19.42, 3.11, 2, White), (19.10, -4.88, 2, White), (19.09, 13.86, 2, White), (20.19, -0.82, 2, White)],
        lines: &[(1, 0), (0, 2), (0, 3), (3, 4), (5, 3), (3, 6)],
    },
    Constellation {
        name: "scorpius",
        // Antares, Graffias, Dschubba, Pi, Sigma, Tau, Epsilon, Mu, Zeta, Eta, Theta, Iota, Kappa, Shaula
        stars: &[
            (16.49, -26.43, 0, Warm), (16.09, -19.8, 2, White), (16.0, -22.62, 1, White), (15.98, -26.11, 2, White), (16.35, -25.59, 2, White), (16.6, -28.22, 2, White), (16.84, -34.29, 1, White), (16.86, -38.05, 2, White),
            (16.9, -42.36, 2, White), (17.2, -43.24, 2, White), (17.62, -43.0, 1, White), (17.79, -40.13, 2, White), (17.71, -39.03, 2, White), (17.56, -37.1, 1, White),
        ],
        lines: &[(1, 2), (2, 3), (2, 4), (4, 0), (0, 5), (5, 6), (6, 7), (7, 8), (8, 9), (9, 10), (10, 11), (11, 12), (12, 13)],
    },
    Constellation {
        name: "pegasus",
        // Markab, Scheat, Algenib, Alpheratz, Enif, Homam, Biham
        stars: &[(23.08, 15.2, 1, White), (23.06, 28.08, 1, Warm), (0.22, 15.18, 2, White), (0.14, 29.09, 1, White), (21.74, 9.88, 1, Warm), (22.69, 10.83, 2, White), (22.17, 6.2, 2, White)],
        lines: &[(0, 1), (1, 3), (3, 2), (2, 0), (0, 5), (5, 6), (6, 4)],
    },
    Constellation {
        name: "cassiopeia",
        // Caph, Schedar, Gamma, Ruchbah, Segin
        stars: &[(0.15, 59.15, 1, White), (0.675, 56.54, 1, Warm), (0.945, 60.72, 1, Cool), (1.43, 60.24, 2, White), (1.91, 63.67, 2, White)],
        lines: &[(0, 1), (1, 2), (2, 3), (3, 4)],
    },
    Constellation {
        name: "southernCross",
        // Acrux, Mimosa, Gacrux, Delta, and the two pointers: Rigil Kentaurus, Hadar
        stars: &[(12.44, -63.1, 0, Cool), (12.8, -59.69, 0, Cool), (12.52, -57.11, 1, Warm), (12.25, -58.75, 2, White), (14.66, -60.83, 0, Warm), (14.06, -60.37, 0, Cool)],
        lines: &[(0, 2), (1, 3), (4, 5)],
    },
];

impl Constellation {
    /// Its middle: right ascension (hours) and declination (degrees).
    fn middle(&self) -> (f64, f64) {
        // (right ascension goes round: counted from the first star, so that a figure across 0 h holds together)
        let first = self.stars[0].0;
        let around = |ra: f64| (ra - first + 36.0) % 24.0 - 12.0;
        let (low, high) = self.stars.iter().fold((f64::MAX, f64::MIN), |(low, high), star| (low.min(around(star.0)), high.max(around(star.0))));
        let (south, north) = self.stars.iter().fold((f64::MAX, f64::MIN), |(south, north), star| (south.min(star.1), north.max(star.1)));
        ((first + (low + high) / 2.0 + 24.0) % 24.0, (south + north) / 2.0)
    }
}

/// Where the computer is, roughly: latitude and longitude in degrees (north and east are positive), from the name
/// of its time zone. Unknown: central Germany.
pub fn place_of(zone: &str) -> (f64, f64) {
    const HOME: (f64, f64) = (50.9, 10.0);
    const PLACES: [(&str, (f64, f64)); 74] = [
        ("Europe/Berlin", HOME), ("Europe/Amsterdam", (52.4, 4.9)), ("Europe/Brussels", (50.8, 4.4)), ("Europe/Paris", (48.9, 2.3)), ("Europe/Madrid", (40.4, -3.7)), ("Europe/Rome", (41.9, 12.5)),
        ("Europe/Vienna", (48.2, 16.4)), ("Europe/Zurich", (47.4, 8.5)), ("Europe/London", (51.5, -0.1)), ("Europe/Dublin", (53.3, -6.3)), ("Europe/Lisbon", (38.7, -9.1)), ("Europe/Copenhagen", (55.7, 12.6)),
        ("Europe/Stockholm", (59.3, 18.1)), ("Europe/Oslo", (59.9, 10.8)), ("Europe/Helsinki", (60.2, 24.9)), ("Europe/Warsaw", (52.2, 21.0)), ("Europe/Prague", (50.1, 14.4)), ("Europe/Budapest", (47.5, 19.0)),
        ("Europe/Athens", (38.0, 23.7)), ("Europe/Istanbul", (41.0, 29.0)), ("Europe/Kyiv", (50.5, 30.5)), ("Europe/Kiev", (50.5, 30.5)), ("Europe/Moscow", (55.8, 37.6)), ("Europe/Bucharest", (44.4, 26.1)),
        ("Europe/Luxembourg", (49.6, 6.1)), ("Atlantic/Reykjavik", (64.1, -21.9)), ("Atlantic/Canary", (28.1, -15.4)),
        ("America/New_York", (40.7, -74.0)), ("America/Toronto", (43.7, -79.4)), ("America/Chicago", (41.9, -87.6)), ("America/Denver", (39.7, -105.0)), ("America/Phoenix", (33.4, -112.1)),
        ("America/Los_Angeles", (34.1, -118.2)), ("America/Vancouver", (49.3, -123.1)), ("America/Anchorage", (61.2, -149.9)), ("Pacific/Honolulu", (21.3, -157.9)), ("America/Mexico_City", (19.4, -99.1)),
        ("America/Bogota", (4.7, -74.1)), ("America/Lima", (-12.0, -77.0)), ("America/Santiago", (-33.4, -70.7)), ("America/Argentina/Buenos_Aires", (-34.6, -58.4)), ("America/Buenos_Aires", (-34.6, -58.4)),
        ("America/Sao_Paulo", (-23.5, -46.6)), ("America/Halifax", (44.6, -63.6)), ("America/Edmonton", (53.5, -113.5)), ("America/Winnipeg", (49.9, -97.1)),
        ("Africa/Cairo", (30.0, 31.2)), ("Africa/Johannesburg", (-26.2, 28.0)), ("Africa/Lagos", (6.5, 3.4)), ("Africa/Nairobi", (-1.3, 36.8)), ("Africa/Casablanca", (33.6, -7.6)), ("Africa/Algiers", (36.8, 3.1)),
        ("Asia/Jerusalem", (31.8, 35.2)), ("Asia/Dubai", (25.2, 55.3)), ("Asia/Riyadh", (24.7, 46.7)), ("Asia/Tehran", (35.7, 51.4)), ("Asia/Karachi", (24.9, 67.0)), ("Asia/Kolkata", (22.6, 88.4)),
        ("Asia/Calcutta", (22.6, 88.4)), ("Asia/Dhaka", (23.8, 90.4)), ("Asia/Bangkok", (13.8, 100.5)), ("Asia/Jakarta", (-6.2, 106.8)), ("Asia/Singapore", (1.4, 103.8)), ("Asia/Hong_Kong", (22.3, 114.2)),
        ("Asia/Shanghai", (31.2, 121.5)), ("Asia/Taipei", (25.0, 121.6)), ("Asia/Seoul", (37.6, 127.0)), ("Asia/Tokyo", (35.7, 139.7)), ("Asia/Manila", (14.6, 121.0)),
        ("Australia/Perth", (-31.9, 115.9)), ("Australia/Adelaide", (-34.9, 138.6)), ("Australia/Sydney", (-33.9, 151.2)), ("Australia/Melbourne", (-37.8, 145.0)), ("Pacific/Auckland", (-36.8, 174.8)),
    ];
    PLACES.iter().find(|(name, _)| *name == zone).map_or(HOME, |(_, place)| *place)
}

/// The sidereal time at a longitude (hours), `days` after noon of 1 January 2000 in universal time.
fn sidereal(days: f64, longitude: f64) -> f64 {
    (18.697_374_558 + 24.065_709_824_419_08 * days + longitude / 15.0).rem_euclid(24.0)
}

/// A constellation in the sky of a place at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub index: usize,
    /// Degrees above the horizon.
    pub height: f64,
    /// Hours west of the meridian (negative: east of it, still rising).
    pub west: f64,
    /// How far it is turned from upright, clockwise, in degrees.
    pub turned: f64,
}

/// How every constellation stands. `days`: after noon of 1 January 2000 in universal time.
pub fn seen(days: f64, latitude: f64, longitude: f64) -> Vec<Seen> {
    let time = sidereal(days, longitude);
    let phi = latitude.to_radians();
    CONSTELLATIONS
        .iter()
        .enumerate()
        .map(|(index, constellation)| {
            let (ra, dec) = constellation.middle();
            let west = (time - ra + 36.0) % 24.0 - 12.0;
            let (hour_angle, delta) = ((west * 15.0).to_radians(), dec.to_radians());
            let height = (phi.sin() * delta.sin() + phi.cos() * delta.cos() * hour_angle.cos()).asin().to_degrees();
            // the angle between "north" and "up" at the star, as the sky turns
            let turned = hour_angle.sin().atan2(phi.tan() * delta.cos() - delta.sin() * hour_angle.cos()).to_degrees();
            Seen { index, height, west, turned }
        })
        .collect()
}

/// The two to show: the highest (the best known a little before the others), and the next that is not right beside it; the one further east on
/// the left (as one sees them facing the side of the sky they are in). Nothing that is lower than a fifth of the way up.
pub fn tonight(days: f64, latitude: f64, longitude: f64) -> Vec<Seen> {
    // (the best known count for more than their height: Orion is the winter's figure even when the Twins stand higher)
    let known = |one: &Seen| match CONSTELLATIONS[one.index].name {
        "orion" => 30.0,
        "southernCross" => 20.0,
        "scorpius" => 15.0,
        "plough" => 8.0,
        "cassiopeia" | "leo" | "cygnus" => 5.0,
        _ => 0.0,
    };
    let mut up: Vec<Seen> = seen(days, latitude, longitude).into_iter().filter(|one| one.height >= 18.0).collect();
    up.sort_by(|a, b| (b.height + known(b)).total_cmp(&(a.height + known(a))));
    let Some(first) = up.first().copied() else { return Vec::new() };
    let apart = |a: &Seen, b: &Seen| ((a.west - b.west + 36.0) % 24.0 - 12.0).abs();
    let second = up.iter().skip(1).find(|other| apart(other, &first) >= 1.5).copied();
    let mut pair = vec![first];
    pair.extend(second);
    pair.sort_by(|a, b| a.west.total_cmp(&b.west));
    pair
}

/// One constellation, drawn around (0, 0) within about `size` units, turned as it stands.
pub fn drawing(one: &Seen, size: f64) -> String {
    let constellation = &CONSTELLATIONS[one.index];
    let (ra0, dec0) = constellation.middle();
    let squeeze = dec0.to_radians().cos();
    // degrees east (to the left) and north (up) of the middle
    let places: Vec<(f64, f64)> = constellation.stars.iter().map(|star| (-((star.0 - ra0 + 36.0) % 24.0 - 12.0) * 15.0 * squeeze, -(star.1 - dec0))).collect();
    let span = places.iter().fold(0.0_f64, |span, (x, y)| span.max(x.abs()).max(y.abs())) * 2.0;
    let scale = (size / span.max(1.0)).min(3.4);
    let mut inner = String::new();
    for (from, to) in constellation.lines {
        let _ = write!(inner, r#"<path class="hn-sky-line" d="M{:.1} {:.1} L{:.1} {:.1}"/>"#, places[*from].0 * scale, places[*from].1 * scale, places[*to].0 * scale, places[*to].1 * scale);
    }
    for (index, star) in constellation.stars.iter().enumerate() {
        let tint = match star.3 {
            White => "",
            Warm => " hn-warm",
            Cool => " hn-cool",
        };
        let _ = write!(inner, r#"<circle class="hn-sky-star{tint}" cx="{:.1}" cy="{:.1}" r="{}"/>"#, places[index].0 * scale, places[index].1 * scale, [1.5, 1.05, 0.75][star.2.min(2) as usize]);
    }
    format!(r#"<g class="hn-constellation hn-sky-{}" transform="rotate({:.0})">{inner}</g>"#, constellation.name, one.turned)
}

/// Where the two constellations stand in his card (their middles).
pub const SPOTS: [(f64, f64); 2] = [(30.0, -11.0), (171.0, -14.0)];

/// The night sky of a moment and place, for the layer behind him: at most two constellations, left and right of him.
pub fn markup(days: f64, latitude: f64, longitude: f64) -> String {
    let pair = tonight(days, latitude, longitude);
    // (in the sky above his head, half way up: his card shows 71.5 units of sky above his frame, and they are 42
    // tall, so they reach from about his horn's tip to well below the card's upper edge)
    let spots: &[(f64, f64)] = if pair.len() == 1 { &[SPOTS[0]] } else { &SPOTS };
    let inner: String = pair.iter().zip(spots).map(|(one, (x, y))| format!(r#"<g transform="translate({x} {y})" data-tell="{}"><circle class="hn-hit" r="20"/>{}</g>"#, CONSTELLATIONS[one.index].name, drawing(one, 42.0))).collect();
    format!(r#"<g class="hn-sky">{inner}</g>"#)
}

/// The names of those shown (for his line).
pub fn names(days: f64, latitude: f64, longitude: f64) -> Vec<&'static str> {
    tonight(days, latitude, longitude).iter().map(|one| CONSTELLATIONS[one.index].name).collect()
}

// ─── The sun, the moon and the light ─────────────────────────────────────────────────────────────────────────────────

/// Where something stands in the sky of a place: degrees above the horizon, and degrees round from the south towards
/// the west (so the east is negative, the north is 180).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub height: f64,
    pub round: f64,
}

fn stand(right_ascension: f64, declination: f64, days: f64, latitude: f64, longitude: f64) -> Stand {
    let hour_angle = (sidereal(days, longitude) * 15.0).to_radians() - right_ascension;
    let (phi, delta) = (latitude.to_radians(), declination);
    Stand {
        height: (phi.sin() * delta.sin() + phi.cos() * delta.cos() * hour_angle.cos()).asin().to_degrees(),
        round: hour_angle.sin().atan2(hour_angle.cos() * phi.sin() - delta.tan() * phi.cos()).to_degrees(),
    }
}

/// The tilt of the Earth's axis, in radians.
const TILT: f64 = 0.409_09;

/// How far the clocks of the stars' tables run ahead of ours in these decades (72 seconds), in days.
const AHEAD: f64 = 72.0 / 86_400.0;

/// The sun's place along its yearly path as it is seen, in radians (to a few thousandths of a degree), and how far
/// it is, in its mean distances.
fn sun_place(days: f64) -> (f64, f64) {
    let centuries = (days + AHEAD) / 36_525.0;
    let mean = (357.529_11 + 35_999.050_29 * centuries).to_radians();
    let centre = (1.914_602 - 0.004_817 * centuries) * mean.sin() + (0.019_993 - 0.000_101 * centuries) * (2.0 * mean).sin() + 0.000_289 * (3.0 * mean).sin();
    let flat = 0.016_708_634 - 0.000_042_037 * centuries;
    let far = 1.000_001_018 * (1.0 - flat * flat) / (1.0 + flat * (mean + centre.to_radians()).cos());
    // (the last number: its light takes eight minutes, in which the Earth has moved on)
    ((280.466_46 + 36_000.769_83 * centuries + centre - 0.005_69).to_radians(), far)
}

/// The larger terms of the moon's place along the sun's path (Meeus, Astronomical Algorithms, chapter 47): how often
/// each of the four angles counts (the moon's distance from the sun, the sun's place in its year, the moon's place in
/// its month, the moon's distance from where its path crosses the sun's), then the size of the swing along the path
/// (millionths of a degree) and in the distance (metres).
const MOON_ALONG: [([i8; 4], f64, f64); 34] = [
    ([0, 0, 1, 0], 6_288_774.0, -20_905_355.0),
    ([2, 0, -1, 0], 1_274_027.0, -3_699_111.0),
    ([2, 0, 0, 0], 658_314.0, -2_955_968.0),
    ([0, 0, 2, 0], 213_618.0, -569_925.0),
    ([0, 1, 0, 0], -185_116.0, 48_888.0),
    ([0, 0, 0, 2], -114_332.0, -3_149.0),
    ([2, 0, -2, 0], 58_793.0, 246_158.0),
    ([2, -1, -1, 0], 57_066.0, -152_138.0),
    ([2, 0, 1, 0], 53_322.0, -170_733.0),
    ([2, -1, 0, 0], 45_758.0, -204_586.0),
    ([0, 1, -1, 0], -40_923.0, -129_620.0),
    ([1, 0, 0, 0], -34_720.0, 108_743.0),
    ([0, 1, 1, 0], -30_383.0, 104_755.0),
    ([2, 0, 0, -2], 15_327.0, 10_321.0),
    ([0, 0, 1, 2], -12_528.0, 0.0),
    ([0, 0, 1, -2], 10_980.0, 79_661.0),
    ([4, 0, -1, 0], 10_675.0, -34_782.0),
    ([0, 0, 3, 0], 10_034.0, -23_210.0),
    ([4, 0, -2, 0], 8_548.0, -21_636.0),
    ([2, 1, -1, 0], -7_888.0, 24_208.0),
    ([2, 1, 0, 0], -6_766.0, 30_824.0),
    ([1, 0, -1, 0], -5_163.0, -8_379.0),
    ([1, 1, 0, 0], 4_987.0, -16_675.0),
    ([2, -1, 1, 0], 4_036.0, -12_831.0),
    ([2, 0, 2, 0], 3_994.0, -10_445.0),
    ([4, 0, 0, 0], 3_861.0, -11_650.0),
    ([2, 0, -3, 0], 3_665.0, 14_403.0),
    ([0, 1, -2, 0], -2_689.0, -7_003.0),
    ([2, 0, -1, 2], -2_602.0, 0.0),
    ([2, -1, -2, 0], 2_390.0, 10_056.0),
    ([1, 0, 1, 0], -2_348.0, 6_322.0),
    ([2, -2, 0, 0], 2_236.0, -9_884.0),
    ([0, 1, 2, 0], -2_120.0, 5_751.0),
    ([0, 2, 0, 0], -2_069.0, 0.0),
];

/// The same for the moon's place above or below the sun's path (millionths of a degree).
const MOON_ABOVE: [([i8; 4], f64); 30] = [
    ([0, 0, 0, 1], 5_128_122.0),
    ([0, 0, 1, 1], 280_602.0),
    ([0, 0, 1, -1], 277_693.0),
    ([2, 0, 0, -1], 173_237.0),
    ([2, 0, -1, 1], 55_413.0),
    ([2, 0, -1, -1], 46_271.0),
    ([2, 0, 0, 1], 32_573.0),
    ([0, 0, 2, 1], 17_198.0),
    ([2, 0, 1, -1], 9_266.0),
    ([0, 0, 2, -1], 8_822.0),
    ([2, -1, 0, -1], 8_216.0),
    ([2, 0, -2, -1], 4_324.0),
    ([2, 0, 1, 1], 4_200.0),
    ([2, 1, 0, -1], -3_359.0),
    ([2, -1, -1, 1], 2_463.0),
    ([2, -1, 0, 1], 2_211.0),
    ([2, -1, -1, -1], 2_065.0),
    ([0, 1, -1, -1], -1_870.0),
    ([4, 0, -1, -1], 1_828.0),
    ([0, 1, 0, 1], -1_794.0),
    ([0, 0, 0, 3], -1_749.0),
    ([0, 1, -1, 1], -1_565.0),
    ([1, 0, 0, 1], -1_491.0),
    ([0, 1, 1, 1], -1_475.0),
    ([0, 1, 1, -1], -1_410.0),
    ([0, 1, 0, -1], -1_344.0),
    ([1, 0, 0, -1], -1_335.0),
    ([0, 0, 3, 1], 1_107.0),
    ([4, 0, 0, -1], 1_021.0),
    ([4, 0, -1, 1], 833.0),
];

/// The moon's place: along the sun's path and above it, in radians (to a few hundredths of a degree: a tenth of its
/// own width, which is what an eclipse needs), and how far it is, in kilometres.
fn moon_place(days: f64) -> (f64, f64, f64) {
    let centuries = (days + AHEAD) / 36_525.0;
    let mean = (218.316_447_7 + 481_267.881_234_21 * centuries).to_radians();
    let angles = [297.850_192_1 + 445_267.111_403_4 * centuries, 357.529_109_2 + 35_999.050_290_9 * centuries, 134.963_396_4 + 477_198.867_505_5 * centuries, 93.272_095_0 + 483_202.017_523_3 * centuries].map(f64::to_radians);
    let angle = |by: &[i8; 4]| by.iter().zip(angles).map(|(times, angle)| f64::from(*times) * angle).sum::<f64>();
    // (the sun's own swing is slowly getting smaller)
    let fading = |by: &[i8; 4]| (1.0 - 0.002_516 * centuries).powi(i32::from(by[1].abs()));
    let (mut along, mut far, mut above) = (0.0, 0.0, 0.0);
    for (by, sine, cosine) in &MOON_ALONG {
        along += sine * fading(by) * angle(by).sin();
        far += cosine * fading(by) * angle(by).cos();
    }
    for (by, sine) in &MOON_ABOVE {
        above += sine * fading(by) * angle(by).sin();
    }
    // (Venus, Jupiter and the Earth's shape pull at it too)
    let (venus, jupiter, shape) = ((119.75 + 131.849 * centuries).to_radians(), (53.09 + 479_264.290 * centuries).to_radians(), (313.45 + 481_266.484 * centuries).to_radians());
    along += 3_958.0 * venus.sin() + 1_962.0 * (mean - angles[3]).sin() + 318.0 * jupiter.sin();
    above += -2_235.0 * mean.sin() + 382.0 * shape.sin() + 175.0 * (venus - angles[3]).sin() + 175.0 * (venus + angles[3]).sin() + 127.0 * (mean - angles[2]).sin() - 115.0 * (mean + angles[2]).sin();
    (mean + (along / 1e6).to_radians(), (above / 1e6).to_radians(), 385_000.56 + far / 1000.0)
}

/// From a place along the sun's path (and above it) to a place in the sky's own grid: right ascension and
/// declination, in radians.
fn equatorial(along: f64, above: f64) -> (f64, f64) {
    ((along.sin() * TILT.cos() - above.tan() * TILT.sin()).atan2(along.cos()), (above.sin() * TILT.cos() + above.cos() * TILT.sin() * along.sin()).asin())
}

/// Seen from a place on the Earth's surface instead of from its middle: the moon is near enough for that to shift it
/// by up to a degree, twice its own width. `parallax`: the Earth's radius seen from there, in radians.
fn from_the_ground(ascension: f64, declination: f64, parallax: f64, days: f64, latitude: f64, longitude: f64) -> (f64, f64) {
    let hour_angle = (sidereal(days, longitude) * 15.0).to_radians() - ascension;
    // (the Earth is a little flat)
    let flat = (0.996_647_19 * latitude.to_radians().tan()).atan();
    let (up, out) = (0.996_647_19 * flat.sin(), flat.cos());
    let below = declination.cos() - out * parallax.sin() * hour_angle.cos();
    let shift = (-out * parallax.sin() * hour_angle.sin()).atan2(below);
    (ascension + shift, ((declination.sin() - up * parallax.sin()) * shift.cos()).atan2(below))
}

/// How far two places in the sky are apart, in radians.
fn apart(one: (f64, f64), other: (f64, f64)) -> f64 {
    let cosine = one.1.sin() * other.1.sin() + one.1.cos() * other.1.cos() * (one.0 - other.0).cos();
    if cosine > 0.999 {
        // (close together: the cosine is too flat there to tell)
        let round = (one.0 - other.0).sin().atan2((one.0 - other.0).cos()) * ((one.1 + other.1) / 2.0).cos();
        round.hypot(one.1 - other.1)
    } else {
        cosine.clamp(-1.0, 1.0).acos()
    }
}

/// From one stand towards another, as he sees it: to the right and upwards, so long in all.
fn towards(from: Stand, to: Stand, long: f64) -> (f64, f64) {
    let round = (to.round - from.round + 540.0).rem_euclid(360.0) - 180.0;
    let (right, up) = (round * from.height.to_radians().cos(), to.height - from.height);
    let length = right.hypot(up).max(1e-9);
    (right / length * long, up / length * long)
}

/// One disc of the sky before another: the Earth's shadow on the moon, or the moon before the sun.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eclipse {
    /// How much of the covered disc's width is covered: 0 when the two just touch, 1 when it is all in (the moon in
    /// the shadow) or all covered (the sun by the moon); a ring of sun round the moon stays below 1.
    pub deep: f64,
    /// The moon all in the shadow (a blood moon); or the moon wholly in front of the sun (the sun gone, or a ring).
    pub whole: bool,
    /// Where the covering disc's middle lies from the covered one's, in the covered one's radii: to the right, up.
    pub right: f64,
    pub up: f64,
    /// The covering disc's radius, in the covered one's.
    pub size: f64,
}

/// The planets one sees without a glass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Planet {
    Mercury,
    Venus,
    Mars,
    Jupiter,
    Saturn,
}

pub const PLANETS: [Planet; 5] = [Planet::Mercury, Planet::Venus, Planet::Mars, Planet::Jupiter, Planet::Saturn];

impl Planet {
    /// The key of his line (texts: sky.<name>) and of its drawing.
    pub fn name(self) -> &'static str {
        match self {
            Planet::Mercury => "mercury",
            Planet::Venus => "venus",
            Planet::Mars => "mars",
            Planet::Jupiter => "jupiter",
            Planet::Saturn => "saturn",
        }
    }
}

/// The planets' paths round the sun at the start of 2000 and how they change in a hundred years (the Jet Propulsion
/// Laboratory's "approximate positions of the planets", good to a small part of a degree until 2050): half the long
/// axis in sun-distances, how far from round, and in degrees the tilt against the Earth's path, the mean place along
/// the path, the place of the point nearest the sun, and the place where it crosses the Earth's path. Mercury,
/// Venus, the Earth (with its moon), Mars, Jupiter, Saturn.
type Path = ([f64; 6], [f64; 6]);
const PATHS: [Path; 6] = [
    ([0.387_099_27, 0.205_635_93, 7.004_979_02, 252.250_323_50, 77.457_796_28, 48.330_765_93], [0.000_000_37, 0.000_019_06, -0.005_947_49, 149_472.674_111_75, 0.160_476_89, -0.125_340_81]),
    ([0.723_335_66, 0.006_776_72, 3.394_676_05, 181.979_099_50, 131.602_467_18, 76.679_842_55], [0.000_003_90, -0.000_041_07, -0.000_788_90, 58_517.815_387_29, 0.002_683_29, -0.277_694_18]),
    ([1.000_002_61, 0.016_711_23, -0.000_015_31, 100.464_571_66, 102.937_681_93, 0.0], [0.000_005_62, -0.000_043_92, -0.012_946_68, 35_999.372_449_81, 0.323_273_64, 0.0]),
    ([1.523_710_34, 0.093_394_10, 1.849_691_42, -4.553_432_05, -23.943_629_59, 49.559_538_91], [0.000_018_47, 0.000_078_82, -0.008_131_31, 19_140.302_684_99, 0.444_410_88, -0.292_573_43]),
    ([5.202_887_00, 0.048_386_24, 1.304_396_95, 34.396_440_51, 14.728_479_83, 100.473_909_09], [-0.000_116_07, -0.000_132_53, -0.001_837_14, 3_034.746_127_75, 0.212_526_68, 0.204_691_06]),
    ([9.536_675_94, 0.053_861_79, 2.485_991_87, 49.954_244_23, 92.598_878_31, 113.662_424_48], [-0.001_250_60, -0.000_509_91, 0.001_936_09, 1_222.493_622_01, -0.418_972_16, -0.288_677_94]),
];

/// Where a planet is on its path: seen from the sun, in the grid of the Earth's path (sun-distances).
fn round_the_sun(path: &Path, centuries: f64) -> [f64; 3] {
    let [half, flat, tilt, mean, nearest, node]: [f64; 6] = std::array::from_fn(|index| path.0[index] + path.1[index] * centuries);
    let (tilt, node, turn) = (tilt.to_radians(), node.to_radians(), (nearest - node).to_radians());
    let since_nearest = (mean - nearest).to_radians();
    // (Kepler's equation, by Newton's steps)
    let mut angle = since_nearest + flat * since_nearest.sin();
    for _ in 0..8 {
        angle -= (angle - flat * angle.sin() - since_nearest) / (1.0 - flat * angle.cos());
    }
    let (x, y) = (half * (angle.cos() - flat), half * (1.0 - flat * flat).sqrt() * angle.sin());
    [
        (turn.cos() * node.cos() - turn.sin() * node.sin() * tilt.cos()) * x + (-turn.sin() * node.cos() - turn.cos() * node.sin() * tilt.cos()) * y,
        (turn.cos() * node.sin() + turn.sin() * node.cos() * tilt.cos()) * x + (-turn.sin() * node.sin() + turn.cos() * node.cos() * tilt.cos()) * y,
        turn.sin() * tilt.sin() * x + turn.cos() * tilt.sin() * y,
    ]
}

/// Where a planet stands seen from the Earth: along the sun's path and above it, in radians, and how many degrees
/// from the sun.
pub fn planet_place(planet: Planet, days: f64) -> (f64, f64, f64) {
    let centuries = (days + AHEAD) / 36_525.0;
    let earth = round_the_sun(&PATHS[2], centuries);
    let own = round_the_sun(
        &PATHS[match planet {
            Planet::Mercury => 0,
            Planet::Venus => 1,
            Planet::Mars => 3,
            Planet::Jupiter => 4,
            Planet::Saturn => 5,
        }],
        centuries,
    );
    let seen: [f64; 3] = std::array::from_fn(|index| own[index] - earth[index]);
    let long = |of: &[f64; 3]| (of[0] * of[0] + of[1] * of[1] + of[2] * of[2]).sqrt();
    let from_sun = (-(seen[0] * earth[0] + seen[1] * earth[1] + seen[2] * earth[2]) / (long(&seen) * long(&earth))).clamp(-1.0, 1.0).acos().to_degrees();
    // (the paths are counted from where spring began in 2000; the sky of today from where it begins today)
    (seen[1].atan2(seen[0]) + (1.396_971 * centuries).to_radians(), seen[2].atan2(seen[0].hypot(seen[1])), from_sun)
}

/// The sky's lights at a moment and place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heaven {
    pub sun: Stand,
    pub moon: Stand,
    /// How much of the moon's face is lit, 0 (new) to 1 (full).
    pub lit: f64,
    /// It grows towards full.
    pub waxing: bool,
    pub latitude: f64,
    /// The Earth's shadow on the moon, while it is there (a lunar eclipse).
    pub shadow: Option<Eclipse>,
    /// The moon before the sun, while it is there and the sun is up (a solar eclipse, as this place sees it).
    pub bite: Option<Eclipse>,
    /// The planets that stand in the night sky, in the order of `PLANETS`: it is dark, they are up, and far enough
    /// from the sun to be seen.
    pub planets: [Option<Stand>; 5],
}

pub fn heaven(days: f64, latitude: f64, longitude: f64) -> Heaven {
    let (sun, sun_far) = sun_place(days);
    let sun_grid = equatorial(sun, 0.0);
    let sun_stand = stand(sun_grid.0, sun_grid.1, days, latitude, longitude);
    let (along, above, far) = moon_place(days);
    let grid = equatorial(along, above);
    // (the Earth's radius seen from the moon: about a degree)
    let parallax = (6_378.14 / far).asin();
    let seen = from_the_ground(grid.0, grid.1, parallax, days, latitude, longitude);
    let moon_stand = stand(seen.0, seen.1, days, latitude, longitude);
    // how far the moon is from the sun in the sky; half of (1 - its cosine) of its face is lit
    let cosine = above.cos() * (along - sun).cos();
    // The radii of the two discs (the moon's is 0.2725 of the Earth's), in radians.
    let (moon_wide, sun_wide) = (0.2725 * parallax, 0.266_563_f64.to_radians() / sun_far);
    // The Earth's shadow lies opposite the sun; at the moon's distance its dark heart is about 2.6 moons wide (and a
    // fiftieth wider than the bare sum gives, for the Earth's air). Seen from the Earth's middle.
    let umbra = 1.02 * (parallax + 0.002_443_f64.to_radians() / sun_far - sun_wide);
    let from_shadow = (-cosine).clamp(-1.0, 1.0).acos();
    let deep = (umbra + moon_wide - from_shadow) / (2.0 * moon_wide);
    let shadow = (deep > 0.0).then(|| {
        let middle = stand(grid.0, grid.1, days, latitude, longitude);
        let (right, up) = towards(middle, Stand { height: -sun_stand.height, round: sun_stand.round + 180.0 }, from_shadow / moon_wide);
        Eclipse { deep, whole: deep >= 1.0, right, up, size: umbra / moon_wide }
    });
    // The moon before the sun, seen from this place (a moon high in the sky is a little nearer, and larger).
    let between = apart(seen, sun_grid);
    let moon_seen = moon_wide * (1.0 + parallax.sin() * moon_stand.height.to_radians().sin());
    let covered = (sun_wide + moon_seen - between) / (2.0 * sun_wide);
    let bite = (covered > 0.0 && sun_stand.height > -1.0).then(|| {
        let (right, up) = towards(sun_stand, moon_stand, between / sun_wide);
        Eclipse { deep: covered, whole: between < (moon_seen - sun_wide).abs(), right, up, size: moon_seen / sun_wide }
    });
    let mut planets = [None; 5];
    if sun_stand.height < -6.0 {
        for (index, planet) in PLANETS.iter().enumerate() {
            let (along, above, from_sun) = planet_place(*planet, days);
            let grid = equatorial(along, above);
            let stand = stand(grid.0, grid.1, days, latitude, longitude);
            // (Mercury is small and never far from the sun: it needs more room than the others)
            if stand.height > 4.0 && from_sun > if *planet == Planet::Mercury { 15.0 } else { 10.0 } {
                planets[index] = Some(stand);
            }
        }
    }
    Heaven { sun: sun_stand, moon: moon_stand, lit: (1.0 - cosine) / 2.0, waxing: (along - sun).sin() > 0.0, latitude, shadow, bite, planets }
}

/// Where a stand is drawn in his frame's units. One looks towards the side of the sky the sun passes through: south
/// in the north of the world (the east is on the left), north in the south of it (the east is on the right). The
/// horizon is the ground he stands on; straight overhead is the top of his card (so a summer's midday sun stands
/// above the tip of his horn, not behind his head).
pub fn spot(stand: Stand, latitude: f64) -> (f64, f64) {
    let sideways = if latitude >= 0.0 { stand.round } else { -((180.0 - stand.round + 540.0) % 360.0 - 180.0) };
    // (sixty degrees to either side fill the card of a side panel at its usual width, which shows his units from
    // about -40 to 240: a winter sun, which rises in the south-east and stays low, then comes up well to his left
    // and goes down well to his right instead of spending the day behind him; a summer sun that rises further round
    // than that climbs at the card's edge first. The reach is the furthest at which the whole disc stays in view
    // at that width, its outer rays reaching past the edge: 125 since the panel comes 338 wide (Tobi, 2026-12-23,
    // of a setting winter sun behind the rainbow's foot: "increase the radius of the sun's travel"); 107 while it
    // came 283 wide, his choice from five; 92 at first, which kept the sun inside his own frame. A wider panel
    // shows the same path with room around it.)
    (100.0 + REACH * (sideways / 60.0).clamp(-1.0, 1.0), HORIZON - stand.height / 90.0 * 216.0)
}

/// How far to either side of his middle the sun, the moon and the planets go, in his frame's units.
pub const REACH: f64 = 125.0;

/// The height of the horizon in his frame.
pub const HORIZON: f64 = 150.0;

/// A colour with how much of it: red, green, blue (0 to 255), and its strength (0 to 1).
pub type Colour = [f64; 4];

/// The light of an hour: the sky's colour high up and near the ground, and the tint that lies over everything.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub high: Colour,
    pub low: Colour,
    pub tint: Colour,
    /// The stars are out.
    pub dark: bool,
}

/// By the sun's height: deep blue at night, violet and rose in the twilight, gold when the sun is low, clear by day.
pub fn light(sun_height: f64) -> Light {
    const HOURS: [(f64, Colour, Colour, Colour); 6] = [
        (-18.0, [10.0, 10.0, 50.0, 0.0], [20.0, 16.0, 70.0, 0.0], [16.0, 14.0, 70.0, 0.20]),
        (-7.0, [40.0, 40.0, 120.0, 0.20], [120.0, 70.0, 140.0, 0.18], [40.0, 30.0, 110.0, 0.14]),
        (-1.0, [90.0, 80.0, 170.0, 0.28], [255.0, 130.0, 100.0, 0.32], [255.0, 140.0, 110.0, 0.09]),
        (6.0, [140.0, 160.0, 240.0, 0.30], [255.0, 190.0, 130.0, 0.30], [255.0, 180.0, 100.0, 0.09]),
        (15.0, [120.0, 175.0, 255.0, 0.32], [190.0, 220.0, 255.0, 0.16], [255.0, 240.0, 200.0, 0.03]),
        (40.0, [110.0, 170.0, 255.0, 0.34], [180.0, 215.0, 255.0, 0.14], [255.0, 255.0, 255.0, 0.0]),
    ];
    let height = sun_height.clamp(HOURS[0].0, HOURS[5].0);
    let after = HOURS.iter().position(|hour| hour.0 >= height).unwrap_or(5).max(1);
    let (from, to) = (HOURS[after - 1], HOURS[after]);
    let along = (height - from.0) / (to.0 - from.0);
    let between = |a: Colour, b: Colour| -> Colour { std::array::from_fn(|index| a[index] + (b[index] - a[index]) * along) };
    Light { high: between(from.1, to.1), low: between(from.2, to.2), tint: between(from.3, to.3), dark: sun_height < -7.0 }
}

fn paint(colour: Colour) -> String {
    format!("rgba({:.0},{:.0},{:.0},{:.3})", colour[0], colour[1], colour[2], colour[3])
}

/// The heaven for the layer behind him: the sky's colour, the sun with its glow, the moon in its phase, his shadow on
/// the ground, and clouds when it rains. And the tint for the layer in front of him. `tag` tells the pieces of one
/// frame apart from another's on the same page.
pub fn heaven_markup(heaven: &Heaven, raining: bool, tag: &str) -> (String, String) {
    let mut light = light(heaven.sun.height);
    // The evening is a little redder than the morning (2.0.0, at Tobi's wish; a day's air is dustier at its end, too).
    // While the sun goes down in the west, the glow at the horizon, the sky above it, the tint over everything and
    // the sun itself lose some green and blue. Most with the sun just under the horizon; nothing of it is left 9
    // degrees below and 12 above.
    let red = if heaven.sun.round > 0.0 && !raining {
        let height = heaven.sun.height;
        if height < -1.0 { ((height + 9.0) / 8.0).clamp(0.0, 1.0) } else { ((12.0 - height) / 13.0).clamp(0.0, 1.0) }
    } else {
        0.0
    };
    light.low = [light.low[0] + (255.0 - light.low[0]) * 0.35 * red, light.low[1] - 38.0 * red, light.low[2] - 30.0 * red, light.low[3] + 0.07 * red];
    light.high = [light.high[0] + 30.0 * red, light.high[1] - 10.0 * red, light.high[2] - 12.0 * red, light.high[3]];
    light.tint = [light.tint[0], light.tint[1] - 30.0 * red, light.tint[2] - 25.0 * red, light.tint[3] + 0.025 * red];
    let (sun_x, sun_y) = spot(heaven.sun, heaven.latitude);
    let (moon_x, moon_y) = spot(heaven.moon, heaven.latitude);
    if raining {
        // (under clouds: a greyer, weaker sky)
        light.high = [(light.high[0] + 110.0) / 2.0, (light.high[1] + 120.0) / 2.0, (light.high[2] + 140.0) / 2.0, light.high[3]];
        light.low[3] *= 0.6;
        light.tint = [(light.tint[0] + 90.0) / 2.0, (light.tint[1] + 100.0) / 2.0, (light.tint[2] + 130.0) / 2.0, light.tint[3] + 0.07];
    } else if light.dark && heaven.moon.height > 5.0 {
        // (a bright moon lifts the night a little)
        light.tint[3] -= 0.07 * heaven.lit;
    }
    // (the moon before the sun takes the light away: half covered, one hardly notices; near the end it is dusk)
    let covered = heaven.bite.filter(|_| !raining).map_or(0.0, |bite| bite.deep.clamp(0.0, 1.0));
    if covered > 0.0 {
        let dim = covered.powi(3);
        light.tint = [light.tint[0] * (1.0 - dim) + 24.0 * dim, light.tint[1] * (1.0 - dim) + 20.0 * dim, light.tint[2] * (1.0 - dim) + 70.0 * dim, light.tint[3] + 0.34 * dim];
    }
    let day = heaven.sun.height > -2.0;
    // the sun: red at the horizon, pale gold high up
    let up = (heaven.sun.height / 30.0).clamp(0.0, 1.0);
    let sun_colour = [255.0, 150.0 + 86.0 * up - 34.0 * red, 90.0 + 80.0 * up - 30.0 * red, 1.0];
    let glow = (if raining { 0.10 } else { 0.36 - 0.12 * up }) * (1.0 - 0.85 * covered.powi(3));
    let mut back = format!(
        r#"<defs><linearGradient id="hn-sky-{tag}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{}"/><stop offset="1" stop-color="{}"/></linearGradient><radialGradient id="hn-glow-{tag}"><stop offset="0" stop-color="{}"/><stop offset="1" stop-color="{}"/></radialGradient><clipPath id="hn-above-{tag}"><rect x="-160" y="-80" width="520" height="{}"/></clipPath></defs><rect class="hn-sky-colour" x="-150" y="-72" width="500" height="{}" fill="url(#hn-sky-{tag})"/>"#,
        paint(light.high),
        paint(light.low),
        paint([sun_colour[0], sun_colour[1], sun_colour[2], glow]),
        paint([sun_colour[0], sun_colour[1], sun_colour[2], 0.0]),
        HORIZON + 83.0,
        HORIZON + 72.0 + 14.0
    );
    let mut lights = String::new();
    if day {
        let _ = write!(lights, r#"<circle class="hn-sun-glow" cx="{sun_x:.1}" cy="{sun_y:.1}" r="90" fill="url(#hn-glow-{tag})"/>"#);
        if raining {
            // (behind the clouds: only a pale disc)
            let _ = write!(lights, r#"<circle class="hn-sun-disc" cx="{sun_x:.1}" cy="{sun_y:.1}" r="12" fill="{}" opacity="0.35"/>"#, paint(sun_colour));
        } else {
            // The sun itself, plain to see but not glaring: a soft halo, a wreath of twelve small pointed rays (long
            // and short in turn) that turns slowly, and a warm disc that is lighter in the middle.
            let colour = paint(sun_colour);
            let around = |turn: f64, far: f64| ((turn.to_radians()).sin() * far, -(turn.to_radians()).cos() * far);
            let rays = (0..12).fold(String::new(), |mut all, index| {
                let turn = f64::from(index) * 30.0;
                let ((ax, ay), (bx, by), (cx, cy)) = (around(turn - 6.0, 17.6), around(turn, if index % 2 == 0 { 25.0 } else { 21.6 }), around(turn + 6.0, 17.6));
                let _ = write!(all, "M{ax:.1} {ay:.1} L{bx:.1} {by:.1} L{cx:.1} {cy:.1} Z ");
                all
            });
            // (when the moon has covered it all, its rays are gone too)
            let gone = heaven.bite.is_some_and(|bite| bite.whole && bite.size >= 1.0);
            let wreath = if gone { String::new() } else { format!(r#"<path class="hn-sun-rays" fill="{colour}" d="{rays}"/>"#) };
            let _ = write!(
                lights,
                r##"<defs><radialGradient id="hn-sun-{tag}"><stop offset="0" stop-color="#fff6cf"/><stop offset="0.6" stop-color="{}"/><stop offset="1" stop-color="{colour}"/></radialGradient><radialGradient id="hn-halo-{tag}"><stop offset="0.4" stop-color="{}"/><stop offset="1" stop-color="{}"/></radialGradient></defs><g data-tell="sun" transform="translate({sun_x:.1} {sun_y:.1})"><circle class="hn-sun-halo" r="32" fill="url(#hn-halo-{tag})"/>{wreath}<circle class="hn-sun-disc" r="14" fill="url(#hn-sun-{tag})"/></g>"##,
                paint([255.0, (sun_colour[1] + 255.0) / 2.0, (sun_colour[2] + 190.0) / 2.0, 1.0]),
                paint([255.0, 232.0, 165.0, 0.34]),
                paint([255.0, 232.0, 165.0, 0.0])
            );
            // The moon before the sun: its dark disc where it really stands, as large as it really is against the
            // sun's. Only the part that lies on the sun shows (the rest of a new moon is lost in the bright sky);
            // when the sun is gone behind it, the whole black disc, and round it the pale crown one only sees then.
            if let Some(bite) = heaven.bite {
                let (x, y, radius) = (bite.right * 14.0, -bite.up * 14.0, bite.size * 14.0);
                let _ = if gone {
                    write!(
                        lights,
                        r#"<g class="hn-eclipse hn-eclipse-total" transform="translate({sun_x:.1} {sun_y:.1})"><circle class="hn-corona" cx="{x:.2}" cy="{y:.2}" r="{:.1}"/><circle class="hn-corona-inner" cx="{x:.2}" cy="{y:.2}" r="{:.1}"/><circle class="hn-new-moon" cx="{x:.2}" cy="{y:.2}" r="{radius:.2}"/></g>"#,
                        radius + 10.0,
                        radius + 2.4
                    )
                } else {
                    write!(
                        lights,
                        r#"<clipPath id="hn-sunclip-{tag}"><circle r="14.5"/></clipPath><g class="hn-eclipse" transform="translate({sun_x:.1} {sun_y:.1})" clip-path="url(#hn-sunclip-{tag})"><circle class="hn-new-moon" cx="{x:.2}" cy="{y:.2}" r="{radius:.2}"/></g>"#
                    )
                };
            }
        }
    }
    if heaven.moon.height > -2.0 && heaven.lit > 0.02 {
        // the lit side looks towards the sun; the dark side is only hinted at
        let towards = (sun_y - moon_y).atan2(sun_x - moon_x).to_degrees();
        let radius = 7.4;
        let bulge = radius * (1.0 - 2.0 * heaven.lit).abs();
        let lit = format!("M0 {} A{radius} {radius} 0 0 1 0 {radius} A{bulge:.2} {radius} 0 0 {} 0 {} Z", -radius, u8::from(heaven.lit > 0.5), -radius);
        // The Earth's shadow on it: a dark round edge, 2.6 moons wide, moving across; and when the moon is all in
        // it, the moon glows copper red (a blood moon).
        let shadow = heaven
            .shadow
            .filter(|_| !raining)
            .map(|shadow| {
                format!(
                    r#"<clipPath id="hn-moonclip-{tag}"><circle r="{radius}"/></clipPath><g clip-path="url(#hn-moonclip-{tag})"><circle class="hn-earth-shadow" cx="{:.2}" cy="{:.2}" r="{:.2}"/></g>"#,
                    shadow.right * radius,
                    -shadow.up * radius,
                    shadow.size * radius
                )
            })
            .unwrap_or_default();
        let blood = if heaven.shadow.is_some_and(|shadow| shadow.whole) && !raining { " hn-moon-blood" } else { "" };
        let _ = write!(
            lights,
            r#"<g class="hn-moon{blood}" data-tell="moon" transform="translate({moon_x:.1} {moon_y:.1})" opacity="{}"><circle class="hn-moon-halo" r="13"/><circle class="hn-moon-dark" r="{radius}"/><path class="hn-moon-lit" transform="rotate({towards:.0})" d="{lit}"/>{shadow}</g>"#,
            if light.dark { 1.0 } else if day { 0.55 } else { 0.8 }
        );
    }
    // The planets that stand in the night sky: steady points of light, each in its colour. Venus is the brightest by
    // far, Jupiter next; Mars is reddish; Saturn pale gold, with a hint of its ring; Mercury small.
    if !raining {
        for (planet, stand) in PLANETS.iter().zip(heaven.planets).filter_map(|(planet, stand)| stand.map(|stand| (planet, stand))) {
            let (x, y) = spot(stand, heaven.latitude);
            let (radius, more) = match planet {
                Planet::Venus => (2.6, r#"<path class="hn-planet-spark" d="M0 -6.8 L0.8 -0.8 L6.8 0 L0.8 0.8 L0 6.8 L-0.8 0.8 L-6.8 0 L-0.8 -0.8 Z"/>"#),
                Planet::Jupiter => (2.3, ""),
                Planet::Saturn => (1.8, r#"<ellipse class="hn-planet-ring" rx="4.2" ry="1.2" transform="rotate(-18)"/>"#),
                Planet::Mars => (1.8, ""),
                Planet::Mercury => (1.3, ""),
            };
            let _ = write!(lights, r#"<g class="hn-planet hn-planet-{}" data-tell="{}" transform="translate({x:.1} {y:.1})"><circle class="hn-hit" r="5"/><circle class="hn-planet-glow" r="{:.1}"/>{more}<circle class="hn-planet-disc" r="{radius}"/></g>"#, planet.name(), planet.name(), radius * 2.6);
        }
    }
    let _ = write!(back, r#"<g clip-path="url(#hn-above-{tag})">{lights}</g>"#);
    // his shadow: away from the sun, long when it is low; by night only the dark under him
    let (shadow_x, shadow_wide, shadow_strong) = if heaven.sun.height > 3.0 && !raining {
        let low = 1.0 - heaven.sun.height / 90.0;
        (100.0 - (sun_x - 100.0) * 0.22 * low, 46.0 + 18.0 * low, 0.26)
    } else {
        (100.0, 46.0, 0.20)
    };
    let _ = write!(back, r#"<ellipse class="hn-shadow" cx="{shadow_x:.1}" cy="163" rx="{shadow_wide:.1}" ry="5" opacity="{shadow_strong}"/>"#);
    if raining {
        back += r#"<g class="hn-clouds"><g class="hn-cloud"><ellipse cx="42" cy="-34" rx="30" ry="11"/><circle cx="28" cy="-40" r="11"/><circle cx="48" cy="-44" r="14"/><circle cx="64" cy="-38" r="9"/></g><g class="hn-cloud hn-cloud-b"><ellipse cx="146" cy="-22" rx="34" ry="12"/><circle cx="128" cy="-28" r="12"/><circle cx="150" cy="-34" r="15"/><circle cx="170" cy="-27" r="10"/></g><g class="hn-cloud hn-cloud-c"><ellipse cx="96" cy="-56" rx="26" ry="9"/><circle cx="86" cy="-61" r="9"/><circle cx="104" cy="-63" r="11"/></g></g>"#;
    }
    let tint = format!(r#"<rect class="hn-tint" x="-150" y="-72" width="500" height="242" fill="{}"/>"#, paint(light.tint));
    (back, tint)
}

/// Days after noon of 1 January 2000 (universal time) of a moment given in milliseconds since 1970.
pub fn days_of(milliseconds: f64) -> f64 {
    milliseconds / 86_400_000.0 + 2_440_587.5 - 2_451_545.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A moment in universal time, as days after J2000.
    fn at(year: i32, month: u32, day: u32, hour: f64) -> f64 {
        let number = crate::herbert::almanac::Date::new(year, month, day).number();
        // (day 730120 is 1 January 2000; J2000 is its noon)
        (number - 730_120) as f64 + (hour - 12.0) / 24.0
    }

    fn height_of(name: &str, days: f64, place: (f64, f64)) -> f64 {
        seen(days, place.0, place.1).into_iter().find(|one| CONSTELLATIONS[one.index].name == name).unwrap().height
    }

    const GERMANY: (f64, f64) = (50.9, 10.0);
    const SYDNEY: (f64, f64) = (-33.9, 151.2);

    #[test]
    fn the_sidereal_time_is_right() {
        // at noon of 1 January 2000 in Greenwich: 18 h 42 min; a day later about four minutes more
        assert!((sidereal(0.0, 0.0) - 18.697).abs() < 0.001);
        assert!((sidereal(1.0, 0.0) - 18.763).abs() < 0.001);
        assert!((sidereal(0.0, 15.0) - 19.697).abs() < 0.001);
        assert!((days_of(946_728_000_000.0)).abs() < 1e-9); // 2000-01-01T12:00Z
    }

    #[test]
    fn the_seasons_of_the_northern_sky() {
        // a January evening in Germany (22:00 there, 21:00 universal time): Orion stands in the south
        let january = at(2027, 1, 15, 21.0);
        assert!(height_of("orion", january, GERMANY) > 30.0 && height_of("scorpius", january, GERMANY) < 0.0);
        assert!(names(january, GERMANY.0, GERMANY.1).contains(&"orion"), "{:?}", names(january, GERMANY.0, GERMANY.1));
        // a July night (23:00 there): the summer triangle is high, Orion is down
        let july = at(2027, 7, 15, 21.0);
        assert!(height_of("lyra", july, GERMANY) > 60.0 && height_of("cygnus", july, GERMANY) > 50.0 && height_of("orion", july, GERMANY) < 0.0);
        assert!(names(july, GERMANY.0, GERMANY.1).iter().any(|name| ["lyra", "cygnus"].contains(name)));
        // an April evening: the Lion is in the south, the Plough high above
        let april = at(2027, 4, 10, 20.0);
        assert!(height_of("leo", april, GERMANY) > 45.0 && height_of("plough", april, GERMANY) > 60.0);
        // an October evening: Pegasus and Cassiopeia
        let october = at(2027, 10, 20, 20.0);
        assert!(height_of("pegasus", october, GERMANY) > 45.0 && height_of("cassiopeia", october, GERMANY) > 60.0);
        // the Plough and Cassiopeia never set there; the Southern Cross never rises
        for hour in 0..24 {
            let moment = at(2027, 3, 1, f64::from(hour));
            assert!(height_of("plough", moment, GERMANY) > 10.0 && height_of("cassiopeia", moment, GERMANY) > 10.0 && height_of("southernCross", moment, GERMANY) < 0.0);
        }
    }

    #[test]
    fn the_southern_sky_and_how_the_figures_turn() {
        // a January evening in Sydney (22:00 there is 11:00 universal time): Orion is high in the north, on his head
        let january = at(2027, 1, 15, 11.0);
        let orion = seen(january, SYDNEY.0, SYDNEY.1).into_iter().find(|one| CONSTELLATIONS[one.index].name == "orion").unwrap();
        assert!(orion.height > 50.0 && orion.turned.abs() > 150.0, "{orion:?}");
        // in Germany he stands upright when he is in the south, leans left while rising and right while setting
        let orion_at = |hour: f64| seen(at(2027, 1, 15, hour), GERMANY.0, GERMANY.1).into_iter().find(|one| CONSTELLATIONS[one.index].name == "orion").unwrap();
        let (rising, south, setting) = (orion_at(18.0), orion_at(21.6), orion_at(25.5));
        assert!(rising.west < 0.0 && rising.turned < -15.0, "{rising:?}");
        assert!(south.west.abs() < 0.6 && south.turned.abs() < 8.0, "{south:?}");
        assert!(setting.west > 0.0 && setting.turned > 15.0, "{setting:?}");
        // the Southern Cross is up in Sydney on a May evening, with its pointers
        assert!(height_of("southernCross", at(2027, 5, 15, 10.0), SYDNEY) > 50.0);
    }

    #[test]
    fn two_are_shown_side_by_side_and_drawn_soundly() {
        for month in 1..=12 {
            for place in [GERMANY, SYDNEY, (1.4, 103.8), (64.1, -21.9)] {
                let moment = at(2027, month, 15, 22.0 - place.1 / 15.0);
                let pair = tonight(moment, place.0, place.1);
                assert!(!pair.is_empty() && pair.len() <= 2, "{month} {place:?}");
                if pair.len() == 2 {
                    assert!(pair[0].west <= pair[1].west && pair[0].index != pair[1].index);
                }
                let markup = markup(moment, place.0, place.1);
                assert_eq!(markup.matches("<g").count(), markup.matches("</g>").count());
                assert!(!markup.contains("NaN") && markup.contains("hn-sky-star"));
            }
        }
        // the figure of every constellation fits its room
        let place = regex::Regex::new(r#"c[xy]="(-?[0-9.]+)""#).unwrap();
        for (index, constellation) in CONSTELLATIONS.iter().enumerate() {
            let drawn = drawing(&Seen { index, height: 50.0, west: 0.0, turned: 0.0 }, 42.0);
            for found in place.captures_iter(&drawn) {
                let value: f64 = found[1].parse().unwrap();
                assert!(value.abs() <= 22.0, "{}: {value}", constellation.name);
            }
            for (from, to) in constellation.lines {
                assert!(*from < constellation.stars.len() && *to < constellation.stars.len());
            }
        }
    }

    #[test]
    fn the_sun_goes_its_way() {
        // Germany: on the longest day the sun is 62 degrees up at noon (13:20 on summer clocks, 11:20 universal time),
        // on the shortest 16; it rises in the north-east in summer, in the south-east in winter
        let noon = |month, day| heaven(at(2027, month, day, 11.33), GERMANY.0, GERMANY.1).sun;
        assert!((noon(6, 21).height - 62.5).abs() < 1.0 && noon(6, 21).round.abs() < 4.0, "{:?}", noon(6, 21));
        assert!((noon(12, 21).height - 15.7).abs() < 1.0, "{:?}", noon(12, 21));
        let rising = heaven(at(2027, 6, 21, 3.3), GERMANY.0, GERMANY.1).sun;
        assert!(rising.height.abs() < 3.0 && rising.round < -120.0, "{rising:?}");
        let rising = heaven(at(2027, 12, 21, 7.4), GERMANY.0, GERMANY.1).sun;
        assert!(rising.height.abs() < 3.0 && rising.round > -60.0 && rising.round < -45.0, "{rising:?}");
        assert!(heaven(at(2027, 6, 21, 23.3), GERMANY.0, GERMANY.1).sun.height < -10.0);
        // in the frame it goes from the left to the right in the north, the other way in the south
        let across = |place: (f64, f64), hour: f64| spot(heaven(at(2027, 3, 20, hour - place.1 / 15.0), place.0, place.1).sun, place.0);
        assert!(across(GERMANY, 8.0).0 < across(GERMANY, 12.0).0 && across(GERMANY, 12.0).0 < across(GERMANY, 16.0).0);
        assert!(across(SYDNEY, 8.0).0 > across(SYDNEY, 12.0).0 && across(SYDNEY, 12.0).0 > across(SYDNEY, 16.0).0);
        assert!((across(GERMANY, 12.0).0 - 100.0).abs() < 4.0 * REACH / 92.0 && across(GERMANY, 12.0).1 < across(GERMANY, 8.0).1);
        // at its furthest to the side the whole disc (14 units from its middle) is in view in a side panel of the
        // usual width (338 points, his card 306 of them), which shows his units from -40 to 240; and it is clear of
        // his rainbow, whose outer band stands on 10 and 190, its outer edge at about 4 and 196
        let furthest = spot(Stand { round: -90.0, height: 0.0 }, GERMANY.0).0;
        assert!(furthest - 14.0 >= -40.0 && 200.0 - furthest + 14.0 <= 240.0, "{furthest}");
        assert!(furthest + 12.0 < 4.0, "{furthest}");
    }

    #[test]
    fn the_moon_is_where_the_book_has_it() {
        // Meeus, example 47.a: on 12 April 1992, at 0h of the tables' clock, the moon stood 133.1627 degrees along
        // the sun's path and 3.2291 below it, 368409.7 km away
        let (along, above, far) = moon_place(at(1992, 4, 12, 0.0) - AHEAD);
        assert!((along.to_degrees().rem_euclid(360.0) - 133.1627).abs() < 0.01 && (above.to_degrees() + 3.2291).abs() < 0.005 && (far - 368_409.7).abs() < 40.0, "{along} {above} {far}");
    }

    #[test]
    fn eclipses_come_when_they_come() {
        // The moon in the Earth's shadow. Known ones (the middle of each in universal time, and how deep):
        // 14 March 2025 06:59 (1.18), 7 September 2025 18:12 (1.36), 3 March 2026 11:34 (1.15),
        // 28 August 2026 04:13 (0.93, not whole), 31 December 2028 16:52 (1.25), 26 June 2029 03:22 (1.84).
        for (year, month, day, hour, deep) in [(2025, 3, 14, 6.98, 1.18), (2025, 9, 7, 18.2, 1.36), (2026, 3, 3, 11.56, 1.15), (2026, 8, 28, 4.21, 0.93), (2028, 12, 31, 16.87, 1.25), (2029, 6, 26, 3.37, 1.84)] {
            let found = heaven(at(year, month, day, hour), GERMANY.0, GERMANY.1).shadow.unwrap_or_else(|| panic!("no eclipse on {year}-{month}-{day}"));
            assert!((found.deep - deep).abs() < 0.04, "{year}-{month}-{day}: {found:?}");
            assert_eq!(found.whole, deep >= 1.0);
            // (it is deepest then: a quarter of an hour before and after it is less deep)
            let beside = |hours: f64| heaven(at(year, month, day, hour + hours), GERMANY.0, GERMANY.1).shadow.map_or(0.0, |shadow| shadow.deep);
            assert!(beside(-0.25) < found.deep + 0.003 && beside(0.25) < found.deep + 0.003, "{year}-{month}-{day}: {} {} {}", beside(-0.25), found.deep, beside(0.25));
            assert!((found.size - 2.65).abs() < 0.25, "{found:?}");
        }
        // 2027 has no moon in the dark of the shadow at all (three times it only passes through the half-light)
        assert!((0..365 * 24).all(|hour| heaven(at(2027, 1, 1, 0.0) + f64::from(hour) / 24.0, GERMANY.0, GERMANY.1).shadow.is_none()));
        // The moon before the sun. 8 April 2024: the sun was gone over Dallas from 18:40:43 to 18:44:35 universal time;
        // forty minutes before, about half of it was covered.
        const DALLAS: (f64, f64) = (32.78, -96.80);
        let total = heaven(at(2024, 4, 8, 18.0 + 42.6 / 60.0), DALLAS.0, DALLAS.1).bite.expect("the eclipse over Dallas");
        assert!(total.whole && total.deep >= 1.0 && total.size > 1.0 && total.right.hypot(total.up) < 0.06, "{total:?}");
        assert!(!heaven(at(2024, 4, 8, 18.0 + 39.5 / 60.0), DALLAS.0, DALLAS.1).bite.unwrap().whole && !heaven(at(2024, 4, 8, 18.0 + 46.0 / 60.0), DALLAS.0, DALLAS.1).bite.unwrap().whole);
        let before = heaven(at(2024, 4, 8, 18.0), DALLAS.0, DALLAS.1).bite.unwrap();
        assert!(before.deep > 0.35 && before.deep < 0.65 && !before.whole, "{before:?}");
        assert!(heaven(at(2024, 4, 8, 17.2), DALLAS.0, DALLAS.1).bite.is_none() && heaven(at(2024, 4, 8, 20.3), DALLAS.0, DALLAS.1).bite.is_none());
        // 14 October 2023: a ring of sun over San Antonio from 16:52 to 16:56 (the moon was too far to cover it all)
        let ring = heaven(at(2023, 10, 14, 16.9), 29.42, -98.49).bite.expect("the ring over San Antonio");
        assert!(ring.whole && ring.size < 1.0 && ring.deep > 0.9 && ring.deep < 1.0, "{ring:?}");
        // 2 August 2027: the sun gone over Luxor for more than six minutes round 10:05, behind a moon a twelfth wider
        // than itself; from central Germany less than half of it is covered that morning
        let luxor = heaven(at(2027, 8, 2, 10.0 + 5.0 / 60.0), 25.69, 32.64).bite.expect("the eclipse over Luxor");
        assert!(luxor.whole && luxor.size > 1.07 && luxor.size < 1.09, "{luxor:?}");
        let largest = (0..240).map(|minute| heaven(at(2027, 8, 2, 8.0 + f64::from(minute) / 60.0), GERMANY.0, GERMANY.1).bite.map_or(0.0, |bite| bite.deep)).fold(0.0, f64::max);
        assert!(largest > 0.2 && largest < 0.6, "{largest}");
        // 12 August 2026: in the evening most of the sun covered from central Germany, low in the west
        let evening = heaven(at(2026, 8, 12, 18.15), GERMANY.0, GERMANY.1);
        assert!(evening.bite.is_some_and(|bite| bite.deep > 0.75 && bite.deep < 0.97 && !bite.whole) && evening.sun.height > 2.0 && evening.sun.height < 12.0, "{evening:?}");
        // and on an ordinary day: nothing
        assert!(heaven(at(2027, 5, 20, 11.0), GERMANY.0, GERMANY.1).bite.is_none() && heaven(at(2027, 5, 20, 23.0), GERMANY.0, GERMANY.1).shadow.is_none());
    }

    #[test]
    fn the_planets_are_where_they_are() {
        let from_sun = |planet: Planet, year: i32, month: u32, day: u32| planet_place(planet, at(year, month, day, 12.0)).2;
        // opposite the sun: Jupiter on 10 January 2026, Saturn on 4 October 2026, Mars on 19 February 2027
        assert!(from_sun(Planet::Jupiter, 2026, 1, 10) > 177.0 && from_sun(Planet::Saturn, 2026, 10, 4) > 176.0 && from_sun(Planet::Mars, 2027, 2, 19) > 170.0);
        assert!(from_sun(Planet::Jupiter, 2026, 1, 10) > from_sun(Planet::Jupiter, 2026, 1, 4) && from_sun(Planet::Jupiter, 2026, 1, 10) > from_sun(Planet::Jupiter, 2026, 1, 16));
        // Venus: farthest from the sun in the evening sky on 15 August 2026 (46 degrees), between us and the sun on
        // 24 October 2026; never more than 48 degrees away, and Mercury never more than 29
        assert!((from_sun(Planet::Venus, 2026, 8, 15) - 45.9).abs() < 1.0 && from_sun(Planet::Venus, 2026, 10, 24) < 8.0);
        let evening = planet_place(Planet::Venus, at(2026, 8, 15, 12.0)).0 - sun_place(at(2026, 8, 15, 12.0)).0;
        assert!(evening.sin() > 0.0, "Venus stands east of the sun, so it sets after it");
        let farthest = |planet: Planet| (0..800).map(|day| planet_place(planet, at(2026, 1, 1, 12.0) + f64::from(day)).2).fold(0.0, f64::max);
        assert!(farthest(Planet::Venus) < 48.0 && farthest(Planet::Venus) > 45.0 && farthest(Planet::Mercury) < 29.0 && farthest(Planet::Mercury) > 24.0);
        // in the sky: Jupiter high in the south at midnight in the winter it stands opposite the sun; nothing by day;
        // Venus bright in the south-west on the evenings of February 2025, but too low to see on those of August 2026
        // (the sun's path lies flat on the evening horizon then)
        let midnight = heaven(at(2026, 1, 10, 23.3), GERMANY.0, GERMANY.1);
        let jupiter = midnight.planets[3].expect("Jupiter at midnight");
        assert!(jupiter.height > 55.0 && jupiter.round.abs() < 15.0, "{jupiter:?}");
        assert!(heaven(at(2026, 1, 10, 11.0), GERMANY.0, GERMANY.1).planets.iter().all(Option::is_none));
        let dusk = heaven(at(2025, 2, 1, 18.0), GERMANY.0, GERMANY.1);
        assert!(dusk.sun.height < -6.0 && dusk.planets[1].is_some_and(|venus| venus.round > 35.0 && venus.height > 10.0), "{dusk:?}");
        let dusk = heaven(at(2026, 8, 15, 19.6), GERMANY.0, GERMANY.1);
        assert!(dusk.sun.height < -6.0 && dusk.planets[1].is_none(), "{dusk:?}");
    }

    #[test]
    fn the_moon_has_its_phase_and_place() {
        // the phase here and the new and full moons of the almanac come from different sums: they must agree
        for year in [2026, 2027, 2031] {
            let lunar_new_year = crate::herbert::almanac::lunar_new_year(year);
            let new = heaven(at(year, lunar_new_year.month, lunar_new_year.day, -4.0), GERMANY.0, GERMANY.1);
            assert!(new.lit < 0.03, "{year}: {new:?}");
            let full = heaven((lunar_new_year.number() - 730_120) as f64 + 14.3, GERMANY.0, GERMANY.1);
            assert!(full.lit > 0.97, "{year}: {full:?}");
            let growing = heaven((lunar_new_year.number() - 730_120) as f64 + 6.0, GERMANY.0, GERMANY.1);
            assert!(growing.waxing && (0.25..0.7).contains(&growing.lit), "{year}: {growing:?}");
            let shrinking = heaven((lunar_new_year.number() - 730_120) as f64 + 21.0, GERMANY.0, GERMANY.1);
            assert!(!shrinking.waxing && (0.3..0.75).contains(&shrinking.lit), "{year}: {shrinking:?}");
        }
        // a full moon stands opposite the sun: high at midnight in winter, low in summer
        let full_winter = heaven(at(2027, 1, 22, 23.0), GERMANY.0, GERMANY.1);
        assert!(full_winter.lit > 0.95 && full_winter.moon.height > 50.0 && full_winter.sun.height < -40.0, "{full_winter:?}");
        // and a young moon follows the sun down in the evening, in the west (on the right, in the north)
        let young = heaven((crate::herbert::almanac::lunar_new_year(2027).number() - 730_120) as f64 + 3.0 + (17.5 - 12.0) / 24.0, GERMANY.0, GERMANY.1);
        assert!(young.waxing && young.lit < 0.25 && young.moon.height > 0.0 && young.moon.round > 20.0, "{young:?}");
    }

    #[test]
    fn the_light_follows_the_sun() {
        let (night, dusk, gold, noon) = (light(-30.0), light(-4.0), light(4.0), light(55.0));
        assert!(night.dark && night.high[3] == 0.0 && night.tint[2] > night.tint[0]);
        assert!(!dusk.dark && dusk.low[0] > dusk.low[2]);
        assert!(gold.tint[0] > gold.tint[2] && gold.tint[3] > 0.05);
        assert!(noon.tint[3] == 0.0 && noon.high[2] > noon.high[0]);
        for height in -30..70 {
            let one = light(f64::from(height));
            assert!(one.high.iter().chain(&one.low).chain(&one.tint).all(|part| part.is_finite() && *part >= 0.0));
        }
        let (back, tint) = heaven_markup(&heaven(at(2027, 6, 21, 11.0), GERMANY.0, GERMANY.1), false, "t");
        assert!(back.contains("hn-sun-disc") && back.contains("hn-shadow") && tint.contains("hn-tint") && !back.contains("NaN"));
        let (back, _) = heaven_markup(&heaven(at(2027, 1, 22, 23.0), GERMANY.0, GERMANY.1), false, "t");
        assert!(!back.contains("hn-sun-disc") && back.contains("hn-moon-lit"));
        assert!(heaven_markup(&heaven(at(2027, 4, 22, 11.0), GERMANY.0, GERMANY.1), true, "t").0.contains("hn-cloud"));
    }

    #[test]
    fn the_place_comes_from_the_time_zone() {
        assert_eq!(place_of("Europe/Berlin"), (50.9, 10.0));
        assert_eq!(place_of("Australia/Sydney").0, -33.9);
        assert_eq!(place_of("Mars/Olympus_Mons"), (50.9, 10.0));
        assert_eq!(place_of(""), (50.9, 10.0));
    }
}
