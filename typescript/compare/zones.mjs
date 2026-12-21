// Writes crates/proton-calendar/data/: the time zones as the library uses them (Proton's timezone-support data, packed as
// it ships them) and Proton's lists of accepted zones and of other names for them. Run again after a refresh of Proton's code.
//   node compare/zones.mjs
import { createRequire } from 'node:module';
import { writeFileSync } from 'node:fs';
import { build } from 'esbuild';
const require = createRequire(import.meta.url);
const data = require('../node_modules/@protontech/timezone-support/dist/data.js');
const out = new URL('../../crates/proton-calendar/data/', import.meta.url);
writeFileSync(new URL('zones.txt', out), [`# IANA ${data.version}, from @protontech/timezone-support ${require('../node_modules/@protontech/timezone-support/package.json').version}`, ...data.zones].join('\n') + '\n');
writeFileSync(new URL('zone-links.txt', out), data.links.join('\n') + '\n');
const { outputFiles } = await build({ entryPoints: [new URL('../client/vendor/@proton/shared/lib/date/timezoneDatabase.ts', import.meta.url).pathname], bundle: true, write: false, format: 'esm', platform: 'node' });
const db = await import(`data:text/javascript;base64,${Buffer.from(outputFiles[0].contents).toString('base64')}`);
writeFileSync(new URL('zone-names.json', out), JSON.stringify({ allowed: db.FALLBACK_ALLOWED_SUPPORTED_TIMEZONES_LIST, unsupported: db.unsupportedTimezoneLinks, manual: db.MANUAL_TIMEZONE_LINKS }, null, 1) + '\n');
console.log(data.zones.length, 'zones,', data.links.length, 'links,', db.FALLBACK_ALLOWED_SUPPORTED_TIMEZONES_LIST.length, 'accepted');
