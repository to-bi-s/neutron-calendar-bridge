# The app before 2.0.0, kept for tests only

Neutron Calendar Bridge was Electron and TypeScript up to 1.0.8 and is Rust from 2.0.0. This folder keeps the part of
the old code that judges the new: nothing in it is shipped, and nothing in it is developed further.

| Folder | What it is | What still uses it |
|---|---|---|
| `client/` | The TypeScript library (`proton-calendar-client`) with Proton's code in `vendor/` | Its test suites run with the Rust library doing the work; its build records cases for `cargo test`; `npm run refresh:proton` there shows what Proton changed |
| `src/` | The old app: `main/` (bridge, CalDAV server), `renderer/` (the window), `locales/` | The bridge tests take their types and pure functions from `main/`; the window comparison shows `renderer/` beside the Rust window |
| `tests/` | The old bridge's tests | They run on the Rust bridge (`compare/bridge-tests.mjs`) |
| `compare/` | The comparisons themselves | See its [README](compare/README.md) |
| `scripts/` | `seed-test-sessions.js` (signs the test accounts in, with Proton's CAPTCHA shown to a person), and what it needs | The live comparisons |

Once: `npm ci` in this folder. Then `npm run check` at the top of the repository runs the comparisons with everything
else. The page, the styles and the catalogs here are the old app's own copies; the Rust app has its own in
`crates/ui/page` and `locales/`, and the two may drift apart from now on. When they do, the window comparison and the
texts the tests expect are what has to follow, or go.

The rest of 1.x (packaging, the native menu module, the prototypes, every version's history) is in the archive
repository. The old notes on building and releasing are in [DEVELOPMENT.md](DEVELOPMENT.md).
