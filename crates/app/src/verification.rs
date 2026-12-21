//! Proton's verification (a CAPTCHA) during a sign-in, in a window of its own. Proton allows its frame inside
//! mail.proton.me only, so the window loads that page and then writes its own around the frame; that page would move
//! on to the sign-in page by itself, which the window refuses. The page gets nothing of the app: what Proton's frame
//! says comes out through the window's title.
//!
//! Upstream: src/main/main.ts (openVerificationWindow, renderVerificationHostPage), src/main/verification-preload.ts.

use std::sync::{Arc, atomic::{AtomicU8, Ordering}};

use neutron_bridge::t;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, webview::PageLoadEvent};

use crate::{calls, shell::{self, Shell}, window};

const LABEL: &str = "verification";
const SAID: &str = "neutron-says:";
const ALLOWED: [&str; 4] = ["mail.proton.me", "mail-api.proton.me", "verify-api.proton.me", "verify.proton.me"];

/// As JavaScript text.
fn js(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into())
}

fn html(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Shown at once, while Proton's page loads.
fn loading_page(dark: bool) -> String {
    let (page, text) = if dark { ("#26242f", "#e8e6f0") } else { ("#f6f4ff", "#262a33") };
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title><style>body{{margin:0;height:100vh;display:grid;place-items:center;font-family:-apple-system,BlinkMacSystemFont,\"Segoe UI\",sans-serif;background:{page};color:{text}}}.spin{{width:28px;height:28px;margin:0 auto 14px;border-radius:50%;border:3px solid rgba(110,89,202,.25);border-top-color:#6d4aff;animation:r .9s linear infinite}}@keyframes r{{to{{transform:rotate(360deg)}}}}</style></head><body><div><div class=\"spin\"></div>{note}</div></body></html>",
        title = html(&t!("Proton Verification")),
        note = html(&t!("Loading Proton's verification…")),
    )
}

/// The page around Proton's frame, in the app's look and language, and the listener for what the frame says.
fn host_page(token: &str, dark: bool) -> String {
    let mut frame = url::Url::parse("https://mail-api.proton.me/core/v4/captcha").expect("an address");
    frame.query_pairs_mut().append_pair("Token", token).append_pair("ForceWebMessaging", "1");
    if dark {
        frame.query_pairs_mut().append_pair("Dark", "true");
    }
    let colours = if dark {
        ["dark", "#26242f", "#e8e6f0", "#1c1b24", "rgba(170, 150, 255, 0.16)", "0, 0, 0, 0.45", "#9f94c9", "#b3b0c4"]
    } else {
        ["light", "linear-gradient(180deg, #faf9ff 0%, #f6f4ff 100%)", "#262a33", "#ffffff", "rgba(110, 89, 202, 0.14)", "39, 21, 92, 0.12", "#7c72a0", "#5b6070"]
    };
    let [scheme, page, text, card, border, shadow, kicker, copy] = colours;
    let document = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>{title}</title><style>\
         :root{{color-scheme:{scheme}}}body{{margin:0;font-family:Inter,-apple-system,BlinkMacSystemFont,\"Segoe UI\",sans-serif;background:{page};color:{text}}}\
         .shell{{min-height:100vh;display:grid;place-items:center;padding:28px;box-sizing:border-box}}\
         .card{{width:min(780px,calc(100vw - 56px));border-radius:24px;background:{card};border:1px solid {border};box-shadow:0 24px 60px rgba({shadow});padding:24px;box-sizing:border-box}}\
         .kicker{{margin:0 0 8px;font-size:11px;font-weight:700;letter-spacing:.14em;text-transform:uppercase;color:{kicker}}}h1{{margin:0;font-size:34px;line-height:1.05;letter-spacing:-.03em}}\
         p{{margin:12px 0 0;color:{copy};line-height:1.6}}iframe{{display:block;width:100%;min-height:560px;margin-top:20px;border:0;border-radius:18px;overflow:hidden;background:{card}}}</style></head>\
         <body><main class=\"shell\"><section class=\"card\"><p class=\"kicker\">{kicker_text}</p><h1>{heading}</h1><p>{copy_text}</p>\
         <iframe id=\"captcha-frame\" title=\"Proton verification\" scrolling=\"no\" sandbox=\"allow-scripts allow-same-origin allow-popups\" src=\"{frame}\"></iframe></section></main></body></html>",
        title = html(&t!("Proton Verification")),
        kicker_text = html(&t!("Human verification")),
        heading = html(&t!("Finish sign-in")),
        copy_text = html(&t!("Complete Proton's verification step below. The bridge will finish signing in automatically.")),
        frame = html(frame.as_str()),
    );
    format!(
        "document.open();document.write({document});document.close();\
         const fit = (height) => {{\
           const frame = document.getElementById('captcha-frame'), card = document.querySelector('.card');\
           if (frame) frame.style.height = Math.max(560, Math.ceil(height) + 40) + 'px';\
           if (card) document.title = {said} + 'height:' + Math.ceil(card.getBoundingClientRect().height + 56) + ':' + window.innerHeight;\
         }};\
         window.addEventListener('message', (event) => {{\
           if (event.origin !== 'https://mail-api.proton.me' && event.origin !== 'https://verify-api.proton.me') return;\
           let data = event.data; if (typeof data === 'string') {{ try {{ data = JSON.parse(data); }} catch {{ return; }} }}\
           if (!data || typeof data !== 'object' || !data.type) return;\
           if (data.type === 'pm_height' && Number.isFinite(data.height)) fit(Number(data.height));\
           if (data.type === 'pm_captcha' && typeof data.token === 'string') document.title = {said} + 'token:' + data.token;\
         }});",
        document = js(&document),
        said = js(SAID),
    )
}

/// Proton's token: the sign-in goes on, the window closes at once. A further step Proton asks for is no error: the
/// Setup page shows it.
fn solved(app: &AppHandle, token: String) {
    let shell = app.state::<Arc<Shell>>().inner().clone();
    let Some(account) = calls::verifying(&shell) else { return };
    if shell.verifying.swap(true, Ordering::SeqCst) {
        return;
    }
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.close();
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let done = account.scoped(account.complete_verification(Some((token, "captcha".into())))).await;
        shell.verifying.store(false, Ordering::SeqCst);
        shell::changed(&app);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || window::tell(&handle, "verificationComplete()"));
        if let Err(error) = done && account.pending_verification().is_none() {
            let _ = app.run_on_main_thread(move || shell::error_box(&t!("Verification Error"), &error.message));
        }
    });
}

fn said(window: &WebviewWindow, message: &str) {
    if let Some(token) = message.strip_prefix("token:") {
        solved(window.app_handle(), token.to_string());
    } else if let Some((Ok(page), Ok(shown))) = message.strip_prefix("height:").and_then(|heights| heights.split_once(':')).map(|(page, shown)| (page.parse::<f64>(), shown.parse::<f64>())) {
        grow(window, page - shown);
    }
}

/// The window grows by what its page lacks (the card with Proton's frame in it and the space around it, against what
/// the window shows of it), so that nothing has to scroll. It never shrinks, so a window made larger by hand stays,
/// and it stays on the screen: where the screen is too low for the page, the scroll bar remains. (Before, the window
/// took Proton's number plus a guess, as 1.0.x did, and came out lower than the page.)
fn grow(window: &WebviewWindow, lacking: f64) {
    let (Ok(inner), Ok(outer), Ok(position), Ok(scale)) = (window.inner_size(), window.outer_size(), window.outer_position(), window.scale_factor()) else { return };
    let size = inner.to_logical::<f64>(scale);
    let mut height = size.height + lacking;
    let area = window.current_monitor().ok().flatten().map(|monitor| *monitor.work_area());
    if let Some(area) = area {
        // (what the screen leaves beside the menu bar, the Dock or the taskbar, less what the window has around it)
        height = height.min(f64::from(area.size.height.saturating_sub(outer.height.saturating_sub(inner.height))) / scale);
    }
    if height <= size.height {
        return;
    }
    let _ = window.set_size(tauri::LogicalSize::new(size.width, height));
    // (It grows downwards: moved up by what would hang below the screen's edge.)
    if let Some(area) = area {
        let bottom = f64::from(position.y) + f64::from(outer.height) + (height - size.height) * scale;
        let below = bottom - f64::from(area.position.y) - f64::from(area.size.height);
        if below > 0.0 {
            let _ = window.set_position(tauri::PhysicalPosition::new(f64::from(position.x), (f64::from(position.y) - below).max(f64::from(area.position.y))));
        }
    }
}

/// Opens the window for the challenge that waits. (On the main thread.)
pub fn open(app: &AppHandle) -> Result<(), String> {
    let shell = app.state::<Arc<Shell>>();
    let account = calls::verifying(&shell).ok_or("Bridge service is not ready")?;
    let token = account.pending_verification().ok_or_else(|| t!("There is no pending verification challenge to complete."))?.token;
    let dark = window::is_dark(app);
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.show();
        let _ = window.set_focus();
        // (still loading: the first call puts the CAPTCHA in when Proton's page is there)
        if window.url().is_ok_and(|url| url.host_str() == Some("mail.proton.me")) {
            let _ = window.eval(host_page(&token, dark));
        }
        return Ok(());
    }
    build(app, dark, 0)
}

/// The window with our note alone: nothing of Proton's is loaded. (For the check that the window can be opened.)
#[cfg(feature = "trial")]
pub fn open_note(app: &AppHandle) -> Result<(), String> {
    build(app, window::is_dark(app), 3)
}

#[cfg(feature = "trial")]
pub fn close(app: &AppHandle) -> Result<(), String> {
    app.get_webview_window(LABEL).map_or(Ok(()), |window| window.close().map_err(|error| error.to_string()))
}

/// `step`, 0: our note loads; 1: Proton's page loads; 2: our page is written, and only Proton's frame may load;
/// 3: the note stays.
fn build(app: &AppHandle, dark: bool, step: u8) -> Result<(), String> {
    let step = Arc::new(AtomicU8::new(step));
    let (guard, loaded) = (step.clone(), step);
    let note = format!("data:text/html;charset=utf-8,{}", url::form_urlencoded::byte_serialize(loading_page(dark).as_bytes()).collect::<String>().replace('+', "%20"));
    let mut builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(note.parse().map_err(|_| "the note could not be shown")?))
        .title(t!("Proton Verification"))
        .inner_size(860.0, 820.0)
        .min_inner_size(760.0, 680.0)
        // Proton's web app offers itself for email links; on Windows that question would lie over the page.
        .initialization_script("try { Navigator.prototype.registerProtocolHandler = () => undefined; } catch {}")
        .on_navigation(move |url| {
            let host = url.host_str().unwrap_or("");
            url.scheme() != "https" || host == "mail.proton.me" && guard.load(Ordering::SeqCst) < 2 || ALLOWED[1..].contains(&host)
        })
        .on_document_title_changed(|window, title| {
            if let Some(message) = title.strip_prefix(SAID) {
                said(&window, message);
            }
        })
        .on_page_load(move |window, payload| {
            if payload.event() != PageLoadEvent::Finished {
                return;
            }
            let host = payload.url().host_str().unwrap_or("").to_string();
            if loaded.compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                let _ = window.navigate("https://mail.proton.me".parse().expect("an address"));
            } else if host == "mail.proton.me" && loaded.compare_exchange(1, 2, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                // (the challenge that waits now: it may be a newer one than when the window opened)
                let app = window.app_handle();
                let token = calls::verifying(&app.state::<Arc<Shell>>()).and_then(|account| account.pending_verification()).map(|challenge| challenge.token);
                match token {
                    Some(token) => drop(window.eval(host_page(&token, window::is_dark(app)))),
                    None => drop(window.close()),
                }
            }
        });
    if let Some(main) = app.get_webview_window(window::MAIN) {
        builder = builder.parent(&main).map_err(|error| error.to_string())?;
    }
    let window = builder.build().map_err(|error| error.to_string())?;
    let handle = app.clone();
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            window::follow_windows(&handle);
        }
    });
    window::follow_windows(app);
    Ok(())
}
