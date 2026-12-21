import { caldavUsernameFor, PROFILE_IDENTIFIER_BASE } from '../../src/main/accounts';
import { attached, BridgeService } from './bridge-service';
import { asked, call, callNow, events, number, setPrefix } from './rust';

// (the live run looks for the account's mark in the lines)
if (process.env.BRIDGE_LIVE) setPrefix((prefix) => prefix);
export { caldavUsernameFor, PROFILE_IDENTIFIER_BASE };

const NOW = new Set(['isLoaded', 'count', 'isAddingAccount', 'addAccount', 'setOrder', 'handleSystemResume', 'getTrayState', 'listenOn']);
export const managers: any[] = [];

export class AccountManager {
    constructor(userData: string, options: any = {}) {
        const id = number();
        const services = new Map<string, any>();
        const of = (account: string | null) => (account ? services.get(account) : null);
        asked.set(id, (name, [account, dir]) => {
            if (name !== 'newService') throw new Error(`the manager is asked ${name}`);
            const label = () => services.get(account).accountLabel();
            // (the names come from Rust; these are only what the test's createService may look at)
            const about = { account: { id: account, profileIdentifier: `${PROFILE_IDENTIFIER_BASE}.${account}`, accountName: () => `Proton (${label()})`, labelForNotifications: label, onSignedIn: () => undefined } };
            const made = attached(() => (options.createService ? options.createService(dir, about) : new BridgeService(dir, about)));
            made.service.appVersion = options.appVersion ?? '';
            services.set(account, made.service);
            return made.id;
        });
        events.set(id, (name, value) => {
            if (name === 'notify') options.onNotify?.(value);
            else if (name === 'changed') options.onStateChange?.();
        });
        callNow(id, 'new manager', userData, options.appVersion ?? '');
        const own: any = {
            rustNumber: id,
            sharedConfig: { load: () => callNow(id, 'config'), update: (patch: any) => callNow(id, 'changeConfig', patch) },
            list: () => callNow(id, 'ids').map(of),
            byId: (account: string) => { const service = callNow(id, 'ids').includes(account) && of(account); return service ? { entry: { id: account }, service } : null; },
            byUsername: (name: string) => of(callNow(id, 'byUsername', name)),
            pendingService: () => of(callNow(id, 'pendingId')),
            serviceOf: (account: string | null) => of(callNow(id, 'serviceOf', account)),
            signingInService: (account: string | null) => of(callNow(id, 'serviceOf', account)),
            signingIn: async (account: string | null) => of(await call(id, 'signingIn', account)),
            getThemePreference: () => callNow(id, 'config').theme,
            getAppLanguagePreference: () => callNow(id, 'config').appLanguage || 'system',
            refreshLoginItem: () => undefined,
        };
        const manager = new Proxy(own, {
            get: (_target, name: string | symbol) => {
                if (typeof name === 'symbol' || name === 'then') return undefined;
                return own[name] ?? ((...args: any[]) => (NOW.has(name) ? callNow(id, name, ...args) : call(id, name, ...args)));
            },
        });
        managers.push(manager);
        return manager;
    }
}
