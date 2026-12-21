/**
 * 1.0.8: "Open on startup" on Linux writes and removes an XDG autostart entry.
 */
import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, posix } from 'node:path';

import { assertFileMode } from './support/file-mode';

import { autostartFile, autostartStatus, desktopExec, linuxLaunchCommand, removeAutostart, writeAutostart } from '../src/main/linux-autostart';

test('the command: the AppImage wins, then the launcher next to the executable, then the executable', () => {
    const exists = (path: string) => path === '/opt/Neutron Calendar Bridge/neutron-calendar-bridge';
    assert.equal(
        linuxLaunchCommand({ appImage: '/home/me/Downloads/neutron-calendar-bridge-1.0.8-x86_64.AppImage', execPath: '/tmp/.mount_abc/neutron-calendar-bridge.bin', exists }),
        '/home/me/Downloads/neutron-calendar-bridge-1.0.8-x86_64.AppImage'
    );
    assert.equal(
        linuxLaunchCommand({ appImage: undefined, execPath: '/opt/Neutron Calendar Bridge/neutron-calendar-bridge.bin', exists }),
        '/opt/Neutron Calendar Bridge/neutron-calendar-bridge',
        'the .deb: the launcher, not the .bin'
    );
    assert.equal(linuxLaunchCommand({ appImage: undefined, execPath: '/somewhere/else/electron', exists }), '/somewhere/else/electron', 'no launcher there: the executable');
    assert.equal(linuxLaunchCommand({ appImage: '', execPath: '/x/neutron-calendar-bridge', exists: () => true }), '/x/neutron-calendar-bridge', 'an empty APPIMAGE counts as none; the executable is the launcher itself');
});

test('Exec quotes the path and escapes what the spec reserves', () => {
    assert.equal(desktopExec('/opt/Neutron Calendar Bridge/neutron-calendar-bridge'), '"/opt/Neutron Calendar Bridge/neutron-calendar-bridge"');
    assert.equal(desktopExec('/home/me/say "hi" $now `x`'), '"/home/me/say \\"hi\\" \\$now \\`x\\`"');
});

test('the entry is written, recognised, seen as another app when the command changed, and removed', () => {
    const configDir = mkdtempSync(join(tmpdir(), 'neutron-calendar-bridge-autostart-'));
    try {
        const file = autostartFile(configDir);
        assert.equal(file, posix.join(configDir, 'autostart', 'neutron-calendar-bridge.desktop')); // 1.0.8: Linux paths, also when the test runs on Windows
        assert.equal(autostartStatus(file, '/opt/Neutron Calendar Bridge/neutron-calendar-bridge'), 'not-registered');

        writeAutostart(file, '/opt/Neutron Calendar Bridge/neutron-calendar-bridge', 'Starts the bridge\nwhen you log in');
        const text = readFileSync(file, 'utf8');
        assert.ok(text.startsWith('[Desktop Entry]\nType=Application\nName=Neutron Calendar Bridge\n'));
        assert.ok(text.includes('\nComment=Starts the bridge when you log in\n'), 'a line break in the comment is flattened');
        // 2.0.0: the entry says that the system started the app, so that the window stays closed at login
        assert.ok(text.includes('\nExec="/opt/Neutron Calendar Bridge/neutron-calendar-bridge" --at-login\n'));
        assert.ok(text.includes('\nIcon=neutron-calendar-bridge\n') && text.includes('\nX-GNOME-Autostart-enabled=true\n'));
        assertFileMode(file, 0o644);
        assert.equal(autostartStatus(file, '/opt/Neutron Calendar Bridge/neutron-calendar-bridge'), 'enabled');
        assert.equal(autostartStatus(file, '/home/me/neutron-calendar-bridge-1.0.9-x86_64.AppImage'), 'other-app', 'after an update that moved the AppImage');

        writeAutostart(file, '/home/me/neutron-calendar-bridge-1.0.9-x86_64.AppImage', 'Starts the bridge when you log in');
        assert.equal(autostartStatus(file, '/home/me/neutron-calendar-bridge-1.0.9-x86_64.AppImage'), 'enabled', 'rewritten for the new command');

        removeAutostart(file);
        assert.ok(!existsSync(file));
        assert.equal(autostartStatus(file, '/x'), 'not-registered');
        removeAutostart(file); // nothing there: no error
    } finally {
        rmSync(configDir, { recursive: true, force: true });
    }
});
