// The Rust library (crates/live) with the names and shapes of the TypeScript library, for the live suite
// (compare/live-suite.mjs). Each object is one program of its own; nothing secret goes through arguments or the log.
import { spawn, spawnSync } from 'node:child_process';
import { createInterface } from 'node:readline';

const PROGRAM = new URL('../../target/release/proton-calendar-live', import.meta.url).pathname;
const USER_AGENT = 'NeutronCalendarBridge/2.0.0-dev (+https://github.com/to-bi-s/neutron-calendar-bridge)';
const masked = (text) => text.replace(/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/g, '‹addr›');
const PASSED_ON = ['RateLimitedError', 'SessionExpiredError', 'AppVersionError'];
/** Calls that answer { success: false, error } instead of throwing. */
const TELLING = new Set(['syncSeries', 'createEvent', 'updateEvent', 'deleteEvent', 'setEventReminders']);

class Rust {
    session;
    #child;
    #waiting = new Map();
    #last = 0;
    #queue = Promise.resolve();
    #connected = '';
    #known = { stats: null, decrypted: null, addresses: [], policy: null };

    constructor(credentials) {
        this.credentials = credentials;
        this.session = { ...credentials.session };
        this.#child = spawn(PROGRAM, [], { stdio: ['pipe', 'pipe', 'pipe'] });
        createInterface({ input: this.#child.stderr }).on('line', (line) => console.log(`       rust: ${masked(line)}`));
        createInterface({ input: this.#child.stdout }).on('line', (line) => {
            const { id, session, email, result, error } = JSON.parse(line);
            if (email) return;
            if (session) {
                Object.assign(this.session, session);
                this.#connected = session.AccessToken;
                return this.credentials.onSession?.(session);
            }
            const { resolve, reject } = this.#waiting.get(id) ?? {};
            this.#waiting.delete(id);
            error ? reject?.(Object.assign(new Error(error.message), { name: error.name, status: error.status, retryAt: error.retryAt, data: { Code: error.code } })) : resolve?.(result);
        });
        this.#child.on('exit', (code) => { for (const { reject } of this.#waiting.values()) reject(new Error(`the Rust program ended (${code})`)); });
        for (const part of [this.#child, this.#child.stdin, this.#child.stdout, this.#child.stderr]) part.unref();
    }

    #send(call, input = {}) {
        this.#last += 1;
        const id = this.#last;
        const keep = setInterval(() => undefined, 60_000); // (the suite must not end while it waits)
        return new Promise((resolve, reject) => {
            this.#waiting.set(id, { resolve, reject });
            this.#child.stdin.write(`${JSON.stringify({ id, call, with: input })}\n`);
        }).finally(() => clearInterval(keep));
    }

    /** With the session as it is now: the suite changes it, and another object of the account may have renewed it. */
    async connect() {
        const { username, password, askSecondFactor, onSession, ...rest } = this.credentials;
        this.#connected = this.session.AccessToken;
        await this.#send('connect', { username, password, session: this.session, userAgent: rest.userAgent ?? USER_AGENT });
        if (this.#known.policy) await this.#send('configureInvitations', this.#known.configured);
        this.#known.addresses = await this.#send('listAddresses');
        await this.#look();
    }

    async #look() {
        this.#known.stats = await this.#send('getRequestStats');
        this.#known.decrypted = await this.#send('getDecryptStats');
    }

    /** One call after the other. */
    call(name, input) {
        const run = async () => {
            if (this.session.AccessToken !== this.#connected) await this.connect();
            try {
                return (await this.#send(name, input)) ?? undefined;
            } catch (error) {
                if (TELLING.has(name) && !PASSED_ON.includes(error.name)) return { success: false, error: error.message, eventIds: [], changed: false };
                throw error;
            } finally {
                await this.#look();
            }
        };
        const result = this.#queue.then(run);
        this.#queue = result.catch(() => undefined);
        return result;
    }

    listAddresses() { return this.#known.addresses; }
    getRequestStats() { return this.#known.stats; }
    getDecryptStats() { return this.#known.decrypted; }
    getInvitationEmailPolicy() { return this.#known.policy; }
    configureInvitations({ policy, prodId }) {
        this.#known.configured = { ...this.#known.configured, ...(policy ? { policy } : {}), ...(prodId ? { prodId } : {}) };
        this.#known.policy = { language: 'proton', ...(policy ?? this.#known.policy) };
        void this.call('configureInvitations', this.#known.configured);
    }
    parseIcsToVevents(ics) {
        const events = JSON.parse(spawnSync(PROGRAM, ['events'], { input: ics, encoding: 'utf8' }).stdout);
        if (events.error) throw new Error(events.error);
        return events;
    }

    listCalendars() { return this.call('listCalendars'); }
    listEvents(calendarId, from, to) { return this.call('listEvents', { calendarId, start: Math.floor(from / 1000), end: Math.floor(to / 1000) }); }
    listEventsByUid(calendarId, uid) { return this.call('listEventsByUid', { calendarId, uid }); }
    getCalendarChanges(calendarId, cursor) { return this.call('getCalendarChanges', { calendarId, cursor }); }
    getAccountChanges(cursor) { return this.call('getAccountChanges', { cursor }); }
    getInvitationIntake() { return this.call('getInvitationIntake'); }
    async getProtonInviteLocale() { return (await this.call('getProtonInviteLocale')) ?? null; }
    listContactEmails() { return this.call('listContactEmails'); }
    getBusySchedule(email, start, end, timeZone) { return this.call('getBusySchedule', { email, start, end, timeZone }); }

    createEventInCalendar(calendarId, event) { return this.call('createEvent', { calendarId, event }); }
    updateEventInCalendar(calendarId, eventId, event) { return this.call('updateEvent', { calendarId, eventId, event }); }
    deleteEventInCalendar(calendarId, eventId) { return this.call('deleteEvent', { calendarId, eventId }); }
    syncSeries(input) { return this.call('syncSeries', input); }
    setEventReminders(calendarId, eventId, alarms) { return this.call('setEventReminders', { calendarId, eventId, alarms }); }
    createCalendar(appearance) { return this.call('createCalendar', appearance); }
    updateCalendarAppearance(calendarId, changes) { return this.call('updateCalendarAppearance', { calendarId, changes }); }
    deleteCalendar(calendarId) { return this.call('deleteCalendar', { calendarId }); }
    createVideoConference(provider, { title, calendarId } = {}) { return this.call('createVideoConference', { provider, title, calendarId }); }
    renameProtonMeet(url, title) { return this.call('renameProtonMeet', { url, title }); }
    deleteProtonMeet(url) { return this.call('deleteProtonMeet', { url }); }

    saveOrganizedEvent(input) { return this.call('saveOrganizedEvent', input); }
    saveOrganizedSeries(input) { return this.call('saveOrganizedSeries', input); }
    cancelOrganizedEvent(input) { return this.call('cancelOrganizedEvent', input); }
    answerInvitation(input) { return this.call('answerInvitation', input); }
    removeInvitation(input) { return this.call('removeInvitation', input); }
    applyEmailedAnswers(input) { return this.call('applyEmailedAnswers', input); }
    fileCalendarEmails(input) { return this.call('fileCalendarEmails', input); }

    // What the suite looks at itself, through the library's requests.
    protonApi({ url, method = 'get', params, data }) { return this.call('request', { method: method.toUpperCase(), path: url, query: params, body: data }); }
    async resolveCalendarData(calendarId) { return { calendarSettings: (await this.protonApi({ url: `calendar/v2/${calendarId}/bootstrap` })).CalendarSettings }; }
    async findMailboxMessages({ labelID = '15', externalId, subject, since, limit = 50 } = {}) {
        const { Messages } = await this.protonApi({ url: 'mail/v4/messages', params: { LabelID: labelID, Sort: 'Time', Desc: 1, PageSize: limit, ...(since ? { Begin: since } : {}) } });
        return (Messages ?? []).filter((message) => (!externalId || message.ExternalID === externalId) && (!subject || message.Subject === subject))
            .map((message) => ({ id: message.ID, externalId: message.ExternalID, subject: message.Subject ?? '', time: message.Time, from: message.Sender?.Address ?? '', to: (message.ToList ?? []).map((to) => to.Address), labelIds: message.LabelIDs ?? [] }));
    }
}

export const createProtonCalendarAPI = async (credentials) => {
    const api = new Rust(credentials);
    await api.connect();
    return api;
};
