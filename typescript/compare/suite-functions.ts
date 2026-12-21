/**
 * The TypeScript library's plain functions (reminders, busy times, video links, zone names, calendar colours), each
 * answered by the Rust library: for compare/suites.mjs. What Rust has no counterpart for stays as it is.
 */
import { spawnSync } from 'node:child_process';
import { alarmsFromNotifications as componentsOf } from '../client/src/reminders.ts?original';
import { normalizeCalendarColor as typescriptColour } from '../client/src/proton-calendar-api.ts?original';

const rust = (name: string, ...input: any[]) => {
    const { stdout, status } = spawnSync(process.env.RUST_SUITES!, [name], { input: JSON.stringify(input), encoding: 'utf8' });
    if (status !== 0) throw new Error(`the Rust program failed (${name}, ${status})`);
    return JSON.parse(stdout);
};
const orUndefined = (value: any) => value ?? undefined;

// --- reminders
export { serializeAlarms, withDecidedAlarms } from '../client/src/reminders.ts?original';
const isAllDay = (vevent: any) => vevent?.dtstart?.value?.hours === undefined;
const zone = (timeZone?: string) => timeZone ?? Intl.DateTimeFormat().resolvedOptions().timeZone;
export const normalizeAlarms = (vevent: any, timeZone?: string) => componentsOf(rust('supported_notifications', vevent, zone(timeZone)), isAllDay(vevent), {});
export const decideReminders = (vevent: any, settings: any, { isCreate = false, timeZone }: any = {}) => {
    const notifications = rust('decide', vevent, settings, isCreate, zone(timeZone));
    return { hasDefaultNotifications: notifications === null, notifications, components: notifications ? componentsOf(notifications, isAllDay(vevent), {}) : undefined };
};
export const sameNotifications = (a: any, b: any) => rust('same_notifications', a ?? [], b ?? []);
export const defaultNotifications = (settings: any, allDay: boolean) => rust('default_notifications', settings, allDay);
export const alarmBlocksOf = (ics: string) => rust('alarm_blocks', ics);
export const parseAlarmBlocks = (blocks: string[]) => rust('parse_alarms', blocks);
/** (Rust goes from Proton's notifications to the texts in one step.) */
const asked = new WeakMap<object, any[]>();
export const alarmsFromNotifications = (...input: any[]) => {
    const alarms = (componentsOf as any)(...input);
    asked.set(alarms, input);
    return alarms;
};
export const remindersOf = (vevent: any, _hasDefaults: boolean, ownEmail?: string) => rust('reminders_of', ...asked.get(vevent.components)!, vevent.summary?.value ?? null, ownEmail ?? null);

// --- busy times
export const busyPeriodsOf = (ics: string, from: number, to: number, own: string[] = []) => rust('busy_periods', ics, from, to, own);
export const mergeBusyPeriods = (periods: any[], from: number, to: number) => rust('merge_busy_periods', periods, from, to);
export const seriesLastEndOf = (vevent: any) => rust('series_last_end', vevent);

// --- video links
export { SEPARATOR_PROTON_EVENTS, randomString } from '../client/src/video-links.ts?original';
export const conferenceOf = (vevent: any) => (vevent ? orUndefined(rust('conference_of', vevent)) : undefined);
export const withConference = (vevent: any, conference: any) => (conference === undefined ? vevent : rust('set_conference', vevent, conference));
export const conferenceLines = (conference: any) => rust('conference_lines', conference ?? null);
export const conferenceRemovalLines = () => rust('conference_removal_lines');
export const conferenceOfIcs = (ics: string) => orUndefined(rust('conference_in_text', ics));
export const descriptionWithoutConference = (text: string) => rust('description_without_conference', text);
export const descriptionWithConference = (text: string, conference: any) => rust('description_with_conference', text, conference ?? null);
export const videoProviderOfLocation = (location?: string) => rust('provider_of_location', location ?? '');
export const protonMeetUrl = (name: string, password: string) => rust('meet_url', name, password);
export const parseProtonMeetUrl = (url: string) => rust('parse_meet_url', url);

// --- zone names, colours
export const supportedTzid = (tzid?: string) => (tzid === undefined ? tzid : rust('supported_tzid', tzid));
export const withSupportedZones = (vevent: any) => {
    const mapped = rust('with_supported_zones', { component: 'vevent', ...vevent });
    const same = (a: any, b: any) => a?.parameters?.tzid === b?.parameters?.tzid;
    return Object.fromEntries(Object.entries(vevent).map(([name, value]) => [name, same(value, mapped[name]) ? value : mapped[name]]));
};
export const normalizeCalendarColor = (colour: string, current?: string) => {
    if (!process.env.RUST_SUITES) return typescriptColour(colour, current);
    const found = rust('proton_colour', colour, current ?? null);
    if (!found) throw new Error('not a colour');
    return found;
};
