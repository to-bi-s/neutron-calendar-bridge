// What is recorded (see record.mjs). Each case is { in, out } or { in, error }.
import { parse, parseVcalendarWithRecoveryAndMaybeErrors, serialize } from '@proton/shared/lib/calendar/vcal';
import { getVcalendarHasNoErrorComponents } from '@proton/shared/lib/calendar/vcalHelper';
import { parseWithFoldingRecovery } from '@proton/shared/lib/calendar/vcalRecovery';
import { convertUTCDateTimeToZone, convertZonedDateTimeToUTC, fromUTCDate } from '@proton/shared/lib/date/timezone';
import { listTimeZones } from '@protontech/timezone-support';
import { supportedTzid } from '../client/src/zones';
import { CryptoProxy } from '@protontech/crypto';
import { loadCryptoWorker } from '@proton/shared/lib/helpers/setupCryptoWorker';
import { createCalendarEvent } from '@proton/shared/lib/calendar/serialize';
import { getCreationKeys } from '@proton/shared/lib/calendar/crypto/keys/helpers';
import { RECURRING_TYPES } from '@proton/shared/lib/calendar/constants';
import { getAttendeeEmail, withPmAttendees } from '@proton/shared/lib/calendar/attendees';
import { getSelfAddressData } from '@proton/shared/lib/calendar/deserialize';
import { canonicalizeInternalEmail, getEmailTo, validateEmailAddress } from '@proton/shared/lib/helpers/email';
import { alarmBlocksOf, alarmsFromNotifications, decideReminders, remindersOf, sameNotifications } from '../client/src/reminders';
import { busyPeriodsOf, mergeBusyPeriods, seriesLastEndOf } from '../client/src/busy';
import { getOccurrences, getOccurrencesBetween } from '@proton/shared/lib/calendar/recurrence/recurring';
import { getIsRruleEqual } from '@proton/shared/lib/calendar/recurrence/rruleEqual';
import { getIsRruleSubset } from '@proton/shared/lib/calendar/recurrence/rruleSubset';
import { conferenceOf } from '../client/src/video-links';
import { ProtonCalendarAPI, normalizeCalendarColor } from '../client/src/proton-calendar-api';

import { createInviteIcs, findAttendee, generateEmailBody, generateEmailSubject, getHasUpdatedInviteData } from '@proton/shared/lib/calendar/mailIntegration/invite';
import { INVITATION_LANGUAGES, dateParamsFor, inInvitationLanguage, prepareInvitationLanguage } from '../client/src/invitation-language';
import { getEquivalentAttendees } from '@proton/shared/lib/calendar/attendees';
import { canonicalizeEmailByGuess } from '@proton/shared/lib/helpers/email';
import { getSupportedPlusAlias } from '@proton/shared/lib/mail/addresses';
import { getSupportedUID } from '@proton/shared/lib/calendar/helper';

type Case = { in: unknown; out?: unknown; error?: string };

/** mulberry32: the same numbers every time. */
const randomFrom = (seed: number) => () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const of = (input: unknown, run: () => unknown): Case => {
    try {
        return { in: input, out: JSON.parse(JSON.stringify(run() ?? null)) };
    } catch (error: any) {
        return { in: input, error: String(error?.message ?? error) };
    }
};

const vevent = (...lines: string[]) => ['BEGIN:VEVENT', ...lines, 'END:VEVENT'].join('\r\n');
const LINES = [
    'UID:abc-123@proton.me', 'DTSTAMP:20260929T100000Z', 'DTSTART;TZID=Europe/Amsterdam:20261005T100000', 'DTEND;TZID=Europe/Amsterdam:20261005T110000',
    'DTSTART;VALUE=DATE:20261224', 'DTEND;VALUE=DATE:20261227', 'DTSTART:20261005T100000', 'DTSTART;TZID=UTC:20261005T100000', 'DTSTART;TZID="America/New_York":20261105T013000',
    'DTSTART:20260231T256199Z', 'DTSTART;VALUE=DATE:20260230', 'DTSTART:20261005', 'DTSTART;VALUE=date-time:20261005T100000Z', 'DTSTART:2026--10T100000Z', 'DTEND:',
    'SUMMARY:Zahnarzt 🦷', 'SUMMARY:Komma\\, Semikolon\; Schrägstrich\\\\ neu\\nZeile\\NUnd', 'SUMMARY;LANGUAGE=de:Titel', 'SUMMARY:', 'SUMMARY:mit: Doppelpunkt; und =Gleich',
    'DESCRIPTION:Eine lange Beschreibung\\, die über fünfundsiebzig Bytes geht und Umlaute enthält: äöüß – und noch ein wenig mehr 🦄🦄🦄 Text\\n\\nAbsatz',
    'DESCRIPTION;ALTREP="data:text/html,<b>x</b>;y":kurz', 'LOCATION:Zürich\\, Hauptstraße 1', 'COMMENT:eins', 'COMMENT:zwei', 'SEQUENCE:3', 'SEQUENCE:abc', 'SEQUENCE:7x', 'PRIORITY:0',
    'STATUS:CONFIRMED', 'TRANSP:TRANSPARENT', 'CREATED:20260901T080000Z', 'LAST-MODIFIED:20260901T080000Z', 'GEO:52.370216;4.895168', 'GEO:52;4', 'URL:https://example.org/a?b=c;d,e',
    'RRULE:FREQ=WEEKLY;BYDAY=MO,WE;UNTIL=20261231T225959Z', 'RRULE:FREQ=MONTHLY;BYDAY=-1FR;COUNT=5', 'RRULE:FREQ=YEARLY;INTERVAL=2;BYMONTH=2;BYMONTHDAY=29', 'RRULE:FREQ=DAILY;COUNT=0',
    'RRULE:FREQ=DAILY;UNTIL=20261231;WKST=SU', 'RRULE:FREQ=WEEKLY;WKST=MO;INTERVAL=1;BYSETPOS=-1;BYDAY=+2MO,10TU', 'RRULE:FREQ=SOMETIMES', 'RRULE:FREQ=MONTHLY;BYMONTHDAY=40', 'RRULE:FREQ=DAILY;X-FOO=1;INTERVAL=0',
    'RRULE:COUNT=3', 'RRULE:FREQ=WEEKLY;BYDAY=XX', 'RRULE:FREQ=DAILY;BYHOUR=9;BYMINUTE=0,30;BYSECOND=+5',
    'EXDATE;TZID=Europe/Amsterdam:20261012T100000', 'EXDATE;TZID=Europe/Amsterdam:20261019T100000,20261026T100000', 'EXDATE;VALUE=DATE:20261225,20261226', 'RDATE;VALUE=PERIOD:19960403T020000Z/19960403T040000Z,19960404T010000Z/PT3H',
    'RDATE:20261005T100000Z', 'RDATE;VALUE=DATE:20261005', 'RECURRENCE-ID;TZID=Europe/Amsterdam:20261012T100000', 'RECURRENCE-ID;VALUE=DATE:20261012',
    'ORGANIZER;CN=Tobi:mailto:tobi@proton.test', 'ORGANIZER;CN="Nachname, Vorname";SENT-BY="mailto:x@proton.test":mailto:tobi@proton.test', 'ORGANIZER;CN=:mailto:a@b.test',
    'ATTENDEE;CN=Anna;ROLE=REQ-PARTICIPANT;RSVP=TRUE;PARTSTAT=NEEDS-ACTION;X-PM-TOKEN=0123456789abcdef0123456789abcdef01234567:mailto:anna@proton.test',
    'ATTENDEE;CN=Bob;DELEGATED-TO="mailto:c@x.test","mailto:d@x.test":mailto:bob@example.org', 'ATTENDEE;MEMBER="mailto:g@x.test":mailto:e@example.org', 'ATTENDEE;CN=a^nb^^c^\'d^\':mailto:f@example.org',
    'ATTENDEE;CN="a;b:c":mailto:g@example.org', 'ATTENDEE;CN=x\;y:mailto:h@example.org', 'CATEGORIES:Arbeit,Privat', 'CATEGORIES:Eins\\, zwei,drei', 'CATEGORIES:Solo', 'RESOURCES:Beamer,Raum', 'REQUEST-STATUS:2.0;Success', 'REQUEST-STATUS:3.1;Invalid;DTSTART:96',
    'X-PM-CONFERENCE-ID;X-PM-PROVIDER=2:ABCDEFGHIJ', 'X-PM-CONFERENCE-URL;X-PM-HOST=tobi@proton.test:https://meet.proton.me/join/id-ABCDEFGHIJ#pwd-abcdefghijkl', 'X-PM-PROTON-REPLY;VALUE=BOOLEAN:TRUE', 'X-PM-PROTON-REPLY;TYPE=boolean:true',
    'X-FOO:bar\\, baz', 'X-FOO;VALUE=TEXT:bar\\, baz', 'X-FOO;VALUE=INTEGER:5', 'X-FOO;VALUE=DATE:20260101', 'X-APPLE-STRUCTURED-LOCATION;VALUE=URI;X-TITLE="Straße, 1":geo:52.3,4.8', 'DURATION:PT1H30M', 'DURATION:P1W', 'DURATION:-P1DT2H', 'DURATION:PT', 'DURATION:1H', 'DURATION:PxD',
    'ATTACH;FMTTYPE=image/png;ENCODING=BASE64;VALUE=BINARY:AAAA', 'ATTACH:https://example.org/x.png', 'CLASS:PRIVATE', 'TZOFFSETFROM:+0100', 'TZOFFSETTO:-053015', 'X-TIME;VALUE=TIME:101500Z', 'X-FLOAT;VALUE=FLOAT:1.50', 'COLOR:turquoise', 'FREEBUSY:19970308T160000Z/PT3H,19970308T200000Z/PT1H',
    'kein doppelpunkt oder semikolon', 'SUMMARY;LANGUAGE=de', 'SUMMARY;=x:y', 'SUMMARY;CN="offen:y', 'SUMMARY;FOO:y', '', ' Fortsetzung', '\tFortsetzung mit Tab', 'weiter: und so', 'noch ein; Satz: hier',
];
const ALARMS = [['TRIGGER:-PT15M', 'ACTION:DISPLAY'], ['TRIGGER;VALUE=DATE-TIME:20261005T070000Z', 'ACTION:EMAIL', 'SUMMARY:x', 'ATTENDEE:mailto:a@b.test'], ['TRIGGER;RELATED=END:PT0S', 'ACTION:AUDIO', 'REPEAT:2', 'DURATION:PT5M']].map((lines) => ['BEGIN:VALARM', ...lines, 'END:VALARM'].join('\r\n'));

const icalTexts = (many: number) => {
    const random = randomFrom(20261217);
    const pick = <T,>(list: T[]) => list[Math.floor(random() * list.length)];
    const texts = [...LINES.map((line) => vevent(line)), ...ALARMS, '', 'BEGIN:VEVENT', 'END:VEVENT', 'BEGIN:VEVENT\nUID:nur-lf\nEND:VEVENT\n', '\r\n  BEGIN:VEVENT\r\nUID:x\r\nEND:VEVENT  \r\n', 'begin:vevent\r\nuid:klein\r\nend:vevent',
        'BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//x//y\r\nBEGIN:VEVENT\r\nUID:1\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:2\r\nEND:VEVENT\r\nEND:VCALENDAR', 'BEGIN:VEVENT\r\nUID:1\r\nEND:VEVENT\r\nEND:VEVENT', 'BEGIN:VEVENT\r\nUID:1\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:2\r\nEND:VEVENT'];
    for (let index = 0; index < (many || 250); index += 1) {
        let text = vevent(...Array.from({ length: 1 + Math.floor(random() * 9) }, () => (random() < 0.06 ? pick(ALARMS) : pick(LINES))));
        if (random() < 0.15) text = text.replaceAll('\r\n', '\n');
        if (random() < 0.2) {
            // damage: a character gone, doubled or exchanged somewhere
            const at = Math.floor(random() * text.length);
            const mark = pick([';', ':', '=', '"', ',', '\\', '^', '\r\n', ' ', 'Z', '9', '-', '']);
            text = text.slice(0, at) + mark + text.slice(at + Math.floor(random() * 3));
        }
        texts.push(text.isWellFormed() ? text : text.toWellFormed());
    }
    return texts;
};

const ical = (many: number): Case[] =>
    icalTexts(many).map((text) => of(text, () => {
        const component = parse(text);
        let written: string | null = null;
        try {
            written = serialize(component);
        } catch {
            // what cannot be written is not compared
        }
        return { component, written };
    }));
const folding = (many: number): Case[] => icalTexts(many).filter((text) => /\n[^A-Z]/.test(text) || many).map((text) => of(text, () => parseWithFoldingRecovery(text)));

/** Calendar files as they come by email, some of them damaged in the ways Proton repairs. */
const files = (many: number): Case[] => {
    const random = randomFrom(20261218);
    const pick = <T,>(list: T[]) => list[Math.floor(random() * list.length)];
    const dates = ['20261005', '20261005T100000', '20261005T100000Z', '2026-10-05T10:00:00Z', '2026-10-05T10:00:00.000Z', '20261005T10:00:00', '20261005T1000', '20261005T10', '20261005T100000ZZ', '20261005T100000z', '20261005T', ' 20261005T100000Z ', '2026-10-05', '20261005T1000000Z', '20261005t100000', '2026105T100000', 'morgen', '2026-10-05 10:00', '20261005T100000+0200'];
    const names = ['DTSTART', 'DTEND', 'DTSTAMP', 'LAST-MODIFIED', 'CREATED', 'RECURRENCE-ID', 'DTSTART;TZID=Europe/Amsterdam', 'DTEND;TZID=Europe/Amsterdam', 'DTSTART;VALUE=DATE', 'DTSTART;VALUE=DATE-TIME', 'EXDATE'];
    const organizers = ['ORGANIZER:mailto:a@b.test', 'ORGANIZER;CN=Anna:mailto:a@b.test', 'ORGANIZER;CN:mailto:a@b.test', 'ORGANIZER;CN=Anna;x:mailto:a@b.test', 'ORGANIZER;SENT-BY:\r\n mailto:x@b.test:mailto:a@b.test'];
    const triggers = ['-PT15M', 'PT0S', '-P1D', '-P1DT2H', 'P1W', '-PT', 'PT15', '15M', '-P0DT0H15M0S', '', 'x', '+PT5M', 'PT1H5S', '-PT-15M'];
    const texts: string[] = [];
    for (let index = 0; index < (many || 300); index += 1) {
        const lines = ['UID:a@b.test', `${pick(names.slice(0, 3))}:${pick(dates)}`];
        for (let count = Math.floor(random() * 5); count > 0; count -= 1) lines.push(random() < 0.5 ? `${pick(names)}:${pick(dates)}` : pick(LINES));
        if (random() < 0.5) lines.push(pick(organizers));
        if (random() < 0.4) lines.push('BEGIN:VALARM', 'ACTION:DISPLAY', `${pick(['TRIGGER', 'TRIGGER;RELATED=START', 'TRIGGER;VALUE=DURATION'])}:${pick(triggers)}`, 'END:VALARM');
        const other = random() < 0.2 ? [vevent(pick(LINES), pick(LINES))] : [];
        let text = [...(random() < 0.85 ? ['BEGIN:VCALENDAR'] : []), `METHOD:${pick(['REQUEST', 'REPLY', 'CANCEL'])}`, ...other, vevent(...lines), ...(random() < 0.85 ? ['END:VCALENDAR'] : [])].join('\r\n');
        if (random() < 0.3) text += '\r\n';
        // (Proton trips over plain line feeds in a file that also lacks its first or last line; Rust repairs it)
        if (random() < 0.2 && /^BEGIN:VCALENDAR[^]*END:VCALENDAR$/.test(text)) text = text.replaceAll('\r\n', '\n');
        texts.push(text.isWellFormed() ? text : text.toWellFormed());
    }
    return texts.map((text) => of(text, () => {
        const calendar: any = parseVcalendarWithRecoveryAndMaybeErrors(text);
        if (!getVcalendarHasNoErrorComponents(calendar)) return { incomplete: true };
        if (calendar.prodid?.value === '') delete calendar.prodid;
        if (!/VERSION:/i.test(text)) delete calendar.version;
        // (parts of events that cannot be read: left out)
        for (const event of calendar.components ?? []) {
            event.components = event.components?.filter((component: any) => !component.error);
            if (!event.components?.length) delete event.components;
        }
        return calendar;
    }));
};

const zones = (many: number): Case[] => {
    const random = randomFrom(42);
    const names = [...listTimeZones(), 'Asia/Calcutta', 'US/Pacific', 'Etc/UTC'];
    return Array.from({ length: many || 600 }, (_, index) => {
        const tzid = names[index % names.length];
        // half of them close to the usual days of a clock change
        const year = 1950 + Math.floor(random() * 110);
        const at = random() < 0.5 ? Date.UTC(year, random() < 0.5 ? 2 : 9, 24 + Math.floor(random() * 9), Math.floor(random() * 24), Math.floor(random() * 60)) : Date.UTC(year, 0, 1) + Math.floor(random() * 365 * 86400) * 1000;
        const fields = fromUTCDate(new Date(at));
        return of([tzid, at], () => [convertZonedDateTimeToUTC(fields, tzid), convertUTCDateTimeToZone(fields, tzid)].map((to) => Date.UTC(to.year, to.month - 1, to.day, to.hours, to.minutes, to.seconds)));
    });
};
const zoneNames = (): Case[] =>
    [...listTimeZones(), 'Asia/Calcutta', 'Asia/Katmandu', 'America/Buenos_Aires', 'Europe/Kyiv', 'W. Europe Standard Time', 'Pacific Standard Time', '(UTC+01:00) Amsterdam, Berlin, Bern, Rome, Stockholm, Vienna', 'Amsterdam, Berlin (GMT+1)', 'GMT+2', 'Eastern Standard Time',
        '/freeassociation.sourceforge.net/Europe/Berlin', '/mozilla.org/20050126_1/Europe/Paris', 'GB-Eire', 'tzone://Microsoft/Utc', 'Customized Time Zone', 'Not/A_Zone', 'utc', 'U.S. Pacific', 'Greenwich Standard Time', 'x America/New_York y']
        .map((name) => of(name, () => supportedTzid(name)));

const emails = (): Case[] =>
    ['tobi@proton.me', 'T.o-b_i+alias@Proton.ME', 'kein.at', '@nur.domain', 'a@b@c.test', 'ünï@exämple.test', '"a b"@x.test', '"a"b"@x.test', '"a\\"b"@x.test', '(kommentar)a@x.test', 'a..b@x.test', '.a@x.test', 'a.@x.test', 'a@[127.0.0.1]', 'a@localhost', 'a@x', 'a@-x.test', 'a@x_y.test', 'a@x.test1', 'a@x.1',
        'a@xn--bcher-kva.example', 'a@x.xn--p1ai', 'mailto:tobi@proton.me', 'MAILTO:Tobi@Proton.me?subject=x', 'mailto:?to=x@y.test', 'mailto:a%40b.test', 'mailto:a%20b@c.test', 'mailto:%zz@c.test', 'mailto:,x@y.test,z@y.test', 'mailto:', 'mailto', '', 'urn:uuid:1234', 'mailto:a@b.test?to=', "o'neil@x.test", `${'a'.repeat(300)}@x.test`, `a@${'x.'.repeat(140)}test`]
        .map((text) => of(text, () => ({ canonical: canonicalizeInternalEmail(text), valid: validateEmailAddress(text), to: getEmailTo(text), participant: getAttendeeEmail({ value: text, parameters: { cn: 'Anna <x>', email: 'anna@x.test' } } as any), byName: getAttendeeEmail({ value: text, parameters: { cn: 'name@x.test' } } as any) })));

const own = (Email: string, fields: object = {}) => ({ ID: `id-${Email}`, Email, Status: 1, Receive: 1, Send: 1, Type: 1, Order: 1, ...fields });
const roles = (): Case[] => {
    const addresses = [own('extern@other.test', { Type: 5 }), own('off@proton.test', { Status: 0 }), own('tobi@proton.test'), own('to.bi.s@proton.test'), own('alias@proton.test')];
    const guest = (value: string, partstat = 'NEEDS-ACTION') => ({ value: `mailto:${value}`, parameters: { cn: value, partstat } });
    const organizer = (value: string) => ({ value: `mailto:${value}`, parameters: { cn: value } });
    return [
        { organizer: null, attendees: [guest('tobi@proton.test')] }, { organizer: organizer('TOBI+x@proton.test'), attendees: [guest('anna@x.test')] }, { organizer: organizer('anna@x.test'), attendees: [guest('anna@x.test', 'ACCEPTED'), guest('tobi@proton.test')] },
        { organizer: organizer('anna@x.test'), attendees: [guest('tobi@proton.test'), guest('tobis@proton.test', 'ACCEPTED'), guest('alias@proton.test', 'DECLINED')] }, { organizer: organizer('anna@x.test'), attendees: [guest('alias@proton.test'), guest('tobi@proton.test')] },
        { organizer: organizer('anna@x.test'), attendees: [guest('off@proton.test', 'TENTATIVE'), guest('alias@proton.test')] }, { organizer: organizer('anna@x.test'), attendees: [guest('off@proton.test')] }, { organizer: organizer('anna@x.test'), attendees: [guest('extern@other.test')] }, { organizer: organizer('anna@x.test'), attendees: [] },
        { organizer: organizer('anna@x.test'), attendees: [guest('tobi@proton.test', 'DELEGATED')] },
    ].map((input) => of({ ...input, addresses }, () => {
        const self: any = getSelfAddressData({ organizer: input.organizer ?? undefined, attendees: input.attendees, addresses: addresses as any } as any);
        return { isOrganizer: Boolean(self.isOrganizer), isAttendee: Boolean(self.isAttendee), selfEmail: self.selfAddress?.Email, selfAttendeeIndex: self.selfAttendeeIndex };
    }));
};

const SETTINGS = { DefaultPartDayNotifications: [{ Type: 1, Trigger: '-PT15M' }, { Type: 0, Trigger: '-PT1H' }], DefaultFullDayNotifications: [{ Type: 1, Trigger: '-PT15H' }] };
const alarms = (many: number): Case[] => {
    const random = randomFrom(7);
    const triggers = ['-PT15M', 'PT0S', '-PT0S', '-P1D', '-P1W', '-PT90M', '-PT1H30M', '-P1DT2H', '-PT15H', '-P1W6DT10H10M', '-P2W', 'PT9H', 'P1D', 'PT10M', '-P6DT14H30M', '-P13D', '-P7DT9H', '-PT24H', '-PT1440M', '-PT36H', '-P0DT0H15M0S', '-PT90S', 'P1DT9H', '-P1WT1H', 'kaputt', '', '-PT'];
    for (let index = 0; index < (many || 150); index += 1) {
        const number = (max: number) => (random() < 0.5 ? 0 : Math.floor(random() * max));
        const [w, d, h, m] = [number(5), number(9), number(26), number(70)];
        triggers.push(`${random() < 0.85 ? '-' : ''}P${w ? `${w}W` : ''}${d ? `${d}D` : ''}${h || m || !(w || d) ? 'T' : ''}${h ? `${h}H` : ''}${m || !(w || d || h) ? `${m}M` : ''}`);
    }
    const cases: Case[] = [];
    for (const [index, trigger] of triggers.entries())
        for (const allDay of [false, true])
            cases.push(of({ notifications: [{ Type: index % 2, Trigger: trigger }], allDay, title: index % 3 ? ' Team-Essen, 12 Uhr ' : null, email: index % 5 ? 'me@proton.test' : null }, () => null));
    cases.push(...[null, []].flatMap((notifications) => [false, true].map((allDay) => of({ notifications, allDay, title: 'x', email: null }, () => null))));
    return cases.map(({ in: input }: any) => of({ ...input, settings: SETTINGS }, () => remindersOf({ component: 'vevent', ...(input.title === null ? {} : { summary: { value: input.title } }), components: alarmsFromNotifications(input.notifications, input.allDay, SETTINGS) } as any, !input.notifications, input.email ?? undefined)));
};
const colours = (): Case[] => {
    const random = randomFrom(3);
    const hex = () => `#${Math.floor(random() * 0x1000000).toString(16).padStart(6, '0')}${random() < 0.3 ? 'FF' : ''}`;
    return [['#abc', null], ['abc', '#F78400'], ['#12345', null], ...Array.from({ length: 300 }, () => [hex(), random() < 0.5 ? '#F78400' : random() < 0.5 ? hex() : null])].map((input) => of(input, () => normalizeCalendarColor(input[0] as string, (input[1] as string) ?? undefined)));
};
const conferences = (): Case[] =>
    [['X-PM-CONFERENCE-ID;X-PM-PROVIDER=2:ABCDEFGHIJ', 'X-PM-CONFERENCE-URL;X-PM-HOST=tobi@proton.test:https://meet.proton.me/join/id-ABCDEFGHIJ#pwd-x'], ['X-PM-CONFERENCE-ID;X-PM-PROVIDER=1:123', 'X-PM-CONFERENCE-URL;X-PM-PASSWORD="a;b":https://zoom.test/j/123'], ['X-PM-CONFERENCE-ID:123', 'X-PM-CONFERENCE-URL:https://x.test'], ['X-PM-CONFERENCE-ID:', 'X-PM-CONFERENCE-URL:'], ['X-PM-CONFERENCE-ID:1'], []]
        .map((lines) => of(vevent('UID:x', ...lines), () => conferenceOf(parse(vevent('UID:x', ...lines)) as any)));

// ---- Repeating events. Only rules that can match: ical.js looks for ever for the others (Rust gives up). ----
const WEEKDAYS = ['SU', 'MO', 'TU', 'WE', 'TH', 'FR', 'SA'];
const maker = (seed: number) => {
    const random = randomFrom(seed);
    const pick = <T,>(list: T[]) => list[Math.floor(random() * list.length)];
    const some = (many: number, make: () => any) => [...new Set(Array.from({ length: 1 + Math.floor(random() * many) }, make))];
    const number = (from: number, to: number) => from + Math.floor(random() * (to - from + 1));
    const pad = (value: number) => String(value).padStart(2, '0');
    const part = (name: string, values: any[]) => `;${name}=${values.join(',')}`;
    const day = (positions: number[]) => `${random() < 0.5 ? '' : pick(positions)}${pick(WEEKDAYS)}`;
    const rule = () => {
        const freq = pick(['DAILY', 'WEEKLY', 'WEEKLY', 'MONTHLY', 'MONTHLY', 'YEARLY', 'YEARLY', 'HOURLY']);
        let out = `FREQ=${freq}`;
        const maybe = (chance: number, text: () => string) => void (random() < chance && (out += text()));
        maybe(0.4, () => `;INTERVAL=${pick([1, 1, 2, 3, 4, 5, 10, 13])}`);
        const plain = () => part('BYDAY', some(4, () => pick(WEEKDAYS)));
        const positioned = () => part('BYDAY', some(3, () => day([1, 2, 3, 4, 5, -1, -2, -4])));
        const months = () => part('BYMONTH', some(3, () => number(1, 12)).sort((a, b) => a - b));
        if (freq === 'DAILY') { maybe(0.3, plain); maybe(0.2, months); maybe(0.1, () => part('BYMONTHDAY', some(3, () => number(1, 28)))); maybe(0.1, () => part('BYHOUR', some(2, () => number(0, 23)).sort((a, b) => a - b))); }
        if (freq === 'HOURLY') { maybe(0.3, plain); maybe(0.2, () => part('BYMINUTE', [0, 20, 40])); }
        if (freq === 'WEEKLY') { maybe(0.8, plain); maybe(0.1, months); maybe(0.1, () => part('BYHOUR', [9, 17])); }
        if (freq === 'MONTHLY') {
            const kind = random();
            if (kind < 0.3) out += part('BYMONTHDAY', some(3, () => pick([1, 2, 5, 13, 15, 28, 29, 30, 31, -1, -2, -5])));
            else if (kind < 0.6) out += positioned();
            else if (kind < 0.75) out += `${part('BYDAY', some(5, () => pick(WEEKDAYS)))};BYSETPOS=${pick(['1', '-1', '2', '1,-1', '3', '-2'])}`;
            else if (kind < 0.85) out += `;BYDAY=${pick(WEEKDAYS)};BYMONTHDAY=${pick(['13', '1,2,3,4,5,6,7', '8,9,10,11,12,13,14', '-1,-2,-3'])}`;
            else if (kind < 0.9) out += `;BYMONTH=${number(1, 12)};BYMONTHDAY=${number(1, 28)}`;
        }
        if (freq === 'YEARLY') {
            const kind = random();
            if (kind < 0.2) out += `${months()}${part('BYMONTHDAY', some(2, () => pick([1, 15, 28, 29, 30, 31, -1])))}`;
            else if (kind < 0.4) out += `${months()}${positioned()}`;
            else if (kind < 0.5) out += `${months()}${part('BYDAY', some(3, () => pick(WEEKDAYS)))};BYSETPOS=${pick(['1', '-1', '2'])}`;
            else if (kind < 0.6) out += part('BYDAY', some(2, () => day([1, 10, 20, 52, -1, -10])));
            else if (kind < 0.7) out += part('BYYEARDAY', some(3, () => pick([1, 60, 100, 200, 365, -1, -100])).sort((a, b) => a - b));
            else if (kind < 0.75) out += months();
            else if (kind < 0.8) out += part('BYMONTHDAY', some(2, () => pick([1, 15, 31, -1])));
            else if (kind < 0.85) out += `;BYWEEKNO=${number(1, 51)};BYDAY=${pick(WEEKDAYS)}`;
            else if (kind < 0.9) out += `;BYDAY=${pick(WEEKDAYS)};BYMONTHDAY=13`;
        }
        maybe(0.1, () => `;WKST=${pick(WEEKDAYS)}`);
        const end = random();
        if (end < 0.35) out += `;COUNT=${pick([0, 1, 2, 3, 5, 10, 30])}`;
        else if (end < 0.65) out += `;UNTIL=${number(2026, 2031)}${pad(number(1, 12))}${pad(number(1, 28))}${random() < 0.8 ? `T${pad(number(0, 23))}5959Z` : ''}`;
        return out;
    };
    const ZONES = ['Europe/Amsterdam', 'America/New_York', 'Asia/Kolkata', 'Australia/Sydney'];
    const event = (recurs = rule()) => {
        const [year, month, date, hour] = [number(2024, 2027), number(1, 12), number(1, 28) + (random() < 0.1 ? 1 : 0), number(0, 23)];
        const ymd = `${year}${pad(month)}${pad(Math.min(date, 28 + (month === 2 ? 0 : 1)))}`;
        const kind = random();
        if (kind < 0.25 && !/HOURLY|BYHOUR|BYMINUTE/.test(recurs)) {
            const days = number(1, 3);
            const end = new Date(Date.UTC(year, month - 1, Number(ymd.slice(6)) + days)).toISOString().slice(0, 10).replaceAll('-', '');
            return [`DTSTART;VALUE=DATE:${ymd}`, ...(random() < 0.8 ? [`DTEND;VALUE=DATE:${end}`] : [`DURATION:P${days}D`]), `RRULE:${recurs}`, ...(random() < 0.3 ? [`EXDATE;VALUE=DATE:${end}`] : [])];
        }
        const zone = kind < 0.4 ? null : kind < 0.45 ? '' : pick(ZONES);
        const at = (name: string, day: string, h: number, m = 0, z = zone) => `${name}${z ? `;TZID=${z}` : ''}:${day}T${pad(h)}${pad(m)}00${z === null ? 'Z' : ''}`;
        return [at('DTSTART', ymd, hour), random() < 0.2 ? `DURATION:${pick(['PT45M', 'P1DT2H', 'PT26H'])}` : at('DTEND', ymd, Math.min(hour + number(0, 3), 23), 30, random() < 0.1 && zone ? pick(ZONES) : zone), `RRULE:${recurs}`, ...(random() < 0.3 ? [at('EXDATE', ymd, hour)] : [])];
    };
    return { random, pick, number, rule, event };
};
const parsedEvent = (text: string) => new ProtonCalendarAPI({ username: 'u', password: 'p' }).parseIcsToVevents(text)[0] as any;
const series = (many: number): Case[] => {
    const { event, number } = maker(11);
    return Array.from({ length: many || 900 }, () => {
        const text = vevent('UID:s', 'DTSTAMP:20260101T000000Z', ...event());
        const from = Date.UTC(number(2024, 2028), number(0, 11), number(1, 28));
        const to = from + number(1, 400) * 86_400_000;
        return of([text, from, to], () => {
            const component = parsedEvent(text);
            const times = (list: any[]) => list.map((entry) => [+entry.localStart, +entry.localEnd, entry.occurrenceNumber, ...(entry.utcStart ? [+entry.utcStart, +entry.utcEnd] : [])]);
            return { between: times(getOccurrencesBetween(component, from, to)), first: times(getOccurrences({ component, maxCount: 7 })), lastEnd: seriesLastEndOf(component), busy: busyPeriodsOf(text, from, to, []) };
        });
    });
};
/** Two rules, mostly one a rewriting or a small change of the other. */
const rules = (many: number): Case[] => {
    const { event, rule, random, pick, number } = maker(12);
    return Array.from({ length: many || 700 }, () => {
        const old = rule();
        const changes = [(text: string) => text, (text: string) => text.replace(/;INTERVAL=1\b/, ''), (text: string) => `${text.replace(/;(COUNT|UNTIL)=[^;]*/, '')};COUNT=${number(1, 12)}`, (text: string) => text.replace(/;(COUNT|UNTIL)=[^;]*/, ''), (text: string) => `${text.replace(/;(COUNT|UNTIL)=[^;]*/, '')};UNTIL=2028${pick(['0101T000000Z', '0630', '1231T235959Z'])}`, (text: string) => text.replace(/BYDAY=([^;]*)/, (_, days) => `BYDAY=${days.split(',').reverse().join(',')}`), (text: string) => `${text.replace(/;WKST=../, '')};WKST=${pick(WEEKDAYS)}`, () => rule()];
        const lines = event(old);
        // (an hourly rule on an all-day event never gets anywhere)
        let renewed = pick(changes)(pick(changes)(old));
        while (/VALUE=DATE/.test(lines[0]) && /HOURLY|BYHOUR|BYMINUTE/.test(renewed)) renewed = rule();
        const other = random() < 0.1 ? lines.filter((line) => !line.startsWith('RRULE')) : lines.map((line) => (line.startsWith('RRULE') ? `RRULE:${renewed}` : line));
        const texts = [lines, other].map((each) => vevent('UID:s', 'DTSTAMP:20260101T000000Z', ...each));
        return of(texts, () => {
            const [a, b] = texts.map(parsedEvent);
            return { equal: getIsRruleEqual(a.rrule, b.rrule), ignoringWeekStart: getIsRruleEqual(a.rrule, b.rrule, true), subset: Boolean(getIsRruleSubset(b, a)) };
        });
    });
};
const busy = (many: number): Case[] => {
    const { random, pick, number } = maker(13);
    return Array.from({ length: many || 150 }, () => {
        const periods = Array.from({ length: number(0, 9) }, () => { const start = number(0, 90); return { start, end: start + number(0, 30), allDay: random() < 0.3, ...(random() < 0.4 ? { tentative: true } : {}) }; });
        return of([periods, 10, 100], () => mergeBusyPeriods(periods, 10, 100));
    }).concat([[['ATTENDEE;PARTSTAT=DECLINED:mailto:Me@proton.test']], [['ATTENDEE;PARTSTAT=tentative:MAILTO:me@proton.test']], [['STATUS:CANCELLED']], [['TRANSP:transparent']], [['STATUS:TENTATIVE']], [[], ['RECURRENCE-ID:20260302T090000Z', 'DTSTART:20260303T120000Z', 'DTEND:20260303T130000Z']], [[], ['RECURRENCE-ID:20260302T090000Z', 'DTSTART:20260303T120000Z', 'STATUS:CANCELLED']]].flatMap(([master, exception]) => [[], ['RRULE:FREQ=DAILY;COUNT=4']].map((recurs) => {
        const ics = ['BEGIN:VCALENDAR', vevent('UID:b', 'DTSTART:20260301T090000Z', pick(['DTEND:20260301T100000Z', 'DURATION:PT90M', 'SUMMARY:ohne Ende']), ...recurs, ...master), ...(exception ? [vevent('UID:b', ...exception)] : []), 'END:VCALENDAR'].join('\r\n');
        const window = [Date.UTC(2026, 1, 1), Date.UTC(2026, 3, 1)];
        return of([ics, ...window, ['me@PROTON.test']], () => busyPeriodsOf(ics, window[0], window[1], ['me@PROTON.test']));
    })));
};
/** What a calendar app sends: DURATION, old zone names, alarms. */
const incoming = (many: number): Case[] => {
    const { random, pick, number } = maker(14);
    const trigger = () => (random() < 0.3 ? `;VALUE=DATE-TIME:2026${pick(['0301', '0329', '1024', '1020'])}T${String(number(0, 23)).padStart(2, '0')}${pick(['00', '15', '59'])}00Z` : `${pick(['', '', ';RELATED=START', ';RELATED=END'])}:${pick(['-', '-', '-', ''])}${pick(['PT15M', 'PT0S', 'P1D', 'PT1H30M', 'P1W', 'P6DT15H', 'PT90M', 'PT0H15M', 'P2W3D', 'PT36H', 'PT20000M', 'PT90S', 'P8000D'])}`);
    const alarm = () => ['BEGIN:VALARM', ...(random() < 0.95 ? [`TRIGGER${trigger()}`] : []), `ACTION:${pick(['DISPLAY', 'DISPLAY', 'EMAIL', 'AUDIO', 'display', 'PROCEDURE'])}`, ...(random() < 0.1 ? ['REPEAT:2'] : []), ...(random() < 0.1 ? ['DURATION:PT5M'] : []), 'END:VALARM'].join('\r\n');
    const times = ['DTSTART;TZID=Europe/Amsterdam:20260329T013000', 'DTSTART;TZID=Europe/Amsterdam:20261025T013000', 'DTSTART;TZID=Asia/Calcutta:20261025T093000', 'DTSTART;TZID=Not/AZone:20261025T093000', 'DTSTART:20261025T093000', 'DTSTART:20261025T093000Z', 'DTSTART;VALUE=DATE:20261025', 'DTSTART;TZID=Etc/UTC:20261025T093000'];
    const ends = ['DTEND;TZID=Europe/Amsterdam:20261025T113000', 'DURATION:PT1H', 'DURATION:PT2H', 'DURATION:P1DT1H', 'DURATION:P1W', 'DURATION:-PT1H', 'DURATION:P1D', 'DURATION:PT26H', 'SUMMARY:x'];
    return Array.from({ length: many || 500 }, () => {
        const text = vevent('UID:i', pick(times), pick(ends), ...(random() < 0.3 ? ['EXDATE;TZID=Asia/Calcutta:20261026T093000,20261027T093000', 'RDATE;TZID=US/Pacific:20261026T093000'] : []), ...Array.from({ length: number(0, 4) }, alarm), ...(random() < 0.05 ? Array.from({ length: 12 }, (_, index) => alarm().replace(/TRIGGER.*/, `TRIGGER:-PT${index + 1}M`)) : []));
        const [isNew, zone, settings] = [random() < 0.5, pick(['Europe/Amsterdam', 'UTC', 'America/New_York']), pick([SETTINGS, {}])];
        return of({ text, isNew, zone, settings }, () => {
            const component = parsedEvent(text);
            const { components: _alarms, ...rest } = component;
            return { event: rest, notifications: decideReminders(component, settings, { isCreate: isNew, timeZone: zone }).notifications, blocks: alarmBlocksOf(text) };
        });
    });
};
const sameReminders = (): Case[] => {
    const { pick, number } = maker(15);
    const list = () => Array.from({ length: number(0, 3) }, () => ({ Type: number(0, 1), Trigger: pick(['-PT15M', '-PT0H15M', 'PT0S', '-PT0M', '-PT90M', '-PT1H30M', 'quatsch', '-P1D', '-PT24H']) }));
    return Array.from({ length: 200 }, () => [list(), list()]).map((lists) => of(lists, () => sameNotifications(lists[0], lists[1])));
};

// ---- Emails: every language, many regions, all kinds of changes ----
const REGIONS = [null, 'en-US', 'en-GB', 'en-NL', 'nl-NL', 'de-DE', 'de_AT', 'fr-CH', 'pt-PT', 'zh-HK', 'ja-JP', 'xx', 'sr-Latn', 'ko-KR', 'ar-EG', 'uk-UA', 'eu-ES', 'nb-NO', 'zh'];
const emailTexts = async (many: number): Promise<Case[]> => {
    const { random, pick, number } = maker(16);
    const TEXTS = ['Team lunch', ' Zahnarzt 🦷 ', '', 'A, B; C\\\\n2', '<b>fett</b> &amp; mehr', 'x < y > z', 'Zeile 1\\nZeile 2'];
    const PLACES = ['Room 2', '', '<a href="https://example.org/a">hier</a>', 'https://example.org/a'];
    const one = () => {
        const [month, day, hour] = [number(1, 12), number(1, 28), number(0, 22)];
        const pad = (value: number) => String(value).padStart(2, '0');
        const zone = pick(['Europe/Amsterdam', 'America/St_Johns', 'Asia/Kolkata', 'UTC']);
        const day1 = `2026${pad(month)}${pad(day)}`;
        const times = random() < 0.3 ? [`DTSTART;VALUE=DATE:${day1}`, ...(random() < 0.8 ? [`DTEND;VALUE=DATE:2027${day1.slice(4)}`.replace('2027', random() < 0.5 ? '2027' : '2026')] : [])] : [`DTSTART;TZID=${zone}:${day1}T${pad(hour)}3000`, ...(random() < 0.85 ? [`DTEND;TZID=${pick([zone, 'Asia/Tokyo'])}:${day1}T${pad(hour + 1)}0000`] : [])];
        return ['UID:e@proton.test', 'DTSTAMP:20260101T000000Z', ...times, ...(random() < 0.9 ? [`SUMMARY:${pick(TEXTS)}`] : []), ...(random() < 0.5 ? [`LOCATION:${pick(PLACES)}`] : []), ...(random() < 0.5 ? [`DESCRIPTION:${pick(TEXTS)}`] : []), ...(random() < 0.2 ? [`COMMENT:${pick(['Bis gleich', 'See you'])}`] : []), ...(random() < 0.2 ? ['RRULE:FREQ=WEEKLY'] : []), ...(random() < 0.2 ? [`RECURRENCE-ID;TZID=${zone}:20260105T093000`] : []), ...(random() < 0.2 ? ['EXDATE;TZID=Asia/Tokyo:20260105T093000'] : []),
            'ORGANIZER;CN=Tobi:mailto:tobi@proton.test', 'ATTENDEE;CN=Anna;PARTSTAT=NEEDS-ACTION;ROLE=REQ-PARTICIPANT:mailto:anna@proton.test', 'ATTENDEE;CN=Bob;PARTSTAT=ACCEPTED:mailto:bob@example.org', 'SEQUENCE:2', 'X-PM-SESSION-KEY:abc', 'X-PM-SHARED-EVENT-ID:def', 'X-PM-PROTON-REPLY;VALUE=BOOLEAN:TRUE', 'COLOR:#8080FF', ...(random() < 0.3 ? [ALARMS[0]] : [])];
    };
    const cases: Case[] = [];
    const codes = [null, 'xx', ...INVITATION_LANGUAGES.map(({ code }: any) => code)];
    for (let index = 0; index < (many || 900); index += 1) {
        const base = one();
        const other = random() < 0.5 ? one() : base.map((line) => (random() < 0.15 && /^(SUMMARY|LOCATION|DESCRIPTION|COMMENT)/.test(line) ? `${line.split(':')[0]}:${pick(TEXTS)}` : line));
        const input = { event: vevent(...base), old: random() < 0.6 ? vevent(...other) : null, method: pick(['REQUEST', 'CANCEL', 'REPLY']), isNew: random() < 0.5, wholeSeries: random() < 0.2, answer: pick(['ACCEPTED', 'TENTATIVE', 'DECLINED']), language: codes[index % codes.length], region: pick(REGIONS), hours: pick([null, null, 12, 24]) };
        const language = await prepareInvitationLanguage(input.language, { region: input.region, timeFormat: input.hours as any });
        cases.push(of(input, () => {
            const [component, old] = [parse(input.event) as any, input.old ? (parse(input.old) as any) : undefined];
            const params: any = { method: input.method, vevent: component, oldVevent: old, isCreateEvent: input.isNew, recurringType: input.wholeSeries ? RECURRING_TYPES.ALL : undefined, partstat: input.answer, emailAddress: 'me@proton.test', ...dateParamsFor(language) };
            const [first, second] = component.attendee;
            return { ...inInvitationLanguage(language, () => ({ subject: generateEmailSubject(params), body: generateEmailBody(params) })), news: old ? getHasUpdatedInviteData({ newVevent: component, oldVevent: old }) : false, ics: createInviteIcs({ method: input.method as any, prodId: '-//x//EN', vevent: component, attendeesTo: input.method === 'REPLY' ? [second] : [first, second], keepDtstamp: true }) };
        }));
    }
    return cases;
};
const guests = async (): Promise<Case[]> => {
    await loadCryptoWorker();
    const GUESTS = ['ATTENDEE;CN=Anna;ROLE=opt-participant;RSVP=true;PARTSTAT=ACCEPTED:mailto:anna@proton.test', 'ATTENDEE;CN="Müller, Bob";PARTSTAT=quatsch:mailto:b.ob@gmail.com', 'ATTENDEE;CN=Bob:mailto:BOB+x@gmail.com', `ATTENDEE;CN=${'n'.repeat(250)};RSVP=FALSE:mailto:lang@example.org`, 'ATTENDEE;ROLE=CHAIR;X-PM-TOKEN=0123456789abcdef0123456789abcdef01234567:mailto:t@example.org', 'ATTENDEE;X-PM-TOKEN=kurz:mailto:ü@example.org', 'ATTENDEE;CN=x;X-PM-COMMENT=a <b>b</b> <x> c:mailto:c@example.org', 'ATTENDEE;EMAIL=e@example.org:urn:uuid:1', 'ATTENDEE:mailto:unbekannt@example.org'];
    const { pick, number } = maker(17);
    const cases: Case[] = [];
    for (let index = 0; index < 120; index += 1) {
        const text = vevent('UID:gäste@proton.test', ...Array.from({ length: number(1, 4) }, () => pick(GUESTS)));
        try {
            const event: any = parse(text);
            const made: any = await withPmAttendees(event, async (list: string[]) => Object.fromEntries(list.filter((email) => !email.startsWith('unbekannt')).map((email) => [email, canonicalizeEmailByGuess(email)])));
            cases.push({ in: text, out: JSON.parse(JSON.stringify({ guests: made.attendee, same: getEquivalentAttendees(made.attendee) ?? [], sameBefore: getEquivalentAttendees(event.attendee) ?? [], found: findAttendee('An.na@proton.test', event.attendee).index })) });
        } catch (error: any) {
            cases.push({ in: text, error: String(error?.message ?? error) });
        }
    }
    return cases;
};
const addresses = (): Case[] =>
    [['tobi@proton.me', 'to.bi+work@proton.me'], ['tobi+a@proton.me', 'tobi+b@proton.me'], ['a.B+c@GMAIL.com', 'x+@y.test'], ['A+b@Outlook.com', ''], ['Kein.At', 'x+y'], ['u@custom.test', 'u+tag+two@custom.test'], [`${'ü'.repeat(120)}@${'x'.repeat(120)}`, 'a']]
        .map((input) => of(input, () => ({ guessed: canonicalizeEmailByGuess(input[0]), alias: getSupportedPlusAlias({ selfAddressEmail: input[0], selfAttendeeEmail: input[1] }), uid: getSupportedUID(input[0]) })));

/** The calendar's passphrase as one message, from the two packets a new calendar is sent with. */
const armoredPassphrase = async ({ Passphrase }: any) => {
    const [data, packet] = [Passphrase.DataPacket, Passphrase.KeyPacket].map((text: string) => Uint8Array.fromBase64(text));
    return CryptoProxy.getArmoredMessage({ binaryMessage: new Uint8Array([...packet, ...data]) });
};

/**
 * Whole events: encrypted by Proton's own code with keys made up here, changed the way Proton's API and other clients
 * change them, and read by the library. (New keys every time, so this file is only written when it is asked for.)
 */
export const recordEvents = async () => {
    await loadCryptoWorker();
    const passphrase = 'recorded test keys, made up';
    const key = async (name: string) => {
        const privateKey = await CryptoProxy.generateKey({ userIDs: [{ name, email: `${name}@proton.test` }] });
        return { privateKey, publicKey: await CryptoProxy.importPublicKey({ armoredKey: await CryptoProxy.exportPublicKey({ key: privateKey }) }), armored: await CryptoProxy.exportPrivateKey({ privateKey, passphrase }) };
    };
    const [address, calendar, stranger] = [await key('tobi'), await key('calendar'), await key('stranger')];
    const addressKeys = [{ ID: 'a', privateKey: address.privateKey, publicKey: address.publicKey, primary: 1 }] as any;
    const calendarKeys = [{ privateKey: calendar.privateKey, publicKey: calendar.publicKey, Key: { ID: 'c', Flags: 3, PassphraseID: 'p' } }] as any;
    const strangersKeys = [{ privateKey: stranger.privateKey, publicKey: stranger.publicKey, Key: { ID: 's', Flags: 3, PassphraseID: 'p' } }] as any;
    const addresses = [own('tobi@proton.test'), own('tobi@pm.test', { Order: 2 })];
    const api: any = new ProtonCalendarAPI({ username: 'u', password: 'p' });
    api.session = { UID: 's' };
    api.userData = { addressKeys, addresses };
    api.resolveCalendarData = async () => ({ calendarID: 'cal-1', memberID: 'm', calendarKeys, calendarSettings: SETTINGS });
    let count = 0;
    const make = async (lines: string[], raw: any = {}, options: any = {}) => {
        const [parsed] = api.parseIcsToVevents(['BEGIN:VCALENDAR', 'VERSION:2.0', 'BEGIN:VEVENT', 'DTSTAMP:20260929T100000Z', 'SEQUENCE:0', ...lines, 'END:VEVENT', 'END:VCALENDAR'].join('\r\n'));
        const component = await withPmAttendees(parsed, async (list: string[]) => Object.fromEntries(list.map((email) => [email, canonicalizeInternalEmail(email)])));
        const keys = await getCreationKeys({ newAddressKeys: addressKeys, newCalendarKeys: options.strangers ? strangersKeys : calendarKeys });
        const data: any = await createCalendarEvent({ eventComponent: component, isCreateEvent: true, isSwitchCalendar: false, hasDefaultNotifications: true, ...keys } as any);
        count += 1;
        const at = +new Date('2026-10-05T08:00:00Z') / 1000;
        const event: any = {
            ID: `ev-${count}`, CalendarID: 'cal-1', UID: parsed.uid.value, SharedEventID: 's', CreateTime: 1790000000, ModifyTime: 1790000000 + count, StartTime: at, EndTime: at + 3600, StartTimezone: 'Europe/Amsterdam', EndTimezone: 'Europe/Amsterdam', FullDay: 0, Color: null, IsOrganizer: 1, AddressKeyPacket: null, AddressID: null,
            SharedKeyPacket: data.SharedKeyPacket, CalendarKeyPacket: data.CalendarKeyPacket ?? null, SharedEvents: data.SharedEventContent || [], CalendarEvents: data.CalendarEventContent || [], AttendeesEvents: data.AttendeesEventContent || [], AttendeesInfo: { Attendees: (data.Attendees || []).map((entry: any, index: number) => ({ ID: `at-${index}`, Token: entry.Token, Status: 0, UpdateTime: 0, Comment: null })), MoreAttendees: 0 }, Notifications: null, ...raw,
        };
        for (const list of [event.SharedEvents, event.CalendarEvents, event.AttendeesEvents]) for (const part of list) part.Author = 'tobi@proton.test';
        await options.change?.(event);
        return event;
    };
    const TIMED = ['DTSTART;TZID=Europe/Amsterdam:20261005T100000', 'DTEND;TZID=Europe/Amsterdam:20261005T110000'];
    const GUESTS = ['ORGANIZER;CN=Tobi:mailto:tobi@proton.test', 'ATTENDEE;CN=Anna;ROLE=REQ-PARTICIPANT;RSVP=TRUE;PARTSTAT=NEEDS-ACTION:mailto:anna@proton.test', 'ATTENDEE;CN="Müller, Bob";ROLE=OPT-PARTICIPANT;RSVP=TRUE;PARTSTAT=NEEDS-ACTION:mailto:bob@example.org', 'ATTENDEE;CN=tobi@pm.test:mailto:tobi@pm.test'];
    const INVITED = ['ORGANIZER;CN=Anna:mailto:anna@proton.test', ...GUESTS.slice(1)];
    const sharedKey = async (event: any) => (await CryptoProxy.decryptSessionKey({ binaryMessage: Uint8Array.fromBase64(event.SharedKeyPacket), decryptionKeys: [calendar.privateKey] }))!;
    const events = [
        await make(['UID:simple@proton.test', ...TIMED, 'SUMMARY:Zahnarzt 🦷', 'DESCRIPTION:Zeile 1\\nZeile 2\; mit\\, Zeichen', 'LOCATION:Zürich', 'TRANSP:TRANSPARENT', 'STATUS:CONFIRMED']),
        await make(['UID:empty@proton.test', ...TIMED]),
        await make(['UID:day@proton.test', 'DTSTART;VALUE=DATE:20261005', 'DTEND;VALUE=DATE:20261007', 'SUMMARY:Urlaub'], { FullDay: 1, StartTime: 1791158400, EndTime: 1791331200, StartTimezone: 'UTC' }),
        await make(['UID:series@proton.test', ...TIMED, 'RRULE:FREQ=WEEKLY;BYDAY=MO,WE;UNTIL=20261231T225959Z', 'EXDATE;TZID=Europe/Amsterdam:20261012T100000', 'EXDATE;TZID=Europe/Amsterdam:20261019T100000', 'SUMMARY:Serie']),
        await make(['UID:series@proton.test', 'RECURRENCE-ID;TZID=Europe/Amsterdam:20261007T100000', ...TIMED, 'SUMMARY:Serie (verschoben)']),
        await make(['UID:utc@proton.test', 'DTSTART:20261005T080000Z', 'DTEND:20261005T090000Z', 'SUMMARY:UTC'], { StartTimezone: 'UTC', ModifyTime: 0 }),
        await make(['UID:reminders@proton.test', ...TIMED, 'SUMMARY:Erinnert'], { Notifications: [{ Type: 1, Trigger: '-PT30M' }, { Type: 0, Trigger: '-P1D' }, { Type: 1, Trigger: 'PT5M' }] }),
        await make(['UID:noreminders@proton.test', ...TIMED, 'SUMMARY:Nie erinnert'], { Notifications: [], Color: '#EC3E7C' }),
        await make(['UID:wrongreminder@proton.test', ...TIMED, 'SUMMARY:x'], { Notifications: [{ Type: 1, Trigger: 'quatsch' }] }),
        await make(['UID:video@proton.test', ...TIMED, 'SUMMARY:Meet', 'X-PM-CONFERENCE-ID;X-PM-PROVIDER=2:ABCDEFGHIJ', 'X-PM-CONFERENCE-URL;X-PM-HOST=tobi@proton.test:https://meet.proton.me/join/id-ABCDEFGHIJ#pwd-abcdefghijkl']),
        await make(['UID:meeting@proton.test', ...TIMED, 'SUMMARY:Besprechung', ...GUESTS], {}, { change: async (event: any) => {
            const [anna, bob] = event.AttendeesInfo.Attendees;
            const encrypted = await CryptoProxy.encryptMessage({ textData: 'Komme später ✓\r\nzweite Zeile', sessionKey: await sharedKey(event), signingKeys: [address.privateKey], format: 'binary', signatureContext: { value: 'calendar.rsvp.comment.meeting@proton.test', critical: true } });
            Object.assign(anna, { Status: 3, Comment: { Message: (encrypted.message as any).toBase64(), Type: 1 } });
            Object.assign(bob, { Status: 2, Comment: { Message: 'im Klartext', Type: 0 } });
        } }),
        await make(['UID:badcomment@proton.test', ...TIMED, 'SUMMARY:Besprechung', ...GUESTS], {}, { change: async (event: any) => void Object.assign(event.AttendeesInfo.Attendees[0], { Status: 1, Comment: { Message: 'AAAA', Type: 1 } }) }),
        await make(['UID:invited@proton.test', ...TIMED, 'SUMMARY:Einladung', ...INVITED], { IsOrganizer: 0 }, { change: async (event: any) => void (event.AttendeesInfo.Attendees[2].Status = 1) }),
        await make(['UID:autoadded@proton.test', ...TIMED, 'SUMMARY:Von Proton eingetragen', ...INVITED], { IsOrganizer: 0 }, { change: async (event: any) => {
            const { data, algorithm } = await sharedKey(event);
            Object.assign(event, { AddressID: 'id-tobi@proton.test', AddressKeyPacket: ((await CryptoProxy.encryptSessionKey({ data, algorithm, encryptionKeys: [address.publicKey], format: 'binary' })) as any).toBase64(), SharedKeyPacket: null });
        } }),
        await make(['UID:folded@proton.test', ...TIMED, 'SUMMARY:Schlecht gefaltet'], {}, { change: async (event: any) => void (event.SharedEvents.push({ Type: 0, Data: 'BEGIN:VEVENT\r\nUID:folded@proton.test\r\nLOCATION:eine Straße\r\nund noch eine Zeile\r\nEND:VEVENT', Signature: null, Author: 'x' })) }),
        await make(['UID:brokenpart@proton.test', ...TIMED, 'SUMMARY:x'], {}, { change: async (event: any) => void (event.SharedEvents.push({ Type: 0, Data: 'BEGIN:VEVENT\r\nDTSTART:quatsch\r\nEND:VEVENT', Signature: null, Author: 'x' })) }),
        await make(['UID:nosignature@proton.test', ...TIMED, 'SUMMARY:x'], {}, { change: async (event: any) => void (event.SharedEvents[0].Signature = null) }),
        await make(['UID:wrongsignature@proton.test', ...TIMED, 'SUMMARY:Signatur passt nicht'], {}, { change: async (event: any) => void (event.SharedEvents[0].Data = event.SharedEvents[0].Data.replace('SEQUENCE:0', 'SEQUENCE:4')) }),
        await make(['UID:nokey@proton.test', ...TIMED, 'SUMMARY:x'], { SharedKeyPacket: null }),
        await make(['UID:stranger@proton.test', ...TIMED, 'SUMMARY:x'], {}, { strangers: true }),
        await make(['UID:nozone@proton.test', 'DTSTART:20261005T100000', 'DTEND:20261005T110000', 'SUMMARY:ohne Zone'], { StartTimezone: undefined }),
    ];
    const cases: Case[] = [];
    for (const event of events) cases.push({ in: event, out: JSON.parse(JSON.stringify((await api.toSyncedEvents('cal-1', [event]))[0] ?? null)) });
    const { computeKeyPassword } = await import('@protontech/crypto/srp');
    const { generateCalendarKeyPayload } = await import('@proton/shared/lib/calendar/crypto/keys/calendarKeys');
    const { generateAddressKeyTokens } = await import('@proton/shared/lib/keys/addressKeys');
    // An account as Proton's API gives it, locked with each of two passwords (for the offline sign-in tests).
    const KeySalt = 'c2FsdHNhbHRzYWx0c2FsdA==';
    const userKey = await key('user');
    const { token, encryptedToken, signature } = await generateAddressKeyTokens(userKey.privateKey);
    const armoredAddressKey = await CryptoProxy.exportPrivateKey({ privateKey: address.privateKey, passphrase: token });
    const locked = async (password: string) => {
        const keyPassword = await computeKeyPassword(password, KeySalt);
        return {
            keyPassword, salts: [{ ID: 'key-1', KeySalt }],
            user: { ID: 'user-1', Name: 'tobi', Email: 'tobi@proton.test', Keys: [{ ID: 'key-1', PrivateKey: await CryptoProxy.exportPrivateKey({ privateKey: userKey.privateKey, passphrase: keyPassword }), Primary: 1, Active: 1, Version: 3 }] },
            addresses: [{ ...own('tobi@pm.test', { Order: 2 }), Keys: [] }, { ...own('tobi@proton.test'), Keys: [{ ID: 'a', Primary: 1, Active: 1, Version: 3, Flags: 3, PrivateKey: armoredAddressKey, Token: encryptedToken, Signature: signature }] }, { ...own('off@proton.test', { Status: 0, Type: 5 }), Keys: [] }],
        };
    };
    const payload: any = await generateCalendarKeyPayload({ addressID: 'id-tobi@proton.test', privateKey: address.privateKey, publicKey: address.publicKey });
    const account = {
        login: await locked('login-secret'), mailbox: await locked('mailbox-secret'),
        bootstrap: { Code: 1000, Members: [{ ID: 'm', Email: 'tobi@proton.test' }], CalendarSettings: SETTINGS, Keys: [{ ID: 'c', PrivateKey: payload.PrivateKey, PassphraseID: 'p', Flags: 3 }], Passphrase: { ID: 'p', MemberPassphrases: [{ MemberID: 'm', Passphrase: await armoredPassphrase(payload), Signature: payload.Signature }] } },
    };
    return { account, events: [{ in: { passphrase, calendarKeys: [calendar.armored], addressKeys: [address.armored], addresses, settings: SETTINGS } }, ...cases] };
};

export const record = async (many: number) => ({
    'email-texts': await emailTexts(many), guests: await guests(), addresses: addresses(),
    ical: ical(many), folding: folding(many), files: files(many), zones: zones(many), 'zone-names': zoneNames(), emails: emails(), roles: roles(), alarms: alarms(many), colours: colours(), conferences: conferences(),
    series: series(many), rules: rules(many), busy: busy(many), incoming: incoming(many), 'same-reminders': sameReminders(),
});
