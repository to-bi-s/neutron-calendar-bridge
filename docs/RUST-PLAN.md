# Plan: Neutron Calendar Bridge in Rust (1.1.0)

Written 2026-12-17 against 1.0.8 (`ae5b5fc`). The measurements come from that checkout. Phase 0 has been run on the Mac, on Linux and on Windows (see "Phase 0, the answers"), with one real CAPTCHA on the Mac. Only Herbert's smoothness on a real Linux desktop is still open.

## What 1.1.0 is

The same app, rewritten completely in Rust, for macOS, Linux and Windows. No Electron, no Node.js, no TypeScript, no JavaScript written by us.

- **Same behaviour.** `docs/BEHAVIOUR.md` is the specification. No new features and no changed texts in 1.1.0.
- **Installed apps upgrade in place.** Nobody signs in again, and no calendar app has to be set up again.
- **Going back works.** 1.1.0 keeps the format of the saved login, the settings and the local copy, so 1.0.x can still open them.
- **Same name to Proton.** `NeutronCalendarBridge/<version>` with app version `Other`, as today.
- **Still GPL-3.0-only**, with the same credits. A rewrite made from this code and from Proton's is still based on both.

## What has to be rewritten

| Part | Today | Lines | In Rust |
|---|---|---|---|
| Library (`client/src`) | TypeScript | 12,000, plus 3,900 generated email texts | rewritten; the texts become data files |
| Proton's own code (`client/vendor`) | TypeScript | 28,000 | about 9,000 rewritten (calendar, mail, contacts, dates); the key handling comes from Proton's Rust crates; the rest is types, constants and parts we do not use, such as key transparency, which is switched off |
| Sync engine, CalDAV server, main process (`src/main`) | TypeScript | 15,600 | rewritten |
| Window (`src/renderer`), Herbert included | JavaScript | 4,100 | rewritten; HTML, CSS, pictures and the six languages are kept |
| Turning sync symbol in the Mac menu | Objective-C++ | 650 | rewritten |
| Tests | TypeScript | 21,000 | carried over, see "How we know it is right" |

## Building blocks

| Job | Choice | Why |
|---|---|---|
| Encryption, keys, sign-in | `proton-crypto` (pure Rust backend), `proton-crypto-account`, `proton-srp` | Proton's own crates, MIT, maintained. They offer the operations our code uses: session keys, detached signatures, signature contexts, password-wrapped keys, key generation |
| App shell, tray, menus, updates | Tauri 2 (2.13) | Covers all three systems. Version 3 is still an alpha, so not that one |
| Window | Leptos, compiled to WebAssembly, with today's HTML and CSS | Proton's CAPTCHA needs a web view in any case, so a second drawing toolkit would gain nothing and would mean redesigning the window and Herbert |
| Local copy | `rusqlite` with SQLCipher and OpenSSL built in | Opens today's `mirror.db`. Ends the separate OpenSSL step and DLLs on Windows |
| CalDAV server | `hyper` | Own handling for PROPFIND, REPORT and Digest, as now. (`axum` on top of it gained nothing: calendar apps use methods it does not route) |
| Requests to Proton | `reqwest` with `rustls` | Our own slow-down, retry and budget rules move over unchanged |
| Calendar format and recurrence | our own small iCalendar model, `rrule` and `chrono-tz` as helpers | Proton's rules and the byte-exact output matter more than a general parser |

Two small pieces of JavaScript remain, neither of them app logic: the loader that the Rust tools generate for the window, and the listener that hands over Proton's CAPTCHA answer.

## Layout

A Cargo workspace in this repository, on a branch `rust` in its own worktree. `main` stays free for 1.0.x fixes.

```
crates/proton-calendar   the library (today client/)
crates/bridge            sync engine, local copy, CalDAV server, accounts, settings, logs
crates/app               Tauri shell: tray, menus, notifications, login item, updates, CAPTCHA window
crates/ui                the window, Herbert included
crates/live              the live tests against the two test accounts
xtask                    check, package, release, texts
```

## How we know it is right

The current app is the reference, and it is well covered: about 290 bridge tests, 18 offline suites in the library, and the live suite with 165 checks.

1. **Recorded comparisons.** A script runs the TypeScript code over the test data and records input and output: iCalendar texts, Proton payloads, emails, recurrence, content hashes. The Rust code must give the same result. Encrypted values are compared after decryption, because they differ on every run.
2. **The tests move over**, file by file, with their names, so a gap is visible.
3. **The CalDAV server** gets the same requests in both versions, and the answers are compared.
4. **The existing live suite stays in JavaScript during the work** and drives the Rust library through a small command interface. The old checks judge the new code. It is ported last.
5. **Both apps side by side** on the test accounts, with separate folders and ports.

## Upgrading from 1.0.x

| What | How | Watch out |
|---|---|---|
| Saved login (`secrets.json`) | Read and written in Electron's format, with the same Keychain item (Mac), password store (Linux) or DPAPI key (Windows, kept in `Local State`) | On the Mac the same app ID and certificate avoid a Keychain prompt (proven in phase 0) |
| Local copy (`mirror.db`) | Opened as it is, no schema change | The content hash is built from JSON text. If one byte differs, every event looks changed and calendar apps load everything again |
| Settings, accounts | Same files, same keys | Port, user name, password and addresses must stay the same, or calendar apps lose their account |
| Update on the Mac | The 1.0.x updater installs a signed app with the same ID | Proven. The program file must stay named `Neutron Calendar Bridge`, and the app must bring a small restart helper (phase 0, question 6) |
| Update of the AppImage | The 1.0.x updater replaces the file and starts it | Proven |
| Update of the .deb | Same package name | The program moves, so the old autostart entry would point nowhere. The package keeps the old launcher path |
| Later updates | Tauri's updater, with its own signing key | The key is new and must be backed up. If it is lost, installed apps can never update again |
| Old update files | Every 1.1.x release also carries `latest-mac.yml` and its relatives | Otherwise anyone still on 1.0.x is cut off |
| Electron's leftover caches | Left alone in 1.1.0, removed in a later version | Windows keeps its key in there |

## Phases

Each phase ends with something that can be checked, and the next one starts only when it passes. The times are my own working time, including compiling, test runs and waiting for build machines. They leave out your checks and any wait for you.

| Phase | Result | Done when | Time |
|---|---|---|---|
| 0. Trial builds | Six small throwaway programs, see below | All six answers are in | 1 h |
| 1. Library, reading | Sign-in, two-factor, session renewal, keys, calendars, events, change feed | Offline suites for these parts pass; a live sign-in and full read match the current library | 2 h |
| 2. Library, writing | Events, series, reminders, video links, invitations, answers, emails in 34 languages | All 18 suites pass; the live suite is fully green | 3 h |
| 3. Bridge | Local copy, sync engine, outbox, CalDAV server, accounts, settings, logs | Bridge tests pass; Calendar.app and Thunderbird work against it | 2.5 h |
| 4. Shell | Tray, menus, notifications, login item, CAPTCHA window, updates. Runs with today's window first | Starts, signs in, syncs and quits cleanly on all three systems | 2 h |
| 5. Window | Window and Herbert in Rust, no JavaScript of ours left | Screenshots match today's on all pages, in six languages, light and dark | 1.5 h |
| 6. Packages and upgrade | Mac (both chips, notarized), AppImage and .deb (both), Windows installer; upgrade from 1.0.8 | A real 1.0.8 on each system updates itself to a test build and keeps everything | 2 h |

That is about 14 hours in all, 5 of them writing code. After phase 6 the app should run as your daily bridge for a week before 1.1.0 goes out.

### Phase 0, the six questions

1. Does Proton's crate open a calendar from a test account and write an event that the current app and Proton's web app accept? This includes signature contexts and the Proton Meet password.
2. Does `rusqlite` open a `mirror.db` written by 1.0.8, and can 1.0.8 open it afterwards?
3. Can Rust read `secrets.json` on all three systems, without a Keychain prompt on the Mac?
4. Does the CAPTCHA window work in the web views of macOS, Linux and Windows? Today it relies on Chromium.
5. Do today's window and Herbert look right and run smoothly in those web views, above all WebKitGTK on Linux?
6. Does an installed, signed 1.0.x update itself to a small Tauri app?

If question 1 or 4 fails, the plan changes. If question 6 fails, people install 1.1.0 by hand once. The others have workarounds.

### Phase 0, the answers (2026-12-17)

The programs were in `trials/` on the branch `rust`. They are no longer in this tree (taken out on 21 December 2026, before the tree became public; the private archive has them).

| Question | Mac | Linux | Windows |
|---|---|---|---|
| 1. Proton's crates | **yes**, live | not run | builds, not run |
| 2. Local copy | **yes**, both ways | builds, not run | **yes**, opens and writes |
| 3. Saved login | **yes**, both ways, no prompt | **yes**, both ways (GNOME) | **yes**, both ways (DPAPI) |
| 4. CAPTCHA window | **yes**, a real one solved | page loads, real one not tried | page loads, real one not tried |
| 5. Window and Herbert | **yes**, 60 pictures a second | **looks right**, smoothness open | **yes**, about 60 pictures a second |
| 6. Update from 1.0.x | **yes**, restarts by itself | **yes** (AppImage) | not needed if 1.1.0 is the first Windows version |

What was learned, and has to go into the real app:

- **Never ask the crate `is_verified()`.** In its Rust version that function always answers yes, even for a comment signed for another event. Only `verification_result()` tells the truth. The rewrite wraps the crate in one module that offers nothing else, with a test for the refusal.
- **The CAPTCHA window must stay on `mail.proton.me`.** Proton allows its frame there only, and that page moves on to the sign-in page by itself. The window refuses that move. In today's app the same race exists, Chromium just happens to win it.
- **On Windows, Proton's page must not offer itself for email links.** Its web app asks to "Open email links", and WebView2 puts that question over our window. The window switches that offer off before the page runs.
- **On Windows, the login's key is in Electron's `Local State`**, which Electron writes some time after the start. The upgrade reads it from there and must not assume it exists.
- **Windows needs no OpenSSL files of its own any more**: SQLCipher and OpenSSL are built into the program.
- **The Mac program file keeps its name.** The old updater renames the app to the name of its program file.
- **The Mac app needs a restart helper.** The old updater starts the new version through a program inside Electron apps (`Contents/Frameworks/Squirrel.framework/Resources/ShipIt`). Without one, the app is updated but stays closed. A helper of 0.4 MB at that place solves it.
- **The comparison works in both directions**: key password, session keys, detached and old text signatures, signature contexts, the Meet room's name and key, new calendar keys.
- **Live**: Rust opened the test account's keys and calendar, read two events made by the library (all six parts, all six signatures valid) and wrote one that Proton accepted and the library read back unchanged. All three were deleted.
- **Sign-in**: with the password of a test account, Rust got Proton's CAPTCHA, Tobi solved it in the Mac trial window, and the sign-in went through. Proton's server proof was right, and the session was ended at once. Not tried: the second factor.
- **Size**: the Mac trial app with the whole window is 5 MB installed, 3.6 MB to download. With the parts for the local copy and Proton's crates I expect 10 to 20 MB, against 119 MB today.

Not proven: how Proton's web app shows an event written by Rust (the library uses Proton's code to read it, the web app itself was not opened), KWallet on Linux, the .deb, a notarized update, and Intel Macs.

### Phase 1, done (2026-12-17)

The library's reading half is in `crates/proton-calendar`: sign-in with CAPTCHA, second factor and mailbox password, session renewal, keys, calendars, events, reminders as read, change feeds, contacts, busy times and the invitation settings. `crates/live` puts it behind a small command interface.

| Check | Result |
|---|---|
| Recorded comparisons with the TypeScript library (2,137 cases, among them 21 encrypted events with their content hashes) | all equal |
| 60,000 random and damaged calendar texts, 30,000 time zone cases | 37 differ, none of them a real event |
| Offline suites for these parts: session, sign-in, app identity, change feeds, zones, colours | carried over, pass |
| Full live read of both test accounts, every field of every answer | equal, three runs |
| A real password sign-in with the new library, with a second factor | done on the two-factor test account (a script that showed the CAPTCHA in a trial window, gone with the trials; Tobi solved the CAPTCHA): signed in, keys open, calendar listed, session ended |

Better than before: the offline sign-in test is a real one (Proton's crate has the server's side), and when Proton refuses a renewal it is asked once, not by every request that was waiting.

Left for phase 2 on purpose, because only writing needs them: recurrence (for busy times and series), the DTEND of an event with a DURATION, reminders as written, zones of a written event.

Not carried over: the searching and event-window calls only the old command-line tool used, security keys (the bridge cannot use one), and the cleaning up of a device profile from before 0.50, which belongs to the upgrade.

What was learned:

- **Proton answers for the calendar settings on its calendar host only**, since 2026-12-15. The TypeScript library still asks the mail host, so the installed app cannot read the "Invitation language" any more. The Rust library asks the right one.
- **Proton can keep a written event although it answers with an error (500).** Phase 2 has to look before it writes such an event again.
- **Nobody checks the signatures of events**: the TypeScript library gives Proton's code no keys for it, and the Rust library does the same for now. Worth a decision after 1.1.0.

### Phase 2, done (2026-12-17)

The writing half is in `crates/proton-calendar` too: events and series, reminders, calendars, video rooms, invitations and answers, meetings you organize, the emails in Proton's 34 languages, answers that come by email, and the moving of finished emails out of the Inbox.

| Check | Result |
|---|---|
| The library's own suites, unchanged, with Rust doing the work (`node compare/suites.mjs`) | 12 of the 18 run this way: 589 checks, all pass |
| The other six suites | session, sign-in, app identity and change feeds are Rust tests since phase 1; the invitation languages are compared as recorded texts; the old device profile belongs to the upgrade |
| What both libraries write to Proton during these suites, request by request (`--compare`) | 315 writes, all equal |
| How a guest is emailed, by what Proton knows, what your contact says and your mail settings (no suite looked at that) | 600 combinations, all equal, down to whose key opens the email |
| Random cases: recurrence, rules, busy times, incoming events (12,000 each), email texts (9,000), damaged calendar files (6,000) | all equal |
| The live suite on the two test accounts (`node compare/live-suite.mjs`), emails only between them | 163 of 165 checks pass |

The two others are not about Rust. Deleting the test calendar needs a freshly seeded session, the TypeScript library gets the same refusal. And one check is skipped, as before, because Proton wants a CAPTCHA for it.

On purpose different from the TypeScript library:

- **A write that Proton answers with a server error is looked up first.** If the event is there, it counts as saved. Otherwise the next try would write it twice.
- **An error while looking up a guest's contact is an error.** Proton's code goes on without the contact, which could send an email unencrypted although you chose encryption for that person.
- **A repeat rule that can never match ends with an error.** The old code searches for ever.
- **A damaged calendar file with plain line feeds** that also lacks its first or last line is repaired. The old code gives up.

Not tried live: a guest outside Proton (the `outside` scenario needs somebody to click "Yes"), Zoom rooms (the test account has no Zoom) and a PGP guest outside Proton.

### Phase 3, done (2026-12-18)

The bridge without its window is in `crates/bridge`: the local copy, the saved login, settings and logs, the sync engine, the outbox, invitations and meetings, availability and the guest search, emails about meetings, the CalDAV server, and several accounts side by side. What the menu shows and how notifications are bundled is there too.

| Check | Result |
|---|---|
| The bridge's own tests, with Rust doing the work (`node compare/bridge-tests.mjs`) | 279 of the 281 run, all pass. In 18 places the words of a test are changed, because it looked at how the old bridge does something; `compare/bridge/adapted.mjs` lists them with the reasons |
| Tests left out | 2: "Open on startup" belongs to phase 4; the other sets a running sync by hand, and one of ours does it with a real one |
| Both CalDAV servers, the same 303 requests: every address and method, both ways to sign in, reports, guest search, availability, calendars made and changed, events saved and deleted | all equal, and so are the local copies and what Proton was told |
| Files both ways: a local copy, saved login and settings written by 1.0.x are read here, and the other way round | equal, same key, nothing converted |
| Two test accounts side by side at the real Proton (`node compare/live-bridge.mjs`) | all 30 checks pass |
| Thunderbird 160 itself, against a test account (`node compare/thunderbird.mjs`): finds the calendars, makes, changes, repeats and deletes an event, changes one occurrence, dismisses an alert | all pass |
| Calendar.app itself (Calendar 27.0, macOS 27.0.1), added by Tobi with the profile the bridge writes, against a test account: an event with an alert made, moved and renamed, set to repeat, one occurrence moved, an all-day event, the calendar's colour changed and changed back, everything deleted | all saved without an error (6 saves, 6 changes of properties, 2 deletions), and the test account is empty again |

With one account and 81 events the bridge takes about 30 MB of memory.

Found on the way, and wrong in 1.0.x too. Proton refuses both saves, and the calendar app shows an error:

- **An event made in a calendar app that starts to repeat before anything else is changed.** Proton gave it a UID of its own; the series was sent with the app's. Fixed here.
- **One occurrence changed right after the series was saved.** It was sent with a lower sequence number than the series has at Proton. Fixed here.

Smaller: an emoji that falls on the fold of a long line was torn in two in plain events. Here it goes to the next line.

Not tried: the bridge on Linux and Windows (it compiles there only once the branch is pushed).

### Phase 4 (2026-12-18)

The app is in `crates/app`: Tauri around the bridge, with today's window (`src/renderer`, unchanged). A small script in the window (`crates/app/src/shim.js`) gives it the same `window.bridgeApi` that Electron's preload did, so the window does not know the difference.

In it: the start and the end in the order of 1.0.x (menu-bar icon first, then accounts, the local server, the window; Quit waits up to five seconds for the server and the local copies, and a signal to stop does the same), the data folder, logs and Keychain entry under their old names, one running copy only, the menu-bar menu with its symbols and tooltip (built again only when it changes), the app's own menu and About on the Mac, the window (closing hides it; in the Dock only while it is open; it shows nothing but its own page), notifications on each system with a click that opens the right page, "Open on startup" on each system (login item, autostart entry, Run key), Proton's verification window as tried in phase 0, the hand-over of the Calendar.app profile (file gone after five minutes and at quit), the copied password off the clipboard after 90 seconds, language and appearance.

| Check | Result |
|---|---|
| The app driven by script, no account (`node compare/app.mjs`): starts, window gets its state, sign-in page, menu built, German and back, dark, changelog, unknown calls refused, local server answers, Quit ends it cleanly, and so does a signal to stop | all 16 pass |
| The same with a test account at the real Proton (`--live`): the saved session is resumed, calendars are there, Refresh Now syncs, every page opens, Setup gets the CalDAV login | all 25 pass |
| Keychain | no question from macOS: the program that signs the test account in and the app are signed with the same certificate and app ID, as 1.0.x and 1.1.0 will be |
| The installed 1.0.x beside it | untouched: the trial has its own folder, logs, Keychain entry, app ID and port (`NEUTRON_PROFILE=dev`) |

Found on the way: asked for the notification permission before the app has finished starting, macOS answers "not allowed" and remembers that for the app. The app asks once it is up.

On Linux and Windows (the workflow `Rust`, on GitHub's machines, first push): the app builds, and `node compare/app.mjs` passes there too — all 16 checks on Linux under Xvfb, all 14 on Windows (which has no stop signal). The crates' own tests pass on both. `npm run check` on Linux ran the Rust linter, the tests and the library's suites for the first time and they pass; it ran out of its 25 minutes while building for the bridge tests, so those have not run on Linux yet (the time limit is raised and the build is cached now).

The second run of `npm run check` on Linux got through in the Amsterdam zone (all 283 bridge tests pass on Linux) and failed one bridge test in the Auckland zone. Not the zone: a race. While a waiting change is sent, the local copy shows Proton's older version of the event for the length of the try (the send starts from it), and a test read the copy in that moment. 1.0.x works the same way; there the test's read always comes first. Two things came of it:

- **While Proton is known to be out of reach, nothing is sent any more**, also not when a second change to a waiting event comes in. 1.0.x tries then, in the background; the try only times out, and for that long the event shows its older version. Fixed here.
- The suites wait for a send that a save started, before they read. With the processor kept busy the test file failed about 3 times in 40 before, and 0 in 40 after.

Left as it is, in both: during an ordinary send of a waiting change, a calendar app that asks in that moment sees the older version until the send is through.

With that, both runs are green on GitHub's machines (2026-12-18): `npm run check` on Linux in both time zones, all 283 bridge tests on the Rust bridge included, and the app's own check on Linux and Windows.

Still to do in this phase:

- **What the script does not reach on Linux and Windows**: a notification shown, "Open on startup", the icon in the notification area and its click, a sign-in. That code compiles there and is otherwise untried.
- **What needs a person at the Mac**: a sign-in with password and CAPTCHA in the window, a notification shown and clicked, the icon seen in the menu bar, "Open on startup", moving the window by its sidebar, the Calendar.app button.

Not in yet, on purpose: updates (the window says this build cannot check; phase 6 brings the updater with the packages), and the turning symbol in the menu while an account syncs (a still one for now).

### Phase 5 (2026-12-18)

The window is Rust now: `crates/ui`, compiled to WebAssembly, on today's page and styles (`src/renderer/index.html`, `styles.css`, `herbert.css`), which are untouched. The app shows it; `renderer.js`, `i18n.js`, Herbert's three scripts and the app's `shim.js` are no longer loaded.

**Not Leptos, as this plan said.** Today's window is one fixed page that the code fills in element by element, and its translations work on that page. A Leptos window would have meant building the page and the translation mechanism anew. So the code is carried over as it is, in plain Rust on today's HTML: the same elements, the same markup written into them, the same listeners, the same calls to the app. The pictures are the same by construction, and a comparison proves it.

| Part | Where |
|---|---|
| The window's code (was `renderer.js`, 2,267 lines) | `crates/ui/src/window/` |
| Herbert: his frame, his lines, and the adapter from the app's state to his moods | `crates/ui/src/herbert/`, wired in by `crates/ui/src/pro.rs` |
| The translation mechanism (was `i18n.js`) | `crates/ui/src/i18n.rs` |
| The calls to the app, and what the app tells the window | `crates/ui/src/api.rs` |
| Moving the window by its side panel, the web view's menu and reload kept away, shortcuts without a menu bar (was `shim.js`) | `crates/ui/src/shell.rs` |
| The build: WebAssembly, its loader, the page and styles beside it | `crates/ui-build`, called by the app's build script |

| Check | Result |
|---|---|
| The new window against today's (`npx electron compare/window.harness.js`): both get the same fake app, clock and dice, and after every step their markup, the state of their controls, the calls they made and a picture must be equal. Every page without an account and with two, in six languages, light and dark; the Linux and Windows variants; and two runs of 116 clicks, choices and entries each (signing in with errors, a code, a CAPTCHA, calendars ticked and synced, the status notes, Setup, every setting, Pro and Herbert, accounts moved, signed out and removed, the changelog, updates, the side panel dragged) | all 358 steps equal |
| The same comparison, today's window against itself | equal, twice in a row (so a difference is a difference) |
| The app with the new window, driven by script, no account (`node compare/app.mjs`) | all 16 pass |
| The same with a test account at the real Proton (`--live`) | all 25 pass |
| Herbert alone, old and new on a scripted page with the same dice: 240 lives of 500 to 800 steps | none differs |
| What the window's builders write for 238 made-up states, recorded from `renderer.js` | the same, to the letter |

One thing differs on purpose: under the field for a code, today's window showed Electron's wrapper around the app's sentence ("Error invoking remote method …"); the new one shows the sentence.

JavaScript of ours that is left: the ten lines at the top of the page that set light or dark before anything is drawn, the one line that loads the window's code, and the listener in Proton's verification window. The loader itself (`ui.js`) is written by the build tool.

On GitHub's machines (first push, 2026-12-18): Linux and Windows build the app with the new window, and `node compare/app.mjs` passes on both. Two things failed there, neither of them the window: `npm run check` ran out of disk space (the Rust builds had grown; they are built without debug information now and the runner's unused tool sets are removed), and the comparison differed in 7 of its 358 steps on Linux, by pictures and one scroll position. The pictures showed why: a picture taken one frame early (Herbert's line still being typed), and a scrolled page that the web view puts back whenever it next lays the page out. The comparison now waits for a drawn picture and starts every step at the top.

Not done in this phase:

- **A person's look at the real window.** The comparison runs in Electron's Chromium; in the app the window runs in the system's web view, where the script-driven checks pass but nobody has looked at it yet with the new code.
- **Linux and Windows** build the window in CI from the next push on (the jobs install the WebAssembly target); not run yet.
- **The old files stay** until 1.1.0 is cut over: `src/renderer/*.js` are what the comparison compares against, and the catalogs' check still reads its keys from them.

### Phase 6, first part: the updater and the Mac packages (2026-12-18)

Decided by Tobi: the update key lives in his login Keychain (entry "Neutron Calendar Bridge update key"; he keeps one backup), and only builds meant for release are sent to Apple.

- **The app updates itself** (`crates/app/src/updates.rs`, Tauri's updater): a minute after starting and then daily, or by the button on Info; a newer version is downloaded in the background and installed at "Restart to Update" or the next quit, as in 1.0.x. It asks for `latest.json` of the newest release on GitHub. An update that is not signed with the update key is refused; the key's public half is in `crates/app/tauri.conf.json`. A build that is not installed (a trial profile, a build from the sources) says it cannot check.
- **The Mac packages** (`node scripts/rust-package.mjs --arch both`): per chip the app, signed with the Developer ID, its DMG, the app as `.tar.gz` with its signature and `latest.json` for the app's own updater. (For the update from 1.0.x there were also a zip, `latest-mac.yml` and a restart helper; taken out again, see below.) `--notarize` sends the app and the DMG to Apple.

| | 1.0.7 | 1.1.0 test build |
|---|---|---|
| DMG, Apple silicon | 124 MB | 17 MB |
| DMG, Intel | 132 MB | 18 MB |
| The app as the old updater fetches it (zip) | 119 MB | 16 MB |

Both test builds have a valid signature (checked deep and strict); Gatekeeper refuses them only because they were not sent to Apple. The Apple-silicon one was started from its package under the trial profile: it serves CalDAV and quits cleanly.

### Phase 6, second part: the Linux and Windows packages (2026-12-18)

- **Built in CI** (`.github/workflows/rust-packages.yml`; by hand, or on a push that changes the packaging): AppImage and .deb for both chips on Ubuntu 22.04, the oldest system they are for, and the Windows installer. CI has no update key, so the packages come without updater signatures. They are the run's artifacts.
- **Signed and listed on the Mac** (`node scripts/rust-release-files.mjs --sign`): the downloaded packages get their signatures from the update key in the Keychain, and one `latest.json` lists every system, chip and kind of package.
- **The app from the .deb updates itself too**: the system asks for the password and installs the new package.
- **Tried by the workflow** on Ubuntu 24.04, both chips (`compare/packages/`): the AppImage starts on a system newer than the one it was built on, serves CalDAV and ends cleanly (`start.sh`); the .deb installs on a bare Ubuntu 22.04, Ubuntu 24.04 and Debian 12 with nothing but what it asks for, the app runs, and removing it leaves nothing behind (`bare.sh`). The Windows job installs the installer without questions, starts the app and removes it again. None of them has an account.

CI on the first part: the app builds and passes its check on Linux and Windows, and the window comparison is equal on Linux too now that CI shows the windows (358 steps). `npm run check` failed in both zones, each in one bridge test on the Rust bridge, from one cause in the comparison itself: the Rust server's log line for a request reaches the test by another way than the answer, and sometimes later. After every answer the tests now ask the program one question, whose reply comes after everything it wrote before (`compare/bridge/caldav-server.ts`); green in both zones since. One later run of the window comparison differed in a single picture by 28 pixels (the limit is 24): pictures are now taken again a frame later until two in a row are the same.

The new packages need Ubuntu 22.04 or Debian 12 and later: the app uses the system's web view, which those have.

### 2.0.0, and no update from 1.x (2026-12-18)

Decided by Tobi: nobody but him ever installed the app, so nothing has to update itself from 1.0.x, and he removes the Electron versions from his test systems himself. The Rust version is 2.0.0 instead of 1.1.0, and 1.0.8 stays unreleased. Everywhere above, "1.1.0" is this version.

Taken out again, because only that update needed them: the feeds for the 1.0.x updater (`latest-mac.yml`, `latest-linux*.yml`) and the app as a zip, the restart helper where the 1.0.x updater looked for it (`crates/restart-helper`), the program file named after the app on the Mac, the launcher at the old path and the pre-install step in the .deb, the quick end when the 1.0.x AppImage updater starts the new file, and the two update trials. The app still reads the folder and the password-store entry 1.0.x left (phase 3), so an account stays signed in when the new app is installed in the old one's place.

One thing to do by hand where a 1.0.x .deb was installed: that package registered `/usr/bin/neutron-calendar-bridge` with update-alternatives and does not take the registration back when it is removed. After removing it: `sudo update-alternatives --remove-all neutron-calendar-bridge`.

### The old code moves out (2026-12-18)

Decided by Tobi: the pre-Rust code leaves this tree. The private repository `neutron-calendar-bridge-legacy` becomes the archive, with two folders on its main branch: `private-history/` (the tree up to the unreleased 1.0.8) and `1.x-public/` (the published line 1.0.0 to 1.0.7, with its commits). The public repository changes once, at the 2.0.0 release: one commit that replaces the Electron files with this tree; this branch's history, which is the private one, is never pushed there.

Changed by Tobi on 21 December 2026: the private repository is only an archive, nothing is developed in it. So the public repository got its one commit that day, before the release, and the work goes on there, on its main branch, commit by commit. The history of the rewrite before that commit stays private.

In this tree:

- **At the top, the Rust app**: `crates/`, `locales/` (the catalogs, from `src/locales`), `crates/ui/page` (the page, its styles and pictures, from `src/renderer`; the page now carries the line that loads the window, so the build no longer rewrites it), `resources/`, `scripts/`, `docs/`, and `checks/` (the app driven by script and the package trials, from `compare/`).
- **`typescript/`, for tests only**: the TypeScript library, the old app's sources, its tests and the comparisons, with their own `package.json`. The paths between them are as they were; the scripts know that the Rust code and its `target/` are one folder up, and write their bundled tests inside `typescript/`, where those find the installed packages.
- **Gone from this tree** (kept in the archive): Electron packaging and its scripts, the native menu module, the prototypes, the Electron build workflows, the old notes on building (now `typescript/DEVELOPMENT.md`).
- **`npm run check`** is now: the Rust linter and tests, the TypeScript library's build and tests, its type check, and the two comparisons on the Rust code. Left out, because they only tested the old code against itself: the old bridge's tests on the old bridge, Herbert's JavaScript tests, the syntax checks, the old catalog check (the Rust tests check every text against every catalog) and the Electron build.

From here on the two sides have their own copies of the page, the styles and the catalogs. When the Rust window changes on purpose, the window comparison with the old one has to follow or go.

### Phase 6, the packages tried and the texts (2026-12-19)

On GitHub's machines, on the new layout: `npm run check` in both time zones, the window comparison, the app's own check on Linux and Windows, and all three package builds are green. The Linux packages pass their trials on both chips: the AppImage starts and stays up, and the .deb installs on a bare Ubuntu 22.04, Ubuntu 24.04 and Debian 12, runs, ends cleanly and leaves nothing behind when removed. The .deb's program asks for glibc 2.34, so Ubuntu 22.04 and Debian 12 hold as the oldest systems.

Three things the trials found, none of them in the app:

- A trial asked the local server with a plain GET, which gets 503 only while the app starts and 401 after; it passed or failed by timing. It asks the way a calendar app first asks now, and once more five seconds later.
- The AppImage does not bring a desktop's graphics libraries. On a bare machine without libGLESv2 the web view ends the app a moment after the start. Every desktop has them; the trial installs them, and the README names them.
- The side panel's widths (least, usual, most) are named in the new window's style sheet and read from there (`crates/ui/src/window/theme.rs`). The window comparison hands the new window the 1.0.x numbers in the style sheet it adds to both windows, since 2.0.0 has other ones (235, 283, 420; before 200, 251, 420).
- One picture of the window comparison came out 28 pixels apart twice, at the rounded corners of the side panel's boxes and by a shade nobody sees. The comparison now tells faint differences from clear ones.

The 2.0.0 texts are written: the CHANGELOG's section (what 1.0.8 would have brought is part of it), the README, BEHAVIOUR (Linux, Windows, updates) and the release recipe in DEVELOPMENT.md.

The licences of the packages the app is built from are part of the app now (Info → Third-Party Licenses; `scripts/notices.mjs`). The window changed on purpose there for the first time, so the old page in `typescript/` got the same paragraph and the comparison still holds. On the Mac's sharp screen the comparison then met a picture with 691 of 2.9 million pixels one level apart; faint differences are allowed in one pixel of a thousand now.

Found in Tobi's first trial on the Mac (macOS 27): the menu-bar menu had lost its symbols. From macOS 27 on the system hides a menu item's picture unless the item asks to keep it (`NSMenuItem.preferredImageVisibility`), and the menu library does not ask yet. The app asks for the library's items now (`crates/app/src/menu_pictures.rs`), and its check counts that every symbol was covered.

At Tobi's wish after that trial: the sync symbol turns again while the menu is open (`crates/app/src/menu_spinner.rs`, a timer in the run loop's common modes as in the 1.0.x module; the menu's entries are now changed in place, so an open menu follows a sync), and the connection symbol has a dot and two arcs (`scripts/make-status-symbols.py`). Refresh Now keeps the menu open again (`crates/app/src/menu_rows.rs`): a row the app draws itself, the one kind of item a click does not close the menu on, set to the system's rows by measuring a screenshot of the open menu on macOS 27 (row 24 points high, text at 40, the shortcut in two columns, the highlight 5 in from the edges with corners of 8).

Found when Tobi added a second account: Proton's verification window did not open, and nothing said so. The window starts with a note of the app's own ("Loading Proton's verification…") as a `data:` address, which Tauri refuses unless its feature `webview-data-url` is on; the window as phase 0 tried it started on Proton's page directly, so the note had never run. The feature is on now, the app's check opens the window with the note (`{"verification": true}`), a window that cannot be opened is logged and said on the sign-in page, and the whole path was run once by hand with a made-up token, with an empty web cache and a filled one: note, Proton's page, the app's page around Proton's frame, a message from the page back to the app. A real CAPTCHA in this window is Tobi's to solve.

Tobi then had Proton's puzzle in the window, with a scroll bar for some empty space: the window set its height from the number Proton's frame reports plus a guess (as 1.0.x did), about 60 points lower than the page. The page now says how high it is and how much of that the window shows, and the window grows by the difference: never smaller, and no further than the screen's free area. Tried with made-up heights: an ordinary one leaves the window as it opens (the page fits), a tall one makes it grow to fit, one taller than the screen stops at the screen's edges.

Then two more from the same trial. **Sign Out and Remove did nothing on the Mac.** Both ask first with the page's `confirm(…)`, and the Mac's web view hands that question to the app, where the web view library has no answer, so it was always "no" (the same for the switch to live emails). The app now adds the answer to the library's delegate (`crates/app/src/page_questions.rs`): its own box with OK and Cancel, for its own window only. The app's check asks a question from the page and gets both answers back; the real box was shown and closed by a timer once each way. On Linux and Windows the web views show such a box themselves, which nobody has seen yet. **And a new rule at Tobi's wish: started by the system at login, the app keeps its window closed** (`login_item::started_at_login`). Linux and Windows are told by the word `--at-login` in the autostart entry and the Run key; the Mac by the mark on the event that opens a login item. The app's check starts it with the word (no window, then the window from the menu); the Mac's mark was tried by opening the trial build through Launch Services with and without it. Whether macOS 27 really sets that mark for an app registered with SMAppService shows at a real login.

Tobi's next trial: opened by hand, the app showed no window. It did open one, but behind the other apps: the app made itself a menu-bar app in its first moment, its window came seconds later (after the accounts had signed in), and macOS 27 does not let a menu-bar app come to the front by then. Reproduced with the trial build opened through `open` (window there, app not active, another app in front; opening it a second time brought it forward). Opened by hand, the app is now an ordinary app from its first moment and a menu-bar app again when its window closes; with that the same trial has it in front, also with four seconds of waiting put in. In the same round the window's three buttons moved to where macOS 27 puts its own in a window with a toolbar (the red one's centre 26 points from the left and the top, measured in Tobi's two screenshots; before 23 and 16); the app's check measures them.

That was not enough on Tobi's Mac: opened from the Applications folder or the app grid, the window still came up behind. What the trials could show (Finder itself opening a copy of the trial build that carries its throwaway profile in `LSEnvironment`): with no wait before the window, it comes to the front; with the four seconds a sign-in takes, mostly not. More could not be measured while Tobi used the Mac, since his own clicks decide which app is in front. So the wait is gone: the window is shown as soon as the accounts are read (`AccountManager::load`, the first half of `initialize`), with each account "Signing In" until it is in, which the window has shown since 0.45 whenever it was open during a sign-in. And `window::show` puts the window in front of the other apps' windows even when macOS refuses to make the app the active one (`orderFrontRegardless`). The start at login was confirmed by Tobi at two real logins: the log says "started by the system at login", and no window came.

**Herbert's surroundings (Tobi's wish, 2026-12-20; the first thing in the window that 1.0.x did not have).** Four new parts of `crates/ui/src/herbert`: `almanac.rs` (what a day brings: flowers by their time in central Germany and how each stands on the day (growing, in its time, harvested, fading), what flies, snow and leaves, about forty feasts; Easter by the Gregorian rule, the Jewish feasts by the Hebrew calendar's arithmetic, the Islamic ones by the tabular calendar, the Chinese, Hindu and Buddhist ones from the moon's phases), `sky.rs` (fourteen constellations from their stars' places, the sidereal time and the place the time zone gives), `nature_art.rs` (the drawings, as SVG text, and where each stands) and `nature.rs` (the two layers around his drawing, the timers, his reactions, the egg hunt, the coffee break). 149 new lines in six languages, and 306 more for what he tells about a thing that is clicked (`nature.rs`: `under` finds what a press lies on, from the top down, by asking the page for everything at that point; `tell` picks the line; every thing in the two layers carries its name in `data-tell`). The window comparison keeps judging the port: it runs with the surroundings off, which leaves his markup, his timers and his dice exactly as they were. Found on the way: his cup, apple and letter of 1.0.x were never visible (their place and their turning are written on the same element, the turning replaces the place, and they are drawn outside the frame; his arms also lie behind his head); the surroundings bring their own in front, in step with his arm. Looked at in a gallery page (`cargo test -p neutron-ui herbert_through_the_year -- --ignored`) and in the real window through the comparison's pictures. Not seen yet by anyone in the installed app. Added the same night at Tobi's wish: the sun and the moon in their real places (`sky.rs`: the sun's and the moon's positions from the usual short series, the moon's phase from their distance; cross-checked against the almanac's new and full moons), the light of the hour as the sky's colour and a tint over the scene, a shadow that follows the sun, light showers, swallows and storks, his African blue basil with its bees, and the Day of the Dead (face paint, marigold crown and serape drawn into his own drawing like the bunny ears, and an altar). The two layers now cover his whole card, not only the stage, so that there is a sky above him. And more of the garden: dandelions, tomatoes on a bamboo rod, ladybirds, apples and grapes, a windfall of apples and nuts that he or a squirrel clears away. The garden is planted outwards from him and goes on beyond his frame, which the card cuts off; a side panel pulled wide shows the rest, and the squirrel at its meal.

Still to do: Tobi's trials by hand on the three systems, the notarized Mac build, and the release itself.

## Risks

- **Following Proton's changes gets more laborious.** Today `refresh:proton` merges Proton's new code in almost by itself. After the rewrite there is nothing to merge: each change has to be read and carried over by hand. The script is kept as a watcher: every Rust file names the Proton file and commit it came from, and the script lists what changed since. This is the lasting price of the rewrite.
- **Proton's crates come without a promise.** Proton calls them "not intended or vetted for general usage outside Proton" and takes no contributions. Their versions get pinned, and ours is updated only after the comparisons pass.
- **Three web views instead of one Chromium.** Small differences in looks are likely, and the Linux one is the weakest.
- **Linux packages need WebKitGTK.** The .deb asks for it as a dependency. The AppImage has to bring it along and will shrink the least.
- **Linux tray.** Tauri reports no clicks on the icon there, so the menu is the only way in.
- **Invitation emails reach real people.** The library starts in test mode and emails nobody until it is told whom. During phase 2 only the two test accounts were allowed.

## What you should expect to gain

- Much smaller downloads on the Mac, probably 10 to 20 MB against 119 to 132 MB today, and a similar drop on Windows.
- Less memory in the background, because no browser runs while the window is closed.
- A simpler Windows build, and an ARM one within reach.

What it does not bring: faster syncing. That is limited by Proton's answers and by our own request budget.

## The ports, and 1.0.8

- **1.0.8 becomes the last Electron version.** After it, 1.0.x gets only fixes for real breakage.
- **Linux in 1.0.8 goes out as planned.** It is finished, and you checked it in the VM.
- **Windows: hold the installer back, and let 1.1.0 be the first Windows version.** Nobody uses the Windows app yet. Publishing it now means testing it by hand twice, and building an upgrade from one Windows installer to another for very few people. The code stays in 1.0.8; only the installer is not attached.
- **The Windows follow-ups move to 1.1.x:** ARM installer, signing, frameless window. The remaining "Calendar.app" wording gets fixed during the rewrite of the window.

## Decisions for you

| Question | My default |
|---|---|
| Windows installer in the 1.0.8 release? | No, first in 1.1.0. This reverses "Into 1.0.8" |
| Window in Rust already in 1.1.0? | Yes, since you said the entire app. Stopping after phase 4 would ship sooner, with today's JavaScript in the window |
| Where does the update key live? | Your Keychain, plus one backup that you keep |
| Live tests | As now: I run them, you solve a CAPTCHA when Proton asks |
