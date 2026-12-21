//! The window (crates/ui) is built to WebAssembly into `web/`, with today's page and styles beside it; Tauri takes the
//! folder into the app from there.

fn main() {
    for watched in neutron_ui_build::WATCHED {
        println!("cargo:rerun-if-changed=../../{watched}");
    }
    let web = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("web");
    if let Err(error) = neutron_ui_build::build(&web, "") {
        panic!("{error}");
    }
    tauri_build::build();
}
