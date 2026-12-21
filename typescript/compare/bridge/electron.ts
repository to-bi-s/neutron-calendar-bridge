/** Electron, made up: to be imported before anything that asks for it. */
import { fakeSafeStorage } from '../../tests/support/fake-safe-storage';

const resolved = require.resolve('electron');
require.cache[resolved] = { id: resolved, filename: resolved, loaded: true, exports: { app: {}, safeStorage: fakeSafeStorage } } as unknown as NodeJS.Module;
