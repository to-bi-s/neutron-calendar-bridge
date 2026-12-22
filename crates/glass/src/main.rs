//! Neutron Calendar Bridge's window, drawn by rust-glass on the graphics card ("Liquid Glass" in Settings → General →
//! Interface). A program of its own, which the app starts and talks with over standard input and output
//! (crates/app/src/glass.rs has the words): rust-glass has its own event loop, and a program can have only one.
//!
//!   neutron-glass                                   the window, linked to the app that started it
//!   neutron-glass --picture <state.json> <out.png> [--page overview|settings] [--dark|--light] [--texts <catalog.json>] [--size 1060x720]
//!                                                   a picture of the window showing that state, without a window
#![cfg_attr(windows, windows_subsystem = "windows")]

mod herbert;
mod link;
mod texts;
mod window;

use rust_glass::headless::Headless;
use rust_glass::prelude::*;
use serde_json::{Value as Json, json};

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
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
    let app = window::Window::new(link::Link::start());
    let options = Options { title: "Neutron Calendar Bridge".into(), size: (1060.0, 720.0), min_size: (900.0, 560.0), ..Options::default() };
    if let Err(error) = run(options, app) {
        // No Metal, Vulkan or DirectX 12 here, or no window to draw to: the app opens its simple window instead.
        link::say(&json!({ "failed": error }));
        std::process::exit(3);
    }
}

/// A picture of the window, for looking at it and for its tests.
fn picture(words: &[String]) -> Result<(), String> {
    let (state, out) = (words.first().ok_or("which state?")?, words.get(1).ok_or("where to?")?);
    let after = |flag: &str| words.iter().position(|word| word == flag).and_then(|at| words.get(at + 1));
    let read = |path: &String| std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}")).and_then(|text| serde_json::from_str::<Json>(&text).map_err(|error| format!("{path}: {error}")));
    let mut app = window::Window::new(link::Link::alone());
    app.state = read(state)?;
    if let Some(catalog) = after("--texts") {
        app.texts = texts::Texts::from(&json!({ "language": "xx", "catalog": read(catalog)? }));
    }
    if after("--page").map(String::as_str) == Some("settings") {
        app.page = window::Page::Settings;
    }
    app.forced_dark = if words.iter().any(|word| word == "--dark") { Some(true) } else if words.iter().any(|word| word == "--light") { Some(false) } else { None };
    let (width, height) = after("--size").and_then(|size| size.split_once('x')).and_then(|(w, h)| Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))).unwrap_or((1060.0, 720.0));
    let mut host = Headless::new((width * 2.0) as u32, (height * 2.0) as u32, 2.0)?;
    app.setup(&mut host.ctx);
    host.settle(&mut app, 1.5);
    let file = std::fs::File::create(out).map_err(|error| format!("{out}: {error}"))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), (width * 2.0) as u32, (height * 2.0) as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().and_then(|mut writer| writer.write_image_data(&host.pixels())).map_err(|error| error.to_string())?;
    println!("{out}: {} on {}", app.page_name(), host.describe());
    Ok(())
}
