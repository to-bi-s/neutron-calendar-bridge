import * as original from '../../src/main/alarm-state';
import { agree } from './agree';
export * from '../../src/main/alarm-state';
// (a test passes a record with a few fields only: Rust fills in the others)
const whole = (record: any) => ({ protonEventId: '', protonCalendarId: '', uid: '', href: '', title: '', description: '', location: '', startTimestamp: 0, endTimestamp: 0, timezone: 'UTC', isAllDay: false, modifiedTimestamp: 0, deleted: false, lastSyncedAt: 0, protonEventIds: {}, ...record });
export const withAlarmStateOf = agree('withAlarmStateOf', original.withAlarmStateOf, { send: (record, ics) => [whole(record), ics], same: whole });
