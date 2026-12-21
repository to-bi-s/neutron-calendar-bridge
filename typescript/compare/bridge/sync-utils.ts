import * as original from '../../src/main/sync-utils';
import { agree } from './agree';
export * from '../../src/main/sync-utils';
export const slugify = agree('slugify', original.slugify);
export const toIcs = agree('toIcs', original.toIcs);
export const withoutTimeZoneOnDates = agree('withoutTimeZoneOnDates', original.withoutTimeZoneOnDates);
export const buildEventRecordShape = agree('buildEventRecordShape', original.buildEventRecordShape, { without: ['lastSyncedAt'] });
// (a test changes TZ)
export const parseIcs = agree('parseIcs', original.parseIcs, {
    apart: true,
    // (one zone, two names: the library takes both)
    same: ({ eventData, ...parsed }: any) => ({ ...parsed, eventData: { ...eventData, timezone: eventData.timezone === 'Etc/UTC' ? 'UTC' : eventData.timezone } }),
});
