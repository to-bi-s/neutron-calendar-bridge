// The few places where the tests look at how the TypeScript bridge does something, not at what it does. The runner
// changes these words before it runs a test; everything else runs as it is.
/** [test file, words, what stands there instead, why] */
export const ADAPTED = [
    ['caldav-server', "assert.ok(logins.includes('bridge-user:old-pass') && logins.includes(null))", "assert.ok(logins.includes('bridge-user:old-pass'))", 'a request without a login is not checked at all'],
    ['caldav-server', "assert.ok(warnings.some((line) => /refused: a web page \\(Origin: https:\\/\\/evil\\.example\\)/.test(line)));", "await (server as any).settled();\n        assert.ok(warnings.some((line) => /refused: a web page \\(Origin: https:\\/\\/evil\\.example\\)/.test(line)));", 'the log lines of requests sent without fetch may come after their answers (see caldav-server.ts)'],
    ['availability', "assert.equal(mirrorReads, 1, 'only the ticked own calendar is read (holidays and the unticked one are not)');", '', 'counts calls of the local copy; that those calendars do not count is tested before and after'],
    ['availability', "service.ownBusy = null;\n        assert.deepEqual(await service.freeBusyOf('tobi@proton.me', day, day + 24 * H), { known: false });", '', 'a library that cannot work out busy times: the Rust one always can'],
    ['calendar-management', "assert.ok(service.syncQueue.some((job: any) => job.calendarId === 'cal-new'), 'queued for its first sync');", '', 'the test stops the queue by replacing a function; in Rust it has run already'],
    ['change-feed', 'assert.equal(asked.length, 1, "the series\' end was worked out");', '', 'the end is worked out in Rust, not asked of the library'],
    ['session', "{ username: 'tobi@proton.me', UID: 'uid', AccessToken: 'a-renewed', RefreshToken: 'r-renewed' }, 'renewals are saved too'", "{ username: 'tobi@proton.me', UID: 'uid', AccessToken: 'a-renewed', RefreshToken: 'r-renewed', identity: 'own' }, 'renewals are saved too'", 'the identity is always saved with it, as the real adapter adds it'],
    ['offline-edits', "await put('new@proton.me', ics('new@proton.me', 'Planning (renamed)'));", "await put('new@proton.me', ics('new@proton.me', 'Planning (renamed)'));\n        await new Promise((resolve) => setTimeout(resolve, 50));", 'the try that follows the save takes the row back for a moment'],
    ['offline-edits', 'service.flushOutbox = async () => undefined; // hold the flush', 'service.slowDownUntil = Date.now() + 60_000; // hold the flush', 'holds the outbox by a pause instead of replacing a function'],
    ['offline-edits', 'delete service.flushOutbox;', 'service.slowDownUntil = 0;', '(the same)'],
    ['offline-edits', 'service.upsertLocalEventUnlocked = async () => {', 'const createEvent = service.protonAdapter.createEvent;\n        service.protonAdapter.createEvent = async () => {', 'the refusal comes from Proton instead of a replaced function'],
    ['offline-edits', 'delete service.upsertLocalEventUnlocked;', 'service.protonAdapter.createEvent = createEvent;', '(the same)'],
    ['privacy', /fresh\.mirrorDatabase\.initialize = async[\s\S]*?\n {12}};/, "void initialize; mkdirSync(join(baseDir, 'mirror.db.encrypting'));", 'the conversion really fails (a folder is in its way) instead of a replaced function'],
    ['privacy', "await service.shutdown();\n\n        const restarted = await start();\n        assert.equal((await restarted.getBridgeState()).localCopyNote, null);", "await service.shutdown();\n        rmSync(join(baseDir, 'mirror.db.encrypting'), { recursive: true });\n\n        const restarted = await start();\n        assert.equal((await restarted.getBridgeState()).localCopyNote, null);", '(the same)'],
    ['privacy', '/could not be opened \\(SQLITE_FULL.*in memory/', '/could not be opened \\(.*in memory/', '(the same)'],
    ['privacy', '/kept in memory this run \\(the local copy could not be opened \\(SQLITE_FULL/', '/kept in memory this run \\(the local copy could not be opened \\(/', '(the same)'],
    ['privacy', "import { existsSync, mkdtempSync,", "import { existsSync, mkdirSync, mkdtempSync,", '(the same)'],
    ['reminders', /service\.refreshAfterInvitationWrite = async \(\) => \{\s*refreshed \+= 1;\s*\};/, 'for (const name of [\'listEvents\', \'listEventsByUid\']) service.protonAdapter[name] = async () => { refreshed += 1; return []; };', 'counts what is read from Proton again instead of calls of a function'],
    ['sync-queue', /const original = service\.updateHealthAfterSync\.bind[\s\S]*?service\.updateHealthAfterSync = original;/, '', 'replaces a function inside the queue; compare/bridge/own.test.ts queues calendars at every moment instead'],
];
/** Whole tests that have no counterpart here. */
export const LEFT_OUT = [
    ['notifications', 'a pass of its own waits for the running one instead of being skipped', 'sets the running pass by hand; compare/bridge/own.test.ts does it with a real one'],
    ['notifications', 'open on startup: registered again at start', 'the login item is the app\'s (phase 4)'],
];
