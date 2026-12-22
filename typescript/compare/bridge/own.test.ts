/** What the TypeScript bridge's tests see only by replacing functions inside it: the same, seen from outside. */
import './electron';
import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { ConfigStore as TypeScriptConfig } from '../../src/main/config-store';
import { MirrorDatabase as TypeScriptMirror } from '../../src/main/mirror-database';
import { SecretStore as TypeScriptSecrets } from '../../src/main/secret-store';
import { BridgeService } from './bridge-service';
import { ConfigStore, MirrorDatabase, SecretStore } from './stores';

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const setup = async () => {
    const baseDir = mkdtempSync(join(tmpdir(), 'neutron-own-'));
    const service = new BridgeService(baseDir) as any;
    const quiet = { log: console.log, warn: console.warn, error: console.error };
    console.log = console.warn = console.error = () => undefined;
    await service.mirrorDatabase.initialize();
    service.localCaldavPassword = 'test';
    const synced: string[] = [];
    const state = { listings: 0, delay: 0 };
    const ids = ['a', 'b', 'c', 'd'];
    service.protonAdapter = {
        isSignedIn: () => true, getSignedInUsername: () => 'tobi', listAddresses: () => [],
        listCalendars: async () => { state.listings += 1; await wait(state.delay); return ids.map((id) => ({ id, name: id, color: '#6d4aff', visible: true, writable: true, type: 0, owned: true })); },
        listEvents: async (id: string) => { synced.push(id); await wait(Math.random() * 3); return []; },
    };
    const cleanup = async () => {
        service.stopPolling();
        Object.assign(console, quiet);
        await service.mirrorDatabase.close();
        rmSync(baseDir, { recursive: true, force: true });
    };
    return { service, synced, state, ids, cleanup };
};
const idle = async (service: any) => {
    for (let quiet = 0; quiet < 5;) { quiet = service.queueRunner || service.syncQueue.length ? 0 : quiet + 1; await wait(1); }
};

test('a pass of its own waits for the running one instead of being skipped', async () => {
    const { service, state, cleanup } = await setup();
    try {
        state.delay = 30;
        const running = service.syncNow('auto');
        await wait(5);
        const skipped = service.syncNow('auto');
        const own = service.syncNow('auto', true);
        await Promise.all([running, skipped, own]);
        assert.equal(state.listings, 2, 'the regular sync was as good as the running one, the other ran');
    } finally {
        await cleanup();
    }
});

test('a calendar queued at any moment, also while the queue is finishing, is synced', async () => {
    const { service, synced, ids, cleanup } = await setup();
    try {
        await service.syncNow('login');
        for (let round = 0; round < 150; round += 1) {
            synced.length = 0;
            await service.syncCalendar(ids[0]);
            await wait(Math.random() * 5);
            service.enqueue(ids[1 + (round % 3)], { manual: true, clearsWarnings: true });
            void service.drainQueue();
            await idle(service);
            assert.deepEqual(synced, [ids[0], ids[1 + (round % 3)]], `round ${round}`);
        }
    } finally {
        await cleanup();
    }
});

test('the same files both ways: what 1.0.x wrote is read here, and 1.0.x reads it again after this one wrote', async () => {
    const { cleanup } = await setup(); // (Electron's storage, made up)
    const key = 'ab'.repeat(32);
    const calendar = { protonCalendarId: 'c', slug: 'c', displayName: 'Käse & "Co"', color: '#6d4aff', description: 'x', visible: true, removed: false, ctag: '1', lastPolledAt: 5, lastSyncedAt: null, readOnly: true, readOnlyReason: 'holidays calendar', kind: 'holidays', feedCursor: 'f1', fullSyncedAt: 7 };
    const event = { protonEventId: 'e', protonCalendarId: 'c', uid: 'u', href: '/h', etag: '"t"', contentHash: 'h', serializedIcs: 'BEGIN:VCALENDAR\r\n✓', title: 'T', description: '', location: '', startTimestamp: 1, endTimestamp: 2, timezone: 'UTC', isAllDay: false, modifiedTimestamp: 3, deleted: false, lastSyncedAt: 4, protonEventIds: { '': 'e', '20261001T100000': 'e2' } };
    const waiting = { createdAt: 9, protonCalendarId: 'c', slug: 'c', uid: 'u', kind: 'put', resourceName: 'u.ics', href: '/h', ics: 'X', notifyOrganizer: true, snapshot: event };
    const everything = async (mirror: any) => JSON.parse(JSON.stringify([await mirror.listCalendars(true), await mirror.listEventsForCalendar('c', true), await mirror.listOutbox()]));
    try {
        for (const [First, Second] of [[TypeScriptMirror, MirrorDatabase], [MirrorDatabase, TypeScriptMirror]] as any[]) {
            const dir = mkdtempSync(join(tmpdir(), 'neutron-files-'));
            const first = new First(dir);
            await first.initialize({ key });
            await first.upsertCalendar(calendar);
            await first.setCalendarFeed('c', { cursor: 'f1', fullSyncedAt: 7 });
            await first.upsertEvent(event);
            await first.putOutboxItem({ ...waiting, id: 0 });
            const written = await everything(first);
            await first.close();
            const second = new Second(dir);
            const opened = await second.initialize({ key });
            assert.deepEqual([opened.converted, opened.replacedBy ?? null], [false, null], 'the same key opens it');
            assert.deepEqual(await everything(second), written);
            await second.upsertEvent({ ...event, protonEventId: 'e3', uid: 'u3', href: '/h3', title: 'Added' });
            const added = await everything(second);
            await second.close();
            const again = new First(dir);
            await again.initialize({ key });
            assert.deepEqual(await everything(again), added);
            await again.close();
            rmSync(dir, { recursive: true, force: true });
        }
        for (const [First, Second] of [[TypeScriptSecrets, SecretStore], [SecretStore, TypeScriptSecrets]] as any[]) {
            const dir = mkdtempSync(join(tmpdir(), 'neutron-files-'));
            const first = new First(dir);
            await first.setProtonCredentials({ username: 'tobi', password: '' });
            const session = { username: 'tobi', UID: 'u', AccessToken: 'a', RefreshToken: 'r', keyPassword: 'k', passwordMode: 2, identity: 'own' };
            await first.setProtonSession(session);
            const [password, mirrorKey] = [await first.ensureLocalCaldavPassword(), await first.ensureMirrorKey()];
            const second = new Second(dir);
            assert.deepEqual([await second.getProtonCredentials(), await second.getProtonSession(), await second.getLocalCaldavPassword(), await second.ensureMirrorKey()], [{ username: 'tobi', password: '' }, session, password, mirrorKey]);
            rmSync(dir, { recursive: true, force: true });
        }
        for (const [First, Second] of [[TypeScriptConfig, ConfigStore], [ConfigStore, TypeScriptConfig]] as any[]) {
            const dir = mkdtempSync(join(tmpdir(), 'neutron-files-'));
            new First(dir).update({ pollIntervalMs: 300_000, theme: 'dark', excludedCalendarIds: ['x'], developerMode: true, detailedLogging: '24h', detailedLoggingUntil: 99, calendarEmailsAfter: 'folder', calendarEmailsFolder: 'Termine', otherClientLastSeen: { at: 5, name: 'BusyCal' }, emailedAnswersCursor: { account: 'a', cursor: 3 }, leftoverEvents: [{ calendarID: 'c', eventID: 'e', account: 'a', at: Date.now() }] });
            // (2.0.0 has one setting 1.0.x does not know, "interface", for its window of glass: left out of the comparison)
            const shared = (config: any) => { const { interface: _own, ...rest } = config; return rest; };
            assert.deepEqual(shared(new Second(dir).load()), shared(new First(dir).load()));
            new Second(dir).update({ notifications: false });
            assert.deepEqual(shared(new First(dir).load()), shared(new Second(dir).load()));
            assert.equal(new First(dir).load().notifications, false);
            rmSync(dir, { recursive: true, force: true });
        }
    } finally {
        await cleanup();
    }
});
