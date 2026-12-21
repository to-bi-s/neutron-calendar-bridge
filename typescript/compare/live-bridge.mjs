// The live run for two accounts (tests/live/accounts.live.ts: real Proton, test accounts only) with the Rust bridge:
//   node compare/live-bridge.mjs [file in tests/live …]
// The same rules: seeded sessions, one run at a time. Addresses are left out of what it prints.
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { build } from 'esbuild';

const root = new URL('..', import.meta.url).pathname;
// (The Rust code and what it builds are one folder further up.)
const repo = new URL('../..', import.meta.url).pathname;
const cargo = spawnSync('cargo', ['build', '-q', '-p', 'neutron-bridge', '--bin', 'bridge-suites', '--features', 'suites', '--target-dir', `${repo}target/suites`], { cwd: repo, stdio: 'inherit' });
if (cargo.status !== 0) process.exit(cargo.status ?? 1);
const file = process.argv[2] ?? `${root}tests/live/accounts.live.ts`;
// (Inside typescript/: the bundle finds the installed packages from where it lies.)
mkdirSync(`${root}.built/live`, { recursive: true });
const outfile = `${root}.built/live/run.cjs`;
const standIns = {
    name: 'rust-instead',
    setup(build) {
        build.onResolve({ filter: /^\.\.\/(\.\.\/)?src\/main\/[a-z0-9-]+$/ }, ({ path, importer }) => {
            const stand = `${root}compare/bridge/${path.split('/').pop()}.ts`;
            return !importer.startsWith(`${root}compare/bridge/`) && existsSync(stand) ? { path: stand } : null;
        });
        build.onLoad({ filter: /accounts\.live\.ts$/ }, ({ path }) => {
            const text = readFileSync(path, 'utf8');
            // Should it fail half-way, the newest sessions are kept all the same (each renewal uses up the one before).
            const kept = text.replace('    } finally {\n        await server.stop()', "    } finally {\n        for (const [at, role] of [[0, 'organizer'], [1, 'protonGuest']] as const) if (manager.list()[at]) await keep(manager.list()[at], role).catch(() => undefined);\n        await server.stop()");
            if (kept === text) throw new Error('the live run has changed: see live-bridge.mjs');
            return { contents: kept, loader: 'ts' };
        });
    },
};
await build({ entryPoints: [file], outfile, bundle: true, platform: 'node', format: 'cjs', target: 'node22', packages: 'external', plugins: [standIns], logLevel: 'error', define: { __dirname: JSON.stringify(`${root}tests`) } });
const child = spawn(process.execPath, [outfile], { cwd: root, stdio: ['ignore', 'pipe', 'pipe'], env: { ...process.env, BRIDGE_LIVE: '1', RUST_BRIDGE: `${repo}target/suites/debug/bridge-suites`, NEUTRON_TEST_ACCOUNTS: process.env.NEUTRON_TEST_ACCOUNTS ?? `${homedir()}/github/.neutron-test-accounts.json` } });
for (const stream of [child.stdout, child.stderr]) {
    let rest = '';
    stream.setEncoding('utf8').on('data', (data) => {
        const lines = (rest + data).split('\n');
        rest = lines.pop();
        // eslint-disable-next-line no-control-regex
        for (const line of lines) console.log(line.replace(/\u0001[^\u0001\u0002]*\u0002/g, '‹private›').replace(/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[a-z]{2,}/g, '‹addr›'));
    });
}
child.on('exit', (code) => process.exit(code ?? 1));
