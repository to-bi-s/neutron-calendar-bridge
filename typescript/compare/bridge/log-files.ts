import { callNow } from './rust';
export const deleteLogFiles = (dir: string) => callNow(0, 'deleteLogFiles', dir);
export const removeOldLogsOnce = (dir: string) => callNow(0, 'removeOldLogsOnce', dir);
