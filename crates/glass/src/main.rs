//! Neutron Calendar Bridge's window, drawn by rust-glass on the graphics card ("Liquid Glass" in Settings → General →
//! Interface). A program of its own, which the app starts and talks with over standard input and output
//! (crates/app/src/glass.rs has the words): rust-glass has its own event loop, and a program can have only one.
//!
//!   neutron-glass [--size 1060x720] [--keep <file>] the window, linked to the app that started it (the file: where it
//!                                                   keeps how wide its side panel was dragged)
//!                                                   (NEUTRON_GLASS_FRAMES=1: it says on standard error how many
//!                                                   frames it draws in each second)
//!   neutron-glass --picture <state.json> <out.png> [--page overview|settings] [--dark|--light] [--texts <catalog.json>] [--size 1060x720] [--side 235] [--seamless] [--pointer 900,700] [--aurora 4] [--day 2] [--visitors 40]
//!                                                   a picture of the window showing that state, without a window
#![cfg_attr(windows, windows_subsystem = "windows")]

mod aurora;
mod drops;
mod herbert;
mod link;
mod mind;
mod shapes;
mod styles;
mod texts;
mod window;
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
    // (each of the night skies alone, as pictures in a folder: `--auroras <folder>`)
    if words.first().map(String::as_str) == Some("--auroras") {
        let folder = words.get(1).cloned().unwrap_or_else(|| ".".into());
        for (number, design) in aurora::DESIGNS.iter().enumerate() {
            let file = std::fs::File::create(format!("{folder}/aurora-{:02}.png", number + 1)).expect("a file for the picture");
            let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), aurora::SIZE.0 as u32, aurora::SIZE.1 as u32);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header().and_then(|mut writer| writer.write_image_data(&aurora::picture(design))).expect("the picture written");
            println!("{}: {}", number + 1, design.name);
        }
        for (number, day) in aurora::DAYS.iter().enumerate() {
            let file = std::fs::File::create(format!("{folder}/day-{:02}.png", number + 1)).expect("a file for the picture");
            let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), aurora::SIZE.0 as u32, aurora::SIZE.1 as u32);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header().and_then(|mut writer| writer.write_image_data(&aurora::day_picture(day))).expect("the picture written");
            println!("day {}: {}", number + 1, day.name);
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
    // (the app says where the window may keep what is its own, the side panel's width: `--keep <file>`)
    let keep = words.iter().position(|word| word == "--keep").and_then(|at| words.get(at + 1)).map(std::path::PathBuf::from);
    let app = window::Window::new(link::Link::start()).keeping(keep);
    // (the app says how large its window is for the accounts it has: `--size 1060x820`)
    let size = words.iter().position(|word| word == "--size").and_then(|at| words.get(at + 1)).and_then(|size| size.split_once('x')).and_then(|(w, h)| Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))).unwrap_or((1060.0, 720.0));
    // On Linux and Windows a computer without a graphics card of its own still has a "graphics adapter": the
    // processor drawing in its place (llvmpipe and lavapipe on Linux, Microsoft's Basic Render Driver on Windows;
    // a virtual machine often has nothing else). The glass would be drawn, but slowly, a few pictures a second.
    // There the app opens its simple window instead. (NEUTRON_GLASS_SOFTWARE=1 lets it be drawn all the same,
    // for the checks and for whoever wants to see it.)
    if !cfg!(target_os = "macos")
        && std::env::var_os("NEUTRON_GLASS_SOFTWARE").is_none()
        && let Some(adapter) = Headless::new(16, 16, 1.0).ok().map(|probe| probe.describe()).filter(|adapter| software(adapter))
    {
        link::say(&json!({ "failed": format!("only the processor draws here, no graphics card ({adapter})") }));
        std::process::exit(3);
    }
    let options = Options { title: "Neutron Calendar Bridge".into(), size, min_size: (900.0, 560.0), icon: icon(), ..Options::default() };
    if let Err(error) = run(options, app) {
        // No Metal, Vulkan or DirectX 12 here, or no window to draw to: the app opens its simple window instead.
        link::say(&json!({ "failed": error }));
        std::process::exit(3);
    }
}

/// Whether a graphics adapter, by the name it gives, is the processor drawing in a graphics card's place.
fn software(adapter: &str) -> bool {
    let name = adapter.to_lowercase();
    ["llvmpipe", "lavapipe", "swiftshader", "softpipe", "basic render driver", "software rasterizer", "(cpu)"].iter().any(|known| name.contains(known))
}

/// The window's icon on Linux and Windows (the Mac has the app's icon in the Dock: window.rs, `in_the_dock`).
fn icon() -> Option<rust_glass::WindowIcon> {
    if cfg!(target_os = "macos") {
        return None;
    }
    let mut reader = png::Decoder::new(std::io::Cursor::new(&include_bytes!("../../../resources/icons/linux/128x128.png")[..])).read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).ok()?;
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => pixels[..info.buffer_size()].to_vec(),
        png::ColorType::Rgb => pixels[..info.buffer_size()].as_chunks::<3>().0.iter().flat_map(|pixel| [pixel[0], pixel[1], pixel[2], 255]).collect(),
        _ => return None,
    };
    Some(rust_glass::WindowIcon { width: info.width, height: info.height, rgba })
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

/// A picture of the window, for looking at it and for its tests.
fn picture(words: &[String]) -> Result<(), String> {
    let (state, out) = (words.first().ok_or("which state?")?, words.get(1).ok_or("where to?")?);
    let after = |flag: &str| words.iter().position(|word| word == flag).and_then(|at| words.get(at + 1));
    let read = |path: &String| std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}")).and_then(|text| serde_json::from_str::<Json>(&text).map_err(|error| format!("{path}: {error}")));
    let mut app = window::Window::new(link::Link::alone());
    app.state = read(state)?;
    // (his lines and the window's texts in another language: `--texts locales/de.json`; English without it)
    app.texts = texts::Texts::from(&json!({ "language": "en", "catalog": match after("--texts") {
        Some(catalog) => read(catalog)?,
        None => json!({}),
    } }));
    app.mind.feed(&app.state);
    // (one of his reactions: `--react delivered`; without it he greets, as when the window opens)
    if let Some(name) = after("--react") {
        app.mind.play(name);
    }
    // (another of the night skies: `--aurora 4`, counted from 1)
    if let Some(number) = after("--aurora").and_then(|number| number.parse::<usize>().ok()) {
        app.aurora = number.saturating_sub(1);
    }
    // (the light window on another of the day skies: `--day 2`, counted from 1)
    if let Some(number) = after("--day").and_then(|number| number.parse::<usize>().ok()) {
        app.day = number.saturating_sub(1);
    }
    // (as on the Mac, where the window has no title bar of its own: `--seamless`)
    app.seamless = words.iter().any(|word| word == "--seamless");
    // (the side panel as wide as this: `--side 235`)
    if let Some(side) = after("--side").and_then(|side| side.parse::<f32>().ok()) {
        app.side = side;
    }
    if let Some(page) = after("--page").and_then(|page| window::Page::named(page)) {
        app.page = page;
    }
    // (the account that is shown, where a page shows one: `--account b`)
    if let Some(account) = after("--account") {
        app.selected = Some(account.clone());
    }
    // (his card as it stands on a day, at an hour: `--herbert 2027-08-08 11`; without it, as it stands now)
    if let Some(at) = words.iter().position(|word| word == "--herbert") {
        let numbers: Vec<u32> = words.get(at + 1).map(String::as_str).unwrap_or("").split('-').filter_map(|part| part.parse().ok()).collect();
        let ([year, month, on], Some(hour)) = (numbers[..].try_into().unwrap_or([2027, 8, 8]), words.get(at + 2).and_then(|hour| hour.parse::<u32>().ok())) else { return Err("--herbert <year-month-day> <hour>".into()) };
        app.herbert.pinned = Some(((year as i32, month, on), hour));
        // (and at a minute of that hour: `--minute 25`)
        app.herbert.pinned_minute = after("--minute").and_then(|minute| minute.parse().ok()).unwrap_or(0);
        app.herbert.frozen = Some(after("--at").and_then(|time| time.parse().ok()).unwrap_or(0.0));
    }
    app.forced_dark = if words.iter().any(|word| word == "--dark") { Some(true) } else if words.iter().any(|word| word == "--light") { Some(false) } else { None };
    let (width, height) = after("--size").and_then(|size| size.split_once('x')).and_then(|(w, h)| Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))).unwrap_or((1060.0, 720.0));
    let mut host = Headless::new((width * 2.0) as u32, (height * 2.0) as u32, 2.0)?;
    app.setup(&mut host.ctx);
    host.settle(&mut app, 1.5);
    // (what comes by itself, let in for so many seconds before the picture: `--visitors 40`)
    if let Some(seconds) = after("--visitors").and_then(|seconds| seconds.parse::<f64>().ok()) {
        let frozen = app.herbert.frozen.take();
        for _ in 0..(seconds * 4.0) as usize {
            host.step(&mut app, 0.25, &[]);
        }
        app.herbert.frozen = frozen;
        host.step(&mut app, 0.05, &[]);
        println!("{} things have come and are on his card", app.world.visitors.len());
    }
    // (one of the two errands, so many seconds in: `--rehearse squirrel 0.6`, `--rehearse hedgehog 2`)
    if let Some(at) = words.iter().position(|word| word == "--rehearse") {
        let (what, seconds) = (words.get(at + 1).map_or("", String::as_str), words.get(at + 2).and_then(|seconds| seconds.parse::<f64>().ok()).unwrap_or(1.0));
        let frozen = app.herbert.frozen.take();
        host.step(&mut app, 0.05, &[]);
        app.world.rehearse(what, host.ctx.time);
        for _ in 0..(seconds * 20.0) as usize {
            host.step(&mut app, 0.05, &[]);
        }
        app.herbert.frozen = frozen;
        host.step(&mut app, 0.01, &[]);
    }
    // (the pointer at a place in the window, for his eyes to follow: `--pointer 900,700`)
    if let Some((x, y)) = after("--pointer").and_then(|at| at.split_once(',')).and_then(|(x, y)| Some((x.parse::<f32>().ok()?, y.parse::<f32>().ok()?))) {
        host.step(&mut app, 0.02, &[rust_glass::input::Event::PointerMoved(vec2(x, y))]);
        host.settle(&mut app, 0.3);
    }
    // (a click at a place in the window, and so many seconds after it: `--click 640,1000 1.5`)
    if let Some(at) = words.iter().position(|word| word == "--click") {
        let place = words.get(at + 1).and_then(|place| place.split_once(',')).and_then(|(x, y)| Some((x.parse::<f32>().ok()?, y.parse::<f32>().ok()?)));
        let seconds = words.get(at + 2).and_then(|seconds| seconds.parse::<f64>().ok()).unwrap_or(1.0);
        if let Some((x, y)) = place {
            use rust_glass::input::Event;
            let frozen = app.herbert.frozen.take();
            host.step(&mut app, 0.05, &[Event::PointerMoved(vec2(x, y))]);
            host.step(&mut app, 0.05, &[Event::PointerDown]);
            host.step(&mut app, 0.05, &[Event::PointerUp]);
            for _ in 0..(seconds * 20.0) as usize {
                host.step(&mut app, 0.05, &[]);
            }
            app.herbert.frozen = frozen;
            host.step(&mut app, 0.01, &[]);
        }
    }
    // (how long the whole window takes when all of it is drawn anew, as when it is resized)
    if words.iter().any(|word| word == "--time") {
        host.set_full_redraw(true);
        let started = std::time::Instant::now();
        for _ in 0..60 {
            host.step(&mut app, 1.0 / 60.0, &[]);
            let _ = host.pixels();
        }
        println!("the whole window drawn anew: {:.1} ms a frame, {} passes", started.elapsed().as_secs_f64() * 1000.0 / 60.0, host.info.gpu.passes);
        host.set_full_redraw(false);
        // (and how long a frame takes in which only his card has moved)
        let frozen = app.herbert.frozen.take();
        host.settle(&mut app, 0.3);
        let started = std::time::Instant::now();
        for _ in 0..60 {
            host.step(&mut app, 1.0 / 40.0, &[]);
            let _ = host.pixels();
        }
        println!("a frame in which his card moves: {:.1} ms, {} passes, {} glasses", started.elapsed().as_secs_f64() * 1000.0 / 60.0, host.info.gpu.passes, host.info.gpu.glasses);
        app.herbert.frozen = frozen;
        host.settle(&mut app, 0.5);
    }
    let file = std::fs::File::create(out).map_err(|error| format!("{out}: {error}"))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), (width * 2.0) as u32, (height * 2.0) as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().and_then(|mut writer| writer.write_image_data(&host.pixels())).map_err(|error| error.to_string())?;
    println!("{out}: {} on {}", app.page_name(), host.describe());
    Ok(())
}
