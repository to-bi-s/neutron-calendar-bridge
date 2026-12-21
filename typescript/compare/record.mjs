// Records what today's TypeScript library does, for the Rust library to match (docs/RUST-PLAN.md, "How we know it is right").
//   node compare/record.mjs            the cases kept in the repository (crates/proton-calendar/tests/recorded/)
//   node compare/record.mjs --events   the encrypted events among them (with new made-up keys: only when they change)
//   node compare/record.mjs 20000 dir  many more random cases, into another folder (RECORDED=dir cargo test recorded)
// The random cases come from a fixed seed, so a run gives the same files as long as the library does the same.
import { mkdirSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { build } from 'esbuild';
import { baseOptions } from '../client/scripts/esbuild-config.mjs';

const root = new URL('..', import.meta.url).pathname;
// (The Rust code and what it builds are one folder further up.)
const repo = new URL('../..', import.meta.url).pathname;
const many = Number(process.argv[2]) || 0;
const out = process.argv[3] ? resolve(process.argv[3]) : `${repo}crates/proton-calendar/tests/recorded`;
const bundle = `${repo}target/compare/cases.mjs`;
mkdirSync(out, { recursive: true });
await build({ ...baseOptions, splitting: false, absWorkingDir: `${root}client`, entryPoints: [`${root}compare/cases.ts`], outfile: bundle, logLevel: 'error', nodePaths: [`${root}node_modules`, `${root}client/node_modules`], banner: { js: "import { createRequire as __cr } from 'node:module'; const require = __cr(import.meta.url);" } });
const quiet = { error: console.error, warn: console.warn, log: console.log };
console.error = console.warn = () => undefined;
const { record, recordEvents } = await import(pathToFileURL(bundle));
const files = process.argv[2] === '--events' ? await recordEvents() : await record(many);
Object.assign(console, quiet);
for (const [name, cases] of Object.entries(files)) {
    if (!Array.isArray(cases)) {
        writeFileSync(`${out}/${name}.json`, `${JSON.stringify(cases, null, 1)}\n`);
        continue;
    }
    writeFileSync(`${out}/${name}.json`, `[\n${cases.map((entry) => JSON.stringify(entry)).join(',\n')}\n]\n`);
    console.log(`${name}: ${cases.length} cases`);
}
process.exit(0);
