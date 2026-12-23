#!/usr/bin/env node
/**
 * The app's packages for the Mac: per chip the app, signed with the Developer ID, and its DMG, and what the app's
 * updater reads (the app as .tar.gz, its signature, latest.json).
 *
 *   node scripts/rust-package.mjs [--arch arm64|x64|both] [--notarize]
 *
 * Needs: Rust with the targets (rustup target add aarch64-apple-darwin x86_64-apple-darwin wasm32-unknown-unknown),
 * `cargo install tauri-cli`, a "Developer ID Application" certificate in the login Keychain, and the update key in
 * the Keychain entry "Neutron Calendar Bridge update key". --notarize sends the app and the DMG to Apple (profile
 * NEUTRON_NOTARY_PROFILE, default "neutron-notary"): for builds that are given out. Nothing secret is printed.
 * The results are in target/packages/.
 */
import { spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const argument = (name) => (process.argv.includes(name) ? process.argv[process.argv.indexOf(name) + 1] : null);
/** The glass window's program as it is called inside the Mac's package (crates/app/src/glass.rs looks for it). */
const GLASS = 'Neutron Calendar Bridge';
const notarize = process.argv.includes('--notarize');
const profile = process.env.NEUTRON_NOTARY_PROFILE || 'neutron-notary';
const CHIPS = { arm64: 'aarch64-apple-darwin', x64: 'x86_64-apple-darwin' };
const wanted = argument('--arch') || (process.arch === 'arm64' ? 'arm64' : 'x64');
const chips = wanted === 'both' ? Object.keys(CHIPS) : [wanted];
const version = /^version = "([^"]+)"/m.exec(readFileSync(path.join(root, 'Cargo.toml'), 'utf8'))[1];
const NAME = 'neutron-calendar-bridge';
const APP = 'Neutron Calendar Bridge';

const fail = (message) => {
    console.error(`\n✗ ${message}`);
    process.exit(1);
};
const run = (command, args, options = {}) => {
    const result = spawnSync(command, args, { cwd: root, stdio: 'inherit', ...options });
    if (result.status !== 0) fail(`${command} ${args[0] ?? ''} failed (exit ${result.status})`);
};
const read = (command, args) => {
    const result = spawnSync(command, args, { cwd: root, encoding: 'utf8' });
    return result.status === 0 ? result.stdout.trim() : null;
};

if (process.platform !== 'darwin') fail('The Mac packages are made on a Mac.');
if (chips.some((chip) => !CHIPS[chip])) fail('--arch arm64, x64 or both');
const identity = /"(Developer ID Application: [^"]+)"/.exec(read('security', ['find-identity', '-v', '-p', 'codesigning']) ?? '')?.[1];
if (!identity) fail('No "Developer ID Application" certificate in the Keychain.');
const updateKey = read('security', ['find-generic-password', '-s', 'Neutron Calendar Bridge update key', '-a', 'tauri-updater', '-w']);
if (!updateKey) fail('The update key is not in the Keychain (entry "Neutron Calendar Bridge update key").');
if (notarize && spawnSync('xcrun', ['notarytool', 'history', '--keychain-profile', profile], { encoding: 'utf8' }).status !== 0) {
    fail(`No notarization profile "${profile}" in the Keychain (xcrun notarytool store-credentials ${profile} …).`);
}

const out = path.join(root, 'target/packages');
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
const built = [];
// (The packager looks for the window's folder before the build that fills it.)
mkdirSync(path.join(root, 'crates/app/web'), { recursive: true });

for (const chip of chips) {
    const triple = CHIPS[chip];
    console.log(`\n── ${chip} (${triple}) ──`);
    // The glass window's program (crates/glass), which the app starts from beside itself: built first, and handed
    // to the packager as a program that goes into the app with it (signed like the app; the packager wants the
    // file under the name of the chip it is for). Only here: an ordinary build of the app needs no glass program.
    run('cargo', ['build', '--release', '--target', triple, '-p', 'neutron-glass']);
    mkdirSync(path.join(root, 'crates/app/binaries'), { recursive: true });
    // (in the Mac's package it bears the app's name: the Dock names a program that has no package of its own by its
    // file, and "neutron-glass" stood under the app's icon there)
    copyFileSync(path.join(root, 'target', triple, 'release/neutron-glass'), path.join(root, 'crates/app/binaries', `${GLASS}-${triple}`));
    const car = path.join(root, 'resources/icons/Assets.car');
    const config = JSON.stringify({ bundle: { externalBin: [`binaries/${GLASS}`], macOS: { files: existsSync(car) ? { 'Resources/Assets.car': car } : {} } } });
    run('cargo', ['tauri', 'build', '--target', triple, '--bundles', 'app,dmg', '--config', config], {
        cwd: path.join(root, 'crates/app'),
        env: { ...process.env, APPLE_SIGNING_IDENTITY: identity, TAURI_SIGNING_PRIVATE_KEY: updateKey, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: '' }
    });
    const bundle = path.join(root, 'target', triple, 'release/bundle');
    const app = path.join(bundle, 'macos', `${APP}.app`);
    const dmgBuilt = readdirSync(path.join(bundle, 'dmg')).find((file) => file.endsWith('.dmg'));
    const dmg = path.join(out, `${NAME}-${chip}.dmg`);
    copyFileSync(path.join(bundle, 'dmg', dmgBuilt), dmg);
    if (notarize) {
        for (const [what, file] of [['the app', app], ['the DMG', dmg]]) {
            console.log(`Apple checks ${what} …`);
            const sent = what === 'the app' ? path.join(out, `notarize-${chip}.zip`) : file;
            if (what === 'the app') run('ditto', ['-c', '-k', '--sequesterRsrc', '--keepParent', app, sent]);
            run('xcrun', ['notarytool', 'submit', sent, '--keychain-profile', profile, '--wait']);
            run('xcrun', ['stapler', 'staple', file]);
            if (what === 'the app') rmSync(sent);
        }
    }
    // For the app's own updater: the app as .tar.gz with its signature (made again when the app was stapled).
    const tar = path.join(out, `${NAME}-${version}-${chip}.app.tar.gz`);
    if (notarize) {
        run('tar', ['-czf', tar, '-C', path.dirname(app), `${APP}.app`]);
        run('cargo', ['tauri', 'signer', 'sign', tar], { env: { ...process.env, TAURI_SIGNING_PRIVATE_KEY: updateKey, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: '' }, stdio: 'ignore' });
    } else {
        copyFileSync(path.join(bundle, 'macos', `${APP}.app.tar.gz`), tar);
        copyFileSync(path.join(bundle, 'macos', `${APP}.app.tar.gz.sig`), `${tar}.sig`);
    }
    if (!existsSync(path.join(app, 'Contents/MacOS', GLASS))) fail('The glass window\'s program is not in the app.');
    built.push({ chip, triple, app, dmg, tar });
}

// latest.json: what the app's updater asks for.
run(process.execPath, [path.join(root, 'scripts/rust-release-files.mjs'), out]);

// How Gatekeeper sees them.
for (const { chip, app } of built) {
    const verify = spawnSync('codesign', ['--verify', '--deep', '--strict', app], { encoding: 'utf8' });
    const gate = spawnSync('spctl', ['-a', '-vv', app], { encoding: 'utf8' });
    console.log(`\n${chip}: signature ${verify.status === 0 ? 'valid' : `NOT valid: ${verify.stderr.trim()}`}; Gatekeeper: ${(gate.stderr || gate.stdout).split('\n')[0].replace(/^.*: /, '')}${notarize ? '' : ' (not sent to Apple: a test build)'}`);
}
console.log(`\n${out}`);
for (const file of readdirSync(out).sort()) console.log(`  ${file}  ${(statSync(path.join(out, file)).size / 1e6).toFixed(1)} MB`);
