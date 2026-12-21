import * as original from '../../src/main/vtimezone';
import { agree } from './agree';
export * from '../../src/main/vtimezone';
export const buildVtimezoneLines = agree('buildVtimezoneLines', original.buildVtimezoneLines);
