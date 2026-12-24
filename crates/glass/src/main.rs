//! Herbert's card drawn by rust-glass on the graphics card, for the simple window's side panel ("Liquid Glass" in
//! Settings → Pro Version → Herbert's Card). A program of its own, without a window: the app starts it when its
//! window shows his card, says where the card stands and what happens in the window, and gets the pictures back
//! (crates/app/src/glass.rs has the words, card.rs the drawing). Up to 2026-12-24 this program was the app's whole
//! window in glass; of that only his card is left.
//!
//!   neutron-glass [--keep <file>]                   linked to the app that started it (the file: where he keeps
//!                                                   what he has done today)
//!   neutron-glass --picture <state.json> <out.png> [--light] [--texts <catalog.json>] [--side 338] [--high 250] [--pixels 2] [--herbert 2027-08-08 11] [--react synced] [--rehearse squirrel] [--seconds 1.5] [--pointer 300,40]
//!                                                   a picture of the strip of the side panel with his card, as
//!                                                   the page gets it (clear where there is only the panel)
//!   neutron-glass --card <year-month-day> <hour> <out.png>   his card alone, large
#![cfg_attr(windows, windows_subsystem = "windows")]

mod card;
mod drops;
mod herbert;
mod link;
mod mind;
mod shapes;
mod styles;
mod texts;
mod world;

use rust_glass::headless::Headless;
use rust_glass::prelude::*;
use serde_json::{Value as Json, json};

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    if words.first().map(String::as_str) == Some("--card") {
        if let Err(error) = card(&words[1..]) {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    if words.first().map(String::as_str) == Some("--picture") {
        if let Err(error) = picture(&words[1..]) {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    // (for the app's check of what happens where the glass cannot be drawn: checks/app.mjs)
    if std::env::var_os("NEUTRON_GLASS_CANNOT").is_some() {
        link::say(&json!({ "failed": "asked to fail (NEUTRON_GLASS_CANNOT)" }));
        std::process::exit(3);
    }
    // On Linux and Windows a computer without a graphics card of its own still has a "graphics adapter": the
    // processor drawing in its place (llvmpipe and lavapipe on Linux, Microsoft's Basic Render Driver on Windows;
    // a virtual machine often has nothing else). The glass would be drawn, but slowly. There the window shows his
    // simple card instead. (NEUTRON_GLASS_SOFTWARE=1 lets it be drawn all the same, for the checks and for
    // whoever wants to see it.)
    match Headless::new(16, 16, 1.0).map(|probe| probe.describe()) {
        // No Metal, Vulkan or DirectX 12 here.
        Err(error) => {
            link::say(&json!({ "failed": error }));
            std::process::exit(3);
        }
        Ok(adapter) if !cfg!(target_os = "macos") && std::env::var_os("NEUTRON_GLASS_SOFTWARE").is_none() && software(&adapter) => {
            link::say(&json!({ "failed": format!("only the processor draws here, no graphics card ({adapter})") }));
            std::process::exit(3);
        }
        Ok(_) => {}
    }
    // (the app says where he may keep what he has done today: `--keep <file>`)
    let keep = words.iter().position(|word| word == "--keep").and_then(|at| words.get(at + 1)).map(std::path::PathBuf::from);
    if let Err(error) = card::run(keep) {
        link::say(&json!({ "failed": error }));
        std::process::exit(3);
    }
}

/// Whether a graphics adapter, by the name it gives, is the processor drawing in a graphics card's place.
fn software(adapter: &str) -> bool {
    let name = adapter.to_lowercase();
    ["llvmpipe", "lavapipe", "swiftshader", "softpipe", "basic render driver", "software rasterizer", "(cpu)"].iter().any(|known| name.contains(known))
}

/// Herbert's card alone: `--card <year-month-day> <hour> <out.png> [points per unit] [width in his units] [--at <seconds>]`
/// (the last: the moment of its movements).
fn card(words: &[String]) -> Result<(), String> {
    let (day, hour, out) = (words.first().ok_or("which day?")?, words.get(1).and_then(|hour| hour.parse::<u32>().ok()).ok_or("which hour?")?, words.get(2).ok_or("where to?")?);
    let numbers: Vec<u32> = day.split('-').filter_map(|part| part.parse().ok()).collect();
    let [year, month, on] = numbers[..] else { return Err("the day as year-month-day".into()) };
    let scale = words.get(3).and_then(|scale| scale.parse::<f32>().ok()).unwrap_or(2.6);
    let width = words.get(4).and_then(|width| width.parse::<f32>().ok()).unwrap_or(374.8);
    let moment = herbert::Moment { date: (year as i32, month, on), hour, minute: 0, place: (50.9, 10.0), ahead: 1.0, width: width.round() as u32, glass_from: 3.2 / scale }; // (a large picture: glass from 3.2 points)
    // (the moment of its movements: `--at 1.5`, seconds)
    let time = words.iter().position(|word| word == "--at").and_then(|at| words.get(at + 1)).and_then(|time| time.parse::<f32>().ok()).unwrap_or(0.0);
    let started = std::time::Instant::now();
    // (the words of his mood or of a reaction: `--mood "is-reacting react-poke face-shy"`)
    let mood = words.iter().position(|word| word == "--mood").and_then(|at| words.get(at + 1)).cloned().unwrap_or_default();
    let built = herbert::build(&moment, &mood)?;
    let took = started.elapsed();
    let (bodies, pieces) = built.parts.iter().map(|part| drops::count(&part.things)).fold((0, 0), |sum, one| (sum.0 + one.0, sum.1 + one.1));
    let (things, motions) = (built.parts.iter().map(|part| part.things.len()).sum::<usize>(), built.parts.iter().map(|part| part.motions.len()).sum::<usize>());
    let (w, h) = ((width * scale * 2.0) as u32, (241.5 * scale * 2.0) as u32);
    // (his eyes and head turned so far, -1 to 1 each way: `--turned -1,0.5`)
    let turned = words.iter().position(|word| word == "--turned").and_then(|at| words.get(at + 1)).and_then(|turned| turned.split_once(',')).and_then(|(x, y)| Some((x.parse::<f32>().ok()?, y.parse::<f32>().ok()?))).unwrap_or((0.0, 0.0));
    let mut app = herbert::Alone { card: built, time, turned };
    let mut host = Headless::new(w, h, 2.0)?;
    app.setup(&mut host.ctx);
    host.settle(&mut app, 2.0);
    let file = std::fs::File::create(out).map_err(|error| format!("{out}: {error}"))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().and_then(|mut writer| writer.write_image_data(&host.pixels())).map_err(|error| error.to_string())?;
    println!("{out}: {things} things, {bodies} bodies of glass, {pieces} drops, {motions} things that move, built in {:.0} ms", took.as_secs_f64() * 1000.0);
    Ok(())
}

/// A picture of the strip of the side panel with his card, as the page gets it.
fn picture(words: &[String]) -> Result<(), String> {
    let (state, out) = (words.first().ok_or("which state?")?, words.get(1).ok_or("where to?")?);
    let after = |flag: &str| words.iter().position(|word| word == flag).and_then(|at| words.get(at + 1));
    let number = |flag: &str, or: f32| after(flag).and_then(|number| number.parse::<f32>().ok()).unwrap_or(or);
    let read = |path: &String| std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}")).and_then(|text| serde_json::from_str::<Json>(&text).map_err(|error| format!("{path}: {error}")));
    // (his lines in another language: `--texts locales/de.json`; English without it)
    let texts = texts::Texts::from(&json!({ "language": "en", "catalog": match after("--texts") {
        Some(catalog) => read(catalog)?,
        None => json!({}),
    } }));
    // (the side panel as wide as this, his card as high as this, so many pixels to the point: `--side 235 --high 120 --pixels 2`)
    let (side, high, pixels) = (number("--side", 338.0), number("--high", herbert::CARD_HEIGHT), number("--pixels", 2.0));
    let place = card::Place::from(&json!({ "number": 1, "width": side, "tile": [16, card::HEAD, side - 32.0, high], "panel": [720.0 - 150.0 - high - card::HEAD, 720], "pixels": pixels, "dark": !words.iter().any(|word| word == "--light") })).ok_or("no place for his card")?;
    // (his card as it stands on a day, at an hour: `--herbert 2027-08-08 11`; without it, as it stands now)
    let pinned = match words.iter().position(|word| word == "--herbert") {
        Some(at) => {
            let numbers: Vec<u32> = words.get(at + 1).map(String::as_str).unwrap_or("").split('-').filter_map(|part| part.parse().ok()).collect();
            let ([year, month, on], Some(hour)) = (numbers[..].try_into().unwrap_or([2027, 8, 8]), words.get(at + 2).and_then(|hour| hour.parse::<u32>().ok())) else { return Err("--herbert <year-month-day> <hour>".into()) };
            Some(((year as i32, month, on), hour))
        }
        None => None,
    };
    // (the pointer at a place of the strip, or beside it, for his eyes to follow: `--pointer 300,40`)
    let pointer = after("--pointer").and_then(|at| at.split_once(',')).and_then(|(x, y)| Some(vec2(x.parse::<f32>().ok()?, y.parse::<f32>().ok()?)));
    // (one of his reactions: `--react delivered`; one of the two errands: `--rehearse squirrel`; and how long he has
    // been there: `--seconds 1.5`)
    let (pixels, (wide, high), adapter) = card::still(read(state)?, texts, place, pinned, after("--react").map(String::as_str), after("--rehearse").map(String::as_str), f64::from(number("--seconds", 1.5)), pointer)?;
    let file = std::fs::File::create(out).map_err(|error| format!("{out}: {error}"))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), wide, high);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().and_then(|mut writer| writer.write_image_data(&pixels)).map_err(|error| error.to_string())?;
    println!("{out}: {wide} by {high} pixels on {adapter}");
    Ok(())
}
