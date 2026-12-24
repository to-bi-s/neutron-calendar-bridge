//! Herbert's card in glass (2.0.0): Settings → Pro Version → "Herbert in Liquid Glass".
//!
//! The card is drawn by rust-glass on the graphics card, in a program of its own, `neutron-glass` (crates/glass),
//! which lies beside this one and has no window: it draws a strip of the side panel with his card on it, and the
//! pictures are shown by the window's page in the card's place (crates/ui/src/glass_card.rs). Up to 2026-12-24 that
//! program was the app's whole window in glass, beside the simple one; Tobi rolled that back ("Roll back everything
//! to Simple view … Keep the glass Design of Herbert"), and of the glass only his card is left.
//!
//! The app starts the program when the page shows his card and glass is switched on, and the two talk over the
//! program's standard input and output, one JSON object per line:
//!
//!   app → glass   {"place": {"number": 3, "width": 338, "tile": [16, 96, 306, 250], "panel": [314, 720], "pixels": 2, "dark": true}}
//!                                                                     where his card stands in the strip, as the page
//!                                                                     says it (null: no card is shown)
//!                 {"pointer": [x, y]} {"down": [x, y]} {"up": true} {"left": true} {"typed": "h"}
//!                                                                     what happens in the window, in the strip's points
//!                 {"changed": true}                                 something the app's state says has changed
//!                 {"answer": 7, "ok": …} / {"answer": 7, "error": "…"}
//!                 {"quit": true}
//!   glass → app   {"ready": true}                                   the first picture is drawn
//!                 {"failed": "…"}                                   it cannot draw here (no Vulkan, Metal or DirectX 12)
//!                 {"call": 7, "name": "getBridgeState", "args": []} what the page asks through `calls::bridge`
//!                 {"frame": {"place": 3, "width": 676, "height": 740, "x": 0, "y": 0, "w": 676, "h": 740, "bytes": 2000960}}
//!                                                                     and then that many bytes: the part of the picture
//!                                                                     that is another than before, four bytes a pixel
//!                 {"over": {"place": 3, "bubble": [x, y, w, h], "points": true}}
//!                                                                     where his speech bubble stands, and whether the
//!                                                                     pointer is on something that answers a click
//!
//! Where the program is missing, cannot start or cannot draw, the page shows his simple card, for as long as the
//! app runs.

use std::{
    io::{BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
};

use neutron_bridge::config::Interface;
use serde_json::{Value as Json, json};
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::{calls, shell::Shell, window};

/// How long the program has to draw its first picture after it was told where the card stands. One that has drawn
/// nothing by then is stopped, and the page shows his simple card.
const READY_WITHIN: std::time::Duration = std::time::Duration::from_secs(20);
/// A program that ends badly so soon after its first picture cannot draw his card on this computer.
const TOO_SOON: std::time::Duration = std::time::Duration::from_secs(20);
/// How long the page's question for the next picture waits when there is none.
const ASKS_AGAIN: std::time::Duration = std::time::Duration::from_secs(10);
/// A picture cannot be larger than this (the widest panel's strip, at four pixels to the point, is smaller).
const LARGEST: usize = 16 * 1024 * 1024;

struct Running {
    child: Child,
    to: ChildStdin,
    ready: bool,
    /// When it drew its first picture.
    ready_at: Option<std::time::Instant>,
    /// Which start of the program this is (a watcher of an earlier start leaves a later one alone).
    start: u64,
}

/// The strip as the page should have it by now: the whole picture, and the part of it the page has not got yet.
#[derive(Default)]
struct Pictures {
    place: u32,
    size: (u32, u32),
    pixels: Vec<u8>,
    /// x, y, width, height of what is new.
    new: Option<(u32, u32, u32, u32)>,
    /// Where his speech bubble stands (x, y, width, height in the strip's points) and whether the pointer is on
    /// something that answers a click; and whether the page knows that yet.
    bubble: Option<[f32; 4]>,
    points: bool,
    over_told: bool,
    /// The program has ended and will not draw again: the page is told once.
    ended: bool,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);
static PICTURES: Mutex<Option<Pictures>> = Mutex::new(None);
static NEWS: tokio::sync::Notify = tokio::sync::Notify::const_new();
/// It was tried and could not draw: not again in this run.
static CANNOT: AtomicBool = AtomicBool::new(false);

fn running() -> MutexGuard<'static, Option<Running>> {
    RUNNING.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn pictures() -> MutexGuard<'static, Option<Pictures>> {
    PICTURES.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// His card is to be drawn in glass: it is switched on (as it comes), its program lies beside the app, and nothing
/// has shown yet that it cannot be drawn here.
pub fn wanted(app: &AppHandle) -> bool {
    !CANNOT.load(Ordering::SeqCst) && program().is_some() && app.try_state::<Arc<Shell>>().is_some_and(|shell| shell.manager.settings.load().interface != Interface::Simple)
}

/// For checks/app.mjs: is its program running, has it drawn, did it turn out that it cannot draw here, and how
/// large is the picture the page would get.
#[cfg(feature = "trial")]
pub fn status() -> Json {
    let running = running();
    let size = pictures().as_ref().map(|pictures| pictures.size);
    json!({ "running": running.is_some(), "ready": running.as_ref().is_some_and(|running| running.ready), "cannot": CANNOT.load(Ordering::SeqCst), "picture": size })
}

/// The glass program: beside this one. (Never this program itself: in the app that scripts/rust-app.mjs puts
/// together for trying, the app's own program is the one with the app's name.)
fn program() -> Option<PathBuf> {
    let name = if cfg!(windows) { "neutron-glass.exe" } else { "neutron-glass" };
    let own = std::env::current_exe().ok()?;
    let beside = own.parent()?.join(name);
    (beside.exists() && beside != own).then_some(beside)
}

fn send(running: &mut Running, message: &Json) -> bool {
    writeln!(running.to, "{message}").and_then(|()| running.to.flush()).is_ok()
}

/// The page says where his card stands (`place`; null: none is shown now). True: it is drawn in glass, and the
/// pictures come (`frame`). False: the page shows his simple card.
pub fn place(app: &AppHandle, place: &Json) -> bool {
    if !wanted(app) {
        return false;
    }
    let mut running = running();
    if running.as_mut().is_some_and(|running| running.child.try_wait().ok().flatten().is_some()) {
        *running = None;
    }
    if running.is_none() {
        // (no card to draw: the program is not started for that)
        if !place.is_object() {
            return true;
        }
        match start(app) {
            Ok(started) => {
                *pictures() = Some(Pictures::default());
                *running = Some(started);
            }
            Err(error) => {
                log::warn!("[glass] Herbert's card in glass could not be started ({error}): his simple card is shown");
                CANNOT.store(true, Ordering::SeqCst);
                return false;
            }
        }
    }
    running.as_mut().is_some_and(|running| send(running, &json!({ "place": place })))
}

/// What happened in the window: the pointer, a press, a letter (the words are the page's, passed on as they are).
pub fn saw(happened: &Json) {
    let known = ["pointer", "down", "up", "left", "typed"].iter().any(|word| happened.get(word).is_some());
    if let Some(running) = running().as_mut().filter(|_| known) {
        send(running, happened);
    }
}

fn start(app: &AppHandle) -> Result<Running, String> {
    let program = program().ok_or("its program is not beside the app")?;
    // (the file in the app's folder in which he keeps what he has done today)
    let keep = app.state::<Arc<Shell>>().dir.join("herbert-glass.json");
    let mut command = Command::new(&program);
    command.arg("--keep").arg(keep).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    let (to, from) = (child.stdin.take().ok_or("no way to talk to it")?, child.stdout.take().ok_or("no way to hear it")?);
    // What it says when something goes wrong (why it cannot draw, where it stopped) goes into the log: without it
    // a card that does not come leaves no trace of why.
    if let Some(errors) = child.stderr.take() {
        let _ = std::thread::Builder::new().name("glass card's errors".into()).spawn(move || {
            for line in BufReader::new(errors).lines().map_while(Result::ok).filter(|line| !line.trim().is_empty()).take(200) {
                log::warn!("[glass] {line}");
            }
        });
    }
    static STARTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let this_start = STARTS.fetch_add(1, Ordering::SeqCst) + 1;
    // If it has drawn nothing in time, it is stopped; its end then tells the page (`ended`).
    let _ = std::thread::Builder::new().name("glass card's watch".into()).spawn(move || {
        std::thread::sleep(READY_WITHIN);
        if let Some(running) = running().as_mut().filter(|running| running.start == this_start && !running.ready) {
            log::warn!("[glass] Herbert's card in glass has drawn nothing in {} seconds: it is stopped", READY_WITHIN.as_secs());
            let _ = running.child.kill();
        }
    });
    let app = app.clone();
    std::thread::Builder::new()
        .name("glass card".into())
        .spawn(move || {
            let mut from = BufReader::with_capacity(1 << 20, from);
            let mut line = String::new();
            loop {
                line.clear();
                if from.read_line(&mut line).map_or(true, |read| read == 0) {
                    break;
                }
                let Ok(message) = serde_json::from_str::<Json>(&line) else { continue };
                // (a picture: its line, and then its bytes)
                if message["frame"].is_object() {
                    let bytes = message["frame"]["bytes"].as_u64().map_or(0, |bytes| bytes as usize);
                    if bytes > LARGEST {
                        break;
                    }
                    let mut part = vec![0; bytes];
                    if from.read_exact(&mut part).is_err() {
                        break;
                    }
                    drawn(&message["frame"], part);
                } else {
                    heard(&app, message, this_start);
                }
            }
            ended(&app, this_start);
        })
        .map_err(|error| error.to_string())?;
    log::info!("[glass] the program for Herbert's card in glass is started");
    Ok(Running { child, to, ready: false, ready_at: None, start: this_start })
}

/// A part of the strip has been drawn anew: it is put into the picture the page gets.
fn drawn(frame: &Json, part: Vec<u8>) {
    let number = |name: &str| frame[name].as_u64().map_or(0, |number| number as u32);
    let (place, size, at, wide, high) = (number("place"), (number("width"), number("height")), (number("x"), number("y")), number("w"), number("h"));
    let whole = size.0 as usize * size.1 as usize * 4;
    if whole == 0 || whole > LARGEST || at.0 + wide > size.0 || at.1 + high > size.1 || part.len() != wide as usize * high as usize * 4 {
        return;
    }
    let mut held = pictures();
    let Some(pictures) = held.as_mut() else { return };
    if pictures.size != size || pictures.place != place || pictures.pixels.len() != whole {
        // (another place or size: the program sends all of it then; of a part alone nothing could be made)
        if (wide, high) != size {
            return;
        }
        *pictures = Pictures { place, size, pixels: part, new: Some((0, 0, size.0, size.1)), bubble: pictures.bubble, points: pictures.points, over_told: false, ended: false };
    } else {
        let row = size.0 as usize * 4;
        for (line, pixels) in part.chunks_exact(wide as usize * 4).enumerate() {
            let from = (at.1 as usize + line) * row + at.0 as usize * 4;
            pictures.pixels[from..from + pixels.len()].copy_from_slice(pixels);
        }
        // (with what the page has not fetched yet: one box around both)
        pictures.new = Some(match pictures.new {
            Some((x, y, w, h)) => {
                let (left, top, right, bottom) = (x.min(at.0), y.min(at.1), (x + w).max(at.0 + wide), (y + h).max(at.1 + high));
                (left, top, right - left, bottom - top)
            }
            None => (at.0, at.1, wide, high),
        });
    }
    drop(held);
    NEWS.notify_one();
}

/// A line from the glass program.
fn heard(app: &AppHandle, message: Json, start: u64) {
    if message["ready"] == true {
        if let Some(running) = running().as_mut().filter(|running| running.start == start) {
            running.ready = true;
            running.ready_at = Some(std::time::Instant::now());
        }
        log::info!("[glass] Herbert's card in glass is drawn");
    } else if let Some(reason) = message["failed"].as_str() {
        log::warn!("[glass] Herbert's card cannot be drawn in glass on this computer ({reason}): his simple card is shown");
        CANNOT.store(true, Ordering::SeqCst);
    } else if message["over"].is_object() {
        if let Some(pictures) = pictures().as_mut() {
            let bubble: Vec<f32> = message["over"]["bubble"].as_array().into_iter().flatten().filter_map(|number| number.as_f64().map(|number| number as f32)).collect();
            pictures.bubble = <[f32; 4]>::try_from(bubble).ok();
            pictures.points = message["over"]["points"] == true;
            pictures.over_told = false;
        }
        NEWS.notify_one();
    } else if let (Some(id), Some(name)) = (message["call"].as_u64(), message["name"].as_str()) {
        // (he asks what there is and for his lines' translations; nothing that changes anything)
        if !["getBridgeState", "getTranslations"].contains(&name) {
            return;
        }
        let (app, name) = (app.clone(), name.to_string());
        tauri::async_runtime::spawn(async move {
            let answer = match calls::answer(app, None, name, Vec::new()).await {
                Ok(value) => json!({ "answer": id, "ok": value }),
                Err(error) => json!({ "answer": id, "error": error }),
            };
            if let Some(running) = running().as_mut() {
                send(running, &answer);
            }
        });
    }
}

/// The glass program has ended: closed by the app, or broken down, or it gave up before it drew anything.
fn ended(app: &AppHandle, start: u64) {
    let was = {
        let mut running = running();
        if running.as_ref().is_some_and(|running| running.start == start) { running.take() } else { None }
    };
    // (closed by the app: `close` has taken it, and there is nothing to tell)
    let Some(mut was) = was else { return };
    let well = was.child.wait().is_ok_and(|status| status.success());
    // One that never drew, or broke down right after its first picture, is not tried again in this run; one that
    // broke down later is, the next time his card is shown.
    if !was.ready || (!well && was.ready_at.is_some_and(|at| at.elapsed() < TOO_SOON)) {
        CANNOT.store(true, Ordering::SeqCst);
    }
    if was.ready && !well {
        log::warn!("[glass] the program for Herbert's card in glass ended badly");
    }
    // (the page is told: it asks which of his cards it is now, and shows his simple card or has the glass one
    // drawn again)
    if let Some(pictures) = pictures().as_mut() {
        pictures.ended = true;
    }
    NEWS.notify_one();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || window::tell(&handle, "herbertChanged()"));
}

/// Something the app's state says has changed.
pub fn changed() {
    if let Some(running) = running().as_mut() {
        send(running, &json!({ "changed": true }));
    }
}

/// Ends the glass program (the app quits, the window was closed, or his card in glass was switched off).
pub fn close() {
    if let Some(mut was) = running().take() {
        let _ = send(&mut was, &json!({ "quit": true }));
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(400));
            let _ = was.child.kill();
            let _ = was.child.wait();
        });
    }
    if let Some(pictures) = pictures().as_mut() {
        pictures.ended = true;
    }
    NEWS.notify_one();
}

/// Settings → Pro Version → "Herbert in Liquid Glass" was switched: the page puts his other card in its place.
pub fn switched(app: &AppHandle) {
    if !wanted(app) {
        close();
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || window::tell(&handle, "herbertChanged()"));
}

/// What the page gets when it asks for the next picture. Forty-eight bytes first, twelve numbers of four bytes
/// each (the lowest byte first): what this is (bit 0: there is a speech bubble, bit 1: the pointer is on something
/// that answers a click, bit 2: the program has ended and no more pictures come), the place the picture was drawn
/// for, the whole picture's width and height in pixels, then x, y, width and height of the part that follows, then
/// the speech bubble's x, y, width and height in points of the strip (as numbers with a fraction). After them the
/// part's pixels, four bytes each: red, green, blue, and how much of it there is (0: the page shows through).
fn answer(pictures: &mut Pictures, part: Option<(u32, u32, u32, u32)>) -> Vec<u8> {
    let (x, y, wide, high) = part.unwrap_or((0, 0, 0, 0));
    let kind = u32::from(pictures.bubble.is_some()) | u32::from(pictures.points) << 1 | u32::from(pictures.ended) << 2;
    let mut out = Vec::with_capacity(48 + wide as usize * high as usize * 4);
    for number in [kind, pictures.place, pictures.size.0, pictures.size.1, x, y, wide, high] {
        out.extend_from_slice(&number.to_le_bytes());
    }
    for number in pictures.bubble.unwrap_or([0.0; 4]) {
        out.extend_from_slice(&number.to_le_bytes());
    }
    let row = pictures.size.0 as usize * 4;
    for line in y..y + high {
        let from = line as usize * row + x as usize * 4;
        out.extend_from_slice(&pictures.pixels[from..from + wide as usize * 4]);
    }
    pictures.over_told = true;
    out
}

/// The page asks for the next picture of his card, and waits here until there is one (or something else to tell:
/// his speech bubble's place, the program's end), ten seconds at most. `whole`: the page has nothing yet and gets
/// the whole picture.
#[tauri::command]
pub async fn glass_frame(window: WebviewWindow, whole: bool) -> Result<tauri::ipc::Response, String> {
    // Only the app's own page.
    if window.label() != window::MAIN || !window.url().is_ok_and(|url| url.scheme() == "tauri" || url.host_str() == Some("tauri.localhost")) {
        return Err("not allowed".into());
    }
    let until = tokio::time::Instant::now() + ASKS_AGAIN;
    let mut whole = whole;
    loop {
        {
            let mut held = pictures();
            match held.as_mut() {
                // (the program is not started yet: the page has not said where the card stands)
                None => {}
                Some(pictures) => {
                    if std::mem::take(&mut whole) && !pictures.pixels.is_empty() {
                        pictures.new = Some((0, 0, pictures.size.0, pictures.size.1));
                    }
                    if pictures.ended {
                        let said = answer(pictures, None);
                        *held = None;
                        return Ok(tauri::ipc::Response::new(said));
                    }
                    if pictures.new.is_some() || !pictures.over_told {
                        let part = pictures.new.take();
                        return Ok(tauri::ipc::Response::new(answer(pictures, part)));
                    }
                }
            }
        }
        if tokio::time::timeout_at(until, NEWS.notified()).await.is_err() {
            let mut held = pictures();
            return Ok(tauri::ipc::Response::new(match held.as_mut() {
                Some(pictures) => answer(pictures, None),
                None => answer(&mut Pictures::default(), None),
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parts of the picture that come one after the other are put together, and the page gets one box with all
    /// that is new, behind the twelve numbers that say what it is.
    #[test]
    fn the_parts_make_the_picture_the_page_gets() {
        *pictures() = Some(Pictures::default());
        // (a part alone, before the whole picture came: nothing can be made of it)
        drawn(&json!({ "place": 1, "width": 4, "height": 3, "x": 1, "y": 1, "w": 1, "h": 1, "bytes": 4 }), vec![9; 4]);
        assert!(pictures().as_ref().is_some_and(|pictures| pictures.pixels.is_empty()));
        drawn(&json!({ "place": 1, "width": 4, "height": 3, "x": 0, "y": 0, "w": 4, "h": 3, "bytes": 48 }), vec![1; 48]);
        let first = answer(pictures().as_mut().expect("pictures"), Some((0, 0, 4, 3)));
        assert_eq!(first.len(), 48 + 48);
        let number = |bytes: &[u8], at: usize| u32::from_le_bytes([bytes[at * 4], bytes[at * 4 + 1], bytes[at * 4 + 2], bytes[at * 4 + 3]]);
        assert_eq!((0..8).map(|at| number(&first, at)).collect::<Vec<_>>(), [0, 1, 4, 3, 0, 0, 4, 3]);
        // Two parts before the page asks again: one box around both.
        if let Some(pictures) = pictures().as_mut() {
            pictures.new = None;
        }
        drawn(&json!({ "place": 1, "width": 4, "height": 3, "x": 0, "y": 0, "w": 1, "h": 1, "bytes": 4 }), vec![7; 4]);
        drawn(&json!({ "place": 1, "width": 4, "height": 3, "x": 2, "y": 1, "w": 2, "h": 2, "bytes": 16 }), vec![8; 16]);
        let mut held = pictures();
        let pictures = held.as_mut().expect("pictures");
        assert_eq!(pictures.new, Some((0, 0, 4, 3)));
        pictures.bubble = Some([10.0, 20.0, 30.0, 40.0]);
        pictures.points = true;
        let second = answer(pictures, Some((2, 1, 2, 2)));
        assert_eq!((number(&second, 0), second.len()), (3, 48 + 16));
        assert_eq!(f32::from_le_bytes([second[36], second[37], second[38], second[39]]), 20.0);
        assert!(second[48..].iter().all(|byte| *byte == 8) && pictures.pixels[0] == 7 && pictures.pixels[4] == 1);
        *held = None;
    }
}
