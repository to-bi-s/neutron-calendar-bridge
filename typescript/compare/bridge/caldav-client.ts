import * as original from '../../src/main/caldav-client';
import { agree } from './agree';
export * from '../../src/main/caldav-client';
export const caldavClientOf = agree('caldavClientOf', original.caldavClientOf);
