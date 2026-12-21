#!/usr/bin/env node
/**
 * `npm run check`: everything that must pass before a commit, in one command.
 *
 * 1. The Rust code (crates/): its linter and its tests.
 * 2. The TypeScript library kept in typescript/client: its build and its own offline tests, and the type check of the
 *    old app's sources. They are the judge in step 3, so they have to be sound themselves.
 * 3. The comparisons: the TypeScript library's test suites with the Rust library doing the work
 *    (typescript/compare/suites.mjs), and the old bridge's tests with the Rust bridge (typescript/compare/bridge-tests.mjs).
 *
 * Steps 2 and 3 need `npm ci` in typescript/ once; `--rust-only` leaves them out.
 * Stops at the first failure and prints a summary with the time each step took. No network, no Proton account.
 */
import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const old = join(root, 'typescript');
const client = join(old, 'client');
const npm = process.platform === 'win32' ? 'npm.cmd' : 'npm';
const npx = process.platform === 'win32' ? 'npx.cmd' : 'npx';
/** Node runs a .cmd only through the shell (since 18.20 / 20.12). */
const shell = process.platform === 'win32';
const rustOnly = process.argv.includes('--rust-only');
if (!rustOnly && !existsSync(join(old, 'node_modules'))) {
    console.error('The comparisons need the packages in typescript/: run `npm ci` there once (or pass --rust-only to leave them out).');
    process.exit(1);
}
const judge = !rustOnly;
const clippy = spawnSync('cargo', ['clippy', '--version'], { stdio: 'ignore', cwd: root }).status === 0;

const steps = [
    { name: 'the list of third-party licences fits Cargo.lock', cwd: root, command: process.execPath, args: ['scripts/notices.mjs', '--check'] },
    ...(clippy
        ? [
              { name: 'rust: linter', cwd: root, command: 'cargo', args: ['clippy', '-q', '--workspace', '--all-targets', '--', '-D', 'warnings'] },
              { name: 'rust: linter (the app with its trial hook)', cwd: root, command: 'cargo', args: ['clippy', '-q', '-p', 'neutron-app', '--all-targets', '--features', 'trial', '--', '-D', 'warnings'] }
          ]
        : []),
    { name: 'rust: tests', cwd: root, command: 'cargo', args: ['test', '-q', '--workspace'] },
    ...(judge
        ? [
              { name: 'typescript: the library (build + offline tests)', cwd: client, command: npm, args: ['run', 'check'] },
              { name: 'typescript: type check', cwd: old, command: npx, args: ['tsc', '--noEmit', '-p', 'tsconfig.json'] },
              { name: "compare: the library's TypeScript suites on the Rust library", cwd: old, command: process.execPath, args: ['compare/suites.mjs', '--failed'] },
              { name: 'compare: the bridge tests on the Rust bridge', cwd: old, command: process.execPath, args: ['compare/bridge-tests.mjs'] }
          ]
        : [])
];

const results = [];
for (const step of steps) {
    const started = Date.now();
    console.log(`\n▶ ${step.name}`);
    const run = spawnSync(step.command, step.args, { cwd: step.cwd, stdio: 'inherit', shell });
    const seconds = ((Date.now() - started) / 1000).toFixed(1);
    const ok = run.status === 0;
    // Could not start at all (e.g. npm not found) or killed: say why.
    const why = run.error ? run.error.message : run.signal ? `stopped by ${run.signal}` : '';
    results.push({ name: step.name, ok, seconds, why });
    if (!ok) {
        break;
    }
}

console.log('\nSummary');
for (const { name, ok, seconds, why } of results) {
    console.log(`  ${ok ? 'ok  ' : 'FAIL'} ${name} (${seconds} s)${why ? ` — ${why}` : ''}`);
}
const skipped = steps.length - results.length;
if (skipped) {
    console.log(`  … ${skipped} step(s) not run`);
}
if (rustOnly) {
    console.log('  (the TypeScript library and the comparisons left out: --rust-only)');
}
const failed = results.some(({ ok }) => !ok);
console.log(failed ? '\nCheck FAILED.' : '\nAll checks passed.');
process.exitCode = failed ? 1 : 0;
