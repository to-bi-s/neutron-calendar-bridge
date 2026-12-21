// The library's live suite (client/scripts/live-test.mjs: real Proton, test accounts only) with the Rust library:
//   node compare/live-suite.mjs [scenario …] [--keep | --cleanup]
// The same rules: seeded sessions, one run at a time, emails only between the test accounts.
import { spawnSync } from 'node:child_process';

const root = new URL('..', import.meta.url).pathname;
// (The Rust code and what it builds are one folder further up.)
const repo = new URL('../..', import.meta.url).pathname;
const cargo = spawnSync('cargo', ['build', '-q', '--release', '-p', 'proton-calendar-live'], { cwd: repo, stdio: 'inherit' });
if (cargo.status !== 0) process.exit(cargo.status ?? 1);
const { status } = spawnSync(process.execPath, [`${root}client/scripts/live-test.mjs`, ...process.argv.slice(2)], { stdio: 'inherit', env: { ...process.env, NEUTRON_LIBRARY: `${root}compare/rust-library.mjs` } });
process.exit(status ?? 1);
