//! For trying the app by script (compare/app.mjs): what to do is read line by line from the file NEUTRON_TRIAL names,
//! and the answers are written beside it (".out"). Only in builds with the feature "trial".

use std::{io::Write, path::PathBuf, time::Duration};

use serde_json::{Value as Json, json};
use tauri::{AppHandle, Manager};

use crate::{menus, window};

pub fn file() -> Option<PathBuf> {
    std::env::var_os("NEUTRON_TRIAL").map(PathBuf::from)
}

pub fn say(answer: &Json) {
    let Some(mut file) = file() else { return };
    file.as_mut_os_string().push(".out");
    if let Ok(mut out) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = out.write_all(format!("{answer}\n").as_bytes()); // (in one piece: answers come from several threads)
    }
}

/// One line: {"id", "eval": JavaScript for the window} | {"id", "menu": the id of a menu entry} | {"id", "tray": true}
/// | {"id", "windows": true} | {"id", "notify": a page} | {"id", "spin": whether a menu is open} | {"id", "row": a file for the picture of a drawn row} | {"id", "verification": open or close} | {"id", "accounts": a number} | {"id", "size": true or [width, height]} | {"id", "answer": what the page's question boxes answer} | {"id", "closeButton": true}. (On the main thread.)
fn obey(app: &AppHandle, line: &Json) {
    let id = &line["id"];
    if let Some(code) = line["eval"].as_str() {
        let Some(main) = app.get_webview_window(window::MAIN) else { return say(&json!({ "id": id, "error": "no window" })) };
        let _ = main.eval(format!(
            "(async () => {{ let answer; try {{ answer = {{ id: {id}, value: await (async () => {{ {code} }})() }}; }} catch (error) {{ answer = {{ id: {id}, error: String(error && error.message || error) }}; }}\
             window.__TAURI_INTERNALS__.invoke('bridge', {{ name: 'trialSay', args: [answer] }}); }})();"
        ));
    } else if let Some(entry) = line["menu"].as_str() {
        say(&json!({ "id": id, "value": true }));
        menus::clicked(app, entry);
    } else if let Some(file) = line["row"].as_str() {
        // (a row that keeps the menu open, as the app draws it: a picture to measure against the system's rows)
        #[cfg(target_os = "macos")]
        let written = crate::menu_rows::picture(line["title"].as_str().unwrap_or("Refresh Now"), line["enabled"] != false, line["width"].as_f64().unwrap_or(235.0)).is_some_and(|png| std::fs::write(file, png).is_ok());
        #[cfg(not(target_os = "macos"))]
        let written = { let _ = file; false };
        say(&json!({ "id": id, "value": written }));
    } else if let Some(open) = line["spin"].as_bool() {
        // (a menu "opens" with every symbol turning, or "closes" and the menu is built anew with its own symbols)
        #[cfg(target_os = "macos")]
        {
            menus::TURN_EVERY_SYMBOL.store(open, std::sync::atomic::Ordering::Relaxed);
            crate::menu_spinner::pretend(app, open);
            if !open {
                menus::rebuild(app);
            }
        }
        say(&json!({ "id": id, "value": cfg!(target_os = "macos") && open }));
    } else if line["tray"] == true {
        menus::refresh(app);
        say(&json!({ "id": id, "value": menus::listing(app) }));
    } else if let Ok(page) = serde_json::from_value::<neutron_bridge::notices::Page>(line["notify"].clone()) {
        // (macOS asks for the permission at the first one; that one is not shown yet)
        crate::notify::prepare(app);
        let notices = app.state::<std::sync::Arc<crate::shell::Shell>>().notices.clone();
        let notice = neutron_bridge::notices::Notice::new(format!("trial:{id}"), crate::shell::DISPLAY_NAME.into(), format!("A notification from the trial. A click opens the page {page:?}."), page);
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(1)).await;
            notices.show(notice);
        });
        say(&json!({ "id": id, "value": true }));
    } else if line.get("answer").is_some() {
        // (what the page's question boxes answer without anybody clicking: true, false, or null to ask again)
        #[cfg(target_os = "macos")]
        crate::page_questions::answer_for_the_check(line["answer"].as_bool());
        say(&json!({ "id": id, "value": cfg!(target_os = "macos") }));
    } else if let Some(open) = line["verification"].as_bool() {
        // (Proton's verification window with the loading note alone, and away again)
        let opened = if open { crate::verification::open_note(app) } else { crate::verification::close(app) };
        say(&json!({ "id": id, "value": opened.err().unwrap_or_default() })); // (what went wrong; nothing if it went well)
    } else if line["closeButton"] == true {
        // (where the window's red button sits; nothing where a window has no such buttons of the app's placing)
        #[cfg(target_os = "macos")]
        let place = app.get_webview_window(window::MAIN).and_then(|main| window::close_button(&main));
        #[cfg(not(target_os = "macos"))]
        let place: Option<(f64, f64)> = None;
        say(&json!({ "id": id, "value": place }));
    } else if let Some(accounts) = line["accounts"].as_u64() {
        // (the window takes the size it has with that many accounts, as when one is added or removed)
        window::pretend_accounts(app, usize::try_from(accounts).unwrap_or(0));
        say(&json!({ "id": id, "value": true }));
    } else if line.get("size").is_some() {
        // (two numbers: the window gets that size, as from a hand at its edge; anything else: only read. Answers the
        // size before, in points.)
        let before = window::size(app);
        if let (Some(width), Some(height), Some(main)) = (line["size"][0].as_f64(), line["size"][1].as_f64(), app.get_webview_window(window::MAIN)) {
            let _ = main.set_size(tauri::LogicalSize::new(width, height));
        }
        say(&json!({ "id": id, "value": before }));
    } else if line["glass"] == true {
        // (the program that draws Herbert's card in glass: running, drawn, or found unable to draw)
        say(&json!({ "id": id, "value": crate::glass::status() }));
    } else if let Some(interface) = line["interface"].as_str() {
        // (Settings → Pro Version → Herbert in Liquid Glass, switched as in the window: "automatic" is on, "simple" off)
        let shell = app.state::<std::sync::Arc<crate::shell::Shell>>().inner().clone();
        let changed = shell.manager.change_settings(&json!({ "interface": interface }), None).map_err(|error| error.to_string());
        crate::glass::switched(app);
        say(&json!({ "id": id, "value": changed.err().unwrap_or_default() }));
    } else if line.get("card").is_some() {
        // (where Herbert's card stands, said as the page says it; answers whether it is drawn in glass)
        say(&json!({ "id": id, "value": crate::glass::place(app, &line["card"]) }));
    } else if line["windows"] == true {
        let windows: Vec<Json> = app.webview_windows().iter().map(|(label, window)| json!({ "label": label, "visible": window.is_visible().unwrap_or(false) })).collect();
        say(&json!({ "id": id, "value": windows }));
    }
}

pub async fn follow(app: AppHandle) {
    let Some(file) = file() else { return };
    let mut done = 0;
    loop {
        tokio::time::sleep(Duration::from_millis(150)).await;
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        // (whole lines only)
        let lines: Vec<Json> = text[..text.rfind('\n').map_or(0, |end| end + 1)].lines().skip(done).filter_map(|line| serde_json::from_str(line).ok()).collect();
        done += lines.len();
        for line in lines {
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || obey(&handle, &line));
        }
    }
}
