//! Neutron Calendar Bridge, the app: the bridge (crates/bridge) with a window, a menu-bar icon, menus and notifications
//! around it. In this phase the window is still today's HTML and JavaScript (src/renderer).
//!
//! Upstream: src/main/main.ts.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod calls;
mod glass;
mod login_item;
#[cfg(target_os = "macos")]
mod menu_pictures;
#[cfg(target_os = "macos")]
mod menu_rows;
#[cfg(target_os = "macos")]
mod menu_spinner;
#[cfg(target_os = "linux")]
mod menu_symbols;
mod menus;
mod notify;
#[cfg(target_os = "macos")]
mod page_questions;
mod shell;
#[cfg(feature = "trial")]
mod trial;
mod updates;
mod verification;
mod window;
#[cfg(target_os = "linux")]
mod window_shadow;

use std::sync::Arc;

use tauri::{Manager, RunEvent};

use shell::Shell;

fn main() {
    let mut builder = tauri::Builder::default();
    // Opened a second time: the one that runs shows its window. (A trial under its own name runs beside it.)
    if shell::internal_name() == shell::INTERNAL_NAME {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, words, _| {
            // (not when the system starts it a second time at login)
            if !words.iter().any(|word| word == neutron_bridge::autostart::AT_LOGIN) {
                window::show(app);
            }
        }));
    }
    let app = builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![calls::bridge, glass::glass_frame])
        .on_menu_event(|app, event| menus::clicked(app, event.id().as_ref()))
        .setup(|app| {
            // (asked here: the Mac can tell only while the app starts)
            let at_login = login_item::started_at_login();
            // A menu-bar app: in the Dock only while a window is open. Opened by hand it is an ordinary app from its
            // first moment, because its window comes seconds later, after the accounts have signed in: an app that is
            // only in the menu bar by then is no longer let to the front, and the window came up behind the others.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(if at_login { tauri::ActivationPolicy::Accessory } else { tauri::ActivationPolicy::Regular });
            let shell = Shell::new(app.handle()).inspect_err(|error| shell::error_box(&neutron_bridge::t!("Startup Error"), error))?;
            app.manage(shell.clone());
            if at_login {
                log::info!("[app] started by the system at login: the window stays closed until the app is opened");
            }
            // The menu-bar icon comes first, before signing in and the first sync.
            menus::set_up(app.handle())?;
            tauri::async_runtime::spawn(shell::start(shell));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("the app could not be built");
    app.run(|app, event| match event {
        // Not when its last window closes: the bridge goes on in the menu bar. Quit closes the bridge first and
        // then ends the app itself (shell::quit).
        RunEvent::ExitRequested { api, .. } => {
            if !app.state::<Arc<Shell>>().is_closed() {
                api.prevent_exit();
            }
        }
        // Ended from outside (the Dock's Quit, logging out): the local copies are closed all the same.
        RunEvent::Exit => shell::close_now(app),
        // Opened again, or its Dock icon clicked.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => window::show(app),
        _ => {}
    });
}
