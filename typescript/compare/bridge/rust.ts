/**
 * The link to the Rust bridge (crates/bridge/src/suites): one program for each test file. Most of what the tests ask is
 * answered on the spot (`service.health`), so a worker thread talks to the program while this one waits, and serves what
 * Rust asks of the test's made-up Proton meanwhile.
 */
import { spawnSync } from 'node:child_process';
import { MessageChannel, receiveMessageOnPort, Worker } from 'node:worker_threads';

const PROGRAM = process.env.RUST_BRIDGE!;
const count = new Int32Array(new SharedArrayBuffer(4));
const { port1: port, port2 } = new MessageChannel();
const worker = new Worker(
    `const { spawn } = require('node:child_process');
     const { createInterface } = require('node:readline');
     const { workerData: { program, port, count } } = require('node:worker_threads');
     const child = spawn(program, [], { stdio: ['pipe', 'pipe', 'inherit'] });
     const post = (line) => { port.postMessage(line); Atomics.add(count, 0, 1); Atomics.notify(count, 0); };
     createInterface({ input: child.stdout }).on('line', post);
     child.on('exit', (code) => post(JSON.stringify({ ended: code })));
     port.on('message', (line) => child.stdin.write(line + '\\n'));`,
    { eval: true, workerData: { program: PROGRAM, port: port2, count }, transferList: [port2] }
);
worker.unref();

type Line = Record<string, any>;
const waiting = new Map<number, { resolve: (value: any) => void; reject: (error: any) => void }>();
/** What Rust asks, by the number of the thing it is about. */
export const asked = new Map<number, (name: string, args: any[], now: boolean) => any>();
export const events = new Map<number, (name: string, value: any) => void>();
let last = 0;
/** The numbers of things: never used twice. */
export const number = () => (last += 1);

const unreachable = (error: any) => {
    const text = `${error?.code ?? error?.cause?.code ?? ''} ${error?.message ?? error}`;
    return /ECONNRESET|ECONNREFUSED|ENOTFOUND|ETIMEDOUT|EAI_AGAIN|ENETUNREACH|EHOSTUNREACH|socket hang up|fetch failed|network error|no connection|Service unavailable|\((5\d\d)\)|request timed out/i.test(text) || /^\s*terminated$/i.test(text);
};
/** An error of the made-up Proton, with what Rust tells them apart by. */
export const errorOut = (error: any) => {
    const named = !['Error', undefined].includes(error?.name);
    return {
        name: error?.name, message: error instanceof Error ? error.message : String(error?.message ?? error), retryAt: error?.retryAt, beforeWrite: error?.beforeWrite, partial: error?.partial, challenge: error?.challenge,
        status: Number(error?.status) || undefined, code: Number(error?.data?.Code) || undefined,
        unreachable: (!named || error?.name === 'TypeError') && unreachable(error)
    };
};
let errorIn = (error: any): Error => Object.assign(new Error(error.message), error);
export const setErrorIn = (make: typeof errorIn) => { errorIn = make; };

const write = (line: Line) => port.postMessage(JSON.stringify(line));
/** undefined does not travel. */
const plain = (value: any) => (value === undefined ? null : value);

let stack = 0;
const handle = (line: Line) => {
    if (line.ended !== undefined) {
        for (const { reject } of waiting.values()) reject(new Error(`the Rust bridge ended (${line.ended})`));
        waiting.clear();
        if (line.ended) { console.error(`the Rust bridge ended (${line.ended})`); process.exitCode = 1; throw new Error(`the Rust bridge ended (${line.ended})`); }
    } else if (line.log) {
        (console as any)[line.log](currentPrefix(line.prefix) + line.line);
    } else if (line.event !== undefined) {
        events.get(line.event)?.(line.name, line.value);
    } else if (line.ask !== undefined) {
        const answer = (result: any) => write({ answer: line.ask, result: plain(result) });
        const refuse = (error: any) => write({ answer: line.ask, error: errorOut(error) });
        try {
            const result = asked.get(line.on)!(line.name, line.with, Boolean(line.now));
            if (result && typeof result.then === 'function') result.then(answer, refuse);
            else answer(result);
        } catch (error) {
            refuse(error);
        }
    } else {
        const call = waiting.get(line.done);
        waiting.delete(line.done);
        hold();
        if (line.error) call?.reject(errorIn(line.error));
        else call?.resolve(line.result);
    }
};
/** The tests read the account's mark where the app's log writes it. */
let currentPrefix = (_prefix: string) => '';
export const setPrefix = (show: typeof currentPrefix) => { currentPrefix = show; };

port.on('message', (text: string) => handle(JSON.parse(text)));
/** The program only keeps the test alive while a call is open. */
const hold = () => (waiting.size ? port.ref() : port.unref());
port.unref();
let context = (): any => null;
export const setContext = (read: typeof context) => { context = read; };

const send = (on: number, what: string, args: any[]) => {
    const call = number();
    write({ call, on, do: what, with: args.map(plain), app: context() });
    return call;
};

export const call = (on: number, what: string, ...args: any[]): Promise<any> => {
    const id = send(on, what, args);
    const result = new Promise((resolve, reject) => waiting.set(id, { resolve, reject }));
    hold();
    return result;
};

export const callNow = (on: number, what: string, ...args: any[]): any => {
    let done: { result?: any; error?: any } | undefined;
    const id = send(on, what, args);
    waiting.set(id, { resolve: (result) => { done = { result }; }, reject: (error) => { done = { error }; } });
    stack += 1;
    const end = Date.now() + 60_000;
    while (!done) {
        const seen = Atomics.load(count, 0);
        const message = receiveMessageOnPort(port);
        if (message) handle(JSON.parse(message.message));
        else if (Date.now() > end) throw new Error(`no answer to ${what} ${JSON.stringify(args).slice(0, 200)}`);
        else Atomics.wait(count, 0, seen, 1000);
    }
    stack -= 1;
    if (done.error) throw done.error;
    return done.result;
};

/** In a program of its own, for a function that looks at TZ. */
export const callApart = (what: string, ...args: any[]): any => {
    const { stdout, stderr } = spawnSync(PROGRAM, ['function', what], { input: JSON.stringify(args.map(plain)), encoding: 'utf8', env: process.env });
    const { result, error } = JSON.parse(stdout || JSON.stringify({ error: { message: stderr } }));
    if (error) throw errorIn(error);
    return result;
};

export const electron = () => {
    try { return require('electron'); } catch { return {}; }
};
// (number 0: Electron's storage)
asked.set(0, (name, [value]) => {
    const { safeStorage } = electron();
    if (name === 'isEncryptionAvailable') return Boolean(safeStorage?.isEncryptionAvailable());
    if (name === 'encryptString') return safeStorage.encryptString(value).toString('hex');
    return safeStorage.decryptString(Buffer.from(value, 'hex'));
});
