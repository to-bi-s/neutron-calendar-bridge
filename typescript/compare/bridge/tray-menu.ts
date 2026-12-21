import * as original from '../../src/main/tray-menu';
import { agree } from './agree';
export * from '../../src/main/tray-menu';
export const trayMenuItems = agree('trayMenuItems', original.trayMenuItems);
export const trayOverallStatus = agree('trayOverallStatus', original.trayOverallStatus);
export const trayStatusOf = agree('trayStatusOf', original.trayStatusOf);
export const webCalendarUrl = agree('webCalendarUrl', original.webCalendarUrl);
