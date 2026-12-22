//! The window drawn by rust-glass (2.0.0): "Liquid Glass" in Settings → General → Interface.
//!
//! rust-glass draws on the graphics card and has an event loop of its own, and a program can have only one. So the
//! glass window is a program of its own, `neutron-glass` (crates/glass), which lies beside this one. The app starts
//! it when the window is to be shown and Liquid Glass is chosen, and the two talk over the program's standard input
//! and output, one JSON object per line:
//!
//!   app → glass   {"show": {"page": "settings", "account": null}}   show the window, on this page
//!                 {"changed": true}                                 something the window shows has changed
//!                 {"answer": 7, "ok": …} / {"answer": 7, "error": "…"}
//!                 {"quit": true}
//!   glass → app   {"ready": true}                                   the window is drawn
//!                 {"failed": "…"}                                   it cannot draw here (no Vulkan, Metal or DirectX 12)
//!                 {"call": 7, "name": "updateConfig", "args": […]}  what the simple window asks through `calls::bridge`
//!                 {"simple": {"page": "calendars", "account": "…"}} a page the glass window does not have yet
//!
//! Where the glass program is missing, cannot start or cannot draw, the simple window opens instead, and stays the
//! window for as long as the app runs.

use std::{
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
};

use neutron_bridge::config::Interface;
use serde_json::{Value as Json, json};
use tauri::{AppHandle, Manager};

use crate::{calls, shell::Shell, window};

/// The pages the glass window has so far. The others open in the simple window.
pub const PAGES: [&str; 2] = ["overview", "settings"];

struct Running {
    child: Child,
    to: ChildStdin,
    ready: bool,
    /// What was asked for last: where the simple window opens if the glass one gives up.
    asked: (Option<String>, Option<String>),
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);
/// It was tried and could not draw: not again in this run.
static CANNOT: AtomicBool = AtomicBool::new(false);
/// The simple window is to close once the glass one is drawn (the Interface was just switched in it).
static REPLACES_SIMPLE: AtomicBool = AtomicBool::new(false);

fn running() -> MutexGuard<'static, Option<Running>> {
    RUNNING.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Liquid Glass is chosen, and nothing has shown yet that it cannot be drawn here. ("Automatic" is the simple window
/// until the glass one has every page.)
pub fn chosen(app: &AppHandle) -> bool {
    !CANNOT.load(Ordering::SeqCst) && app.try_state::<Arc<Shell>>().is_some_and(|shell| shell.manager.settings.load().interface == Interface::Glass)
}

/// For checks/app.mjs: is its program running, has it drawn, did it turn out that it cannot draw here.
#[cfg(feature = "trial")]
pub fn status() -> Json {
    let running = running();
    json!({ "running": running.is_some(), "ready": running.as_ref().is_some_and(|running| running.ready), "cannot": CANNOT.load(Ordering::SeqCst) })
}

/// The glass program: beside this one.
fn program() -> Option<PathBuf> {
    let name = if cfg!(windows) { "neutron-glass.exe" } else { "neutron-glass" };
    let beside = std::env::current_exe().ok()?.parent()?.join(name);
    beside.exists().then_some(beside)
}

fn send(running: &mut Running, message: &Json) -> bool {
    writeln!(running.to, "{message}").and_then(|()| running.to.flush()).is_ok()
}

/// Shows the glass window on a page. False when it is not to be used, or cannot be: then the simple window is.
pub fn open(app: &AppHandle, page: Option<&str>, account: Option<&str>) -> bool {
    if !chosen(app) || page.is_some_and(|page| !PAGES.contains(&page)) {
        return false;
    }
    let mut running = running();
    if running.as_mut().is_some_and(|running| running.child.try_wait().ok().flatten().is_some()) {
        *running = None;
    }
    if running.is_none() {
        match start(app) {
            Ok(started) => *running = Some(started),
            Err(error) => {
                log::warn!("[glass] the glass window could not be started ({error}): the simple window is used");
                CANNOT.store(true, Ordering::SeqCst);
                return false;
            }
        }
    }
    let Some(running) = running.as_mut() else { return false };
    running.asked = (page.map(str::to_string), account.map(str::to_string));
    send(running, &json!({ "show": { "page": page, "account": account } }))
}

fn start(app: &AppHandle) -> Result<Running, String> {
    let program = program().ok_or("its program is not beside the app")?;
    // (as large as the simple window is for the accounts there are; and the file in the app's folder in which the
    // glass window keeps what is its own: how wide its side panel was dragged)
    let (width, height) = window::size_for_now(app);
    let mut child = Command::new(&program).arg("--size").arg(format!("{width}x{height}")).arg("--keep").arg(app.state::<std::sync::Arc<crate::shell::Shell>>().dir.join("glass-window.json")).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|error| error.to_string())?;
    let (to, from) = (child.stdin.take().ok_or("no way to talk to it")?, child.stdout.take().ok_or("no way to hear it")?);
    let app = app.clone();
    std::thread::Builder::new()
        .name("glass window".into())
        .spawn(move || {
            for line in BufReader::new(from).lines().map_while(Result::ok) {
                if let Ok(message) = serde_json::from_str::<Json>(&line) {
                    heard(&app, message);
                }
            }
            ended(&app);
        })
        .map_err(|error| error.to_string())?;
    log::info!("[glass] the glass window's program is started");
    Ok(Running { child, to, ready: false, asked: (None, None) })
}

/// A line from the glass program.
fn heard(app: &AppHandle, message: Json) {
    if message["ready"] == true {
        if let Some(running) = running().as_mut() {
            running.ready = true;
        }
        log::info!("[glass] the glass window is drawn");
        if REPLACES_SIMPLE.swap(false, Ordering::SeqCst) {
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || window::close_simple(&handle));
        }
    } else if let Some(reason) = message["failed"].as_str() {
        log::warn!("[glass] the glass window cannot be drawn on this computer ({reason}): the simple window is used");
        CANNOT.store(true, Ordering::SeqCst);
    } else if let (Some(id), Some(name)) = (message["call"].as_u64(), message["name"].as_str()) {
        let (app, name, args) = (app.clone(), name.to_string(), message["args"].as_array().cloned().unwrap_or_default());
        tauri::async_runtime::spawn(async move {
            let answer = match calls::answer(app, None, name, args).await {
                Ok(value) => json!({ "answer": id, "ok": value }),
                Err(error) => json!({ "answer": id, "error": error }),
            };
            if let Some(running) = running().as_mut() {
                send(running, &answer);
            }
        });
    } else if message["simple"].is_object() {
        let (handle, page, account) = (app.clone(), message["simple"]["page"].as_str().unwrap_or("overview").to_string(), message["simple"]["account"].as_str().map(str::to_string));
        let _ = app.run_on_main_thread(move || window::open_simple(&handle, &page, account.as_deref()));
    }
}

/// The glass program has ended: its window was closed, or it gave up before it drew anything.
fn ended(app: &AppHandle) {
    let was = running().take();
    let Some(mut was) = was else { return };
    let _ = was.child.wait();
    if !was.ready {
        // It never drew: whoever asked for the window gets the simple one, on the page that was asked for.
        CANNOT.store(true, Ordering::SeqCst);
        REPLACES_SIMPLE.store(false, Ordering::SeqCst);
        let (handle, (page, account)) = (app.clone(), was.asked);
        let _ = app.run_on_main_thread(move || window::open_simple(&handle, page.as_deref().unwrap_or("overview"), account.as_deref()));
    }
}

/// Something the window shows has changed.
pub fn changed() {
    if let Some(running) = running().as_mut().filter(|running| running.ready) {
        send(running, &json!({ "changed": true }));
    }
}

/// Closes the glass window (the app quits, or another interface was chosen).
pub fn close() {
    if let Some(mut was) = running().take() {
        was.ready = true; // (closed by us: nothing to fall back to)
        let _ = send(&mut was, &json!({ "quit": true }));
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(400));
            let _ = was.child.kill();
            let _ = was.child.wait();
        });
    }
}

/// Settings → General → Interface was changed: the other kind of window takes over, on the Settings page.
pub fn interface_changed(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if chosen(&handle) {
            REPLACES_SIMPLE.store(true, Ordering::SeqCst);
            if !open(&handle, Some("settings"), None) {
                REPLACES_SIMPLE.store(false, Ordering::SeqCst);
            }
        } else if running().is_some() {
            close();
            window::open_simple(&handle, "settings", None);
        }
    });
}
