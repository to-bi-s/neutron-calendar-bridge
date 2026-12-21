import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import * as original from '../../src/main/i18n';
import { agree } from './agree';
import { callNow } from './rust';

// 2.0.0: Herbert's lines for his surroundings (flowers, feasts, the night sky) are new in the Rust window. The catalogs
// of 1.0.x do not have them, so they are left out when the two are compared; everything else has to be the same.
// (the tests run in typescript/: its own catalogs are in src/locales, the app's one folder up)
const lines = (file: string): string[] => JSON.parse(readFileSync(join(process.cwd(), file), 'utf8'));
const before = new Set(lines('src/locales/herbert-keys.json'));
const added = lines('../locales/herbert-keys.json').filter((line) => !before.has(line));
export const { APP_LANGUAGES, interpolate, pluralForm, setLocalesDir } = original;
export const setLanguage = (code: string) => { original.setLanguage(code); callNow(0, 'setLanguage', code); };
export const t = agree('t', original.t);
export const tn = agree('tn', original.tn);
export const languageForLocale = agree('languageForLocale', original.languageForLocale);
export const resolveLanguage = agree('resolveLanguage', original.resolveLanguage);
export const catalogFor = agree('catalogFor', original.catalogFor, { same: (catalog) => (Object.keys(catalog).length ? catalog : null), without: added });
