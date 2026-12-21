//! Builds the window: crates/ui compiled to WebAssembly, the loader for it, and the page, its styles and pictures
//! (crates/ui/page) beside them, in one folder that a web view can show. The app's build script calls this, and so does
//! `cargo run -p neutron-ui-build -- <folder>` for the comparisons with the old window.
//!
//! Needs the target once: `rustup target add wasm32-unknown-unknown`.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// The repository's top folder.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// What a build script has to watch to run again when the window changes.
pub const WATCHED: [&str; 4] = ["crates/ui/src", "crates/ui/Cargo.toml", "crates/ui-build/src", "crates/ui/page"];

fn copy_folder(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|error| format!("{}: {error}", to.display()))?;
    for entry in fs::read_dir(from).map_err(|error| format!("{}: {error}", from.display()))?.flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target).map_err(|error| format!("{}: {error}", target.display()))?;
        }
    }
    Ok(())
}

/// Builds into `web`. `features`: the window crate's features to build with ("" for its defaults).
pub fn build(web: &Path, features: &str) -> Result<(), String> {
    let root = root();
    // Its own target folder: the build that calls this holds the lock of the usual one.
    let target = root.join("target/ui");
    let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cargo.args(["build", "-p", "neutron-ui", "--release", "--target", "wasm32-unknown-unknown", "--target-dir"]).arg(&target).current_dir(&root);
    if !features.is_empty() {
        cargo.args(["--features", features]);
    }
    // (what the calling build set for itself is not meant for this one)
    for name in ["RUSTC_WORKSPACE_WRAPPER", "CARGO_ENCODED_RUSTFLAGS", "RUSTFLAGS", "CARGO_TARGET_DIR", "CARGO_BUILD_TARGET"] {
        cargo.env_remove(name);
    }
    // Small rather than fast, and not stripped: the loader's tool reads from the names which features the code uses,
    // and takes them out itself afterwards.
    cargo.env("CARGO_PROFILE_RELEASE_STRIP", "false").env("CARGO_PROFILE_RELEASE_OPT_LEVEL", "s");
    let status = cargo.status().map_err(|error| format!("cargo: {error}"))?;
    if !status.success() {
        return Err("the window (crates/ui) did not build. Once: rustup target add wasm32-unknown-unknown".into());
    }
    fs::create_dir_all(web).map_err(|error| format!("{}: {error}", web.display()))?;
    let mut bindgen = wasm_bindgen_cli_support::Bindgen::new();
    bindgen
        .input_path(target.join("wasm32-unknown-unknown/release/neutron_ui.wasm"))
        .web(true)
        .map_err(|error| error.to_string())?
        .typescript(false)
        // (the loader finds the code beside itself, as the page's one line expects)
        .omit_default_module_path(false)
        .remove_name_section(true)
        .remove_producers_section(true)
        .out_name("ui")
        .generate(web)
        .map_err(|error| format!("the loader could not be written: {error}"))?;
    // The page, its styles and pictures (crates/ui/page): the page's one script line loads what was just written.
    copy_folder(&root.join("crates/ui/page"), web)
}
