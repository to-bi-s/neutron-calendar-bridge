#!/usr/bin/env node
/**
 * `latest.json` for a folder of the app's packages: what the app's updater asks for.
 *
 *   node scripts/rust-release-files.mjs [folder] [--sign] [--base <address>]
 *
 * The folder (default target/packages) holds what `scripts/rust-package.mjs` made on the Mac and what CI built for
 * Linux and Windows (the workflow "Rust packages"; `gh run download <run> --dir target/packages` and move the files
 * up), under the names the release carries:
 *
 *   neutron-calendar-bridge-<version>-<arm64|x64>.app.tar.gz (+ .sig), neutron-calendar-bridge-<arm64|x64>.dmg
 *   neutron-calendar-bridge-<version>-<x86_64|arm64>.AppImage, …-<amd64|arm64>.deb, …-<x64|arm64>.exe
 *
 * --sign signs the Linux and Windows packages with the update key from the Mac's Keychain (entry "Neutron Calendar
 * Bridge update key"): CI has no key, so that it stays off GitHub. `latest.json` lists only files with a signature
 * beside them. --base is where the files will lie (default: the GitHub Release of this version). Nothing secret is
 * printed.
 */
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const option = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : null);
const version = /^version = "([^"]+)"/m.exec(readFileSync(path.join(root, 'Cargo.toml'), 'utf8'))[1];
const base = (option('--base') || `https://github.com/to-bi-s/neutron-calendar-bridge/releases/download/v${version}`).replace(/\/$/, '');
const folder = path.resolve(args.find((arg, index) => !arg.startsWith('--') && args[index - 1] !== '--base') || path.join(root, 'target/packages'));
const NAME = 'neutron-calendar-bridge';
const fail = (message) => {
    console.error(`\n✗ ${message}`);
    process.exit(1);
};
if (!existsSync(folder)) fail(`No folder ${folder}`);

const here = (name) => (existsSync(path.join(folder, name)) ? name : null);
const now = new Date().toISOString();
const written = [];

// For the app's own updater. The key says which system, chip and kind of package asks; the plain key is what a
// package of unknown kind asks for.
const UPDATES = [
    [`${NAME}-${version}-arm64.app.tar.gz`, ['darwin-aarch64']],
    [`${NAME}-${version}-x64.app.tar.gz`, ['darwin-x86_64']],
    [`${NAME}-${version}-x86_64.AppImage`, ['linux-x86_64', 'linux-x86_64-appimage']],
    [`${NAME}-${version}-amd64.deb`, ['linux-x86_64-deb']],
    [`${NAME}-${version}-arm64.AppImage`, ['linux-aarch64', 'linux-aarch64-appimage']],
    [`${NAME}-${version}-arm64.deb`, ['linux-aarch64-deb']],
    [`${NAME}-${version}-x64.exe`, ['windows-x86_64', 'windows-x86_64-nsis']],
    [`${NAME}-${version}-arm64.exe`, ['windows-aarch64', 'windows-aarch64-nsis']]
];

if (args.includes('--sign')) {
    if (process.platform !== 'darwin') fail('--sign reads the update key from the Mac Keychain.');
    const found = spawnSync('security', ['find-generic-password', '-s', 'Neutron Calendar Bridge update key', '-a', 'tauri-updater', '-w'], { encoding: 'utf8' });
    if (found.status !== 0) fail('The update key is not in the Keychain (entry "Neutron Calendar Bridge update key").');
    for (const [name] of UPDATES) {
        // (The Mac files were signed when they were built.)
        if (!here(name) || name.endsWith('.app.tar.gz')) continue;
        const signed = spawnSync('cargo', ['tauri', 'signer', 'sign', path.join(folder, name)], {
            cwd: root,
            env: { ...process.env, TAURI_SIGNING_PRIVATE_KEY: found.stdout.trim(), TAURI_SIGNING_PRIVATE_KEY_PASSWORD: '' },
            stdio: 'ignore'
        });
        if (signed.status !== 0 || !here(`${name}.sig`)) fail(`Could not sign ${name}`);
        console.log(`signed  ${name}`);
    }
}

const platforms = {};
const unsigned = [];
for (const [name, keys] of UPDATES) {
    if (!here(name)) continue;
    if (!here(`${name}.sig`)) {
        unsigned.push(name);
        continue;
    }
    for (const key of keys) platforms[key] = { signature: readFileSync(path.join(folder, `${name}.sig`), 'utf8'), url: `${base}/${name}` };
}
if (Object.keys(platforms).length) {
    writeFileSync(path.join(folder, 'latest.json'), `${JSON.stringify({ version, pub_date: now, platforms }, null, 2)}\n`);
    written.push(`latest.json (${Object.keys(platforms).join(', ')})`);
}

if (!written.length && !unsigned.length) fail(`No packages of ${version} in ${folder}`);
if (written.length) console.log(`\nIn ${folder}:`);
for (const line of written) console.log(`  ${line}`);
if (unsigned.length) console.log(`\nNot in latest.json, because not signed with the update key yet (--sign, on the Mac):\n  ${unsigned.join('\n  ')}`);
