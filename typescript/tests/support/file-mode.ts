/**
 * 1.0.8: file modes in tests. The app keeps its files "yours only" (0600, folders 0700) on macOS and
 * Linux; Windows has no such modes (chmod there only toggles the read-only flag, and stat reports
 * 0666 for everything), and the app skips the chmod there, since the per-user profile folder keeps the
 * files from other users by itself. So a test asserts the mode everywhere but on Windows.
 */
import assert from 'node:assert/strict';
import { statSync } from 'node:fs';

export const assertFileMode = (path: string, mode: number, message?: string) => {
    if (process.platform === 'win32') {
        return;
    }
    assert.equal(statSync(path).mode & 0o777, mode, message);
};
