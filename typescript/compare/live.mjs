// Both libraries on the same test accounts: the TypeScript one makes a few events, then both read everything, and every
// answer must be the same. Uses the live tests' seeded sessions, their lock, and saves renewed tokens as they do.
// No emails (no guests are invited). Prints no address, title, token or password.
//   node compare/live.mjs [organizer|protonGuest …]
import { spawn } from 'node:child_process';
import { closeSync, mkdirSync, openSync, readFileSync, renameSync, unlinkSync, writeFileSync, writeSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { isDeepStrictEqual } from 'node:util';

const ROOT = new URL('..', import.meta.url).pathname;
// (The Rust code and what it builds are one folder further up.)
const REPO = new URL('../..', import.meta.url).pathname;
const STATE = join(homedir(), '.cache', 'neutron-live-tests');
process.env.PROTON_CALENDAR_CLIENT_STATE_DIR = STATE;
const PATH = join(homedir(), 'github', '.neutron-test-accounts.json'), LOCK = join(STATE, 'live-test.lock');
const roles = process.argv.slice(2).length ? process.argv.slice(2) : ['organizer', 'protonGuest'];
mkdirSync(STATE, { recursive: true, mode: 0o700 });
try { const fd = openSync(LOCK, 'wx', 0o600); writeSync(fd, `${process.pid} ${Date.now()}\n`); closeSync(fd); } catch { console.error('A live test is running (or left its lock): one run at a time.'); process.exit(2); }

const secrets = [];
const clean = (text) => secrets.reduce((value, secret) => value.split(secret).join('<secret>'), String(text)).replace(/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/g, '‹addr›');
let failures = 0;
const check = (ok, label) => { console.log(`${ok ? 'ok  ' : 'FAIL'} ${clean(label)}`); if (!ok) failures += 1; };
const json = (value) => JSON.parse(JSON.stringify(value ?? null));
/** Where two values first differ: the path and the kinds of the values, not the values. */
const difference = (a, b, path = '') => {
    if (isDeepStrictEqual(a, b)) return null;
    if (a && b && typeof a === 'object' && typeof b === 'object') {
        for (const key of new Set([...Object.keys(a), ...Object.keys(b)])) { const found = difference(a[key], b[key], `${path}.${key}`); if (found) return found; }
    }
    const kind = (value) => (value === undefined ? 'missing' : value === null ? 'null' : typeof value === 'string' ? `text of ${value.length}` : typeof value === 'object' ? (Array.isArray(value) ? `list of ${value.length}` : 'object') : String(value));
    return `${path}: TypeScript ${kind(a)}, Rust ${kind(b)}`;
};
const same = (label, typescript, rust) => { const found = difference(json(typescript), json(rust)); check(!found, found ? `${label} — ${found}` : label); };

let accounts;
try { accounts = JSON.parse(readFileSync(PATH, 'utf8')); } catch { unlinkSync(LOCK); console.error('The accounts file cannot be read.'); process.exit(2); }
const note = (account) => { for (const value of [account.password, account.session?.UID, account.session?.AccessToken, account.session?.RefreshToken, account.session?.keyPassword]) if (value) secrets.push(String(value)); };
const save = (account, session) => {
    account.session = { UID: session.UID, AccessToken: session.AccessToken, RefreshToken: session.RefreshToken, ...((session.keyPassword || account.session.keyPassword) ? { keyPassword: session.keyPassword || account.session.keyPassword } : {}), ...((session.passwordMode || account.session.passwordMode) ? { passwordMode: session.passwordMode || account.session.passwordMode } : {}), savedAt: new Date().toISOString() };
    note(account);
    writeFileSync(`${PATH}.tmp`, `${JSON.stringify(accounts, null, 2)}\n`, { mode: 0o600 });
    renameSync(`${PATH}.tmp`, PATH);
};

/** The Rust library, as an object with the TypeScript library's names. */
const startRust = (account, onSession) => {
    const child = spawn(`${REPO}target/release/proton-calendar-live`, { stdio: ['pipe', 'pipe', 'pipe'] });
    createInterface({ input: child.stderr }).on('line', (line) => console.log(`     rust: ${clean(line)}`));
    const waiting = new Map();
    let last = 0;
    createInterface({ input: child.stdout }).on('line', (line) => {
        const { id, session, result, error } = JSON.parse(line);
        if (session) return onSession(session);
        const { resolve, reject } = waiting.get(id) ?? {};
        waiting.delete(id);
        error ? reject?.(Object.assign(new Error(error.message), error)) : resolve?.(result);
    });
    child.on('exit', () => { for (const { reject } of waiting.values()) reject(new Error('the Rust library ended')); });
    const call = (name, params = {}) => new Promise((resolve, reject) => { last += 1; waiting.set(last, { resolve, reject }); child.stdin.write(`${JSON.stringify({ id: last, call: name, with: params })}\n`); });
    return { call, connect: () => call('connect', { username: account.username, session: account.session, userAgent: 'NeutronCalendarBridge/2.0.0-dev (+https://github.com/to-bi-s/neutron-calendar-bridge)' }), end: () => child.stdin.end() };
};

const { createProtonCalendarAPI } = await import(`${ROOT}client/dist/index.mjs`);
const quietly = async (run) => { const { log } = console; console.log = () => undefined; try { return await run(); } finally { console.log = log; } };
const DAY = 86_400;
const compare = async (role) => {
    const account = accounts[role];
    if (!/test/i.test(account?.username ?? '') || !account.session) throw new Error(`${role}: not a seeded test account`);
    note(account);
    console.log(`--- ${role}`);
    let rust;
    const api = await quietly(() => createProtonCalendarAPI({ username: account.username, password: '', session: { ...account.session }, onSession: (session) => save(account, session) }));
    const made = [];
    let calendar;
    try {
        rust = startRust(account, (session) => { save(account, session); if (api.session) Object.assign(api.session, { AccessToken: session.AccessToken, RefreshToken: session.RefreshToken }); });
        await rust.connect();
        const calendars = await api.listCalendars();
        same(`${calendars.length} calendar(s)`, calendars, await rust.call('listCalendars'));
        same('addresses', api.listAddresses(), await rust.call('listAddresses'));
        const intake = await api.getInvitationIntake();
        same('invitation settings', intake, await rust.call('getInvitationIntake'));
        same('invitation language', await api.getProtonInviteLocale(), await rust.call('getProtonInviteLocale'));
        const contacts = await api.listContactEmails();
        same(`${contacts.length} contact address(es)`, contacts, await rust.call('listContactEmails'));
        calendar = calendars.find((entry) => entry.id === intake.defaultCalendarId && entry.writable) ?? calendars.find((entry) => entry.writable);

        const cursor = (await api.getCalendarChanges(calendar.id, null)).cursor;
        same('feed cursor', cursor, (await rust.call('getCalendarChanges', { calendarId: calendar.id, cursor: null })).cursor);
        const accountCursor = (await api.getAccountChanges(null)).cursor;

        const base = Math.floor(Date.now() / 1000 / DAY) * DAY + 7 * DAY;
        const event = (title, extra = {}) => ({ title: `[neutron-live] ${title}`, description: '', location: '', startTime: base + 36_000, endTime: base + 39_600, timezone: 'Europe/Amsterdam', isAllDay: false, ...extra });
        for (const data of [
            event('Vergleich 🦷', { description: 'Zeile 1\nZeile 2; mit, Zeichen und einer langen Zeile, die beim Schreiben umgebrochen werden muss – äöüß 🦄', location: 'Zürich, Hauptstraße 1' }),
            event('Ganztägig', { isAllDay: true, startTime: base, endTime: base + 2 * DAY, timezone: 'UTC' }),
            event('Mit Erinnerungen', { alarms: ['BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT45M\r\nEND:VALARM', 'BEGIN:VALARM\r\nACTION:EMAIL\r\nTRIGGER:-P1D\r\nEND:VALARM'] }),
            event('Ohne Erinnerung in Kalkutta', { alarms: [], timezone: 'Asia/Calcutta' }),
            // (No video link: Proton answers 500 for one without a real room, and keeps the event all the same.)
        ]) {
            const created = await api.createEventInCalendar(calendar.id, data);
            if (!created.id) console.log(`     not made: ${data.title}: ${clean(created.error)}`);
            made.push(created.id);
        }
        const z = (seconds) => new Date(seconds * 1000).toISOString().slice(0, 10).replaceAll('-', '');
        const uid = `compare-${Date.now()}@neutron.invalid`;
        const series = api.parseIcsToVevents(['BEGIN:VCALENDAR', 'VERSION:2.0', 'BEGIN:VEVENT', `UID:${uid}`, 'DTSTAMP:20260101T000000Z', `DTSTART;TZID=Europe/Amsterdam:${z(base)}T090000`, `DTEND;TZID=Europe/Amsterdam:${z(base)}T093000`, 'RRULE:FREQ=DAILY;COUNT=6', `EXDATE;TZID=Europe/Amsterdam:${z(base + DAY)}T090000`, 'SUMMARY:[neutron-live] Serie', 'END:VEVENT',
            'BEGIN:VEVENT', `UID:${uid}`, 'DTSTAMP:20260101T000000Z', `RECURRENCE-ID;TZID=Europe/Amsterdam:${z(base + 2 * DAY)}T090000`, `DTSTART;TZID=Europe/Amsterdam:${z(base + 2 * DAY)}T140000`, `DTEND;TZID=Europe/Amsterdam:${z(base + 2 * DAY)}T150000`, 'SUMMARY:[neutron-live] Serie (verschoben)', 'END:VEVENT', 'END:VCALENDAR', ''].join('\r\n'));
        const saved = await api.syncSeries({ calendarId: calendar.id, components: series.map((vevent) => ({ vevent })) });
        made.push(...(saved.eventIds ?? []));
        if (saved.eventIds?.length !== 2) console.log(`     the series: ${series.length} parts, ${saved.eventIds?.length} IDs, ${clean(saved.error)}`);
        check(made.filter(Boolean).length === 6, `six test events made (${made.filter(Boolean).length})${saved.error ? `: ${saved.error}` : ''}`);

        // The feed can move on between the two questions (Proton files the events a moment later): then both ask again.
        let changes, read;
        for (let turn = 0; turn < 3 && (!turn || changes.cursor !== read.cursor); turn += 1) {
            if (turn) await new Promise((resolve) => setTimeout(resolve, 3000));
            changes = await api.getCalendarChanges(calendar.id, cursor);
            read = await rust.call('getCalendarChanges', { calendarId: calendar.id, cursor });
        }
        same(`change feed: ${changes.changed.length} changed`, changes, read);
        same('account feed', await api.getAccountChanges(accountCursor), await rust.call('getAccountChanges', { cursor: accountCursor }));
        for (const entry of calendars) {
            const [start, end] = [base - 400 * DAY, base + 400 * DAY];
            const events = await api.listEvents(entry.id, new Date(start * 1000), new Date(end * 1000));
            const read = await rust.call('listEvents', { calendarId: entry.id, start, end });
            same(`calendar of type ${entry.type}: ${events.length} event(s) in 800 days, in every field`, events, read);
            if (entry.id === calendar.id) same('the series by its UID', await api.listEventsByUid(entry.id, uid), await rust.call('listEventsByUid', { calendarId: entry.id, uid }));
        }
        const other = accounts[role === 'organizer' ? 'protonGuest' : 'organizer'].username;
        same('busy times of the other account', await api.getBusySchedule(other, base, base + 7 * DAY, 'Europe/Amsterdam'), await rust.call('getBusySchedule', { email: other, start: base, end: base + 7 * DAY, timeZone: 'Europe/Amsterdam' }));
        console.log('     decrypted by Rust:', JSON.stringify(await rust.call('getDecryptStats')), 'requests:', (await rust.call('getRequestStats')).requests);
    } finally {
        // By title, so that nothing stays behind that Proton made without saying so.
        let removed = 0, left = 0;
        const ours = async () => (await api.listEvents(calendar.id, new Date(), new Date(Date.now() + 30 * DAY * 1000))).filter((event) => event.title.startsWith('[neutron-live]'));
        if (made.length) {
            for (const event of await ours()) if ((await api.deleteEventInCalendar(calendar.id, event.eventId).catch(() => null))?.success) removed += 1;
            api.invalidateEventCaches(calendar.id);
            left = (await ours()).length;
            check(left === 0, `${removed} test events removed, ${left} left`);
        }
        rust?.end();
    }
};
try {
    for (const role of roles) await compare(role);
} catch (error) {
    failures += 1;
    console.error('FAILED:', clean(error?.stack || error));
} finally {
    unlinkSync(LOCK);
}
console.log(failures ? `\n${failures} difference(s)` : '\nBoth libraries agree.');
process.exit(failures ? 1 : 0);
