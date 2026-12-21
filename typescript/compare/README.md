# The Rust library and bridge against the TypeScript ones

The old code judges the new (docs/RUST-PLAN.md). Run from `typescript/`, after `npm ci` there. What the Rust code builds is in `target/` at the top of the repository.

| Command | What it does |
|---|---|
| `node compare/record.mjs` | Records what the TypeScript library does, for `cargo test` |
| `node compare/record.mjs --events` | The same for encrypted events, with new made-up keys |
| `node compare/record.mjs 20000 <folder>` | Many random cases; then `RECORDED=<folder> cargo test --test recorded` |
| `node compare/suites.mjs` | The TypeScript library's own offline suites, with the Rust library doing the work; part of `npm run check` |
| `node compare/suites.mjs --failed --compare` | The same, and what both write to Proton is compared request by request |
| `node compare/live-suite.mjs [scenario …]` | The live suite with the Rust library: test accounts, real emails between them |
| `node compare/live.mjs` | Both libraries read the two test accounts; every answer must be equal. Sends no emails |
| `node compare/bridge-tests.mjs [file …] [--only <words>]` | The bridge's own tests with the Rust bridge, and both CalDAV servers on the same requests (`caldav.ts`); part of `npm run check` |
| `node compare/live-bridge.mjs` | The live run for two accounts with the Rust bridge: test accounts, no emails |
| `node compare/thunderbird.mjs` | Thunderbird itself, without a window and with a throwaway profile, against a running `trial` (crates/bridge/examples) |
| `npx electron compare/window.harness.js [--only <word>] [--shots <folder>] [--self]` | The Rust window (crates/ui) against today's (src/renderer): the same fake app, clock and dice; markup, controls, calls and a picture compared after every step. Build first, at the top: `cargo run -p neutron-ui-build -- target/window-new` |
| `node compare/zones.mjs` | The time zone data, after a refresh of Proton's code |

How the suites run on Rust: `suite-api.ts` takes the place of the library's API class. It passes each call to the program
`proton-calendar-suites`, and that program's requests back to the suite's fake Proton. Reading stays Proton's own code, so
it also reads what Rust wrote. `recipients-test.ts` is a suite of ours for what the others leave out.

How the bridge tests run on Rust: the files in `bridge/` take the place of those in `src/main`. A `BridgeService` there is
a number in the program `bridge-suites` (`crates/bridge/src/suites`). The tests read fields on the spot, so a worker thread
talks to the program while the test waits, and Rust's questions to the test's fake Proton are answered meanwhile. Pure
functions run in both languages and have to agree (`agree.ts`). `adapted.mjs` lists the words changed in the tests, and why.

`live.mjs` needs `cargo build --release`. In long random runs about one damaged text in a thousand
differs: years before 1000, an empty `VALUE=`, a broken UNTIL next to a badly folded line. None of them is a real event.
