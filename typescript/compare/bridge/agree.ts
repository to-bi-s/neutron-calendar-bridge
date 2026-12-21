import assert from 'node:assert/strict';
import { callApart, callNow } from './rust';

/** As JSON. */
export const plain = (value: any) => (value === undefined ? null : JSON.parse(JSON.stringify(value)));
/** What is absent, undefined or null is the same. */
const bare = (value: any): any => {
    if (Array.isArray(value)) return value.map(bare);
    return value && typeof value === 'object' ? Object.fromEntries(Object.entries(value).filter(([, item]) => item !== null).map(([key, item]) => [key, bare(item)])) : value;
};

/** "Now" in a calendar text (DTSTAMP) may fall into the next second in the other language: within two seconds it is the same moment. */
const STAMP = /^DTSTAMP:(\d{4})(\d\d)(\d\d)T(\d\d)(\d\d)(\d\d)Z/gm;
const sameMoment = (ours: any, theirs: any) => {
    if (typeof ours !== 'string' || typeof theirs !== 'string') return ours;
    const stamps = theirs.match(STAMP) ?? [];
    const at = (text: string) => [...text.matchAll(STAMP)].map((found) => Date.UTC(+found[1], +found[2] - 1, +found[3], +found[4], +found[5], +found[6]));
    const [mine, other] = [at(ours), at(theirs)];
    if (mine.length !== other.length || mine.some((time, index) => Math.abs(time - other[index]) > 2000)) return ours;
    let index = 0;
    return ours.replace(STAMP, () => stamps[index++]);
};

const outcome = (run: () => any) => {
    try { return { value: run() }; } catch (error: any) { return { error }; }
};

/**
 * A pure function of the TypeScript bridge that has to come to the same as Rust's, whatever the test looks at itself.
 * `without`: fields that may differ (the time it was made); `send`: what Rust gets, when not the same arguments; `same`: what is compared of the TypeScript result.
 */
export const agree = <T extends (...args: any[]) => any>(name: string, original: T, { send = (...args: any[]) => args as any[], same = (value: any) => value, without = [], apart = false }: { send?: (...args: any[]) => any[]; same?: (value: any) => any; without?: string[]; apart?: boolean } = {}): T =>
    ((...args: any[]) => {
        const typescript = outcome(() => original(...args));
        const rust = outcome(() => (apart ? callApart : callNow.bind(null, 0) as any)(name, ...send(...args).map(plain)));
        if (typescript.error) {
            assert.ok(rust.error, `${name}: TypeScript refuses this (${typescript.error.message}), Rust does not`);
            throw typescript.error;
        }
        if (rust.error) throw rust.error;
        const [ours, theirs] = [bare(plain(rust.value)), bare(plain(same(typescript.value)))];
        for (const name of without) for (const side of [ours, theirs]) if (side) delete side[name];
        assert.deepEqual(sameMoment(ours, theirs), theirs, `${name}: Rust comes to something else than TypeScript`);
        return typescript.value;
    }) as T;
