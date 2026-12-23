//! Herbert's almanac (2.0.0): what a day brings around him. Which flowers are out (by their time in central Germany),
//! what flies, whether snow or leaves fall, and which feast it is. Everything here is plain arithmetic on a date and
//! an hour: no clock, no dice, no window. nature.rs asks it once a minute and draws what it says.
//!
//! The feasts that move are worked out, not looked up: Easter by the Gregorian rule; the Jewish ones by the Hebrew
//! calendar's own arithmetic (exact); the Islamic ones by the tabular calendar, which can be a day off from the moon
//! as it is sighted; the Chinese, Hindu and Buddhist ones from the moon's phases (Meeus, Astronomical Algorithms,
//! chapter 49, the larger terms), which can be a day off from a country's own calendar too.

/// A day of the Gregorian calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

fn leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

impl Date {
    pub const fn new(year: i32, month: u32, day: u32) -> Date {
        Date { year, month, day }
    }

    /// Days since 31 December of the year 0 (1 January of the year 1 is day 1, a Monday).
    pub fn number(self) -> i64 {
        let (year, month, day) = (i64::from(self.year), i64::from(self.month), i64::from(self.day));
        let before = year - 1;
        let shift = if month <= 2 { 0 } else if leap(self.year) { -1 } else { -2 };
        365 * before + before.div_euclid(4) - before.div_euclid(100) + before.div_euclid(400) + (367 * month - 362).div_euclid(12) + shift + day
    }

    pub fn from_number(number: i64) -> Date {
        let days = number - 1;
        let (n400, d1) = (days.div_euclid(146_097), days.rem_euclid(146_097));
        let (n100, d2) = (d1 / 36_524, d1 % 36_524);
        let (n4, d3) = (d2 / 1461, d2 % 1461);
        let n1 = d3 / 365;
        let mut year = (400 * n400 + 100 * n100 + 4 * n4 + n1) as i32;
        if !(n100 == 4 || n1 == 4) {
            year += 1;
        }
        let mut left = (number - Date::new(year, 1, 1).number()) as u32;
        let mut month = 1;
        loop {
            let length = match month {
                2 if leap(year) => 29,
                2 => 28,
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            };
            if left < length {
                return Date::new(year, month, left + 1);
            }
            left -= length;
            month += 1;
        }
    }

    pub fn plus(self, days: i64) -> Date {
        Date::from_number(self.number() + days)
    }

    /// 0 Sunday … 6 Saturday.
    pub fn weekday(self) -> u32 {
        self.number().rem_euclid(7) as u32
    }

    /// The first `weekday` on or after this day.
    fn on_or_after(self, weekday: u32) -> Date {
        self.plus(i64::from((weekday + 7 - self.weekday()) % 7))
    }

    fn within(self, from: (u32, u32), to: (u32, u32)) -> bool {
        let here = (self.month, self.day);
        if from <= to { from <= here && here <= to } else { here >= from || here <= to }
    }

    /// Days since `from` (a month and day) last came, today included as 0.
    fn days_since(self, from: (u32, u32)) -> i64 {
        let this_year = Date::new(self.year, from.0, from.1);
        let start = if this_year <= self { this_year } else { Date::new(self.year - 1, from.0, from.1) };
        self.number() - start.number()
    }
}

/// A number that looks thrown, but is the same for the same question (so a day's weather holds all day).
fn thrown(seed: i64) -> u64 {
    let mut x = (seed as u64).wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

// ─── The feasts that move ────────────────────────────────────────────────────────────────────────────────────────────

/// Easter Sunday (the Gregorian rule, as Meeus gives it).
pub fn easter(year: i32) -> Date {
    let (a, b, c) = (year % 19, year / 100, year % 100);
    let (d, e) = (b / 4, b % 4);
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let (i, k) = (c / 4, c % 4);
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = (h + l - 7 * m + 114) % 31 + 1;
    Date::new(year, month as u32, day as u32)
}

fn hebrew_leap(year: i64) -> bool {
    (7 * year + 1).rem_euclid(19) < 7
}

/// The day number of 1 Tishri (Rosh Hashanah) of a Hebrew year: the new moon by the calendar's own count, moved by
/// its four rules of postponement.
fn hebrew_new_year(year: i64) -> i64 {
    let months = 235 * ((year - 1) / 19) + 12 * ((year - 1) % 19) + (7 * ((year - 1) % 19) + 1) / 19;
    let parts = 204 + 793 * (months % 1080);
    let hours = 5 + 12 * months + 793 * (months / 1080) + parts / 1080;
    let day = 1 + 29 * months + hours / 24;
    let rest = 1080 * (hours % 24) + parts % 1080;
    let moved = if rest >= 19_440 || (day % 7 == 2 && rest >= 9924 && !hebrew_leap(year)) || (day % 7 == 1 && rest >= 16_789 && hebrew_leap(year - 1)) { day + 1 } else { day };
    let moved = if [0, 3, 5].contains(&(moved % 7)) { moved + 1 } else { moved };
    // (the count is of the days before the new year's day; day 1 of the Gregorian count is 1 January of the year 1)
    moved - 1_373_428
}

/// Rosh Hashanah in the autumn of a Gregorian year.
pub fn rosh_hashanah(year: i32) -> Date {
    Date::from_number(hebrew_new_year(i64::from(year) + 3761))
}

/// The first day of Passover (15 Nisan) in the spring of a Gregorian year: 163 days before the next new year.
pub fn passover(year: i32) -> Date {
    rosh_hashanah(year).plus(-163)
}

/// Purim (14 Adar; in a leap year, of the second Adar): 30 days before Passover.
pub fn purim(year: i32) -> Date {
    passover(year).plus(-30)
}

/// The day of 25 Kislev in the winter of a Gregorian year. The first candle burns the evening before.
pub fn hanukkah(year: i32) -> Date {
    let hebrew = i64::from(year) + 3761;
    let (start, length) = (hebrew_new_year(hebrew), hebrew_new_year(hebrew + 1) - hebrew_new_year(hebrew));
    // (Heshvan has 30 days in a year of 355 or 385 days, else 29)
    let heshvan = if length % 10 == 5 { 30 } else { 29 };
    Date::from_number(start + 30 + heshvan + 24)
}

/// A day of the tabular Islamic calendar (the arithmetic one, with eleven leap years in thirty).
fn islamic(year: i64, month: i64, day: i64) -> Date {
    Date::from_number(day + 29 * (month - 1) + (6 * month - 1) / 11 + (year - 1) * 354 + (3 + 11 * year) / 30 + 227_014)
}

/// Where an Islamic month and day fall in a Gregorian year (once, seldom twice or not at all).
pub fn islamic_in(year: i32, month: i64, day: i64) -> Vec<Date> {
    let about = (i64::from(year) - 622) * 33 / 32;
    (about - 1..=about + 2).map(|hijri| islamic(hijri, month, day)).filter(|date| date.year == year).collect()
}

/// The moment of a new moon (`full`: of a full moon) as a Julian day in universal time; `lunation` counts new moons
/// from the first of the year 2000.
fn moon(lunation: f64, full: bool) -> f64 {
    let k = lunation + if full { 0.5 } else { 0.0 };
    let t = k / 1236.85;
    let mean = 2_451_550.097_66 + 29.530_588_861 * k + 0.000_154_37 * t * t - 0.000_000_150 * t * t * t;
    let e = 1.0 - 0.002_516 * t - 0.000_007_4 * t * t;
    let sun = (2.5534 + 29.105_356_70 * k - 0.000_001_4 * t * t).to_radians();
    let moon = (201.5643 + 385.816_935_28 * k + 0.010_758_2 * t * t).to_radians();
    let f = (160.7108 + 390.670_502_84 * k - 0.001_611_8 * t * t).to_radians();
    let node = (124.7746 - 1.563_755_88 * k + 0.002_067_2 * t * t).to_radians();
    let (first, second) = if full { (-0.406_14, 0.173_02) } else { (-0.407_20, 0.172_41) };
    let moved = first * moon.sin() + second * e * sun.sin() + 0.016_08 * (2.0 * moon).sin() + 0.010_39 * (2.0 * f).sin() + 0.007_39 * e * (moon - sun).sin() - 0.005_14 * e * (moon + sun).sin()
        + 0.002_08 * e * e * (2.0 * sun).sin()
        - 0.001_11 * (moon - 2.0 * f).sin()
        - 0.000_57 * (moon + 2.0 * f).sin()
        + 0.000_56 * e * (2.0 * moon + sun).sin()
        - 0.000_42 * (3.0 * moon).sin()
        + 0.000_42 * e * (sun + 2.0 * f).sin()
        + 0.000_38 * e * (sun - 2.0 * f).sin()
        - 0.000_24 * e * (2.0 * moon - sun).sin()
        - 0.000_17 * node.sin();
    // (the clocks run about 70 seconds behind the heavens' own time these years)
    mean + moved - 70.0 / 86_400.0
}

/// The day a moment falls on, on clocks `hours` ahead of universal time.
fn day_of(julian: f64, hours: f64) -> Date {
    // (Julian day 1721425.5 is the midnight that begins day 1)
    Date::from_number((julian + hours / 24.0 - 1_721_424.5).floor() as i64)
}

/// The new (or full) moons between two days, as moments.
fn moons_between(from: Date, to: Date, full: bool) -> Vec<f64> {
    let julian = |date: Date| date.number() as f64 + 1_721_424.5;
    let first = ((julian(from) - 2_451_550.1) / 29.530_588_861).floor() - 1.0;
    (0..4).map(|step| moon(first + f64::from(step), full)).filter(|moment| *moment >= julian(from) - 1.0 && *moment < julian(to) + 2.0).collect()
}

/// Chinese New Year: the new moon, on China's clocks, between 21 January and 20 February.
pub fn lunar_new_year(year: i32) -> Date {
    let (from, to) = (Date::new(year, 1, 21), Date::new(year, 2, 20));
    moons_between(from, to, false).into_iter().map(|moment| day_of(moment, 8.0)).find(|date| *date >= from && *date <= to).unwrap_or(Date::new(year, 2, 5))
}

/// The Mid-Autumn Festival: the fifteenth day of the eighth Chinese month, which begins with the new moon, on China's
/// clocks, between 25 August and 24 September.
pub fn mid_autumn(year: i32) -> Date {
    let (from, to) = (Date::new(year, 8, 25), Date::new(year, 9, 24));
    moons_between(from, to, false).into_iter().map(|moment| day_of(moment, 8.0)).find(|date| *date >= from && *date <= to).unwrap_or(Date::new(year, 9, 8)).plus(14)
}

/// Diwali (the evening of the lamps): the evening, on India's clocks, that the new moon of the Sun's time in Libra
/// (about 17 October to 15 November) still lies ahead of or has just begun.
pub fn diwali(year: i32) -> Date {
    let (from, to) = (Date::new(year, 10, 17), Date::new(year, 11, 15));
    // (the moonless day ends with the new moon; it is the feast's day when it still holds at dusk, about 18:30)
    moons_between(from, to, false).into_iter().map(|moment| day_of(moment, 5.5 - 18.5)).find(|date| *date >= from.plus(-1) && *date <= to).unwrap_or(Date::new(year, 11, 1))
}

/// Holi (the day of colours): the day after the evening of the bonfire, which is the evening, on India's clocks, under
/// the full moon of the month in which the Sun comes into the Fishes (so between 27 February and 29 March). A moon
/// that is full before about five in the afternoon had its bonfire the evening before.
pub fn holi(year: i32) -> Date {
    let (from, to) = (Date::new(year, 2, 27), Date::new(year, 3, 29));
    moons_between(from, to, true).into_iter().map(|moment| day_of(moment, 5.5 + 7.0)).find(|date| *date >= from && *date <= to).unwrap_or(Date::new(year, 3, 10))
}

/// Vesak: the full moon (or the two) of May, on South-East Asia's clocks.
pub fn vesak(year: i32) -> Vec<Date> {
    let (from, to) = (Date::new(year, 5, 1), Date::new(year, 5, 31));
    moons_between(from, to, true).into_iter().map(|moment| day_of(moment, 7.0)).filter(|date| *date >= from && *date <= to).collect()
}

/// The four Sundays of Advent (the fourth is the last Sunday before Christmas Day).
pub fn advent(year: i32) -> [Date; 4] {
    let fourth = Date::new(year, 12, 18).on_or_after(0);
    [fourth.plus(-21), fourth.plus(-14), fourth.plus(-7), fourth]
}

// ─── What grows ──────────────────────────────────────────────────────────────────────────────────────────────────────

/// What stands, hangs or lies around him. The times are those of central Germany.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Plant {
    Snowdrop,
    Crocus,
    Narcissus,
    Tulip,
    BearGarlic,
    Comfrey,
    Rose,
    Foxglove,
    Hydrangea,
    Sunflower,
    /// No flower, but his favourite thing in the garden.
    Carrot,
    /// African blue basil: in flower from June to the frost, and the bees' favourite.
    BlueBasil,
    /// The common dandelion: yellow in April and May, and its clocks with them.
    Dandelion,
    /// His tomatoes, climbing a bamboo rod: green at first, red from the middle of July.
    TomatoGreen,
    Tomato,
    /// The plums of his plum tree, when they are purple. (The tree itself stands all year: `Foliage`.)
    Plum,
    /// Forget-me-nots: low cushions of sky blue in spring.
    ForgetMeNot,
    /// On the branch that reaches in from the corner.
    CherryBlossom,
    Cherries,
    /// The same branch in late summer and autumn: apples. They fall.
    Apples,
    /// A vine from the other corner, with green grapes.
    Grapes,
    /// A small thing on the ground. (Mushrooms come up by themselves: `mushrooms`.)
    Pinecone,
    /// The beds at the sides of his card (`at_the_side`): herbs and meadow flowers, for the bees and for the kitchen.
    Daisy,
    Hyacinth,
    Chives,
    Thyme,
    /// Trifolium campestre: small yellow heads, low in the grass.
    FieldClover,
    /// The bees' pasture: lavender-blue flowers in curled rows.
    Phacelia,
    LemonBalm,
    Mint,
    Dill,
    /// The stinging nettle, left standing in its corner for the butterflies' caterpillars.
    Nettle,
    /// At the very edges: raspberry canes on the left, a bramble with blackberries on the right.
    Raspberry,
    Blackberry,
    /// A climber on a rod at the very left edge: round leaves, flowers in orange, yellow and red until the frost.
    Nasturtium,
    /// What he harvests last goes to his stock (`stock`): the zucchini from mid-September, the pumpkins in October.
    Zucchini,
    Pumpkin,
    /// The Jerusalem artichoke: tall stalks all summer, small sunflowers in September and October, and then its
    /// tubers are dug up and go to his stock too.
    JerusalemArtichoke,
}

impl Plant {
    pub fn name(self) -> &'static str {
        match self {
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
            Plant::TomatoGreen => "tomatoGreen",
            Plant::Tomato => "tomato",
            Plant::Plum => "plum",
            Plant::ForgetMeNot => "forgetMeNot",
            Plant::CherryBlossom => "cherryBlossom",
            Plant::Cherries => "cherries",
            Plant::Apples => "apples",
            Plant::Grapes => "grapes",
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

    /// It grows at the side of his card, beyond his frame and beyond what is planted on outwards from him, in a place
    /// of its own (nature_art.rs: `side_place`). Only a side panel pulled wide shows these, so he does not announce
    /// them; he tells about them when they are clicked. (2.0.0, at Tobi's wish: the sides were all but empty.)
    pub fn at_the_side(self) -> bool {
        matches!(
            self,
            Plant::Daisy
                | Plant::Hyacinth
                | Plant::Chives
                | Plant::Thyme
                | Plant::FieldClover
                | Plant::Phacelia
                | Plant::LemonBalm
                | Plant::Mint
                | Plant::Dill
                | Plant::Nettle
                | Plant::Raspberry
                | Plant::Blackberry
                | Plant::Nasturtium
                | Plant::Zucchini
                | Plant::Pumpkin
                | Plant::JerusalemArtichoke
        )
    }
}

/// A plant, and from when to when it is out (month, day), both days included.
pub type Time = (Plant, (u32, u32), (u32, u32));

pub const TIMES: [Time; 38] = [
    (Plant::Snowdrop, (1, 20), (3, 10)),
    (Plant::Crocus, (2, 20), (3, 31)),
    (Plant::Narcissus, (3, 10), (4, 25)),
    (Plant::CherryBlossom, (4, 5), (4, 30)),
    (Plant::Tulip, (4, 5), (5, 15)),
    (Plant::Dandelion, (4, 10), (5, 31)),
    (Plant::ForgetMeNot, (4, 15), (6, 15)),
    (Plant::BearGarlic, (4, 20), (5, 31)),
    (Plant::Comfrey, (5, 10), (7, 31)),
    (Plant::Rose, (5, 25), (10, 15)),
    (Plant::Foxglove, (6, 1), (8, 10)),
    (Plant::TomatoGreen, (6, 1), (7, 14)),
    (Plant::Cherries, (6, 10), (7, 25)),
    (Plant::BlueBasil, (6, 15), (10, 15)),
    (Plant::Hydrangea, (6, 20), (9, 30)),
    (Plant::Carrot, (7, 1), (10, 20)),
    (Plant::Sunflower, (7, 10), (9, 30)),
    (Plant::Tomato, (7, 15), (10, 10)),
    (Plant::Plum, (8, 10), (9, 30)),
    (Plant::Apples, (8, 20), (10, 31)),
    (Plant::Grapes, (9, 1), (10, 15)),
    (Plant::Pinecone, (9, 15), (2, 28)),
    // at the sides
    (Plant::Daisy, (3, 15), (10, 31)),
    (Plant::Hyacinth, (3, 25), (4, 30)),
    (Plant::Chives, (5, 10), (6, 30)),
    (Plant::Thyme, (5, 20), (8, 31)),
    (Plant::FieldClover, (6, 1), (9, 15)),
    (Plant::Phacelia, (6, 1), (9, 30)),
    (Plant::Nettle, (6, 1), (10, 10)),
    (Plant::Dill, (6, 20), (8, 31)),
    (Plant::LemonBalm, (6, 20), (8, 31)),
    (Plant::Raspberry, (6, 20), (8, 10)),
    (Plant::Mint, (7, 1), (9, 15)),
    (Plant::Blackberry, (8, 1), (9, 30)),
    (Plant::Nasturtium, (6, 15), (10, 20)),
    (Plant::Zucchini, (7, 1), (9, 20)),
    (Plant::Pumpkin, (9, 10), (10, 25)),
    (Plant::JerusalemArtichoke, (9, 5), (10, 25)),
];

/// How a plant stands on a day of its year.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    /// Coming up and growing towards its time: from 0 (just through the soil) to 1 (full size).
    Growing(f64),
    /// In its time, in flower or ripe: how far through it, from 0 to 1. From `HARVEST` on he harvests.
    Prime(f64),
    /// Its time is over: cut back and fading, from 0 to 1; then he clears it away.
    Fading(f64),
}

/// The part of a plant's time from which he harvests: flowers are cut for the vase, fruit is picked one by one.
/// (The harvest is the last fifth of its time in days, but two weeks at most: his roses flower into October.)
pub const HARVEST: f64 = 0.8;
const HARVEST_DAYS: f64 = 14.0;

/// What he does with a plant at the end of its time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Yield {
    /// Flowers: cut for the vase.
    Flowers,
    /// Fruit and roots: picked or pulled one by one, into the crate.
    Fruit,
    /// It stands until it has gone to seed (the sunflower's head, the dandelion's clocks), or it goes on as something
    /// else (the green tomatoes).
    Seeds,
    /// Nothing: what merely lies about.
    Nothing,
}

impl Plant {
    pub fn gives(self) -> Yield {
        match self {
            Plant::Carrot | Plant::Tomato | Plant::Plum | Plant::Cherries | Plant::Apples | Plant::Grapes | Plant::Raspberry | Plant::Blackberry | Plant::Zucchini | Plant::Pumpkin | Plant::JerusalemArtichoke => Yield::Fruit,
            Plant::Sunflower | Plant::Dandelion | Plant::TomatoGreen | Plant::CherryBlossom => Yield::Seeds,
            // (the herbs and meadow flowers at the sides stand in flower to the end of their time; the vase is for
            // what grows beside him)
            Plant::Daisy | Plant::Hyacinth | Plant::Chives | Plant::Thyme | Plant::FieldClover | Plant::Phacelia | Plant::LemonBalm | Plant::Mint | Plant::Dill | Plant::Nettle | Plant::Nasturtium => Yield::Seeds,
            Plant::Pinecone => Yield::Nothing,
            _ => Yield::Flowers,
        }
    }

    /// For how many days it grows before its time, and for how many it fades after it.
    fn before_and_after(self) -> (i64, i64) {
        match self {
            Plant::Snowdrop | Plant::Crocus | Plant::Dandelion => (14, 8),
            Plant::Narcissus | Plant::ForgetMeNot => (20, 8),
            Plant::Tulip => (25, 8),
            Plant::BearGarlic | Plant::Comfrey | Plant::BlueBasil => (35, 10),
            Plant::Rose | Plant::Foxglove => (42, 10),
            Plant::Hydrangea | Plant::Sunflower => (50, 10),
            Plant::Carrot => (60, 0),
            // (the tomato is one plant with two names: it grows as the green one and fades as the red one)
            Plant::TomatoGreen => (30, 0),
            Plant::Tomato => (0, 10),
            // (on the tree, the branch and the vine the fruit is small and green first)
            Plant::Plum => (45, 0),
            // (the cherries set as the blossom falls: the branch is never bare between the two)
            Plant::Cherries => (40, 0),
            Plant::Apples => (25, 0),
            Plant::Grapes => (60, 0),
            Plant::CherryBlossom => (8, 0),
            Plant::Pinecone => (0, 0),
            Plant::Daisy => (14, 8),
            Plant::Hyacinth => (20, 8),
            Plant::Thyme | Plant::FieldClover => (30, 10),
            Plant::Phacelia | Plant::Dill | Plant::Mint => (35, 10),
            Plant::Chives | Plant::LemonBalm => (40, 10),
            Plant::Nettle => (45, 10),
            // (the canes stand before the berries are ripe, with them small and green)
            Plant::Raspberry => (30, 10),
            Plant::Blackberry => (40, 10),
            Plant::Nasturtium => (40, 8),
            Plant::Zucchini => (35, 10),
            // (the vine runs for two months, its pumpkins green, before they are orange)
            Plant::Pumpkin => (60, 8),
            // (it comes up in May and is taller every week until it flowers)
            Plant::JerusalemArtichoke => (120, 8),
        }
    }

    /// It does not come up from the soil each year: it stands there, and what it bears is small and green first.
    pub fn stands_on_wood(self) -> bool {
        matches!(self, Plant::Plum | Plant::Raspberry | Plant::Blackberry)
    }
}

/// A plant as it stands in the garden on a day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Standing {
    pub plant: Plant,
    pub stage: Stage,
}

impl Standing {
    /// It has what it is grown for: its flowers, not yet cut, or its ripe fruit.
    pub fn bears(&self) -> bool {
        matches!(self.stage, Stage::Prime(through) if through < HARVEST || self.plant.gives() != Yield::Flowers)
    }

    /// How much of its harvest is in already, from 0 to 1.
    pub fn harvested(&self) -> f64 {
        match self.stage {
            Stage::Prime(through) if through >= HARVEST => ((through - HARVEST) / (1.0 - HARVEST)).clamp(0.0, 1.0),
            Stage::Prime(_) | Stage::Growing(_) => 0.0,
            Stage::Fading(_) => 1.0,
        }
    }
}

/// How a plant with this time stands on a day, if it stands at all.
fn stage(plant: Plant, from: (u32, u32), to: (u32, u32), date: Date) -> Option<Stage> {
    if date.within(from, to) {
        // (its time may reach over the turn of the year)
        let ends = Date::new(date.year, to.0, to.1);
        let ends = if ends < date { Date::new(date.year + 1, to.0, to.1) } else { ends };
        let (since, left) = (date.days_since(from) as f64, (ends.number() - date.number()).max(0) as f64);
        let harvest = ((since + left) * (1.0 - HARVEST)).clamp(1.0, HARVEST_DAYS);
        return Some(Stage::Prime(if left > harvest { HARVEST * since / (since + left - harvest).max(1.0) } else { HARVEST + (1.0 - HARVEST) * (1.0 - left / harvest) }));
    }
    let (before, after) = plant.before_and_after();
    let begins = Date::new(date.year, from.0, from.1);
    let begins = if begins < date { Date::new(date.year + 1, from.0, from.1) } else { begins };
    let until = begins.number() - date.number();
    if until <= before {
        return Some(Stage::Growing(1.0 - until as f64 / before as f64));
    }
    let over = date.days_since(to);
    (over <= after).then(|| Stage::Fading(over as f64 / after as f64))
}

/// It is the time of his winter stock, from the end of the windfall (mid-November) to the end of February: he says
/// so once, and keeps three nuts and a pine cone beside him. (What lies in his pile, and from when: `stock`.)
pub fn winter_stock(date: Date) -> bool {
    date.within((11, 16), (2, 29))
}

/// The mushrooms of his garden. (For a while a fly agaric stood in one place all autumn; 2.0.0, at Tobi's wish:
/// these three, coming up where they like.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mushroom {
    /// The penny bun: August to the end of October.
    Porcini,
    /// The parasol mushroom, tall on a thin stem: late August into November.
    Parasol,
    /// The field mushroom, white, in the grass: June to mid-October.
    Champignon,
}

impl Mushroom {
    pub fn name(self) -> &'static str {
        match self {
            Mushroom::Porcini => "porcini",
            Mushroom::Parasol => "parasol",
            Mushroom::Champignon => "champignon",
        }
    }
}

/// A clump of mushrooms that is up: its kind, where (the number of one of the places they come up in,
/// nature_art.rs: `MUSHROOM_PLACES`), and how far through its days it is, from 0 to 1: it comes up small, stands,
/// and is gone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Popped {
    pub kind: Mushroom,
    pub place: usize,
    pub through: f64,
}

/// In how many places mushrooms come up.
pub const MUSHROOM_PLACES: usize = 12;

/// A kind's season, the length in days of a stretch in which one clump of it may come up, and for how many days a
/// clump stands.
type Flush = (Mushroom, (u32, u32), (u32, u32), i64, i64);
const FLUSHES: [Flush; 3] = [(Mushroom::Champignon, (6, 1), (10, 20), 9, 5), (Mushroom::Porcini, (8, 1), (10, 31), 11, 7), (Mushroom::Parasol, (8, 20), (11, 5), 10, 6)];

/// The mushrooms that are up on a day. Each kind's season is cut into stretches of days, and every stretch has its
/// own throw: whether a clump comes at all (three times in four), after how many days, and in which place. So they
/// are there for some days and gone for others, and where they come up next is not to be foreseen (but the same all
/// day, and for everybody).
pub fn mushrooms(date: Date) -> Vec<Popped> {
    let mut up: Vec<Popped> = Vec::new();
    for (index, (kind, from, to, every, stands)) in FLUSHES.iter().enumerate() {
        if !date.within(*from, *to) {
            continue;
        }
        let since = date.days_since(*from);
        let (stretch, day) = (since / every, since % every);
        let throw = thrown(i64::from(date.year) * 4096 + index as i64 * 512 + stretch);
        let waits = ((throw >> 8) % (every - stands + 1) as u64) as i64;
        if throw.is_multiple_of(4) || day < waits || day >= waits + stands {
            continue;
        }
        // (where another clump stands already, it comes up in the next place)
        let mut place = ((throw >> 16) % MUSHROOM_PLACES as u64) as usize;
        while up.iter().any(|other| other.place == place) {
            place = (place + 1) % MUSHROOM_PLACES;
        }
        up.push(Popped { kind: *kind, place, through: (day - waits) as f64 / (stands - 1) as f64 });
    }
    up
}

/// What lies in his stock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stored {
    Pumpkin,
    Zucchini,
    Apple,
    Walnut,
    Hazelnut,
    Chestnut,
    Acorn,
    /// A tuber of the Jerusalem artichoke.
    Tuber,
}

/// A thing in his pile: what it is, the day it is put there, and the last day it lies there (month, day).
pub type Kept = (Stored, (u32, u32), (u32, u32));

/// His stock lies in one pile, at the foot of his plum tree at the far left of his card (2.0.0; for a while there
/// was a second pile at the far right, until Tobi chose: "one, left side by the plum tree"). What he harvests last
/// goes there right after it is picked: each zucchini, each tuber and each pumpkin on the day it leaves its plant,
/// the apples when the branch is bare, the nuts when nothing falls any more. Then the pile shrinks, thing by thing,
/// through the autumn and the winter: he eats, and the squirrel has its share. What lies on top goes first. A
/// thing's number in the list is its place in the pile (nature_art.rs: `PLACES`).
pub const PILE: [Kept; 21] = [
    (Stored::Pumpkin, (10, 25), (2, 26)),
    // (the nuts: four on the ground, three on them, two on those, one on top)
    (Stored::Walnut, (11, 16), (2, 20)),
    (Stored::Hazelnut, (11, 16), (2, 14)),
    (Stored::Acorn, (11, 16), (2, 8)),
    (Stored::Walnut, (11, 16), (2, 2)),
    (Stored::Hazelnut, (11, 16), (1, 24)),
    (Stored::Chestnut, (11, 16), (1, 16)),
    (Stored::Acorn, (11, 16), (1, 8)),
    // (the apples, beside the nuts: two, and one on them)
    (Stored::Apple, (11, 1), (1, 30)),
    (Stored::Apple, (11, 1), (1, 2)),
    (Stored::Walnut, (11, 16), (12, 26)),
    (Stored::Hazelnut, (11, 16), (12, 19)),
    (Stored::Apple, (11, 1), (12, 12)),
    (Stored::Acorn, (11, 16), (12, 4)),
    // (the other pumpkin, which leaves the vine first)
    (Stored::Pumpkin, (10, 21), (2, 10)),
    // (the zucchini do not keep: they lie where the nuts will lie, and are eaten before the nuts come)
    (Stored::Zucchini, (9, 11), (10, 20)),
    (Stored::Zucchini, (9, 16), (10, 12)),
    (Stored::Zucchini, (9, 20), (10, 4)),
    // (the tubers of the Jerusalem artichoke, as they are dug up: two, and one on them)
    (Stored::Tuber, (10, 19), (2, 5)),
    (Stored::Tuber, (10, 22), (1, 21)),
    (Stored::Tuber, (10, 25), (12, 22)),
];

/// What lies in the pile on a day: each thing with its place in it.
pub type Pile = Vec<(Stored, usize)>;

/// His pile on a day.
pub fn stock(date: Date) -> Pile {
    PILE.iter().enumerate().filter(|(_, (_, from, to))| date.within(*from, *to)).map(|(place, (what, _, _))| (*what, place)).collect()
}

/// How his walnut tree stands in leaf.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Leafing {
    /// From mid-November to mid-April: the walnut is the last to come into leaf.
    #[default]
    Bare,
    /// Young leaves and long green catkins, from 20 April to 20 May.
    Catkins,
    Green,
    /// Golden, from 10 October to 10 November.
    Autumn,
}

/// His walnut tree, a giant that stands beyond the right edge of his card: of its crown, what reaches in shows in a
/// side panel pulled wide (2.0.0, at Tobi's wish).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WalnutTree {
    pub leafing: Leafing,
    /// How many of its eight nuts hang in what shows of it: green in their husks from July; from 20 September
    /// (when walnuts start to fall, `WINDFALL`) one after the other drops, the last on 25 October.
    pub nuts: usize,
    /// The husks are splitting: the nuts are ripe.
    pub ripe: bool,
    /// At its foot lies the pile of leaves and branches the hedgehog sleeps the winter in: he heaps it up when
    /// the leaves are down, and clears it away when the hedgehog wakes, on the first of April.
    pub pile: bool,
    /// Nettles stand before the hedgehog's hole at its foot (their season, as in his beds).
    pub nettles: bool,
}

pub fn walnut_tree(date: Date) -> WalnutTree {
    let leafing = if date.within((4, 20), (5, 20)) {
        Leafing::Catkins
    } else if date.within((5, 21), (10, 9)) {
        Leafing::Green
    } else if date.within((10, 10), (11, 10)) {
        Leafing::Autumn
    } else {
        Leafing::Bare
    };
    let ripe = date.within((9, 20), (10, 25));
    let nuts = if ripe {
        8 - ((date.days_since((9, 20)) + 1) * 8 / 36).min(8) as usize
    } else if date.within((7, 1), (9, 19)) {
        8
    } else {
        0
    };
    WalnutTree { leafing, nuts, ripe, pile: date.within((10, 25), (3, 31)), nettles: date.within((6, 1), (10, 10)) }
}

/// How his plum tree stands in leaf.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Foliage {
    /// From mid-November through March.
    #[default]
    Bare,
    /// White blossom on the bare wood, the first three weeks of April.
    Blossom,
    Green,
    /// Golden, from mid-October until the leaves are down.
    Autumn,
}

pub fn foliage(date: Date) -> Foliage {
    if date.within((4, 1), (4, 20)) {
        Foliage::Blossom
    } else if date.within((4, 21), (10, 14)) {
        Foliage::Green
    } else if date.within((10, 15), (11, 15)) {
        Foliage::Autumn
    } else {
        Foliage::Bare
    }
}

/// How one head of the dandelion stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Head {
    Bud,
    Flower,
    /// Closed and come back as a clock: a ball of seeds.
    Clock,
    /// The wind is taking its seeds, a few at a time.
    Blowing,
    /// Nothing left but the stalk.
    Bare,
}

/// The dandelion's three heads, `through` its time (0 to 1): they open one after the other; each flowers yellow for
/// about three weeks, stands as a clock for a good week, loses its seeds to the wind within days, and is a bare stalk
/// from then on. At the end of its time all three are bare.
pub fn dandelion_heads(through: f64) -> [Head; 3] {
    [0.0, 0.14, 0.3].map(|opens| match through - opens {
        since if since < 0.0 => Head::Bud,
        since if since < 0.38 => Head::Flower,
        since if since < 0.56 => Head::Clock,
        since if since < 0.66 => Head::Blowing,
        _ => Head::Bare,
    })
}

/// What grows around him on a day.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Garden {
    /// What stands on the ground, in the order it is planted outwards from him: his basil first while it flowers,
    /// then what came into its time in the last week, then the others that are in their time, in an order that
    /// changes with the day; then what is still growing, and last what is fading. The first ones stand beside him;
    /// the others beyond his frame, where a side panel pulled wide shows them.
    pub flowers: Vec<Standing>,
    /// The branch in the corner: in blossom, with cherries, or with apples.
    pub branch: Option<Standing>,
    /// The vine in the other corner, with its grapes.
    pub vine: Option<Standing>,
    /// His plum tree, at the far left of his card: how it stands in leaf, and its plums while it has any (small and
    /// green from late June, purple from 10 August, picked in the last days of September).
    pub foliage: Foliage,
    pub plums: Option<Standing>,
    /// His walnut tree, beyond the right edge of his card.
    pub walnut: WalnutTree,
    /// The beds at the sides of his card, beyond his frame: herbs and meadow flowers, each in its own place, and at
    /// the very edges the raspberries and the blackberries. In the order of their times.
    pub sides: Vec<Standing>,
    /// The mushrooms that are up today.
    pub mushrooms: Vec<Popped>,
    /// Pinecones.
    pub small: Vec<Plant>,
    /// The flowers he has cut: they stand in a vase beside him, from the harvest until a few days after.
    pub vase: Vec<Plant>,
    /// What he is picking these days: it lies in a crate beside him.
    pub crate_of: Vec<Plant>,
}

pub fn garden(date: Date) -> Garden {
    let mut garden = Garden::default();
    // (how each stands, since when it is in its time, and a number of the day's own for the order of the others)
    let mut out: Vec<(Standing, i64, u64)> = Vec::new();
    for (index, (plant, from, to)) in TIMES.iter().enumerate() {
        let Some(stage) = stage(*plant, *from, *to, date) else { continue };
        let standing = Standing { plant: *plant, stage };
        match plant {
            Plant::CherryBlossom | Plant::Cherries | Plant::Apples => garden.branch = Some(standing),
            Plant::Grapes => garden.vine = Some(standing),
            Plant::Plum => garden.plums = Some(standing),
            Plant::Pinecone => garden.small.push(*plant),
            _ if plant.at_the_side() => garden.sides.push(standing),
            _ => out.push((standing, date.days_since(*from), thrown(date.number() * 32 + index as i64))),
        }
        match (plant.gives(), stage) {
            (Yield::Flowers, Stage::Prime(through)) if through >= HARVEST => garden.vase.push(*plant),
            (Yield::Flowers, Stage::Fading(faded)) if faded <= 0.6 => garden.vase.push(*plant),
            (Yield::Fruit, Stage::Prime(through)) if through >= HARVEST => garden.crate_of.push(*plant),
            _ => {}
        }
    }
    out.sort_by(|(a, a_since, a_day), (b, b_since, b_day)| {
        let rank = |one: &Standing, since: i64| match one.stage {
            Stage::Prime(_) if one.plant == Plant::BlueBasil => (0, 0.0),
            Stage::Prime(_) if since < 7 => (1, since as f64),
            Stage::Prime(_) => (2, 0.0),
            Stage::Growing(grown) => (3, -grown),
            Stage::Fading(faded) => (4, faded),
        };
        let (a_rank, b_rank) = (rank(a, *a_since), rank(b, *b_since));
        a_rank.0.cmp(&b_rank.0).then(a_rank.1.total_cmp(&b_rank.1)).then(a_day.cmp(b_day))
    });
    garden.flowers = out.into_iter().map(|(standing, _, _)| standing).collect();
    garden.foliage = foliage(date);
    garden.mushrooms = mushrooms(date);
    garden.walnut = walnut_tree(date);
    garden.vase.truncate(3);
    garden
}

// ─── What flies and falls ────────────────────────────────────────────────────────────────────────────────────────────

/// The butterflies, each in its flying time (two broods have two times).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Butterfly {
    /// Zitronenfalter: the first of the year.
    Brimstone,
    /// Kleiner Fuchs.
    Tortoiseshell,
    /// Tagpfauenauge.
    Peacock,
    /// Aurorafalter.
    OrangeTip,
    /// Kohlweißling.
    White,
    /// Hauhechel-Bläuling.
    Blue,
    /// Schwalbenschwanz.
    Swallowtail,
    /// Distelfalter.
    PaintedLady,
    /// Admiral: the last of the year.
    Admiral,
}

impl Butterfly {
    pub fn name(self) -> &'static str {
        match self {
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
}

type Span = ((u32, u32), (u32, u32));

const FLIGHTS: [(Butterfly, &[Span]); 9] = [
    (Butterfly::Brimstone, &[((3, 5), (5, 20)), ((7, 5), (8, 25))]),
    (Butterfly::Tortoiseshell, &[((3, 15), (5, 15)), ((6, 15), (10, 5))]),
    (Butterfly::Peacock, &[((3, 20), (5, 10)), ((7, 10), (10, 10))]),
    (Butterfly::OrangeTip, &[((4, 10), (6, 5))]),
    (Butterfly::White, &[((4, 15), (10, 10))]),
    (Butterfly::Blue, &[((5, 15), (9, 15))]),
    (Butterfly::Swallowtail, &[((5, 5), (6, 15)), ((7, 15), (8, 25))]),
    (Butterfly::PaintedLady, &[((5, 20), (9, 25))]),
    (Butterfly::Admiral, &[((6, 10), (10, 31))]),
];

/// What falls from the trees and lies on the ground until somebody takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Windfall {
    Plum,
    Apple,
    Hazelnut,
    Acorn,
    Walnut,
    Chestnut,
}

impl Windfall {
    pub fn name(self) -> &'static str {
        match self {
            Windfall::Plum => "plum",
            Windfall::Apple => "apple",
            Windfall::Hazelnut => "hazelnut",
            Windfall::Acorn => "acorn",
            Windfall::Walnut => "walnut",
            Windfall::Chestnut => "chestnut",
        }
    }
}

/// What falls, from when to when (month, day), and how many in a minute.
pub type Falling = (Windfall, (u32, u32), (u32, u32), f64);

pub const WINDFALL: [Falling; 6] = [
    (Windfall::Plum, (8, 20), (9, 30), 0.08),
    (Windfall::Apple, (8, 25), (10, 31), 0.10),
    (Windfall::Hazelnut, (9, 1), (10, 15), 0.06),
    (Windfall::Acorn, (9, 15), (11, 15), 0.08),
    (Windfall::Walnut, (9, 20), (10, 31), 0.06),
    (Windfall::Chestnut, (9, 20), (10, 31), 0.06),
];

/// How much snow lies and falls.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Snow {
    /// Flakes a minute (0: none are falling).
    pub falling: f64,
    /// Snow lies on the ground.
    pub lies: bool,
    /// Somebody built a snowman.
    pub snowman: bool,
}

/// What is in the air at an hour of a day. The rates are "about so many a minute"; nature.rs throws the dice.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Air {
    pub bees: f64,
    /// The share of bees that is a queen (spring only, and small).
    pub queen: f64,
    pub butterflies: Vec<Butterfly>,
    pub butterfly_rate: f64,
    /// Glow-worms dance (June nights).
    pub fireflies: bool,
    /// Cranes pass, high up (their autumn and spring passage).
    pub cranes: f64,
    /// Swallows hunt (from April into September).
    pub swallows: f64,
    /// A stork glides by (from March to the end of August).
    pub storks: f64,
    /// Drops a minute: a light shower (0: it is dry). Not in winter, when it snows instead.
    pub rain: f64,
    /// Ladybirds sit on the plants (from April to September, by day).
    pub ladybirds: bool,
    /// Dandelion seeds drift by, a minute: while his dandelion has clocks, and more while the wind is emptying one.
    pub seeds: f64,
    /// What falls from the trees by day, with how many a minute: plums and apples from late August, then hazelnuts,
    /// acorns, walnuts and chestnuts. He eats the plums and the apples; a squirrel comes for the rest.
    pub windfall: Vec<(Windfall, f64)>,
    /// Bats, on the evenings around Halloween.
    pub bats: f64,
    /// A hedgehog trots through, a minute: from April to early November (it sleeps through the winter), now and
    /// then by day, more often from the evening on, which is its time.
    pub hedgehogs: f64,
    pub snow: Snow,
    /// Leaves a minute.
    pub leaves: f64,
    /// Leaves lie on the ground.
    pub leaves_lie: bool,
    /// Cherry petals a minute: the blossom comes down, most in the last days of April.
    pub petals: f64,
    /// Petals lie on the ground under the branch.
    pub petals_lie: bool,
    /// More shooting stars than usual (the Perseids in August, the Geminids in December).
    pub shooting_stars: bool,
}

pub fn air(date: Date, hour: u32) -> Air {
    let mut air = Air::default();
    let spring = date.within((3, 10), (5, 31));
    let summer = date.within((6, 1), (8, 31));
    let autumn = date.within((9, 1), (10, 20));
    let day = if summer { (7..21).contains(&hour) } else { (9..18).contains(&hour) };
    let dark = !(5..22).contains(&hour);
    if day {
        (air.bees, air.queen) = if spring {
            (0.25, 1.0 / 45.0)
        } else if summer {
            (1.2, 0.0)
        } else if autumn {
            (0.3, 0.0)
        } else {
            (0.0, 0.0)
        };
        // (20 May is the bees' own day)
        if (date.month, date.day) == (5, 20) {
            air.bees = 2.0;
        }
        // (and while his blue basil flowers, they come from all around)
        if date.within((6, 15), (10, 15)) && air.bees > 0.0 {
            air.bees *= 1.8;
        }
        air.butterflies = FLIGHTS.iter().filter(|(_, spans)| spans.iter().any(|(from, to)| date.within(*from, *to))).map(|(butterfly, _)| *butterfly).collect();
        air.butterfly_rate = if air.butterflies.is_empty() {
            0.0
        } else if summer {
            0.35
        } else {
            0.2
        };
        if date.within((10, 10), (11, 20)) || date.within((2, 20), (3, 25)) {
            air.cranes = 0.03;
        }
        if date.within((4, 10), (9, 20)) {
            air.swallows = 0.3;
        }
        if date.within((3, 5), (8, 31)) {
            air.storks = 0.04;
        }
        air.ladybirds = date.within((4, 1), (9, 30));
        let dandelion = TIMES.iter().find(|(plant, _, _)| *plant == Plant::Dandelion).and_then(|(plant, from, to)| stage(*plant, *from, *to, date));
        if let Some(Stage::Prime(through)) = dandelion {
            let heads = dandelion_heads(through);
            air.seeds = if heads.contains(&Head::Blowing) {
                1.6
            } else if heads.contains(&Head::Clock) {
                0.5
            } else {
                0.0
            };
        }
        air.windfall = WINDFALL.iter().filter(|(_, from, to, _)| date.within(*from, *to)).map(|(kind, _, _, a_minute)| (*kind, *a_minute)).collect();
    }
    if date.within((3, 1), (11, 30)) {
        // a rainy day: about every fifth one (in April two of five); on it, a shower in one of three spans of three hours
        let often = if date.month == 4 { 40 } else { 20 };
        let span = date.number() * 8 + i64::from(hour / 3);
        if thrown(date.number() ^ 0x7a11) % 100 < often && thrown(span ^ 0x0a1e).is_multiple_of(3) {
            air.rain = 110.0;
            // (nothing small flies in the rain)
            (air.bees, air.queen, air.butterfly_rate, air.swallows, air.seeds) = (0.0, 0.0, 0.0, 0.0, 0.0);
            air.ladybirds = false;
            air.butterflies.clear();
        }
    }
    air.fireflies = date.within((6, 10), (7, 20)) && !(2..21).contains(&hour);
    air.shooting_stars = (date.within((8, 9), (8, 14)) || date.within((12, 12), (12, 14))) && dark;
    // Bats hunt from dusk through the night, from April to October: most in the warm months, and a swarm of them in
    // the week of Halloween. Not in the rain.
    let after_dusk = match date.month {
        5..=8 => !(5..21).contains(&hour),
        4 | 9 => !(6..20).contains(&hour),
        _ => !(6..18).contains(&hour),
    };
    if date.within((4, 1), (11, 5)) {
        air.hedgehogs = if !(7..18).contains(&hour) { 0.1 } else { 0.035 };
    }
    if after_dusk && air.rain == 0.0 {
        air.bats = match date.month {
            _ if date.within((10, 25), (10, 31)) => 1.5,
            5..=8 => 0.9,
            4 | 9 | 10 => 0.5,
            _ => 0.0,
        };
    }
    if date.within((12, 1), (2, 29)) {
        let eve = date.within((12, 24), (12, 26));
        // a snowy day: about every second one; on it, flakes fall in two of three spans of three hours
        let snowy = eve || thrown(date.number()) % 100 < 50;
        if snowy {
            air.snow.lies = true;
            let span = date.number() * 8 + i64::from(hour / 3);
            if eve || !thrown(span ^ 0x5eed).is_multiple_of(3) {
                air.snow.falling = if thrown(span).is_multiple_of(4) { 26.0 } else { 12.0 };
            }
            air.snow.snowman = !eve && date.within((1, 2), (2, 29)) && thrown(date.number() ^ 0x0b0e).is_multiple_of(3);
        }
    }
    if date.within((4, 18), (5, 4)) {
        // the cherry blossom (5 to 30 April) comes down: a petal now and then at first, a flurry around the 28th
        let away = (date.number() - Date::new(date.year, 4, 28).number()).abs() as f64;
        air.petals = (6.0 - 0.45 * away).max(0.8);
    }
    air.petals_lie = date.within((4, 22), (5, 10));
    if date.within((9, 20), (11, 30)) {
        // a few at first, most at the end of October, the last in late November
        let peak = Date::new(date.year, 10, 28).number();
        let away = (date.number() - peak).abs() as f64;
        air.leaves = (1.6 - away / 28.0).max(0.25);
        air.leaves_lie = date.within((10, 8), (11, 30));
    }
    air
}

// ─── Feasts ──────────────────────────────────────────────────────────────────────────────────────────────────────────

/// What he puts out for a feast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    Fireworks,
    Star,
    RedLantern,
    Streamers,
    Mask,
    Colours,
    Pie,
    Shamrock,
    Sprouts,
    /// A crescent and a lantern (Ramadan).
    CrescentLantern,
    /// A crescent and a star (the two Eids).
    CrescentStar,
    Matzah,
    Crown,
    Wheat,
    Globe,
    Maypole,
    /// A line of orange pennants (King's Day in the Netherlands).
    OrangeBunting,
    /// A small hemp plant (20 April).
    Hemp,
    Lotus,
    Bouquet,
    Hive,
    Dove,
    AppleHoney,
    Lulav,
    Mug,
    Basket,
    Mooncakes,
    Diyas,
    /// The altar of the Day of the Dead.
    Ofrenda,
    PaperLantern,
    /// With so many candles burning (1 to 4).
    Wreath(u32),
    Boot,
    /// With so many candles burning beside the servant candle (1 to 8).
    Menorah(u32),
    Tree,
}

/// A feast, or a day worth a word.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Occasion {
    /// The key of his line (texts: occasions.<name>) and the class his frame wears (`occasion-<name>`).
    pub name: &'static str,
    pub symbol: Option<Symbol>,
    /// He says his line today (the first time he can).
    pub greets: bool,
    /// What `{n}` is in the line (the candle of Hanukkah).
    pub count: u32,
    /// Hidden eggs lie about.
    pub eggs: bool,
}

impl Occasion {
    const fn new(name: &'static str) -> Occasion {
        Occasion { name, symbol: None, greets: true, count: 0, eggs: false }
    }
    const fn symbol(mut self, symbol: Symbol) -> Occasion {
        self.symbol = Some(symbol);
        self
    }
    const fn silent(mut self) -> Occasion {
        self.greets = false;
        self
    }
    const fn count(mut self, count: u32) -> Occasion {
        self.count = count;
        self
    }
    const fn eggs(mut self) -> Occasion {
        self.eggs = true;
        self
    }
}

/// The feasts of a day at an hour, the one he greets for first. (The hat of December, the pumpkin, the hearts and the
/// party hat of New Year's Day are his older seasons, in mod.rs; here is what 2.0.0 adds around them.)
pub fn occasions(date: Date, hour: u32) -> Vec<Occasion> {
    let year = date.year;
    let today = (date.month, date.day);
    let evening = hour >= 16;
    let mut list = Vec::new();
    // A feast that lasts `days`, from `start`: greeted on its first day, shown on all of them.
    let lasting = |list: &mut Vec<Occasion>, start: Date, days: i64, occasion: Occasion| {
        let day = date.number() - start.number();
        if (0..days).contains(&day) {
            list.push(if day == 0 { occasion } else { occasion.silent() });
        }
    };

    // The year's fixed days.
    match today {
        (12, 31) => list.push(Occasion::new("newYearsEve").symbol(Symbol::Fireworks)),
        (1, 1) => list.push(Occasion::new("newYearsDay").symbol(Symbol::Fireworks).silent()),
        (1, 6) => list.push(Occasion::new("epiphany").symbol(Symbol::Star)),
        (3, 14) => list.push(Occasion::new("piDay").symbol(Symbol::Pie)),
        (3, 17) => list.push(Occasion::new("stPatrick").symbol(Symbol::Shamrock)),
        (3, 20) => {
            list.push(Occasion::new("springBegins"));
            list.push(Occasion::new("nowruz").symbol(Symbol::Sprouts));
        }
        (3, 21) => list.push(Occasion::new("nowruz").symbol(Symbol::Sprouts).silent()),
        (4, 9) => list.push(Occasion::new("unicornDay").symbol(Symbol::Crown)),
        (4, 14) => list.push(Occasion::new("vaisakhi").symbol(Symbol::Wheat)),
        // (Tobi's wish: on this one day a small hemp plant stands in the garden)
        (4, 20) => list.push(Occasion::new("hempDay").symbol(Symbol::Hemp)),
        (4, 22) => list.push(Occasion::new("earthDay").symbol(Symbol::Globe)),
        (4, 30) if evening => list.push(Occasion::new("mayDay").symbol(Symbol::Maypole).silent()),
        (5, 1) => list.push(Occasion::new("mayDay").symbol(Symbol::Maypole)),
        // King's Day in the Netherlands: 27 April, and the day before when that is a Sunday. He wears an orange scarf
        // (nature.css).
        (4, 27) if date.weekday() != 0 => list.push(Occasion::new("kingsDay").symbol(Symbol::OrangeBunting)),
        (4, 26) if date.weekday() == 6 => list.push(Occasion::new("kingsDay").symbol(Symbol::OrangeBunting)),
        (5, 20) => list.push(Occasion::new("beeDay").symbol(Symbol::Hive)),
        (6, 21) => list.push(Occasion::new("summerBegins")),
        (9, 23) => list.push(Occasion::new("autumnBegins")),
        (10, 1) => list.push(Occasion::new("coffeeDay").symbol(Symbol::Mug)),
        // (the Day of the Dead: the altar stands on both days, he is dressed for it, and greets on the first)
        (11, 1) => list.push(Occasion::new("dayOfTheDead").symbol(Symbol::Ofrenda)),
        (11, 2) => list.push(Occasion::new("dayOfTheDead").symbol(Symbol::Ofrenda).silent()),
        (11, 11) => list.push(Occasion::new("stMartin").symbol(Symbol::PaperLantern)),
        (12, 6) => list.push(Occasion::new("stNicholas").symbol(Symbol::Boot)),
        (12, 21) => list.push(Occasion::new("winterBegins")),
        (12, 24) => list.push(Occasion::new("christmas").symbol(Symbol::Tree)),
        (12, 25 | 26) => list.push(Occasion::new("christmas").symbol(Symbol::Tree).silent()),
        _ => {}
    }

    // Around Easter.
    let easter = easter(year);
    let from_easter = date.number() - easter.number();
    match from_easter {
        -48 => list.push(Occasion::new("carnival").symbol(Symbol::Streamers)),
        -47 => list.push(Occasion::new("carnival").symbol(Symbol::Streamers).silent()),
        // (Maundy Thursday to Saturday: the eggs are already hidden, badly)
        -3..=-1 => list.push(Occasion::new("easterEggs").silent().eggs()),
        0 => list.push(Occasion::new("easter").eggs()),
        1 => list.push(Occasion::new("easter").silent().eggs()),
        49 => list.push(Occasion::new("pentecost").symbol(Symbol::Dove)),
        _ => {}
    }
    // The second Sunday of May, and the first of October (the harvest's thanks).
    if date == Date::new(year, 5, 8).on_or_after(0) {
        list.push(Occasion::new("mothersDay").symbol(Symbol::Bouquet));
    }
    if date == Date::new(year, 10, 1).on_or_after(0) {
        list.push(Occasion::new("harvest").symbol(Symbol::Basket));
    }
    // Advent: the wreath from each of its Sundays on, one more candle each, until Christmas Eve.
    let sundays = advent(year);
    if date >= sundays[0] && date < Date::new(year, 12, 24) {
        let burning = sundays.iter().filter(|sunday| **sunday <= date).count() as u32;
        let name = ["advent1", "advent2", "advent3", "advent4"][burning as usize - 1];
        let wreath = Occasion::new(name).symbol(Symbol::Wreath(burning));
        list.push(if sundays.contains(&date) { wreath } else { wreath.silent() });
    }

    // The Jewish year. A day begins the evening before; the candles of Hanukkah are lit then.
    lasting(&mut list, purim(year), 1, Occasion::new("purim").symbol(Symbol::Mask));
    lasting(&mut list, passover(year), 2, Occasion::new("passover").symbol(Symbol::Matzah));
    lasting(&mut list, rosh_hashanah(year), 2, Occasion::new("roshHashanah").symbol(Symbol::AppleHoney));
    lasting(&mut list, rosh_hashanah(year).plus(14), 2, Occasion::new("sukkot").symbol(Symbol::Lulav));
    for first in [hanukkah(year - 1), hanukkah(year)] {
        // (the first candle on the evening before the first day; the eighth on the evening of the seventh)
        let night = date.number() - first.number() + if evening { 2 } else { 1 };
        if (1..=8).contains(&night) {
            let candles = night as u32;
            let lit = Occasion::new("hanukkah").symbol(Symbol::Menorah(candles)).count(candles);
            // (greeted in the evening the candle is lit, or the next day when the window was not open then)
            list.push(lit);
        }
    }

    // The Islamic year (by the tabular calendar).
    for start in islamic_in(year, 9, 1) {
        // (the whole month: the lantern in the evenings; on the first day all day, with his greeting)
        let day = date.number() - start.number();
        if day == 0 {
            list.push(Occasion::new("ramadan").symbol(Symbol::CrescentLantern));
        } else if (1..29).contains(&day) && hour >= 18 {
            list.push(Occasion::new("ramadan").symbol(Symbol::CrescentLantern).silent());
        }
    }
    for start in islamic_in(year, 10, 1) {
        lasting(&mut list, start, 3, Occasion::new("eidFitr").symbol(Symbol::CrescentStar));
    }
    for start in islamic_in(year, 12, 10) {
        lasting(&mut list, start, 3, Occasion::new("eidAdha").symbol(Symbol::CrescentStar));
    }

    // By the moon.
    lasting(&mut list, lunar_new_year(year), 3, Occasion::new("lunarNewYear").symbol(Symbol::RedLantern));
    lasting(&mut list, holi(year), 2, Occasion::new("holi").symbol(Symbol::Colours));
    for full in vesak(year) {
        lasting(&mut list, full, 1, Occasion::new("vesak").symbol(Symbol::Lotus));
    }
    lasting(&mut list, mid_autumn(year), 1, Occasion::new("midAutumn").symbol(Symbol::Mooncakes));
    let lamps = diwali(year);
    if date == lamps {
        list.push(Occasion::new("diwali").symbol(Symbol::Diyas));
    } else if (date.number() - lamps.number()).abs() == 1 {
        list.push(Occasion::new("diwali").symbol(Symbol::Diyas).silent());
    }
    // Those he greets for come first.
    list.sort_by_key(|occasion| !occasion.greets);
    list
}

/// Every name `occasions` can give (for the texts and their tests).
pub const OCCASIONS: [&str; 40] = [
    "newYearsEve", "newYearsDay", "epiphany", "piDay", "stPatrick", "springBegins", "nowruz", "unicornDay", "vaisakhi", "earthDay", "mayDay", "beeDay", "summerBegins", "autumnBegins", "coffeeDay",
    "stMartin", "stNicholas", "winterBegins", "christmas", "carnival", "easterEggs", "easter", "pentecost", "mothersDay", "harvest", "advent1", "advent2", "advent3", "advent4", "purim", "passover",
    "roshHashanah", "sukkot", "hanukkah", "ramadan", "eidFitr", "eidAdha", "lunarNewYear", "holi", "vesak",
];
/// (the two that came last)
pub const MORE_OCCASIONS: [&str; 5] = ["midAutumn", "diwali", "dayOfTheDead", "kingsDay", "hempDay"];

#[cfg(test)]
mod tests {
    use super::*;

    fn d(year: i32, month: u32, day: u32) -> Date {
        Date::new(year, month, day)
    }

    #[test]
    fn days_count_both_ways() {
        assert_eq!(d(1, 1, 1).number(), 1);
        assert_eq!(d(2000, 1, 1).number(), 730_120);
        assert_eq!(d(2026, 12, 20).weekday(), 0); // a Sunday
        assert_eq!(d(2024, 2, 29).plus(1), d(2024, 3, 1));
        assert_eq!(d(2026, 12, 31).plus(1), d(2027, 1, 1));
        for number in (700_000..760_000).step_by(37) {
            assert_eq!(Date::from_number(number).number(), number);
        }
        assert_eq!(d(2026, 5, 8).on_or_after(0), d(2026, 5, 10));
        assert!(d(2027, 1, 5).within((9, 15), (2, 28)) && !d(2027, 3, 1).within((9, 15), (2, 28)));
        assert_eq!(d(2027, 1, 5).days_since((9, 15)), 112);
    }

    #[test]
    fn easter_and_what_hangs_on_it() {
        assert_eq!(easter(2024), d(2024, 3, 31));
        assert_eq!(easter(2025), d(2025, 4, 20));
        assert_eq!(easter(2026), d(2026, 4, 5));
        assert_eq!(easter(2027), d(2027, 3, 28));
        assert_eq!(easter(2028), d(2028, 4, 16));
        assert_eq!(easter(2038), d(2038, 4, 25)); // the latest it can be
        assert_eq!(advent(2026), [d(2026, 11, 29), d(2026, 12, 6), d(2026, 12, 13), d(2026, 12, 20)]);
        assert_eq!(advent(2022)[3], d(2022, 12, 18)); // Christmas Day a Sunday
        assert_eq!(advent(2023)[3], d(2023, 12, 24)); // Christmas Eve a Sunday
    }

    #[test]
    fn the_jewish_feasts() {
        assert_eq!(rosh_hashanah(2024), d(2024, 10, 3));
        assert_eq!(rosh_hashanah(2025), d(2025, 9, 23));
        assert_eq!(rosh_hashanah(2026), d(2026, 9, 12));
        assert_eq!(rosh_hashanah(2027), d(2027, 10, 2));
        assert_eq!(passover(2025), d(2025, 4, 13));
        assert_eq!(passover(2026), d(2026, 4, 2));
        assert_eq!(passover(2027), d(2027, 4, 22));
        assert_eq!(purim(2025), d(2025, 3, 14));
        assert_eq!(purim(2026), d(2026, 3, 3));
        assert_eq!(purim(2027), d(2027, 3, 23));
        // (25 Kislev; the first candle burns the evening before)
        assert_eq!(hanukkah(2024), d(2024, 12, 26));
        assert_eq!(hanukkah(2025), d(2025, 12, 15));
        assert_eq!(hanukkah(2026), d(2026, 12, 5));
        assert_eq!(hanukkah(2027), d(2027, 12, 25));
    }

    fn near(found: Date, expected: Date) -> bool {
        (found.number() - expected.number()).abs() <= 1
    }

    #[test]
    fn the_islamic_feasts_within_a_day() {
        // (the days the moon was or is expected to be sighted)
        assert!(near(islamic_in(2025, 10, 1)[0], d(2025, 3, 30)), "{:?}", islamic_in(2025, 10, 1));
        assert!(near(islamic_in(2026, 9, 1)[0], d(2026, 2, 18)), "{:?}", islamic_in(2026, 9, 1));
        assert!(near(islamic_in(2026, 10, 1)[0], d(2026, 3, 20)), "{:?}", islamic_in(2026, 10, 1));
        assert!(near(islamic_in(2026, 12, 10)[0], d(2026, 5, 27)), "{:?}", islamic_in(2026, 12, 10));
        assert!(near(islamic_in(2027, 10, 1)[0], d(2027, 3, 9)), "{:?}", islamic_in(2027, 10, 1));
        // every year has its Ramadan, some two beginnings (2030: in January and in December)
        for year in 2024..2050 {
            assert!(!islamic_in(year, 9, 1).is_empty(), "{year}");
        }
        assert_eq!(islamic_in(2030, 9, 1).len(), 2);
    }

    #[test]
    fn the_feasts_of_the_moon() {
        assert_eq!(lunar_new_year(2024), d(2024, 2, 10));
        assert_eq!(lunar_new_year(2025), d(2025, 1, 29));
        assert_eq!(lunar_new_year(2026), d(2026, 2, 17));
        assert_eq!(lunar_new_year(2027), d(2027, 2, 6));
        assert_eq!(lunar_new_year(2028), d(2028, 1, 26));
        assert_eq!(mid_autumn(2024), d(2024, 9, 17));
        assert_eq!(mid_autumn(2025), d(2025, 10, 6));
        assert_eq!(mid_autumn(2026), d(2026, 9, 25));
        assert_eq!(mid_autumn(2027), d(2027, 9, 15));
        assert_eq!(diwali(2023), d(2023, 11, 12));
        assert_eq!(diwali(2024), d(2024, 10, 31));
        assert_eq!(diwali(2025), d(2025, 10, 20));
        assert_eq!(diwali(2026), d(2026, 11, 8));
        assert_eq!(diwali(2027), d(2027, 10, 29));
        assert_eq!(diwali(2028), d(2028, 10, 17));
        assert_eq!([holi(2023), holi(2024), holi(2025)], [d(2023, 3, 8), d(2024, 3, 25), d(2025, 3, 14)]);
        assert_eq!([holi(2026), holi(2027), holi(2028)], [d(2026, 3, 4), d(2027, 3, 22), d(2028, 3, 11)]);
        assert_eq!(vesak(2025), [d(2025, 5, 12)]);
        assert_eq!(vesak(2026).len(), 2); // a full moon at the beginning of May and one at its end
    }

    #[test]
    fn the_garden_follows_the_year() {
        // what is in its time, by name
        let prime = |date: Date| garden(date).flowers.iter().filter(|one| matches!(one.stage, Stage::Prime(_))).map(|one| one.plant.name()).collect::<Vec<_>>();
        let sorted = |date: Date| {
            let mut names = prime(date);
            names.sort_unstable();
            names
        };
        let kind = |standing: Option<Standing>| standing.map(|one| one.plant);
        assert_eq!(prime(d(2027, 1, 4)), [] as [&str; 0]);
        assert_eq!(prime(d(2027, 2, 1)), ["snowdrop"]);
        assert_eq!(sorted(d(2027, 3, 12)), ["crocus", "narcissus"]);
        assert_eq!(prime(d(2027, 3, 12))[0], "narcissus"); // in its time for two days: in front
        assert_eq!(sorted(d(2027, 4, 22)), ["bearGarlic", "dandelion", "forgetMeNot", "narcissus", "tulip"]);
        assert_eq!(prime(d(2027, 4, 22))[0], "bearGarlic");
        assert_eq!(kind(garden(d(2027, 4, 22)).branch), Some(Plant::CherryBlossom));
        // in high summer everything is out; his basil stands first, then what is new (the tomatoes have just turned red)
        assert_eq!(sorted(d(2027, 7, 16)), ["blueBasil", "carrot", "comfrey", "foxglove", "hydrangea", "rose", "sunflower", "tomato"]);
        assert_eq!(prime(d(2027, 7, 16))[..3], ["blueBasil", "tomato", "sunflower"]);
        assert_eq!(kind(garden(d(2027, 7, 16)).branch), Some(Plant::Cherries));
        assert!(prime(d(2027, 7, 1)).contains(&"tomatoGreen") && !prime(d(2027, 7, 1)).contains(&"tomato"));
        // the older ones change places with the day, so that each is beside him now and then
        let beside: std::collections::BTreeSet<&str> = (0..14).flat_map(|day| prime(d(2027, 8, 1).plus(day)).into_iter().skip(1).take(2)).collect();
        assert!(beside.len() >= 5, "{beside:?}");
        assert_eq!(sorted(d(2027, 10, 5)), ["blueBasil", "carrot", "rose", "tomato"]);
        assert_eq!(garden(d(2027, 10, 10)).small, [Plant::Pinecone]);
        // mushrooms come up in their seasons only, not every day, and not always in the same place
        assert!(mushrooms(d(2027, 5, 20)).is_empty() && mushrooms(d(2027, 12, 1)).is_empty() && mushrooms(d(2027, 2, 1)).is_empty());
        for kind in [Mushroom::Porcini, Mushroom::Parasol, Mushroom::Champignon] {
            let up: Vec<Popped> = (0..366).flat_map(|day| mushrooms(d(2027, 1, 1).plus(day))).filter(|one| one.kind == kind).collect();
            let places: std::collections::BTreeSet<usize> = up.iter().map(|one| one.place).collect();
            assert!(up.len() >= 20 && places.len() >= 4 && places.iter().all(|place| *place < MUSHROOM_PLACES), "{kind:?}: {} days, places {places:?}", up.len());
            assert!(up.iter().all(|one| (0.0..=1.0).contains(&one.through)));
        }
        let days_with = (0..366).filter(|day| !mushrooms(d(2027, 1, 1).plus(*day)).is_empty()).count();
        let in_season = (0..366).filter(|day| d(2027, 1, 1).plus(*day).within((6, 1), (11, 5))).count();
        assert!(days_with > in_season / 3 && days_with < in_season, "{days_with} of {in_season}");
        // (two clumps never stand in one place)
        assert!((0..366).all(|day| { let up = mushrooms(d(2027, 1, 1).plus(day)); up.iter().enumerate().all(|(index, one)| up[..index].iter().all(|other| other.place != one.place)) }));
        assert_eq!((kind(garden(d(2027, 10, 10)).branch), kind(garden(d(2027, 10, 10)).vine)), (Some(Plant::Apples), Some(Plant::Grapes)));
        assert_eq!(garden(d(2027, 12, 24)).small, [Plant::Pinecone]);
        // every plant has its time, and is gone when that and its fading are over
        for (plant, from, to) in TIMES {
            let there = |date: Date| {
                let found = garden(date);
                found.flowers.iter().chain(&found.sides).chain(&found.branch).chain(&found.vine).chain(&found.plums).find(|one| one.plant == plant).map(|one| one.stage)
            };
            if plant.gives() == Yield::Nothing {
                // (what merely lies about is there or not)
                assert!(garden(Date::new(2027, from.0, from.1)).small.contains(&plant) && !garden(Date::new(2027, from.0, from.1).plus(-1)).small.contains(&plant), "{plant:?}");
                continue;
            }
            assert!(matches!(there(Date::new(2027, from.0, from.1)), Some(Stage::Prime(through)) if through < 0.05), "{plant:?} on its first day");
            assert!(matches!(there(Date::new(if from > to { 2028 } else { 2027 }, to.0, to.1)), Some(Stage::Prime(through)) if through > 0.9), "{plant:?} on its last day");
            let gone = Date::new(if from > to { 2028 } else { 2027 }, to.0, to.1).plus(12);
            assert!(!matches!(there(gone), Some(Stage::Prime(_) | Stage::Fading(_))), "{plant:?} twelve days after its time: {:?}", there(gone));
        }
    }

    #[test]
    fn every_plant_goes_through_its_year() {
        let of = |plant: Plant, date: Date| garden(date).flowers.into_iter().find(|one| one.plant == plant);
        // the tulip: nothing in February, coming up in mid-March, in flower from 5 April, cut for the vase from early
        // May, fading after the 15th, cleared away by the end of the month
        assert_eq!(of(Plant::Tulip, d(2027, 2, 20)), None);
        assert!(matches!(of(Plant::Tulip, d(2027, 3, 14)).unwrap().stage, Stage::Growing(grown) if grown < 0.2));
        assert!(matches!(of(Plant::Tulip, d(2027, 4, 1)).unwrap().stage, Stage::Growing(grown) if grown > 0.8));
        let in_flower = of(Plant::Tulip, d(2027, 4, 20)).unwrap();
        assert!(in_flower.bears() && in_flower.harvested() == 0.0 && !garden(d(2027, 4, 20)).vase.contains(&Plant::Tulip));
        let cut = of(Plant::Tulip, d(2027, 5, 12)).unwrap();
        assert!(!cut.bears() && cut.harvested() > 0.5 && garden(d(2027, 5, 12)).vase.contains(&Plant::Tulip));
        assert!(matches!(of(Plant::Tulip, d(2027, 5, 18)).unwrap().stage, Stage::Fading(_)) && garden(d(2027, 5, 18)).vase.contains(&Plant::Tulip));
        assert!(matches!(of(Plant::Tulip, d(2027, 5, 22)).unwrap().stage, Stage::Fading(faded) if faded > 0.6) && !garden(d(2027, 5, 22)).vase.contains(&Plant::Tulip));
        assert_eq!(of(Plant::Tulip, d(2027, 5, 26)), None);
        // his roses flower into October: he cuts them in the last two weeks only
        assert!(of(Plant::Rose, d(2027, 9, 28)).unwrap().bears() && !of(Plant::Rose, d(2027, 10, 5)).unwrap().bears());
        // the tomato: planted in early May, green from June, red from mid-July, picked one by one from late September
        assert!(matches!(of(Plant::TomatoGreen, d(2027, 5, 10)).unwrap().stage, Stage::Growing(_)));
        assert!(of(Plant::TomatoGreen, d(2027, 6, 20)).unwrap().bears() && of(Plant::Tomato, d(2027, 6, 20)).is_none());
        let red = of(Plant::Tomato, d(2027, 8, 20)).unwrap();
        assert!(red.bears() && red.harvested() == 0.0 && !garden(d(2027, 8, 20)).crate_of.contains(&Plant::Tomato));
        let (early, late) = (of(Plant::Tomato, d(2027, 9, 29)).unwrap(), of(Plant::Tomato, d(2027, 10, 8)).unwrap());
        assert!(early.harvested() > 0.0 && late.harvested() > early.harvested() && garden(d(2027, 10, 8)).crate_of.contains(&Plant::Tomato));
        assert!(matches!(of(Plant::Tomato, d(2027, 10, 15)).unwrap().stage, Stage::Fading(_)) && of(Plant::Tomato, d(2027, 10, 22)).is_none());
        // the fruit on the branch and the vine is small and green first, and gets fewer at the end
        assert!(matches!(garden(d(2027, 5, 25)).branch.unwrap(), Standing { plant: Plant::Cherries, stage: Stage::Growing(_) }));
        assert!(matches!(garden(d(2027, 8, 1)).vine.unwrap(), Standing { plant: Plant::Grapes, stage: Stage::Growing(_) }));
        assert!(garden(d(2027, 10, 12)).vine.unwrap().harvested() > 0.5 && garden(d(2027, 9, 10)).vine.unwrap().harvested() == 0.0);
        // on every day of the year: what grows is ordered as it says (in its time, then growing, then fading)
        for day in 0..366 {
            let flowers = garden(d(2027, 1, 1).plus(day)).flowers;
            let rank = |one: &Standing| match one.stage {
                Stage::Prime(_) => 0,
                Stage::Growing(_) => 1,
                Stage::Fading(_) => 2,
            };
            assert!(flowers.windows(2).all(|pair| rank(&pair[0]) <= rank(&pair[1])), "{day}: {flowers:?}");
            for one in &flowers {
                let (Stage::Growing(part) | Stage::Prime(part) | Stage::Fading(part)) = one.stage;
                assert!((0.0..=1.0).contains(&part), "{day}: {one:?}");
            }
        }
    }

    #[test]
    fn the_air_follows_the_year() {
        // (at noon of that day, or of the next dry one: a shower keeps the bees at home)
        let noon = |month, day| (0..9).map(|later| air(d(2027, month, day).plus(later), 12)).find(|air| air.rain == 0.0).expect("a dry day");
        assert_eq!(noon(1, 15).bees, 0.0);
        assert!(noon(4, 15).bees > 0.0 && noon(4, 15).queen > 0.0);
        assert!(noon(7, 15).bees > 4.0 * noon(4, 15).bees && noon(7, 15).queen == 0.0);
        assert!(noon(7, 15).bees > 1.5 * noon(6, 5).bees); // the basil flowers
        assert!(noon(9, 20).bees > 0.0 && noon(9, 20).bees < noon(7, 15).bees);
        assert_eq!(noon(11, 5).bees, 0.0);
        assert_eq!(air(d(2027, 7, 15), 23).bees, 0.0); // they sleep
        assert_eq!(noon(3, 8).butterflies, [Butterfly::Brimstone]);
        assert!(noon(7, 20).butterflies.len() >= 7 && noon(12, 1).butterflies.is_empty());
        assert!(noon(10, 20).butterflies.contains(&Butterfly::Admiral));
        assert!(air(d(2027, 6, 25), 22).fireflies && !air(d(2027, 6, 25), 15).fireflies && !air(d(2027, 9, 1), 22).fireflies);
        assert!(noon(10, 28).leaves > noon(9, 25).leaves && noon(10, 28).leaves > noon(11, 28).leaves && noon(8, 1).leaves == 0.0);
        assert!(noon(11, 1).leaves_lie && !noon(9, 25).leaves_lie);
        // cherry petals: none while the blossom is young, most at the end of April, lying into May
        assert!(noon(4, 10).petals == 0.0 && noon(4, 20).petals > 0.0 && noon(4, 28).petals > noon(4, 20).petals && noon(4, 28).petals > noon(5, 3).petals && noon(5, 6).petals == 0.0);
        assert!(!noon(4, 15).petals_lie && noon(4, 25).petals_lie && noon(5, 8).petals_lie && !noon(5, 12).petals_lie && !noon(10, 28).petals_lie);
        assert!(air(d(2027, 8, 12), 23).shooting_stars && air(d(2027, 10, 30), 20).bats > 0.0 && noon(10, 30).bats == 0.0);
        // bats: on the nights from April to October, most in summer and around Halloween, none by day or in winter
        let night = |month, day, hour| (0..9).map(|later| air(d(2027, month, day).plus(later), hour)).find(|air| air.rain == 0.0).expect("a dry night");
        assert!(night(7, 10, 23).bats > night(4, 20, 22).bats && night(4, 20, 22).bats > 0.0 && night(7, 10, 3).bats > 0.0);
        assert!(air(d(2027, 10, 30), 20).bats > night(7, 10, 23).bats);
        // the hedgehog: asleep in winter, about from April to early November, and mostly from the evening on
        assert!(noon(1, 20).hedgehogs == 0.0 && noon(3, 31).hedgehogs == 0.0 && noon(11, 6).hedgehogs == 0.0);
        assert!(noon(6, 10).hedgehogs > 0.0 && night(6, 10, 22).hedgehogs > noon(6, 10).hedgehogs && night(6, 10, 4).hedgehogs > noon(6, 10).hedgehogs);
        assert!(noon(7, 10).bats == 0.0 && air(d(2027, 7, 10), 19).bats == 0.0 && air(d(2027, 1, 10), 23).bats == 0.0 && air(d(2027, 11, 20), 22).bats == 0.0);
        // snow: on Christmas Eve always; in a winter about every second day; never in July
        assert!(noon(12, 24).snow.falling > 0.0 && noon(12, 24).snow.lies);
        let snowy = (0..90).filter(|day| air(d(2026, 12, 1).plus(*day), 12).snow.lies).count();
        assert!((30..=60).contains(&snowy), "{snowy} snowy days of 90");
        let falling = (0..90).filter(|day| air(d(2026, 12, 1).plus(*day), 12).snow.falling > 0.0).count();
        assert!(falling > 15 && falling < snowy + 1, "{falling} of {snowy}");
        assert!((0..59).any(|day| air(d(2027, 1, 2).plus(day), 12).snow.snowman));
        assert_eq!(noon(7, 1).snow, Snow::default());
        // swallows in summer, storks from March; rain on about every fifth day from March to November, never in winter,
        // and then no bee flies
        assert!(noon(6, 1).swallows + noon(6, 2).swallows > 0.0 && noon(11, 1).swallows == 0.0 && noon(1, 15).storks == 0.0);
        assert!((0..30).any(|day| air(d(2027, 5, 1).plus(day), 12).storks > 0.0));
        let showers = (0..275).filter(|day| (0..8).any(|span| air(d(2027, 3, 1).plus(*day), span * 3).rain > 0.0)).count();
        assert!((25..=90).contains(&showers), "{showers} days with a shower");
        assert!((0..90).all(|day| air(d(2026, 12, 1).plus(day), 12).rain == 0.0));
        let wet = (0..275).map(|day| air(d(2027, 3, 1).plus(day), 12)).find(|air| air.rain > 0.0).expect("a shower at noon");
        assert!(wet.bees == 0.0 && wet.butterflies.is_empty() && !wet.ladybirds);
        // his plum tree through the year; its plums hang on it, not among the flowers
        assert_eq!([(1, 15), (4, 10), (7, 1), (10, 20), (11, 20)].map(|(month, day)| garden(d(2027, month, day)).foliage), [Foliage::Bare, Foliage::Blossom, Foliage::Green, Foliage::Autumn, Foliage::Bare]);
        assert!(matches!(garden(d(2027, 7, 20)).plums, Some(Standing { plant: Plant::Plum, stage: Stage::Growing(_) })) && garden(d(2027, 9, 1)).plums.unwrap().bears() && garden(d(2027, 11, 1)).plums.is_none());
        assert!((0..366).all(|day| garden(d(2027, 1, 1).plus(day)).flowers.iter().all(|one| one.plant != Plant::Plum)));
        assert!(garden(d(2027, 9, 28)).crate_of.contains(&Plant::Plum));
        // his pile: empty in summer; the zucchini come as they are picked, the tubers as they are dug up, each pumpkin
        // as it leaves the vine; full in mid-November; then it shrinks, and never grows, to the end of February
        let lies = |date: Date| stock(date).len();
        assert_eq!((lies(d(2027, 7, 1)), lies(d(2027, 9, 10)), lies(d(2027, 9, 11)), lies(d(2027, 9, 20))), (0, 0, 1, 3));
        assert_eq!((lies(d(2027, 10, 18)), lies(d(2027, 10, 20)), lies(d(2027, 10, 21)), lies(d(2027, 10, 25)), lies(d(2027, 11, 16))), (1, 2, 2, 5, 18));
        // (and the tubers of the Jerusalem artichoke: three under the plant, then two, one, none)
        let in_the_soil = |date: Date| garden(date).sides.iter().find(|one| one.plant == Plant::JerusalemArtichoke).map(|one| 3 - (one.harvested() * 3.0).floor() as usize);
        assert_eq!((in_the_soil(d(2027, 10, 18)), in_the_soil(d(2027, 10, 19)), in_the_soil(d(2027, 10, 22)), in_the_soil(d(2027, 10, 25))), (Some(3), Some(2), Some(1), Some(0)));
        // his walnut tree: bare in winter, catkins and young leaves from 20 April, green with eight nuts in summer,
        // the nuts dropping from 20 September, golden in late October, bare again
        let walnut = |month: u32, day: u32| walnut_tree(d(2027, month, day));
        assert_eq!((walnut(1, 15).leafing, walnut(4, 25).leafing, walnut(7, 15).leafing, walnut(10, 20).leafing, walnut(11, 20).leafing), (Leafing::Bare, Leafing::Catkins, Leafing::Green, Leafing::Autumn, Leafing::Bare));
        assert_eq!((walnut(6, 1).nuts, walnut(7, 15).nuts, walnut(9, 19).nuts, walnut(10, 26).nuts), (0, 8, 8, 0));
        assert!(!walnut(8, 1).ripe && walnut(9, 25).ripe && walnut(10, 5).nuts < 8 && walnut(10, 5).nuts > 0);
        // (at its foot the hedgehog's winter pile, from when the leaves are down to the day it wakes; nettles
        // before its hole in their season; and the hedgehog is out only while there is no pile, but for the first
        // days of the pile, in which it moves in)
        assert!(walnut(10, 25).pile && walnut(1, 15).pile && walnut(3, 31).pile && !walnut(4, 1).pile && !walnut(10, 24).pile);
        assert!(walnut(6, 1).nettles && walnut(10, 10).nettles && !walnut(5, 31).nettles && !walnut(10, 11).nettles);
        assert!(air(d(2027, 4, 1), 20).hedgehogs > 0.0 && air(d(2027, 3, 31), 20).hedgehogs == 0.0);
        assert!(stock(d(2027, 10, 21)).contains(&(Stored::Pumpkin, 14)) && stock(d(2028, 2, 26)) == [(Stored::Pumpkin, 0)] && lies(d(2028, 2, 27)) == 0);
        for day in 0..105 {
            let (today, tomorrow) = (lies(d(2027, 11, 16).plus(day)), lies(d(2027, 11, 16).plus(day + 1)));
            assert!(tomorrow <= today && today - tomorrow <= 1, "one thing at a time: day {day}");
        }
        // (a thing goes on the day its plant gives it up: the vine has two pumpkins, then one, then none)
        let on_the_vine = |date: Date| garden(date).sides.iter().find(|one| one.plant == Plant::Pumpkin).map(|one| 2 - (one.harvested() * 2.0).floor() as usize);
        assert_eq!((on_the_vine(d(2027, 10, 20)), on_the_vine(d(2027, 10, 21)), on_the_vine(d(2027, 10, 24)), on_the_vine(d(2027, 10, 25))), (Some(2), Some(1), Some(1), Some(0)));
        // his winter stock: from mid-November, when nothing falls any more, to the end of February
        assert!(winter_stock(d(2027, 11, 16)) && winter_stock(d(2027, 12, 24)) && winter_stock(d(2028, 2, 29)) && !winter_stock(d(2027, 11, 15)) && !winter_stock(d(2027, 3, 1)) && !winter_stock(d(2027, 7, 1)));
        // the dandelion, head by head: one flower and two buds at first, all yellow by early May, then clocks, then
        // the wind takes the seeds of one after the other, and at the end three bare stalks
        assert_eq!(dandelion_heads(0.0), [Head::Flower, Head::Bud, Head::Bud]);
        assert_eq!(dandelion_heads(0.32), [Head::Flower, Head::Flower, Head::Flower]);
        assert_eq!(dandelion_heads(0.5), [Head::Clock, Head::Flower, Head::Flower]);
        assert_eq!(dandelion_heads(0.6), [Head::Blowing, Head::Clock, Head::Flower]);
        assert_eq!(dandelion_heads(0.75), [Head::Bare, Head::Blowing, Head::Clock]);
        assert_eq!(dandelion_heads(1.0), [Head::Bare, Head::Bare, Head::Bare]);
        // (its seeds drift by while it has clocks, most while one is being emptied; none while it is all yellow)
        assert!(noon(4, 20).seeds == 0.0 && noon(5, 3).seeds > 0.0 && (4..=31).any(|day| noon(5, day).seeds > 1.0) && noon(6, 5).seeds == 0.0);
        // ladybirds from April to September, dandelion seeds in May, nuts in autumn
        assert!(noon(6, 1).ladybirds && !noon(11, 1).ladybirds && !air(d(2027, 6, 1), 23).ladybirds);
        assert!(noon(5, 15).seeds > 0.0 && noon(8, 1).seeds == 0.0);
        let falling = |month, day| noon(month, day).windfall.iter().map(|(kind, _)| kind.name()).collect::<Vec<_>>();
        assert_eq!(falling(7, 1), [] as [&str; 0]);
        assert_eq!(falling(8, 28), ["plum", "apple"]);
        assert_eq!(falling(10, 5), ["apple", "hazelnut", "acorn", "walnut", "chestnut"]);
        assert_eq!(falling(11, 10), ["acorn"]);
        assert!(air(d(2027, 10, 5), 23).windfall.is_empty());
    }

    fn named(date: Date, hour: u32) -> Vec<&'static str> {
        occasions(date, hour).iter().map(|occasion| occasion.name).collect()
    }

    #[test]
    fn the_feasts_of_a_year() {
        assert_eq!(named(d(2026, 12, 31), 12), ["newYearsEve"]);
        assert_eq!(named(d(2027, 3, 20), 12), ["springBegins", "nowruz"]);
        // Easter 2027 is on 28 March: eggs from the Thursday before to Easter Monday
        assert_eq!(named(d(2027, 3, 24), 12), [] as [&str; 0]);
        assert!(occasions(d(2027, 3, 25), 12)[0].eggs && !occasions(d(2027, 3, 25), 12)[0].greets);
        assert!(occasions(d(2027, 3, 28), 12)[0].eggs && occasions(d(2027, 3, 28), 12)[0].greets);
        assert!(named(d(2027, 3, 29), 12).contains(&"easter") && !named(d(2027, 3, 30), 12).contains(&"easter"));
        // Rose Monday, the first day of Ramadan, and the third day of the Chinese New Year
        assert_eq!(named(d(2027, 2, 8), 12), ["carnival", "ramadan", "lunarNewYear"]);
        assert_eq!(named(d(2027, 5, 16), 12), ["pentecost"]);
        assert_eq!(named(d(2027, 5, 9), 12), ["mothersDay"]);
        assert_eq!(named(d(2027, 10, 3), 12), ["harvest", "roshHashanah"]);
        assert!(occasions(d(2027, 11, 1), 12)[0].greets && !occasions(d(2027, 11, 2), 12)[0].greets && named(d(2027, 11, 2), 12) == ["dayOfTheDead"]);
        // the hemp plant: on 20 April only
        assert!(named(d(2027, 4, 20), 12).contains(&"hempDay") && !named(d(2027, 4, 19), 12).contains(&"hempDay") && !named(d(2027, 4, 21), 12).contains(&"hempDay"));
        // King's Day: 27 April, in 2031 (a Sunday) the day before
        assert!(named(d(2027, 4, 27), 12).contains(&"kingsDay") && !named(d(2027, 4, 26), 12).contains(&"kingsDay"));
        assert!(named(d(2031, 4, 26), 12).contains(&"kingsDay") && !named(d(2031, 4, 27), 12).contains(&"kingsDay"));
        // every name is known, and each is given at least once in three years
        let mut seen = std::collections::BTreeSet::new();
        for day in 0..(3 * 366) {
            for hour in [10, 20] {
                for occasion in occasions(d(2026, 1, 1).plus(day), hour) {
                    assert!(OCCASIONS.contains(&occasion.name) || MORE_OCCASIONS.contains(&occasion.name), "{}", occasion.name);
                    seen.insert(occasion.name);
                }
            }
        }
        for name in OCCASIONS.iter().chain(&MORE_OCCASIONS) {
            assert!(seen.contains(name), "{name} never comes");
        }
    }

    #[test]
    fn advent_and_hanukkah_count_their_candles() {
        // 2026: the Sundays of Advent are 29 November and 6, 13, 20 December; Hanukkah's first candle on 4 December
        let wreath = |day| occasions(d(2026, 12, day), 12).into_iter().find(|occasion| occasion.name.starts_with("advent")).map(|occasion| (occasion.symbol, occasion.greets));
        assert_eq!(wreath(5), Some((Some(Symbol::Wreath(1)), false)));
        assert_eq!(wreath(6), Some((Some(Symbol::Wreath(2)), true)));
        assert_eq!(wreath(20), Some((Some(Symbol::Wreath(4)), true)));
        assert_eq!(wreath(23), Some((Some(Symbol::Wreath(4)), false)));
        assert_eq!(wreath(24), None);
        let candles = |day, hour| occasions(d(2026, 12, day), hour).into_iter().find(|occasion| occasion.name == "hanukkah").map(|occasion| occasion.count);
        assert_eq!(candles(4, 12), None);
        assert_eq!(candles(4, 18), Some(1));
        assert_eq!(candles(5, 12), Some(1));
        assert_eq!(candles(5, 18), Some(2));
        assert_eq!(candles(11, 18), Some(8));
        assert_eq!(candles(12, 12), Some(8));
        assert_eq!(candles(12, 18), None);
        // 2027: the first candle on Christmas Eve, the last days in January 2028
        assert_eq!(occasions(d(2028, 1, 1), 12).iter().find(|occasion| occasion.name == "hanukkah").map(|occasion| occasion.count), Some(8));
        // Ramadan 2027 begins around 8 February: the lantern all of the first day, later in the evenings only
        let first = islamic_in(2027, 9, 1)[0];
        assert!(named(first, 10).contains(&"ramadan") && !named(first.plus(5), 10).contains(&"ramadan") && named(first.plus(5), 19).contains(&"ramadan"));
    }

    #[test]
    #[ignore]
    fn show_the_moons() {
        for year in 2023..=2028 {
            println!("{year}: new year {:?} mid-autumn {:?} diwali {:?} holi {:?} vesak {:?}", lunar_new_year(year), mid_autumn(year), diwali(year), holi(year), vesak(year));
            println!("   moons Oct-Nov: {:?}", moons_between(Date::new(year, 10, 17), Date::new(year, 11, 15), false).iter().map(|m| (day_of(*m, 0.0), ((m + 0.5).fract() * 24.0 * 100.0).round() / 100.0)).collect::<Vec<_>>());
            println!("   full Feb-Mar: {:?}", moons_between(Date::new(year, 2, 25), Date::new(year, 3, 27), true).iter().map(|m| (day_of(*m, 0.0), ((m + 0.5).fract() * 24.0 * 100.0).round() / 100.0)).collect::<Vec<_>>());
        }
    }
}
