/**
 * How a guest outside (or inside) Proton is emailed, with every combination of what Proton's server knows of the address,
 * what your contact says (keys you trust, "encrypt", "sign", the format) and your mail settings. No suite of the library
 * looks at contacts' keys. Run by compare/suites.mjs with both libraries: what each prints has to be the same, down to who
 * can open the email. No network, no emails.
 */
import { CryptoProxy } from '@protontech/crypto';
import { loadCryptoWorker } from '@proton/shared/lib/helpers/setupCryptoWorker';
import { ProtonCalendarAPI } from '../client/src/proton-calendar-api.ts';

const ME = 'tobi@proton.test', CARLA = 'carla@example.org';
const ok = (status: number, data: any) => ({ status, data: { Code: 1000, ...data } });

const main = async () => {
    await loadCryptoWorker();
    const gen = async (name: string) => {
        const privateKey = await CryptoProxy.generateKey({ userIDs: [{ name, email: `${name}@proton.test` }] });
        const armoredKey = await CryptoProxy.exportPublicKey({ key: privateKey });
        return { privateKey, armoredKey, publicKey: await CryptoProxy.importPublicKey({ armoredKey }) };
    };
    const [user, me, calendar, found, trusted, second] = await Promise.all(['user', 'me', 'calendar', 'found', 'trusted', 'second'].map(gen));
    const keys = { found, trusted, second };
    const entry = (key: any, Flags: number, Source: number) => ({ PublicKey: key.armoredKey, Flags, Source, Primary: 1 });
    const servers: Record<string, any> = {
        'nothing known': { Address: { Keys: [] }, Unverified: null, ProtonMX: false },
        'a key found elsewhere': { Address: { Keys: [] }, Unverified: { Keys: [entry(found, 3, 1)] }, ProtonMX: false },
        'an obsolete key elsewhere': { Address: { Keys: [] }, Unverified: { Keys: [entry(found, 1, 1)] }, ProtonMX: false },
        'a compromised key elsewhere': { Address: { Keys: [] }, Unverified: { Keys: [entry(found, 0, 1)] }, ProtonMX: false },
        'the trusted key elsewhere': { Address: { Keys: [] }, Unverified: { Keys: [entry(trusted, 3, 1)] }, ProtonMX: false },
        'a Proton account': { Address: { Keys: [entry(found, 3, 0)] }, Unverified: null, ProtonMX: true },
        'a Proton account with the trusted key': { Address: { Keys: [entry(trusted, 3, 0)] }, Unverified: null, ProtonMX: true },
        'a Proton account without encrypted email': { Address: { Keys: [entry(found, 7, 0)] }, Unverified: null, ProtonMX: true },
        'a catch-all address': { Address: { Keys: [] }, Unverified: null, CatchAll: { Keys: [entry(found, 3, 0)] }, ProtonMX: true },
        'no such address': null,
    };
    const data = async (key: any) => `data:application/pgp-keys;base64,${(await CryptoProxy.exportPublicKey({ key: key.publicKey, format: 'binary' }) as any).toBase64()}`;
    const signedCard = async (lines: string[], signer = user, email = CARLA) => {
        const text = ['BEGIN:VCARD', 'VERSION:4.0', 'FN;PREF=1:Carla', 'UID:proton-web-1', `ITEM1.EMAIL;PREF=1:${email}`, ...lines.map((line) => `ITEM1.${line}`), 'END:VCARD'].join('\r\n');
        return { Type: 2, Data: text, Signature: await CryptoProxy.signMessage({ textData: text, stripTrailingSpaces: true, signingKeys: signer.privateKey, detached: true }) };
    };
    const [one, two] = [`KEY;PREF=1:${await data(trusted)}`, `KEY;PREF=2:${await data(second)}`];
    const contacts: Record<string, any> = {
        'no contact': null,
        'a contact without settings': { Defaults: 1 },
        'an unsigned card': { Cards: [{ Type: 0, Data: 'BEGIN:VCARD\r\nEND:VCARD', Signature: null }] },
        'a card without keys': { Cards: [await signedCard([])] },
        'sign': { Cards: [await signedCard(['X-PM-SIGN:true'])] },
        'do not sign': { Cards: [await signedCard(['X-PM-SIGN:false'])] },
        'do not encrypt to found keys': { Cards: [await signedCard(['X-PM-ENCRYPT-UNTRUSTED:false'])] },
        'a trusted key': { Cards: [await signedCard([one])] },
        'a trusted key, encrypt': { Cards: [await signedCard([one, 'X-PM-ENCRYPT:true', 'X-PM-SIGN:true'])] },
        'a trusted key, do not encrypt': { Cards: [await signedCard([one, 'X-PM-ENCRYPT:false'])] },
        'a trusted key, inline': { Cards: [await signedCard([one, 'X-PM-SCHEME:pgp-inline'])] },
        'a trusted key, MIME': { Cards: [await signedCard([one, 'X-PM-SCHEME:pgp-mime', 'X-PM-MIMETYPE:text/plain'])] },
        'two trusted keys': { Cards: [await signedCard([two, one])] },
        'a key signed by somebody else': { Cards: [await signedCard([one], second)] },
        'a key of another address': { Cards: [await signedCard([one], user, 'other@example.org')] },
    };

    let server: any, contact: any, sent: any;
    const settings: any = { DraftMIMEType: 'text/html', AttachPublicKey: 0, AutoSaveContacts: 1, RecipientLimit: 100 };
    const events = new Map<string, any>();
    const route = async (endpoint: string, method = 'GET', body?: any, query?: any) => {
        if (endpoint === 'calendar/v1') return ok(200, { Calendars: [{ ID: 'cal-1', Type: 0, Owner: { Email: ME }, Members: [{ ID: 'member-1', AddressID: 'addr', Email: ME, Permissions: 127 }] }] });
        if (endpoint.startsWith('core/v4/addresses/canonical?')) return ok(200, { Responses: [...endpoint.matchAll(/Emails\[\]=([^&]+)/g)].map((found) => decodeURIComponent(found[1])).map((Email) => ({ Email, Response: { Code: 1000, CanonicalEmail: Email.toLowerCase() } })) });
        if (endpoint === 'mail/v4/settings') return ok(200, { MailSettings: settings });
        if (endpoint === 'core/v4/keys/all') return server ? ok(200, { Warnings: [], ...server }) : { status: 422, data: { Code: 33102, Error: 'This address does not exist. Please try again' } };
        if (endpoint === 'contacts/v4/contacts/emails') return ok(200, { ContactEmails: contact ? [{ ID: 'e1', ContactID: 'c1', Email: CARLA, Defaults: contact.Defaults ?? 0 }] : [] });
        if (endpoint === 'contacts/v4/contacts/c1') return ok(200, { Contact: { ID: 'c1', Cards: contact.Cards } });
        if (endpoint.startsWith('calendar/v1/vtimezones')) return ok(200, { Timezones: {} });
        if (endpoint === 'mail/v4/messages/send/direct') { sent = body; return ok(200, { Sent: { ID: 'm' } }); }
        if (endpoint === 'calendar/v1/cal-1/events' && query?.UID) return ok(200, { Events: [...events.values()].filter((event) => event.UID === query.UID) });
        const one = endpoint.match(/^calendar\/v1\/cal-1\/events\/(ev-\d+)$/);
        if (one) return events.has(one[1]) ? ok(200, { Event: events.get(one[1]) }) : { status: 422, data: { Code: 2501, Error: 'Event does not exist' } };
        if (endpoint === 'calendar/v1/cal-1/events/sync') {
            return ok(200, { Responses: body.Events.map((operation: any, Index: number) => {
                if (operation.DeletionReason !== undefined) { events.delete(operation.ID); return { Index, Response: { Code: 1000 } }; }
                const { Event: fields } = operation, id = operation.ID ?? `ev-${events.size + 1}`;
                const event = { ID: id, CalendarID: 'cal-1', SharedEventID: `s-${id}`, FullDay: 0, Color: null, IsOrganizer: 1, IsProtonProtonInvite: 0, RecurrenceID: null, AddressKeyPacket: null, AddressID: null, ...events.get(id) };
                for (const name of ['SharedKeyPacket', 'CalendarKeyPacket']) if (fields[name]) event[name] = fields[name];
                Object.assign(event, { SharedEvents: fields.SharedEventContent ?? event.SharedEvents, CalendarEvents: fields.CalendarEventContent ?? event.CalendarEvents ?? [], AttendeesEvents: fields.AttendeesEventContent ?? [], Notifications: fields.Notifications, AttendeesInfo: { MoreAttendees: 0, Attendees: (fields.Attendees ?? []).map(({ Token, Status }: any, at: number) => ({ ID: `a-${at}`, Token, Status })) } });
                event.UID = String(event.SharedEvents.find((card: any) => card.Type === 2).Data).match(/^UID:(.+)$/m)![1].trim();
                events.set(id, event);
                return { Index, Response: { Code: 1000, Event: structuredClone(event) } };
            }) });
        }
        return { status: 404, data: { Code: 404, Error: `unexpected ${method} ${endpoint}` } };
    };
    const api: any = new ProtonCalendarAPI({ username: 'u', password: 'p' });
    const addressKeys = [{ ID: 'me-key', Flags: 3, Primary: 1, privateKey: me.privateKey, publicKey: me.publicKey }];
    api.session = { UID: 'session' };
    api.userData = { addresses: [{ ID: 'addr', Email: ME, DisplayName: 'Tobi', Status: 1, Receive: 1, Send: 1, Type: 1, Order: 1, Keys: [], SignedKeyList: null }], addressKeys, addressKeysByAddressID: { addr: addressKeys }, userKeys: [{ ID: 'user-key', privateKey: user.privateKey, publicKey: user.publicKey }] };
    api.resolveCalendarData = async () => ({ calendarID: 'cal-1', memberID: 'member-1', calendarSettings: {}, calendarKeys: [{ ID: 'cal-key', privateKey: calendar.privateKey, publicKey: calendar.publicKey, Key: { ID: 'cal-key', Flags: 3, PassphraseID: 'p' } }] });
    api.makeCalendarRequest = route;
    api.makeApiRequest = route;
    api.configureInvitations({ prodId: '-//Test//EN', policy: { mode: 'live', allowlist: [], language: 'en_US' } });
    const ics = (at: number) => ['BEGIN:VCALENDAR', 'VERSION:2.0', 'BEGIN:VEVENT', `UID:meeting-${at}`, 'DTSTAMP:20261001T080000Z', 'DTSTART:20261005T080000Z', 'DTEND:20261005T090000Z', 'SUMMARY:Lunch', 'SEQUENCE:0', `ORGANIZER:mailto:${ME}`, `ATTENDEE;PARTSTAT=ACCEPTED;ROLE=CHAIR:mailto:${ME}`, `ATTENDEE;PARTSTAT=NEEDS-ACTION;RSVP=TRUE:mailto:${CARLA}`, 'END:VEVENT', 'END:VCALENDAR'].join('\r\n');

    /** Whose key opens it. */
    const opens = async (packet: string) => {
        for (const [name, key] of Object.entries(keys)) {
            if (await CryptoProxy.decryptSessionKey({ binaryMessage: Uint8Array.fromBase64(packet), decryptionKeys: key.privateKey }).catch(() => null)) return name;
        }
        return 'nobody';
    };
    let at = 0;
    for (const [serverName, serverAnswer] of Object.entries(servers)) for (const [contactName, contactAnswer] of Object.entries(contacts)) for (const [Sign, PGPScheme] of [[0, 16], [1, 16], [0, 8], [1, 8]]) {
        [server, contact, sent] = [serverAnswer, contactAnswer, null];
        Object.assign(settings, { Sign, PGPScheme });
        at += 1;
        const result = await api.saveOrganizedEvent({ calendarID: 'cal-1', vevent: api.parseIcsToVevents(ics(at))[0] });
        const packages = await Promise.all((sent?.Packages ?? []).map(async (item: any) => {
            const { BodyKeyPacket, AttachmentKeyPackets, ...address } = item.Addresses[CARLA];
            const files = Array.isArray(AttachmentKeyPackets) ? AttachmentKeyPackets : Object.values(AttachmentKeyPackets ?? {});
            return { ...address, format: item.MIMEType, types: item.Type, body: BodyKeyPacket ? await opens(BodyKeyPacket) : 'in the clear', file: files.length ? await opens(files[0] as string) : null, readable: Boolean(item.BodyKey) };
        }));
        const about = { success: result.success, reason: result.reason, error: result.error, delivery: result.emails?.[0]?.to?.[0]?.delivery, packages };
        console.log(`case ${serverName} / ${contactName} / Sign ${Sign}, scheme ${PGPScheme}: ${JSON.stringify(about)}`);
    }
    process.exit(0);
};
main().catch((error) => { console.error('FAILED', error); process.exit(1); });
