/**
 * 1.0.8: "Open on startup" on Linux. macOS has login items (app.setLoginItemSettings); Linux desktops
 * start what `~/.config/autostart/*.desktop` names (the XDG autostart convention: GNOME, KDE, Xfce and
 * the rest), so the switch writes `neutron-calendar-bridge.desktop` there and removes it again.
 *
 * What the entry starts: inside an AppImage the AppImage itself ($APPIMAGE, so a double-clicked file
 * from Downloads keeps working); installed from the .deb the launcher next to the real executable
 * (`neutron-calendar-bridge`, not `neutron-calendar-bridge.bin`). An update that moves the AppImage
 * leaves the entry pointing at the old file: at every start, the bridge service rewrites the entry
 * when it names another command than the one running (the same rule as the macOS login item).
 *
 * No Electron in here: the functions take the paths they work on, so the test runs under Node. The paths are
 * Linux paths wherever this runs (1.0.8: posix, so the test passes on Windows too).
 */
import { chmodSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { posix } from 'node:path';

const { dirname, join } = posix;

export const AUTOSTART_FILE_NAME = 'neutron-calendar-bridge.desktop';

/** `<config dir>/autostart/neutron-calendar-bridge.desktop` (config dir: $XDG_CONFIG_HOME, usually ~/.config). */
export const autostartFile = (configDir: string) => join(configDir, 'autostart', AUTOSTART_FILE_NAME);

/** The program the entry starts: the AppImage, or the launcher next to the executable, or the executable. */
export const linuxLaunchCommand = ({
    appImage,
    execPath,
    exists = existsSync
}: {
    appImage: string | undefined;
    execPath: string;
    exists?: (path: string) => boolean;
}): string => {
    if (appImage) {
        return appImage;
    }
    const launcher = join(dirname(execPath), 'neutron-calendar-bridge');
    return launcher !== execPath && exists(launcher) ? launcher : execPath;
};

/**
 * A path as the Exec key wants it: in double quotes (paths with spaces — "/opt/Neutron Calendar Bridge/…"),
 * with the characters the Desktop Entry spec reserves inside quotes escaped.
 */
export const desktopExec = (command: string) => `"${command.replace(/[\\"`$]/g, (char) => `\\${char}`)}"`;

export const autostartEntryText = (command: string, comment: string) =>
    [
        '[Desktop Entry]',
        'Type=Application',
        'Name=Neutron Calendar Bridge',
        `Comment=${comment.replace(/[\r\n]+/g, ' ')}`,
        `Exec=${desktopExec(command)}`,
        'Icon=neutron-calendar-bridge',
        'Terminal=false',
        'StartupNotify=false',
        'X-GNOME-Autostart-enabled=true',
        ''
    ].join('\n');

export type AutostartStatus = 'enabled' | 'other-app' | 'not-registered';

/** Whether the entry exists and starts this command ("enabled"), another one, or is missing. */
export const autostartStatus = (file: string, command: string): AutostartStatus => {
    let text: string;
    try {
        text = readFileSync(file, 'utf8');
    } catch {
        return 'not-registered';
    }
    const exec = text.split(/\r?\n/).find((line) => line.startsWith('Exec='));
    if (!exec) {
        return 'other-app';
    }
    return exec.slice('Exec='.length).trim() === desktopExec(command) ? 'enabled' : 'other-app';
};

/** Writes the entry (the folder made if needed; readable by the desktop, 0644). */
export const writeAutostart = (file: string, command: string, comment: string) => {
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, autostartEntryText(command, comment), 'utf8');
    try {
        chmodSync(file, 0o644);
    } catch {
        // a file system without modes: the entry works all the same
    }
};

/** Removes the entry; nothing happens when there is none. */
export const removeAutostart = (file: string) => {
    rmSync(file, { force: true });
};
