# Herbert

Herbert the unicorn, the courier in the app's side panel, with his surroundings: the garden, the sky, the feasts of
the year.

## Licence

The app as a whole is GPL-3.0-only (`LICENSE` at the top of this repository). Herbert is Tobi's own work and builds on
none of the code the app's licence comes from, so his files are offered under the MIT licence as well
([`LICENSE-MIT`](LICENSE-MIT) in this folder): take them under GPL-3.0-only or under MIT, as you choose.

That covers:

- everything in this folder (`crates/ui/src/herbert/`): his drawing, his reactions, his lines in English, the
  almanac, the sky, the garden, and `nature.css`;
- his style sheet, `crates/ui/page/herbert/herbert.css`;
- his earlier form in JavaScript, `typescript/src/renderer/herbert/`;
- his lines in the other languages: the entries of `locales/de.json`, `nl.json`, `fr.json`, `es.json` and `it.json`
  whose keys are listed in `locales/herbert-keys.json`.

It does not cover the rest of the app: the window around him, the bridge, the library. `bridge.rs` here is the
adapter that turns the app's state into calls on him; another program brings its own.

## Standing by himself

This folder uses nothing else of the app (`web.rs` holds the few things he needs of the page). From outside he
needs the Rust crates `wasm-bindgen`, `web-sys`, `js-sys` and `serde_json` (MIT or Apache-2.0), and a page that loads
`herbert.css` and gives him an element to live in (`Herbert::create`, see `mod.rs`).
