import { call, callNow, number } from './rust';

const stored = (id: number, now: string[]) => ({
    get: (own: any, name: string | symbol) => {
        if (typeof name === 'symbol' || name === 'then') return undefined;
        return own[name] ?? ((...args: any[]) => (now.includes(name) ? callNow(id, name, ...args) : call(id, name, ...args)));
    },
});

export class MirrorDatabase {
    constructor(dir: string) {
        const id = number();
        callNow(id, 'new mirror', dir);
        return new Proxy({} as any, stored(id, []));
    }
}
export class SecretStore {
    constructor(dir: string, options: { allowPlaintext?: boolean } = {}) {
        const id = number();
        callNow(id, 'new secrets', dir, options.allowPlaintext);
        return new Proxy({} as any, stored(id, ['isUnreadable']));
    }
}
export class ConfigStore {
    constructor(dir: string) {
        const id = number();
        callNow(id, 'new config', dir);
        return new Proxy({ filePath: `${dir}/config.json` } as any, stored(id, ['load', 'update', 'takeOldPassword']));
    }
}
