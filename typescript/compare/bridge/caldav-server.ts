import { isTaskListRequest as isTaskList, parseCalendarProperties as parse, requestedPropertyNames as names } from '../../src/main/caldav-server';
import { managers } from './accounts';
import { BridgeService } from './bridge-service';
import { agree } from './agree';
import { asked, call, number } from './rust';

export const parseCalendarProperties = agree('parseCalendarProperties', parse);
export const isTaskListRequest = agree('isTaskListRequest', isTaskList);
export const requestedPropertyNames = agree('requestedPropertyNames', names);

/**
 * The Rust server writes a request's log line before it answers, but the line comes here by another way than the
 * answer and can be the later one, so a test that reads its log right after a request found nothing now and then.
 * One question to the program after every answer settles it: its reply comes after everything it wrote before.
 */
const settled = () => call(0, 'settled');
const plainFetch = globalThis.fetch;
globalThis.fetch = async (...args: Parameters<typeof fetch>) => {
    const response = await plainFetch(...args);
    await settled();
    return response;
};

/** As the TypeScript server passes them: what is absent is there as undefined. */
const given = (name: string, args: any[]) =>
    args.map((value) => (name === 'createCalendarFromCalendarApp' && value?.name ? { name: value.name, color: value.color, description: value.description } : value ?? undefined));

export class CalDAVServer {
    private readonly id = number();
    private readonly made: Promise<any>;
    private readonly place: () => { host: string; port: number };
    constructor(source: any) {
        const ofAccounts = !source.accountDir && !(source instanceof BridgeService) && typeof source.byUsername === 'function' && typeof source.list === 'function';
        const behind = ofAccounts ? managers.at(-1) ?? source.any() : source;
        let on = behind.rustNumber;
        if (!on) {
            on = number();
            asked.set(on, (name, args) => (typeof source[name] === 'function' ? source[name](...given(name, args)) : name === 'freeBusyOf' ? { known: false } : null));
        }
        this.place = () => (ofAccounts ? source.listenOn() : source.getCalDAVConfig());
        this.made = call(this.id, 'new server', '', on);
    }
    async start() {
        await this.made;
        const { host, port } = this.place();
        const listens = await call(this.id, 'start', host, port);
        (this as any).server = { address: () => ({ port: listens }) };
    }
    async stop() {
        await call(this.id, 'stop');
    }
    /** For a test that asks without `fetch` (see above). */
    async settled() {
        await settled();
    }
}
