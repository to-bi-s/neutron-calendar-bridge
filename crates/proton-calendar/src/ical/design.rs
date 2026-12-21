//! What ical.js knows about iCalendar's properties and parameters (its `icalendar` design set).

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Multi {
    No,
    /// Several values, separated by commas: a list.
    Comma,
    /// One value of several parts, separated by semicolons.
    Structured,
}

/// The usual type of a property's value, and whether it holds several. `None`: a property ical.js does not know.
pub(super) fn property(name: &str) -> Option<(&'static str, Multi)> {
    use Multi::{Comma, No, Structured};
    Some(match name {
        "categories" | "resources" => ("text", Comma),
        "url" | "attach" | "tzurl" => ("uri", No),
        "version" | "uid" | "action" | "calscale" | "class" | "comment" | "contact" | "description" | "location" | "method" | "prodid" | "related-to" | "status" | "summary" | "transp" | "tzid" | "tzname" => ("text", No),
        "attendee" | "organizer" => ("cal-address", No),
        "completed" | "created" | "dtend" | "dtstamp" | "dtstart" | "due" | "last-modified" | "recurrence-id" => ("date-time", No),
        "duration" | "trigger" => ("duration", No),
        "exdate" | "rdate" => ("date-time", Comma),
        "exrule" | "rrule" => ("recur", No),
        "freebusy" => ("period", Comma),
        "geo" => ("float", Structured),
        "percent-complete" | "priority" | "repeat" | "sequence" => ("integer", No),
        "request-status" => ("text", Structured),
        "tzoffsetfrom" | "tzoffsetto" => ("utc-offset", No),
        _ => return None,
    })
}

pub(super) const UNKNOWN: &str = "unknown";

pub(super) fn default_type(name: &str) -> &'static str {
    property(name).map_or(UNKNOWN, |(kind, _)| kind)
}

/// Types ical.js has a rule for; the others stay as they were written.
pub(super) fn known_type(kind: &str) -> bool {
    matches!(kind, "boolean" | "float" | "integer" | "utc-offset" | "text" | "uri" | "binary" | "cal-address" | "date" | "date-time" | "duration" | "period" | "recur" | "time")
}

/// Parameters that hold addresses, several of them each in its own quotes.
pub(super) fn multi_param(name: &str) -> bool {
    matches!(name, "delegated-from" | "delegated-to" | "member")
}

pub(super) fn address_param(name: &str) -> bool {
    multi_param(name) || name == "sent-by"
}

/// Properties Proton keeps once per component (vcalDefinition.ts, UNIQUE_PROPERTIES).
pub(super) fn unique(name: &str) -> bool {
    matches!(
        name,
        "id" | "uid" | "dtstamp" | "class" | "created" | "description" | "geo" | "last-modified" | "recurrence-id" | "location" | "organizer" | "priority"
            | "sequence" | "status" | "summary" | "transp" | "trigger" | "action" | "url" | "rrule" | "dtstart" | "dtend" | "duration" | "repeat" | "attach"
            | "due" | "tzid" | "prodid" | "x-wr-calname" | "x-wr-timezone" | "x-pm-session-key" | "x-pm-shared-event-id" | "x-pm-proton-reply"
            | "x-pm-conference-id" | "x-pm-conference-url" | "x-yahoo-yid" | "x-yahoo-user-status" | "version" | "calscale" | "method" | "refresh-interval" | "color"
    )
}

/// Field names that begin a line, for repairing badly folded texts (vcalDefinition.ts, PROPERTIES).
pub(super) fn field(name: &str) -> bool {
    matches!(
        name,
        "version" | "prodid" | "calscale" | "method" | "name" | "refresh-interval" | "source" | "color" | "image" | "conference" | "attach" | "categories" | "class"
            | "comment" | "description" | "geo" | "location" | "percent-complete" | "priority" | "resources" | "status" | "summary" | "completed" | "dtend" | "due"
            | "dtstart" | "duration" | "freebusy" | "transp" | "tzid" | "tzname" | "tzoffsetfrom" | "tzoffsetto" | "tzurl" | "attendee" | "contact" | "organizer"
            | "recurrence-id" | "related-to" | "url" | "uid" | "exdate" | "exrule" | "rdate" | "rrule" | "action" | "repeat" | "trigger" | "created" | "dtstamp"
            | "last-modified" | "sequence" | "request-status"
    )
}

/// The next `search` at or after `from` that has no backslash before it.
pub(super) fn unescaped(text: &str, search: &str, mut from: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let needle = search.as_bytes();
    while from < bytes.len() {
        let at = from + bytes[from..].windows(needle.len()).position(|window| window == needle)?;
        if at > 0 && bytes[at - 1] == b'\\' {
            from = at + 1;
        } else {
            return Some(at);
        }
    }
    None
}
