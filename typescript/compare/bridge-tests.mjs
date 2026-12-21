// Runs the TypeScript bridge's tests (tests/*.test.ts), unchanged, with the Rust bridge doing the work:
//   node compare/bridge-tests.mjs [file …] [--only <words in a test's name>] [--verbose]
// How: the files in compare/bridge take the place of those in src/main.
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync, readFileSync } from 'node:fs';
import { availableParallelism } from 'node:os';
import { build } from 'esbuild';
import { ADAPTED, LEFT_OUT } from './bridge/adapted.mjs';

const root = new URL('..', import.meta.url).pathname;
// (The Rust code and what it builds are one folder further up.)
const repo = new URL('../..', import.meta.url).pathname;
const args = process.argv.slice(2);
const verbose = args.includes('--verbose');
const only = args.includes('--only') ? args[args.indexOf('--only') + 1] : null;
const named = args.filter((name, at) => !name.startsWith('--') && args[at - 1] !== '--only');
const cargo = spawnSync('cargo', ['build', '-p', 'neutron-bridge', '--bin', 'bridge-suites', '--features', 'suites', '--target-dir', `${repo}target/suites`], { cwd: repo, stdio: ['ignore', 'inherit', 'inherit'] });
if (cargo.status !== 0) process.exit(cargo.status ?? 1);
// (Inside typescript/, not in the build folder further up: the bundles find the installed packages from where they lie.)
const out = `${root}.built/bridge`;
mkdirSync(out, { recursive: true });
const standIns = {
    name: 'rust-instead',
    setup(build) {
        build.onResolve({ filter: /^\.\.\/src\/main\/[a-z0-9-]+$/ }, ({ path, importer }) => {
            const file = `${root}compare/bridge/${path.split('/').pop()}.ts`;
            return importer.startsWith(`${root}tests/`) && existsSync(file) ? { path: file } : null;
        });
        build.onLoad({ filter: /\/tests\/[a-z0-9-]+\.test\.ts$/ }, ({ path }) => {
            const file = path.split('/').pop().replace('.test.ts', '');
            let contents = readFileSync(path, 'utf8');
            for (const [of, words, instead] of ADAPTED.filter(([of]) => of === file)) {
                const changed = contents.replace(words, () => instead);
                if (changed === contents) throw new Error(`${of}: these words are not in the test any more: ${words}`);
                contents = changed;
            }
            for (const [, name] of LEFT_OUT.filter(([of]) => of === file)) {
                const changed = contents.replace(`test('${name}`, () => `test.skip('${name}`);
                if (changed === contents) throw new Error(`${file}: there is no test "${name}"`);
                contents = changed;
            }
            return { contents, loader: 'ts' };
        });
    },
};
/** Tests of our own, for what the others cannot see in Rust. */
const OWN = { 'own.test.ts': `${root}compare/bridge/own.test.ts`, 'caldav.test.ts': `${root}compare/caldav.ts` };
const files = (named.length ? named.map((name) => `${name}.test.ts`) : [...Object.keys(OWN), ...readdirSync(`${root}tests`).filter((name) => name.endsWith('.test.ts'))]).sort();
const run = async (file) => {
    const outfile = `${out}/${file.replace('.ts', '.cjs')}`;
    const entry = OWN[file] ?? `${root}tests/${file}`;
    await build({ entryPoints: [entry], outfile, bundle: true, platform: 'node', format: 'cjs', target: 'node22', sourcemap: 'inline', packages: 'external', plugins: [standIns], logLevel: 'error', define: { __dirname: JSON.stringify(`${root}tests`) } });
    const child = spawn(process.execPath, ['--enable-source-maps', '--test-reporter=tap', ...(only ? [`--test-name-pattern=${only}`] : []), outfile], { cwd: root, stdio: ['ignore', 'pipe', 'pipe'], env: { ...process.env, RUST_BRIDGE: `${repo}target/suites/debug/bridge-suites`, LC_ALL: 'en_GB.UTF-8' } });
    let text = '';
    for (const stream of [child.stdout, child.stderr]) stream.on('data', (data) => { text += data; });
    const timer = setTimeout(() => child.kill('SIGKILL'), 60_000);
    const code = await new Promise((done) => child.on('exit', (status) => done(status)));
    clearTimeout(timer);
    const count = (what) => Number(text.match(new RegExp(`^# ${what} (\\d+)`, 'm'))?.[1] ?? 0);
    return { file, text, code, pass: count('pass'), fail: count('fail'), skipped: count('skipped') };
};
/** What went wrong, without the whole output. */
const reasons = (text) => {
    const lines = [];
    let left = 0;
    for (const line of text.split('\n')) {
        if (/^not ok/.test(line)) { lines.push(line); left = 60; continue; }
        if (/^# replaced|^# # |panicked/.test(line)) { lines.push(line); continue; }
        if (left <= 0) continue;
        left -= 1;
        if (/^ {2}stack/.test(line)) { left = 8; continue; }
        if (/^ {2}\.\.\./.test(line)) { left = 0; continue; }
        if (/^ {2}(duration_ms|type|failureType|code|name|operator):|^ {2}(---|location)|node:internal|compare\/bridge|^$/.test(line)) continue;
        lines.push(line.length > 400 ? `${line.slice(0, 400)} …` : line);
    }
    return lines;
};
let [pass, fail, broken, skipped] = [0, 0, 0, 0];
const queue = [...files];
await Promise.all(Array.from({ length: Math.min(6, availableParallelism()) }, async () => {
    for (let file = queue.shift(); file; file = queue.shift()) {
        const result = await run(file);
        pass += result.pass;
        fail += result.fail;
        skipped += result.skipped;
        if (result.code !== 0 && !result.fail) broken += 1;
        console.log(`== ${file}: ${result.pass} passed, ${result.fail} failed${result.code === null ? ', stopped after a minute' : result.code && !result.fail ? `, ended with ${result.code}` : ''}`);
        const shown = verbose ? result.text.split('\n') : reasons(result.text);
        if (shown.length) console.log(shown.join('\n'));
        if (result.code !== 0 && !result.fail && !verbose) console.log(result.text.split('\n').slice(-25).join('\n'));
    }
}));
console.log(`\n${pass} passed, ${fail} failed, ${skipped} left out${broken ? `, ${broken} file(s) ended early` : ''}`);
process.exit(fail || broken ? 1 : 0);
