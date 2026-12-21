// Runs the TypeScript library's offline test suites, unchanged, with the Rust library doing the work:
//   node compare/suites.mjs [suite …] [--failed] [--compare]
// --failed shows only what went wrong. --compare also runs the suites with the TypeScript library, and compares what both
// wrote to Proton, request by request: a suite does not look at every field.
// How: compare/suite-api.ts takes the place of the library's API class.
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import { resolve } from 'node:path';
import { build } from 'esbuild';
import { baseOptions } from '../client/scripts/esbuild-config.mjs';

const root = new URL('..', import.meta.url).pathname;
// (The Rust code and what it builds are one folder further up.)
const repo = new URL('../..', import.meta.url).pathname;
const SUITES = ['series-roundtrip', 'participants', 'invitations', 'organizer', 'organizer-series', 'emailed-answers', 'calendar-emails', 'reminders', 'busy', 'video-links', 'zones', 'calendar-colours'];
/** Made for this comparison: what they print has to be the same with both libraries. */
const OWN = ['recipients'];
// The others test what has a form of its own in Rust: session, sign-in, change-feed and app-identity are in
// client/tests.rs and control.rs, invitation-language in the recorded "email-texts"; state-files is the app's.
const named = process.argv.slice(2).filter((name) => !name.startsWith('--'));
const only = process.argv.includes('--failed'), compare = process.argv.includes('--compare');
const cargo = spawnSync('cargo', ['build', '-p', 'proton-calendar-live', '--bin', 'proton-calendar-suites', '--features', 'suites', '--target-dir', `${repo}target/suites`], { cwd: repo, stdio: ['ignore', 'inherit', 'inherit'] });
if (cargo.status !== 0) process.exit(cargo.status ?? 1);
mkdirSync(`${repo}target/compare/suites`, { recursive: true });
const PURE = ['reminders', 'busy', 'video-links', 'zones'];
const rustInstead = {
    name: 'rust-instead',
    setup(build) {
        build.onResolve({ filter: /\.ts\?original$/ }, ({ path, resolveDir }) => ({ path: resolve(resolveDir, path.replace('?original', '')) }));
        build.onResolve({ filter: /^\.\.\/(client\/)?src\/.*\.ts$/ }, ({ path, importer }) => {
            if (!/-test\.ts$/.test(importer)) return null;
            if (path.endsWith('/proton-calendar-api.ts')) return { path: `${root}compare/suite-api.ts` };
            return PURE.some((name) => path.endsWith(`/${name}.ts`)) ? { path: `${root}compare/suite-functions.ts` } : null;
        });
    },
};
/** A request without what differs from run to run: keys, encrypted parts, times, IDs made here. */
const shape = (value, name = '') => {
    if (Array.isArray(value)) return value.map((item) => shape(item, name));
    if (value && typeof value === 'object') return Object.fromEntries(Object.entries(value).sort(([a], [b]) => (a < b ? -1 : 1)).map(([key, item]) => [key, shape(item, key)]));
    if (name === 'UpdateTime' && value > 1.7e9) return '‹now›';
    if (typeof value !== 'string') return value;
    if (/^BEGIN:V/.test(value)) return value.replace(/^DTSTAMP:.*$/gm, 'DTSTAMP:‹now›').replace(/^UID:[A-Za-z0-9_-]{20,}@proton\.me/gm, 'UID:‹new›').split('\r\n').sort().join('\r\n');
    if (/^-----BEGIN PGP/.test(value)) return value.split('\n')[0];
    return value.length >= 40 && /^[A-Za-z0-9+/=_-]+$/.test(value) ? '‹data›' : value;
};
// (on a Mac, Rust asks the system for the region; the TypeScript library in Node.js goes by LC_ALL)
const run = async (outfile, program, trace) => {
    rmSync(trace, { force: true });
    const child = spawn(process.execPath, [outfile], { stdio: ['ignore', 'pipe', 'pipe'], env: { ...process.env, LC_ALL: 'en_GB.UTF-8', RUST_SUITES: program, SUITE_TRACE: compare ? trace : '' } });
    let text = '';
    for (const stream of [child.stdout, child.stderr]) stream.on('data', (data) => { text += data; });
    const timer = setTimeout(() => child.kill(), 300_000);
    const code = await new Promise((done) => child.on('exit', (status) => done(status ?? 1)));
    clearTimeout(timer);
    return { text, code, writes: existsSync(trace) ? readFileSync(trace, 'utf8').trim().split('\n').filter(Boolean).map((line) => shape(JSON.parse(line))) : [] };
};
/** Where two requests first differ. */
const difference = (a, b, path = '') => {
    if (JSON.stringify(a) === JSON.stringify(b)) return null;
    if (a && b && typeof a === 'object' && typeof b === 'object') {
        for (const key of new Set([...Object.keys(a), ...Object.keys(b)])) { const found = difference(a[key], b[key], `${path}.${key}`); if (found) return found; }
    }
    return `${path}:\n     TypeScript ${JSON.stringify(a)}\n     Rust       ${JSON.stringify(b)}`;
};
let failed = 0;
for (const suite of named.length ? named : [...SUITES, ...OWN]) {
    const own = OWN.includes(suite);
    const outfile = `${repo}target/compare/suites/${suite}.mjs`;
    await build({ ...baseOptions, plugins: [rustInstead, ...(baseOptions.plugins ?? [])], splitting: false, absWorkingDir: `${root}client`, entryPoints: [own ? `${root}compare/${suite}-test.ts` : `${root}client/scripts/${suite}-test.ts`], outfile, logLevel: 'error', nodePaths: [`${root}node_modules`, `${root}client/node_modules`], banner: { js: "import { createRequire as __cr } from 'node:module'; const require = __cr(import.meta.url);" } });
    const { text, code, writes } = await run(outfile, `${repo}target/suites/debug/proton-calendar-suites`, `${outfile}.rust`);
    const lines = text.split('\n');
    const count = (start) => lines.filter((line) => line.startsWith(start)).length;
    const shown = own && code === 0 ? [] : only ? lines.filter((line) => !line.startsWith('ok  ') && line.trim()) : lines;
    if (!only || code !== 0) console.log(shown.join('\n'));
    console.log(`== ${suite}: ${code === 0 ? 'passed' : 'FAILED'} (${count('ok  ')} ok, ${count('FAIL')} failed, exit ${code})`);
    if (code !== 0) failed += 1;
    if (own) {
        const cases = (output) => output.split('\n').filter((line) => line.startsWith('case '));
        const [rust, typescript] = [cases(text), cases((await run(outfile, '', `${outfile}.typescript`)).text)];
        const different = typescript.flatMap((line, at) => (line === rust[at] ? [] : [`   TypeScript ${line}\n   Rust       ${rust[at]}`]));
        console.log(`   ${typescript.length} cases, ${different.length} different`);
        for (const line of different.slice(0, 12)) console.log(line);
        if (different.length || !typescript.length) failed += 1;
    }
    if (own || !compare || !writes.length) continue;
    const typescript = await run(outfile, '', `${outfile}.typescript`);
    const found = [...Array(Math.max(writes.length, typescript.writes.length)).keys()].map((index) => [index, difference(typescript.writes[index], writes[index])]).filter(([, different]) => different);
    console.log(`   writes: TypeScript ${typescript.writes.length}, Rust ${writes.length}, ${found.length} different`);
    for (const [index, different] of found.slice(0, 8)) console.log(`   ${index + 1}. ${writes[index]?.method ?? '—'} ${writes[index]?.endpoint ?? ''}${different}`.slice(0, 1500));
    if (found.length) failed += 1;
}
process.exit(failed ? 1 : 0);
