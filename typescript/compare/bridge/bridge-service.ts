/** The TypeScript bridge's classes with Rust behind them, for its own tests (compare/bridge-tests.mjs). */
import { tmpdir } from 'node:os';
import { accountTag, runInAccount } from '../../src/main/account-context';
import { currentClient } from '../../src/main/caldav-client';
import { currentLanguage } from '../../src/main/i18n';
import { setLanguage } from './i18n';
import { ProtonAdapter } from '../../src/main/proton-adapter';
import { INVITATION_MESSAGES, InvitationCancelledError, InvitationNotSupportedError, ReadOnlyEventError, RECURRING_READ_ONLY_MESSAGE, StaleEventError } from '../../src/main/recurrence';
import { asked, call, callNow, electron, errorOut, events, number, setContext, setErrorIn } from './rust';
import { agree } from './agree';

import { isUnreachableFailure, touchesWindow as touches, CALENDAR_APP_PROFILE_IDENTIFIER } from '../../src/main/bridge-service';
export { isUnreachableFailure, CALENDAR_APP_PROFILE_IDENTIFIER };
export const touchesWindow = agree('touchesWindow', touches);

setContext(() => currentClient());
setErrorIn((error) => {
    switch (error.name) {
        case 'StaleEventError': return new StaleEventError(error.message);
        case 'InvitationCancelledError': return new InvitationCancelledError(error.message);
        case 'InvitationNotSupportedError': return new InvitationNotSupportedError(error.message, { partial: error.partial });
        case 'ReadOnlyEventError': return new ReadOnlyEventError(error.message);
        default: return Object.assign(new Error(error.message), error.name === 'Error' ? {} : { name: error.name, ...(error.retryAt !== undefined ? { retryAt: error.retryAt, beforeWrite: error.beforeWrite } : {}) });
    }
});

const has = (adapter: any, name: string) => typeof adapter?.[name] === 'function';
const says = (adapter: any, name: string) => has(adapter, name) && Boolean(adapter[name]());
const CAN: Record<string, (adapter: any) => boolean> = {
    ChangeFeeds: (adapter) => says(adapter, 'supportsChangeFeed'),
    Reminders: (adapter) => says(adapter, 'supportsReminders'),
    SingleSeries: (adapter) => has(adapter, 'listEventsByUid'),
    VideoLinks: (adapter) => says(adapter, 'supportsVideoLinks'),
    InvitationLanguages: (adapter) => has(adapter, 'listInvitationLanguages'),
    Organizing: (adapter) => says(adapter, 'supportsOrganizing'),
    Invitations: (adapter) => says(adapter, 'supportsInvitations'),
    EmailedAnswers: (adapter) => says(adapter, 'supportsEmailedAnswers'),
    CalendarEmails: (adapter) => says(adapter, 'supportsCalendarEmails'),
};
/** What a fake without the method says, like a library that cannot do it. */
const WITHOUT: Record<string, any> = { renameProtonMeet: false, deleteProtonMeet: false, deferredEmailCount: 0, listContactEmails: [], sendDeferredEmails: { sent: 0, waiting: 0, givenUp: 0 } };
const PRESENT = ['sessionRecovery', 'outageCheck', 'queueRunner', 'calendarClearing', 'flushInFlight', 'passInFlight'];
const TIMERS = ['signInRetryTimer', 'connectivityTimer', 'syncTimer', 'resumeTimer', 'outboxTimer', 'midnightTimer'];
const MAPS = ['calendarWarnings', 'calendarErrors', 'calendarEmailsGone', 'protonUidByEventId', 'replacedVersions'];
const FIELDS = new Set([
    ...PRESENT, ...TIMERS, ...MAPS, 'calendarEmailsChangedUids', 'ownBusy', 'busyCache', 'health', 'message', 'slowDownUntil', 'slowDownText', 'outage', 'refusedPasses', 'syncQueue', 'syncingCalendarId', 'lastPass',
    'passHistory', 'nextSyncAt', 'lastActivityAt', 'holidaysSyncedOn', 'fullPassDay', 'passesStarted', 'session', 'polling', 'connectionError', 'pendingSignIn', 'pendingHumanVerification', 'pendingCredentials', 'signInPrompt',
    'accountAddresses', 'activeAddresses', 'recentInvitationEmails', 'recentCalDAVErrors', 'contacts', 'verifiedThisRun', 'localCopyNote', 'lastSuccessfulSyncAt', 'lastAttemptedSyncAt', 'accountCursor', 'mailboxDue', 'knownUsername',
    'localCaldavPassword', 'starting', 'emailedAnswersLookedBackAt', 'calendarEmailsStatus', 'calendarEmailsMoved', 'resumeSyncDelayMs', 'resumeRetryMs', 'appearanceAnswerMs',
]);
/** The methods that answer without a promise. */
const NOW = new Set([
    'accountLabel', 'principalDisplayName', 'isCalendarSyncEnabled', 'isCalendarOpaque', 'recordEmailedAnswer', 'recordInvitationEmail', 'getTrayState', 'getCalendarAppStatus', 'getClientStatus', 'getCalDAVProfile',
    'checkCalDAVLogin', 'recordCalDAVError', 'handleSystemResume', 'getCalDAVConfig', 'pendingChangeCount', 'getAccountAddresses', 'refreshAccountAddresses', 'isSignedIn', 'getSignedInUsername', 'noteActivity',
    'recoverSession', 'notePending', 'stopPolling', 'startPolling', 'scheduleNextSync', 'enqueue', 'usesChangeFeed', 'setHealth', 'getPendingHumanVerification', 'notify', 'noteSlowDown', 'rememberReplacedVersion', 'noteMeetingGone', 'protonUidOf', 'clearSignInPrompt',
]);
/** Set by a test in place of a function inside the bridge: Rust does not call it. Named in the results. */
const replaced = new Set<string>();
process.on('exit', () => { if (replaced.size) console.log(`# replaced, without effect on Rust: ${[...replaced].join(', ')}`); });

/** Numbers made while the account manager asks for a service: Rust makes the bridge itself. */
let attaching: number | null = null;
export const attached = (make: () => any) => {
    const id = number();
    attaching = id;
    try { return { id, service: make() }; } finally { attaching = null; }
};

/** What older tests leave out of an email's record. */
const email = (record: any) => ({ at: new Date().toISOString(), method: 'REQUEST', kind: 'answer', from: '', subject: '', eventUid: '', to: [], ...record });
const withEmails = (outcome: any) => (outcome?.emails ? { ...outcome, emails: outcome.emails.map(email) } : outcome);
const part = (id: number, what: string, now: string[] = []) =>
    new Proxy({} as any, {
        get: (own, name: string) => own[name] ?? (name === 'then' ? undefined : (...args: any[]) => (now.includes(name) ? callNow(id, what, name, args) : call(id, what, name, args))),
    });

export class BridgeService {
    constructor(baseDir: string = tmpdir(), options: any = {}) {
        const id = attaching ?? number();
        const extra = new Map<string, any>();
        const written = async (result: any) => {
            const value = await result;
            return withEmails(value && value.success === false ? { ...value, failure: errorOut(new Error(value.error)) } : value);
        };
        // (the fake's languages instead of the library's)
        const withLanguages = async (state: any) => {
            if (state?.invitationEmailLanguages?.length) state.invitationEmailLanguages = await own.protonAdapter.listInvitationLanguages();
            return state;
        };
        const own: any = {
            rustNumber: id,
            baseDir,
            options,
            accountId: options.account?.id ?? null,
            appVersion: '',
            protonAdapter: new ProtonAdapter(baseDir),
            mirrorDatabase: part(id, 'mirror'),
            secretStore: part(id, 'secrets', ['isUnreadable']),
            configStore: part(id, 'config', ['load', 'update', 'takeOldPassword']),
            onNotify: null,
            onStateChange: null,
            probeConnection: async () => true,
            getConfigStore: () => own.configStore,
            getAppLanguagePreference: () => own.configStore.load().appLanguage || 'system',
            getThemePreference: () => own.configStore.load().theme,
            refreshLoginItem: () => undefined,
            // (a text as a function follows the language: sent as its English key)
            setHealth: (health: string, message: any) => {
                if (typeof message !== 'function') return callNow(id, 'setHealth', health, message);
                const language = currentLanguage();
                setLanguage('en');
                const key = message();
                setLanguage(language);
                return callNow(id, 'setHealth', health, { key });
            },
            getBridgeState: async () => withLanguages(await call(id, 'getBridgeState')),
            updateConfig: async (patch: any) => withLanguages(await call(id, 'updateConfig', patch)),
            signInPromptWaiter: {},
            signInPromptEnding: null,
            calendarAppWrite: (write: () => Promise<any>) => {
                work.push(write);
                return call(id, 'calendarAppWrite', work.length - 1, id);
            },
            runInvitationSteps: (calendar: any, record: any, steps: any[]) => {
                own.steps = steps;
                return call(id, 'runInvitationSteps', calendar, record, steps.length);
            },
        };
        const work: Array<() => Promise<any>> = [];
        own.configStore.filePath = `${baseDir}/config.json`;
        asked.set(id, (name, args) => {
            const adapter = own.protonAdapter;
            switch (name) {
                case 'can': return CAN[args[0]](adapter);
                case 'write': return work[args[0]]();
                case 'probeConnection': return own.probeConnection();
                case 'accountName': return options.account.accountName();
                case 'labelForNotifications': return options.account.labelForNotifications();
                case 'onSignedIn': return options.account.onSignedIn(service);
                case 'setOpenAtLogin': return void electron().app?.setLoginItemSettings({ openAtLogin: args[0] });
                case 'loginItemNote': return null;
                case 'signIn':
                    adapter.onSession = (session: any) => callNow(id, 'owner.session', session);
                    adapter.askSecondFactor = async (request: any) => { const code = await call(id, 'owner.secondFactor', request); return code === null ? null : { code }; };
                    adapter.askMailboxPassword = (request: any) => call(id, 'owner.mailboxPassword', request);
                    return adapter.signIn(...args);
                case 'signOut': return adapter.signOut(args[0], args[1] ?? undefined);
                case 'listEvents': return adapter.listEvents(args[0], new Date(args[1] * 1000), new Date(args[2] * 1000));
                case 'saveMeeting': {
                    const [{ vevents, basedOn, eventID, ...input }] = args;
                    const about = { ...input, eventID: eventID ?? undefined };
                    const guests = basedOn.some((vevent: any) => vevent.attendee?.length);
                    if (!says(adapter, 'supportsOrganizing')) throw new InvitationNotSupportedError(guests ? INVITATION_MESSAGES.changeOrganized : INVITATION_MESSAGES.addGuests);
                    const repeats = (list: any[]) => list.length > 1 || list.some((vevent) => vevent.rrule || vevent['recurrence-id']);
                    const series = repeats(vevents) || repeats(basedOn);
                    if (series && !says(adapter, 'supportsOrganizingSeries')) throw new InvitationNotSupportedError(INVITATION_MESSAGES.organizeRecurring);
                    return written(
                        series
                            ? adapter.saveOrganizedSeries({ ...about, vevents, basedOn: basedOn.length ? basedOn : undefined })
                            : adapter.saveOrganizedEvent({ ...about, vevent: vevents[0], basedOn: basedOn[0] })
                    );
                }
                case 'syncNow': {
                    // (a test that only wants to see that a pass is called for)
                    if (!extra.has('syncNow')) return false;
                    void extra.get('syncNow')(...args);
                    return true;
                }
            }
            const [input] = args;
            if (name === 'answerInvitation' && /^suite:/.test(input.eventID)) return written(own.steps[Number(input.eventID.slice(6))]());
            // What a library that cannot do it says. (Rust's always can: there the bridge does not ask first.)
            if (/^(answerInvitation|removeInvitation)$/.test(name) && !says(adapter, 'supportsInvitations')) throw new InvitationNotSupportedError(name === 'answerInvitation' ? INVITATION_MESSAGES.answerInvitation : INVITATION_MESSAGES.deleteInvitation);
            if (name === 'cancelOrganizedEvent' && !says(adapter, 'supportsOrganizing')) throw new InvitationNotSupportedError(INVITATION_MESSAGES.deleteOrganized);
            if (name === 'cancelOrganizedEvent' && /weekly/.test(input.eventID) && !says(adapter, 'supportsOrganizingSeries')) throw new InvitationNotSupportedError(INVITATION_MESSAGES.organizeRecurring);
            if (/^(updateCalendarAppearance|createCalendar)$/.test(name) && !says(adapter, 'supportsCalendarManagement')) throw new Error('Manage calendars in Proton.');
            if (name === 'syncSeries' && has(adapter, 'supportsSeriesSync') && !says(adapter, 'supportsSeriesSync')) throw new ReadOnlyEventError(RECURRING_READ_ONLY_MESSAGE);
            if (name === 'syncSeries' && !has(adapter, 'syncSeries')) throw new ReadOnlyEventError(RECURRING_READ_ONLY_MESSAGE);
            if (!has(adapter, name)) return WITHOUT[name] ?? null;
            // As the TypeScript bridge passes them: what is absent is there as undefined.
            if (name === 'syncSeries') input.components = input.components.map(({ protonEventId, ...rest }: any) => ({ ...rest, protonEventId: protonEventId ?? undefined }));
            if (name === 'updateCalendarAppearance') args[1] = callNow(id, 'pendingChangeCount') ? args[1] : { name: args[1].name, color: args[1].color, description: args[1].description };
            if (name === 'createCalendar') args[0] = { name: input.name, color: input.color, description: input.description, ...(input.address ? { address: input.address } : {}) };
            if (name === 'answerInvitation' && !input.alignSingleEditIDs.length && /edit/.test(input.eventID)) delete input.alignSingleEditIDs;
            const result = adapter[name](...args);
            return /^(createEvent|updateEvent|deleteEvent|syncSeries|setEventReminders|answerInvitation|removeInvitation|cancelOrganizedEvent)$/.test(name) ? written(result) : result;
        });
        events.set(id, (name, value) => {
            if (name === 'notify') {
                const plainly = !own.configStore.load().notificationTitles; // (its subtitle is there, as undefined)
                (extra.get('notify') ?? own.onNotify)?.(plainly && !value.subtitle ? { ...value, subtitle: undefined } : value);
            }
            else if (name === 'changed') own.onStateChange?.();
            else if (name === 'policy' && has(own.protonAdapter, 'setInvitationOptions')) {
                own.protonAdapter.setInvitationOptions({ policy: value, prodId: '-//Neutron Calendar Bridge//EN', onEmail: (record: any) => callNow(id, 'recordInvitationEmail', email(record)) });
            }
        });
        if (attaching === null) callNow(id, 'new bridge', baseDir, { account: options.account && { id: options.account.id, profileIdentifier: options.account.profileIdentifier }, appVersion: '' });
        const field = (name: string) => {
            const value = callNow(id, 'get', name);
            if (PRESENT.includes(name)) return value ? call(id, 'wait', name) : null;
            if (TIMERS.includes(name)) return value ? {} : null;
            if (['protonUidByEventId', 'calendarEmailsGone'].includes(name)) {
                const map = new Map(Object.entries(value));
                const back = () => { callNow(id, 'set', name, Object.fromEntries(map)); return map; };
                return Object.assign(map, { set: (key: string, next: any) => { Map.prototype.set.call(map, key, next); return back(); }, clear: () => { Map.prototype.clear.call(map); back(); } });
            }
            if (MAPS.includes(name)) return new Map(Object.entries(value));
            if (name === 'calendarEmailsChangedUids') return new Set(value);
            if (name === 'ownBusy') return value ? {} : null;
            if (name === 'busyCache') {
                return {
                    size: Object.keys(value).length,
                    clear: () => callNow(id, 'set', name, null),
                    get: (key: string) => value[key] && { get at() { return value[key]; }, set at(next: number) { callNow(id, 'set', name, { [key]: next }); } },
                };
            }
            // (a field of it set by a test: the whole goes back)
            return value && typeof value === 'object' && !Array.isArray(value)
                ? new Proxy(value, { set: (target, key, next) => { target[key as string] = next; callNow(id, 'set', name, target); return true; } })
                : value;
        };
        const service: any = new Proxy(this as any, {
            get: (_target, name: string | symbol) => {
                if (typeof name === 'symbol' || name === 'then') return undefined;
                if (extra.has(name)) return extra.get(name);
                if (name in own) {
                    const value = own[name];
                    if (!own.accountId || typeof value !== 'function') return value;
                    return (...args: any[]) => runInAccount({ id: own.accountId, tag: accountTag(own.accountId), label: () => service.accountLabel() }, () => value(...args));
                }
                if (FIELDS.has(name)) return field(name);
                return (...args: any[]) => (NOW.has(name) ? callNow(id, name, ...(name === 'recordInvitationEmail' ? [email(args[0])] : args)) : call(id, name, ...args));
            },
            set: (_target, name: string, value) => {
                if (name in own) own[name] = value;
                else if (FIELDS.has(name)) callNow(id, 'set', name, value);
                else { extra.set(name, value); if (typeof value === 'function' && !['notify', 'syncNow'].includes(name)) replaced.add(name); }
                return true;
            },
            deleteProperty: (_target, name) => { extra.delete(name as string); return true; },
            has: (_target, name) => name in own || FIELDS.has(name as string),
        });
        return service;
    }
}
