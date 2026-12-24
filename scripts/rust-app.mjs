// The Rust app as a Mac app for trying it: built, put into a bundle (without one macOS shows no notifications and
// keeps no login item) and signed: with the Developer ID certificate when there is one, so that the Keychain takes
// every build for the same app (otherwise it asks again after each build); else for this Mac only.
// The packages for release are made elsewhere (phase 6).
//
//   node scripts/rust-app.mjs [--release] [--trial]     →  target/app/Neutron Calendar Bridge.app
//
// --trial: with the hook for checks/app.mjs, which drives the app by script.
//
// Started with NEUTRON_PROFILE=dev it keeps its data, its logs and its Keychain entry under a name of its own
// ("neutron-calendar-bridge-dev"), beside an installed app.
import { execFileSync, spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, rmSync, writeFileSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const release = process.argv.includes('--release');
const run = (command, args) => execFileSync(command, args, { cwd: root, stdio: 'inherit' });

if (process.platform !== 'darwin') {
    console.error('Only on the Mac. Elsewhere: cargo run -p neutron-app');
    process.exit(1);
}
run('cargo', ['build', '-p', 'neutron-app', ...(release ? ['--release'] : []), ...(process.argv.includes('--trial') ? ['--features', 'trial'] : [])]);
// (the program that draws Herbert in glass, which the app starts from beside itself: crates/app/src/glass.rs)
run('cargo', ['build', '-p', 'neutron-glass', ...(release ? ['--release'] : [])]);
const version = /^version = "([^"]+)"/m.exec(readFileSync(path.join(root, 'Cargo.toml'), 'utf8'))[1];
const app = path.join(root, 'target/app/Neutron Calendar Bridge.app');
rmSync(app, { recursive: true, force: true });
mkdirSync(path.join(app, 'Contents/MacOS'), { recursive: true });
mkdirSync(path.join(app, 'Contents/Resources'), { recursive: true });
// (The program file keeps the app's name: the 1.0.x updater expects it.)
cpSync(path.join(root, 'target', release ? 'release' : 'debug', 'neutron-calendar-bridge'), path.join(app, 'Contents/MacOS/Neutron Calendar Bridge'));
cpSync(path.join(root, 'target', release ? 'release' : 'debug', 'neutron-glass'), path.join(app, 'Contents/MacOS/neutron-glass'));
cpSync(path.join(root, 'resources/icons/app-icon.icns'), path.join(app, 'Contents/Resources/app-icon.icns'));
const plist = Object.entries({
    CFBundleName: 'Neutron Calendar Bridge',
    CFBundleDisplayName: 'Neutron Calendar Bridge',
    CFBundleExecutable: 'Neutron Calendar Bridge',
    // A trial's own name: its notification and login-item settings are not the installed app's.
    CFBundleIdentifier: 'io.github.to-bi-s.neutron-calendar-bridge.trial',
    CFBundleIconFile: 'app-icon',
    CFBundlePackageType: 'APPL',
    CFBundleShortVersionString: version,
    CFBundleVersion: version,
    LSMinimumSystemVersion: '12.0',
    NSHumanReadableCopyright: 'Copyright © 2026 Tactless Autist (original work), Tobi (modifications). GPL-3.0-only.',
}).map(([key, value]) => `    <key>${key}</key>\n    <string>${value}</string>`).join('\n');
writeFileSync(
    path.join(app, 'Contents/Info.plist'),
    `<?xml version="1.0" encoding="UTF-8"?>\n<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n<plist version="1.0">\n<dict>\n${plist}\n    <key>LSUIElement</key>\n    <true/>\n    <key>NSHighResolutionCapable</key>\n    <true/>\n</dict>\n</plist>\n`,
);
const identity = /"(Developer ID Application: [^"]+)"/.exec(spawnSync('security', ['find-identity', '-v', '-p', 'codesigning'], { encoding: 'utf8' }).stdout ?? '')?.[1];
// (a program inside the app is signed before the app is)
run('codesign', ['--force', '--sign', identity ?? '-', '--identifier', 'io.github.to-bi-s.neutron-calendar-bridge.trial.glass', path.join(app, 'Contents/MacOS/neutron-glass')]);
run('codesign', ['--force', '--sign', identity ?? '-', app]);
// The same for another program that shares the trial's Keychain entry (the bridge's trial example, which signs a
// test account in): node scripts/rust-app.mjs --also <program>
const also = process.argv.indexOf('--also');
if (also > 0 && process.argv[also + 1]) {
    run('codesign', ['--force', '--sign', identity ?? '-', '--identifier', 'io.github.to-bi-s.neutron-calendar-bridge.trial', process.argv[also + 1]]);
}
console.log(`\n${app}`);
