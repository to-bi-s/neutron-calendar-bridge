# Developing and releasing Neutron Calendar Bridge 1.x (Electron)

> These are the notes of the app before 2.0.0, kept with its code. Paths are relative to this folder, and the build, signing and release steps describe files that are no longer here: the whole of it is in the archive repository. For 2.0.0 see [docs/DEVELOPMENT.md](../docs/DEVELOPMENT.md).

Everything a contributor or maintainer needs that a user does not: how the app is built, tested, signed, released and translated, and how it is put together. The user side is in the [README](../README.md); what the app does in detail is in [BEHAVIOUR.md](../docs/BEHAVIOUR.md).

## If you have never built an app like this

You don't need to be a programmer to build or poke at this app, but a few words help when the instructions below say "Node", "npm" or "Electron":

- **Node.js** is a program that runs JavaScript outside a browser — the same language web pages use, but on your Mac as an ordinary program. This app is written in TypeScript (JavaScript with type annotations) and everything that builds, tests and packages it is a Node.js script. Get it from [nodejs.org](https://nodejs.org) (the "LTS" installer; version 22 or newer) or, if you use Homebrew, `brew install node`. Afterwards `node --version` in the Terminal prints the version.
- **npm** comes with Node.js. It downloads the open-source packages the app depends on (`npm install` reads `package.json`, fetches them into `node_modules/`) and runs the project's named commands (`npm run check`, `npm start`, … — the list is the `scripts` section of `package.json`).
- **Electron** is what turns a web-technology app into a Mac app: a window with Chromium inside for the interface (`src/renderer/`), and Node.js behind it for the real work (`src/main/`: talking to Proton, the local database, the CalDAV server). npm installs it like any other package.
- **The Xcode Command Line Tools** are Apple's compilers. Two small pieces of the app are not JavaScript — the encrypted database (SQLCipher) and the module that animates the menu-bar menu — and are compiled on your Mac during `npm install` and `npm run build`. `xcode-select --install` gets them (a few hundred MB, no Apple ID needed). Signing and notarizing a build for others (further down) is the one step that needs an Apple Developer account; running the app from source does not.
- **git** is how the source is fetched and how changes are tracked; it is part of the Command Line Tools.

With those four in place, the five commands under "Building from source" are all there is: clone, install, check, start. Everything the app does is in `src/` and `client/src/`, in files whose names say what they hold; the comments at the top of each file explain the rest.

## How it works

- `src/main/proton-adapter.ts` — wraps the library in `client/` (proton-calendar-client, the fork of Tactless Autist's library): sign-in (CAPTCHA via a window with Proton's own verification page, second factor, mailbox password), session handling, reading and writing events.
- `src/main/bridge-service.ts` — the sync engine: one per Proton account, reconciles Proton and the local copy in both directions, follows Proton's change feeds, runs the outbox for changes made while Proton could not be reached.
- `src/main/mirror-database.ts` — the local copy of calendars and events (SQLite, encrypted with SQLCipher; the key lives with the saved login).
- `src/main/caldav-server.ts` — an Express CalDAV server (PROPFIND/REPORT/sync-token, Apple's calendar-color namespace, free/busy and guest search for Calendar.app) bound to 127.0.0.1, Digest or Basic authentication with a generated password.
- `src/main/secret-store.ts` — the saved login, Proton's session, the CalDAV password and the key of the local copy, encrypted with a key in the macOS Keychain (Electron `safeStorage`).
- `src/main/private-log.ts` — quiet logs: titles, addresses and texts are left out of `bridge.log` unless "Detailed logging" is on.
- `src/main/updater.ts` — automatic updates from GitHub Releases (electron-updater).
- `src/renderer/` — the window (plain HTML/CSS/JS, no framework); `src/locales/` — the five translations.

The app identifies itself to Proton as `NeutronCalendarBridge/<version>` with Proton's generic app version `Other` — never as one of Proton's own apps. Proton answers such a sign-in with a CAPTCHA; the password is used for the SRP sign-in only and not kept.

## Building from source

You need macOS (or Linux, or Windows — see the two sections further down), Node.js 22 or newer, and the Xcode Command Line Tools (see above): the encrypted local copy (SQLCipher) is compiled during `npm install`, and `npm run build` compiles the small native module that turns the sync symbol in the menu-bar menu (`native/menu-spinner`, for Apple silicon and Intel in one fat binary). The library is an npm workspace in `client/`, so one install at the top covers both (the library's `prepare` script builds it):

```bash
git clone https://github.com/to-bi-s/neutron-calendar-bridge.git
cd neutron-calendar-bridge
npm install
npm run check        # library build + its offline tests, bridge tests, texts and catalogs, bridge build
npm start            # runs the bridge from the checkout
```

The lock file is committed; `npm ci` installs exactly those versions. `npm run check` is the gate before every change: it runs the library's build and offline tests, the bridge's tests (`npm test` alone runs just those), the texts-and-catalogs check (every text of the window and the code has its entry in the five language catalogs) and the bridge build, and stops at the first failure.

A packaged app:

```bash
npm run package:mac  # → release/: a DMG and a ZIP per architecture (arm64 and x64, from either kind of Mac), plus latest-mac.yml for the updater
```

Both package commands end with `npm rebuild @journeyapps/sqlcipher`: electron-builder compiles SQLCipher in `node_modules` once per architecture and leaves the last one (Intel) behind, which the tests on an Apple-silicon Mac could not load — the rebuild puts this Mac's build back. If `npm test` ever fails with "incompatible architecture", that command is the fix.

This build is not signed or notarized (unless a Developer ID certificate is in your Keychain, which electron-builder then uses). macOS therefore blocks the first start: right-click the app in Applications → **Open**, or allow it under System Settings → Privacy & Security after the first refusal. The app keeps its data in `~/Library/Application Support/neutron-calendar-bridge` and its log in `~/Library/Logs/neutron-calendar-bridge/bridge.log`.

### The macOS 26 app icon

`resources/icons/app-icon.icns` is the icon for macOS up to 15. macOS 26 wants an Icon Composer icon: `resources/icons/AppIcon.icon` compiled into `resources/icons/Assets.car` (`npm run icon:tahoe`, needs the full Xcode 26 selected with `xcode-select`). The compiled file is committed; the build's afterPack hook (`scripts/after-pack.cjs`) puts it into the app with `CFBundleIconName`.

## Signed builds

A build that opens on any Mac without a warning is signed with a Developer ID and notarized by Apple. It needs an Apple Developer Program membership and two things in your login Keychain, set up once:

1. **The certificate**: Xcode → Settings → Accounts → (your Apple ID) → Manage Certificates → **+** → **Developer ID Application**. `security find-identity -v -p codesigning` then lists "Developer ID Application: *Name* (*Team ID*)".
2. **Notarization credentials**: create an app-specific password at [account.apple.com](https://account.apple.com) (Sign-In and Security → App-Specific Passwords), then store it under a profile name (the command asks for the password; nothing is written to the repository):

   ```bash
   xcrun notarytool store-credentials neutron-notary --apple-id <your Apple ID> --team-id <Team ID>
   ```

Then:

```bash
npm run package:mac:release   # both architectures: signed, notarized and stapled apps and DMGs, checked as Gatekeeper checks them
npm run package:mac:quick     # for testing: this Mac's architecture only, the DMG only signed (one wait for Apple instead of two)
```

The app is signed with the hardened runtime and `resources/entitlements.mac.plist` (only what Electron's JavaScript engine needs; library validation stays on, since every native module is signed with the same certificate). `NEUTRON_NOTARY_PROFILE` picks another profile name. Notarization usually takes a few minutes per upload. Builds given to others go through the full release. CI builds stay unsigned.

## Linux builds (1.0.6)

```bash
npm run package:linux   # on Linux: release/<name>-<version>-<arch>.AppImage and .deb, x64 and arm64 (add --arm64 or --x64 after `electron-builder --linux` for one)
```

Both come from the same `package.json` (`build.linux`: AppImage and .deb, x64 and arm64, Office category, the maintainer, a description without Calendar.app). What differs from the Mac:

- **Build on Linux.** electron-builder packages the other architecture too, with a downloaded SQLCipher build; what was tried: arm64 on an arm64 VM (`npx electron-builder --linux --arm64 --publish never` after `npm run build`). An Apple-silicon Mac's Parallels VM is arm64; CI's `ubuntu-24.04` runners are x64, `ubuntu-24.04-arm` arm64.
- **The .deb on arm64 needs the system `fpm`**: electron-builder's bundled one is x86 only. `sudo apt install ruby ruby-dev rubygems build-essential && sudo gem install fpm --no-document`, then `USE_SYSTEM_FPM=true npm run package:linux`.
- **The launcher** (`scripts/after-pack.cjs`): the executable is a shell script in front of the real one (`neutron-calendar-bridge.bin`). Inside an AppImage it adds `--no-sandbox`: on Ubuntu 24.04 and later AppArmor keeps unprivileged user namespaces from the app and the SUID sandbox helper cannot be used from an AppImage mount, so Chromium aborted before the app showed anything. The .deb's install script sets the helper up, so the sandbox stays on there.
- **The icon** (1.0.7): `resources/icons/linux/` holds the launcher icon as PNGs (16 to 1024 px, named `<size>x<size>.png`; `build.linux.icon` points at the folder, so the .desktop entry, the AppImage and the dock get them, and the window carries the 256 px one). They are the macOS 26 icon as macOS renders it (the glass plate from `Assets.car`), drawn once on a Mac by `npm run icon:linux` from a built app (`release/mac-arm64/Neutron Calendar Bridge.app`, or a path as argument) through the system's icon service; re-run it after changing the icon and commit the PNGs.
- **The Intel (x64) build** (1.0.7) comes from GitHub Actions (`.github/workflows/linux.yml`, an x64 runner): started by hand (Actions → Linux → Run workflow on the branch) or by a `v*` tag, it runs `npm ci`, `npm run build` and `electron-builder --linux AppImage deb --x64` and keeps the AppImage, the .deb and `latest-linux.yml` as the artifact `linux-x64` for seven days — `gh run download <run id> --name linux-x64 --dir release/x64` fetches them for the Release. The ARM files come from the VM (above); the updater reads `latest-linux.yml` on x64 and `latest-linux-arm64.yml` on ARM, so both are attached.
- **No signing**: nothing to notarize; the files are attached to the GitHub Release as they are. electron-updater updates an AppImage from `latest-linux.yml` (the .deb is updated by hand).
- **Running the AppImage from a terminal**: `./neutron-calendar-bridge-<version>-<arch>.AppImage` (needs `libfuse2t64` on Ubuntu 24.04). The app's folder is `~/.config/neutron-calendar-bridge/` (logs in `logs/`).
- **Try it in a VM**: `systemd-run --user --unit=ncb <path to the AppImage>` starts it inside the desktop session from an SSH shell; `journalctl --user -u ncb` has its output. GNOME refuses screenshots over D-Bus; Print in the VM saves to `~/Pictures/Screenshots/`.

## Windows builds (1.0.8)

```powershell
npm ci --ignore-scripts --force  # the packages, nothing compiled yet (--force: SQLCipher's package names darwin and linux as its only systems)
node scripts/windows-sqlcipher.mjs   # OpenSSL into SQLCipher's module, the Electron download, the SQLCipher compile, the library's build
npm run check
npm run package:win              # on Windows: release/neutron-calendar-bridge-<version>-x64.exe (the installer), its .blockmap and latest.yml
```

`build.win` in `package.json`: an NSIS installer for x64 (one click, for the current user only — no administrator rights; the publisher it names is package.json's `author`; it puts the app into `%LOCALAPPDATA%\Programs\neutron-calendar-bridge`, a Start menu entry and a desktop shortcut), the icon `resources/icons/windows/app-icon.ico` (made from the Linux PNG set by `npm run icon:windows`, which needs Python with Pillow; commit the file), `artifactName` without spaces, `latest.yml` for the updater. What differs from the Mac and from Linux:

- **Build on Windows, with the Visual Studio build tools.** SQLCipher is compiled from source (`node-gyp`: Visual Studio 2022 Build Tools with the "Desktop development with C++" workload, and Python 3). The menu-spinner module is not built (a macOS menu; `scripts/build-native.mjs` says so and the sync symbol stays still).
- **SQLCipher needs OpenSSL.** `@journeyapps/sqlcipher` 6.0.0 does not support Windows: its package.json lists darwin and linux as the only systems (npm stops with EBADPLATFORM unless `--force` is given), and its build files expect OpenSSL's headers and import libraries inside the module, which the package does not ship. `scripts/windows-sqlcipher.mjs` copies them from an installed OpenSSL 3 (`OPENSSL_ROOT`, else `C:\Program Files\OpenSSL` — Shining Light's "Win64 OpenSSL v3", full, not Light), compiles the module, and puts `libcrypto-3-x64.dll` and `libssl-3-x64.dll` next to the compiled module, where Windows looks for them when it loads. electron-builder compiles the module once more for Electron (which empties `build/`), so `scripts/after-pack.cjs` copies the DLLs into the packaged app (`resources/app.asar.unpacked/…/sqlcipher/build/Release/`). After `npm run package:win` the checkout's module is Electron's build again without the DLLs; the package command ends by running the script again (`--no-rebuild`), which puts them back for `npm test`. OpenSSL is Apache-2.0: shipping its DLLs is fine.
- **The x64 build comes from GitHub Actions** (`.github/workflows/windows.yml`, a `windows-2022` runner — the newer image has only Visual Studio 2026, which node-gyp does not know yet — started by hand — Actions → Windows → Run workflow — or by a `v*` tag): `npm ci --ignore-scripts --force`, the OpenSSL script, `npm run check`, the window harness with `HARNESS_PLATFORM=win32`, the installer, then a first run of the unpacked app (30 seconds: it must stay up, write `bridge.log` with its start line and have a window; a screenshot of the runner's desktop is taken) and the artifacts `windows-x64` (installer, blockmap, `latest.yml`) and `windows-screenshots`, seven days. `gh run download <run id> --name windows-x64 --dir release/win` fetches the files for the Release. Nobody on the project has a Windows machine yet, so this job is the Windows build and its first smoke test (on 2026-11-09 it built the installer, passed the check and the harness, and the app came up with its window and its notification-area icon on the runner); trying the installed app by hand is still to be done (Parallels runs Windows 11 ARM on an Apple-silicon Mac, which runs the x64 installer through its emulation).
- **ARM64 is not built yet.** The installer is x64 only; an arm64 one needs an arm64 OpenSSL (`vcpkg install openssl:arm64-windows`, say, into `deps/OpenSSL-Win64-ARM`, which the build files already expect) and the ARM64 MSVC tools, and electron-builder would then put both into one `latest.yml` (the updater picks the file whose name has its architecture). Windows 11 on ARM runs the x64 app meanwhile.
- **No signing yet.** The installer and the app are unsigned: Windows SmartScreen says "Windows protected your PC" at the first start of the installer (More info → Run anyway). Signing needs a code-signing certificate (an OV certificate on a hardware token or in a cloud signing service, or an EV one, from a certificate authority — yearly, paid) and electron-builder's `win.signtoolOptions` or a `sign` hook calling `signtool`; Azure Trusted Signing is the cheaper way for an individual. electron-updater on Windows requires the update to be signed by the same publisher as the installed app once signing is on; while both are unsigned it updates as it is.
- **Where things are**: the app's folder is `%APPDATA%\neutron-calendar-bridge` (the saved login in `secrets.json`, encrypted with DPAPI — readable by this Windows user only), its log `%APPDATA%\neutron-calendar-bridge\logs\bridge.log`. "Open on startup" is an entry in the user's Run key (Settings → Apps → Startup lists it).

## Releasing

Two repositories: this public one (`main` = the published history, starting at 1.0.0) and a private one with the full history before 1.0.0. Work happens on the private `main`; a release carries the new commits to the public branch:

```bash
npm run package:mac:release                 # the release script lists the files to attach at the end
git checkout public
git cherry-pick <last published commit>..main
git push origin public:main
git tag -a v<version> -m "Neutron Calendar Bridge <version>" && git push origin v<version>
git checkout main && git push legacy main
```

Then on GitHub → Releases → Draft a new release: the tag, the version as title, the version's CHANGELOG section as body, and **every file the script listed** attached in the "Attach binaries" box: the two DMGs (what people download), the two ZIPs, their `.blockmap` files and `latest-mac.yml` (what the installed apps update from — a release without them is invisible to the updater). Asset names must not contain spaces (`package.json` → `build.mac.artifactName`; GitHub would rename them and the updater would not find them). The DMGs carry no version in their file name so that the README's download buttons can always point at `releases/latest/download/…`.

## The Rust rewrite (1.1.0, in work)

On the branch `rust`: the plan and what is done in [RUST-PLAN.md](../docs/RUST-PLAN.md), the code in `crates/`, the comparisons with the TypeScript library in `compare/` (its README lists the commands). It needs Rust ([rustup.rs](https://rustup.rs)) with `rustup component add clippy`. `npm run check` runs its linter and its tests too, where Rust is installed, the library's TypeScript suites with the Rust library doing the work (`node compare/suites.mjs`, about a minute), and the bridge tests with the Rust bridge (`node compare/bridge-tests.mjs`, half a minute). To try calendar apps against it: `crates/bridge/examples/trial.rs`, with a folder, a port and a Keychain name of its own. The window is `crates/ui` (Rust, compiled to WebAssembly, on today's `src/renderer/index.html` and styles); it needs `rustup target add wasm32-unknown-unknown` once, and the app's build script builds it (`crates/ui-build`; by hand: `cargo run -p neutron-ui-build -- target/window-new`). `npx electron compare/window.harness.js` walks today's window and the new one through the same states and clicks and compares markup, controls, calls and pictures (`--self`: today's against itself; `--shots <folder>`: the pictures). The Mac packages of the Rust app: `node scripts/rust-package.mjs --arch both` (needs `cargo install tauri-cli`, `rustup target add aarch64-apple-darwin x86_64-apple-darwin`, the Developer ID certificate, and the update key in the Keychain entry "Neutron Calendar Bridge update key"); the results are in `target/packages/`; `--notarize` only for builds that are given out. The Linux and Windows packages are built by the workflow "Rust packages" (`gh workflow run rust-packages.yml --ref rust`), which also tries them (`compare/packages/`); download them into `target/packages/` (`gh run download <run> --dir <folder>`, then move the files up) and run `node scripts/rust-release-files.mjs --sign`: it signs them with the update key and writes `latest.json` for everything in the folder. Run `rust-package.mjs` first: it empties the folder. The app itself (`crates/app`, Tauri): `node scripts/rust-app.mjs` builds it into `target/app/Neutron Calendar Bridge.app` and signs it (with the Developer ID when there is one: then the Keychain takes every build for the same app); started with `NEUTRON_PROFILE=dev` it keeps its data, logs and Keychain entry under `neutron-calendar-bridge-dev`, beside an installed app (put a free `caldavPort` into that folder's `config.json` first, or sign a test account in there with the trial example, which does it). `node compare/app.mjs` drives the app by script (build with `--trial` first): without an account on any system, with `--live` against the test account in the `dev` profile. On Linux and Windows the app is `cargo build -p neutron-app`; the window needs `libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev` on Linux and WebView2 on Windows. The live suite runs on it with `node compare/live-suite.mjs`. Every Rust file names the Proton code it follows and the commit of it ("Upstream").

## Continuous integration

GitHub Actions (`.github/workflows/`): **Rust** on a push to the branch `rust` — the Rust app built on Linux and Windows, started and driven by `compare/app.mjs`, and the crates' tests; **Check** on every push and pull request — `npm ci` and `npm run check` on Linux in two time zones (Europe/Amsterdam, Pacific/Auckland), plus the window harnesses in Electron under Xvfb (screenshots as an artifact); **macOS** weekly and when the native module, `package.json` or the lock change — the native module compiled with Xcode, `npm run check` on macOS, the unsigned DMGs for both architectures built and their bundles checked (identifier, version, native modules, the library's `dist/`), kept for three days; **Windows** (1.0.8) by hand or by a release tag — the installer, `npm run check` and a first run of the app on a Windows runner (see Windows builds), kept for seven days. Live tests (the library's scenarios and the bridge's two-account run against Proton test accounts) run on a Mac from sessions seeded by hand (`npm run seed:sessions`, which shows Proton's CAPTCHA once per account), not in Actions; see the [library's README](../client/README.md).

## Translations

Herbert's lines (1.0.6) are keys too: `scripts/extract-strings.mjs` walks `src/renderer/herbert/herbert-texts.js`, so a new line needs its five translations like any other text. `src/locales/herbert-keys.json` is the flat list of his lines (regenerated with `node prototypes/herbert/scripts/herbert-keys.mjs` and copied over; the Herbert test checks it matches). Keep translations short: the bubble is 200 px wide, and the English lines stay under 90 characters.

The app's own texts come in English, German, Dutch, French, Spanish and Italian. English is the source text; the other languages are catalogs in `src/locales/<code>.json` (English text → translation, `{name}` placeholders kept, plurals as `one|other`). A missing entry falls back to English. `npm run strings` collects the texts from the code and the window into `src/locales/keys.json` and reports what each catalog is missing; `npm run check` fails on a missing or mismatched entry; `npm run test:i18n` applies every catalog to the built window in Electron and reports anything that stayed English. The invitation emails are a separate matter: they use Proton's own translations in 34 languages, taken from Proton's open-source web app (Settings → Emails → Language of the emails). Developer statistics and the library's own error texts stay English.

## Developer options in the app

Settings → Developer Options (off by default; active only while "Enable developer options" is ticked):

- **Send invitation emails** (1.0.4: one switch): on = live, like Proton Calendar; off = dry run — nothing is sent and nothing changes in Proton, the emails that would have gone out are listed on the Overview and in `bridge.log`. While it is off, the Emails card in Settings says so. The old *test* mode (emails only to an allowlist, anything else refused) still exists for the live tests but is no longer in the window: `invitationEmailMode: "test"` and `invitationEmailAllowlist` in the account's `config.json`.
- Not in the window any more (1.0.4), still in the code: `applyEmailedAnswers: true` in the account's `config.json` makes the bridge read guests' emailed answers itself, as a safety net for the case that Proton does not record one; tested and not needed in practice (see [BEHAVIOUR.md](../docs/BEHAVIOUR.md#answers-from-guests-outside-proton)).
- **Detailed logging**: `bridge.log` with titles, addresses, subjects and email texts, for 24 hours or until switched off; "Delete the Logs" afterwards.
- Request statistics and the sync passes of the last hour.
