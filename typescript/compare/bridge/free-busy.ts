import * as original from '../../src/main/free-busy';
import { agree } from './agree';
export * from '../../src/main/free-busy';
const readable = (value: any) => (Number.isFinite(value.start) && Number.isFinite(value.end) ? [value.start, value.end] : null);
export const parseFreeBusyRequest = agree('parseFreeBusyRequest', original.parseFreeBusyRequest, { same: (request: any) => request && { uid: request.uid, organizer: request.organizer, attendees: request.attendees, window: readable(request) } });
export const freeBusyReplyIcs = agree('freeBusyReplyIcs', (request: any, attendee: string, periods: any, now: number = Date.now()) => original.freeBusyReplyIcs(request, attendee, periods, now), { send: (request, attendee, periods, now = Date.now()) => [request, attendee, periods, now] });
