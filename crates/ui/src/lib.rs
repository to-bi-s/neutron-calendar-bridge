//! Neutron Calendar Bridge, the window: today's HTML and CSS (src/renderer/index.html, styles.css), with Rust where
//! the JavaScript was. Compiled to WebAssembly and loaded by the page.
//!
//! Upstream: src/renderer/renderer.js, i18n.js, herbert/.

pub mod api;
pub mod dom;
#[cfg(feature = "herbert")]
mod glass_card;
#[cfg(feature = "herbert")]
pub mod herbert;
pub mod i18n;
pub mod json;
pub mod pro;
#[cfg(feature = "window")]
mod shell;
#[cfg(feature = "window")]
pub mod window;

use wasm_bindgen::prelude::wasm_bindgen;

/// Runs once the page has loaded the module.
#[wasm_bindgen(start)]
pub fn start() {
    #[cfg(feature = "window")]
    {
        window::start();
        shell::start();
    }
}
