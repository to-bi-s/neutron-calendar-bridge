#!/usr/bin/env node
/**
 * The list of other people's licences that is part of the app (Info → Third-Party Licenses): every package the app is
 * built from, with its licence text. Their licences ask that the notice comes with every copy.
 *
 *   node scripts/notices.mjs           writes crates/app/notices/THIRD-PARTY-LICENSES.html
 *   node scripts/notices.mjs --check   says whether the list still fits Cargo.lock (no tool needed; in `npm run check`)
 *
 * Writing needs `cargo install cargo-about --locked --features cli` and the packages fetched (a build has done that).
 * cargo-about names each package's licence and finds its text (crates/app/notices/about.toml: which licences are
 * accepted, for which systems). Where a package ships no licence file that it recognises, it gives the licence's
 * standard text without the copyright line; for those, and for the libraries compiled in with a package (SQLCipher,
 * libtomcrypt, OpenSSL), the package's own licence files are added word for word.
 * The typeface that comes with the app (Inter, resources/fonts) is no package: its licence is added from its own file.
 */
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const folder = path.join(root, 'crates/app/notices');
const file = path.join(folder, 'THIRD-PARTY-LICENSES.html');

/** What the list was made for: every package from outside in Cargo.lock, by name and version. */
function dependencies() {
    const lock = readFileSync(path.join(root, 'Cargo.lock'), 'utf8');
    const packages = lock.split('[[package]]').slice(1).filter((entry) => /^source = /m.test(entry));
    const names = packages.map((entry) => `${/^name = "(.+)"/m.exec(entry)[1]} ${/^version = "(.+)"/m.exec(entry)[1]}`).sort();
    return createHash('sha256').update(names.join('\n')).digest('hex');
}
const mark = (hash) => `<!-- made by scripts/notices.mjs for the dependencies ${hash} -->`;

if (process.argv.includes('--check')) {
    const made = existsSync(file) ? readFileSync(file, 'utf8').split('\n', 1)[0] : '';
    if (made !== mark(dependencies())) {
        console.error('The list of third-party licences does not fit Cargo.lock any more: node scripts/notices.mjs');
        process.exit(1);
    }
    console.log('The list of third-party licences fits Cargo.lock.');
    process.exit(0);
}

const work = path.join(root, 'target/notices.json');
mkdirSync(path.dirname(work), { recursive: true });
const tool = spawnSync('cargo', ['about', 'generate', '-c', path.join(folder, 'about.toml'), '--workspace', '--locked', '--fail', '--format', 'json', '-o', work], { cwd: root, stdio: ['ignore', 'inherit', 'inherit'] });
if (tool.status !== 0) {
    console.error('cargo about failed (installed? cargo install cargo-about --locked --features cli). A licence it rejects has to be looked at, then accepted in crates/app/notices/about.toml.');
    process.exit(1);
}
const { licenses } = JSON.parse(readFileSync(work, 'utf8'));

const escaped = (text) => String(text).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
/** A licence's standard text with its blanks left open: the package brought no text the tool knew. */
const isTemplate = (text) => /<year>|<owner>|<copyright holders>/.test(text);
/** Compiled in with a package, under licences of their own. */
const BUNDLED = {
    'sqlcipher-src': ['sqlcipher/LICENSE-sqlcipher', 'sqlcipher/LICENSE-libtomcrypt'],
    'openssl-src': ['openssl/LICENSE.txt'],
};
/** A package's own licence files, read from where cargo unpacked it. */
function ownFiles(crate, named) {
    const dir = path.dirname(crate.manifest_path);
    const names = named || readdirSync(dir).filter((name) => /^(licen[sc]e|copying|notice|copyright)/i.test(name)).sort();
    return names
        .map((name) => ({ name, at: path.join(dir, name) }))
        .filter(({ at }) => existsSync(at) && statSync(at).isFile() && statSync(at).size < 200_000)
        .map(({ name, at }) => ({ name, text: readFileSync(at, 'utf8').replace(/\r\n/g, '\n').trimEnd() }));
}

const blocks = licenses
    .map((license) => ({ ...license, crates: license.used_by.map((use) => use.crate).sort((a, b) => `${a.name} ${a.version}`.localeCompare(`${b.name} ${b.version}`)) }))
    .sort((a, b) => a.name.localeCompare(b.name) || a.crates[0].name.localeCompare(b.crates[0].name) || a.text.localeCompare(b.text));
const link = (crate) => `<a href="${escaped(crate.repository || `https://crates.io/crates/${crate.name}`)}">${escaped(crate.name)} ${escaped(crate.version)}</a>`;

const parts = [];
const all = new Map();
let added = 0;
for (const block of blocks) {
    for (const crate of block.crates) all.set(`${crate.name} ${crate.version}`, crate);
    parts.push(`<section><h2>${escaped(block.name)}</h2><p>${block.crates.map(link).join(', ')}</p><pre>${escaped(block.text.trimEnd())}</pre>`);
    if (isTemplate(block.text)) {
        // (the same file once, for all the packages that carry it)
        const own = new Map();
        for (const crate of block.crates) for (const { name, text } of ownFiles(crate)) own.set(text, [...(own.get(text) || []), `${crate.name} ${crate.version} (${name})`]);
        for (const [text, from] of own) {
            parts.push(`<p>In its own words, ${escaped(from.join(', '))}:</p><pre>${escaped(text)}</pre>`);
            added += 1;
        }
    }
    parts.push('</section>');
}
const bundled = [];
for (const crate of [...all.values()].filter((entry) => BUNDLED[entry.name]).sort((a, b) => a.version.localeCompare(b.version)))
    for (const { name, text } of ownFiles(crate, BUNDLED[crate.name])) if (!bundled.some((entry) => entry.text === text)) bundled.push({ from: `${crate.name} (${name})`, text });
if (bundled.length !== Object.values(BUNDLED).flat().length) {
    console.error('A library compiled in with a package has moved its licence file: see BUNDLED in scripts/notices.mjs.');
    process.exit(1);
}

const page = `${mark(dependencies())}
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Neutron Calendar Bridge: Third-Party Licenses</title>
<style>
body { font: 15px/1.5 system-ui, sans-serif; max-width: 860px; margin: 2em auto; padding: 0 1em; }
h2 { margin-top: 2.5em; }
pre { white-space: pre-wrap; font-size: 12px; padding: 1em; border: 1px solid #8884; border-radius: 6px; }
@media (prefers-color-scheme: dark) { body { background: #15131c; color: #eee; } a { color: #a99bff; } }
</style>
</head>
<body>
<h1>Third-Party Licenses</h1>
<p>Neutron Calendar Bridge is free software under the GNU General Public License, version 3. It is built from the ${all.size} open-source packages below, each under its own license; this page comes with the app because those licenses ask for it. The packages for all systems are listed, so some are not in the copy you run.</p>
<p>The encrypted local copy of your calendars uses SQLCipher (with SQLite and libtomcrypt) and OpenSSL, compiled in with the packages sqlcipher-src and openssl-src. Their own licenses follow first.</p>
<section><h2>SQLCipher, libtomcrypt and OpenSSL</h2>
${bundled.map(({ from, text }) => `<p>${escaped(from)}:</p><pre>${escaped(text)}</pre>`).join('\n')}
</section>
<section><h2>Inter</h2>
<p>The windows are written in the typeface Inter, four weights of which come with the app (resources/fonts).</p>
<pre>${escaped(readFileSync(path.join(root, 'resources/fonts/OFL.txt'), 'utf8').trimEnd())}</pre>
</section>
${parts.join('\n')}
</body>
</html>
`;
writeFileSync(file, page);
console.log(`${path.relative(root, file)}: ${all.size} packages, ${blocks.length} licence texts, ${added} added from the packages' own files, ${Math.round(page.length / 1024)} KB`);
