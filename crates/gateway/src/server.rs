//! The server: connections, what is asked of it, and the limits on both.
//!
//! What a browser asks for: the page's files, open to whoever reaches the port, as there is
//! nothing of the sessions in them; `POST /api/pair`, which takes a link's token; and, for a
//! device let in, `GET /api/stream` (what it shows, a line of JSON for each change),
//! `POST /api/input`, `POST /api/file`, `POST /api/answer`, `POST /api/projects`,
//! `POST /api/start` and `POST /api/leave`.

use std::{
    collections::HashMap,
    io::{self, Write},
    net::IpAddr,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use bytes::Bytes;
use http_body_util::{BodyExt, Either, Full, Limited, channel::Channel};
use hyper::{
    HeaderMap, Method, Request, Response, StatusCode,
    body::Incoming,
    header::{self, HeaderName, HeaderValue},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::{Notify, Semaphore},
    task::AbortHandle,
    time::{interval, timeout},
};

use crate::{
    access::{self, Failures, Origin},
    asks::{Ask, Asks, Decision, Held},
    changes::{Screen, Sessions, covered},
    page,
    store::{Admitted, DEVICE_LASTS, Device, May, Store, now_ms},
    terminal::{Latest, Terminal, Watched},
    unread::Unread,
};

/// Connections at once: one more is closed as it comes.
const MOST_CONNECTIONS: usize = 64;
/// Pages shown at once, by all the devices and by one: a device's oldest is closed for a new
/// one, as a phone that slept leaves connections it knows nothing of.
const MOST_STREAMS: usize = 24;
const MOST_STREAMS_OF_ONE: usize = 4;
/// A request's line and headers, and how long they may take; an idle connection ends then too.
const HEADERS: usize = 16 * 1024;
const HEADERS_WITHIN: Duration = Duration::from_secs(10);
/// A request's body, and how long it may take.
const BODY: usize = 64 * 1024;
const BODY_WITHIN: Duration = Duration::from_secs(10);
/// The most text typed at once, in bytes.
const TEXT: usize = 32 * 1024;
/// The most rows of a session shown.
const ROWS: usize = 3000;
/// How long whoever asked may take to read what it was sent.
const READ_WITHIN: Duration = Duration::from_secs(30);
/// How soon a device revoked is cut off, and how often one with nothing to be sent is sent a
/// word: a page that hears nothing for longer connects again.
const CHECK_EACH: Duration = Duration::from_secs(3);
const WORD_EACH: u32 = 5;

pub type Body = Either<Full<Bytes>, Channel<Bytes>>;

pub struct Server {
    pub store: Store,
    pub terminal: Arc<Terminal>,
    /// What a device that may is let do.
    pub may: May,
    pub origins: Vec<Origin>,
    cookie: String,
    failures: Mutex<Failures>,
    streams: Mutex<HashMap<u64, (u32, Arc<Notify>)>>,
    next: AtomicU64,
    /// What is typed goes in one after another, in the order it came.
    typing: tokio::sync::Mutex<()>,
    /// One answer at a time: what is read before it is still so when it is given.
    answering: tokio::sync::Mutex<()>,
    /// One file at a time.
    pub receiving: tokio::sync::Mutex<()>,
    pub starting: tokio::sync::Mutex<()>,
}

/// One connection: the address it came to, what cuts it, and what fills the stream it is sent,
/// which ends with it: a page that went is noticed though nothing is there to be sent.
#[derive(Clone)]
struct Connection {
    local: IpAddr,
    cut: Arc<Notify>,
    fills: Arc<Mutex<Option<AbortHandle>>>,
}

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Server {
    pub fn new(store: Store, may: May, origins: Vec<Origin>) -> io::Result<Arc<Self>> {
        let cookie = store.cookie_name()?;
        Ok(Arc::new(Self {
            store,
            terminal: Arc::new(Terminal::new()),
            may,
            origins,
            cookie,
            failures: Mutex::default(),
            streams: Mutex::default(),
            next: AtomicU64::new(0),
            typing: tokio::sync::Mutex::default(),
            answering: tokio::sync::Mutex::default(),
            receiving: tokio::sync::Mutex::default(),
            starting: tokio::sync::Mutex::default(),
        }))
    }

    pub async fn run(self: Arc<Self>, listener: TcpListener) -> io::Result<()> {
        let places = Arc::new(Semaphore::new(MOST_CONNECTIONS));
        loop {
            let (stream, _) = match listener.accept().await {
                Ok(accepted) => accepted,
                // Out of files, or a connection that was gone again: the next may do.
                Err(_) => {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            };
            let Ok(place) = places.clone().try_acquire_owned() else { continue };
            let server = self.clone();
            tokio::spawn(async move {
                server.serve(stream).await;
                drop(place);
            });
        }
    }

    async fn serve(self: Arc<Self>, stream: TcpStream) {
        let Ok(local) = stream.local_addr() else { return };
        let _ = stream.set_nodelay(true);
        let connection = Connection { local: local.ip(), cut: Arc::new(Notify::new()), fills: Arc::default() };
        let (cut, fills) = (connection.cut.clone(), connection.fills.clone());
        let service = service_fn(move |request| {
            let (server, connection) = (self.clone(), connection.clone());
            async move { Ok::<_, std::convert::Infallible>(server.answer(request, connection).await) }
        });
        let served = http1::Builder::new()
            .timer(TokioTimer::new())
            .header_read_timeout(HEADERS_WITHIN)
            .max_buf_size(HEADERS)
            .serve_connection(TokioIo::new(Unread::new(stream, READ_WITHIN)), service);
        tokio::select! {
            _ = served => {}
            () = cut.notified() => {}
        }
        if let Some(fills) = locked(&fills).take() {
            fills.abort();
        }
    }

    async fn answer(self: Arc<Self>, request: Request<Incoming>, connection: Connection) -> Response<Body> {
        let mut response = self.route(request, connection).await;
        let headers = response.headers_mut();
        for (name, value) in EVERY_RESPONSE {
            headers.insert(HeaderName::from_static(name), HeaderValue::from_static(value));
        }
        response
    }

    async fn route(self: Arc<Self>, request: Request<Incoming>, connection: Connection) -> Response<Body> {
        if !access::host_is_ours(request.headers(), connection.local, &self.origins) {
            return text(StatusCode::MISDIRECTED_REQUEST, "This is not an address of this page. Start it with --origin to add one.\n");
        }
        let path = request.uri().path().to_owned();
        let Some(asked) = path.strip_prefix("/api/") else {
            return match (request.method(), page::file(&path)) {
                (&Method::GET, Some((kind, file))) => with_type(StatusCode::OK, kind, Bytes::from_static(file)),
                (_, Some(_)) => refused(StatusCode::METHOD_NOT_ALLOWED, "method"),
                (_, None) => text(StatusCode::NOT_FOUND, "Not found\n"),
            };
        };
        let writes = asked != "stream";
        if *request.method() != if writes { Method::POST } else { Method::GET } {
            return refused(StatusCode::METHOD_NOT_ALLOWED, "method");
        }
        if !access::from_our_page(request.headers(), connection.local, &self.origins, writes) {
            return refused(StatusCode::FORBIDDEN, "origin");
        }
        if asked == "pair" {
            return self.pair(request).await;
        }
        let device = match self.device(request.headers()) {
            Ok(Some(device)) => device,
            Ok(None) => return refused(StatusCode::UNAUTHORIZED, "device"),
            Err(e) => return failed(&e),
        };
        match asked {
            "stream" => self.stream(&request, device, connection),
            "input" => self.input(request, &device).await,
            "file" => self.file(request, &device).await,
            "answer" => self.answer_ask(request, &device).await,
            "projects" => self.projects(request, &device).await,
            "start" => self.start(request, &device).await,
            "leave" => match self.store.revoke(device.id) {
                Ok(_) => json_of(StatusCode::OK, &json!({})),
                Err(e) => failed(&e),
            },
            _ => refused(StatusCode::NOT_FOUND, "path"),
        }
    }

    fn device(&self, headers: &HeaderMap) -> io::Result<Option<Device>> {
        match (access::cookie(headers, &self.cookie), access::key(headers)) {
            (Some(cookie), Some(key)) => self.store.device(cookie, key),
            _ => Ok(None),
        }
    }

    /// Lets the device in that has a link's token.
    async fn pair(&self, request: Request<Incoming>) -> Response<Body> {
        #[derive(Deserialize)]
        struct Pair {
            token: String,
        }
        let tls = access::over_tls(request.headers());
        let name = browser(request.headers());
        let before = self.device(request.headers()).ok().flatten();
        let Pair { token } = match body(request).await {
            Ok(pair) => pair,
            Err(response) => return response,
        };
        // Looked at once the whole request is here: many sent at once are counted one by one.
        if let Some(wait) = locked(&self.failures).wait(Instant::now()) {
            let mut response = refused(StatusCode::TOO_MANY_REQUESTS, "failures");
            response.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from(wait.as_secs() + 1));
            return response;
        }
        let Admitted { device, cookie, key } = match self.store.admit(&token, &name) {
            Ok(Some(admitted)) => admitted,
            Ok(None) => {
                locked(&self.failures).failed(Instant::now());
                return refused(StatusCode::FORBIDDEN, "token");
            }
            Err(e) if e.kind() == io::ErrorKind::QuotaExceeded => return refused(StatusCode::CONFLICT, "devices"),
            Err(e) => return failed(&e),
        };
        // The same browser let in again, to be allowed more, is one device.
        if let Some(before) = before
            && let Err(e) = self.store.revoke(before.id)
        {
            eprintln!("subline-terminal serve: device {} was let in again as {} and is kept: {e}", before.id, device.id);
        }
        let may: String = device.may.words().iter().map(|word| format!(", {word}")).collect();
        println!("Paired device {} ({}{may})", device.id, device.name);
        let mut response = json_of(StatusCode::OK, &json!({ "key": key }));
        let secure = if tls { "; Secure" } else { "" };
        let set = format!("{}={cookie}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}{secure}", self.cookie, DEVICE_LASTS.as_secs());
        match HeaderValue::from_str(&set) {
            Ok(set) => drop(response.headers_mut().insert(header::SET_COOKIE, set)),
            Err(e) => return failed(&io::Error::other(e)),
        }
        response
    }

    /// What a page shows from now on: the sessions, and the session and rows it asks for.
    fn stream(self: Arc<Self>, request: &Request<Incoming>, device: Device, connection: Connection) -> Response<Body> {
        let asked = |name: &str| {
            let query = request.uri().query().unwrap_or_default();
            query.split('&').find_map(|pair| pair.split_once('=').filter(|(n, _)| *n == name)).map(|(_, v)| v.parse::<u64>())
        };
        let (session, rows) = match (asked("session").transpose(), asked("rows").transpose()) {
            (Ok(session), Ok(rows)) => (session, (rows.unwrap_or(150) as usize).clamp(1, ROWS)),
            _ => return refused(StatusCode::BAD_REQUEST, "query"),
        };
        let Some(place) = self.place(device.id, connection.cut.clone()) else {
            return refused(StatusCode::SERVICE_UNAVAILABLE, "streams");
        };
        let (out, body) = Channel::new(1);
        let fills = connection.fills.clone();
        let task = tokio::spawn(async move {
            let mut page = Page { server: &self, device: &device, out, screen: None, asks: None };
            if page.show(session, rows).await.is_err() {
                // Waiting to be read, or for a page that is gone.
                connection.cut.notify_one();
            }
            drop(place);
        });
        *locked(&fills) = Some(task.abort_handle());
        let mut response = Response::new(Either::Right(body));
        response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/x-ndjson"));
        response
    }

    /// A place among the streams, for as long as it is held.
    fn place(self: &Arc<Self>, device: u32, cut: Arc<Notify>) -> Option<Place> {
        let mut streams = locked(&self.streams);
        let mut own: Vec<u64> = streams.iter().filter(|(_, (d, _))| *d == device).map(|(id, _)| *id).collect();
        own.sort_unstable();
        if own.len() >= MOST_STREAMS_OF_ONE
            && let Some((_, oldest)) = streams.remove(&own[0])
        {
            oldest.notify_one();
        }
        if streams.len() >= MOST_STREAMS {
            return None;
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        streams.insert(id, (device, cut));
        Some(Place { server: self.clone(), id })
    }

    /// Types what a device sends into a session.
    async fn input(self: Arc<Self>, request: Request<Incoming>, device: &Device) -> Response<Body> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Input {
            session: u64,
            key: Option<String>,
            text: Option<String>,
            /// Enter is typed after the text.
            #[serde(default)]
            enter: bool,
            /// It goes in as a paste and stays in the input.
            #[serde(default)]
            paste: bool,
            /// Text the user typed at the computer and did not send is not heeded.
            #[serde(default)]
            anyway: bool,
            /// The page's own paste is in the input, answered with this `used_ms`: not heeded
            /// either, unless the session was used at the computer since.
            after: Option<u64>,
        }
        if !self.may.and(device.may).input {
            return refused(StatusCode::FORBIDDEN, "input");
        }
        let Input { session: number, key, text, enter, paste, anyway, after } = match body(request).await {
            Ok(input) => input,
            Err(response) => return response,
        };
        let session = format!("#{number}");
        let mut args = vec!["send".to_owned(), session];
        let mut more = |words: &[&str]| args.extend(words.iter().map(|&w| w.to_owned()));
        match (&key, &text) {
            _ if paste && (enter || text.is_none()) => return refused(StatusCode::BAD_REQUEST, "input"),
            (Some(key), None) if KEYS.contains(&key.as_str()) => more(&["--key", key]),
            (None, Some(text)) if !text.is_empty() && text.len() <= TEXT => {
                // A control character is a key the text never meant, and without the Enter that
                // sends it as one text a line's end is an Enter too.
                if text.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t')) {
                    return refused(StatusCode::BAD_REQUEST, "control");
                }
                if !enter && text.contains('\n') {
                    return refused(StatusCode::BAD_REQUEST, "text");
                }
                more(&["--file", "-"]);
                if paste {
                    more(&["--paste"]);
                }
                if enter {
                    more(&["--enter"]);
                }
            }
            _ => return refused(StatusCode::BAD_REQUEST, "input"),
        }
        // A task of its own: a phone that loses its connection meanwhile does not end the command
        // between the text and its Enter.
        let id = device.id;
        let typed = tokio::spawn(async move {
            let _turn = self.typing.lock().await;
            // It may have been revoked while it waited.
            if !self.store.holds(id) {
                return None;
            }
            let used = if paste || after.is_some() { self.terminal.used(number).await } else { None };
            let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
            let heedless = anyway || (after.is_some() && after == used);
            match (enter, paste) {
                (true, _) => args.push(if heedless { "--now" } else { "--no-wait" }),
                (_, true) if !heedless => args.push("--no-wait"),
                _ => {}
            }
            Some((self.terminal.run(&args, text.as_deref().unwrap_or_default()).await, used.filter(|_| paste)))
        });
        let (ended, used) = match typed.await {
            Ok(Some(ended)) => ended,
            Ok(None) => return refused(StatusCode::UNAUTHORIZED, "device"),
            Err(e) => (Err(io::Error::other(e)), None),
        };
        match ended {
            Ok(ended) if ended.code == Some(0) => json_of(StatusCode::OK, &used.map_or(json!({}), |used| json!({ "used": used }))),
            Ok(ended) if ended.code == Some(IN_THE_WAY) => refused(StatusCode::CONFLICT, "draft"),
            Ok(ended) => json_of(StatusCode::CONFLICT, &json!({ "refused": "terminal", "said": said(&ended.error, "nothing was typed") })),
            Err(e) => failed(&e),
        }
    }
}

impl Server {
    /// Answers for a device what an agent asks, when it still asks what the page showed.
    async fn answer_ask(self: Arc<Self>, request: Request<Incoming>, device: &Device) -> Response<Body> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Answered {
            id: u64,
            /// Of the request as it was shown.
            digest: String,
            answer: Decision,
        }
        if !self.may.and(device.may).answer {
            return refused(StatusCode::FORBIDDEN, "answer");
        }
        let Answered { id, digest, answer } = match body(request).await {
            Ok(answered) => answered,
            Err(response) => return response,
        };
        let Some(words) = answer.words() else { return refused(StatusCode::BAD_REQUEST, "text") };
        // A task of its own, as with what is typed: once begun it is done.
        let device = device.id;
        let answered = tokio::spawn(async move {
            let _turn = self.answering.lock().await;
            let asked = self.asked(id).await?;
            // It may have been revoked while it waited, and while the request was read.
            if !self.store.holds(device) {
                return Ok(refused(StatusCode::UNAUTHORIZED, "device"));
            }
            match asked {
                None => return Ok(refused(StatusCode::CONFLICT, "gone")),
                Some(ask) if ask.digest != digest => return Ok(refused(StatusCode::CONFLICT, "changed")),
                Some(ask) if ask.covered && !matches!(answer, Decision::Deny(_)) => return Ok(refused(StatusCode::CONFLICT, "covered")),
                Some(_) => {}
            }
            let number = id.to_string();
            let args: Vec<&str> = ["answer", &number].into_iter().chain(words.iter().map(String::as_str)).collect();
            let ended = self.terminal.run(&args, "").await?;
            if ended.code == Some(0) {
                // The terminal it runs in may be gone; the answer is given.
                let _ = writeln!(io::stdout(), "Device {device} answered request {id}: {}", answer.word());
                return Ok(json_of(StatusCode::OK, &json!({})));
            }
            // Answered at the desk since it was read, or no answer to what it asks.
            if self.asked(id).await?.is_none() {
                return Ok(refused(StatusCode::CONFLICT, "gone"));
            }
            Ok(json_of(StatusCode::CONFLICT, &json!({ "refused": "terminal", "said": said(&ended.error, "it was not answered") })))
        });
        match answered.await.unwrap_or_else(|e| Err(io::Error::other(e))) {
            Ok(response) => response,
            Err(e) => failed(&e),
        }
    }

    /// Request `id` as the daemon holds it now; none when it is over.
    async fn asked(&self, id: u64) -> io::Result<Option<Ask>> {
        let ended = self.terminal.run(&["permissions", "--json"], "").await?;
        if ended.code != Some(0) {
            return Err(io::Error::other(format!("permissions --json: {}", said(&ended.error, "it failed"))));
        }
        let all: Value = serde_json::from_str(&ended.out)?;
        Ok(all.as_array().into_iter().flatten().filter_map(Ask::read).find(|(n, _)| *n == id).map(|(_, ask)| ask))
    }
}

/// The first line of what a command said of an error.
pub fn said(error: &str, else_this: &str) -> String {
    covered(error.lines().next().unwrap_or(else_this).trim_start_matches("subline-terminal: "))
}

/// The keys of `send --key` a page may send.
const KEYS: &[&str] = &["enter", "esc", "tab", "shift-tab", "up", "down", "left", "right", "ctrl-c"];
/// What `send --enter --no-wait` ends with when text the user did not send is in the way.
const IN_THE_WAY: i32 = 3;

struct Place {
    server: Arc<Server>,
    id: u64,
}

impl Drop for Place {
    fn drop(&mut self) {
        locked(&self.server.streams).remove(&self.id);
    }
}

/// A page that is no longer there, or does not read.
struct Gone;

struct Page<'a> {
    server: &'a Arc<Server>,
    device: &'a Device,
    out: http_body_util::channel::Sender<Bytes>,
    screen: Option<Watched>,
    asks: Option<Arc<Watched<Held>>>,
}

impl Page<'_> {
    async fn send(&mut self, message: &Value) -> Result<(), Gone> {
        let line = Bytes::from(format!("{message}\n"));
        match timeout(READ_WITHIN, self.out.send_data(line)).await {
            Ok(Ok(())) => Ok(()),
            _ => Err(Gone),
        }
    }

    /// The sessions, and session `session`'s last `rows` rows, sent whenever they change, until
    /// the page is gone or its device is no longer let in.
    async fn show(&mut self, session: Option<u64>, rows: usize) -> Result<(), Gone> {
        let _ = self.server.store.seen(self.device.id);
        let colors = self.server.terminal.colors().await;
        let May { input, answer, start } = self.server.may.and(self.device.may);
        // So that a page need not send a file to learn that it is too large.
        let file_limit = if input { self.server.terminal.file_limit().await } else { 0 };
        let hello = json!({
            "type": "hello", "now_ms": now_ms(), "input": input, "answer": answer, "start": start, "file_limit": file_limit, "colors": colors,
        });
        self.send(&hello).await?;
        let watched = self.server.terminal.sessions();
        let mut list = watched.latest.clone();
        list.mark_changed();
        self.screen = session.map(|id| self.server.terminal.screen(id, rows));
        let mut screen = self.screen.as_ref().map(|s| s.latest.clone());
        self.asks = session.map(|_| self.server.terminal.asks());
        let mut held = self.asks.as_ref().map(|a| a.latest.clone());
        if let Some(held) = &mut held {
            held.mark_changed();
        }
        let (mut sessions, mut shown, mut asks) = (Sessions::default(), Screen::default(), Asks::of(session.unwrap_or_default()));
        let mut check = interval(CHECK_EACH);
        let mut quiet = 0;
        loop {
            let message = tokio::select! {
                changed = list.changed() => {
                    if changed.is_err() {
                        return Err(Gone);
                    }
                    match list.borrow_and_update().clone() {
                        Some(Ok(all)) => sessions.to(&all),
                        // No daemon runs: there are no sessions.
                        Some(Err(())) => sessions.to(&json!([])),
                        None => None,
                    }
                }
                changed = changed(&mut screen) => match changed {
                    Some(Ok(new)) => shown.to(&new),
                    _ => None,
                },
                changed = changed(&mut held) => match changed {
                    Some(Ok(new)) => asks.to(&new),
                    // No daemon runs: nothing is asked.
                    Some(Err(())) => asks.to(&Held::default()),
                    None => None,
                },
                _ = check.tick() => {
                    if !self.server.store.holds(self.device.id) {
                        return self.send(&json!({ "type": "out" })).await;
                    }
                    quiet += 1;
                    (quiet >= WORD_EACH).then(|| json!({ "type": "still" }))
                }
            };
            if let Some(message) = message {
                quiet = 0;
                self.send(&message).await?;
            }
        }
    }
}

/// What a command that watches says next; it does not come when none does.
async fn changed<T>(watched: &mut Option<tokio::sync::watch::Receiver<Latest<T>>>) -> Latest<T> {
    let Some(latest) = watched else { return std::future::pending().await };
    if latest.changed().await.is_err() {
        return std::future::pending().await;
    }
    latest.borrow_and_update().clone()
}

/// What every response has. Nothing is loaded from elsewhere, no script or style is in the
/// page itself, text cannot become markup, and no other page may hold this one.
const EVERY_RESPONSE: &[(&str, &str)] = &[
    (
        "content-security-policy",
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src 'self'; \
         base-uri 'none'; form-action 'none'; frame-ancestors 'none'; require-trusted-types-for 'script'",
    ),
    ("x-content-type-options", "nosniff"),
    ("x-frame-options", "DENY"),
    ("referrer-policy", "no-referrer"),
    ("cache-control", "no-store"),
    ("cross-origin-opener-policy", "same-origin"),
    ("cross-origin-resource-policy", "same-origin"),
    ("permissions-policy", "camera=(), geolocation=(), microphone=()"),
];

fn with_type(status: StatusCode, kind: &'static str, body: Bytes) -> Response<Body> {
    let mut response = Response::new(Either::Left(Full::new(body)));
    *response.status_mut() = status;
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    response
}

fn text(status: StatusCode, said: &'static str) -> Response<Body> {
    with_type(status, "text/plain; charset=utf-8", Bytes::from_static(said.as_bytes()))
}

pub fn json_of(status: StatusCode, value: &Value) -> Response<Body> {
    with_type(status, "application/json", Bytes::from(value.to_string()))
}

/// Refused, with a word the page knows the reason by.
pub fn refused(status: StatusCode, why: &str) -> Response<Body> {
    json_of(status, &json!({ "refused": why }))
}

/// This server could not do its part: the reason is for the terminal it runs in.
pub fn failed(e: &io::Error) -> Response<Body> {
    eprintln!("subline-terminal serve: {e}");
    refused(StatusCode::INTERNAL_SERVER_ERROR, "server")
}

/// The JSON a request has for its body.
pub async fn body<T: serde::de::DeserializeOwned>(request: Request<Incoming>) -> Result<T, Response<Body>> {
    let kind = request.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok());
    if kind != Some("application/json") {
        return Err(refused(StatusCode::UNSUPPORTED_MEDIA_TYPE, "type"));
    }
    match timeout(BODY_WITHIN, Limited::new(request.into_body(), BODY).collect()).await {
        Ok(Ok(all)) => serde_json::from_slice(&all.to_bytes()).map_err(|_| refused(StatusCode::BAD_REQUEST, "json")),
        Ok(Err(e)) if e.is::<http_body_util::LengthLimitError>() => Err(refused(StatusCode::PAYLOAD_TOO_LARGE, "size")),
        Ok(Err(_)) => Err(refused(StatusCode::BAD_REQUEST, "body")),
        Err(_) => Err(refused(StatusCode::REQUEST_TIMEOUT, "time")),
    }
}

/// What the list of devices calls a browser: words of this program's own, whatever it says.
fn browser(headers: &HeaderMap) -> String {
    let says = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or_default();
    let first = |known: &[(&str, &'static str)]| known.iter().find(|(mark, _)| says.contains(mark)).map(|(_, name)| *name);
    let on = first(&[
        ("iPhone", "iPhone"),
        ("iPad", "iPad"),
        ("Android", "Android"),
        ("Windows", "Windows"),
        ("Macintosh", "Mac"),
        ("CrOS", "ChromeOS"),
        ("Linux", "Linux"),
    ]);
    let with = first(&[
        ("SamsungBrowser", "Samsung Internet"),
        ("Edg", "Edge"),
        ("Firefox", "Firefox"),
        ("FxiOS", "Firefox"),
        ("CriOS", "Chrome"),
        ("Chrome", "Chrome"),
        ("Safari", "Safari"),
    ]);
    match (on, with) {
        (Some(on), Some(with)) => format!("{on}, {with}"),
        (Some(one), None) | (None, Some(one)) => one.to_owned(),
        (None, None) => "a browser".to_owned(),
    }
}
