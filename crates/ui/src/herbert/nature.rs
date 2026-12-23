//! Herbert's surroundings come alive here (2.0.0). Once a minute the almanac is asked what the day brings, and the two
//! layers around his drawing are filled anew when that changed: the flowers of the season, snow or fallen leaves, a
//! feast's symbol, hidden eggs, the constellations of the hour. Every four seconds something may fly by or fall, as
//! often as the almanac says. And he takes part: he greets for a feast, watches a butterfly, is amazed by a queen bee,
//! counts the eggs you find, names a constellation, and takes his coffee break with a large cup. And a click on
//! anything around him makes him tell something about it (`under`, `tell`): a star, a flower, a bee, the sun.
//!
//! Nothing here knows more of the app than he does, and nothing leaves the window. The place for the night sky is
//! taken from the system's time zone; nobody is asked for a location.
//!
//! To try a day: `localStorage.setItem('herbert-day', '2027-04-03T10')` in the window's console, then reopen the
//! window (and `removeItem` to return to today). `herbert-nature` set to `off` leaves all of this out.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use wasm_bindgen::JsCast;
use web_sys::{Element, MouseEvent, VisibilityState};

use super::{
    Inner, Interval, ReactOptions,
    almanac::{self, Air, Butterfly, Date, Garden, Head, Occasion, Plant, Stage, Windfall},
    between,
    nature_art::{self as art, Flight, Hedgehog, Scene},
    sky,
};
use super::web::{document, js_get, now, store, stored};

/// Every so often something may come by.
const BREATH: f64 = 4000.0;
/// Between two remarks of his about what is around him (a flower, the stars), in milliseconds.
const BETWEEN_REMARKS: f64 = 20.0 * 60.0 * 1000.0;
/// At most so many bees and butterflies at once.
const ALOFT: u32 = 3;

pub(super) struct Nature {
    /// What stands (flowers, symbols, snow, the sky): written anew when the almanac says something else.
    back: Element,
    front: Element,
    /// What has left his card: the vine's shoots and the nasturtium's, each in a layer of its own at a corner of the
    /// card, which nothing cuts off.
    out: (Element, Element),
    /// What comes and goes by itself.
    back_moving: Element,
    front_moving: Element,
    /// Latitude and longitude, roughly.
    place: (f64, f64),
    drawn: RefCell<String>,
    occasions: RefCell<Vec<Occasion>>,
    air: RefCell<Air>,
    garden: RefCell<Garden>,
    /// The eggs found today.
    found: RefCell<Vec<u32>>,
    /// The feasts he has greeted for (kept by the window, so that an evening's greeting is not said again next morning).
    greeted: RefCell<Vec<String>>,
    aloft: Cell<u32>,
    /// The stars are out (the sun is well below the horizon). His own night, by the clock, is something else: his
    /// nightcap and his sleep go by that.
    dark: Cell<bool>,
    heaven: Cell<Option<sky::Heaven>>,
    /// A nut lies on the ground, or the squirrel is on its errand or still chewing: no second nut until then.
    squirrel_busy: Cell<bool>,
    /// The hedgehog that is on his card just now, if one is.
    hedgehog: RefCell<Option<Hog>>,
    last_remark: Cell<f64>,
    last_watch: Cell<f64>,
    /// Where the last press on his card was, in the page: he looks there when he tells about what lies there.
    pressed: Cell<(f64, f64)>,
    spawner: RefCell<Option<Interval>>,
}

/// The day and hour he lives by: now, or the day somebody set to try one. Also the moment in milliseconds since 1970
/// (for the stars) and the minute.
fn today() -> (Date, u32, u32, f64) {
    if let Some(tried) = stored("herbert-day")
        && let Some((day, hour)) = tried.split_once('T')
        && let [year, month, date] = day.split('-').filter_map(|part| part.parse::<i32>().ok()).collect::<Vec<_>>()[..]
        && let Ok(hour) = hour.trim_end_matches(":00").parse::<u32>()
        && (1..=12).contains(&month)
        && (1..=31).contains(&date)
        && hour < 24
    {
        let moment = js_sys::Date::new_with_year_month_day_hr_min_sec(year as u32, month - 1, date, hour as i32, 0, 0).get_time();
        return (Date::new(year, month as u32, date as u32), hour, 0, moment);
    }
    let now = js_sys::Date::new_0();
    (Date::new(now.get_full_year() as i32, now.get_month() + 1, now.get_date()), now.get_hours(), now.get_minutes(), now.get_time())
}

fn zone() -> String {
    let format = js_sys::Intl::DateTimeFormat::new(&js_sys::Array::new(), &js_sys::Object::new());
    js_get(&format.resolved_options().into(), "timeZone").as_string().unwrap_or_default()
}

fn kept_list(key: &str) -> Vec<String> {
    stored(key).and_then(|kept| serde_json::from_str::<Vec<String>>(&kept).ok()).unwrap_or_default()
}

/// Makes the two layers around his drawing and starts what lives in them.
pub(super) fn attach(inner: &Rc<Inner>) {
    let style = document().create_element("style").expect("a style");
    style.set_text_content(Some(include_str!("nature.css")));
    let _ = inner.root.prepend_with_node_1(&style);
    // The two layers cover his whole card (so that there is a sky above him): the one behind lies before the stage he
    // stands on, the one in front after it.
    let both = r#"<g class="hn-static"></g><g class="hn-moving"></g>"#;
    if let Ok(Some(stage)) = inner.root.query_selector(".herbert-stage") {
        let _ = stage.insert_adjacent_html("beforebegin", &art::layer("back", both));
        let _ = stage.insert_adjacent_html("afterend", &art::layer("front", both));
    }
    // (and a third, at the corner of his card, for what the vine sends out of it)
    for which in ["vine", "nasturtium"] {
        let _ = inner.root.insert_adjacent_html("beforeend", &art::escape_layer(which, r#"<g class="hn-static"></g>"#));
    }
    // Into his own drawing: what he wears on his head and shoulders for a feast.
    if let Ok(Some(hats)) = inner.svg.query_selector(".hats") {
        let _ = hats.insert_adjacent_html("afterbegin", &format!("{}{}", art::bunny_ears(), art::calavera()));
    }
    if let Ok(Some(strap)) = inner.svg.query_selector(".strap") {
        let _ = strap.insert_adjacent_html("beforebegin", art::serape());
    }
    // (his sunglasses: the ones of 1.0.x lie under his eyes, so the eyes showed through them)
    if let Ok(Some(mouth)) = inner.svg.query_selector(".mouth") {
        let _ = mouth.insert_adjacent_html("beforebegin", art::shades());
    }
    let part = |selector: &str| inner.root.query_selector(selector).ok().flatten().unwrap_or_else(|| panic!("no {selector}"));
    // (the eggs of today; yesterday's list is forgotten)
    let day = today().0;
    let key = format!("{}-{}-{}", day.year, day.month, day.day);
    let found = kept_list("herbert-eggs").split_first().filter(|(kept, _)| **kept == key).map(|(_, found)| found.iter().filter_map(|egg| egg.parse().ok()).collect()).unwrap_or_default();
    let nature = Rc::new(Nature {
        back: part(".herbert-nature-back .hn-static"),
        front: part(".herbert-nature-front .hn-static"),
        out: (part(".herbert-escape-vine .hn-static"), part(".herbert-escape-nasturtium .hn-static")),
        back_moving: part(".herbert-nature-back .hn-moving"),
        front_moving: part(".herbert-nature-front .hn-moving"),
        place: sky::place_of(&zone()),
        drawn: RefCell::new(String::new()),
        occasions: RefCell::new(Vec::new()),
        air: RefCell::new(Air::default()),
        garden: RefCell::new(Garden::default()),
        found: RefCell::new(found),
        greeted: RefCell::new(kept_list("herbert-greeted")),
        aloft: Cell::new(0),
        dark: Cell::new(false),
        heaven: Cell::new(None),
        squirrel_busy: Cell::new(false),
        hedgehog: RefCell::new(None),
        last_remark: Cell::new(now() - BETWEEN_REMARKS + 90_000.0), // (the first one a minute and a half after he appears)
        last_watch: Cell::new(0.0),
        pressed: Cell::new((0.0, 0.0)),
        spawner: RefCell::new(None),
    });
    inner.add("has-nature");
    // (his card cuts off what the layers draw beyond it)
    if let Some(home) = inner.root.parent_element() {
        let _ = home.class_list().add_1("herbert-nature-home");
    }
    let herbert = Rc::downgrade(inner);
    *nature.spawner.borrow_mut() = Some(Interval::every(BREATH as i32, move || {
        if let Some(herbert) = herbert.upgrade() {
            breathe(&herbert);
        }
    }));
    *inner.nature.borrow_mut() = Some(nature);
    let stage: web_sys::EventTarget = inner.root.clone().into();
    inner.listen(&stage, "click", true, clicked);
    tick(inner, false);
}

fn with(inner: &Rc<Inner>) -> Option<Rc<Nature>> {
    inner.nature.borrow().clone()
}

/// Once a minute (and when he is made): what the day brings now. `aloud`: he may say something about it (not in his
/// first moment, when his greeting is due).
pub(super) fn tick(inner: &Rc<Inner>, aloud: bool) {
    let Some(nature) = with(inner) else { return };
    let (date, hour, minute, moment) = today();
    let (garden, air, occasions) = (almanac::garden(date), almanac::air(date, hour), almanac::occasions(date, hour));
    for old in nature.occasions.borrow().iter().filter(|old| !occasions.iter().any(|new| new.name == old.name)) {
        inner.remove(&format!("occasion-{}", old.name));
    }
    for occasion in &occasions {
        inner.add(&format!("occasion-{}", occasion.name));
    }
    (*nature.garden.borrow_mut(), *nature.air.borrow_mut(), *nature.occasions.borrow_mut()) = (garden, air, occasions);
    draw(inner, &nature, hour, moment);
    if aloud {
        speak(inner, &nature, date, hour, minute, moment);
    }
}

fn draw(inner: &Rc<Inner>, nature: &Nature, hour: u32, moment: f64) {
    let (air, occasions) = (nature.air.borrow(), nature.occasions.borrow());
    let heaven = sky::heaven(sky::days_of(moment), nature.place.0, nature.place.1);
    let dark = sky::light(heaven.sun.height).dark;
    let (heaven_back, tint) = sky::heaven_markup(&heaven, air.rain > 0.0, "h");
    nature.heaven.set(Some(heaven));
    nature.dark.set(dark);
    inner.toggle("sky-dark", dark);
    let _ = hour;
    let scene = Scene {
        garden: nature.garden.borrow().clone(),
        snow: air.snow,
        leaves_lie: air.leaves_lie,
        petals_lie: air.petals_lie,
        fireflies: air.fireflies,
        symbols: occasions.iter().filter_map(|occasion| occasion.symbol).collect(),
        eggs: occasions.iter().any(|occasion| occasion.eggs).then(|| nature.found.borrow().clone()),
        pumpkin: inner.has("season-halloween"),
        sky: if dark { sky::markup(sky::days_of(moment), nature.place.0, nature.place.1) } else { String::new() },
        heaven: heaven_back,
        tint,
        bees_about: air.bees > 0.0,
        raining: air.rain > 0.0,
        ladybirds: air.ladybirds,
        stock: almanac::winter_stock(today().0),
        pile: almanac::stock(today().0),
    };
    let (back, front) = art::layers(&scene);
    let out = art::escape(&scene);
    let both = format!("{back}\u{0}{front}\u{0}{}\u{0}{}", out.0, out.1);
    if *nature.drawn.borrow() != both {
        nature.back.set_inner_html(&back);
        nature.front.set_inner_html(&front);
        nature.out.0.set_inner_html(&out.0);
        nature.out.1.set_inner_html(&out.1);
        *nature.drawn.borrow_mut() = both;
    }
}

/// What a feast's greeting is remembered by: its name with the day, or with the candle and the winter it belongs to.
fn token(occasion: &Occasion, date: Date) -> String {
    if occasion.count > 0 {
        format!("{}:{}:{}", occasion.name, occasion.count, if date.month < 6 { date.year - 1 } else { date.year })
    } else {
        format!("{}:{}-{}-{}", occasion.name, date.year, date.month, date.day)
    }
}

/// Whether today's feast has a greeting of its own for the old season's line (Christmas Eve: "Merry Christmas" and
/// not "A hat for the season").
pub(super) fn greets_for(inner: &Rc<Inner>, season: &str) -> bool {
    season == "christmas" && with(inner).is_some_and(|nature| nature.occasions.borrow().iter().any(|occasion| occasion.name == "christmas" && occasion.greets))
}

fn speak(inner: &Rc<Inner>, nature: &Nature, date: Date, hour: u32, minute: u32, moment: f64) {
    if !inner.calm() || !inner.may_speak_up() {
        return;
    }
    // A feast first.
    let due = nature.occasions.borrow().iter().find(|occasion| occasion.greets && !nature.greeted.borrow().contains(&token(occasion, date))).copied();
    if let Some(occasion) = due {
        let vars = vec![("n".to_string(), occasion.count.to_string())];
        let text = inner.line(&format!("occasions.{}", occasion.name), &vars);
        let mut greeted = nature.greeted.borrow_mut();
        greeted.push(token(&occasion, date));
        let from = greeted.len().saturating_sub(40);
        greeted.drain(..from);
        store("herbert-greeted", serde_json::to_string(&*greeted).ok().as_deref());
        drop(greeted);
        if !text.is_empty() {
            return inner.react("feast", ReactOptions { text: Some(text), vars, ..ReactOptions::default() });
        }
    }
    // His coffee break: in the late morning and in the afternoon, once each.
    let coffee = match (hour, minute) {
        (10, 30..) | (11, _) => Some("coffee-morning"),
        (15, _) => Some("coffee-afternoon"),
        _ => None,
    };
    if let Some(key) = coffee
        && inner.once(key)
    {
        return inner.react("coffeeBreak", ReactOptions::default());
    }
    if nature.air.borrow().snow.falling > 0.0 && inner.once("snow") {
        return inner.react("firstSnow", ReactOptions::default());
    }
    if nature.air.borrow().rain > 0.0 && inner.once("rain") {
        return inner.react("rain", ReactOptions::default());
    }
    // An eclipse does not wait for his next remark (the sun is gone for minutes only): the moon before the sun by
    // day, the Earth's shadow on the moon by night. Once a day each kind.
    if let Some(heaven) = nature.heaven.get()
        && nature.air.borrow().rain == 0.0
    {
        let found = if let Some(bite) = heaven.bite.filter(|bite| bite.deep > 0.03 && heaven.sun.height > 1.0) {
            Some((if bite.whole && bite.size >= 1.0 { "totalEclipse" } else if bite.whole { "annularEclipse" } else { "solarEclipse" }, heaven.sun))
        } else {
            heaven.shadow.filter(|_| heaven.moon.height > 3.0 && nature.dark.get()).map(|shadow| (if shadow.whole { "bloodMoon" } else { "lunarEclipse" }, heaven.moon))
        };
        if let Some((key, stand)) = found
            && inner.once(key)
        {
            let text = inner.line(&format!("sky.{key}"), &[]);
            if !text.is_empty() {
                nature.last_remark.set(now());
                inner.react("stars", ReactOptions { text: Some(text), ..ReactOptions::default() });
                let (x, y) = sky::spot(stand, heaven.latitude);
                inner.look_at_svg(x, y, 4000.0);
                return;
            }
        }
    }
    if now() - nature.last_remark.get() < BETWEEN_REMARKS {
        return;
    }
    // Then what stands around him: the stars at night, else a flower that is out.
    let remark = |reaction: &str, key: String, gaze: Option<(f64, f64)>| {
        let text = inner.line(&key, &[]);
        if text.is_empty() {
            return false;
        }
        nature.last_remark.set(now());
        inner.react(reaction, ReactOptions { text: Some(text), ..ReactOptions::default() });
        if let Some((x, y)) = gaze {
            inner.look_at_svg(x, y, 4000.0);
        }
        true
    };
    let _ = hour;
    if nature.dark.get() {
        // (a full moon first, when it stands in the sky)
        if let Some(heaven) = nature.heaven.get()
            && heaven.lit > 0.97
            && heaven.moon.height > 8.0
            && inner.once("full-moon")
        {
            let (x, y) = sky::spot(heaven.moon, heaven.latitude);
            if remark("stars", "sky.fullMoon".to_string(), Some((x, y.max(4.0)))) {
                return;
            }
        }
        // (then a planet that is up, each once a night)
        if let Some(heaven) = nature.heaven.get()
            && nature.air.borrow().rain == 0.0
        {
            for (planet, stand) in sky::PLANETS.iter().zip(heaven.planets) {
                if let Some(stand) = stand
                    && inner.once(&format!("sky-{}", planet.name()))
                    && remark("stars", format!("sky.{}", planet.name()), Some(sky::spot(stand, heaven.latitude)))
                {
                    return;
                }
            }
        }
        let names = sky::names(sky::days_of(moment), nature.place.0, nature.place.1);
        for (index, name) in names.iter().enumerate() {
            if inner.once(&format!("sky-{name}")) && remark("stars", format!("sky.{name}"), Some(sky::SPOTS[index.min(1)])) {
                return;
            }
        }
        return;
    }
    if nature.air.borrow().ladybirds && inner.once("ladybird") {
        nature.last_remark.set(now());
        return inner.react("ladybird", ReactOptions::default());
    }
    let garden = nature.garden.borrow().clone();
    // He keeps his garden in shape. A round with the watering can, mornings and evenings when it is dry and
    // something grows:
    let grows = garden.flowers.iter().any(|one| !matches!(one.stage, Stage::Fading(_)));
    if grows && nature.air.borrow().rain == 0.0 && matches!(hour, 7..=9 | 17..=19) && inner.once(if hour < 12 { "watering-morning" } else { "watering-evening" }) {
        nature.last_remark.set(now());
        return inner.react("tend", ReactOptions::default());
    }
    // what he is picking these days (it lies in the crate beside him), and the flowers he cut for the vase:
    for plant in &garden.crate_of {
        if inner.once(&format!("harvest-{}", plant.name())) && remark("bloom", format!("harvest.{}", plant.name()), Some((152.0, 150.0))) {
            return;
        }
    }
    if !garden.vase.is_empty() && inner.once("vase") && remark("bloom", "garden.vase".to_string(), Some((57.0, 148.0))) {
        return;
    }
    // what is out or ripe (of the flowers, those beside him; what stands beyond his frame he leaves to be found):
    let beside = garden.flowers.iter().take(3).chain(&garden.branch).chain(&garden.vine).chain(&garden.plums).filter(|one| one.bears()).map(|one| one.plant);
    for plant in beside.chain(garden.small.iter().copied()) {
        if inner.once(&format!("bloom-{}", plant.name())) && remark("bloom", format!("blooms.{}", plant.name()), None) {
            return;
        }
    }
    // (mushrooms: wherever they have come up)
    if !garden.mushrooms.is_empty() && inner.once("bloom-mushroom") && remark("bloom", "blooms.mushroom".to_string(), None) {
        return;
    }
    // his winter stock (it lies beyond his frame: a word about it tells where to look)
    if almanac::winter_stock(date) && inner.once("stock") && remark("bloom", "garden.stock".to_string(), Some((0.0, 150.0))) {
        return;
    }
    // the wind is emptying one of the dandelion's clocks:
    let blowing = garden.flowers.iter().any(|one| one.plant == Plant::Dandelion && matches!(one.stage, Stage::Prime(through) if almanac::dandelion_heads(through).contains(&Head::Blowing)));
    if blowing && inner.once("dandelion-seeds") && remark("bloom", "garden.seeds".to_string(), None) {
        return;
    }
    // and what is coming up, and what he has cut back:
    if garden.flowers.iter().any(|one| matches!(one.stage, Stage::Growing(grown) if grown < 0.5)) && inner.once("sprout") && remark("bloom", "garden.sprout".to_string(), None) {
        return;
    }
    if garden.flowers.iter().any(|one| matches!(one.stage, Stage::Fading(_))) && inner.once("tidy") {
        remark("bloom", "garden.tidy".to_string(), None);
    }
}

/// Puts something into a layer and takes it away again when its time is over.
fn release(inner: &Rc<Inner>, layer: &Element, markup: &str, seconds: f64, counted: bool) {
    let _ = layer.insert_adjacent_html("beforeend", markup);
    let Some(piece) = layer.last_element_child() else { return };
    if counted && let Some(nature) = with(inner) {
        nature.aloft.set(nature.aloft.get() + 1);
    }
    inner.later(seconds * 1000.0 + 300.0, move |herbert| {
        piece.remove();
        if counted && let Some(nature) = with(herbert) {
            nature.aloft.set(nature.aloft.get().saturating_sub(1));
        }
    });
}

/// A flight from one side to the other.
fn flight(low: f64, high: f64, seconds: (f64, f64), bob: (f64, f64), size: f64) -> Flight {
    let rightwards = js_sys::Math::random() < 0.5;
    let y = between(low, high);
    Flight {
        from: if rightwards { -14.0 } else { 214.0 },
        to: if rightwards { 214.0 } else { -14.0 },
        y,
        y2: (y + between(-28.0, 28.0)).clamp(low, high),
        seconds: between(seconds.0, seconds.1),
        bob: bob.0,
        bob_seconds: bob.1,
        size: size * between(0.9, 1.1),
    }
}

/// His eyes follow something on its way, while the reaction it started plays.
fn watch(inner: &Rc<Inner>, reaction: &'static str, flight: Flight) {
    let steps = (flight.seconds / 0.4) as u32;
    for step in 1..steps {
        inner.later(f64::from(step) * 400.0, move |herbert| {
            if herbert.reaction.get().is_some_and(|playing| playing.name == reaction) {
                let (x, y) = flight.at(f64::from(step) * 0.4);
                herbert.look_at_svg(x.clamp(4.0, 196.0), y, 700.0);
            }
        });
    }
}

/// Every four seconds: what may come by now.
fn breathe(inner: &Rc<Inner>) {
    let Some(nature) = with(inner) else { return };
    if inner.destroyed.get() || !inner.enabled.get() || document().visibility_state() != VisibilityState::Visible {
        return;
    }
    let air = nature.air.borrow().clone();
    let chance = |a_minute: f64| js_sys::Math::random() < a_minute * BREATH / 60_000.0;
    let some = |a_minute: f64| {
        let expected = a_minute * BREATH / 60_000.0;
        expected.floor() as u32 + u32::from(js_sys::Math::random() < expected.fract())
    };
    for _ in 0..some(air.snow.falling) {
        let behind = js_sys::Math::random() < 0.45;
        let seconds = between(7.0, 12.0);
        let seconds = seconds * 1.4; // (from the top of his card now)
        let flake = art::faller(&art::telling("snow", 0.0, &art::flake((js_sys::Math::random() * 3.0) as u32)), between(-4.0, 204.0), between(-12.0, 16.0), seconds, between(2.0, 3.4), between(0.7, 1.3), if behind { 158.0 } else { 164.0 }, "");
        release(inner, if behind { &nature.back_moving } else { &nature.front_moving }, &flake, seconds, false);
    }
    for _ in 0..some(air.petals) {
        // (from the branch, which comes down from the card's left edge to a little into his frame)
        let x = between(-84.0, 6.0);
        let seconds = between(5.0, 8.0);
        let petal = art::falling_petal(x, -15.0 + (x + 84.0) * 0.3, between(4.0, 30.0), seconds, between(1.2, 2.0), between(0.8, 1.2));
        release(inner, &nature.front_moving, &petal, seconds, false);
    }
    for _ in 0..some(air.leaves) {
        let seconds = between(7.0, 11.0);
        let seconds = seconds * 1.4;
        let leaf = art::faller(&art::telling("leaf", 0.0, &art::leaf((js_sys::Math::random() * 15.0) as u32)), between(0.0, 200.0), between(-26.0, 26.0), seconds, between(1.4, 2.2), between(0.8, 1.1), 163.0, "");
        release(inner, &nature.front_moving, &leaf, seconds, false);
        if inner.calm() && inner.may_speak_up() && js_sys::Math::random() < 0.3 && inner.once("leaves") {
            inner.react("leaves", ReactOptions::default());
        }
    }
    let free = nature.aloft.get() < ALOFT;
    if free && chance(air.bees) {
        let queen = js_sys::Math::random() < air.queen;
        let flight = if queen { flight(56.0, 120.0, (12.0, 15.0), (3.0, 0.9), art::BEE * 1.25) } else { flight(44.0, 132.0, (6.0, 10.0), (3.0, 0.5), art::BEE) };
        release(inner, &nature.front_moving, &art::flier(&art::telling(if queen { "queenBee" } else { "bee" }, 5.0, &art::bee(queen)), &flight, ""), flight.seconds, true);
        if queen && inner.calm() && inner.may_speak_up() {
            inner.react("queenBee", ReactOptions { duration: Some(flight.seconds * 1000.0), ..ReactOptions::default() });
            watch(inner, "queenBee", flight);
        }
    }
    if free && !air.butterflies.is_empty() && chance(air.butterfly_rate) {
        let kind: Butterfly = air.butterflies[(js_sys::Math::random() * air.butterflies.len() as f64) as usize % air.butterflies.len()];
        let flight = flight(34.0, 124.0, (9.0, 15.0), (6.0, 1.3), art::BUTTERFLY);
        release(inner, &nature.front_moving, &art::flier(&art::telling(art::butterfly_thing(kind), 5.0, &art::butterfly(kind)), &flight, ""), flight.seconds, true);
        if inner.calm() && inner.may_speak_up() && js_sys::Math::random() < 0.3 && now() - nature.last_watch.get() > 3.0 * 60_000.0 {
            nature.last_watch.set(now());
            inner.react("butterfly", ReactOptions { duration: Some((flight.seconds * 1000.0).min(9000.0)), ..ReactOptions::default() });
            watch(inner, "butterfly", flight);
        }
    }
    if chance(air.swallows) {
        // (one, or two after each other; fast, high and low)
        for late in 0..=u32::from(js_sys::Math::random() < 0.4) {
            let flight = flight(-36.0, 96.0, (3.6, 5.6), (9.0, 1.1), 1.0);
            let markup = art::flier(&art::telling("swallow", 7.0, &art::swallow()), &flight, "").replacen("--dur:", &format!("animation-delay:{}ms;--dur:", late * 700), 1);
            release(inner, &nature.front_moving, &markup, flight.seconds + 0.7, false);
        }
        if inner.calm() && inner.may_speak_up() && js_sys::Math::random() < 0.3 && inner.once("swallows") {
            inner.react("swallows", ReactOptions::default());
        }
    }
    if chance(air.storks) {
        let flight = Flight { y2: -20.0, ..flight(-34.0, 12.0, (18.0, 24.0), (2.0, 2.6), 1.0) };
        release(inner, &nature.back_moving, &art::flier(&art::telling("stork", 6.0, &art::stork()), &flight, ""), flight.seconds, false);
        if inner.calm() && inner.may_speak_up() && inner.once("stork") {
            inner.react("stork", ReactOptions { duration: Some(8000.0), ..ReactOptions::default() });
            watch(inner, "stork", flight);
        }
    }
    if chance(air.cranes) {
        let flight = Flight { bob: 1.0, bob_seconds: 3.0, ..flight(-40.0, 10.0, (24.0, 30.0), (1.0, 3.0), 1.0) };
        let flight = Flight { from: flight.from * 3.0 - if flight.from < 0.0 { 0.0 } else { 400.0 }, y2: flight.y, ..flight };
        release(inner, &nature.back_moving, &art::flier(&art::telling("cranes", 10.0, &art::cranes()), &flight, ""), flight.seconds, false);
    }
    if chance(air.bats) {
        let flight = flight(-40.0, 80.0, (4.0, 7.0), (7.0, 0.7), 1.0);
        release(inner, &nature.back_moving, &art::flier(&art::telling("bat", 7.0, &art::bat()), &flight, ""), flight.seconds, false);
    }
    for _ in 0..some(air.seeds) {
        let flight = Flight { bob_seconds: 2.6, ..flight(10.0, 110.0, (14.0, 22.0), (8.0, 2.6), 1.0) };
        release(inner, &nature.front_moving, &art::flier(&art::telling("seed", 4.0, &art::seed()), &flight, ""), flight.seconds, false);
    }
    for (kind, a_minute) in &air.windfall {
        if chance(*a_minute) && !nature.squirrel_busy.get() {
            drop_windfall(inner, &nature, *kind);
        }
    }
    if chance(air.hedgehogs) && nature.hedgehog.borrow().is_none() {
        trot_hedgehog(inner, &nature);
    }
    // A shooting star: very rarely on any dark, dry night (one in three hours or so), and about one a minute in the
    // nights of the Perseids and the Geminids. It crosses the sky above him, and if he has the leisure he makes a wish.
    if nature.dark.get() && air.rain == 0.0 && chance(if air.shooting_stars { 1.0 } else { 1.0 / 200.0 }) {
        let (x, y) = (between(24.0, 176.0), between(-60.0, -12.0));
        let turn = if js_sys::Math::random() < 0.5 { between(16.0, 40.0) } else { between(140.0, 164.0) };
        release(inner, &nature.back_moving, &art::shooting_star(x, y, turn), 1.4, false);
        if inner.calm() && inner.may_speak_up() {
            let text = inner.line("reactions.wish", &[]);
            if !text.is_empty() {
                inner.react("stars", ReactOptions { text: Some(text), ..ReactOptions::default() });
                inner.look_at_svg(x, y, 2500.0);
            }
        }
    }
}

/// A click on his frame: an egg, if one lies there. (The eggs behind him and behind the rainbow lie under his own
/// drawing, which would take the click, so the place is worked out from where the click was.)
fn clicked(inner: &Rc<Inner>, event: &web_sys::Event) {
    let Some(nature) = with(inner) else { return };
    if !nature.occasions.borrow().iter().any(|occasion| occasion.eggs) || !inner.enabled.get() {
        return;
    }
    let Some(click) = event.dyn_ref::<MouseEvent>() else { return };
    let frame = inner.svg.get_bounding_client_rect();
    // (his drawing keeps its shape inside its box: as large as fits, in the middle)
    let scale = (frame.width() / 200.0).min(frame.height() / 170.0);
    if scale <= 0.0 {
        return;
    }
    let x = (f64::from(click.client_x()) - frame.left() - (frame.width() - 200.0 * scale) / 2.0) / scale;
    let y = (f64::from(click.client_y()) - frame.top() - (frame.height() - 170.0 * scale) / 2.0) / scale;
    let near = art::EGG_PLACES.iter().enumerate().find(|(index, (egg_x, egg_y, _, _))| !nature.found.borrow().contains(&(*index as u32)) && (x - egg_x).hypot(y - (egg_y - 5.5)) <= 7.5);
    let Some((index, _)) = near else { return };
    event.stop_propagation();
    nature.found.borrow_mut().push(index as u32);
    let day = today().0;
    let mut kept = vec![format!("{}-{}-{}", day.year, day.month, day.day)];
    kept.extend(nature.found.borrow().iter().map(u32::to_string));
    store("herbert-eggs", serde_json::to_string(&kept).ok().as_deref());
    let (_, hour, _, moment) = today();
    draw(inner, &nature, hour, moment);
    let count = nature.found.borrow().len();
    let reaction = if count >= art::EGG_PLACES.len() { "eggsAll" } else { "eggFound" };
    inner.react(reaction, ReactOptions { vars: vec![("n".to_string(), count.to_string())], ..ReactOptions::default() });
}

/// What a press on his card lies on.
pub(super) enum Under {
    /// A thing around him that he can tell about (its name in his lines: `tell.<thing>`).
    Thing(String),
    /// A part of him.
    Part(Element),
}

/// Things that drift over him or lie about his hooves: under one of them, a part of him takes the touch.
const LIGHT: [&str; 6] = ["snow", "leaf", "rain", "seed", "colours", "petal"];

/// What a press lies on, from the top down: the first thing he can tell about, or the first part of him. What only
/// drifts by (a snowflake) and a constellation's wide patch of sky give way to whatever else lies there: a part of
/// him under the flake, the moon in the constellation. `None`: nothing of either (or he has no surroundings), and
/// the press is what it always was.
pub(super) fn under(inner: &Rc<Inner>, event: &web_sys::Event) -> Option<Under> {
    let nature = with(inner)?;
    let (x, y) = (js_get(event, "clientX").as_f64()?, js_get(event, "clientY").as_f64()?);
    nature.pressed.set((x, y));
    let mut faint = None;
    // (what was pressed itself first: it may be a hair's breadth off the point the stack is asked for)
    let pressed = event.target().and_then(|target| target.dyn_into::<Element>().ok());
    let stack = document().elements_from_point(x as f32, y as f32);
    for element in pressed.into_iter().chain(stack.iter().filter_map(|one| one.dyn_into::<Element>().ok())) {
        if !inner.root.contains(Some(&element)) {
            break;
        }
        if inner.svg.contains(Some(&element)) {
            if let Ok(Some(part)) = element.closest(".part") {
                return Some(Under::Part(part));
            }
            continue;
        }
        let Some(thing) = element.closest("[data-tell]").ok().flatten().and_then(|thing| thing.get_attribute("data-tell")) else { continue };
        if LIGHT.contains(&thing.as_str()) || sky::CONSTELLATIONS.iter().any(|one| one.name == thing) {
            faint.get_or_insert(thing);
        } else {
            return Some(Under::Thing(thing));
        }
    }
    faint.map(Under::Thing)
}

/// He tells something about the thing that was clicked, and looks at it: one of his lines `tell.<thing>`, each once
/// before any comes again. Asked about the sun, he reads the time off it.
pub(super) fn tell(inner: &Rc<Inner>, thing: &str) {
    let Some(nature) = with(inner) else { return };
    // (a hedgehog on its way is caught, not told about; once caught, he tells about it like about anything)
    if thing == "hedgehog" && catch_hedgehog(inner, &nature) {
        return;
    }
    let vars = if thing == "sun" { vec![("n".to_string(), clock())] } else { Vec::new() };
    let text = inner.line(&format!("tell.{thing}"), &vars);
    if text.is_empty() {
        return inner.react("poke", ReactOptions::default());
    }
    inner.react("tell", ReactOptions { text: Some(text), ..ReactOptions::default() });
    let (x, y) = nature.pressed.get();
    inner.look_at(x, y, 4000.0);
}

/// The time he lives by (now, or the hour of a day somebody set to try), as the window's language writes it.
fn clock() -> String {
    let options = js_sys::Object::new();
    for part in ["hour", "minute"] {
        let _ = js_sys::Reflect::set(&options, &part.into(), &"2-digit".into());
    }
    String::from(js_sys::Date::new(&today().3.into()).to_locale_time_string_with_options(&crate::i18n::locale(), &options))
}

/// Puts something into the front layer and gives it back, to take it away later.
/// The hedgehog on his card: its drawing, and its way (from where to where, since when, in how many seconds), by
/// which it is known where it is when somebody catches it.
struct Hog {
    piece: Element,
    way: (f64, f64),
    since: f64,
    seconds: f64,
    caught: bool,
}

/// How fast the hedgehog trots, in his frame's units a second; and the two ends of its way: off his card at the
/// left, however wide the side panel is, and its hole at the foot of the walnut tree at the right.
const HEDGEHOG_PACE: f64 = 20.0;
const OFF_THE_CARD: (f64, f64) = (-104.0, art::HEDGEHOG_HOLE);

/// A hedgehog trots across his card, out of its hole and away or from its round back home, and is gone, unless
/// somebody catches it.
fn trot_hedgehog(inner: &Rc<Inner>, nature: &Rc<Nature>) {
    let way = if js_sys::Math::random() < 0.5 { OFF_THE_CARD } else { (OFF_THE_CARD.1, OFF_THE_CARD.0) };
    let seconds = (way.1 - way.0).abs() / HEDGEHOG_PACE;
    let Some(piece) = put(nature, &art::runner(&art::telling("hedgehog", 7.0, &art::hedgehog(Hedgehog::Trotting)), way.0, way.1, seconds)) else { return };
    let since = now();
    *nature.hedgehog.borrow_mut() = Some(Hog { piece, way, since, seconds, caught: false });
    inner.later(seconds * 1000.0 + 300.0, move |herbert| {
        let Some(nature) = with(herbert) else { return };
        // (still the same one, and nobody caught it: it has left)
        let left = nature.hedgehog.borrow().as_ref().is_some_and(|hog| hog.since == since && !hog.caught);
        if left && let Some(hog) = nature.hedgehog.borrow_mut().take() {
            hog.piece.remove();
        }
    });
}

/// Somebody caught the hedgehog (a click on it while it trots): it rolls up where it is. He offers it a nut, which
/// he puts down at his side; it uncurls, fetches the nut, stands a moment with it, and runs home with it, to its hole
/// at the foot of the walnut tree. Says whether there was one to catch.
fn catch_hedgehog(inner: &Rc<Inner>, nature: &Rc<Nature>) -> bool {
    let caught = {
        let mut hedgehog = nature.hedgehog.borrow_mut();
        let Some(hog) = hedgehog.as_mut().filter(|hog| !hog.caught) else { return false };
        hog.caught = true;
        // Where it is: read off the page (its drawing against the layer it runs in, whose 241.5 units are the
        // card's height), since a window that was hidden for a while has not moved it on as the clock says. Only
        // where that cannot be read, by the clock.
        let by_the_clock = hog.way.0 + (hog.way.1 - hog.way.0) * ((now() - hog.since) / (hog.seconds * 1000.0)).clamp(0.0, 1.0);
        let on_the_page = nature.front_moving.closest("svg").ok().flatten().and_then(|layer| {
            let (its, all) = (hog.piece.get_bounding_client_rect(), layer.get_bounding_client_rect());
            let unit = all.height() / (170.0 - art::SKY_TOP);
            (unit > 0.0 && its.width() > 0.0).then(|| 100.0 + (its.x() + its.width() / 2.0 - all.x() - all.width() / 2.0) / unit)
        });
        hog.piece.remove();
        on_the_page.unwrap_or(by_the_clock)
    };
    let ground = art::GROUND + 1.0;
    let drawn = |how: Hedgehog| art::telling("hedgehog", 7.0, &art::hedgehog(how));
    let rolled = put(nature, &art::placed(caught, ground, &drawn(Hedgehog::Rolled)));
    inner.react("hedgehog", ReactOptions::default());
    inner.look_at_svg(caught.clamp(4.0, 196.0), 156.0, 5000.0);
    // (the nut lies at the side of him the hedgehog is on; it stops just before it, its nose at the nut)
    let nut_at = if caught < 100.0 { 58.0 } else { 150.0 };
    let stop = if caught < nut_at { nut_at - 15.0 } else { nut_at + 15.0 };
    let to_the_nut = ((stop - caught).abs() / 30.0).max(0.4);
    inner.later(1500.0, move |herbert| {
        let Some(nature) = with(herbert) else { return };
        let nut = put(&nature, &art::placed(nut_at, art::GROUND + 2.0, &art::windfall(Windfall::Walnut)));
        herbert.later(1300.0, move |herbert| {
            let Some(nature) = with(herbert) else { return };
            if let Some(rolled) = &rolled {
                rolled.remove();
            }
            let coming = put(&nature, &art::runner(&drawn(Hedgehog::Trotting), caught, stop, to_the_nut));
            herbert.look_at_svg(nut_at, 158.0, 3000.0);
            herbert.later(to_the_nut * 1000.0 + 150.0, move |herbert| {
                let Some(nature) = with(herbert) else { return };
                for gone in [&coming, &nut].into_iter().flatten() {
                    gone.remove();
                }
                // (it has the nut, and turns to the right, where the walnut tree is)
                let happy = put(&nature, &art::placed(stop, ground, &format!(r#"<g class="hn-hop"><g transform="scale(-1 1)">{}</g></g>"#, drawn(Hedgehog::WithNut))));
                herbert.later(1100.0, move |herbert| {
                    let Some(nature) = with(herbert) else { return };
                    if let Some(happy) = &happy {
                        happy.remove();
                    }
                    let home = (OFF_THE_CARD.1 - stop) / (HEDGEHOG_PACE * 1.7);
                    release(herbert, &nature.front_moving, &art::runner(&drawn(Hedgehog::WithNut), stop, OFF_THE_CARD.1, home), home, false);
                    herbert.look_at_svg(196.0, 156.0, 2500.0);
                    herbert.later(home * 1000.0, |herbert| {
                        if let Some(nature) = with(herbert) {
                            nature.hedgehog.borrow_mut().take();
                        }
                    });
                });
            });
        });
    });
    true
}

fn put(nature: &Nature, markup: &str) -> Option<Element> {
    let _ = nature.front_moving.insert_adjacent_html("beforeend", markup);
    nature.front_moving.last_element_child()
}

/// Something falls from the trees and lies there, and then it goes, one way or the other. An apple or a plum he eats
/// himself, when he has the leisure. Everything else (and fruit he had no time for) the squirrel fetches: it comes down
/// the walnut tree's trunk from its hole, runs over, takes it, runs back to its seat under the tree and sits there with
/// it for a few minutes; then it carries it up the trunk into its hole. Only a side panel pulled wide shows that part.
fn drop_windfall(inner: &Rc<Inner>, nature: &Rc<Nature>, kind: Windfall) {
    nature.squirrel_busy.set(true);
    // (an apple under the branch it hung on; a plum or a nut wherever there is ground to see)
    let x = if kind == Windfall::Apple { between(-24.0, 2.0) } else if js_sys::Math::random() < 0.5 { between(24.0, 54.0) } else { between(172.0, 194.0) };
    let ground = art::GROUND + 2.0;
    let falling = if kind == Windfall::Apple { 1.5 } else { 2.4 };
    let dropped = art::faller(&art::telling(art::windfall_thing(kind), 4.0, &art::windfall(kind)), x, 0.0, falling, 1.2, 1.0, ground, if kind == Windfall::Apple { "hn-from-branch" } else { "" });
    release(inner, &nature.front_moving, &dropped, falling, false);
    if inner.calm() && inner.may_speak_up() && js_sys::Math::random() < 0.5 && inner.once("windfall") {
        inner.react("windfall", ReactOptions::default());
        inner.look_at_svg(x, 150.0, 3000.0);
    }
    inner.later(falling * 1000.0, move |herbert| {
        let Some(nature) = with(herbert) else { return };
        let lying = put(&nature, &art::placed(x, ground, &art::telling(art::windfall_thing(kind), 4.0, &art::windfall(kind))));
        // (it lies there for a while first)
        herbert.later(between(15_000.0, 45_000.0), move |herbert| {
            let Some(nature) = with(herbert) else { return };
            if matches!(kind, Windfall::Apple | Windfall::Plum) && herbert.calm() && herbert.may_speak_up() {
                // his snack (the reaction of 1.0.x, with the apple he holds)
                if let Some(lying) = &lying {
                    lying.remove();
                }
                nature.squirrel_busy.set(false);
                return herbert.react("snack", ReactOptions::default());
            }
            // (down the trunk first, a second's climb; then it runs)
            let (pace, seat, far, ground) = (48.0, art::SQUIRREL_SEAT, art::TRUNK_SIDE, art::GROUND + 1.0);
            let (there, back) = ((far - x - 9.0) / pace, (seat - x - 9.0) / pace);
            let climbing = put(&nature, &art::climber(&art::telling("squirrel", 0.0, &art::squirrel(false, None)), art::SQUIRREL_HOLE.1, ground, 1.0));
            herbert.later(1000.0, move |herbert| {
                let Some(nature) = with(herbert) else { return };
                if let Some(climbing) = &climbing {
                    climbing.remove();
                }
                let coming = put(&nature, &art::runner(&art::telling("squirrel", 0.0, &art::squirrel(false, None)), far, x + 9.0, there));
                if herbert.calm() && herbert.may_speak_up() {
                    herbert.react("squirrel", ReactOptions { duration: Some(((there + back) * 1000.0).max(4000.0)), ..ReactOptions::default() });
                    for step in 1..((there + back) / 0.4) as u32 {
                        let after = f64::from(step) * 0.4;
                        let at = if after < there { far - (far - x - 9.0) * after / there } else { x + 9.0 + (seat - x - 9.0) * (after - there) / back };
                        herbert.later(after * 1000.0, move |herbert| {
                            if herbert.reaction.get().is_some_and(|playing| playing.name == "squirrel") {
                                herbert.look_at_svg(at.clamp(4.0, 196.0), 156.0, 700.0);
                            }
                        });
                    }
                }
                herbert.later(there * 1000.0 + 500.0, move |herbert| {
                    let Some(nature) = with(herbert) else { return };
                    for gone in [&lying, &coming].into_iter().flatten() {
                        gone.remove();
                    }
                    let going = put(&nature, &art::runner(&art::telling("squirrel", 0.0, &art::squirrel(false, Some(kind))), x + 9.0, seat, back));
                    herbert.later(back * 1000.0, move |herbert| {
                        let Some(nature) = with(herbert) else { return };
                        if let Some(going) = &going {
                            going.remove();
                        }
                        let sitting = put(&nature, &art::placed(seat, art::GROUND + 1.0, &art::telling("squirrel", 0.0, &art::squirrel(true, Some(kind)))));
                        herbert.later(between(150_000.0, 260_000.0), move |herbert| {
                            let Some(nature) = with(herbert) else { return };
                            if let Some(sitting) = &sitting {
                                sitting.remove();
                            }
                            // (to the trunk with it, and up into its hole)
                            let (to_the_trunk, up) = ((far - seat) / pace, 1.1);
                            let running = put(&nature, &art::runner(&art::telling("squirrel", 0.0, &art::squirrel(false, Some(kind))), seat, far, to_the_trunk));
                            herbert.later(to_the_trunk * 1000.0, move |herbert| {
                                let Some(nature) = with(herbert) else { return };
                                if let Some(running) = &running {
                                    running.remove();
                                }
                                release(herbert, &nature.front_moving, &art::climber(&art::telling("squirrel", 0.0, &art::squirrel(false, Some(kind))), ground, art::SQUIRREL_HOLE.1, up), up, false);
                                nature.squirrel_busy.set(false);
                            });
                        });
                    });
                });
            });
        });
    });
}
