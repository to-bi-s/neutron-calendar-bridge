import * as original from '../../src/main/caldav-profile';
import { agree } from './agree';
export * from '../../src/main/caldav-profile';
export const buildCalDAVProfile = agree('buildCalDAVProfile', original.buildCalDAVProfile);
export const stableUuid = agree('stableUuid', original.stableUuid);
