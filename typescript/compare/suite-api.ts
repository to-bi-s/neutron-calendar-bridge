/**
 * The TypeScript library's API class with its work done by the Rust library, for the TypeScript suites
 * (compare/suites.mjs). A suite puts its fake Proton on the object, as ever: Rust's requests come back here and go to
 * that fake Proton. Reading stays Proton's own code, so it also reads what Rust wrote.
 */
import { spawn, type ChildProcess } from 'node:child_process';
import { appendFileSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { CryptoProxy } from '@protontech/crypto';
import { ProtonCalendarAPI as TypeScriptAPI } from '../client/src/proton-calendar-api.ts?original';
import { AppVersionError, RateLimitedError, SessionExpiredError } from '../client/src/request-control.ts';

export * from '../client/src/proton-calendar-api.ts?original';
export { normalizeCalendarColor } from './suite-functions.ts';

/** Without it, the TypeScript library does the work itself (for --compare). */
const PROGRAM = process.env.RUST_SUITES || '';
/** Where the writes that reach the fake Proton are noted, for the comparison of both. */
const TRACE = process.env.SUITE_TRACE || '';
const armored = new Map<any, Promise<string>>();
const exported = async (keys: any[] = []) =>
    Promise.all(keys.map(async (key) => {
        if (!armored.has(key.privateKey)) armored.set(key.privateKey, CryptoProxy.exportPrivateKey({ privateKey: key.privateKey, passphrase: 'suite' }));
        return { armored: await armored.get(key.privateKey), flags: key.Flags ?? 3, primary: key.Primary ?? key.primary ?? 0 };
    }));
const PASSED_ON: Record<string, any> = { SessionExpiredError, AppVersionError };
/** Their address keeps its query: so the library asks, and so the fake Protons look at it. */
const WHOLE = /^(core\/v4\/addresses\/canonical|calendar\/v1\/vtimezones)/;
const TEXTS = new Set(['UID', 'LabelID', 'Email']);

export class ProtonCalendarAPI extends (TypeScriptAPI as any) {
    private rust?: { child: ChildProcess; waiting: Map<number, { resolve: (value: any) => void; reject: (error: any) => void }>; last: number; hold: (on: boolean) => void };
    private forget: string[] = [];
    private due: string[] = [];

    constructor(credentials: any) {
        super(credentials);
        const self: any = this;
        if (TRACE) for (const name of ['makeCalendarRequest', 'makeApiRequest']) {
            let request = self[name];
            Object.defineProperty(this, name, {
                set: (value) => { request = value; },
                get: () => (endpoint: string, method = 'GET', body?: any, query?: any, ...rest: any[]) => {
                    if (method !== 'GET') appendFileSync(TRACE, `${JSON.stringify({ method, endpoint, query, body })}\n`);
                    return request.call(self, endpoint, method, body, query, ...rest);
                },
            });
        }
        if (!PROGRAM) return;
        Object.defineProperty(this, 'emailedAnswersState', { set: () => void self.forget.push('answers'), get: () => ({}) });
        Object.defineProperty(this, 'calendarEmailsState', {
            set: () => void self.forget.push('filed'),
            get: () => ({ emails: { get: (id: string) => ({ set nextCheck(_at: number) { self.due.push(id); } }) } }),
        });
        self.pendingOrganizerEmails = { clear: () => self.forget.push('sent') };
    }

    private start() {
        const self: any = this;
        const child = spawn(PROGRAM, [], { stdio: ['pipe', 'pipe', 'inherit'] });
        const waiting = new Map();
        // (the program only keeps the suite alive while it works)
        const hold = (on: boolean) => { for (const part of [child, child.stdin, child.stdout] as any[]) on ? part.ref() : part.unref(); };
        createInterface({ input: child.stdout! }).on('line', async (text) => {
            const line = JSON.parse(text);
            if (line.email) return self.invitationEmailListener?.(line.email);
            if (line.request) return child.stdin!.write(`${JSON.stringify({ answer: { n: line.request.n, ...(await self.answered(line.request)) } })}\n`);
            // The same entry stays the same object.
            const known = new Map(self.deferredEmails.map((entry: any) => [entry.email.number, entry]));
            const now = line.waiting.map((entry: any) => Object.assign(known.get(entry.email.number) ?? entry, { retryAt: entry.retryAt, since: entry.since }));
            self.deferredEmails.splice(0, self.deferredEmails.length, ...now);
            const { resolve, reject } = waiting.get(line.id);
            waiting.delete(line.id);
            if (!waiting.size) hold(false);
            if (!line.error) return resolve(line.result);
            const { name, message, retryAt } = line.error;
            reject(name === 'RateLimitedError' ? new RateLimitedError(message, retryAt) : new (PASSED_ON[name] ?? Error)(message));
        });
        child.on('exit', (code) => { for (const { reject } of waiting.values()) reject(new Error(`the Rust program ended (${code})`)); });
        return (self.rust = { child, waiting, last: 0, hold });
    }

    /** One request of Rust's, answered by the suite. */
    private async answered({ method, url, body, file }: any): Promise<any> {
        const self: any = this;
        try {
            if (method === 'CALENDAR') {
                const data = await self.resolveCalendarData(url);
                return { status: 200, data: { keys: await exported(data.calendarKeys), settings: data.calendarSettings, memberId: data.memberID, memberEmail: data.memberEmail } };
            }
            const { pathname, search, searchParams } = new URL(url);
            let endpoint = pathname.slice(1);
            if (file) {
                const data = await self.makeBinaryRequest(endpoint).catch((error: any) => { if (error.status) return error; throw error; });
                return data instanceof Error ? { status: (data as any).status, data: { Error: data.message } } : { status: 200, file: Buffer.from(data).toString('base64') };
            }
            const event = method === 'GET' && endpoint.match(/^calendar\/v1\/[^/]+\/events\/([^/]+)$/);
            if (event && Object.hasOwn(self, 'getEvent')) {
                const found = await self.getEvent(event[1]);
                return found ? { status: 200, data: { Code: 1000, Event: found } } : { status: 404, data: { Code: 2501, Error: 'Event does not exist' } };
            }
            let query: any;
            if (WHOLE.test(endpoint)) endpoint += search;
            else if (search) query = Object.fromEntries([...searchParams].map(([name, value]) => [name, !TEXTS.has(name) && /^\d+$/.test(value) ? Number(value) : value]));
            const { status, data } = await (/^(calendar|settings\/calendar)/.test(endpoint) ? self.makeCalendarRequest(endpoint, method, body ?? undefined, query) : self.makeApiRequest(endpoint, method, body ?? undefined, query));
            return { status, data };
        } catch (error: any) {
            const refused = ['ECONNREFUSED', 'ENOTFOUND'].includes(error?.cause?.code);
            return { error: { name: refused ? 'Unreachable' : error?.name, message: error?.message || String(error), retryAt: error?.retryAt } };
        }
    }

    private async ask(call: string, input: any): Promise<any> {
        const self: any = this;
        if (!self.session || !self.userData) throw new Error('API not initialized. Call initialize() first.');
        const { addressKeys, addressKeysByAddressID, userKeys } = self.userData;
        const addresses = self.userData.addresses.length ? self.userData.addresses : [{ ID: 'address', Email: 'address@proton.test', Status: 1, Send: 1, Receive: 1, Order: 1 }];
        const byAddress = addressKeysByAddressID ?? Object.fromEntries(addresses.map((address: any) => [address.ID, addressKeys]));
        const account = {
            addresses,
            userKeys: await exported(userKeys),
            addressKeys: Object.fromEntries(await Promise.all(Object.entries(byAddress).map(async ([id, keys]) => [id, await exported(keys as any[])]))),
            policy: self.getInvitationEmailPolicy(),
            app: self.invitationProdId,
        };
        const rust = self.rust ?? self.start();
        const request = { id: (rust.last += 1), call, with: { account, waiting: self.deferredEmails, forget: self.forget.splice(0), due: self.due.splice(0), input } };
        return new Promise((resolve, reject) => {
            rust.waiting.set(request.id, { resolve, reject });
            rust.hold(true);
            rust.child.stdin.write(`${JSON.stringify(request)}\n`);
        });
    }

    /** Writes of plain events say what went wrong in their result. */
    private async written(call: string, input: any, none: any = {}) {
        try {
            return await (this as any).ask(call, input);
        } catch (error: any) {
            if (['RateLimitedError', 'SessionExpiredError', 'AppVersionError'].includes(error.name)) throw error;
            return { success: false, error: error.message, ...none };
        }
    }

    saveOrganizedEvent(input: any) { return PROGRAM ? this.ask('saveOrganizedEvent', input) : super.saveOrganizedEvent(input); }
    saveOrganizedSeries(input: any) { return PROGRAM ? this.ask('saveOrganizedSeries', input) : super.saveOrganizedSeries(input); }
    cancelOrganizedEvent(input: any) { return PROGRAM ? this.ask('cancelOrganizedEvent', input) : super.cancelOrganizedEvent(input); }
    answerInvitation(input: any) { return PROGRAM ? this.ask('answerInvitation', input) : super.answerInvitation(input); }
    removeInvitation(input: any) { return PROGRAM ? this.ask('removeInvitation', input) : super.removeInvitation(input); }
    sendDeferredEmails() { return PROGRAM ? this.ask('sendDeferredEmails', {}) : super.sendDeferredEmails(); }
    async applyEmailedAnswers(input: any) { return PROGRAM ? this.ask('applyEmailedAnswers', input) : super.applyEmailedAnswers(input); }
    async fileCalendarEmails(input: any) { return PROGRAM ? this.ask('fileCalendarEmails', input) : super.fileCalendarEmails(input); }
    syncSeries(input: any) { return !PROGRAM ? super.syncSeries(input) : this.written('syncSeries', input, { eventIds: [] }); }
    createEvent(event: any, calendarId: string) { return !PROGRAM ? super.createEvent(event, calendarId) : this.written('createEvent', { event, calendarId }); }
    updateEvent(eventId: string, event: any, calendarId: string) { return !PROGRAM ? super.updateEvent(eventId, event, calendarId) : this.written('updateEvent', { eventId, event, calendarId }); }
    deleteEvent(eventId: string, calendarId: string) { return !PROGRAM ? super.deleteEvent(eventId, calendarId) : this.written('deleteEvent', { eventId, calendarId }); }
    setEventReminders(calendarId: string, eventId: string, alarms: string[]) { return !PROGRAM ? super.setEventReminders(calendarId, eventId, alarms) : this.written('setEventReminders', { calendarId, eventId, alarms }, { changed: false }); }
}
