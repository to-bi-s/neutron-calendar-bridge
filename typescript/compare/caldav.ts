/**
 * Both bridges with the same made-up Proton behind them, both CalDAV servers asked the same: rows, answers, status codes
 * and headers have to be the same. Run by compare/bridge-tests.mjs.
 */
import './bridge/electron';
import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtempSync, rmSync } from 'node:fs';
import { request as http } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { BridgeService as TypeScriptBridge } from '../src/main/bridge-service';
import { CalDAVServer as TypeScriptServer } from '../src/main/caldav-server';
import { BridgeService as RustBridge } from './bridge/bridge-service';
import { CalDAVServer as RustServer } from './bridge/caldav-server';

const TZ = 'Europe/Amsterdam';
const USER = 'neutron-calendar-bridge';
const day = Math.floor(Date.now() / 86_400_000) * 86_400 + 5 * 86_400;
const wall = (seconds: number, extra: any = {}) => {
    const date = new Date(seconds * 1000);
    return { value: { year: date.getUTCFullYear(), month: date.getUTCMonth() + 1, day: date.getUTCDate(), hours: date.getUTCHours(), minutes: date.getUTCMinutes(), seconds: 0, isUTC: false, ...extra }, parameters: { tzid: TZ } };
};
const date = (seconds: number) => { const { value: { year, month, day: of } } = wall(seconds); return { value: { year, month, day: of }, parameters: { type: 'date' } }; };
const event = (eventId: string, uid: string, title: string, vevent: any, extra: any = {}) => ({
    calendarId: 'private', eventId, uid, title, description: '', location: '', startTimestamp: day + 8 * 3600, endTimestamp: day + 9 * 3600, timezone: TZ, isAllDay: false, modifiedTimestamp: 1_790_000_000, contentHash: 'x', raw: {}, ...extra,
    decrypted: { vevent: { component: 'vevent', uid: { value: uid }, summary: { value: title }, dtstart: wall(day + 10 * 3600), dtend: wall(day + 11 * 3600), ...vevent }, reminders: { hasDefaults: false, alarms: [] }, ...extra.decrypted },
});
const person = (email: string, cn: string, partstat?: string) => ({ value: `mailto:${email}`, parameters: { cn, ...(partstat ? { partstat, rsvp: 'TRUE', role: 'REQ-PARTICIPANT' } : {}) } });
const remote = (title = 'Dentist') => [
    event('ev-1', 'one@proton.me', title, {}, { description: 'Line one\nLine, two; three \\ four', location: 'Straße 5 <b>"x"</b> & more' }),
    event('ev-2', 'a b/c+d@proton.me', 'UID with odd signs ✓', {}),
    event('ev-3', 'allday@proton.me', 'Holiday', { dtstart: date(day), dtend: date(day + 86_400) }, { isAllDay: true, startTimestamp: day, endTimestamp: day + 86_400 }),
    event('ev-4', 'alarm@proton.me', 'With alarms', {}, { decrypted: { reminders: { hasDefaults: false, alarms: ['BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT15M\r\nDESCRIPTION:x\r\nEND:VALARM'] } } }),
    event('ev-5', 'series@proton.me', 'Weekly', { rrule: { value: { freq: 'WEEKLY', byday: ['MO', 'TH'] } }, exdate: [wall(day + 8 * 86_400 + 10 * 3600)] }, { raw: { RRule: 'FREQ=WEEKLY;BYDAY=MO,TH' } }),
    event('ev-6', 'series@proton.me', 'Weekly, later', { 'recurrence-id': wall(day + 7 * 86_400 + 10 * 3600), dtstart: wall(day + 7 * 86_400 + 15 * 3600), dtend: wall(day + 7 * 86_400 + 16 * 3600) }, { raw: { RecurrenceID: day + 7 * 86_400 + 8 * 3600 }, startTimestamp: day + 7 * 86_400 + 13 * 3600, endTimestamp: day + 7 * 86_400 + 14 * 3600 }),
    event('ev-7', 'meeting@uni.nl', 'Meeting; with, guests', { organizer: person('dean@uni.nl', 'The Dean'), attendee: [person('tobi@proton.me', 'Tobi', 'NEEDS-ACTION'), person('anna@example.org', 'Vries, Anna de', 'ACCEPTED')], sequence: { value: 2 } }, { decrypted: { participation: { isOrganizer: false, isAttendee: true, selfEmail: 'tobi@proton.me', selfAttendeeIndex: 0 } } }),
    event('ev-8', 'video@proton.me', 'Call', {}, { location: 'https://meet.proton.me/join/id-R4W0NWGAPM#pwd-abc', decrypted: { conference: { provider: 2, id: 'R4W0NWGAPM', url: 'https://meet.proton.me/join/id-R4W0NWGAPM#pwd-abc', host: 'tobi@proton.me' } } }),
];

const calendars = [
    { id: 'private', name: 'Tobi & "Family" <1>', color: '#6d4aff', description: 'Mine & yours', visible: true, writable: true, type: 0, owned: true },
    { id: 'work', name: 'Work', color: '#10b981', description: '', visible: true, writable: true, type: 0, owned: false },
    { id: 'nl', name: 'Feestdagen', color: '#f59e0b', description: '', visible: true, writable: false, readOnlyReason: 'holidays calendar', type: 2 },
    { id: 'off', name: 'Unticked', color: '#dc3f63', description: '', visible: true, writable: true, type: 0, owned: true },
];

interface Side { service: any; server: any; port: number; calls: any[]; state: { events: any[] }; password: string; close: () => Promise<void> }

const side = async (Bridge: any, Server: any, port: number): Promise<Side> => {
    const dir = mkdtempSync(join(tmpdir(), 'neutron-caldav-'));
    const service = new Bridge(dir) as any;
    await service.mirrorDatabase.initialize();
    const calls: any[] = [];
    const state = { events: remote() };
    const wrote = (name: string, result: any) => async (...args: any[]) => { calls.push([name, ...args]); return result; };
    service.protonAdapter = {
        isSignedIn: () => true, getSignedInUsername: () => 'tobi@proton.me', supportsSeriesSync: () => true, supportsInvitations: () => true, supportsOrganizing: () => true, supportsOrganizingSeries: () => true,
        supportsReminders: () => true, supportsCalendarManagement: () => true, supportsAvailability: async () => true, supportsVideoLinks: () => false,
        listAddresses: () => [{ email: 'tobi@proton.me', displayName: 'Tobi <T>', active: true, order: 1 }, { email: 'alias@pm.me', displayName: '', active: true, order: 2 }],
        listCalendars: async () => calendars, listEvents: async (id: string) => (id === 'private' ? state.events : []),
        listEventsByUid: async (_id: string, uid: string) => state.events.filter((item) => item.uid === uid),
        listContactEmails: async () => [{ email: 'anna@example.org', name: 'Anna de Vries', contactId: '1' }, { email: 'bob@example.org', name: '', contactId: '2' }, { email: 'mueller@example.org', name: 'Jörg Müller', contactId: '3' }],
        getBusySchedule: async (email: string) => (email === 'anna@example.org' ? { accessible: true, slots: [{ start: day + 3600, end: day + 7200, allDay: false }] } : { accessible: false, slots: [] }),
        createEvent: wrote('createEvent', { success: true, id: 'new-1' }), updateEvent: wrote('updateEvent', { success: true }), deleteEvent: wrote('deleteEvent', { success: true }),
        syncSeries: async (input: any) => { calls.push(['syncSeries', input]); return { success: true, eventIds: input.components.map((_: any, index: number) => `s-${index}`) }; },
        setEventReminders: wrote('setEventReminders', { success: true, changed: true }),
        updateCalendarAppearance: wrote('updateCalendarAppearance', undefined), createCalendar: wrote('createCalendar', { id: 'fresh' }),
        answerInvitation: wrote('answerInvitation', { success: true, emails: [], changedEventIds: [], deletedEventIds: [], warnings: [] }),
        removeInvitation: wrote('removeInvitation', { success: true, emails: [], changedEventIds: [], deletedEventIds: ['ev-7'], warnings: [] }),
        ...(await helpers()),
    };
    service.localCaldavPassword = 'secret';
    service.configStore.update({ caldavPort: port, excludedCalendarIds: ['off'] });
    service.refreshAccountAddresses();
    await service.syncNow('login');
    const server = new Server(service);
    await server.start();
    return { service, server, port, calls, state, password: 'secret', close: async () => { await server.stop(); service.stopPolling(); await service.mirrorDatabase.close(); rmSync(dir, { recursive: true, force: true }); } };
};
/** What the TypeScript bridge asks of its library as functions. */
const helpers = async () => {
    const client: any = await import('proton-calendar-client');
    const api = new client.ProtonCalendarAPI({ username: 'x', password: 'x' });
    return {
        parseIcs: (text: string) => api.parseIcsToVevents(text), alarmBlocksOf: async (ics: string) => client.alarmBlocksOf(ics), alarmNormalizer: async () => (vevent: any) => client.normalizeAlarms(vevent),
        busyPeriodsOf: async (...args: any[]) => client.busyPeriodsOf(...args), mergeBusyPeriods: async (...args: any[]) => client.mergeBusyPeriods(...args), seriesLastEndOf: async (vevent: any) => client.seriesLastEndOf(vevent),
    };
};

type Answer = { status: number; headers: Record<string, any>; body: string };
const ask = (of: Side, method: string, path: string, { body = '', headers = {}, login = true }: any = {}) =>
    new Promise<Answer>((done, fail) => {
        const request = http({ host: '127.0.0.1', port: of.port, method, path, headers: { ...(login ? { Authorization: `Basic ${Buffer.from(`${USER}:${of.password}`).toString('base64')}` } : {}), ...headers } }, (response) => {
            let text = '';
            response.setEncoding('utf8').on('data', (data) => { text += data; }).on('end', () => done({ status: response.statusCode!, headers: response.headers, body: text }));
        });
        request.on('error', fail);
        request.end(body);
    });

/** XML as a tree: namespaces, spaces between elements and the order of properties do not matter. */
const tree = (xml: string) => {
    const root: any = { name: '', children: [], text: '' };
    const stack = [root];
    for (const [, declaration, close, name, attributes = '', empty, text] of xml.matchAll(/<(\?[^>]*\?)>|<\/([\w:-]+)\s*>|<([\w:-]+)((?:\s[^>]*?)?)(\/?)>|([^<]+)/g)) {
        const at = stack.at(-1);
        if (declaration) continue;
        if (close) { assert.equal(at.name, close, 'well-formed'); stack.pop(); }
        else if (name) {
            const item = { name, attributes: attributes.replace(/\s*xmlns(:\w+)?="[^"]*"/g, '').trim(), children: [], text: '' };
            at.children.push(item);
            if (!empty) stack.push(item);
        } else if (text) at.text += text;
    }
    assert.equal(stack.length, 1, 'well-formed');
    const plain = (item: any): any => {
        const children = item.children.map(plain);
        if (item.name === 'D:prop' || /set$/.test(item.name)) children.sort((a: any, b: any) => (JSON.stringify(a) < JSON.stringify(b) ? -1 : 1));
        return [`${item.name}${item.attributes ? ` ${item.attributes}` : ''}`, ...(children.length ? children : item.text.trim() ? [item.text.trim()] : [])];
    };
    return plain(root);
};
const times = (text: string, port: number) => text.replaceAll(`:${port}/`, ':‹port›/').replace(/(?<!\d)1[78]\d{11}(?!\d)/g, '‹ms›').replace(/DTSTAMP:[0-9TZ]+/g, 'DTSTAMP:‹now›');
/** An event just saved has the time of that in its ETag: that one is called by its UID and title. */
const named = async (of: Side, answer: Answer): Promise<Answer> => {
    const made = (await of.service.mirrorDatabase.listEventsForCalendar('private', true)).filter((row: any) => row.modifiedTimestamp > 1_795_000_000_000);
    const plain = (text: string) => made.reduce((text: string, row: any) => text.replaceAll(row.contentHash, `‹${row.uid} ${row.title}›`), text);
    return { ...answer, body: plain(answer.body), headers: { ...answer.headers, etag: answer.headers.etag && plain(String(answer.headers.etag)) } };
};
/** Where the words may differ: what is wrong with nonsense, and the app's name (TypeScript knows it only with accounts). */
const words = (text: string) => text.replace(/^(invalid line .*|The submitted ICS payload does not contain a VEVENT)$/, '‹no calendar›').replace(/your calendar app|Calendar\.app/g, '‹app›');
const shape = (of: Side, { status, headers, body }: Answer) => ({
    status, dav: headers.dav, etag: String(headers.etag ?? '').startsWith('W/') ? undefined : headers.etag, location: headers.location, allow: headers.allow, retry: headers['retry-after'],
    asks: String(headers['www-authenticate'] ?? '').replace(/[0-9a-f]{16,}/g, '‹x›'), type: body && /xml|calendar|json/.test(String(headers['content-type'])) ? headers['content-type'] : undefined,
    body: /xml/.test(String(headers['content-type'])) ? tree(times(body, of.port)) : /^<!DOCTYPE/.test(body) || [301, 302].includes(status) ? '' : status === 404 && body === 'Not found' ? '' : words(times(body, of.port)),
});

const propfind = (names: string) => `<?xml version="1.0"?><D:propfind xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav"><D:prop>${names}</D:prop></D:propfind>`;
const ics = (uid: string, title: string, lines: string[] = []) =>
    ['BEGIN:VCALENDAR', 'VERSION:2.0', 'PRODID:-//Apple Inc.//macOS 26.0//EN', 'BEGIN:VEVENT', `UID:${uid}`, 'DTSTAMP:20261001T080000Z', `SUMMARY:${title}`, 'DTSTART;TZID=Europe/Amsterdam:20261221T100000', 'DTEND;TZID=Europe/Amsterdam:20261221T110000', ...lines, 'END:VEVENT', 'END:VCALENDAR', ''].join('\r\n');

test('both servers say the same', async () => {
    const quiet = { log: console.log, warn: console.warn, error: console.error };
    console.log = console.warn = console.error = () => undefined;
    const typescript = await side(TypeScriptBridge, TypeScriptServer, 33121);
    const rust = await side(RustBridge, RustServer, 33122);
    let count = 0;
    const different: string[] = [];
    try {
        const rows = async ({ service }: Side) => (await service.mirrorDatabase.listEventsForCalendar('private', true)).map(({ lastSyncedAt: _, ...row }: any) => (row.modifiedTimestamp > 1_795_000_000_000 ? { ...row, modifiedTimestamp: 0, etag: '', contentHash: '' } : row)).sort((a: any, b: any) => (a.uid < b.uid ? -1 : 1));
        const same = async (why: string) => {
            for (const [what, ours, theirs] of [['the local copies', await rows(rust), await rows(typescript)], ['what Proton was told', rust.calls, typescript.calls]] as any[]) {
                try {
                    assert.deepEqual(JSON.parse(JSON.stringify(ours)), JSON.parse(JSON.stringify(theirs)), `${what}: ${why}`);
                } catch (error: any) {
                    different.push(error.message);
                }
            }
        };
        const both = async (method: string, path: string, options: any = {}) => {
            count += 1;
            const [theirs, ours] = [await named(typescript, await ask(typescript, method, path, options)), await named(rust, await ask(rust, method, path, options))];
            try {
                assert.deepEqual(shape(rust, ours), shape(typescript, theirs), `${method} ${path} ${JSON.stringify(options).slice(0, 300)}`);
            } catch (error: any) {
                different.push(error.message);
            }
            return theirs;
        };
        await same('after the first sync');
        const slug = (await typescript.service.mirrorDatabase.getCalendarById('private')).slug;
        const home = `/calendars/${USER}/`, here = `${home}${slug}/`;
        const at = (uid: string) => `${here}${encodeURIComponent(uid)}.ics`;
        const PATHS = ['/', '/.well-known/caldav', '/principals/', `/principals/${USER}/`, `/principals/${USER}`, '/principals/contacts/', '/principals/contacts/YW5uYUBleGFtcGxlLm9yZw/', '/principals/contacts/nonsense/', home, home.slice(0, -1), here, here.slice(0, -1), `${home}work/`, `${home}feestdagen/`, `${home}unticked/`, `${home}nowhere/`, at('one@proton.me'), at('nobody@x'), `/inbox/${USER}/`, `/outbox/${USER}/`, `/dropbox/${USER}/`, `/inbox/${USER}`, '/somewhere', '/somewhere/else/'];
        for (const path of PATHS) {
            for (const method of ['OPTIONS', 'GET', 'HEAD', 'PROPFIND', 'REPORT', 'POST', 'PATCH']) {
                for (const depth of method === 'PROPFIND' ? ['0', '1', undefined] : [undefined]) {
                    await both(method, path, { headers: depth === undefined ? {} : { Depth: depth }, body: method === 'PROPFIND' ? propfind('<D:displayname/><D:resourcetype/><C:calendar-home-set/>') : '' });
                }
            }
        }
        for (const path of ['/', here, '/.well-known/caldav', '/principals/']) for (const method of ['GET', 'PROPFIND', 'OPTIONS']) await both(method, path, { login: false });
        for (const headers of [{ Origin: 'https://evil.example' }, { Host: 'evil.example' }, { Host: 'localhost:1', Origin: 'http://localhost:1' }, { Authorization: 'Basic !!!' }, { Authorization: `Basic ${Buffer.from(`${USER}:wrong`).toString('base64')}` }]) await both('PROPFIND', here, { headers });

        // Digest, as macOS signs in.
        for (const of of [typescript, rust]) {
            const challenge = String((await ask(of, 'PROPFIND', here, { login: false })).headers['www-authenticate']);
            const nonce = challenge.match(/nonce="([^"]+)"/)![1], realm = challenge.match(/realm="([^"]+)"/)![1];
            const md5 = (text: string) => createHash('md5').update(text).digest('hex');
            const answer = (password: string, nc: string) => `Digest username="${USER}", realm="${realm}", nonce="${nonce}", uri="${here}", qop=auth, nc=${nc}, cnonce="c", response="${md5(`${md5(`${USER}:${realm}:${password}`)}:${nonce}:${nc}:c:auth:${md5(`PROPFIND:${here}`)}`)}"`;
            assert.equal((await ask(of, 'PROPFIND', here, { login: false, headers: { Authorization: answer('secret', '00000001') } })).status, 207);
            const replay = await ask(of, 'PROPFIND', here, { login: false, headers: { Authorization: answer('secret', '00000001') } });
            assert.ok(replay.status === 401 && /stale=true/.test(String(replay.headers['www-authenticate'])));
            assert.equal((await ask(of, 'PROPFIND', here, { login: false, headers: { Authorization: answer('wrong', '00000002') } })).status, 401);
        }

        // Reports.
        const multiget = (hrefs: string[]) => `<C:calendar-multiget xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav"><D:prop><D:getetag/><C:calendar-data/></D:prop>${hrefs.map((href) => `<D:href>${href}</D:href>`).join('')}</C:calendar-multiget>`;
        for (const body of [
            multiget([at('one@proton.me'), at('a b/c+d@proton.me')]), multiget([`${here}one@proton.me.ics`, at('nobody')]), multiget([`http://127.0.0.1:1${at('series@proton.me')}`]), multiget([]), multiget([at('one@proton.me'), at('one@proton.me')]),
            '<C:calendar-query xmlns:C="urn:ietf:params:xml:ns:caldav"><C:filter/></C:calendar-query>',
            '<D:sync-collection xmlns:D="DAV:"><D:sync-token/><D:sync-level>1</D:sync-level></D:sync-collection>',
            `<D:sync-collection xmlns:D="DAV:"><D:sync-token>http://127.0.0.1/sync/${slug}/1</D:sync-token></D:sync-collection>`,
            `<D:sync-collection xmlns:D="DAV:"><D:sync-token>http://127.0.0.1/sync/${slug}/${Date.now() + 1e9}</D:sync-token></D:sync-collection>`,
            '<D:sync-collection xmlns:D="DAV:"><D:sync-token>rubbish</D:sync-token></D:sync-collection>',
        ]) await both('REPORT', here, { body });
        const search = (inner: string, name = 'D:principal-property-search', attributes = '') => `<${name} xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav" xmlns:CS="http://calendarserver.org/ns/"${attributes}>${inner}</${name}>`;
        const match = (property: string, text: string, how = '') => `<D:property-search><D:prop><${property}/></D:prop><D:match${how}>${text}</D:match></D:property-search>`;
        for (const body of [
            search(match('D:displayname', 'ann', ' match-type="starts-with"') + '<D:prop><D:displayname/><C:calendar-user-address-set/></D:prop>'), search(match('CS:email-address-set', 'example.org') + match('D:displayname', 'muller') + '<D:prop><D:displayname/></D:prop>'),
            search(match('D:displayname', 'x') + match('CS:email-address-set', 'bob'), undefined, ' test="anyof"'), search(match('C:calendar-user-address-set', 'mailto:tobi@proton.me', ' match-type="equals"')),
            search('<CS:search-token>jor</CS:search-token><CS:search-token>mu</CS:search-token><D:prop><CS:first-name/><CS:last-name/><CS:record-type/></D:prop>', 'CS:calendarserver-principal-search', ' context="attendee"'),
            search('<CS:search-token>anna</CS:search-token>', 'CS:calendarserver-principal-search', ' context="location"'), search('<CS:search-token>o</CS:search-token><CS:limit><CS:nresults>1</CS:nresults></CS:limit>', 'CS:calendarserver-principal-search'),
            search('', 'D:principal-search-property-set'),
        ]) for (const path of ['/principals/', `/principals/${USER}/`]) await both('REPORT', path, { body });
        const guests = (window: string[]) => ['BEGIN:VCALENDAR', 'VERSION:2.0', 'METHOD:REQUEST', 'BEGIN:VFREEBUSY', 'UID:fb-1', 'ORGANIZER:mailto:tobi@proton.me', ...window, 'ATTENDEE;CUTYPE=INDIVIDUAL:mailto:tobi@proton.me', 'ATTENDEE:mailto:Anna@example.org', 'ATTENDEE:mailto:bob@example.org', 'END:VFREEBUSY', 'END:VCALENDAR', ''].join('\r\n');
        const stamp = (seconds: number) => new Date(seconds * 1000).toISOString().replace(/[-:]|\.\d+/g, '');
        for (const body of [guests([`DTSTART:${stamp(day)}`, `DTEND:${stamp(day + 9 * 86_400)}`]), guests(['DTSTART:nonsense', 'DTEND:20261001T000000Z']), guests([`DTSTART:${stamp(day)}`, `DTEND:${stamp(day + 900 * 86_400)}`]), ics('x', 'An invitation')]) await both('POST', `/outbox/${USER}/`, { body });

        // A calendar's properties, a new calendar, a task list.
        const patch = (set: string, remove = '') => `<D:propertyupdate xmlns:D="DAV:" xmlns:A="http://apple.com/ns/ical/" xmlns:C="urn:ietf:params:xml:ns:caldav">${set ? `<D:set><D:prop>${set}</D:prop></D:set>` : ''}${remove ? `<D:remove><D:prop>${remove}</D:prop></D:remove>` : ''}</D:propertyupdate>`;
        for (const body of [
            patch('<D:displayname>New &amp; better</D:displayname>'), patch('<A:calendar-color symbolic-color="custom">#1D9BF6FF</A:calendar-color>'), patch('<A:calendar-order>3</A:calendar-order><C:calendar-timezone>BEGIN:VCALENDAR</C:calendar-timezone>'),
            patch('<C:schedule-calendar-transp><C:transparent/></C:schedule-calendar-transp>'), patch('<C:schedule-calendar-transp><C:opaque/></C:schedule-calendar-transp>'), patch('<D:odd>1</D:odd>', '<D:displayname/><A:calendar-color/><D:other/>'), patch('<D:displayname>  </D:displayname>'),
            patch('<C:calendar-description><![CDATA[a < b]]></C:calendar-description>'),
        ]) await both('PROPPATCH', here, { body });
        await both('PROPPATCH', `${home}nowhere/`, { body: patch('<D:displayname>x</D:displayname>') });
        const create = (set: string) => `<C:mkcalendar xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav"><D:set><D:prop>${set}</D:prop></D:set></C:mkcalendar>`;
        await both('MKCALENDAR', here, { body: create('<D:displayname>Again</D:displayname>') });
        await both('MKCALENDAR', `${home}tasks/`, { body: create('<D:displayname>Tasks</D:displayname><C:supported-calendar-component-set><C:comp name="VTODO"/></C:supported-calendar-component-set>') });
        await both('MKCALENDAR', `${home}%20odd/`, { body: create('<D:displayname>Odd</D:displayname>') });
        await same('after the calendars\' properties');

        // Events saved and deleted.
        const header = { 'User-Agent': 'macOS/26.0 (25A1) CalendarAgent/1' };
        const put = (uid: string, body: string, headers: any = {}) => both('PUT', at(uid), { body, headers: { ...header, ...headers } });
        await put('new-1', ics('new-1', 'New one'));
        await both('GET', at('new-1'));
        await put('new-1', ics('new-1', 'New one, changed', ['LOCATION:Here']));
        await put('new-1', ics('new-1', 'New one, changed', ['LOCATION:Here', 'SEQUENCE:4']));
        await put('gone', ics('gone', 'Gone'), { 'If-Match': '"old"' });
        await put('new-2', ics('new-2', 'Alarm', ['BEGIN:VALARM', 'ACTION:DISPLAY', 'TRIGGER:-PT5M', 'DESCRIPTION:x', 'END:VALARM']));
        await put('rep', ics('rep', 'Repeats', ['RRULE:FREQ=DAILY;COUNT=5']));
        await put('rep', ics('rep', 'Repeats').replace('END:VCALENDAR', ics('rep', 'Repeats, moved', ['RECURRENCE-ID;TZID=Europe/Amsterdam:20261222T100000']).split('\r\n').slice(3, -2).join('\r\n') + '\r\nEND:VCALENDAR').replace('SUMMARY:Repeats\r\n', 'SUMMARY:Repeats\r\nRRULE:FREQ=DAILY;COUNT=5\r\n'));
        await put('tb', ics('tb', 'All day').replace('DTSTART;TZID=Europe/Amsterdam:20261221T100000', 'DTSTART;TZID=Europe/Amsterdam;VALUE=DATE:20261221').replace('DTEND;TZID=Europe/Amsterdam:20261221T110000', 'DTEND;TZID=Europe/Amsterdam;VALUE=DATE:20261222'));
        await put('nonsense', 'not a calendar');
        await put('empty', 'BEGIN:VCALENDAR\r\nVERSION:2.0\r\nEND:VCALENDAR\r\n');
        await both('PUT', `${home}feestdagen/x.ics`, { body: ics('x', 'Not here'), headers: header });
        await both('PUT', `${home}unticked/x.ics`, { body: ics('x', 'Not here'), headers: header });
        const invited = (await typescript.service.mirrorDatabase.getEventByUid('private', 'meeting@uni.nl'));
        await put('meeting@uni.nl', invited.serializedIcs.replace(/\r\n /g, '').replace('PARTSTAT=NEEDS-ACTION', 'PARTSTAT=ACCEPTED'), { 'If-Match': invited.etag });
        await put('meeting@uni.nl', invited.serializedIcs.replace('SUMMARY:Meeting', 'SUMMARY:My meeting'));
        await put('meeting@uni.nl', invited.serializedIcs.replace(/\r\n /g, '').replace('PARTSTAT=NEEDS-ACTION', 'PARTSTAT=DECLINED'), { 'If-Match': '"outdated"' });
        await same('after the saves');
        await both('DELETE', at('meeting@uni.nl'), { headers: { ...header, 'Schedule-Reply': 'F' } });
        for (const uid of ['new-1', 'rep', 'one@proton.me', 'never-there']) await both('DELETE', at(uid), { headers: header });
        await both('DELETE', `${home}feestdagen/x.ics`, { headers: header });
        await same('after the deletions');
        for (const depth of ['0', '1']) await both('PROPFIND', here, { headers: { Depth: depth } });
        await both('REPORT', here, { body: '<D:sync-collection xmlns:D="DAV:"><D:sync-token/></D:sync-collection>' });
        await both('DELETE', `${home}work/`, { headers: header });
        await both('DELETE', `${home}nowhere/`, { headers: header });
        await both('PROPFIND', home, { headers: { Depth: '1' } });

        // What the next sync makes of it.
        for (const of of [typescript, rust]) { of.state.events = remote('Dentist, renamed').slice(0, 6); await of.service.syncNow('refresh'); }
        await same('after the next sync');
    } finally {
        Object.assign(console, quiet);
        await typescript.close();
        await rust.close();
    }
    console.log(`# ${count} requests, ${different.length} different`);
    assert.equal(different.length, 0, `${different.length} of ${count}:\n${different.join('\n\n')}`);
});
