import { normalizeEmailList as normalize } from '../../src/main/config-store';
import { agree } from './agree';
export { ConfigStore } from './stores';
export const normalizeEmailList = agree('normalizeEmailList', normalize);
