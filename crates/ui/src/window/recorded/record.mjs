// Records what renderer.js writes, for the Rust window to match (crates/ui/src/window/recorded.rs reads cases.json).
//   node crates/ui/src/window/recorded/record.mjs
// renderer.js and i18n.js run as they are, in a page that is not there: elements that take whatever is written to
// them, a clock that stands still, and dates written as what was asked of them ("Time(1700000000000)"), like the
// stand-ins in util.rs. Texts stay English (no catalog). Nothing here touches plural forms (`tn`): the Rust tests run
// without a browser, whose plural rules `tn!` asks.
import { readFileSync, writeFileSync } from 'node:fs';
import vm from 'node:vm';

const root = new URL('../../../../../', import.meta.url).pathname;
const here = new URL('.', import.meta.url).pathname;
const NOW = 1_700_000_000_000;

const page = `
globalThis.window = globalThis;
const __RealDate = Date;
globalThis.Date = class extends __RealDate {
    constructor(...args) { if (args.length) super(...args); else super(${NOW}); }
    static now() { return ${NOW}; }
    toLocaleTimeString(locale, options) { return (options ? 'Clock(' : 'Time(') + this.getTime() + ')'; }
    toLocaleString(locale, options) { return (options ? 'WeekdayClock(' : 'DateTime(') + this.getTime() + ')'; }
    toLocaleDateString() { return 'Day(' + this.getTime() + ')'; }
    toDateString() { return String(Math.floor(this.getTime() / 86400000)); }
};
const __element = () => {
    const element = {
        hidden: false, textContent: '', className: '', value: '', disabled: false, checked: false, title: '', children: [], dataset: {},
        style: { setProperty() {} },
        classList: { add() {}, remove() {}, toggle() {}, contains: () => false },
        addEventListener() {}, setAttribute() {}, replaceChildren() {}, focus() {}, blur() {}, remove() {},
        appendChild(child) { this.children.push(child); },
        querySelector: () => null, querySelectorAll: () => [], contains: () => false, closest: () => null, matches: () => false,
        getBoundingClientRect: () => ({ width: 0, right: 0, bottom: 0, top: 0 })
    };
    let html = '';
    Object.defineProperty(element, 'innerHTML', { get: () => html, set(value) { html = String(value); element.children = []; } });
    return element;
};
const __byId = new Map();
globalThis.document = {
    getElementById(id) { if (!__byId.has(id)) __byId.set(id, __element()); return __byId.get(id); },
    createElement: () => __element(),
    querySelector: () => __element(),
    querySelectorAll: () => [],
    addEventListener() {},
    activeElement: null,
    documentElement: __element(),
    body: __element()
};
globalThis.addEventListener = () => {};
globalThis.matchMedia = () => ({ matches: false, addEventListener() {} });
globalThis.localStorage = { getItem: () => null, setItem() {}, removeItem() {} };
globalThis.CSS = { escape: (value) => String(value) };
globalThis.innerWidth = 1000;
globalThis.innerHeight = 800;
// The app never answers: the window's own first render waits for good, and the cases below call its functions.
globalThis.bridgeApi = { platform: 'darwin', onNavigate() {}, onStateChanged() {}, getBridgeState: () => new Promise(() => {}) };
`;

/** What is recorded: a name (recorded.rs knows the same ones) and how renderer.js is asked. */
const calls = `
globalThis.__calls = {
    accountDotStatus: (account) => accountDotStatus(account),
    accountDotHtml: (account) => accountDotHtml(account),
    // (as the pill is written into the Overview's markup: a state without a health reads "undefined" there)
    pillOf: (account) => { const pill = pillOf(account); return [String(pill.kind), String(pill.label)]; },
    navTabs: (app) => { navTabsKey = '\\u0000'; renderNavTabs(app); return elements.navCalendarTabs.innerHTML; },
    navAccounts: (app) => { navAccountsHtml = null; renderNavAccounts(app); return elements.navAccountList.innerHTML; },
    accountSwitcher: (app, selected) => { state.selectedAccountId = selected; const container = document.createElement('div'); renderAccountSwitcher(container, app); return container.innerHTML; },
    settingsAccounts: (app) => { settingsAccountsHtml = null; renderSettingsAccounts(app); return elements.settingsAccountList.innerHTML; },
    accountCard: (account, several) => accountCardHtml(account, several),
    calendarList: (calendars, signedIn, account, pending) => {
        for (const id of pending) calendarTogglesPending.add(id);
        lastCalendarListHtml = null;
        renderCalendars(calendars, signedIn, account);
        calendarTogglesPending.clear();
        return elements.calendarList.innerHTML;
    },
    statusPopoverText: (calendar) => { const { title, body, when } = statusPopoverText(calendar); return [String(title), body, when]; },
    describeCalDAVError: (entry, calendars) => describeCalDAVError(entry, calendars),
    renderMarkdown: (text) => renderMarkdown(text),
    withoutTitle: (text) => String(text || '').replace(/^#\\s+Changelog\\s*\\n/, ''),
    formatRelativeTime: (timestamp, midSentence) => formatRelativeTime(timestamp, { midSentence }),
    formatLogTime: (timestamp) => formatLogTime(timestamp),
    formatExpiry: (timestamp) => formatExpiry(timestamp),
    authTarget: (app, reauth) => { state.reauthAccountId = reauth; const target = authTarget(app); return target && [target.id, target.state, target.back]; },
    requestStats: (stats) => { renderRequestStats(stats); return elements.developerStatsList.innerHTML; },
    updateText: (update) => { renderUpdate(update); return elements.updateStatus.textContent; },
    invitationLanguage: (bridgeState) => {
        invitationLanguagesKey = '';
        renderInvitationLanguage(bridgeState);
        const select = elements.settingInvitationLanguage;
        return [select.children.map((option) => [option.value, option.textContent]), select.value];
    },
    newCalendarAddress: (bridgeState) => {
        newCalendarAddressKey = '';
        renderNewCalendarAddress(bridgeState);
        const select = elements.settingNewCalendarAddress;
        return [select.children.map((option) => [option.value, option.textContent]), select.value];
    },
    appLanguage: (bridgeState) => {
        appLanguagesKey = '';
        renderAppLanguage(bridgeState);
        return elements.settingLanguage.children.map((option) => [option.value, option.textContent]);
    },
    calendarEmailsStatusText: (status, after, mode, signedIn) => calendarEmailsStatusText(status, after, mode, signedIn)
};
`;

const source = readFileSync(`${root}typescript/src/renderer/renderer.js`, 'utf8');
// The Changelog button's own line, which no function wraps: recorded by its expression, as long as it stands there.
if (!source.includes(".replace(/^#\\s+Changelog\\s*\\n/, '')")) {
    throw new Error('renderer.js leaves the changelog\'s title out in another way now');
}
const context = vm.createContext({ console });
vm.runInContext(page, context);
vm.runInContext(readFileSync(`${root}typescript/src/renderer/i18n.js`, 'utf8'), context, { filename: 'i18n.js' });
vm.runInContext(source, context, { filename: 'renderer.js' });
vm.runInContext(calls, context);

const cases = [];
const record = (call, ...args) => {
    const result = vm.runInContext(`JSON.stringify(__calls[${JSON.stringify(call)}](...JSON.parse(${JSON.stringify(JSON.stringify(args))})) ?? null)`, context);
    cases.push({ call, args, result: JSON.parse(result) });
};

// ─── The made-up states ──────────────────────────────────────────────────────

const ago = (ms) => NOW - ms;
const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

const calendar = (over = {}) => ({
    protonCalendarId: 'cal-1', slug: 'personal', displayName: 'Personal', color: '#8080FF', description: '', visible: true, removed: false, ctag: 'c1',
    lastPolledAt: ago(30_000), lastSyncedAt: ago(2 * HOUR), readOnly: false, readOnlyReason: null, kind: 'own', syncEnabled: true, lastError: null,
    status: 'ok', statusMessage: null, statusAt: null, syncState: 'idle', queuedManually: false, ...over
});
const account = (over = {}) => ({
    accountId: 'acc-1-abcdef', accountLabel: 'ada@example.org', username: 'ada', health: 'healthy', signedIn: true, verifiedThisRun: true,
    message: 'Everything is in sync', calendars: [calendar()], lastSuccessfulSyncAt: ago(90_000), pendingChanges: 0, waitingEmails: 0,
    syncStats: { totalEvents: 0, syncedEvents: 0, failedEvents: 0, lastDirection: null }, recentCalDAVErrors: [], localCopyNote: null, caldavLogin: null,
    invitationEmailMode: 'live', invitationEmailModeSetting: 'live', invitationEmailAllowlist: [], invitationsSupported: true, recentInvitationEmails: [],
    pendingHumanVerification: null, signInPrompt: null, ...over
});
const email = (over = {}) => ({
    at: ago(10 * MINUTE), method: 'REPLY', kind: 'answer', answer: 'ACCEPTED', from: 'ada@example.org', to: [{ email: 'bob@example.org', name: 'Bob', delivery: 'proton' }],
    subject: 'Accepted: Lunch', eventTitle: 'Lunch', outcome: 'sent', ...over
});
const failed = (over = {}) => ({ at: ago(5 * MINUTE), method: 'PUT', path: '/calendars/ada/personal/lunch.ics', status: 403, message: 'Proton refused the change', ...over });

const calendars = [
    calendar(),
    calendar({ protonCalendarId: 'cal-2', slug: 'work', displayName: 'Work & <Play> "quoted" \'single\'', color: '#FF0000', syncState: 'syncing', status: 'warning', statusMessage: 'Calendar.app asked for <something>', statusAt: ago(3 * MINUTE) }),
    calendar({ protonCalendarId: 'cal-3', slug: 'queued', displayName: 'Queued by hand', syncState: 'queued', queuedManually: true }),
    calendar({ protonCalendarId: 'cal-4', slug: 'queued-auto', displayName: 'Queued by the bridge', syncState: 'queued', queuedManually: false, lastSyncedAt: null }),
    calendar({ protonCalendarId: 'cal-5', slug: 'excluded', displayName: 'Excluded', syncEnabled: false, status: 'off' }),
    calendar({ protonCalendarId: 'cal-6', slug: 'gone', displayName: 'Removed', removed: true, status: 'off', lastPolledAt: null }),
    calendar({ protonCalendarId: 'cal-7', slug: 'failing', displayName: 'Failing', status: 'error', statusMessage: 'The last sync failed: no connection', statusAt: ago(3 * DAY), lastPolledAt: ago(3 * DAY) }),
    calendar({ protonCalendarId: 'cal-8', slug: 'team', displayName: 'Team', kind: 'shared', readOnly: true, readOnlyReason: 'view-only share' }),
    calendar({ protonCalendarId: 'cal-9', slug: 'team-2', displayName: 'Team 2', kind: 'shared', readOnly: true, readOnlyReason: null, lastPolledAt: ago(59 * MINUTE), lastSyncedAt: ago(23 * HOUR) }),
    calendar({ protonCalendarId: 'cal-10', slug: 'feed', displayName: 'A feed', kind: 'subscribed', readOnly: true, readOnlyReason: 'subscribed calendar', syncState: 'syncing' }),
    calendar({ protonCalendarId: 'cal-11', slug: 'holidays', displayName: 'Holidays in Switzerland', kind: 'holidays', readOnly: true, readOnlyReason: 'public holidays', lastPolledAt: ago(4_000) }),
    calendar({ protonCalendarId: 'cal-12', slug: 'no-kind', displayName: 'No kind', kind: undefined, status: undefined }),
    calendar({ protonCalendarId: 'cal-13', slug: 'odd-kind', displayName: 'A kind nobody knows', kind: 'odd' })
];

const accounts = [
    account(),
    account({ accountId: 'acc-2-<&"\'>', accountLabel: 'Bob <bob@example.org> & "Co"', health: 'error', message: 'Proton cannot be reached <now>', calendars }),
    account({ accountId: 'acc-3', accountLabel: null, username: 'cleo', health: 'disconnected', signedIn: false, message: 'Signed out', calendars: [], lastSuccessfulSyncAt: null }),
    account({ accountId: 'acc-4', accountLabel: null, username: null, health: 'connecting', signedIn: false, message: null, calendars: [] }),
    account({ accountId: 'acc-5', health: 'syncing', verifiedThisRun: false, message: 'Syncing…', lastSuccessfulSyncAt: ago(5 * DAY) }),
    account({ accountId: 'acc-6', health: 'connecting', verifiedThisRun: false, message: 'Connecting…' }),
    account({ accountId: 'acc-7', health: 'syncing', calendars: [calendar({ status: 'warning' })] }),
    account({ accountId: 'acc-8', calendars: [calendar({ status: 'warning' }), calendar({ status: 'error', syncEnabled: false }), calendar({ status: 'error', removed: true })] }),
    account({ accountId: 'acc-9', calendars: [calendar({ syncState: 'syncing' })] }),
    account({ accountId: 'acc-10', calendars: [calendar({ status: 'error' })] }),
    account({ accountId: null, health: 'odd', invitationsSupported: false }),
    account({
        accountId: 'acc-12', localCopyNote: 'The local copy is only in memory this run: <the keychain> said no.',
        recentCalDAVErrors: [failed({ app: 'Thunderbird' }), failed({ method: 'DELETE' }), failed({ method: 'REPORT' })]
    }),
    account({
        accountId: 'acc-13', invitationEmailMode: 'dry-run',
        recentInvitationEmails: [
            email(),
            email({ answer: 'TENTATIVE', to: [{ email: 'bob@example.org', name: 'Bob', delivery: 'pgp' }, { email: 'cy@example.org', name: 'Cy' }, { email: 'di@example.org', name: 'Di', delivery: 'carrier pigeon' }], outcome: 'dry-run', detail: 'Nothing was sent <dry run>.' }),
            email({ answer: 'SOMETHING', outcome: 'blocked', at: ago(2 * DAY) }),
            email({ answer: undefined, outcome: 'failed' }),
            email({ kind: 'invitation', method: 'REQUEST', answer: undefined, eventTitle: 'Review & <Retro>', to: [{ email: 'bob@example.org', name: 'Bob', delivery: 'plain' }] }),
            email({ kind: 'update', method: 'REQUEST', answer: undefined, outcome: 'skipped' }),
            email({ kind: 'cancellation', method: 'CANCEL', answer: undefined, outcome: 'note' }),
            email({ kind: 'received', answer: 'DECLINED', from: 'guest@uni.invalid', to: [], outcome: 'applied' }),
            email({ kind: 'received', answer: 'ODD', from: 'guest@uni.invalid', to: [], outcome: 'odd' })
        ]
    }),
    account({ accountId: 'acc-14', invitationEmailMode: 'odd mode', recentInvitationEmails: [email({ kind: 'received', answer: undefined, from: 'guest@uni.invalid', to: [] }), email({ kind: undefined, answer: 'NEEDS-ACTION' })] }),
    account({ accountId: 'acc-15', invitationEmailMode: null, signedIn: false, health: 'error', message: 'Proton ended the session.' })
];

/** An account with only what its name, pill and dot are made of (the lists of accounts read no more). */
const slim = ({ accountId, accountLabel, username, health, signedIn, verifiedThisRun, message, signInPrompt, pendingHumanVerification, calendars: its }) => ({
    accountId, accountLabel, username, health, signedIn, verifiedThisRun, message, signInPrompt, pendingHumanVerification,
    calendars: its.map(({ status, syncEnabled, removed, syncState }) => ({ status, syncEnabled, removed, syncState }))
});
const slimAccounts = accounts.map(slim);

for (const one of accounts) {
    record('accountDotStatus', slim(one));
    record('accountDotHtml', slim(one));
    record('pillOf', slim(one));
    record('accountCard', { ...one, calendars: one.calendars.slice(0, 2) }, false);
    record('accountCard', { ...one, calendars: one.calendars.slice(0, 2) }, true);
}
record('pillOf', {});
record('pillOf', { health: null, signedIn: true });
for (const some of [[], [slimAccounts[0]], [slimAccounts[1]], slimAccounts.slice(0, 2), slimAccounts]) {
    const app = { accounts: some, signingIn: null, addingAccount: false };
    record('navTabs', app);
    record('navAccounts', app);
    record('settingsAccounts', app);
    if (some.length > 1) {
        record('accountSwitcher', app, null);
        record('accountSwitcher', app, some[1].accountId);
        record('accountSwitcher', app, 'gone');
    }
}

// The Calendars page
record('calendarList', [], true, slimAccounts[0], []);
record('calendarList', [], false, slimAccounts[2], []);
record('calendarList', [], false, slimAccounts[3], []);
record('calendarList', [], false, null, []);
record('calendarList', calendars, true, slimAccounts[1], []);
record('calendarList', calendars, true, slimAccounts[1], ['cal-1', 'cal-8']);
record('calendarList', calendars, false, slimAccounts[2], []);
record('calendarList', calendars, false, slimAccounts[3], []);
record('calendarList', calendars, true, null, []);
record('calendarList', [calendars[0], calendar({ protonCalendarId: 'cal-20', status: 'warning', syncState: 'syncing' })], true, slimAccounts[0], []);
record('calendarList', [calendars[4], calendars[5]], true, slimAccounts[0], []);
record('calendarList', [calendars[12]], true, slimAccounts[0], []);
for (const one of calendars) {
    record('statusPopoverText', one);
}

// Requests that failed
const known = [calendar(), calendar({ slug: 'work', displayName: 'Work "quoted"' })];
for (const entry of [
    failed(),
    failed({ method: 'PUT', path: '/calendars/ada/work/' }),
    failed({ method: 'DELETE', path: '/calendars/ada/work' }),
    failed({ method: 'DELETE', path: '/calendars/ada/unknown-slug/x.ics' }),
    failed({ method: 'PROPFIND', path: '/calendars/ada/personal/' }),
    failed({ method: 'REPORT', path: '/calendars/ada/personal/x.ics' }),
    failed({ method: 'GET', path: '/principals/ada/personal/x.ics' }),
    failed({ method: 'MKCALENDAR', path: '/calendars/ada/new/' }),
    failed({ method: 'PROPPATCH', path: '/calendars/ada/personal/x.ics', at: ago(2 * DAY) }),
    failed({ method: 'OPTIONS', path: '/' }),
    failed({ method: 'PUT', path: '', status: 500, message: '' })
]) {
    record('describeCalDAVError', entry, known);
}

// Times
for (const timestamp of [null, 0, NOW, ago(4_999), ago(5_000), ago(59_999), ago(MINUTE), ago(HOUR - 1), ago(HOUR), ago(DAY - 1), ago(DAY), ago(400 * DAY), NOW + HOUR]) {
    record('formatRelativeTime', timestamp, false);
    record('formatRelativeTime', timestamp, true);
}
for (const timestamp of [NOW, ago(HOUR), ago(2 * DAY), NOW + 2 * DAY]) {
    record('formatLogTime', timestamp);
}
for (const timestamp of [null, 0, 1_700_000_600, 1_700_000_600.5]) {
    record('formatExpiry', timestamp);
}

// Whose sign-in the sign-in page shows
const pending = slim(account({ accountId: null, signedIn: false, health: 'connecting' }));
const asking = slim(account({ accountId: 'asks', signedIn: false, signInPrompt: { kind: 'second-factor', totp: true, securityKey: false, wrong: false, background: false, expiresAt: NOW + MINUTE } }));
const verifying = slim(account({ accountId: 'verifies', signedIn: false, pendingHumanVerification: { token: 't', methods: ['captcha'] } }));
for (const [app, reauth] of [
    [{ accounts: [], signingIn: pending, addingAccount: false }, null],
    [{ accounts: [], signingIn: null, addingAccount: false }, null],
    [{ accounts: [slimAccounts[0]], signingIn: pending, addingAccount: true }, null],
    [{ accounts: [slimAccounts[0]], signingIn: null, addingAccount: true }, null],
    [{ accounts: [slimAccounts[0]], signingIn: pending, addingAccount: false }, null],
    [{ accounts: [slimAccounts[0], slimAccounts[2], asking], signingIn: null, addingAccount: false }, 'acc-3'],
    [{ accounts: [slimAccounts[0], verifying, asking], signingIn: null, addingAccount: false }, null],
    [{ accounts: [slimAccounts[0], slimAccounts[2]], signingIn: null, addingAccount: false }, 'acc-3'],
    [{ accounts: [slimAccounts[0], slimAccounts[2]], signingIn: null, addingAccount: false }, 'acc-1-abcdef'],
    [{ accounts: [slimAccounts[0], slimAccounts[2]], signingIn: null, addingAccount: false }, 'gone'],
    [{ accounts: [slimAccounts[0], slimAccounts[2]], signingIn: null, addingAccount: false }, null]
]) {
    record('authTarget', app, reauth);
}

// Developer options: requests to Proton
const stats = (over = {}) => ({
    since: ago(5 * HOUR), requests: 420, lastHour: 37, answers: { 200: 400, 429: 2, network: 3, 'Abc': 1, 422: 14 }, retries: 5, rateLimited: 0, lastRateLimit: null, pausedUntil: null,
    signIns: 1, sessionRenewals: 2, resumedSession: true,
    lastPass: { at: ago(MINUTE), seconds: 1.4, requests: 6, kind: 'changes', changes: 2, decrypted: 2 },
    lastHourPasses: { passes: 40, full: 1, requests: 120, decrypted: 14, changes: 9 },
    decrypt: { decrypted: 310, reused: 1200, cached: 290 },
    cadence: { mode: 'active', intervalMs: 60_000, nextAt: NOW + 30_000 },
    feed: { enabled: true, lastFullAt: ago(3 * HOUR), calendars: 5, following: 4 }, ...over
});
record('requestStats', stats());
record('requestStats', stats({ answers: {}, lastPass: { at: ago(MINUTE), seconds: 12, requests: 60, kind: 'full', changes: 0, decrypted: 0 }, cadence: { mode: 'quiet', intervalMs: 300_000, nextAt: null }, feed: { enabled: true, lastFullAt: null, calendars: 1, following: 0 }, resumedSession: false }));
record('requestStats', stats({ answers: undefined, lastPass: null, lastHourPasses: undefined, decrypt: null, cadence: { mode: 'fixed', intervalMs: 30_000, nextAt: null }, feed: { enabled: false, lastFullAt: null, calendars: 0, following: 0 } }));
record('requestStats', stats({ cadence: undefined, feed: undefined, rateLimited: 3, lastRateLimit: { at: ago(10 * MINUTE), seconds: 30, path: '/calendar/v1' }, pausedUntil: NOW + 20_000 }));
record('requestStats', stats({ rateLimited: 1, lastRateLimit: { at: ago(10 * MINUTE), seconds: 5, path: '/x' }, cadence: { mode: 'active', intervalMs: 90_000, nextAt: null } }));

// Updates
for (const update of [
    null,
    { status: 'unsupported', version: null, percent: null, error: null, checkedAt: null, automatic: true },
    { status: 'idle', automatic: true },
    { status: 'idle', automatic: false },
    { status: 'checking', automatic: true },
    { status: 'up-to-date', automatic: true },
    { status: 'downloading', version: '1.2.3', percent: 42, automatic: true },
    { status: 'downloading', version: null, percent: null, automatic: true },
    { status: 'downloading', version: '1.2.3', percent: 12.5, automatic: true },
    { status: 'downloaded', version: '1.2.3', percent: 100, automatic: true },
    { status: 'error', error: 'GitHub could not be reached', automatic: true },
    { status: 'error', error: null, automatic: false },
    { status: 'odd', automatic: false },
    { automatic: true }
]) {
    record('updateText', update);
}

// The selects
const emailLanguages = [{ code: 'de_DE', name: 'Deutsch' }, { code: 'fr_FR', name: 'Français' }, { code: 'pt_BR', name: 'Português (Brasil)' }];
for (const over of [
    { invitationEmailLanguages: emailLanguages, invitationEmailLanguage: 'proton', protonInviteLanguage: 'de_DE' },
    { invitationEmailLanguages: emailLanguages, invitationEmailLanguage: 'fr_FR', protonInviteLanguage: 'fr' },
    { invitationEmailLanguages: emailLanguages, invitationEmailLanguage: 'nl_NL', protonInviteLanguage: 'pt-PT' },
    { invitationEmailLanguages: emailLanguages, invitationEmailLanguage: '', protonInviteLanguage: 'ja_JP' },
    { invitationEmailLanguages: emailLanguages, invitationEmailLanguage: 'pt_BR', protonInviteLanguage: null },
    { invitationEmailLanguages: [], invitationEmailLanguage: 'de_DE', protonInviteLanguage: 'de_DE' },
    { protonInviteLanguage: null }
]) {
    record('invitationLanguage', over);
}
for (const over of [
    { signedIn: true, accountId: 'a', addresses: ['ada@example.org', 'ada@proton.test'], newCalendarAddress: '' },
    { signedIn: true, accountId: 'a', addresses: ['ada@example.org', 'ada@proton.test'], newCalendarAddress: 'ada@proton.test' },
    { signedIn: true, accountId: 'a', addresses: ['ada@example.org', 'ada@proton.test', 'a&b@example.org'], newCalendarAddress: 'gone@example.org' }
]) {
    record('newCalendarAddress', over);
}
const appLanguages = [{ code: 'en', name: 'English' }, { code: 'de', name: 'Deutsch' }, { code: 'nl', name: 'Nederlands' }];
for (const over of [
    { appLanguages, language: 'de', appLanguage: 'system' },
    { appLanguages, language: 'de', appLanguage: 'de' },
    { appLanguages, language: 'ja', appLanguage: 'system' },
    { appLanguages: [], language: 'en', appLanguage: 'system' },
    { language: 'en' }
]) {
    record('appLanguage', over);
}
record('calendarEmailsStatusText', null, 'leave', 'live', true);
record('calendarEmailsStatusText', { at: NOW, moved: 3, wouldMove: 0, waiting: 1, left: 2, destination: 'Bin' }, 'leave', 'live', true);
record('calendarEmailsStatusText', null, 'trash', 'live', false);
record('calendarEmailsStatusText', null, 'folder', 'dry-run', true);

// The changelog
const changelog = readFileSync(`${root}CHANGELOG.md`, 'utf8');
const sections = changelog.split(/\n(?=## )/);
for (const text of [
    sections.slice(0, 4).join('\n'),
    sections.slice(-3).join('\n'),
    '',
    '# Changelog\n\nText only.',
    'A paragraph\nover two lines, with **bold** and `code <b>`.\n\n- One item\n  wrapped onto a second line\n- Another, with `**no bold**` & more\nUpdating: nothing to do.\n\n### Smaller\n#### Not a heading\n',
    'Text\n- item\r\n\r\n# Title\r\n## Second\r\n-no item\n#no heading\n  - indented\n\t-\ttabbed\n---\n- \n#   \n',
    'a **b** c **d** ***e*** **** ** ** **open',
    '`a` and ``b`` and `c',
    '``b`` and c, a **b `` c** d, `**x**` **`y`** **ü** `é`',
    '<i> "q" \'r\' & `<code>` **<b>**',
    '- **Bold item** with `code`\n\n\n- A second list\ntext\n\ntext after',
    '####### too many\n### \tthree\n# nbsp'
]) {
    record('renderMarkdown', text);
}
for (const text of ['# Changelog\n\n## 1.0\n', '#  Changelog  \n## 1.0\n', '# Changelog', '#Changelog\n', '## 1.0\n# Changelog\n', '# Changelog of things\n', '# Changelog \n \n\t\nText\n', '', changelog.slice(0, 400)]) {
    record('withoutTitle', text);
}

writeFileSync(`${here}cases.json`, `[\n${cases.map((entry) => JSON.stringify(entry)).join(',\n')}\n]\n`);
console.log(`${cases.length} cases`);
process.exit(0);
