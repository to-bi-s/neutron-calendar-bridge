import { secret, setDetailedLogging as set } from '../../src/main/private-log';
import { callNow } from './rust';
export { secret };
export const setDetailedLogging = (until: number) => { set(until); callNow(0, 'setDetailedLogging', Number.isFinite(until) ? until : null); };
// (the marks for addresses differ in every run, so these are Rust's alone)
export const isDetailedLogging = (now?: number) => callNow(0, 'isDetailedLogging', now);
export const logLine = (line: string, detailed?: boolean) => callNow(0, 'logLine', line, detailed);
export const withoutAddresses = (text: string) => callNow(0, 'withoutAddresses', text);
