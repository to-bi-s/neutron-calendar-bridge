import * as original from '../../src/main/linux-autostart';
import { agree } from './agree';
import { callNow } from './rust';
export const autostartFile = agree('autostartFile', original.autostartFile);
export const desktopExec = agree('desktopExec', original.desktopExec);
export const linuxLaunchCommand = agree('linuxLaunchCommand', original.linuxLaunchCommand, { send: ({ appImage, execPath, exists }: any) => [appImage, execPath, [execPath, execPath.replace(/\.bin$/, ''), execPath.replace(/[^/]+$/, 'neutron-calendar-bridge')].filter((path) => exists(path))] });
export const autostartStatus = (file: string, command: string) => callNow(0, 'autostartStatus', file, command);
export const writeAutostart = (file: string, command: string, comment: string) => callNow(0, 'writeAutostart', file, command, comment);
export const removeAutostart = (file: string) => callNow(0, 'removeAutostart', file);
