import * as original from '../../src/main/recurrence';
import { agree } from './agree';
export * from '../../src/main/recurrence';
export const sameForProton = agree('sameForProton', original.sameForProton);
export const icsHasRecurrence = agree('icsHasRecurrence', original.icsHasRecurrence);
export const icsHasParticipants = agree('icsHasParticipants', original.icsHasParticipants);
export const ownAnswerChanges = agree('ownAnswerChanges', original.ownAnswerChanges);
export const answersNewOccurrence = agree('answersNewOccurrence', original.answersNewOccurrence);
export const formatRrule = agree('formatRrule', original.formatRrule);
const members = (series: any) => [series.master, ...series.exceptions].filter(Boolean).map((member: any) => member.event);
export const groupIntoSeries = agree('groupIntoSeries', original.groupIntoSeries, {
    same: (all) => all.map((series: any) => ({
        uid: series.uid, key: series.key, duplicates: series.droppedDuplicates.length,
        more: original.isRecurringSeries(series) || original.seriesHasParticipants(series),
        ids: Object.fromEntries([...(series.master ? [['', series.master.event.eventId]] : []), ...series.exceptions.map((member: any) => [original.occurrenceKey(member.recurrence.recurrenceId), member.event.eventId])]),
    })),
});
export const buildSeriesIcs = agree('buildSeriesIcs', original.buildSeriesIcs, { send: (series, year, uid) => [members(series), year, uid] });
