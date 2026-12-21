// Thunderbird itself against the trial bridge (crates/bridge/examples/trial.rs): without a window, with a profile of its
// own that is thrown away, driven from here.  node compare/thunderbird.mjs [folder of the trial]
import { spawn } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { connect } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const folder = process.argv[2] ?? 'target/trial';
const [principal, user, password] = readFileSync(join(folder, 'login.txt'), 'utf8').trim().split('\n').map((line) => line.replace(/^(user name|password): /, ''));
const origin = new URL(principal).origin;
const profile = mkdtempSync(join(tmpdir(), 'neutron-thunderbird-'));
writeFileSync(join(profile, 'user.js'), ['marionette.port', 'datareporting.policy.dataSubmissionEnabled', 'app.update.auto', 'mail.provider.suppress_dialog_on_startup', 'mail.spotlight.firstRunDone', 'toolkit.telemetry.enabled', 'calendar.alarms.show', 'calendar.alarms.playsound']
    .map((name) => `user_pref("${name}", ${{ 'marionette.port': 2829, 'mail.provider.suppress_dialog_on_startup': true, 'mail.spotlight.firstRunDone': true }[name] ?? false});`).join('\n'));
const program = spawn('/Applications/Thunderbird.app/Contents/MacOS/thunderbird', ['--headless', '--no-remote', '--marionette', '--profile', profile], { stdio: 'ignore', env: { ...process.env, MOZ_REMOTE_ALLOW_SYSTEM_ACCESS: '1' } });
const wait = (ms) => new Promise((done) => setTimeout(done, ms));
let socket;
for (let tries = 0; !socket; tries += 1) {
    if (tries > 60) throw new Error('Thunderbird does not answer');
    await wait(500);
    socket = await new Promise((done) => { const open = connect(2829, '127.0.0.1', () => done(open)); open.on('error', () => done(null)); });
}
let buffer = Buffer.alloc(0);
const open = new Map();
let last = 0;
socket.on('data', (data) => {
    buffer = Buffer.concat([buffer, data]);
    for (;;) {
        const colon = buffer.indexOf(':');
        const length = Number(buffer.subarray(0, colon));
        if (colon < 0 || buffer.length < colon + 1 + length) return;
        const message = JSON.parse(buffer.subarray(colon + 1, colon + 1 + length));
        buffer = buffer.subarray(colon + 1 + length);
        if (!Array.isArray(message)) continue; // (its greeting)
        const [, id, error, result] = message;
        open.get(id)?.[error ? 1 : 0](error ? new Error(`${error.error}: ${error.message}`) : result);
        open.delete(id);
    }
});
const command = (name, parameters = {}) => new Promise((done, fail) => {
    const text = JSON.stringify([0, (last += 1), name, parameters]);
    open.set(last, [done, fail]);
    socket.write(`${Buffer.byteLength(text)}:${text}`);
});
/** Runs in Thunderbird's own window code. */
const inside = async (body, ...args) => (await command('WebDriver:ExecuteAsyncScript', { script: `const done = arguments[arguments.length - 1]; (async () => { ${body} })().then((value) => done({ value }), (error) => done({ error: String(error) + (error && error.stack || '') }));`, args, newSandbox: false })).value;
const run = async (body, ...args) => { const { value, error } = await inside(body, ...args); if (error) throw new Error(error); return value; };

let failed = 0, used = '';
const check = (name, good, detail = '') => { console.log(`${good ? 'ok  ' : 'FAIL'} ${name}${good ? '' : ` — ${detail}`}`); if (!good) failed += 1; };
const dav = async (method, path, body = '', headers = {}) => {
    const response = await fetch(`${origin}${path}`, { method, headers: { Authorization: `Basic ${Buffer.from(`${user}:${password}`).toString('base64')}`, ...headers }, ...(body ? { body } : {}) });
    return { status: response.status, text: await response.text() };
};
try {
    await command('WebDriver:NewSession', { capabilities: { alwaysMatch: {} } });
    await command('Marionette:SetContext', { value: 'chrome' });
    await command('WebDriver:SetTimeouts', { script: 90_000 });
    console.log(`Thunderbird ${await run('return Services.appinfo.version;')}`);
    // Found from the address and the login, as in its "New Calendar" dialog.
    const found = await run(`
        const { cal } = ChromeUtils.importESModule('resource:///modules/calendar/calUtils.sys.mjs');
        const login = Cc['@mozilla.org/login-manager/loginInfo;1'].createInstance(Ci.nsILoginInfo);
        for (const realm of ['Neutron Calendar Bridge']) { login.init(arguments[0], null, realm, arguments[1], arguments[2], '', ''); await Services.logins.addLoginAsync(login.clone()); }
        const byPassword = await cal.provider.detection.detect(arguments[1], arguments[2], arguments[0], false, [], {});
        const list = [...byPassword.values()].flat();
        window.neutronTrial = { cal, list };
        return list.map((calendar) => ({ name: calendar.name, uri: calendar.uri.spec, readOnly: calendar.readOnly, color: calendar.getProperty('color') }));
    `, origin, user, password);
    const home = `/calendars/${user}/`;
    const served = [...(await dav('PROPFIND', home, '', { Depth: '1' })).text.matchAll(/<D:href>([^<]+)<\/D:href>/g)].map((match) => match[1]).filter((href) => href.startsWith(home) && href !== home);
    check('it finds every calendar', new Set(found.map(({ uri }) => new URL(uri).pathname)).size === new Set(served).size, `${found.length} found, ${new Set(served).size} served`);
    check('read-only calendars are locked', found.some(({ readOnly }) => !readOnly), 'every calendar is locked');
    // The fullest calendar that can be changed.
    const sizes = await Promise.all(found.filter(({ readOnly }) => !readOnly).map(async ({ uri }) => [uri, ((await dav('PROPFIND', new URL(uri).pathname, '', { Depth: '1' })).text.match(/<D:getetag>/g) ?? []).length]));
    const [target, count] = sizes.sort(([, a], [, b]) => b - a)[0];
    used = new URL(target).pathname;
    const items = await run(`
        const { cal, list } = window.neutronTrial;
        const calendar = list.find((entry) => entry.uri.spec === arguments[0]);
        calendar.setProperty('cache.enabled', false);
        cal.manager.registerCalendar(calendar);
        window.neutronTrial.calendar = cal.manager.getCalendarById(calendar.id);
        window.neutronTrial.all = async () => {
            const items = [];
            for await (const part of cal.iterate.streamValues(window.neutronTrial.calendar.getItems(Ci.calICalendar.ITEM_FILTER_ALL_ITEMS, 0, null, null))) items.push(...part);
            return items;
        };
        const refreshed = new Promise((done) => window.neutronTrial.calendar.addObserver({ QueryInterface: ChromeUtils.generateQI(['calIObserver']), onLoad: done, onStartBatch() {}, onEndBatch() {}, onAddItem() {}, onModifyItem() {}, onDeleteItem() {}, onError() {}, onPropertyChanged() {}, onPropertyDeleting() {} }));
        window.neutronTrial.calendar.refresh();
        await Promise.race([refreshed, new Promise((done) => setTimeout(done, 20000))]);
        await new Promise((done) => setTimeout(done, 3000));
        return (await window.neutronTrial.all()).map((item) => ({ id: item.id, recurring: Boolean(item.recurrenceInfo), guests: item.getAttendees().length }));
    `, target);
    check('it loads every event', items.length === count, `${items.length} of ${count}`);
    console.log(`     ${items.length} events, ${items.filter(({ recurring }) => recurring).length} series, ${items.filter(({ guests }) => guests).length} with guests`);

    // Make, change, repeat, delete — as its own dialogs do it.
    const uid = `neutron-trial-${Date.now()}`;
    const ics = (title, lines = []) => ['BEGIN:VCALENDAR', 'PRODID:-//Mozilla.org/NONSGML Mozilla Calendar V1.1//EN', 'VERSION:2.0', 'BEGIN:VEVENT', `UID:${uid}`, 'DTSTAMP:20261217T200000Z', `SUMMARY:${title}`, 'DTSTART:20261228T100000Z', 'DTEND:20261228T110000Z', ...lines, 'END:VEVENT', 'END:VCALENDAR', ''].join('\r\n');
    const add = await run(`const { CalEvent } = ChromeUtils.importESModule('resource:///modules/CalEvent.sys.mjs'); const item = await window.neutronTrial.calendar.addItem(new CalEvent(arguments[0])); return { id: item.id, title: item.title };`, ics('[neutron-trial] made in Thunderbird', ['BEGIN:VALARM', 'ACTION:DISPLAY', 'TRIGGER:-PT15M', 'DESCRIPTION:x', 'END:VALARM']));
    check('an event made there is saved', add.id === uid);
    const saved = async () => (await dav('GET', `${new URL(target).pathname}${uid}.ics`));
    check('and served with its alert', /made in Thunderbird[\s\S]*TRIGGER:-PT15M/.test((await saved()).text), String((await saved()).status));
    const change = (code) => run(`const { cal } = window.neutronTrial; const calendar = window.neutronTrial.calendar; const old = (await window.neutronTrial.all()).find((item) => item.id === arguments[0]); if (!old) throw new Error('it is not there'); const item = old.clone(); ${code}; const changed = await calendar.modifyItem(item, old); return { title: changed.title, recurring: Boolean(changed.recurrenceInfo) };`, uid);
    check('a changed title arrives', (await change("item.title = '[neutron-trial] renamed'")).title.endsWith('renamed') && /\[neutron-trial\] renamed/.test((await saved()).text));
    await change("item.recurrenceInfo = new (ChromeUtils.importESModule('resource:///modules/CalRecurrenceInfo.sys.mjs').CalRecurrenceInfo)(item); item.recurrenceInfo.appendRecurrenceItem(cal.createRecurrenceRule('RRULE:FREQ=DAILY;COUNT=4'))");
    check('it repeats now', /RRULE:FREQ=DAILY;COUNT=4/.test((await saved()).text), (await saved()).text.replace(/\r\n /g, '').match(/RRULE.*/g)?.join(' '));
    await change("const second = item.recurrenceInfo.getNextOccurrence(item.startDate).clone(); second.title = '[neutron-trial] only the second'; item.recurrenceInfo.modifyException(second, true)");
    check('one occurrence of its own', ((await saved()).text.match(/BEGIN:VEVENT/g) ?? []).length === 2 && /only the second/.test((await saved()).text));
    await change('item.alarmLastAck = cal.dtz.now()');
    check('a dismissed alert is kept', /X-MOZ-LASTACK/.test((await saved()).text));
    await run('const old = (await window.neutronTrial.all()).find((item) => item.id === arguments[0]); await window.neutronTrial.calendar.deleteItem(old); return true;', uid);
    check('deleted there, gone here', (await saved()).status === 404, String((await saved()).status));
} catch (error) {
    check('Thunderbird', false, error.message.slice(0, 1500));
} finally {
    // Nothing of this stays in the test account.
    for (const [, href] of used ? (await dav('PROPFIND', used, '', { Depth: '1' })).text.matchAll(/<D:href>([^<]*neutron-trial-[^<]*)<\/D:href>/g) : []) console.log(`     removed what was left: ${(await dav('DELETE', href)).status}`);
    await Promise.race([command('Marionette:Quit', { flags: ['eForceQuit'] }).catch(() => undefined), wait(5000)]);
    program.kill();
    await wait(1000);
    rmSync(profile, { recursive: true, force: true });
}
console.log(failed ? `${failed} check(s) failed` : 'all checks passed');
process.exit(failed ? 1 : 0);
