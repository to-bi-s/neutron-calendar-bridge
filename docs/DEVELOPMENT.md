# Developing and releasing Neutron Calendar Bridge

What a contributor or maintainer needs that a user does not: where things are, how the app is built, checked, packaged and translated. The user side is in the [README](../README.md); what the app does in detail is in [BEHAVIOUR.md](BEHAVIOUR.md); how the app came to be Rust is in [RUST-PLAN.md](RUST-PLAN.md).

From 2.0.0 the app is written in Rust. Up to 1.0.8 it was Electron and TypeScript; a part of that code is kept in `typescript/`, for tests only (its [README](../typescript/README.md) says what and why).

## Where things are

| Folder | What it is |
|---|---|
| `crates/proton-calendar` | The library: sign-in, sessions, keys, reading and writing events and invitations at Proton |
| `crates/bridge` | The bridge: one sync engine per account, the encrypted local copy (SQLCipher), the outbox, the CalDAV server, the settings, the texts |
| `crates/app` | The app around it (Tauri): window, menu-bar icon, menus, notifications, start with the system, updates |
| `crates/ui` | The window, compiled to WebAssembly; its page, styles and pictures are in `crates/ui/page` |
| `crates/ui-build` | Builds the window into a folder a web view can show; the app's build script calls it |
| `crates/glass` | The same window drawn by [rust-glass](https://github.com/MasterKPG/rust-glass) on the graphics card ("Liquid Glass"): a program of its own, `neutron-glass`, which the app starts from beside itself and talks with over standard input and output (`crates/app/src/glass.rs` has the words). So far the side panel with Herbert's card, Overview and a part of Settings. Herbert's card is his real drawing turned into glass at run time: `styles.rs` resolves his two style sheets the way a browser does (the part of CSS they use), `shapes.rs` reads the shapes with usvg, `aurora.rs` works out the dark page's night sky with its aurora (ten night skies and three day skies, one of each chosen; `neutron-glass --auroras <folder>` draws them all, `--picture … --aurora <number>` or `--light --day <number>` the window on one of them), `drops.rs` covers each shape with circles so close that their common outline is the shape's (glass has upright ovals and bars only), `herbert.rs` paints them, `mind.rs` gives him his mood, reactions, touches and speech from the simple window's own event code, and `world.rs` lets come by what the almanac says comes by (snow, bees, the hedgehog, the squirrel); `--picture … --visitors <seconds>` lets the world run before the picture; `--picture … --rehearse squirrel|hedgehog <seconds>` shows one of the two errands so many seconds in, without waiting for chance; `neutron-glass --card <year-month-day> <hour> <out.png> [--at <seconds>]` draws his card alone, at a moment of its movements; `--picture … --herbert <year-month-day> <hour> --time` says how long a frame takes. `NEUTRON_GLASS_FRAMES=1` makes the real window say on standard error how many frames it draws in each second (30 while he moves; more means something asks for frames it should not). `neutron-glass --picture <state.json> <out.png> [--page settings] [--dark\|--light] [--texts locales/de.json]` draws it without a window, for looking at it |
| `crates/live` | The library as a program that scripts can talk to: the live tests and comparisons use it |
| `locales/` | The five translations (`de`, `nl`, `fr`, `es`, `it`); English is the text in the code |
| `resources/icons` | The app's icons for the three systems |
| `resources/fonts` | Inter 4.001 in four weights as TrueType, for the glass window where the system's own typeface is not used (Linux, Windows; `NEUTRON_GLASS_FONT=inter` tries it on the Mac), with its licence (`OFL.txt`). The simple window has the same four as WOFF2 in `crates/ui/page/assets/fonts` (and the old window in `typescript/src/renderer/assets/fonts`, so that the comparison compares like with like). The licence is part of Info → Third-Party Licenses (`scripts/notices.mjs`) |
| `scripts/` | `check.mjs`, the Mac app for trying (`rust-app.mjs`), the packages (`rust-package.mjs`, `rust-release-files.mjs`), the list of third-party licences (`notices.mjs`), the icon tools |
| `checks/` | The app driven by script (`app.mjs`), and the Linux package trials (`packages/`) |
| `typescript/` | The old code that judges the new, and the comparisons (`typescript/compare`) |

Every Rust file names the code it follows ("Upstream"): a path in `typescript/` (`src/main/…`, `client/src/…`), or Proton's file and commit.

The app identifies itself to Proton as `NeutronCalendarBridge/<version>` with Proton's generic app version `Other`, never as one of Proton's own apps. Proton answers such a sign-in with a CAPTCHA; the password is used for the sign-in only and not kept.

## Building

Needs Rust ([rustup.rs](https://rustup.rs)) with `rustup target add wasm32-unknown-unknown` (the window) and `rustup component add clippy` (the check).

- **Mac:** `node scripts/rust-app.mjs` builds `target/app/Neutron Calendar Bridge.app` and signs it (with the Developer ID when there is one, so that the Keychain takes every build for the same app). Xcode's Command Line Tools are needed.
- **Linux:** `cargo build -p neutron-app`, after `sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev`.
- **Windows:** `cargo build -p neutron-app`; WebView2 is part of Windows 11 and of current Windows 10.

**Beside an installed app:** started with `NEUTRON_PROFILE=dev`, the app keeps its data, its logs and its password-store entry under `neutron-calendar-bridge-dev`. Put a free `caldavPort` into that folder's `config.json` first, or sign a test account in there with `crates/bridge/examples/trial.rs`, which does it. Without the variable the app uses the real folder of an installed app.

## Checking

`npm run check` at the top runs everything that must pass before a commit (`scripts/check.mjs`): that the list of third-party licences fits the dependencies, the Rust linter and tests, the TypeScript library's own build and tests, and the two comparisons that run the old tests on the Rust code (the library's suites, and the 283 bridge tests). It needs `npm ci` in `typescript/` once; `node scripts/check.mjs --rust-only` leaves the TypeScript side out.

Not part of it, because they need a display, a built app or Proton:

| Command | What it does |
|---|---|
| `node checks/app.mjs` | The app itself, driven by script: starts, shows its window, builds its menus, answers CalDAV, quits cleanly. Build with the hook first: `node scripts/rust-app.mjs --trial` on the Mac, `cargo build -p neutron-app --features trial` elsewhere |
| `node checks/app.mjs --live` | The same with the test account signed in to the profile `dev`, at the real Proton |
| `npx electron compare/window.harness.js` (in `typescript/`) | The Rust window beside the old one through the same 358 states and clicks: markup, controls, calls and a picture compared after each. The page tours run in a window 720 high, the flows in one 900 high, so that Herbert's card has its full room: in a short side panel the two windows size it differently on purpose. Build first: `cargo run -p neutron-ui-build -- target/window-new` |
| `cargo test -p neutron-ui herbert_through_the_year -- --ignored` | Writes `target/herbert-year/index.html` (Herbert on about a hundred days of the year with what his almanac gives him, the plants' years, the feasts, the night sky through the year, and every plant, flier, constellation and feast symbol by itself) and `sky.html` beside it (a day in June and one in December hour by hour, sunrises and sunsets, eclipses, planets, a shooting star) and `twilight.html` (the twilight step by step: the sun from 9° below the horizon to 10° above it, rising and setting, sixty cards) and `sides.html` (the beds at the sides, his pile, the cherry blossom and the mushrooms through the year, in the widest side panel). For looking at; open them in a browser. The comparison above runs without his surroundings (it sets `herbert-nature` to `off`: the old window has none); to see them in the real window: `HERBERT_NATURE=on HERBERT_DAY=2027-04-03T10 npx electron compare/window.harness.js --only "flows linux" --shots <folder> --all-shots` |
| the live comparisons (`typescript/compare/README.md`) | Test accounts at the real Proton; one run at a time, spaced out |

## Packages

- **Mac:** `node scripts/rust-package.mjs --arch both` makes, per chip, the signed app, its DMG and the app as `.tar.gz` with its signature, in `target/packages/`. It needs `cargo install tauri-cli`, `rustup target add aarch64-apple-darwin x86_64-apple-darwin`, the Developer ID certificate, and the update key in the Keychain entry "Neutron Calendar Bridge update key". `--notarize` sends the app and the DMG to Apple: only for builds that are given out. The glass window's program (`neutron-glass`) is built first and goes into the app beside the app's own program, signed with it (the packager's `externalBin`, given only here, so that an ordinary build of the app needs no glass program). In the Mac's package its file is called `Neutron Calendar Bridge`: it is a program of its own, and the Dock names a program without a package of its own by its file (the app looks for that name and for `neutron-glass`: `crates/app/src/glass.rs`). In the app that `scripts/rust-app.mjs` puts together for trying, the app's own program has that name, and the glass program keeps its own.
- **Linux and Windows:** the workflow "Rust packages" builds the AppImage and the .deb for both chips (on Ubuntu 22.04, the oldest system they are for) and the Windows installer for both chips (arm64 since 2.0.0, on GitHub's `windows-11-arm`), and tries them (`checks/packages/`). The glass window's program goes into each of them: it is built first, copied to `crates/app/binaries/neutron-glass-<the system's name>` and handed to the packager with `crates/app/packaging/with-glass.json` (the packager's `externalBin`; the .deb then also asks for `libxkbcommon-x11-0` and `libx11-xcb1` and recommends Vulkan with a driver, `libvulkan1` and `mesa-vulkan-drivers`). It lands beside the app's program: `/usr/bin/neutron-glass`, `usr/bin/` in the AppImage, `neutron-glass.exe` in the installed folder. The trials check that it is there, and one of them lets it draw Herbert's card with the processor in a graphics card's place (told, not required). Where the glass cannot be drawn the app opens its simple window: no Vulkan or DirectX 12, no display, a program that draws nothing within twenty seconds or breaks down, and also where only the processor would draw (llvmpipe, lavapipe, Microsoft's Basic Render Driver, as in many virtual machines): there the glass program says so and ends, unless `NEUTRON_GLASS_SOFTWARE=1` is set. What the glass program says on its error output goes into `bridge.log` as `[glass] …`. It runs on a push that changes the packaging. The .deb asks the system for everything it needs; the AppImage brings its web view but not the graphics libraries of a desktop (libEGL, libGL, libGLESv2), which a bare server lacks and the trial therefore installs. Download its artifacts into `target/packages/` (`gh run download <run> --dir <folder>`, then move the files up).
- **The update feed:** `node scripts/rust-release-files.mjs --sign` signs the Linux and Windows packages with the update key and writes `latest.json` for everything in the folder. The key is only in the Mac's Keychain, never on GitHub; without it no installed app can be updated, so a backup of it is kept elsewhere. Run `rust-package.mjs` first: it empties the folder.

The app asks `https://github.com/to-bi-s/neutron-calendar-bridge/releases/latest/download/latest.json` a minute after starting and then daily, and takes only updates signed with the update key (its public half is in `crates/app/tauri.conf.json`). Release asset names must not contain spaces.

## Releasing

Tobi decides when, and every push goes through his confirmation. Work happens on the main branch of the public repository, `to-bi-s/neutron-calendar-bridge` (remote `origin`), commit by commit, also between releases: what is on `main` is the next version in the making, and the newest release is what people install. The private repository `neutron-calendar-bridge-legacy` (remote `legacy`) is the archive of what came before and is not worked in: the Electron versions, and the history of the Rust rewrite up to 21 December 2026, which came here as one commit.

1. **Before anything is built:** go through what is still open and decide what goes in. The version stands in `Cargo.toml` (the workspace's) and in the top `package.json`; `CHANGELOG.md` gets its `## <version> (<why>)` section, written for the user and ending with an "Updating:" line. The app shows the changelog on its Info page, so the packages are built after the texts are final. `npm run check`, commit.
2. **Push `main` to `origin`** and wait for Check and Rust. Start the packages for this commit when the push did not: `gh workflow run rust-packages.yml --repo to-bi-s/neutron-calendar-bridge --ref main`. All of its jobs must be green, the trials included.
3. **The Mac packages:** `node scripts/rust-package.mjs --arch both --notarize`. It empties `target/packages/` and leaves there, per chip, the DMG and the app as `.tar.gz` with its signature.
4. **The Linux and Windows packages:** `gh run download <run> --repo to-bi-s/neutron-calendar-bridge --dir target/packages/ci`, move the six files up into `target/packages/` and remove `ci`. Then `node scripts/rust-release-files.mjs --sign`: it signs them with the update key and writes `latest.json` for all three systems.
5. **Try the packages by hand** on the three systems: install, sign in, a calendar app connected, an event each way, quit. An update can be tried against a folder of packages served from somewhere else (`--base <address>` writes that address into `latest.json`).
6. **The tag:** tag the commit the packages were built from `v<version>` and push the tag.
7. **The GitHub Release** for the tag, with every file of `target/packages/` except the `.sig` files (their contents are in `latest.json`): two DMGs, two `.app.tar.gz`, two AppImages, two .deb, the two Windows installers and `latest.json`. Eleven files. The installed apps ask for `latest.json` of the newest release and fetch their package from the address in it, so a release without one of them leaves that system without the update. The README's download buttons point at the two DMGs by name.
8. **Afterwards:** an installed app of the version before finds the update (Info → Check for Updates) and installs it.

### The Mac app icon

`resources/icons/app-icon.icns` is the icon for macOS up to 15. macOS 26 wants an Icon Composer icon: `resources/icons/AppIcon.icon` compiled into `resources/icons/Assets.car` (`node scripts/compile-tahoe-icon.mjs`, needs the full Xcode 26 selected with `xcode-select`). The compiled file is committed, and the packaging puts it into the app. The Linux icons (`resources/icons/linux/`) are that icon as macOS draws it, made once on a Mac by `node scripts/render-linux-icon.mjs <built app>`; the Windows one by `python3 scripts/make-windows-icon.py`. The symbols of the menu-bar menu are in `resources/icons/menu/`: the connection symbol in its four colours is drawn by `python3 scripts/make-status-symbols.py`, and the folders `spinner*` hold the twelve frames of the turning sync symbol.

## Third-party licences

The app is built from some 630 open-source packages under MIT, Apache, BSD and similar licences, which ask that their notice comes with every copy. The list is part of the program: `crates/app/notices/THIRD-PARTY-LICENSES.html` is compiled in, and Info → Third-Party Licenses writes it out and opens it in the browser. `node scripts/notices.mjs` makes it with `cargo about` (`cargo install cargo-about --locked --features cli`) from `crates/app/notices/about.toml`, which names the licences that are accepted, all of them usable in a GPL-3.0 app; a dependency under any other licence stops the script until someone has looked at it. The libraries compiled in with a package (SQLCipher, libtomcrypt, OpenSSL) are added with their own licence files. `npm run check` fails when `Cargo.lock` has changed since the list was made: run the script again and commit the list with the lock file. Not covered: the system libraries an AppImage carries (the web view, GTK), which come with their own notices in the system they were taken from.

## Translations

The app's texts come in English, German, Dutch, French, Spanish and Italian. English is the source text and stands in the code (`t!("…")`, `tn!("one", "other")`); the other languages are catalogs in `locales/<code>.json` (English text → translation, `{name}` placeholders kept, plurals as `one|other`). A missing entry would fall back to English, and `cargo test` fails on one: a new text needs its five translations. Herbert's lines are keys too, and `locales/herbert-keys.json` is the flat list of them, checked by a test.

The invitation emails are a separate matter: they use Proton's own translations in 34 languages (`crates/proton-calendar/data/`, written by `typescript/compare/languages.mjs` from Proton's code). Developer statistics and the library's own error texts stay English.

## Developer options in the app

Settings → Developer Options (off by default; active only while "Enable developer options" is ticked):

- **Send invitation emails**: on = live, like Proton Calendar; off = dry run: nothing is sent and nothing changes in Proton, and the emails that would have gone out are listed on the Overview and in `bridge.log`. The *test* mode (emails only to an allowlist, anything else refused) exists for the live tests and is not in the window: `invitationEmailMode: "test"` and `invitationEmailAllowlist` in the account's `config.json`.
- **Detailed logging**: `bridge.log` with titles, addresses, subjects and email texts, for 24 hours or until switched off; "Delete the Logs" afterwards.
- Request statistics and the sync passes of the last hour.

## Continuous integration

GitHub Actions (`.github/workflows/`):

- **Check**, on every push and pull request: `npm run check` on Linux in two time zones (Europe/Amsterdam, Pacific/Auckland), and the window comparison in Electron under Xvfb (its pictures are an artifact).
- **Rust**, on a push to `main` that changes the app: the app built on Linux and Windows, driven by `checks/app.mjs`, and the crates' tests.
- **Rust packages**, on a push that changes the packaging, or by hand: see Packages.

Live tests never run in CI: they need the test accounts.
