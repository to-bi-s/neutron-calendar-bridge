/**
 * The new window (crates/ui, Rust compiled to WebAssembly) against today's (src/renderer, JavaScript). Both get the
 * same fake app, the same clock and the same dice, and are walked through the same states and clicks. After every
 * step the page must be the same: its markup, the state of its controls, the calls it made to the app, and a picture
 * of it.
 *
 *   cargo run -p neutron-ui-build -- target/window-new
 *   npx electron compare/window.harness.js [--shots <folder>] [--only <word>] [--self] [--new <folder>] [--show]
 *
 * --self: today's window against itself (is the comparison itself steady?). --only: the runs whose name has the
 * word. --shots: the pictures of the steps that differ (--all-shots: of every step). --show: the windows are shown
 * (on a slow machine a window that is not shown is drawn late, and its picture can be a frame behind). Exit code 1
 * when anything differs.
 *
 *   npx electron compare/window.harness.js --glass ../target/debug/neutron-glass [--shots <folder>] [--stay]
 *
 * Not a comparison: the new window alone with Herbert's card drawn in glass, without the app (see `glassCard`).
 */
const { app, BrowserWindow, ipcMain, session } = require('electron');
const http = require('node:http');
const { existsSync, mkdirSync, readFileSync, writeFileSync, mkdtempSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { join, resolve, extname, normalize } = require('node:path');

const root = join(__dirname, '..');
const argument = (name) => {
    const at = process.argv.indexOf(name);
    return at > 0 ? process.argv[at + 1] : null;
};
const self = process.argv.includes('--self');
const only = argument('--only');
const shots = argument('--shots') ? resolve(argument('--shots')) : null;
const folders = { old: join(root, 'src/renderer'), new: self ? join(root, 'src/renderer') : resolve(argument('--new') || join(root, '../target/window-new')) };

app.on('window-all-closed', () => undefined);

// ── The fake app ─────────────────────────────────────────────────────────────

/** The moment both windows live in. */
const NOW = Date.UTC(2026, 9, 6, 9, 30, 15);
const LOCALES = { en: 'en-GB', de: 'de-DE', nl: 'nl-NL', fr: 'fr-FR', es: 'es-ES', it: 'it-IT' };
const catalogs = Object.fromEntries(Object.keys(LOCALES).filter((code) => code !== 'en').map((code) => [code, JSON.parse(readFileSync(join(root, 'src/locales', `${code}.json`), 'utf8'))]));
const changelog = readFileSync(join(root, '../CHANGELOG.md'), 'utf8').split('\n').slice(0, 90).join('\n');

const account = (id, label, extra = {}) => ({
    accountId: id,
    accountLabel: label,
    health: 'healthy',
    signedIn: true,
    username: label,
    calendars: [
        { protonCalendarId: `${id}-c1`, slug: `${id}-personal`, displayName: `Personal (${label})`, color: '#6d4aff', kind: 'own', syncEnabled: true, status: 'ok', syncState: 'idle', lastPolledAt: NOW - 60_000, lastSyncedAt: NOW - 3_600_000 },
        { protonCalendarId: `${id}-c2`, slug: `${id}-work`, displayName: `Work <${label}>`, color: '#10b981', kind: 'own', syncEnabled: true, status: 'warning', statusMessage: 'Refused once: "Nope" & more', statusAt: NOW - 400_000, syncState: 'idle', lastPolledAt: NOW - 60_000 },
        { protonCalendarId: `${id}-c3`, slug: `${id}-team`, displayName: 'Team', color: '#ef4444', kind: 'shared', syncEnabled: true, status: 'error', statusMessage: 'Could not be read', statusAt: NOW - 30_000, syncState: id === 'b2' ? 'syncing' : 'queued', queuedManually: id === 'a1', readOnly: true, readOnlyReason: 'shared, view only', lastPolledAt: NOW - 86_400_000 * 3 },
        { protonCalendarId: `${id}-c4`, slug: `${id}-moon`, displayName: 'Moon Phases', color: '#64748b', kind: 'subscribed', syncEnabled: false, status: 'off', syncState: 'idle', readOnly: true, lastPolledAt: null },
        { protonCalendarId: `${id}-c5`, slug: `${id}-holidays`, displayName: 'Holidays in the Netherlands', color: '#f59e0b', kind: 'holidays', syncEnabled: true, status: 'ok', syncState: 'idle', readOnly: true, lastPolledAt: NOW - 7_200_000, removed: id === 'b2' }
    ],
    caldav: { host: '127.0.0.1', port: 31876, username: id === 'a1' ? 'neutron-calendar-bridge' : id, security: 'HTTP', baseUrl: 'http://127.0.0.1:31876', serverPath: `/principals/${id}/` },
    calendarApp: { lastRequestAt: NOW - 20_000, thisRun: true },
    thunderbird: { lastRequestAt: id === 'a1' ? NOW - 120_000 : null, thisRun: id === 'a1' },
    otherClient: id === 'a1' ? { lastRequestAt: null, thisRun: false, name: null } : { lastRequestAt: NOW - 5 * 3_600_000, thisRun: false, name: 'BusyCal' },
    calendarAppAccountName: label ? `Proton (${label})` : 'Proton',
    openAtLogin: false,
    openAtLoginNote: null,
    requestStats: null,
    pollIntervalMs: 60_000,
    eventLookbackDays: 365,
    eventLookaheadDays: 730,
    theme: 'system',
    interface: 'automatic',
    appLanguage: 'en',
    language: 'en',
    appLanguages: [{ code: 'en', name: 'English' }, { code: 'de', name: 'Deutsch' }, { code: 'nl', name: 'Nederlands' }, { code: 'fr', name: 'Français' }, { code: 'es', name: 'Español' }, { code: 'it', name: 'Italiano' }],
    lastSuccessfulSyncAt: NOW - 90_000,
    lastAttemptedSyncAt: NOW - 90_000,
    verifiedThisRun: true,
    message: 'Bridge connected',
    pendingHumanVerification: null,
    pendingChanges: 0,
    waitingEmails: 0,
    signInPrompt: null,
    signInMethod: 'password',
    syncStats: { totalEvents: 12, syncedEvents: 12, failedEvents: 0, lastDirection: 'pull' },
    recentCalDAVErrors: [],
    localCopyNote: null,
    caldavLogin: null,
    appVersion: '1.1.0',
    invitationEmailMode: 'live',
    invitationEmailModeSetting: 'live',
    invitationEmailAllowlist: [],
    invitationEmailLanguage: 'proton',
    invitationEmailLanguages: [{ code: 'en_US', name: 'English' }, { code: 'de_DE', name: 'Deutsch' }],
    protonInviteLanguage: 'en_US',
    invitationsSupported: true,
    developerMode: false,
    applyEmailedAnswers: false,
    emailedAnswersSupported: true,
    recentInvitationEmails: [],
    calendarEmailsAfter: 'leave',
    calendarEmailsFolder: 'Calendar',
    calendarEmailsSupported: true,
    calendarEmailsStatus: null,
    addresses: label ? [label] : [],
    newCalendarAddress: '',
    notifications: true,
    notificationTitles: true,
    autoUpdate: true,
    proUnlocked: false,
    detailedLogging: 'off',
    detailedLoggingUntil: null,
    ...extra
});

const signingIn = (extra = {}) => account(null, null, { signedIn: false, health: 'disconnected', message: 'Signed out', calendars: [], lastSuccessfulSyncAt: null, calendarApp: { lastRequestAt: null, thisRun: false }, ...extra });
const UPDATE = { status: 'idle', version: null, percent: null, error: null, checkedAt: null, automatic: true };

/** A second account with everything that can be wrong, and a first one with emails in its log. */
const busy = () => ({
    accounts: [
        account('a1', 'tobi@proton.test', {
            recentInvitationEmails: [
                { at: NOW - 50_000, kind: 'answer', answer: 'ACCEPTED', method: 'REPLY', from: 'tobi@proton.test', subject: 'Accepted: Lunch', eventTitle: 'Lunch & <Learn>', to: [{ email: 'boss@example.org', name: 'Boss', delivery: 'proton' }, { email: 'guest@uni.invalid', name: '' }], outcome: 'sent' },
                { at: NOW - 3_700_000, kind: 'received', answer: 'DECLINED', method: 'REPLY', from: 'guest@uni.invalid', subject: 'Declined: Retro', eventTitle: 'Retro', to: [{ email: 'tobi@proton.test', name: '' }], outcome: 'applied', detail: 'Recorded by Proton' },
                { at: NOW - 86_500_000, kind: 'invitation', method: 'REQUEST', from: 'tobi@proton.test', subject: 'Invitation: Planning', eventTitle: 'Planning', to: [{ email: 'team@example.org', name: 'Team', delivery: 'pgp' }], outcome: 'failed', detail: 'Proton did not send it' },
                { at: NOW - 86_600_000, kind: 'cancellation', method: 'CANCEL', from: 'tobi@proton.test', subject: 'Cancelled: Planning', eventTitle: 'Planning', to: [{ email: 'team@example.org', name: 'Team', delivery: 'plain' }], outcome: 'dry-run' },
                { at: NOW - 86_700_000, kind: 'update', method: 'REQUEST', from: 'tobi@proton.test', subject: 'Updated: Planning', eventTitle: 'Planning', to: [{ email: 'team@example.org', name: 'Team' }], outcome: 'blocked', detail: 'Not on the allowlist' }
            ]
        }),
        account('b2', 'work@proton.test', {
            health: 'syncing',
            message: 'Syncing 2 calendars…',
            pendingChanges: 2,
            waitingEmails: 1,
            localCopyNote: 'The local copy of your calendars is kept in memory this run.',
            caldavLogin: { since: NOW - 600_000, lastAt: NOW - 30_000, attempts: 3, app: 'Calendar.app', savedPasswordUnreadable: false },
            recentCalDAVErrors: [{ at: NOW - 5000, method: 'PUT', path: '/calendars/b2/b2-work/x.ics', status: 403, message: 'Nope', app: 'Thunderbird' }, { at: NOW - 9000, method: 'DELETE', path: '/calendars/b2/b2-personal/y.ics', status: 500, message: 'Older', partial: true }],
            calendarApp: { lastRequestAt: NOW - 4 * 3_600_000, thisRun: true },
            invitationEmailMode: 'dry-run',
            invitationEmailModeSetting: 'dry-run',
            calendarEmailsAfter: 'folder',
            calendarEmailsStatus: { at: NOW - 100_000, moved: 3, wouldMove: 0, waiting: 2, left: 1, destination: 'Calendar' },
            addresses: ['work@proton.test', 'office@proton.test'],
            newCalendarAddress: '',
            syncStats: { totalEvents: 40, syncedEvents: 38, failedEvents: 2, lastDirection: 'push' }
        })
    ],
    signingIn: null,
    addingAccount: false,
    update: { ...UPDATE }
});

const scenarios = {
    none: () => ({ accounts: [], signingIn: signingIn(), addingAccount: false, update: { ...UPDATE } }),
    one: () => ({ accounts: [account('a1', 'tobi@proton.test')], signingIn: null, addingAccount: false, update: { ...UPDATE } }),
    busy,
    adding: () => ({ ...busy(), signingIn: signingIn(), addingAccount: true }),
    prompt: () => ({ ...busy(), accounts: [busy().accounts[0], account('b2', 'work@proton.test', { signedIn: false, health: 'connecting', message: 'Connecting to Proton…', signInPrompt: { kind: 'second-factor', wrong: false, background: true, expiresAt: NOW + 120_000, totp: true, securityKey: false } })] }),
    mailbox: () => ({ ...scenarios.none(), signingIn: signingIn({ health: 'connecting', message: 'Connecting to Proton…', signInPrompt: { kind: 'mailbox-password', totp: false, securityKey: false, wrong: true, background: false, expiresAt: NOW + 60_000 } }) }),
    captcha: () => ({ ...scenarios.none(), signingIn: signingIn({ health: 'connecting', message: 'Proton asks for a verification.', pendingHumanVerification: { token: 'tok', methods: ['captcha'], expiresAt: Math.floor(NOW / 1000) + 300, title: 'Human Verification', description: 'Prove you are human.' } }) }),
    signedOut: () => ({ ...busy(), accounts: [busy().accounts[0], account('b2', 'work@proton.test', { signedIn: false, health: 'error', message: 'Proton ended the session. Sign in again on the Setup page.' })] }),
    starting: () => ({ ...scenarios.one(), accounts: [account('a1', 'tobi@proton.test', { health: 'connecting', verifiedThisRun: false, message: 'Connecting to Proton…', lastSuccessfulSyncAt: null, syncStats: null })] }),
    pro: () => ({ ...busy(), accounts: busy().accounts.map((entry) => ({ ...entry, proUnlocked: true, developerMode: true, detailedLogging: '24h', detailedLoggingUntil: NOW + 3_600_000, requestStats: { since: NOW - 7_200_000, requests: 420, lastHour: 96, answers: { 200: 410, 422: 8, 429: 2 }, retries: 3, rateLimited: 2, lastRateLimit: { at: NOW - 1_800_000, seconds: 30, path: '/calendar/v1/x' }, pausedUntil: null, signIns: 1, sessionRenewals: 2, resumedSession: true, lastPass: { at: NOW - 90_000, seconds: 1.4, requests: 3, kind: 'changes', changes: 0, decrypted: 0 }, lastHourPasses: { passes: 58, full: 1, requests: 250, decrypted: 81, changes: 4 }, decrypt: { decrypted: 81, reused: 12, cached: 81 }, cadence: { mode: 'quiet', intervalMs: 120_000, nextAt: NOW + 30_000 }, feed: { enabled: true, lastFullAt: NOW - 3_600_000, calendars: 5, following: 4 } },
        calendarEmailsStatus: { at: NOW - 100_000, moved: 0, wouldMove: 4, waiting: 0, left: 0, destination: 'Archive', problem: 'The folder was refused' }, openAtLogin: true, openAtLoginNote: 'macOS has this switched off: System Settings › General › Login Items.' })), update: { ...UPDATE, status: 'downloaded', version: '1.1.1', checkedAt: NOW - 60_000 } })
};

/** One fake app per window, so that the old and the new one start from the same and change it alike. */
const makeWorld = (run) => {
    const world = { state: null, language: run.language, theme: run.theme, calls: [], fail: {} };
    const dress = (state) => {
        for (const entry of [...state.accounts, ...(state.signingIn ? [state.signingIn] : [])]) {
            entry.language = world.language;
            entry.appLanguage = world.language;
            entry.theme = world.theme;
        }
        return state;
    };
    world.show = (name) => {
        world.state = dress(scenarios[name]());
    };
    world.everyAccount = (change) => {
        for (const entry of [...world.state.accounts, ...(world.state.signingIn ? [world.state.signingIn] : [])]) change(entry);
    };
    world.answer = (name, args, changed) => {
        world.calls.push([name, ...args]);
        if (world.fail[name]) {
            const message = world.fail[name];
            delete world.fail[name];
            throw new Error(message);
        }
        const state = world.state;
        const byId = (id) => state.accounts.find((entry) => entry.accountId === id) || state.signingIn || state.accounts[0];
        switch (name) {
            case 'getBridgeState':
                return state;
            case 'getTranslations':
                return { language: world.language, catalog: world.language === 'en' ? {} : catalogs[world.language], locale: LOCALES[world.language] };
            case 'getCalDAVConfig':
                return { host: '127.0.0.1', port: 31876, username: args[0] || 'new', password: 'secret-<&>', security: 'HTTP', baseUrl: 'http://127.0.0.1:31876', serverPath: `/principals/${args[0] || 'new'}/` };
            case 'getCalendars':
                return byId(args[0])?.calendars ?? [];
            case 'getSyncStatus':
                return { lastSuccessfulSyncAt: NOW - 90_000 };
            case 'getChangelog':
                return changelog;
            case 'setUpCalendarApp':
                return { opened: args[0] !== 'b2', error: args[0] === 'b2' ? 'macOS refused the profile' : null };
            case 'checkForUpdates':
                state.update = { ...state.update, status: 'up-to-date', checkedAt: NOW };
                changed();
                return state.update;
            case 'installUpdate':
                return true;
            case 'unlockPro':
                if (args[0] !== 'herbert') return false;
                world.everyAccount((entry) => (entry.proUnlocked = true));
                changed();
                return true;
            case 'updateConfig':
                world.everyAccount((entry) => Object.assign(entry, args[0]));
                if (typeof args[0].appLanguage === 'string') {
                    world.language = args[0].appLanguage === 'system' ? 'en' : args[0].appLanguage;
                    world.everyAccount((entry) => (entry.language = world.language));
                }
                if (typeof args[0].theme === 'string') world.theme = args[0].theme;
                break;
            case 'setOpenAtLogin':
                world.everyAccount((entry) => (entry.openAtLogin = args[0] === true));
                break;
            case 'setCalendarSyncEnabled':
                for (const calendar of byId(args[0]).calendars) if (calendar.protonCalendarId === args[1]) calendar.syncEnabled = args[2];
                break;
            case 'syncCalendar':
                for (const calendar of byId(args[0]).calendars) if (calendar.protonCalendarId === args[1]) calendar.syncState = calendar.syncState === 'queued' ? 'idle' : 'syncing';
                break;
            case 'syncCategory':
                for (const calendar of byId(args[0]).calendars) if ((calendar.kind || 'own') === args[1] && calendar.syncEnabled) calendar.syncState = 'syncing';
                break;
            case 'addAccount':
                state.addingAccount = true;
                state.signingIn = dress({ accounts: [], signingIn: signingIn() }).signingIn;
                break;
            case 'cancelAddAccount':
                state.addingAccount = false;
                state.signingIn = state.accounts.length ? null : state.signingIn;
                break;
            case 'signOut':
                Object.assign(byId(args[0]), { signedIn: false, health: 'disconnected', message: 'Signed out' });
                break;
            case 'removeAccount':
                state.accounts = state.accounts.filter((entry) => entry.accountId !== args[0]);
                break;
            case 'setAccountOrder':
                state.accounts.sort((left, right) => args[0].indexOf(left.accountId) - args[0].indexOf(right.accountId));
                break;
            case 'signIn':
                Object.assign(byId(args[1]), { health: 'connecting', message: 'Connecting to Proton…', username: args[0]?.username });
                break;
            case 'answerSignInPrompt':
            case 'cancelSignInPrompt':
                byId(args[0]).signInPrompt = null;
                break;
            case 'cancelHumanVerification':
            case 'completeHumanVerification':
                world.everyAccount((entry) => (entry.pendingHumanVerification = null));
                break;
            case 'refreshNow':
                break;
            default:
                return null; // openExternal, copyCalDAVPassword, deleteLogs, openHumanVerification, openProfilesSettings, quit
        }
        changed();
        return name === 'refreshNow' ? { lastSuccessfulSyncAt: NOW } : state;
    };
    return world;
};

const API = [
    'signIn', 'completeHumanVerification', 'cancelHumanVerification', 'answerSignInPrompt', 'cancelSignInPrompt', 'addAccount', 'cancelAddAccount', 'signOut', 'removeAccount', 'setAccountOrder', 'getBridgeState',
    'getCalendars', 'getCalDAVConfig', 'refreshNow', 'setUpCalendarApp', 'openProfilesSettings', 'getTranslations', 'setOpenAtLogin', 'setCalendarSyncEnabled', 'getSyncStatus', 'openHumanVerification', 'openExternal',
    'updateConfig', 'syncCalendar', 'syncCategory', 'getChangelog', 'checkForUpdates', 'installUpdate', 'deleteLogs', 'copyCalDAVPassword', 'unlockPro', 'quit'
];

/** The same clock, the same dice and the fake app, before the page's own code runs. */
const preload = (platform) => `const { ipcRenderer } = require('electron');
const RealDate = Date;
class FixedDate extends RealDate {
    constructor(...args) { if (args.length === 0) super(${NOW}); else super(...args); }
    static now() { return ${NOW}; }
}
window.Date = FixedDate;
let seed = 20261006;
Math.random = () => { seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
window.confirm = () => true;
// 2.0.0: Herbert's surroundings (flowers, snow, feasts, the night sky) are new in the Rust window and have no
// counterpart in the old one, so the comparison runs without them. To look at them in the new window:
// HERBERT_NATURE=on [HERBERT_DAY=2027-04-03T10] npx electron compare/window.harness.js --only flows --shots <folder> --all-shots
try { localStorage.setItem('herbert-nature', ${JSON.stringify(process.env.HERBERT_NATURE || 'off')}); ${process.env.HERBERT_DAY ? `localStorage.setItem('herbert-day', ${JSON.stringify(process.env.HERBERT_DAY)});` : "localStorage.removeItem('herbert-day');"} } catch {}
// The page's timers run on a clock the comparison moves (window.__advance), so that both windows have done the same
// when they are looked at; pictures per second and smooth scrolling would depend on the machine's own pace.
// (The real ones stay at hand for the comparison itself: it waits for a drawn picture before it takes one.
// Both answer whether the window has drawn in that time: a busy machine may not get to it, and then the picture
// would still be the one from before.)
const realFrame = window.requestAnimationFrame.bind(window);
const realTimeout = window.setTimeout.bind(window);
window.__frame = () => new Promise((done) => { realTimeout(() => done(false), 200); realFrame(() => realFrame(() => realTimeout(() => done(true), 30))); });
window.__drawn = () => new Promise((done) => { realTimeout(() => done(false), 400); realFrame(() => realFrame(() => realTimeout(() => done(true), 30))); });
let clock = 0;
let lastTimer = 0;
const timers = new Map();
const later = (run, ms, args, every) => { lastTimer += 1; timers.set(lastTimer, { at: clock + ms, run, args, every }); return lastTimer; };
window.setTimeout = (run, ms = 0, ...args) => later(run, Math.max(0, Number(ms) || 0), args, null);
window.setInterval = (run, ms = 0, ...args) => later(run, Math.max(1, Number(ms) || 0), args, Math.max(1, Number(ms) || 0));
window.clearTimeout = window.clearInterval = (id) => void timers.delete(id);
window.requestAnimationFrame = (run) => later(() => run(clock), 16, [], null);
window.cancelAnimationFrame = window.clearTimeout;
performance.now = () => clock;
window.__advance = (ms) => {
    const until = clock + ms;
    for (;;) {
        let next = null;
        for (const [id, timer] of timers) if (timer.at <= until && (!next || timer.at < next[1].at || (timer.at === next[1].at && id < next[0]))) next = [id, timer];
        if (!next) break;
        const [id, timer] = next;
        clock = Math.max(clock, timer.at);
        if (timer.every) timer.at = clock + timer.every;
        else timers.delete(id);
        try { timer.run(...timer.args); } catch (error) { console.error(error); }
    }
    clock = until;
};
const atOnce = (options) => (options && typeof options === 'object' && options.behavior === 'smooth' ? { ...options, behavior: 'instant' } : options);
for (const name of ['scrollIntoView', 'scrollTo', 'scrollBy', 'scroll']) {
    const original = Element.prototype[name];
    Element.prototype[name] = function (options, ...rest) { return original.call(this, atOnce(options), ...rest); };
}
const api = { platform: ${JSON.stringify(platform)} };
// (An error arrives as the app's plain sentence, as it does in the Rust app; Electron wrapped it, and today's window
// showed that wrapper in one place, under the field for a code.)
const plain = (error) => { throw new Error(String(error && error.message).replace(/^Error invoking remote method '[^']+': (?:\\w*Error: )?/, '')); };
for (const name of ${JSON.stringify(API)}) api[name] = (...args) => ipcRenderer.invoke('fake', name, args).catch(plain);
api.onNavigate = (callback) => ipcRenderer.on('navigate', (_event, page, accountId) => callback(page, accountId));
api.onStateChanged = (callback) => ipcRenderer.on('state-changed', () => callback());
window.bridgeApi = api;
`;

// ── The steps ────────────────────────────────────────────────────────────────

const show = (name) => ({ name: `state ${name}`, change: (world) => world.show(name) });
const go = (page, accountId = null) => ({ name: `page ${page}${accountId ? ` of ${accountId}` : ''}`, navigate: [page, accountId] });
const script = (name, code, wait) => ({ name, code, wait });
const click = (selector, nth = 0) => script(`click ${selector}${nth ? ` [${nth}]` : ''}`, `(() => { const found = document.querySelectorAll(${JSON.stringify(selector)})[${nth}]; if (!found) return 'missing'; found.click(); return 'ok'; })()`);
const choose = (selector, value) => script(`choose ${value} in ${selector}`, `(() => { const found = document.querySelector(${JSON.stringify(selector)}); if (!found) return 'missing'; found.value = ${JSON.stringify(value)}; found.dispatchEvent(new Event('change', { bubbles: true })); return 'ok'; })()`);
const type = (selector, value) => script(`type into ${selector}`, `(() => { const found = document.querySelector(${JSON.stringify(selector)}); if (!found) return 'missing'; found.focus(); found.value = ${JSON.stringify(value)}; found.dispatchEvent(new Event('input', { bubbles: true })); return 'ok'; })()`);
const submit = (selector) => script(`submit ${selector}`, `(() => { const found = document.querySelector(${JSON.stringify(selector)}); if (!found) return 'missing'; found.requestSubmit(); return 'ok'; })()`);
const hover = (selector, kind = 'mouseover') => script(`${kind} ${selector}`, `(() => { const found = document.querySelector(${JSON.stringify(selector)}); if (!found) return 'missing'; found.dispatchEvent(new MouseEvent(${JSON.stringify(kind)}, { bubbles: true, relatedTarget: document.body })); return 'ok'; })()`);
const key = (name, options = {}) => script(`key ${name}`, `(() => { (document.activeElement || document.body).dispatchEvent(new KeyboardEvent('keydown', { key: ${JSON.stringify(name)}, bubbles: true, ...${JSON.stringify(options)} })); return 'ok'; })()`);
const failing = (call, message) => ({ name: `${call} will fail`, change: (world) => (world.fail[call] = message) });

/** Every page once, without an account and with two. */
const tour = [show('none'), show('busy'), go('overview'), go('calendars', 'a1'), go('calendars', 'b2'), go('setup'), go('settings'), go('info')];

/** What can be clicked, chosen and typed, one after the other. */
const flows = [
    // Signing in.
    show('none'),
    type('#username', 'tobi@proton.test'),
    type('#password', 'not-a-real-one'),
    failing('signIn', 'Incorrect login credentials. Please try again.'),
    submit('#login-form'),
    submit('#login-form'),
    show('captcha'),
    click('#open-human-verification'),
    click('#complete-human-verification'),
    show('mailbox'),
    type('#sign-in-prompt-input', 'x'),
    failing('answerSignInPrompt', 'The code is not right.'),
    submit('#sign-in-prompt-form'),
    submit('#sign-in-prompt-form'),
    show('mailbox'),
    click('#sign-in-prompt-cancel'),
    // One account, starting up.
    show('starting'),
    show('one'),
    go('settings'),
    go('calendars'),
    go('overview'),
    // Two accounts.
    show('busy'),
    click('#refresh-button'),
    click('.nav-account-row', 1),
    click('[data-go-to="setup"]'),
    go('overview'),
    click('.nav-item[data-page="calendars"]', 1),
    click('.calendar-sync-toggle'),
    click('.calendar-sync-toggle', 3),
    click('[data-sync-calendar]'),
    click('[data-sync-group]'),
    hover('[data-status-calendar]'),
    hover('[data-status-calendar]', 'mouseout'),
    click('[data-status-calendar]', 1),
    key('Escape'),
    click('[data-status-calendar]', 2),
    click('.calendar-name'),
    hover('.sync-control[data-hint]'),
    hover('.sync-control[data-hint]', 'mouseout'),
    go('calendars', 'a1'),
    click('[data-sync-calendar]', 1),
    // Setup.
    go('setup'),
    click('[data-select-account]', 1),
    click('#set-up-calendar-app'),
    click('[data-select-account]'),
    click('#set-up-calendar-app'),
    click('#open-profiles-settings'),
    click('#toggle-manual-setup'),
    click('#copy-caldav-password'),
    click('#detail-password'),
    click('#toggle-manual-setup'),
    script('open the details', `(() => { for (const details of document.querySelectorAll('#page-setup details')) details.open = true; return 'ok'; })()`),
    click('[data-href]'),
    // Settings.
    go('settings'),
    click('[data-move-account="down"]'),
    click('[data-move-account="up"]', 1),
    choose('#setting-poll-interval', '300000'),
    choose('#setting-lookback', '30'),
    choose('#setting-lookahead', '365'),
    click('#setting-theme [data-value="dark"]'),
    click('#setting-theme [data-value="light"]'),
    click('#setting-interface [data-value="simple"]'),
    click('#setting-interface [data-value="automatic"]'),
    choose('#setting-invitation-language', 'de_DE'),
    choose('#setting-calendar-emails', 'folder'),
    type('#setting-calendar-emails-folder', 'Kalender'),
    script('leave the folder field', `(() => { const found = document.querySelector('#setting-calendar-emails-folder'); if (!found) return 'missing'; found.dispatchEvent(new Event('change', { bubbles: true })); found.blur(); return 'ok'; })()`),
    choose('#setting-new-calendar-address', 'work@proton.test'),
    click('#open-at-login'),
    click('#setting-notifications'),
    click('#setting-notification-titles'),
    click('#setting-auto-update'),
    click('#setting-developer-mode'),
    click('#setting-send-emails'),
    click('#setting-send-emails'),
    choose('#setting-detailed-logging', '24h'),
    click('#delete-logs'),
    click('#setting-pro'),
    type('#pro-password', 'wrong'),
    submit('#pro-unlock'),
    click('#setting-pro'),
    click('#pro-unlock-cancel'),
    click('#setting-pro'),
    type('#pro-password', 'herbert'),
    submit('#pro-unlock'),
    click('#setting-pro'),
    click('[data-select-account]', 1),
    click('[data-sign-out-account]'),
    click('[data-reauth-account]'),
    click('#cancel-add-account'),
    go('settings'),
    click('[data-remove-account]', 1),
    click('#add-account-settings'),
    click('#cancel-add-account'),
    choose('#setting-language', 'de'),
    choose('#setting-language', 'en'),
    // Info.
    go('info'),
    click('#open-changelog'),
    click('#close-changelog'),
    click('#check-for-updates'),
    show('pro'),
    click('#install-update'),
    go('settings'),
    go('overview'),
    // The side panel, other states, and out.
    script('drag the side panel', `(() => { const edge = document.querySelector('#sidebar-resizer'); if (!edge) return 'missing'; const at = (kind, x) => edge.dispatchEvent(new PointerEvent(kind, { bubbles: true, button: 0, clientX: x, pointerId: 1 })); at('pointerdown', 251); at('pointermove', 330); at('pointerup', 330); return 'ok'; })()`),
    script('put the side panel back', `(() => { const edge = document.querySelector('#sidebar-resizer'); if (!edge) return 'missing'; edge.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })); return 'ok'; })()`),
    show('signedOut'),
    go('calendars', 'b2'),
    click('[data-reauth-account]'),
    show('prompt'),
    go('overview'),
    show('adding'),
    click('#add-account-button'),
    click('#cancel-add-account'),
    show('busy'),
    click('#add-account-button'),
    click('#quit-button')
];

const LANGUAGES = Object.keys(LOCALES);
const runs = [
    ...LANGUAGES.flatMap((language) => ['light', 'dark'].map((theme) => ({ name: `pages ${language} ${theme}`, platform: 'darwin', language, theme, steps: tour }))),
    { name: 'pages linux', platform: 'linux', language: 'en', theme: 'light', steps: tour },
    { name: 'pages win32', platform: 'win32', language: 'de', theme: 'dark', steps: tour },
    // (The flows unlock the Pro Version, and Herbert's card needs its full room to be the same in both windows: in
    // a short side panel today's window has two sizes for it and then none, the new one makes it smaller step by
    // step (2.0.0, on purpose). In a window of 720 he was hidden in both, and never compared at all.)
    { name: 'flows', platform: 'darwin', language: 'en', theme: 'light', steps: flows, height: 900 },
    { name: 'flows linux', platform: 'linux', language: 'en', theme: 'system', steps: flows, height: 900 }
].filter((run) => !only || run.name.includes(only));

// ── Running them ─────────────────────────────────────────────────────────────

const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.svg': 'image/svg+xml', '.wasm': 'application/wasm', '.png': 'image/png', '.json': 'application/json' };
const serve = () =>
    new Promise((done) => {
        const server = http.createServer((request, response) => {
            const [, side, ...rest] = decodeURIComponent(new URL(request.url, 'http://x').pathname).split('/');
            const file = normalize(join(folders[side] || '', rest.join('/') || 'index.html'));
            if (!folders[side] || !file.startsWith(folders[side]) || !existsSync(file)) {
                response.writeHead(404).end();
                return;
            }
            response.writeHead(200, { 'Content-Type': TYPES[extname(file)] || 'application/octet-stream', 'Cache-Control': 'no-store' }).end(readFileSync(file));
        });
        server.listen(0, '127.0.0.1', () => done(server));
    });

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

/** What the page is, beyond what a picture shows. */
const SNAPSHOT = `(() => {
    const page = document.documentElement.cloneNode(true);
    for (const gone of page.querySelectorAll('script, link[rel="stylesheet"]')) gone.remove();
    const body = page.querySelector('body');
    const controls = [...document.querySelectorAll('input, select, textarea, button, details, dialog')].map((control) => [control.id || control.className || control.tagName, control.value ?? null, control.checked ?? null, control.disabled ?? null, control.open ?? null]);
    const active = document.activeElement;
    return {
        page: [...document.documentElement.attributes].map((attribute) => attribute.name + '=' + attribute.value).sort().join(' '),
        markup: body.innerHTML.replace(/\\s+$/, ''),
        controls: JSON.stringify(controls),
        active: active ? active.tagName + '#' + active.id + '.' + active.className : '',
        scroll: [...document.querySelectorAll('*')].filter((element) => element.scrollTop > 0).map((element) => (element.id || element.className) + ':' + element.scrollTop).join(' ')
    };
})()`;

const READS = ['getBridgeState', 'getCalDAVConfig', 'getCalendars', 'getSyncStatus', 'getTranslations'];
/**
 * A picture may differ in a few pixels from one run of the same window to the next (the edge of a focus ring), and in
 * some more by a shade nobody sees: the rounded corners of the sidebar's boxes came out 1 to 3 levels of 255 apart in
 * about 28 pixels on CI, in a different step each time, and on a Mac's sharp screen two hairlines and some text came
 * out one level apart in 691 of 2.9 million pixels. So a few pixels may differ clearly, and one in a thousand faintly;
 * a colour that is slightly off on a button or a card shows in more pixels than that.
 */
const FEW_PIXELS = 24;
const FAINT = 3;
const FAINT_SHARE = 1 / 1000;
/** How often a step waits again for the window to draw before it takes the picture anyway (each wait is 0.4 s). */
const WAITS = 12;
/** How often the window had not drawn in the time allowed (told at the end with --verbose). */
let late = 0;
// (2.0.0: the new window's side panel is 283 px wide and at least 235, at Tobi's wish; the old one's is 251 and at
// least 200. The new window reads these numbers from its style sheet, so here it is given the old ones.)
const STILL = '*, *::before, *::after { animation: none !important; transition: none !important; caret-color: transparent !important; } :root { --sidebar-min: 200px !important; --sidebar-default: 251px !important; }';

async function walk(side, run, base, dir) {
    const world = makeWorld(run);
    world.show('none');
    const preloadFile = join(dir, `preload-${side}-${run.platform}.js`);
    writeFileSync(preloadFile, preload(run.platform));
    await session.defaultSession.clearStorageData();
    const window = new BrowserWindow({ show: process.argv.includes('--show'), width: 1060, height: Number(argument('--height')) || run.height || 720, webPreferences: { contextIsolation: false, nodeIntegration: false, sandbox: false, backgroundThrottling: false, preload: preloadFile } });
    const errors = [];
    window.webContents.on('console-message', (event) => {
        if (event.level === 'error') errors.push(event.message);
    });
    window.webContents.on('render-process-gone', (_event, details) => errors.push(`the page's process is gone: ${details.reason}`));
    let lastCall = 0;
    const handler = (event, name, args) => {
        lastCall = Date.now();
        return world.answer(name, args, () => setImmediate(() => !window.isDestroyed() && window.webContents.send('state-changed')));
    };
    /** Until the page has asked nothing for a moment. */
    const quiet = async () => {
        do await sleep(40);
        while (Date.now() - lastCall < 40);
    };
    ipcMain.removeHandler('fake');
    ipcMain.handle('fake', handler);
    await window.loadURL(`${base}/${side}/index.html`);
    await window.webContents.insertCSS(STILL);
    await quiet();
    const seen = [];
    for (const step of [{ name: 'start' }, ...run.steps]) {
        world.calls = [];
        let outcome = 'ok';
        // Every step starts at the top. A page that stays scrolled while its content changes is put back by the web
        // view whenever it next lays the page out, and when that is depends on the machine, not on the window's code.
        await window.webContents.executeJavaScript("for (const scrolled of document.querySelectorAll('*')) if (scrolled.scrollTop) scrolled.scrollTop = 0;", true);
        if (step.change) {
            step.change(world);
            if (!step.name.endsWith('will fail')) window.webContents.send('state-changed');
        }
        if (step.navigate) window.webContents.send('navigate', ...step.navigate);
        if (step.code) outcome = await window.webContents.executeJavaScript(step.code, true).catch((error) => `threw: ${error.message}`);
        // Time passes in the page in slices; after each, the page gets to finish what it asked of the app.
        await quiet();
        for (let slice = 0; slice < 8; slice += 1) {
            await window.webContents.executeJavaScript('window.__advance(50)', true);
            await quiet();
        }
        const snapshot = await window.webContents.executeJavaScript(SNAPSHOT, true);
        // (the picture of what the page is now, not of the frame before: on GitHub's machine a picture once showed
        // Herbert's head before the tilt that the page already had, because the window had not drawn in the time
        // allowed. So it waits until the window has drawn, a few times over if need be.)
        for (let tries = 0; tries < WAITS; tries += 1) {
            if (await window.webContents.executeJavaScript('window.__drawn()', true)) break;
            late += 1;
        }
        // (and a settled one: taken again a frame later until two in a row are the same, so that a repaint under way,
        // a focus ring fading in, is not compared with a finished one. Two pictures with no frame drawn between them
        // say nothing, so those do not count.)
        let picture = await window.webContents.capturePage();
        for (let again = 0; again < 6; again += 1) {
            const drew = await window.webContents.executeJavaScript('window.__frame()', true);
            if (!drew) late += 1;
            const next = await window.webContents.capturePage();
            const same = drew && pixelsApart(picture, next) === 0;
            picture = next;
            if (same) break;
        }
        // (What the page reads, and how often, is its own business; what it does is compared.)
        const acts = world.calls.filter(([name]) => !READS.includes(name));
        seen.push({ name: step.name, outcome, ...snapshot, calls: JSON.stringify(acts), picture, errors: errors.splice(0) });
    }
    window.destroy();
    return seen;
}

/** Where two texts part, with a little of both around it. */
const parting = (left, right) => {
    let at = 0;
    while (at < left.length && at < right.length && left[at] === right[at]) at += 1;
    const around = (text) => JSON.stringify(text.slice(Math.max(0, at - 90), at + 160));
    return `at ${at}\n      old: ${around(left)}\n      new: ${around(right)}`;
};

/** How many pixels differ by more than `beyond` levels in one of their colours (-1: the pictures have different sizes). */
const pixelsApart = (left, right, beyond = 0) => {
    const [a, b] = [left.toBitmap(), right.toBitmap()];
    if (a.length !== b.length) return -1;
    let apart = 0;
    for (let at = 0; at < a.length; at += 4) if (Math.abs(a[at] - b[at]) > beyond || Math.abs(a[at + 1] - b[at + 1]) > beyond || Math.abs(a[at + 2] - b[at + 2]) > beyond) apart += 1;
    return apart;
};

// ── Herbert's card in glass, in the new window ───────────────────────────────

/**
 * `--glass <the neutron-glass program> [--shots <folder>] [--height 820] [--stay]`: the new window alone, with the
 * Pro Version on and real time, and in the app's place what the app does for Herbert's card in glass
 * (crates/app/src/glass.rs): it starts the program when the page says where the card stands, passes on what happens
 * in the window, and hands the pictures to the page. For looking at the card where there is no app with an account:
 * it takes pictures of the window (his card as it comes, the pointer on him, a click, a low window, the light
 * window, glass switched off and on again) and says how much of a processor the program took. --stay leaves the
 * window open afterwards.
 */
const glassPreload = (platform) => `const { ipcRenderer } = require('electron');
window.bridgeApi = { platform: ${JSON.stringify(platform)} };
window.__TAURI_INTERNALS__ = {
    invoke: (command, given) => command === 'glass_frame'
        ? ipcRenderer.invoke('glass-frame', Boolean(given && given.whole)).then((bytes) => bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength))
        : ipcRenderer.invoke('fake', given.name, given.args)
};
for (const [heard, call] of [['navigate', 'navigate'], ['state-changed', 'stateChanged'], ['herbert-changed', 'herbertChanged']]) ipcRenderer.on(heard, (_event, ...args) => window.__neutron && window.__neutron[call](...args));
`;

const glassCard = async (base, dir) => {
    const { spawn, execFileSync } = require('node:child_process');
    const program = resolve(argument('--glass'));
    const world = makeWorld({ platform: 'darwin', language: 'en', theme: 'dark' });
    world.show('pro');
    world.everyAccount((entry) => Object.assign(entry, { theme: 'dark', health: 'healthy', message: 'Bridge connected', pendingChanges: 0 }));
    const preloadFile = join(dir, 'preload-glass.js');
    writeFileSync(preloadFile, glassPreload('darwin'));
    const window = new BrowserWindow({ show: true, width: 1060, height: Number(argument('--height')) || 820, webPreferences: { contextIsolation: false, nodeIntegration: false, sandbox: false, preload: preloadFile } });
    window.webContents.on('console-message', (event) => event.level === 'error' && console.log(`the page reports: ${event.message}`));
    const tell = (what, ...args) => !window.isDestroyed() && window.webContents.send(what, ...args);

    // What the app keeps of the program and its pictures.
    let [child, on, pictures, waiting, starts] = [null, true, null, [], 0];
    const news = () => waiting.splice(0).forEach((wake) => wake());
    const say = (message) => child && child.stdin.writable && child.stdin.write(`${JSON.stringify(message)}\n`);
    const drawn = (frame, part) => {
        const whole = frame.width * frame.height * 4;
        if (pictures.place !== frame.place || pictures.size[0] !== frame.width || pictures.size[1] !== frame.height || !pictures.pixels) {
            if (frame.w !== frame.width || frame.h !== frame.height) return;
            Object.assign(pictures, { place: frame.place, size: [frame.width, frame.height], pixels: Buffer.from(part), fresh: [0, 0, frame.width, frame.height] });
        } else if (pictures.pixels.length === whole) {
            for (let line = 0; line < frame.h; line += 1) part.copy(pictures.pixels, ((frame.y + line) * frame.width + frame.x) * 4, line * frame.w * 4, (line + 1) * frame.w * 4);
            const [x, y, w, h] = pictures.fresh || [frame.x, frame.y, frame.w, frame.h];
            const [left, top, right, bottom] = [Math.min(x, frame.x), Math.min(y, frame.y), Math.max(x + w, frame.x + frame.w), Math.max(y + h, frame.y + frame.h)];
            pictures.fresh = [left, top, right - left, bottom - top];
        }
        news();
    };
    const start = () => {
        starts += 1;
        pictures = { place: 0, size: [0, 0], pixels: null, fresh: null, bubble: null, points: false, told: true, ended: false };
        const begun = spawn(program, [], { stdio: ['pipe', 'pipe', 'inherit'] });
        child = begun;
        let [rest, frame] = [Buffer.alloc(0), null];
        begun.stdout.on('data', (data) => {
            rest = Buffer.concat([rest, data]);
            for (;;) {
                if (frame) {
                    if (rest.length < frame.bytes) return;
                    drawn(frame, rest.subarray(0, frame.bytes));
                    [rest, frame] = [rest.subarray(frame.bytes), null];
                    continue;
                }
                const end = rest.indexOf(10);
                if (end < 0) return;
                const line = rest.subarray(0, end).toString();
                rest = rest.subarray(end + 1);
                let said = null;
                try { said = JSON.parse(line); } catch { continue; }
                if (said.frame) frame = said.frame;
                else if (said.over) { Object.assign(pictures, { bubble: said.over.bubble, points: said.over.points === true, told: false }); news(); }
                else if (said.call) begun.stdin.write(`${JSON.stringify({ answer: said.call, ok: world.answer(said.name, [], () => undefined) })}\n`);
                else console.log(`the glass program says: ${line}`);
            }
        });
        begun.on('exit', (code) => {
            console.log(`the glass program has ended (${code})`);
            if (child === begun) { child = null; pictures.ended = true; news(); tell('herbert-changed'); }
        });
    };
    const close = () => {
        if (!child) return;
        const was = child;
        child = null;
        was.stdin.write('{"quit":true}\n');
        setTimeout(() => was.kill(), 400);
        if (pictures) pictures.ended = true;
        news();
    };
    const answer = (part) => {
        const [x, y, w, h] = part || [0, 0, 0, 0];
        const out = Buffer.alloc(48 + w * h * 4);
        [(pictures.bubble ? 1 : 0) | (pictures.points ? 2 : 0) | (pictures.ended ? 4 : 0), pictures.place, pictures.size[0], pictures.size[1], x, y, w, h].forEach((number, at) => out.writeUInt32LE(number, at * 4));
        (pictures.bubble || [0, 0, 0, 0]).forEach((number, at) => out.writeFloatLE(number, 32 + at * 4));
        for (let line = 0; line < h; line += 1) pictures.pixels.copy(out, 48 + line * w * 4, ((y + line) * pictures.size[0] + x) * 4, ((y + line) * pictures.size[0] + x + w) * 4);
        pictures.told = true;
        return out;
    };
    ipcMain.removeHandler('fake');
    ipcMain.handle('fake', (_event, name, args) => {
        if (name === 'herbertGlass') {
            if (!on) return false;
            if (!child && args[0]) start();
            if (child) say({ place: args[0] });
            return true;
        }
        if (name === 'herbertGlassSaw') return void say(args[0]);
        const answered = world.answer(name, args, () => setImmediate(() => tell('state-changed')));
        if (name === 'updateConfig' && typeof args[0]?.interface === 'string') {
            on = args[0].interface !== 'simple';
            world.everyAccount((entry) => (entry.interface = args[0].interface));
            if (!on) close();
            tell('herbert-changed');
        }
        return answered;
    });
    ipcMain.handle('glass-frame', async (_event, whole) => {
        const until = Date.now() + 10_000;
        for (;;) {
            if (pictures) {
                if (whole && pictures.pixels) pictures.fresh = [0, 0, ...pictures.size];
                whole = false;
                if (pictures.ended) { const said = answer(null); pictures = null; return said; }
                if (pictures.fresh || !pictures.told) { const part = pictures.fresh; pictures.fresh = null; return answer(part); }
            }
            if (Date.now() >= until) return pictures ? answer(null) : Buffer.alloc(48);
            await new Promise((wake) => { waiting.push(wake); setTimeout(wake, until - Date.now()); });
        }
    });

    await window.loadURL(`${base}/new/index.html`);
    const folder = shots || join(dir, 'glass');
    mkdirSync(folder, { recursive: true });
    let taken = 0;
    const picture = async (name) => {
        taken += 1;
        const file = join(folder, `${String(taken).padStart(2, '0')}-${name}.png`);
        writeFileSync(file, (await window.webContents.capturePage()).toPNG());
        console.log(file);
    };
    const mouse = (type, x, y, more = {}) => window.webContents.sendInputEvent({ type, x, y, button: 'left', clickCount: 1, ...more });
    const page = (code) => window.webContents.executeJavaScript(code, true);
    const used = () => { try { return child ? execFileSync('ps', ['-o', '%cpu=', '-p', String(child.pid)]).toString().trim() : 'not running'; } catch { return '?'; } };
    const home = () => page("(() => { const at = document.getElementById('herbert-home').getBoundingClientRect(); return [at.left, at.top, at.width, at.height].map(Math.round); })()");
    await sleep(4000);
    const [left, top, wide, high] = await home();
    console.log(`his card's home in the page: ${wide} by ${high} at ${left}, ${top}; a glass card: ${await page("Boolean(document.querySelector('canvas.herbert-glass'))")}; the program takes ${used()} % of a processor`);
    await picture('as-it-comes');
    mouse('mouseMove', 900, 120);
    await sleep(1500);
    await picture('the-pointer-far-right-and-up');
    mouse('mouseMove', left + wide / 2, top + high * 0.55);
    await sleep(300);
    mouse('mouseDown', left + wide / 2, top + high * 0.55);
    mouse('mouseUp', left + wide / 2, top + high * 0.55);
    await sleep(1600);
    await picture('a-click-on-him');
    console.log(`while he moves: ${used()} % of a processor`);
    await sleep(6000);
    for (const height of [700, 640, 600]) {
        window.setContentSize(1060, height);
        await sleep(1500);
        await picture(`window-${height}-high`);
    }
    window.setContentSize(1060, Number(argument('--height')) || 820);
    await page("document.querySelector('.nav-item[data-page=settings]').click()");
    await sleep(600);
    await page("document.querySelector('#setting-theme [data-value=light]').click()");
    await sleep(2000);
    await picture('light-window');
    await page("document.getElementById('setting-herbert-glass').click()");
    await sleep(2500);
    await picture('glass-switched-off');
    console.log(`switched off: the program is ${used()}`);
    await page("document.getElementById('setting-herbert-glass').click()");
    await sleep(4000);
    await picture('glass-switched-on-again');
    await page("document.querySelector('#setting-theme [data-value=dark]').click()");
    await sleep(8000);
    console.log(`at rest: ${used()} % of a processor; the program was started ${starts} times`);
    if (process.argv.includes('--stay')) return;
    close();
    await sleep(600);
    app.exit(0);
};

const main = async () => {
    if (!existsSync(join(folders.new, 'index.html'))) {
        console.error(`The new window is not built: ${folders.new}\n  cargo run -p neutron-ui-build -- target/window-new`);
        app.exit(1);
        return;
    }
    const server = await serve();
    const base = `http://127.0.0.1:${server.address().port}`;
    const dir = mkdtempSync(join(tmpdir(), 'neutron-window-'));
    if (argument('--glass')) return glassCard(base, dir);
    let different = 0;
    let steps = 0;
    const missing = new Set();
    for (const run of runs) {
        const old = await walk('old', run, base, dir);
        const fresh = await walk('new', run, base, dir);
        const problems = [];
        old.forEach((before, index) => {
            const after = fresh[index];
            steps += 1;
            const found = [];
            if (before.outcome === 'missing') missing.add(`${run.name}: ${before.name}`);
            if (before.outcome !== after.outcome) found.push(`the step itself: old ${before.outcome}, new ${after.outcome}`);
            for (const part of ['page', 'markup', 'controls', 'active', 'scroll', 'calls']) if (before[part] !== after[part]) found.push(`${part} ${parting(before[part], after[part])}`);
            const apart = pixelsApart(before.picture, after.picture);
            const clearly = pixelsApart(before.picture, after.picture, FAINT);
            if (apart < 0 || clearly > FEW_PIXELS || apart > before.picture.toBitmap().length / 4 * FAINT_SHARE) found.push(apart < 0 ? 'the pictures have different sizes' : `${apart} pixels differ, ${clearly} of them clearly`);
            for (const error of after.errors) found.push(`the new window reports: ${error}`);
            for (const error of before.errors) found.push(`the old window reports: ${error}`);
            if (shots && (found.length || process.argv.includes('--all-shots'))) {
                mkdirSync(shots, { recursive: true });
                const file = `${run.name} ${String(index).padStart(3, '0')} ${before.name}`.replace(/[^A-Za-z0-9._-]+/g, '-').slice(0, 90);
                writeFileSync(join(shots, `${file}.old.png`), before.picture.toPNG());
                writeFileSync(join(shots, `${file}.new.png`), after.picture.toPNG());
            }
            if (found.length) problems.push(`  ${String(index).padStart(3, ' ')} ${before.name}\n    ${found.join('\n    ')}`);
        });
        different += problems.length;
        console.log(`${problems.length ? 'DIFFERENT' : '  same   '} ${run.name}: ${old.length - problems.length} of ${old.length} steps${problems.length ? `\n${problems.slice(0, Number(argument('--first') || 6)).join('\n')}${problems.length > 6 ? `\n  … and ${problems.length - 6} more` : ''}` : ''}`);
    }
    if (missing.size) console.log(`\nSteps that found nothing to act on (in both windows):\n  ${[...missing].join('\n  ')}`);
    if (late) console.log(`\n(The window had not drawn in the time allowed ${late} times; the comparison waited for it.)`);
    console.log(different ? `\n${different} of ${steps} steps differ` : `\nAll ${steps} steps are the same in both windows`);
    server.close();
    app.exit(different ? 1 : 0);
};

app.whenReady().then(main).catch((error) => {
    console.error(error);
    app.exit(1);
});
