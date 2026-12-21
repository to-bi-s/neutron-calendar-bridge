// Writes what the invitation emails need in Proton's languages, from the TypeScript library's own tables and date-fns:
//   node compare/languages.mjs   → crates/proton-calendar/data/{email-texts,date-words}.json
// Run it after `npm run refresh:proton` (which renews client/src/invitation-locales.generated.ts).
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { build } from 'esbuild';
import { baseOptions } from '../client/scripts/esbuild-config.mjs';

const root = new URL('..', import.meta.url).pathname;
// (The Rust code and what it builds are one folder further up.)
const repo = new URL('../..', import.meta.url).pathname;
const bundle = `${repo}target/compare/languages.mjs`;
mkdirSync(`${repo}target/compare`, { recursive: true });
await build({ ...baseOptions, splitting: false, absWorkingDir: `${root}client`, outfile: bundle, logLevel: 'error', nodePaths: [`${root}node_modules`, `${root}client/node_modules`], banner: { js: "import { createRequire as __cr } from 'node:module'; const require = __cr(import.meta.url);" }, stdin: { resolveDir: `${root}client/src`, loader: 'ts', contents: `
export { DATE_FNS_LOCALE_LOADERS, INVITATION_LANGUAGES, INVITATION_TRANSLATIONS } from './invitation-locales.generated';
export * as locales from 'date-fns/locale';
export { default as formatUTC } from '@proton/shared/lib/date-fns-utc/format';` } });
const { INVITATION_LANGUAGES, INVITATION_TRANSLATIONS, locales, formatUTC } = await import(pathToFileURL(bundle));
const byCode = Object.fromEntries(Object.values(locales.default ?? locales).filter((locale) => locale?.code).map((locale) => [locale.code, locale]));
const find = (name) => { if (!byCode[name]) throw new Error(`no date-fns locale ${name}`); return byCode[name]; };
// the regions the TypeScript library looks in, in its order (the first that fits counts)
const regions = readFileSync(`${root}client/src/invitation-language.ts`, 'utf8').match(/DATE_FNS_REGION_LOCALES = new Set\(\[([^\]]*)\]/)[1].match(/'([^']+)'/g).map((name) => name.slice(1, -1));

const texts = { languages: INVITATION_LANGUAGES.map(({ code, name, dateFns, translated, of }) => ({ code, name, dates: dateFns, translated, of })), translations: {} };
for (const [code, { contexts }] of Object.entries(INVITATION_TRANSLATIONS)) {
    texts.translations[code] = Object.fromEntries(Object.entries(contexts).map(([context, strings]) => [context, Object.fromEntries(Object.entries(strings).filter(([id, [text]]) => id && text).map(([id, [text]]) => [id, text]))]));
}

// How each region writes dates …
const patterns = {}, tokens = new Set(['cccc', 'a']);
for (const name of regions) {
    const locale = find(name);
    const of = [locale.formatLong.date({ width: 'long' }), locale.formatLong.dateTime({ width: 'long' }), locale.formatLong.time({ width: 'short' })];
    patterns[name] = of;
    for (const pattern of of) for (const token of pattern.replace(/\{\{\w+\}\}/g, '').replace(/'(''|[^'])*'/g, '').match(/[a-zA-Z]o|([a-zA-Z])\1*/g) ?? []) tokens.add(token);
}
// … and each language's words for the parts that are not plain numbers.
const NUMBERS = new Set(['d', 'dd', 'M', 'MM', 'y', 'yyyy', 'H', 'HH', 'h', 'hh', 'mm']);
const at = (month, day, hour) => new Date(Date.UTC(2026, month, day, hour, 0));
const tableOf = (token, locale) => {
    const say = (date) => formatUTC(date, token, { locale });
    if (/^[ce]/i.test(token)) return Array.from({ length: 7 }, (_, weekday) => say(at(0, 4 + weekday, 12))); // Sunday first
    if (/^[ML]/.test(token)) return Array.from({ length: 12 }, (_, month) => say(at(month, 1, 12)));
    if (/^d/.test(token)) return Array.from({ length: 31 }, (_, day) => say(at(0, day + 1, 12)));
    if (/^[abBHhkK]/.test(token)) return Array.from({ length: 24 }, (_, hour) => say(at(0, 1, hour)));
    throw new Error(`a date part this script does not know: ${token}`);
};
const words = {};
for (const name of new Set(['en-US', ...texts.languages.map(({ dates }) => dates).filter(Boolean)])) words[name] = Object.fromEntries([...tokens].filter((token) => !NUMBERS.has(token)).map((token) => [token, tableOf(token, find(name))]));
const write = (file, value) => { writeFileSync(`${repo}crates/proton-calendar/data/${file}`, `${JSON.stringify(value, null, 1).replace(/\[\s+([^\[\]{}]*?)\s+\]/g, (_, list) => `[${list.replace(/\n\s*/g, ' ')}]`)}\n`); };
write('email-texts.json', texts);
write('date-words.json', { patterns, words });
console.log(`${texts.languages.length} languages, ${Object.keys(patterns).length} regions, parts: ${[...tokens].join(' ')}`);
process.exit(0);
