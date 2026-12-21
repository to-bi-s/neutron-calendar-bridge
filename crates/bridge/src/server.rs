//! The local CalDAV server: Calendar.app, Thunderbird and others find the accounts' calendars here, on this computer
//! only. Each account has its own principal, /principals/<user name>/, and its own password.
//!
//! Every request runs in a task of its own: an app that hangs up does not stop a change that is on its way to Proton.
//!
//! Upstream: src/main/caldav-server.ts.

use std::{collections::HashSet, convert::Infallible, net::SocketAddr, sync::{Arc, LazyLock, Mutex, atomic::{AtomicBool, AtomicU16, Ordering}}};

use async_trait::async_trait;
use base64::{Engine, engine::general_purpose::STANDARD};
use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use hyper::{HeaderMap, Response, StatusCode, body::{Bytes, Incoming}, header::{HeaderName, HeaderValue}, service::service_fn};
use hyper_util::rt::TokioIo;
use proton_calendar::client::Appearance;
use regex::Regex;
use serde_json::Value as Json;
use tokio::{net::TcpListener, task::{AbortHandle, JoinSet}};

use crate::{
    apps::{CalendarApp, with_app},
    bridge::{Bridge, Busy, Login, Put, RequestError, Saved},
    digest::{Authenticator, DigestHeader, REALM, Verdict},
    free_busy,
    ics::{collection_path, decoded, encoded, without_zone_on_dates},
    logs::{AccountContext, account_tag, in_account, is_detailed_logging, secret},
    mirror::{CalendarRecord, EventRecord},
    now_ms,
    principals::{self, Contact, element_names, elements, xml_escaped, xml_unescaped},
    proton::{Error, Kind, Result},
    t,
};

/// What the server needs of an account.
#[async_trait]
pub trait Calendars: Send + Sync {
    /// For the log.
    fn context(&self) -> Option<AccountContext>;
    /// User name and password; `None` while the account starts.
    fn login(&self) -> Option<(String, String)>;
    fn check_login(&self, login: &Login, app: &CalendarApp) -> bool;
    fn is_signed_in(&self) -> bool;
    fn principal_name(&self) -> Option<String>;
    fn addresses(&self) -> Vec<String>;
    fn proton_username(&self) -> Option<String>;
    fn is_opaque(&self, calendar: &CalendarRecord) -> bool;
    fn record_error(&self, entry: RequestError);
    async fn view(&self) -> Result<Json>;
    async fn calendars(&self) -> Result<Vec<CalendarRecord>>;
    async fn calendar(&self, slug: &str) -> Result<Option<CalendarRecord>>;
    async fn events(&self, slug: &str, with_deleted: bool) -> Result<Vec<EventRecord>>;
    async fn save(&self, put: Put) -> Result<Saved>;
    async fn delete(&self, slug: &str, uid: &str, notify: bool) -> Result<()>;
    async fn create_calendar(&self, slug: &str, appearance: Appearance) -> Result<()>;
    async fn change_calendar(&self, slug: &str, changes: Appearance) -> Result<()>;
    async fn untick(&self, slug: &str) -> Result<()>;
    async fn set_availability(&self, slug: &str, opaque: bool) -> Result<()>;
    async fn contacts(&self) -> Vec<Contact>;
    async fn busy_times(&self, email: &str, from: i64, to: i64) -> Busy;
}

#[async_trait]
impl Calendars for Bridge {
    fn context(&self) -> Option<AccountContext> {
        Bridge::context(self)
    }
    fn login(&self) -> Option<(String, String)> {
        self.caldav_login()
    }
    fn check_login(&self, login: &Login, app: &CalendarApp) -> bool {
        Bridge::check_login(self, login, app)
    }
    fn is_signed_in(&self) -> bool {
        Bridge::is_signed_in(self)
    }
    fn principal_name(&self) -> Option<String> {
        Bridge::principal_name(self)
    }
    fn addresses(&self) -> Vec<String> {
        Bridge::addresses(self)
    }
    fn proton_username(&self) -> Option<String> {
        self.signed_in_username()
    }
    fn is_opaque(&self, calendar: &CalendarRecord) -> bool {
        Bridge::is_opaque(self, calendar)
    }
    fn record_error(&self, entry: RequestError) {
        self.record_request_error(entry);
    }
    async fn view(&self) -> Result<Json> {
        Bridge::view(self)
    }
    async fn calendars(&self) -> Result<Vec<CalendarRecord>> {
        self.served_calendars()
    }
    async fn calendar(&self, slug: &str) -> Result<Option<CalendarRecord>> {
        self.served_calendar(slug)
    }
    async fn events(&self, slug: &str, with_deleted: bool) -> Result<Vec<EventRecord>> {
        self.events_of(slug, with_deleted)
    }
    async fn save(&self, put: Put) -> Result<Saved> {
        self.save_event(put).await
    }
    async fn delete(&self, slug: &str, uid: &str, notify: bool) -> Result<()> {
        self.delete_event(slug, uid, notify).await
    }
    async fn create_calendar(&self, slug: &str, appearance: Appearance) -> Result<()> {
        Bridge::create_calendar(self, slug, appearance).await.map(drop)
    }
    async fn change_calendar(&self, slug: &str, changes: Appearance) -> Result<()> {
        Bridge::change_calendar(self, slug, changes).await.map(drop)
    }
    async fn untick(&self, slug: &str) -> Result<()> {
        self.untick_from_app(slug)
    }
    async fn set_availability(&self, slug: &str, opaque: bool) -> Result<()> {
        Bridge::set_availability(self, slug, opaque)
    }
    async fn contacts(&self) -> Vec<Contact> {
        Bridge::contacts(self).await
    }
    async fn busy_times(&self, email: &str, from: i64, to: i64) -> Busy {
        Bridge::busy_times(self, email, from, to).await
    }
}

pub type Account = Arc<dyn Calendars>;

/// The accounts served.
pub trait Accounts: Send + Sync {
    fn list(&self) -> Vec<Account>;
    fn by_username(&self, username: &str) -> Option<Account>;
    /// One to answer with while there are none: the account being signed in.
    fn any(&self) -> Option<Account>;
}

const BODY_LIMIT: usize = 5 * 1024 * 1024;
/// A search for guests has a few hundred bytes.
const SEARCH_LIMIT: usize = 256 * 1024;
const NAMES: &str = r#"xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav" xmlns:CS="http://calendarserver.org/ns/" xmlns:A="http://apple.com/ns/ical/""#;

struct Request {
    method: String,
    /// As it was asked for, not decoded.
    path: String,
    headers: HeaderMap,
    body: String,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name)?.to_str().ok()
    }

    fn app(&self) -> CalendarApp {
        CalendarApp::of(self.header("user-agent").unwrap_or(""))
    }

    fn is_read(&self) -> bool {
        matches!(self.method.as_str(), "GET" | "HEAD")
    }
}

struct Reply {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: String,
}

impl Reply {
    fn new(status: u16) -> Self {
        Reply { status, headers: Vec::new(), body: String::new() }
    }

    fn text(status: u16, body: impl Into<String>) -> Self {
        Reply { status, headers: vec![("content-type", "text/plain; charset=utf-8".into())], body: body.into() }
    }

    fn xml(status: u16, body: String) -> Self {
        Reply { status, headers: vec![("content-type", "application/xml; charset=utf-8".into())], body }
    }

    fn multistatus(responses: &str) -> Self {
        Reply::xml(207, format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<D:multistatus {NAMES}>\n{responses}\n</D:multistatus>"))
    }

    fn not_allowed() -> Self {
        Reply::text(405, "Method not allowed")
    }

    fn with(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }
}

/// The calendar and the event in a path are private, and so is a contact (the token is the address).
fn logged_path(path: &str) -> String {
    let parts: Vec<&str> = path.splitn(5, '/').collect();
    match parts.as_slice() {
        ["", "principals", "contacts", token, rest @ ..] if !token.is_empty() => format!("/principals/contacts/{}{}", secret(token), rest.iter().map(|rest| format!("/{rest}")).collect::<String>()),
        ["", "calendars", user, slug, rest @ ..] if !slug.is_empty() => {
            format!("/calendars/{user}/{}{}", secret(slug), rest.iter().map(|rest| if rest.is_empty() { "/".into() } else { format!("/{}", secret(rest)) }).collect::<String>())
        }
        _ => path.into(),
    }
}

/// For a change that failed: Proton asked to wait (503 with the time), an outdated copy (412), refused (403), or 500.
fn refusal(error: &Error, otherwise: u16) -> Reply {
    let status = match error.kind {
        Kind::RateLimited { .. } => 503,
        Kind::Stale if otherwise == 500 => 412,
        _ if error.is_refusal() => 403,
        _ => otherwise,
    };
    let reply = Reply::text(status, error.message.clone());
    match error.retry_at() {
        Some(at) => reply.with("retry-after", ((at - now_ms() + 999) / 1000).max(1).to_string()),
        None => reply,
    }
}

// ── XML ────────────────────────────────────────────────────────────────────────

fn href(path: &str) -> String {
    format!("<D:href>{}</D:href>", xml_escaped(path))
}

fn principal_path(username: &str) -> String {
    format!("/principals/{username}/")
}

fn response(path: &str, properties: &str) -> String {
    format!("  <D:response>\n    {}\n    <D:propstat>\n      <D:prop>\n{properties}\n      </D:prop>\n      <D:status>HTTP/1.1 200 OK</D:status>\n    </D:propstat>\n  </D:response>", href(path))
}

fn missing(path: &str) -> String {
    format!("  <D:response>\n    {}\n    <D:status>HTTP/1.1 404 Not Found</D:status>\n  </D:response>", href(path))
}

fn collection(name: &str, also: &str) -> String {
    format!("<D:displayname>{}</D:displayname><D:resourcetype><D:collection/>{also}</D:resourcetype>", xml_escaped(name))
}

/// Who the calendars belong to. Thunderbird finds your addresses this way; without them it does not know which guest is
/// you.
fn principal_links(username: &str) -> String {
    format!("<D:current-user-principal>{}</D:current-user-principal><D:principal-collection-set>{}</D:principal-collection-set>", href(&principal_path(username)), href("/principals/"))
}

fn owner(username: &str) -> String {
    format!("<D:owner>{}</D:owner>", href(&principal_path(username)))
}

/// Read-only calendars (subscribed, holidays, view only) are locked in Calendar.app. It may still delete one, which only
/// unticks it here; for that it wants to see write-properties too.
fn privileges(read_only: bool) -> String {
    static EXTRA: LazyLock<Vec<String>> = LazyLock::new(|| {
        const KNOWN: [&str; 6] = ["write", "write-properties", "write-content", "bind", "unbind", "all"];
        let Ok(wanted) = std::env::var("NEUTRON_READ_ONLY_PRIVILEGES") else { return vec!["unbind".into(), "write-properties".into()] };
        let names: Vec<String> = wanted.split(',').map(|name| name.trim().to_string()).filter(|name| KNOWN.contains(&name.as_str())).collect();
        log::info!("[caldav] read-only calendars grant read{} (NEUTRON_READ_ONLY_PRIVILEGES)", names.iter().map(|name| format!(", {name}")).collect::<String>());
        names
    });
    let names: Vec<&str> = if read_only { ["read", "read-current-user-privilege-set"].into_iter().chain(EXTRA.iter().map(String::as_str)).collect() } else { vec!["read", "write", "write-properties", "bind", "unbind"] };
    format!("<D:current-user-privilege-set>{}</D:current-user-privilege-set>", names.iter().map(|name| format!("<D:privilege><D:{name}/></D:privilege>")).collect::<String>())
}

fn reports(names: &[&str]) -> String {
    format!("<D:supported-report-set>{}</D:supported-report-set>", names.iter().map(|name| format!("<D:supported-report><D:report><{name}/></D:report></D:supported-report>")).collect::<String>())
}

const CALENDAR_REPORTS: [&str; 3] = ["C:calendar-query", "C:calendar-multiget", "D:sync-collection"];

/// Whether its events count towards your availability (RFC 6638 §9.1). Calendar.app's panel needs to see it.
fn transparency(opaque: bool) -> String {
    format!("<C:schedule-calendar-transp>{}</C:schedule-calendar-transp>", if opaque { "<C:opaque/>" } else { "<C:transparent/>" })
}

/// The same from before the RFC: the calendars that count.
fn free_busy_set(account: &dyn Calendars, username: &str, calendars: &[CalendarRecord]) -> String {
    let list: String = calendars.iter().filter(|calendar| account.is_opaque(calendar)).map(|calendar| href(&collection_path(username, &calendar.slug))).collect();
    format!("<C:calendar-free-busy-set>{list}</C:calendar-free-busy-set>")
}

fn event_response(event: &EventRecord, with_data: bool) -> String {
    let data = if with_data { format!("<C:calendar-data>{}</C:calendar-data>", xml_escaped(&event.serialized_ics)) } else { "<D:resourcetype/>".into() };
    let length = event.serialized_ics.len();
    response(&event.href, &format!("<D:getetag>{}</D:getetag><D:getcontenttype>text/calendar; charset=utf-8</D:getcontenttype><D:getcontentlength>{length}</D:getcontentlength>{data}", xml_escaped(&event.etag)))
}

/// The names a PROPFIND asks for, without values; for the detailed log with a short prefix for each namespace.
pub fn asked_for(body: &str) -> Vec<String> {
    static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"xmlns(?::([\w.-]+))?="([^"]+)""#).expect("pattern"));
    static NAMES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<(?:([\w.-]+):)?([\w.-]+)\b[^>]*?/?>").expect("pattern"));
    let Some((_, inner)) = elements(body, "prop").into_iter().next() else { return Vec::new() };
    let spaces: Vec<(String, String)> = SPACES.captures_iter(body).map(|found| (found.get(1).map_or(String::new(), |prefix| prefix.as_str().into()), found[2].to_string())).collect();
    let mut names: Vec<String> = Vec::new();
    for found in NAMES.captures_iter(inner) {
        let prefix = found.get(1).map_or("", |prefix| prefix.as_str());
        let space = match spaces.iter().rev().find(|(known, _)| known == prefix).map(|(_, space)| space.as_str()) {
            Some("DAV:") => "D",
            Some("urn:ietf:params:xml:ns:caldav") => "C",
            Some("http://calendarserver.org/ns/") => "CS",
            Some("http://apple.com/ns/ical/") => "A",
            Some(other) => other,
            None => "?",
        };
        let name = format!("{space}:{}", &found[2]);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// What a PROPPATCH or MKCALENDAR sets.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CalendarProperties {
    pub name: Option<String>,
    pub color: Option<String>,
    pub description: Option<String>,
    pub order: Option<String>,
    /// VEVENT, VTODO …: tells a task list from a calendar.
    pub components: Option<Vec<String>>,
    pub opaque: Option<bool>,
    pub others: Vec<String>,
    pub removed: Vec<String>,
}

/// An element's text: CDATA as it is, other elements left out.
fn text_of(inner: &str) -> String {
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new("<[^>]*>").expect("pattern"));
    let plain = |text: &str| xml_unescaped(&TAG.replace_all(text, ""));
    let mut out = String::new();
    let mut rest = inner;
    while let Some((before, after)) = rest.split_once("<![CDATA[") {
        let Some((data, after)) = after.split_once("]]>") else { break };
        out.push_str(plain(before).trim_start_matches(|c: char| out.is_empty() && c.is_whitespace()));
        out.push_str(data);
        rest = after;
    }
    out.push_str(&plain(rest));
    if inner.contains("<![CDATA[") { out.trim_end_matches(['\n', ' ', '\t', '\r']).into() } else { out.trim().into() }
}

/// The elements of the first `<prop>` in a block: name and contents.
fn properties_in(block: &str) -> Vec<(String, String)> {
    static OPEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<(?:[A-Za-z0-9_.-]+:)?([A-Za-z][A-Za-z0-9_.-]*)(?:\s(?:"[^"]*"|'[^']*'|[^>"'])*)?/?>"#).expect("pattern"));
    let Some((_, inner)) = elements(block, "prop").into_iter().next() else { return Vec::new() };
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(found) = OPEN.captures_at(inner, at) {
        let (tag, name) = (found.get(0).map_or("", |tag| tag.as_str()), found[1].to_string());
        at = found.get(0).map_or(inner.len(), |tag| tag.end());
        if tag.ends_with("/>") {
            out.push((name, String::new()));
            continue;
        }
        let Ok(close) = Regex::new(&format!(r"</(?:[A-Za-z0-9_.-]+:)?{}\s*>", regex::escape(&name))) else { break };
        if let Some(close) = close.find_at(inner, at) {
            out.push((name, inner[at..close.start()].to_string()));
            at = close.end();
        }
    }
    out
}

impl CalendarProperties {
    pub fn read(body: &str) -> Self {
        static COMPONENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<(?:[A-Za-z0-9_.-]+:)?comp[\s/>][^>]{0,512}?\bname\s*=\s*(?:"([^"]*)"|'([^']*)')|<(?:[A-Za-z0-9_.-]+:)?comp\s+name\s*=\s*(?:"([^"]*)"|'([^']*)')"#).expect("pattern"));
        let mut all = CalendarProperties { removed: elements(body, "remove").iter().flat_map(|(_, block)| properties_in(block)).map(|(name, _)| name).collect(), ..Default::default() };
        for (name, inner) in elements(body, "set").iter().flat_map(|(_, block)| properties_in(block)) {
            let has = |element: &str| element_names(&inner).iter().any(|name| name == element);
            match name.as_str() {
                "displayname" => all.name = Some(text_of(&inner)),
                "calendar-color" => all.color = Some(text_of(&inner)),
                "calendar-description" => all.description = Some(text_of(&inner)),
                "calendar-order" => all.order = Some(text_of(&inner)),
                "schedule-calendar-transp" => {
                    all.opaque = if has("transparent") { Some(false) } else { has("opaque").then_some(true) };
                    all.others.push(name);
                }
                "supported-calendar-component-set" => {
                    all.components = Some(COMPONENT.captures_iter(&inner).map(|found| (1..=4).find_map(|group| found.get(group)).map_or(String::new(), |name| name.as_str().trim().to_uppercase())).collect());
                    all.others.push(name);
                }
                _ => all.others.push(name),
            }
        }
        all
    }

    /// Reminders asks every account for a task list at each refresh. The bridge has events only: it must not become a
    /// calendar.
    pub fn is_task_list(&self) -> bool {
        self.components.as_ref().is_some_and(|components| !components.is_empty() && !components.iter().any(|component| component == "VEVENT")) || self.name.as_deref() == Some("DEFAULT_TASK_CALENDAR_NAME")
    }
}

const TASK_LIST_REFUSAL: &str =
    "Task lists (Reminders) are not created in Proton: the bridge serves events only. Turn off Reminders for this account in System Settings → Internet Accounts to stop this request.";

/// An address from a report, as a path.
fn plain_href(text: &str) -> String {
    let text = text.trim().replace("&amp;", "&");
    match text.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") => {
            let path = rest.find('/').map_or("/", |at| &rest[at..]);
            path.split(['?', '#']).next().unwrap_or("/").into()
        }
        _ => text,
    }
}

fn requested_hrefs(body: &str) -> Vec<String> {
    static LOOSE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"https?://[^<\s'"]+\.ics|/calendars/[^<\s'"]+\.ics"#).expect("pattern"));
    let mut seen = HashSet::new();
    let listed = elements(body, "href").into_iter().map(|(_, text)| text).filter(|text| !text.is_empty() && !text.contains('<'));
    listed.chain(LOOSE.find_iter(body).map(|found| found.as_str())).map(|text| plain_href(&xml_unescaped(text))).filter(|href| seen.insert(href.clone())).collect()
}

/// The ctag in a sync token.
fn version_of_token(body: &str) -> Option<i64> {
    let (_, token) = elements(body, "sync-token").into_iter().next()?;
    let last = token.trim().rsplit('/').next()?;
    decoded(last)?.parse().ok()
}

fn kind_of_report(request: &Request) -> &'static str {
    const KNOWN: [&str; 6] = ["calendar-multiget", "calendar-query", "sync-collection", "principal-property-search", "calendarserver-principal-search", "principal-search-property-set"];
    if request.method != "REPORT" { "-" } else { KNOWN.into_iter().find(|name| request.body.contains(name)).unwrap_or("unknown-report") }
}

// ── The server ─────────────────────────────────────────────────────────────────

struct Inner {
    accounts: Arc<dyn Accounts>,
    digest: Authenticator,
    task_list_refusal_logged: AtomicBool,
    port: AtomicU16,
}

pub struct Server {
    inner: Arc<Inner>,
    running: Mutex<Option<(SocketAddr, AbortHandle)>>,
}

impl Server {
    pub fn new(accounts: Arc<dyn Accounts>) -> Self {
        Server { inner: Arc::new(Inner { accounts, digest: Authenticator::default(), task_list_refusal_logged: AtomicBool::new(false), port: AtomicU16::new(0) }), running: Mutex::new(None) }
    }

    pub async fn start(&self, host: &str, port: u16) -> std::io::Result<SocketAddr> {
        if let Some((address, _)) = &*self.running() {
            return Ok(*address);
        }
        let listener = TcpListener::bind((host, port)).await?;
        let address = listener.local_addr()?;
        self.inner.port.store(address.port(), Ordering::Relaxed);
        let inner = self.inner.clone();
        let task = tokio::spawn(async move {
            // (connections end with this task: calendar apps keep theirs open, and quitting does not wait for them)
            let mut connections = JoinSet::new();
            loop {
                tokio::select! {
                    accepted = listener.accept() => match accepted {
                        Ok((stream, _)) => {
                            let inner = inner.clone();
                            connections.spawn(async move {
                                let _ = stream.set_nodelay(true);
                                let service = service_fn(move |request| {
                                    let inner = inner.clone();
                                    async move { Ok::<_, Infallible>(inner.answer(request).await) }
                                });
                                let _ = hyper::server::conn::http1::Builder::new().title_case_headers(true).serve_connection(TokioIo::new(stream), service).await;
                            });
                        }
                        Err(error) => {
                            log::warn!("[caldav] a connection could not be accepted: {error}");
                            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                        }
                    },
                    Some(_) = connections.join_next() => {}
                }
            }
        });
        *self.running() = Some((address, task.abort_handle()));
        Ok(address)
    }

    /// Cuts the open connections; changes on their way to Proton go on.
    pub fn stop(&self) {
        if let Some((_, task)) = self.running().take() {
            task.abort();
        }
    }

    fn running(&self) -> std::sync::MutexGuard<'_, Option<(SocketAddr, AbortHandle)>> {
        self.running.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Inner {
    async fn answer(self: Arc<Self>, request: hyper::Request<Incoming>) -> Response<Full<Bytes>> {
        let (head, body) = request.into_parts();
        let mut request = Request { method: head.method.to_string(), path: head.uri.path().to_string(), headers: head.headers, body: String::new() };
        let mut reply = match Limited::new(body, BODY_LIMIT).collect().await {
            Ok(body) => {
                request.body = String::from_utf8_lossy(&body.to_bytes()).into_owned();
                let is_head = request.method == "HEAD";
                let mut reply = tokio::spawn(self.handle(request)).await.unwrap_or_else(|_| Reply::text(500, "The bridge could not answer this request"));
                if is_head {
                    reply.body.clear();
                }
                reply
            }
            Err(error) if error.is::<LengthLimitError>() => Reply::text(413, "Request too large"),
            Err(_) => Reply::text(400, "The request could not be read"),
        };
        reply = reply.with("dav", "1, 2, calendar-access, calendar-schedule, calendar-auto-schedule").with("ms-author-via", "DAV");
        let mut response = Response::new(Full::new(Bytes::from(reply.body)));
        *response.status_mut() = StatusCode::from_u16(reply.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        for (name, value) in reply.headers {
            if let Ok(value) = HeaderValue::from_str(&value) {
                response.headers_mut().append(HeaderName::from_static(name), value);
            }
        }
        response
    }

    /// Who the request is for, and whether it may; then what it wants.
    async fn handle(self: Arc<Self>, request: Request) -> Reply {
        let account = self.account_of(&request);
        let context = account.as_ref().and_then(|account| account.context());
        let reply = in_account(context.clone(), with_app(request.app(), async {
            match self.refused(&request, account.as_ref()) {
                Some(reply) => reply,
                None => match &account {
                    Some(account) => self.route(&request, account).await.unwrap_or_else(|error| {
                        self.report_failure(&request, account, 500, &error);
                        Reply::text(500, error.message)
                    }),
                    // (only OPTIONS gets here without an account)
                    None => options(),
                },
            }
        })).await;
        let authorization = request.header("authorization").unwrap_or("").to_lowercase();
        let auth = if authorization.starts_with("digest ") { "digest" } else if authorization.starts_with("basic ") { "basic" } else { "none" };
        log::info!(
            "[caldav] {} {} -> {} auth={auth} depth={} report={}{}",
            request.method,
            logged_path(&request.path),
            reply.status,
            request.header("depth").filter(|depth| !depth.is_empty()).unwrap_or("-"),
            kind_of_report(&request),
            context.map(|context| format!(" acct={}", account_tag(&context.id))).unwrap_or_default()
        );
        if request.method == "PROPFIND" && is_detailed_logging() {
            let names = asked_for(&request.body);
            log::info!("[caldav]   props: {}", if names.is_empty() { "(allprop or none)".into() } else { names.join(" ") });
        }
        reply
    }

    /// By the user name in the path, else the one it signs in as, else the only account there is.
    fn account_of(&self, request: &Request) -> Option<Account> {
        let mut parts = request.path.split('/').skip(1);
        let area = parts.next().unwrap_or("");
        let in_path = parts.next().filter(|name| matches!(area, "principals" | "calendars" | "inbox" | "outbox" | "dropbox") && !name.is_empty() && *name != "contacts");
        let in_path = in_path.map(|name| decoded(name).unwrap_or_else(|| name.into()));
        let header = request.header("authorization").unwrap_or("");
        let signed_in_as = DigestHeader::parse(header).map(|digest| digest.username().to_string()).or_else(|| basic(header).map(|(username, _)| username));
        in_path.and_then(|name| self.accounts.by_username(&name)).or_else(|| self.accounts.by_username(&signed_in_as?)).or_else(|| {
            let mut all = self.accounts.list();
            match all.len() {
                0 => self.accounts.any(),
                1 => all.pop(),
                _ => None,
            }
        })
    }

    /// Anything that ends a request before it is looked at.
    fn refused(&self, request: &Request, account: Option<&Account>) -> Option<Reply> {
        // Only programs on this computer may ask, never a web page: browsers mark their requests with Origin, and a page
        // that reaches 127.0.0.1 by a name of its own has that name in Host. (Thunderbird marks its requests too, with the
        // bridge's own address.)
        let host = request.header("host").unwrap_or("").to_lowercase();
        let name = if host.starts_with('[') { host.split_inclusive(']').next().unwrap_or("") } else { host.split(':').next().unwrap_or("") };
        let is_here = matches!(name, "127.0.0.1" | "localhost" | "[::1]");
        let origin = request.headers.get("origin").map(|origin| String::from_utf8_lossy(origin.as_bytes()).into_owned());
        if !is_here || origin.as_ref().is_some_and(|origin| origin.to_lowercase() != format!("http://{host}")) {
            let cut = |text: &str| text.chars().take(100).collect::<String>();
            log::warn!("[caldav] refused: {}", origin.map_or_else(|| format!("unexpected host name \"{}\"", cut(&host)), |origin| format!("a web page (Origin: {})", cut(&origin))));
            return Some(Reply::text(403, "The bridge only answers programs on this computer, not web pages."));
        }
        if request.method == "OPTIONS" {
            return None;
        }
        let Some(account) = account else { return Some(self.sign_in_first(false)) };
        let unavailable = || Reply::text(503, t!("Bridge disconnected. Sign in to Proton to serve CalDAV."));
        let Some((_, password)) = account.login() else { return Some(unavailable()) };
        // Finding the account needs no password: it only names the principal's address.
        let is_open = request.path == "/.well-known/caldav" && (request.is_read() || request.method == "PROPFIND") || request.path == "/" && request.method == "PROPFIND";
        if !is_open {
            let header = request.header("authorization").unwrap_or("");
            let (login, stale) = match DigestHeader::parse(header) {
                Some(digest) => {
                    let verdict = self.digest.verify(&digest, &request.method, &request.path, &password);
                    // (stale: the password was right; the app answers the next challenge by itself)
                    let login = (verdict != Verdict::Stale).then(|| Login::Checked { username: digest.username().into(), right: verdict == Verdict::Ok });
                    (login, verdict == Verdict::Stale)
                }
                None => (basic(header).map(|(username, password)| Login::Password { username, password }), false),
            };
            if !login.is_some_and(|login| account.check_login(&login, &request.app())) {
                return Some(self.sign_in_first(stale));
            }
        }
        (request.path != "/bridge/status" && !account.is_signed_in()).then(unavailable)
    }

    /// Digest: macOS never sends a plain password without TLS. Basic for other programs.
    fn sign_in_first(&self, stale: bool) -> Reply {
        Reply::text(401, t!("Sign in with the user name and password shown on the Setup page of Neutron Calendar Bridge."))
            .with("www-authenticate", self.digest.challenge(stale))
            .with("www-authenticate", format!("Basic realm=\"{REALM}\", charset=\"UTF-8\""))
    }

    /// Apps keep it and bring it back: it must not depend on how they reached the bridge.
    fn sync_token(&self, state: &str) -> String {
        format!("http://127.0.0.1:{}/sync/{state}", self.port.load(Ordering::Relaxed))
    }

    /// In the log, and on the Overview.
    fn report_failure(&self, request: &Request, account: &Account, status: u16, error: &Error) {
        log::error!("[caldav] {} {} failed with {status}: {error}", request.method, logged_path(&request.path));
        account.record_error(RequestError {
            at: now_ms(),
            method: request.method.clone(),
            path: request.path.clone(),
            status,
            message: error.message.clone(),
            partial: matches!(error.kind, Kind::Invitation { partial: true }),
            app: request.app().display_name().map(str::to_string),
        });
    }

    async fn route(&self, request: &Request, account: &Account) -> Result<Reply> {
        let method = request.method.as_str();
        if method == "OPTIONS" {
            return Ok(options());
        }
        let Some((username, _)) = account.login() else { return Err(Error::other("No account for this request")) };
        let path = request.path.strip_prefix('/').unwrap_or(&request.path);
        let parts: Vec<&str> = path.strip_suffix('/').unwrap_or(path).split('/').collect();
        // Reading a collection without its final slash: sent there.
        let slash = || (request.is_read() && !request.path.ends_with('/')).then(|| Reply::new(301).with("location", format!("{}/", request.path)));
        match parts.as_slice() {
            [""] => Ok(if method == "PROPFIND" { root(&username) } else { Reply::not_allowed() }),
            ["bridge", "status"] if method == "GET" => Ok(Reply { status: 200, headers: vec![("content-type", "application/json; charset=utf-8".into())], body: account.view().await?.to_string() }),
            [".well-known", "caldav"] if request.is_read() => Ok(Reply::new(302).with("location", principal_path(&username))),
            [".well-known", "caldav"] if method == "PROPFIND" => Ok(root(&username)),
            ["principals"] => self.principals(request, account, &username).await,
            ["principals", "contacts"] => Ok(slash().unwrap_or_else(|| Reply::text(404, "No such principal"))), // (searched, not listed)
            ["principals", "contacts", token] => self.contact(request, account, &username, token).await,
            ["principals", _] => match slash() {
                Some(reply) => Ok(reply),
                None => self.principal(request, account, &username).await,
            },
            ["calendars", _] => match slash() {
                Some(reply) => Ok(reply),
                None => self.home(request, account, &username).await,
            },
            ["calendars", _, slug] => self.calendar(request, account, &username, &decoded_part(slug)?).await,
            ["calendars", _, slug, resource] => self.event(request, account, &decoded_part(slug)?, &decoded_part(resource)?).await,
            [area @ ("inbox" | "outbox" | "dropbox"), _] => match slash() {
                Some(reply) => Ok(reply),
                None => self.scheduling(request, account, &username, area).await,
            },
            _ => Ok(Reply::text(404, "Not found")),
        }
    }

    // ── Principals ─────────────────────────────────────────────────────────────

    async fn principals(&self, request: &Request, account: &Account, username: &str) -> Result<Reply> {
        match request.method.as_str() {
            "GET" | "HEAD" => Ok(Reply::text(200, "Neutron Calendar Bridge principals")),
            "REPORT" => self.search(request, account, username).await,
            "PROPFIND" => {
                let searches = ["D:principal-property-search", "D:principal-search-property-set", "CS:calendarserver-principal-search"];
                let mut out = response("/principals/", &(collection("Principals", "") + &principal_links(username) + &reports(&searches)));
                if request.header("depth").is_some_and(|depth| !depth.is_empty() && depth != "0") {
                    let name = account.principal_name().unwrap_or_else(|| username.into());
                    let path = principal_path(username);
                    out += "\n";
                    out += &response(&path, &(collection(&name, "<D:principal/>") + &format!("<D:principal-URL>{}</D:principal-URL>", href(&path))));
                }
                Ok(Reply::multistatus(&out))
            }
            _ => Ok(Reply::not_allowed()),
        }
    }

    async fn principal(&self, request: &Request, account: &Account, username: &str) -> Result<Reply> {
        match request.method.as_str() {
            "GET" | "HEAD" => return Ok(Reply::text(200, "Neutron Calendar Bridge principal")),
            "REPORT" => return self.search(request, account, username).await,
            "PROPFIND" => {}
            _ => return Ok(Reply::not_allowed()),
        }
        let path = principal_path(username);
        let mut addresses = account.addresses();
        if addresses.is_empty() {
            addresses.push(account.proton_username().filter(|name| name.contains('@')).unwrap_or_else(|| format!("{username}@localhost")));
        }
        let each = |make: &dyn Fn(&str) -> String| addresses.iter().map(|address| make(address)).collect::<String>();
        let properties = collection(&account.principal_name().unwrap_or_else(|| username.into()), "<D:principal/>")
            + &format!("<D:current-user-principal>{0}</D:current-user-principal><D:principal-URL>{0}</D:principal-URL>", href(&path))
            + &format!("<D:principal-collection-set>{}</D:principal-collection-set>", href("/principals/"))
            + &format!("<C:calendar-home-set>{}</C:calendar-home-set><C:calendar-user-type>INDIVIDUAL</C:calendar-user-type>", href(&format!("/calendars/{username}/")))
            + &format!("<C:calendar-user-address-set>{}</C:calendar-user-address-set>", each(&|address| href(&format!("mailto:{address}"))))
            + &format!("<CS:email-address-set>{}</CS:email-address-set>", each(&|address| format!("<CS:email-address>{}</CS:email-address>", xml_escaped(address))))
            + &format!("<C:schedule-inbox-URL>{}</C:schedule-inbox-URL>", href(&format!("/inbox/{username}/")))
            + &format!("<C:schedule-outbox-URL>{}</C:schedule-outbox-URL>", href(&format!("/outbox/{username}/")))
            + &format!("<CS:dropbox-home-URL>{}</CS:dropbox-home-URL>", href(&format!("/dropbox/{username}/")))
            + &privileges(false);
        Ok(Reply::multistatus(&response(&path, &properties)))
    }

    /// Somebody the guest search found: Calendar.app may read them again.
    async fn contact(&self, request: &Request, account: &Account, username: &str, token: &str) -> Result<Reply> {
        let Some(email) = principals::email_of_token(token) else { return Ok(Reply::text(404, "No such principal")) };
        match request.method.as_str() {
            "GET" | "HEAD" => return Ok(Reply::text(200, "Neutron Calendar Bridge contact principal")),
            "REPORT" => return self.search(request, account, username).await,
            "PROPFIND" => {}
            _ => return Ok(Reply::not_allowed()),
        }
        let known = account.contacts().await.into_iter().find(|contact| contact.email.eq_ignore_ascii_case(&email));
        let contact = Contact { is_you: false, ..known.unwrap_or(Contact { email, name: String::new(), is_you: false }) };
        let wanted = elements(&request.body, "prop").first().map(|(_, names)| element_names(names)).unwrap_or_default();
        let (principal, home) = (principal_path(username), format!("/calendars/{username}/"));
        Ok(Reply::xml(207, principals::multistatus(&[principals::response(&contact, &principals::Account { principal: &principal, home: &home, addresses: &[] }, &wanted)])))
    }

    /// Guests as you type. Only how many were found is logged.
    async fn search(&self, request: &Request, account: &Account, username: &str) -> Result<Reply> {
        if request.body.len() > SEARCH_LIMIT {
            return Ok(Reply::text(413, "Search too large"));
        }
        let Some(report) = principals::parse(&request.body) else { return Ok(Reply::text(403, "Unsupported report")) };
        if report.search == principals::Search::PropertySet {
            return Ok(Reply::xml(200, principals::property_set()));
        }
        let contacts = account.contacts().await;
        let found = principals::search(&contacts, &report);
        log::info!("[caldav] guest search: {} of {} contact(s) match", found.len(), contacts.len());
        let (principal, home, addresses) = (principal_path(username), format!("/calendars/{username}/"), account.addresses());
        let you = principals::Account { principal: &principal, home: &home, addresses: &addresses };
        Ok(Reply::xml(207, principals::multistatus(&found.iter().map(|contact| principals::response(contact, &you, &report.properties)).collect::<Vec<_>>())))
    }

    // ── Calendars ──────────────────────────────────────────────────────────────

    async fn home(&self, request: &Request, account: &Account, username: &str) -> Result<Reply> {
        match request.method.as_str() {
            "GET" | "HEAD" => return Ok(Reply::text(200, "Neutron Calendar Bridge calendars")),
            "PROPFIND" => {}
            _ => return Ok(Reply::not_allowed()),
        }
        let calendars: Vec<CalendarRecord> = account.calendars().await?.into_iter().filter(|calendar| !calendar.removed).collect();
        let default = calendars.first().map(|calendar| format!("<C:schedule-default-calendar-URL>{}</C:schedule-default-calendar-URL>", href(&collection_path(username, &calendar.slug)))).unwrap_or_default();
        // What can be made here: events only. Without this, macOS turns Reminders on and asks for its task list.
        const KINDS: &str = r#"<C:supported-calendar-component-sets><C:supported-calendar-component-set><C:comp name="VEVENT"/></C:supported-calendar-component-set></C:supported-calendar-component-sets>"#;
        let mut out = response(
            &format!("/calendars/{username}/"),
            &(collection(&format!("{username} Calendars"), "") + &owner(username) + &principal_links(username) + &privileges(false) + &reports(&CALENDAR_REPORTS) + &free_busy_set(&**account, username, &calendars) + KINDS + &default),
        );
        for calendar in &calendars {
            let order = calendar.last_synced_at.unwrap_or(0);
            let properties = collection(&calendar.display_name, "<C:calendar/>")
                + &owner(username)
                + &principal_links(username)
                + &about_calendar(calendar)
                + &format!("<A:calendar-color>{}</A:calendar-color><A:calendar-order>{order}</A:calendar-order>", xml_escaped(&calendar.color))
                + &transparency(account.is_opaque(calendar))
                + &privileges(calendar.read_only)
                + &reports(&CALENDAR_REPORTS);
            out += "\n";
            out += &response(&collection_path(username, &calendar.slug), &properties);
        }
        Ok(Reply::multistatus(&out))
    }

    async fn calendar(&self, request: &Request, account: &Account, username: &str, slug: &str) -> Result<Reply> {
        let calendar = account.calendar(slug).await?;
        if request.method == "MKCALENDAR" {
            return Ok(if calendar.is_some() {
                Reply::text(405, "A calendar with this path exists").with("allow", "OPTIONS, PROPFIND, PROPPATCH, REPORT, GET, HEAD, DELETE")
            } else {
                self.make_calendar(request, account, slug).await
            });
        }
        let Some(calendar) = calendar.filter(|calendar| !calendar.removed) else { return Ok(Reply::text(404, "Calendar not found")) };
        let token = || format!("<D:sync-token>{}</D:sync-token>", xml_escaped(&self.sync_token(&format!("{slug}/{}", encoded(&calendar.ctag)))));
        match request.method.as_str() {
            "PROPPATCH" => self.change_calendar(request, account, slug).await,
            "GET" | "HEAD" => Ok(Reply::text(200, format!("CalDAV collection for {}", calendar.display_name))),
            "PROPFIND" => {
                let properties = collection(&calendar.display_name, "<C:calendar/>")
                    + &owner(username)
                    + &principal_links(username)
                    + &about_calendar(&calendar)
                    + &token()
                    + &transparency(account.is_opaque(&calendar))
                    + &privileges(calendar.read_only);
                let mut out = response(&request.path, &properties);
                if request.header("depth").is_some_and(|depth| !depth.is_empty() && depth != "0") {
                    for event in account.events(slug, false).await?.iter().filter(|event| event.is_live()) {
                        out += "\n";
                        out += &event_response(event, false);
                    }
                }
                Ok(Reply::multistatus(&out))
            }
            "REPORT" => {
                let is_sync = request.body.contains("sync-collection");
                let mut out = self.report(request, account, slug, is_sync).await?;
                if is_sync {
                    out.push(format!("  {}", token()));
                }
                Ok(Reply::multistatus(&out.join("\n")))
            }
            "DELETE" => Ok(match account.untick(slug).await {
                Ok(()) => Reply::new(204),
                Err(error) => {
                    let reply = refusal(&error, if error.kind == Kind::CalendarNotFound { 404 } else { 500 });
                    self.report_failure(request, account, reply.status, &error);
                    reply
                }
            }),
            _ => Ok(Reply::not_allowed()),
        }
    }

    /// calendar-query (everything), calendar-multiget (these) and sync-collection (what changed since).
    async fn report(&self, request: &Request, account: &Account, slug: &str, is_sync: bool) -> Result<Vec<String>> {
        let is_multiget = request.body.contains("calendar-multiget");
        let since = if is_sync { version_of_token(&request.body) } else { None };
        let hrefs = requested_hrefs(&request.body);
        if is_multiget {
            log::info!("[caldav] multiget requested-hrefs={} sample={}", hrefs.len(), secret(hrefs.iter().take(3).cloned().collect::<Vec<_>>().join(", ")));
            if hrefs.is_empty() && !request.body.is_empty() {
                log::info!("[caldav] multiget body snippet={}", secret(request.body.chars().take(500).collect::<String>()));
            }
        }
        let plain = |href: &str| decoded(href).unwrap_or_else(|| href.into());
        let wanted: HashSet<String> = hrefs.iter().map(|href| plain(href)).collect();
        let events = account.events(slug, is_sync).await?;
        let mut sent: HashSet<String> = HashSet::new();
        let mut known: HashSet<&str> = HashSet::new();
        let mut out = Vec::new();
        for event in events.iter().filter(|event| event.is_live()) {
            let path = plain(&plain_href(&event.href));
            let is_wanted = if hrefs.is_empty() { since.is_none_or(|since| event.last_synced_at > since) } else { wanted.contains(&path) };
            if is_wanted && known.insert(&event.proton_event_id) {
                out.push(event_response(event, true));
                sent.insert(path);
            }
        }
        if is_multiget {
            out.extend(hrefs.iter().filter(|href| !sent.contains(&plain(href))).map(|href| missing(href)));
        }
        if is_sync {
            out.extend(events.iter().filter(|event| event.deleted).map(|event| missing(&event.href)));
        }
        Ok(out)
    }

    async fn make_calendar(&self, request: &Request, account: &Account, slug: &str) -> Reply {
        let wanted = CalendarProperties::read(&request.body);
        if wanted.is_task_list() {
            if !self.task_list_refusal_logged.swap(true, Ordering::Relaxed) {
                let components = wanted.components.filter(|components| !components.is_empty()).map_or_else(|| "no components".into(), |components| components.join("+"));
                log::info!("[caldav] MKCALENDAR for a task list (\"{}\", {components}) refused: {TASK_LIST_REFUSAL}", secret(wanted.name.unwrap_or_default()));
            }
            return Reply::text(403, TASK_LIST_REFUSAL);
        }
        let appearance = Appearance { name: Some(wanted.name.unwrap_or_else(|| "Calendar".into())), color: wanted.color, description: wanted.description, address: None };
        match account.create_calendar(slug, appearance).await {
            Ok(()) => Reply::new(201),
            Err(error) => self.refuse(request, account, &error),
        }
    }

    fn refuse(&self, request: &Request, account: &Account, error: &Error) -> Reply {
        let reply = refusal(error, 403);
        self.report_failure(request, account, reply.status, error);
        reply
    }

    async fn change_calendar(&self, request: &Request, account: &Account, slug: &str) -> Result<Reply> {
        // Calendar.app sets these on its own: accepted, and not stored.
        const ACCEPTED: [&str; 4] = ["calendar-timezone", "schedule-calendar-transp", "calendar-free-busy-set", "supported-calendar-component-set"];
        let wanted = CalendarProperties::read(&request.body);
        if let Some(opaque) = wanted.opaque {
            account.set_availability(slug, opaque).await?;
        }
        let mut applied: Vec<String> = [(wanted.name.is_some(), "D:displayname"), (wanted.color.is_some(), "A:calendar-color"), (wanted.description.is_some(), "C:calendar-description"), (wanted.order.is_some(), "A:calendar-order")]
            .into_iter().filter(|(given, _)| *given).map(|(_, name)| name.to_string()).collect();
        if wanted.name.is_some() || wanted.color.is_some() || wanted.description.is_some() {
            let changes = Appearance { name: wanted.name, color: wanted.color, description: wanted.description, address: None };
            if let Err(error) = account.change_calendar(slug, changes).await {
                return Ok(self.refuse(request, account, &error));
            }
        }
        let (accepted, refused): (Vec<String>, Vec<String>) = wanted.others.into_iter().partition(|name| ACCEPTED.contains(&name.as_str()));
        applied.extend(accepted.into_iter().map(|name| format!("C:{name}")));
        let removed = wanted.removed.into_iter().map(|name| if name.starts_with("calendar-") { format!("A:{name}") } else { format!("D:{name}") });
        let refused: Vec<String> = refused.into_iter().map(|name| format!("D:{name}")).chain(removed).collect();
        let part = |names: &[String], status: &str| {
            if names.is_empty() {
                return String::new();
            }
            format!("\n    <D:propstat>\n      <D:prop>{}</D:prop>\n      <D:status>HTTP/1.1 {status}</D:status>\n    </D:propstat>", names.iter().map(|name| format!("<{name}/>")).collect::<String>())
        };
        Ok(Reply::multistatus(&format!("  <D:response>\n    {}{}{}\n  </D:response>", href(&request.path), part(&applied, "200 OK"), part(&refused, "403 Forbidden"))))
    }

    // ── Events ─────────────────────────────────────────────────────────────────

    async fn event(&self, request: &Request, account: &Account, slug: &str, resource: &str) -> Result<Reply> {
        let uid = resource.get(..resource.len().saturating_sub(4)).filter(|_| resource.to_lowercase().ends_with(".ics")).unwrap_or(resource);
        let find = |events: Vec<EventRecord>| events.into_iter().find(|event| event.href == request.path || event.uid == uid);
        let failed = |error: Error, otherwise: &str| {
            let error = if error.message.is_empty() { error.reworded(otherwise) } else { error };
            let reply = refusal(&error, 500);
            self.report_failure(request, account, reply.status, &error);
            Ok(reply)
        };
        match request.method.as_str() {
            "GET" | "HEAD" => {
                if account.calendar(slug).await?.is_none_or(|calendar| calendar.removed) {
                    return Ok(Reply::text(404, "Calendar not found"));
                }
                let Some(event) = find(account.events(slug, false).await?) else { return Ok(Reply::text(404, "Event not found")) };
                let known = request.header("if-none-match").is_some_and(|known| known.split(',').any(|known| known.trim().trim_start_matches("W/") == event.etag));
                let reply = if known { Reply::new(304) } else { Reply { status: 200, headers: vec![("content-type", "text/calendar; charset=utf-8".into())], body: event.serialized_ics } };
                Ok(reply.with("etag", event.etag))
            }
            "PUT" => {
                if is_detailed_logging() {
                    log::info!("[caldav] PUT event data (shown with detailed logging):{}", secret(format!("\n{}", request.body)));
                }
                let put = Put {
                    slug: slug.into(),
                    resource: request.path.rsplit('/').next().unwrap_or("").into(),
                    href: request.path.clone(),
                    ics: without_zone_on_dates(&request.body),
                    if_match: request.header("if-match").filter(|wanted| !wanted.is_empty()).map(str::to_string),
                    app: Some(request.app().kind),
                };
                match account.save(put).await {
                    // (without an ETag the app reads the event again)
                    Ok(saved) if saved.read_again || saved.row.etag.is_empty() => Ok(Reply::new(204)),
                    Ok(saved) => Ok(Reply::text(201, "Created").with("etag", saved.row.etag)),
                    Err(error) => failed(error, "Failed to upsert event"),
                }
            }
            "DELETE" => {
                // RFC 6638 §8.1: "F" removes an invitation without telling the organizer.
                let notify = !request.header("schedule-reply").is_some_and(|reply| reply.trim().eq_ignore_ascii_case("F"));
                let deleted = async {
                    let known = find(account.events(slug, false).await?).map(|event| event.uid);
                    account.delete(slug, known.as_deref().unwrap_or(uid), notify).await
                };
                match deleted.await {
                    Ok(()) => Ok(Reply::new(204)),
                    Err(error) => failed(error, "Failed to delete event"),
                }
            }
            _ => Ok(Reply::not_allowed()),
        }
    }

    // ── Scheduling ─────────────────────────────────────────────────────────────

    /// The inbox stays empty (Proton puts invitations into the calendar); the outbox takes questions about free times.
    async fn scheduling(&self, request: &Request, account: &Account, username: &str, area: &str) -> Result<Reply> {
        let (title, words, kind) = match area {
            "inbox" => ("Scheduling Inbox", "Scheduling inbox", "<C:schedule-inbox/>"),
            "outbox" => ("Scheduling Outbox", "Scheduling outbox", "<C:schedule-outbox/>"),
            _ => ("Attachments", "Calendar attachments", ""),
        };
        match request.method.as_str() {
            "PROPFIND" => {
                let calendars = if area == "inbox" { Some(account.calendars().await?.into_iter().filter(|calendar| !calendar.removed).collect::<Vec<_>>()) } else { None };
                let counted = calendars.map(|calendars| free_busy_set(&**account, username, &calendars)).unwrap_or_default();
                Ok(Reply::multistatus(&response(&request.path, &(collection(title, kind) + &privileges(false) + &counted))))
            }
            "GET" | "HEAD" => Ok(Reply::text(200, words)),
            "REPORT" if area == "inbox" => Ok(Reply::multistatus(&format!("  <D:sync-token>{}</D:sync-token>", self.sync_token("inbox/0")))),
            "POST" if area == "outbox" => Ok(self.free_times(request, account).await),
            _ => Ok(Reply::not_allowed()),
        }
    }

    async fn free_times(&self, request: &Request, account: &Account) -> Reply {
        let Some(wanted) = free_busy::parse(&request.body) else {
            // Anything else would be an app delivering an invitation itself: never pretend it went out.
            let error = Error::refused("Invitations are not sent from Calendar.app. Invite guests in Proton Calendar for now.");
            self.report_failure(request, account, 403, &error);
            return Reply::text(403, error.message);
        };
        let mut known = 0;
        let mut out = Vec::new();
        for guest in &wanted.guests {
            let address = guest.trim();
            let address = if address.get(..7).is_some_and(|start| start.eq_ignore_ascii_case("mailto:")) { &address[7..] } else { address }.to_lowercase();
            let busy = match wanted.window {
                Some((from, to)) => account.busy_times(&address, from, to).await.map(|busy| (from, busy)),
                None => None,
            };
            let answer = match busy {
                Some((from, busy)) => {
                    known += 1;
                    let ics = free_busy::reply(&wanted, guest, (from, busy.end), &busy.periods, now_ms());
                    format!("<C:request-status>2.0;Success</C:request-status>\n    <C:calendar-data>{}</C:calendar-data>", xml_escaped(&ics))
                }
                None => "<C:request-status>5.3;No scheduling support for user</C:request-status>".into(),
            };
            out.push(format!("  <C:response>\n    <C:recipient>{}</C:recipient>\n    {answer}\n  </C:response>", href(guest)));
        }
        log::info!("[caldav] free/busy lookup: {known} of {} guest(s) answered", wanted.guests.len());
        Reply::xml(200, format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<C:schedule-response xmlns:D=\"DAV:\" xmlns:C=\"urn:ietf:params:xml:ns:caldav\">\n{}\n</C:schedule-response>", out.join("\n")))
    }
}

fn decoded_part(part: &str) -> Result<String> {
    decoded(part).ok_or_else(|| Error::other(format!("Failed to decode param '{part}'")))
}

fn options() -> Reply {
    Reply::new(204).with("allow", "OPTIONS, PROPFIND, PROPPATCH, REPORT, GET, HEAD, PUT, DELETE, MKCALENDAR")
}

/// Where an app finds the account.
fn root(username: &str) -> Reply {
    Reply::multistatus(&response("/", &(format!("<D:resourcetype><D:collection/></D:resourcetype><D:displayname>{REALM}</D:displayname>") + &principal_links(username))))
}

fn about_calendar(calendar: &CalendarRecord) -> String {
    format!(
        "<C:calendar-description>{}</C:calendar-description><C:supported-calendar-component-set><C:comp name=\"VEVENT\"/></C:supported-calendar-component-set><CS:getctag>{}</CS:getctag>",
        xml_escaped(&calendar.description),
        xml_escaped(&calendar.ctag)
    )
}

fn basic(header: &str) -> Option<(String, String)> {
    let text = String::from_utf8(STANDARD.decode(header.strip_prefix("Basic ")?.trim()).ok()?).ok()?;
    text.split_once(':').map(|(username, password)| (username.into(), password.into()))
}
