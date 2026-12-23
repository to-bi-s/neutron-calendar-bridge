// The Rust app itself, driven by script: it starts, shows its window, builds its menus, answers CalDAV, and quits
// cleanly — once through Quit and once on a signal to stop.
//
//   node checks/app.mjs            a throwaway profile with no account (any system; in CI under xvfb on Linux)
//   node checks/app.mjs --live     the trial profile "dev" on the Mac, with the test account that
//                                   crates/bridge/examples/trial.rs signed in there (real Proton: one run at a time)
//
// Needs the app built with its trial hook: on the Mac `node scripts/rust-app.mjs --trial`, elsewhere
// `cargo build -p neutron-app --features trial`. The installed app is not touched: the profile has its own folder,
// logs, Keychain entry and port.
import { spawn, spawnSync } from 'node:child_process';
import { appendFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const live = process.argv.includes('--live');
const verbose = process.argv.includes('--verbose');
const profile = live ? 'dev' : `check${process.pid}`;
const name = `neutron-calendar-bridge-${profile}`;
const home = os.homedir();
const dataDir =
    process.platform === 'darwin' ? path.join(home, 'Library/Application Support', name)
    : process.platform === 'win32' ? path.join(process.env.APPDATA, name)
    : path.join(process.env.XDG_CONFIG_HOME || path.join(home, '.config'), name);
const logFile = process.platform === 'darwin' ? path.join(home, 'Library/Logs', name, 'bridge.log') : path.join(dataDir, 'logs', 'bridge.log');
const program =
    process.platform === 'darwin' ? path.join(root, 'target/app/Neutron Calendar Bridge.app/Contents/MacOS/Neutron Calendar Bridge')
    : path.join(root, 'target/debug', process.platform === 'win32' ? 'neutron-calendar-bridge.exe' : 'neutron-calendar-bridge');
const PORT = 33191;
const work = path.join(root, 'target/app-check');
const commands = path.join(work, 'commands');
const mask = (text) => String(text).replace(/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[a-z]{2,}/g, '‹addr›');
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

if (!existsSync(program)) {
    console.error(`The app is not built: ${path.relative(root, program)}`);
    process.exit(1);
}
if (live && !existsSync(path.join(dataDir, 'accounts.json'))) {
    console.error('--live needs the profile "dev" with a test account signed in (crates/bridge/examples/trial.rs).');
    process.exit(1);
}

let failed = 0;
const check = (what, ok, detail = '') => {
    if (!ok) failed += 1;
    console.log(`${ok ? '  ok  ' : 'FAILED'} ${what}${ok || !detail ? '' : ` — ${mask(detail)}`}`);
};

/** One run of the app. */
function start(words = [], more = {}) {
    rmSync(work, { recursive: true, force: true });
    mkdirSync(work, { recursive: true });
    writeFileSync(commands, '');
    const child = spawn(program, words, { env: { ...process.env, NEUTRON_PROFILE: profile, NEUTRON_TRIAL: commands, ...more }, stdio: ['ignore', 'pipe', 'pipe'] });
    let output = '';
    child.stdout.on('data', (chunk) => (output += chunk));
    child.stderr.on('data', (chunk) => (output += chunk));
    const ended = new Promise((resolve) => child.on('exit', (code, signal) => resolve(signal ?? code)));
    let asked = 0;
    /** Sends one line and waits for its answer. */
    const ask = async (line, timeout = 20_000) => {
        const id = (asked += 1);
        appendFileSync(commands, `${JSON.stringify({ id, ...line })}\n`);
        for (const until = Date.now() + timeout; Date.now() < until; await sleep(100)) {
            const answers = existsSync(`${commands}.out`) ? readFileSync(`${commands}.out`, 'utf8').split('\n').filter(Boolean).map((text) => JSON.parse(text)) : [];
            const answer = answers.find((candidate) => candidate.id === id);
            if (answer?.error) throw new Error(answer.error);
            if (answer) return answer.value;
        }
        throw new Error(`no answer to ${JSON.stringify(line).slice(0, 120)}`);
    };
    // (`ask.name(…)` in the page: one call to the app, as the window makes them)
    const page = (code, timeout) => ask({ eval: `const ask = new Proxy({}, { get: (_, name) => (...args) => window.__TAURI_INTERNALS__.invoke('bridge', { name, args }) }); ${code}` }, timeout);
    /** Until the window is there and has drawn its state. */
    const ready = async () => {
        // (With an account the window comes after the sign-in and the first sync, as in 1.0.x.)
        for (const until = Date.now() + (live ? 240_000 : 60_000); Date.now() < until; await sleep(500)) {
            const drawn = await page("return document.documentElement.dataset.platform || document.body.className || 'drawn'", 3_000).catch(() => null);
            if (drawn && (await page('return !!(await ask.getBridgeState())', 5_000).catch(() => false))) return true;
        }
        return false;
    };
    const within = (ms) => Promise.race([ended, sleep(ms).then(() => 'still running')]);
    return { child, ask, page, ready, ended, within, output: () => output };
}

const log = () => (existsSync(logFile) ? readFileSync(logFile, 'utf8') : '');
const closedCleanly = (since) => /quit: the CalDAV server and the local copies closed/.test(log().slice(since));

async function main() {
    if (!live) {
        // (a port of its own: an installed app has the usual one)
        mkdirSync(dataDir, { recursive: true });
        // (and the simple window, which most of this check looks at: left to itself, "Automatic", the app opens the
        // window of glass where it can be drawn)
        writeFileSync(path.join(dataDir, 'config.json'), JSON.stringify({ caldavPort: PORT, interface: 'simple' }));
    }
    const port = JSON.parse(readFileSync(path.join(dataDir, 'config.json'), 'utf8')).caldavPort;
    let app = start();
    try {
        check('the app starts and shows its window', await app.ready(), app.output());
        const state = await app.page('return await ask.getBridgeState()');
        check('the window gets the state', Array.isArray(state?.accounts) && state.update?.status === 'unsupported', JSON.stringify(state).slice(0, 200));
        const windows = await app.ask({ windows: true });
        check('one window, visible', windows.length === 1 && windows[0].label === 'main' && windows[0].visible, JSON.stringify(windows));
        if (process.platform === 'darwin') {
            // (where macOS puts them in a window with a toolbar)
            const button = await app.ask({ closeButton: true });
            check("the window's three buttons sit where the system puts its own", Math.abs(button?.[0] - 26) <= 0.5 && Math.abs(button?.[1] - 26) <= 0.5, JSON.stringify(button));
        }
        const marked = await app.page("return [...document.querySelectorAll('[data-platform]')].map((element) => element.dataset.platform)");
        check('the window shows what belongs to this system', marked.length > 0 && marked.every((systems) => systems.split(/\s+/).includes(process.platform)), JSON.stringify(marked));
        const answer = await fetch(`http://127.0.0.1:${port}/`, { method: 'PROPFIND', headers: { Depth: '0' } }).then((response) => response.status, (error) => String(error));
        // (without an account there is nothing to serve yet: 503)
        check(`the local calendar server answers on port ${port}`, (live ? [207, 401] : [503]).includes(answer), String(answer));

        if (live) {
            const account = state.accounts[0];
            check('the test account is signed in and healthy', account?.signedIn && account.health === 'healthy', `${account?.health}: ${account?.message}`);
            check('its calendars are there', account?.calendars?.length > 0);
            const status = await app.page(`return await ask.refreshNow(${JSON.stringify(account?.accountId)})`, 120_000);
            check('Refresh Now syncs with Proton', status && typeof status === 'object', JSON.stringify(status).slice(0, 200));
            const after = (await app.page('return await ask.getBridgeState()')).accounts[0];
            check('and the account stays healthy', after.health === 'healthy' && after.lastSuccessfulSyncAt >= (account.lastSuccessfulSyncAt ?? 0), `${after.health}: ${after.message}`);
            for (const name of ['calendars', 'setup', 'settings', 'info', 'overview']) {
                await app.page(`window.__neutron.navigate(${JSON.stringify(name)}, null)`);
                await sleep(300);
                const shown = await app.page("return [...document.querySelectorAll('.nav-page')].filter((page) => !page.hidden).map((page) => page.id)");
                check(`the page ${name} opens`, shown.length === 1 && shown[0] === `page-${name}`, JSON.stringify(shown));
            }
            const config = await app.page(`return await ask.getCalDAVConfig(${JSON.stringify(account?.accountId)})`);
            check('Setup gets the CalDAV login', config?.port === port && typeof config.username === 'string' && config.username.length > 0);
        } else {
            check('no account: the sign-in page', await app.page("return !document.getElementById('auth-page').hidden && document.getElementById('dashboard-page').hidden"));
        }

        const tray = await app.ask({ tray: true });
        const labels = tray.items.map((item) => item.label).filter(Boolean);
        if (verbose) console.log(mask(JSON.stringify(tray, null, 1)));
        check('the menu-bar menu is built', labels.length >= 3 && labels.at(-1) === 'Quit Bridge' && tray.toolTip.startsWith('Neutron Calendar Bridge v'), JSON.stringify(labels));
        // (macOS 27 hides a menu's pictures unless each item asks to keep them: crates/app/src/menu_pictures.rs)
        check("the menu's symbols are kept visible", tray.symbolsKept === null || tray.symbolsKept >= tray.items.filter((item) => item.icon).length, `${tray.symbolsKept} of ${tray.items.filter((item) => item.icon).length}`);
        if (process.platform === 'darwin') {
            // While a menu is open the sync symbol turns, twelve frames a second (crates/app/src/menu_spinner.rs). No
            // account syncs here, so the app lets every symbol turn; each new frame is one more picture kept visible.
            const before = (await app.ask({ tray: true })).symbolsKept;
            await app.ask({ spin: true });
            await sleep(1000);
            const during = (await app.ask({ tray: true })).symbolsKept;
            await app.ask({ spin: false });
            const after = (await app.ask({ tray: true })).symbolsKept;
            await sleep(500);
            const later = (await app.ask({ tray: true })).symbolsKept;
            const symbols = tray.items.filter((item) => item.icon).length;
            check('the sync symbol turns while a menu is open, and stops when it closes', before !== null ? during - before >= 8 * symbols && during - before <= 16 * symbols && later === after : during === before, `${before} → ${during} → ${after} → ${later}, ${symbols} symbols`);
        }
        await app.page("await ask.updateConfig({ appLanguage: 'de' })");
        const german = await app.page('return await ask.getTranslations()');
        const germanTray = await app.ask({ tray: true });
        check('another language: the window and the menu follow', german.language === 'de' && Object.keys(german.catalog).length > 100 && germanTray.items.at(-1).label !== 'Quit Bridge', germanTray.items.at(-1).label);
        await app.page("await ask.updateConfig({ appLanguage: 'en' })");
        check('and back', (await app.ask({ tray: true })).items.at(-1).label === 'Quit Bridge');
        await app.page("await ask.updateConfig({ theme: 'dark' })");
        await sleep(500);
        check('Appearance: dark', (await app.page('return document.documentElement.dataset.theme')) === 'dark');
        await app.page("await ask.updateConfig({ theme: 'system' })");
        check('the changelog is in the app', (await app.page('return (await ask.getChangelog()).length')) > 1000);
        check('the Info page links to the third-party licences', await app.page(`return !!document.querySelector('a.external-link[data-href="app:third-party-licenses"]')`));
        if (process.platform === 'darwin') {
            // (On the Mac the app shows the box for the page's `confirm`; here it answers without anybody clicking.)
            await app.ask({ answer: true });
            const yes = await app.page("return confirm('A question from the check')");
            await app.ask({ answer: false });
            const no = await app.page("return confirm('A question from the check')");
            await app.ask({ answer: null });
            check("the page's questions reach the app (Sign Out, Remove)", yes === true && no === false, `${yes} ${no}`);
        }
        // (with its loading note alone: nothing of Proton's is loaded, and no sign-in waits)
        const refused = await app.ask({ verification: true });
        await sleep(500);
        const withVerification = await app.ask({ windows: true });
        check("Proton's verification window can be opened", refused === '' && withVerification.some((window) => window.label === 'verification' && window.visible), `${refused} ${JSON.stringify(withVerification)}`);
        await app.ask({ verification: false });
        await sleep(500);
        check('and closed again', (await app.ask({ windows: true })).every((window) => window.label !== 'verification'));
        // The window's size follows the number of accounts under Herbert (said here: the check has none to add).
        // (Only where the screen has the room; on a lower one the window is as high as fits.)
        const roomy = (await app.page('return screen.availHeight')) >= 1000;
        const sized = async (accounts) => {
            if (accounts !== null) await app.ask({ accounts });
            await sleep(400);
            return (await app.ask({ size: true })) ?? [];
        };
        const [alone, two, three, oneAgain] = [await sized(null), await sized(2), await sized(3), await sized(1)];
        const heights = [alone, two, three, oneAgain].map((size) => Math.round(size[1])).join(' ');
        check('the window is as high as the accounts under Herbert need: one, two, three, one again', roomy ? heights === '720 820 873 720' && Math.round(two[0]) === 1060 : two[1] >= alone[1] && three[1] >= two[1] && Math.round(oneAgain[1]) === Math.round(alone[1]), heights);
        await app.ask({ size: [1000, 640] });
        const byHand = await sized(2);
        check('a window that was given its size by hand keeps it', Math.round(byHand[0]) === 1000 && Math.round(byHand[1]) === 640, byHand.join(' × '));
        check('a call the app does not know is refused', await app.page("return await window.__TAURI_INTERNALS__.invoke('bridge', { name: 'nothing', args: [] }).then(() => false, () => true)"));

        // Liquid Glass (Settings → General → Interface): the window drawn by rust-glass, in a program of its own that
        // the app starts; the simple window makes room for it, and comes back when Simple is chosen.
        const glassThere = existsSync(path.join(path.dirname(program), process.platform === 'win32' ? 'neutron-glass.exe' : 'neutron-glass'));
        const glass = async (wanted, ms = 15_000) => {
            let status = null;
            for (const until = Date.now() + ms; Date.now() < until; await sleep(250)) {
                status = await app.ask({ glass: true });
                if (wanted(status)) break;
            }
            return status;
        };
        const simpleShown = async () => (await app.ask({ windows: true })).some((window) => window.label === 'main' && window.visible);
        if (glassThere) {
            await app.ask({ interface: 'glass' });
            const drawn = await glass((status) => status.ready || status.cannot);
            if (drawn.ready) {
                await sleep(600);
                check('Liquid Glass: the glass window is drawn, and the simple one has made room', drawn.running && !(await simpleShown()), JSON.stringify(drawn));
                await app.ask({ interface: 'simple' });
                const gone = await glass((status) => !status.running);
                await sleep(600);
                check('Simple again: the glass window is gone, the simple one is back', !gone.running && (await simpleShown()), JSON.stringify(gone));
                // (Automatic: the glass window too, where it can be drawn, as here)
                await app.ask({ interface: 'automatic' });
                const again = await glass((status) => status.ready || status.cannot);
                await sleep(600);
                check('Automatic: the glass window, where it can be drawn', again.ready && again.running && !(await simpleShown()), JSON.stringify(again));
                await app.ask({ interface: 'simple' });
                await glass((status) => !status.running);
                await sleep(600);
            } else {
                await sleep(600);
                check('Liquid Glass cannot be drawn on this computer: the simple window stays', drawn.cannot && (await simpleShown()), JSON.stringify(drawn));
                await app.ask({ interface: 'simple' });
            }
        } else {
            console.log('  --   no glass program beside the app: the glass window is not checked');
        }

        let since = log().length;
        await app.ask({ menu: 'app:quit' });
        let end = await app.within(8_000);
        check('Quit: the app ends by itself', end === 0, String(end));
        check('with the server and the local copies closed', closedCleanly(since), mask(log().slice(since).slice(-300)));

        // Where the glass cannot be drawn (no Metal, Vulkan or DirectX 12; here its program is told to say so): Liquid
        // Glass can be chosen all the same, and the simple window stays the window.
        if (glassThere) {
            app = start([], { NEUTRON_GLASS_CANNOT: '1' });
            check('it starts again, on a computer that cannot draw the glass', await app.ready(), app.output());
            await app.ask({ interface: 'glass' });
            const refused = await glass((status) => status.cannot && !status.running);
            await sleep(600);
            check('Liquid Glass chosen there: the simple window stays the window', refused.cannot && !refused.running && (await simpleShown()), JSON.stringify(refused));
            await app.ask({ menu: 'app:settings' });
            await sleep(400);
            check('and its pages go on opening in it', await simpleShown());
            await app.ask({ interface: 'automatic' });
            await sleep(600);
            check('Automatic there: the simple window too', await simpleShown());
            await app.ask({ interface: 'simple' });
            since = log().length;
            await app.ask({ menu: 'app:quit' });
            end = await app.within(8_000);
            check('and Quit ends it', end === 0 && closedCleanly(since), `${end}`);
        }

        // Started by the system at login (the word the autostart entry and the Run key add; the Mac's login item
        // says it in another way, which a script cannot imitate here): in the background until it is opened.
        app = start(['--at-login']);
        let up = null;
        for (const until = Date.now() + 60_000; !up && Date.now() < until; await sleep(500)) up = await app.ask({ tray: true }, 3_000).catch(() => null);
        const atLogin = await app.ask({ windows: true });
        check('started at login: the menu-bar icon, and no window', up?.items?.length >= 3 && atLogin.every((window) => !window.visible), JSON.stringify(atLogin));
        await app.ask({ menu: 'app:overview' });
        check('opened from the menu: the window comes', await app.ready(), app.output());
        since = log().length;
        await app.ask({ menu: 'app:quit' });
        end = await app.within(8_000);
        check('and Quit ends it as cleanly', end === 0 && closedCleanly(since), `${end} ${mask(log().slice(since).slice(-300))}`);

        if (process.platform !== 'win32') {
            app = start();
            check('it starts again', await app.ready(), app.output());
            since = log().length;
            app.child.kill('SIGTERM');
            end = await app.within(8_000);
            check('a signal to stop: the same clean end', end === 0 && closedCleanly(since), `${end} ${mask(log().slice(since).slice(-300))}`);
        }
    } catch (error) {
        check('the run', false, `${error.message}\n${app.output().slice(-600)}\n${log().slice(-600)}`);
    } finally {
        if ((await app.within(0)) === 'still running') {
            app.child.kill('SIGKILL');
        }
        if (!live) {
            rmSync(dataDir, { recursive: true, force: true });
            if (process.platform === 'darwin') {
                rmSync(path.dirname(logFile), { recursive: true, force: true });
                spawnSync('security', ['delete-generic-password', '-s', `${name} Safe Storage`], { stdio: 'ignore' });
            }
        }
    }
    console.log(failed ? `\n${failed} check(s) failed` : '\nAll checks passed');
    process.exit(failed ? 1 : 0);
}

await main();
