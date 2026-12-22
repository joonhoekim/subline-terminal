//! The page served over a daemon of the test's own, asked by a client that writes its requests
//! itself: what a browser would never send is what the server has to refuse.

#![cfg(unix)]

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use subline_terminal_proto::{Choice, Decision, Notice, Permission, Question, Request, SessionId, Size};
use subline_terminal_testkit::{
    WITHIN,
    daemon::{Client, Daemon},
    output, wait,
};

const GATEWAY: &str = env!("CARGO_BIN_EXE_subline-terminal-gateway");

/// A program of another package beside the gateway, built now when only this package was.
fn program(name: &str, package: &str) -> PathBuf {
    let program = Path::new(GATEWAY).with_file_name(name);
    if !program.is_file() {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        assert!(Command::new(cargo).args(["build", "-p", package]).status().is_ok_and(|s| s.success()), "building {package}");
    }
    program
}

struct Served {
    daemon: Daemon,
    child: Child,
    said: mpsc::Receiver<String>,
    port: u16,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Answer {
    status: u16,
    /// In lower case.
    headers: String,
    cookie: String,
    body: String,
}

impl Answer {
    fn read(mut from: TcpStream) -> Self {
        let mut read = String::new();
        from.read_to_string(&mut read).unwrap();
        let (headers, body) = read.split_once("\r\n\r\n").unwrap_or_else(|| panic!("no answer: {read}"));
        let cookie = headers.lines().find_map(|l| l.split_once("set-cookie: ").map(|(_, set)| set.split(';').next().unwrap().to_owned()));
        Self {
            status: headers.split(' ').nth(1).unwrap().parse().unwrap(),
            headers: headers.to_lowercase(),
            cookie: cookie.unwrap_or_default(),
            body: body.to_owned(),
        }
    }

    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("{e}: {}", self.body))
    }
}

/// A browser let in.
#[derive(Clone)]
struct Device {
    cookie: String,
    key: String,
}

impl Served {
    fn start(name: &str, args: &[&str]) -> Self {
        Self::with(name, args, |c| c)
    }

    /// `prepare` is given the command before it runs.
    fn with(name: &str, args: &[&str], prepare: impl FnOnce(&mut Command) -> &mut Command) -> Self {
        let daemon = Daemon::start(&format!("web-{name}"), &program("subline-terminald", "subline-terminald")).of_this_protocol();
        program("subline-terminal", "subline-terminal");
        let mut command = daemon.command(GATEWAY, &["--listen", "127.0.0.1:0"]);
        command.args(args).stdout(Stdio::piped());
        prepare(&mut command);
        let mut child = command.spawn().unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        let (tx, said) = mpsc::channel();
        std::thread::spawn(move || out.lines().map_while(Result::ok).for_each(|line| drop(tx.send(line))));
        let mut served = Self { daemon, child, said, port: 0 };
        served.port = served.until("Serving").split(':').nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
        served
    }

    fn until(&self, text: &str) -> String {
        let by = Instant::now() + WITHIN;
        loop {
            let line = self.said.recv_timeout(by.saturating_duration_since(Instant::now())).unwrap_or_else(|e| panic!("{e} waiting for {text}"));
            if line.contains(text) {
                return line;
            }
        }
    }

    fn token(&self) -> String {
        self.until("#pair=").split_once("#pair=").unwrap().1.to_owned()
    }

    fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    fn send(&self, request: &str) -> TcpStream {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_read_timeout(Some(WITHIN)).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        stream
    }

    fn ask(&self, line: &str, headers: &[(&str, &str)], body: &str) -> Answer {
        Answer::read(self.begin(line, headers, body))
    }

    /// `METHOD PATH` sent with these headers and body, `Host` and the body's length added.
    fn begin(&self, line: &str, headers: &[(&str, &str)], body: &str) -> TcpStream {
        let host = headers.iter().any(|(name, _)| *name == "Host");
        let mut request = format!("{line} HTTP/1.1\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
        if !host {
            request += &format!("Host: 127.0.0.1:{}\r\n", self.port);
        }
        for (name, value) in headers {
            request += &format!("{name}: {value}\r\n");
        }
        self.send(&format!("{request}\r\n{body}"))
    }

    fn post(&self, path: &str, device: Option<&Device>, body: &Value) -> Answer {
        Answer::read(self.begin_post(path, device, body))
    }

    fn begin_post(&self, path: &str, device: Option<&Device>, body: &Value) -> TcpStream {
        let origin = self.origin();
        let mut headers = vec![("Origin", origin.as_str()), ("Content-Type", "application/json")];
        if let Some(d) = device {
            headers.extend([("Cookie", d.cookie.as_str()), ("X-Subline-Key", d.key.as_str())]);
        }
        self.begin(&format!("POST {path}"), &headers, &body.to_string())
    }

    fn pair(&self, token: &str) -> Device {
        let let_in = self.post("/api/pair", None, &json!({ "token": token }));
        assert_eq!(let_in.status, 200, "{}", let_in.body);
        assert!(let_in.headers.contains("; path=/; httponly; samesite=strict; max-age="), "{}", let_in.headers);
        Device { cookie: let_in.cookie.clone(), key: let_in.json()["key"].as_str().unwrap().to_owned() }
    }

    fn stream(&self, device: &Device, query: &str) -> Stream {
        let head = format!("GET /api/stream{query} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n", self.port);
        let stream = self.send(&format!("{head}Cookie: {}\r\nX-Subline-Key: {}\r\n\r\n", device.cookie, device.key));
        let mut from = BufReader::new(stream);
        let mut line = String::new();
        from.read_line(&mut line).unwrap();
        assert!(line.contains(" 200 "), "{line}");
        while line != "\r\n" {
            line.clear();
            from.read_line(&mut line).unwrap();
        }
        Stream { from }
    }

    /// `subline-terminal ARGS` on the daemon.
    fn cli(&self, args: &[&str]) -> String {
        let out = output(&mut self.daemon.command(program("subline-terminal", "subline-terminal"), args));
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// `subline-terminal-gateway ARGS`: whether it did, and all it said.
    fn gateway(&self, args: &[&str]) -> (bool, String) {
        let out = output(&mut self.daemon.command(GATEWAY, args));
        (out.status.success(), String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned())
    }

    /// `-STOP`: a command that asks the daemon waits until `-CONT`.
    fn signal_daemon(&self, signal: &str) {
        assert!(Command::new("kill").args([signal, &self.daemon.child.id().to_string()]).status().unwrap().success());
    }

    fn session(&self, name: &str) -> u64 {
        self.listed(name)["id"].as_u64().unwrap()
    }

    fn listed(&self, name: &str) -> Value {
        let list: Value = serde_json::from_str(&self.cli(&["ls", "--json"])).unwrap();
        list.as_array().unwrap().iter().find(|s| s["name"] == name).unwrap().clone()
    }

    fn shows(&self, name: &str, text: &str) {
        wait(text, || self.cli(&["capture", name]).contains(text).then_some(()));
    }
}

/// What a page is sent, a chunk of the response for each line.
struct Stream {
    from: BufReader<TcpStream>,
}

impl Stream {
    /// The next message; none when the stream ended.
    fn next(&mut self) -> Option<Value> {
        let mut size = String::new();
        self.from.read_line(&mut size).ok()?;
        let size = usize::from_str_radix(size.trim(), 16).ok().filter(|n| *n > 0)?;
        let mut chunk = vec![0; size + 2];
        self.from.read_exact(&mut chunk).ok()?;
        Some(serde_json::from_slice(&chunk).unwrap())
    }

    fn until(&mut self, what: &str, f: impl Fn(&Value) -> bool) -> Value {
        let by = Instant::now() + WITHIN;
        while Instant::now() < by {
            let message = self.next().unwrap_or_else(|| panic!("the stream ended waiting for {what}"));
            if f(&message) {
                return message;
            }
        }
        panic!("waited for {what}");
    }

    fn until_text(&mut self, text: &str) -> Value {
        self.until(text, |m| m["type"] == "screen" && m["rows"].to_string().contains(text))
    }
}

#[test]
fn the_page_is_open_and_the_sessions_are_not() {
    let s = Served::start("open", &[]);
    let page = s.ask("GET /", &[], "");
    assert_eq!(page.status, 200);
    for header in [
        "content-security-policy: default-src 'none'; script-src 'self'",
        "x-content-type-options: nosniff",
        "referrer-policy: no-referrer",
        "cache-control: no-store",
    ] {
        assert!(page.headers.contains(header), "{header} in {}", page.headers);
    }
    assert!(!page.body.contains("<style") && !page.body.contains("style=") && !page.body.contains("http://") && !page.body.contains("https://"));
    for path in ["/app.js", "/screen.js", "/card.js", "/visible.js", "/files.js", "/work.js", "/words.js", "/style.css", "/icon.svg"] {
        assert_eq!(s.ask(&format!("GET {path}"), &[], "").status, 200, "{path}");
    }
    assert_eq!(s.ask("GET /../Cargo.toml", &[], "").status, 404);
    let forged = Device { cookie: "subline_x=y".into(), key: "z".into() };
    assert_eq!(s.ask("GET /api/stream", &[], "").status, 401);
    assert_eq!(s.ask("GET /api/stream", &[("Cookie", &forged.cookie), ("X-Subline-Key", "z")], "").status, 401);
    assert_eq!(s.post("/api/input", Some(&forged), &json!({ "session": 1, "key": "enter" })).status, 401);
}

#[test]
fn a_link_lets_one_device_in_and_both_its_secrets_are_needed() {
    let s = Served::start("pair", &[]);
    let token = s.token();
    let device = s.pair(&token);
    assert_eq!(s.post("/api/pair", None, &json!({ "token": token })).status, 403, "used");
    s.stream(&device, "").until("the greeting", |m| m["type"] == "hello" && m["input"] == false);
    assert_eq!(s.ask("GET /api/stream", &[("Cookie", &device.cookie)], "").status, 401, "the cookie alone");
    assert_eq!(s.ask("GET /api/stream", &[("X-Subline-Key", &device.key)], "").status, 401, "the key alone");
}

#[test]
fn another_host_or_origin_is_refused_even_with_the_secrets() {
    let s = Served::start("origin", &["--input"]);
    let d = s.pair(&s.token());
    let own = s.origin();
    let with = |more: &[(&'static str, &str)], line: &str| {
        let mut headers = vec![("Cookie", d.cookie.as_str()), ("X-Subline-Key", d.key.as_str()), ("Content-Type", "application/json")];
        headers.extend(more);
        s.ask(line, &headers, r#"{"session":1,"key":"enter"}"#).status
    };
    assert_eq!(with(&[("Host", "evil.example"), ("Origin", "http://evil.example")], "GET /"), 421, "a name pointed here");
    assert_eq!(with(&[("Host", "evil.example")], "GET /api/stream"), 421);
    assert_eq!(with(&[("Origin", "http://evil.example")], "GET /api/stream"), 403);
    assert_eq!(with(&[("Sec-Fetch-Site", "cross-site")], "GET /api/stream"), 403);
    for origin in ["http://evil.example", "http://127.0.0.1:1", "null"] {
        assert_eq!(with(&[("Origin", origin)], "POST /api/input"), 403, "{origin}");
        assert_eq!(with(&[("Origin", origin)], "POST /api/pair"), 403, "{origin}");
    }
    assert_eq!(with(&[], "POST /api/input"), 403, "from nowhere");
    assert_ne!(with(&[("Origin", &own)], "POST /api/input"), 403);
    assert_eq!(with(&[("Origin", &own)], "GET /api/input"), 405);
}

#[test]
fn many_wrong_tokens_close_pairing_and_not_the_devices_there_are() {
    let s = Served::start("failures", &[]);
    let (token, d) = (s.gateway(&["pair"]).1, s.pair(&s.token()));
    let token = token.split_once("#pair=").unwrap().1.split_whitespace().next().unwrap().to_owned();
    for _ in 0..10 {
        assert_eq!(s.post("/api/pair", None, &json!({ "token": "wrong" })).status, 403);
    }
    let closed = s.post("/api/pair", None, &json!({ "token": token }));
    assert_eq!(closed.status, 429);
    assert!(closed.headers.contains("retry-after: "));
    s.stream(&d, "").until("the greeting", |m| m["type"] == "hello");
}

#[test]
fn a_device_revoked_is_cut_off() {
    let s = Served::start("revoke", &[]);
    let d = s.pair(&s.token());
    let mut stream = s.stream(&d, "");
    stream.until("the greeting", |m| m["type"] == "hello");
    assert!(s.gateway(&["devices"]).1.starts_with("1\ta browser\treads\t"), "{}", s.gateway(&["devices"]).1);
    assert!(s.gateway(&["revoke", "1"]).0);
    stream.until("being out", |m| m["type"] == "out");
    assert_eq!(stream.next(), None);
    assert_eq!(s.ask("GET /api/stream", &[("Cookie", &d.cookie), ("X-Subline-Key", &d.key)], "").status, 401);
    assert_eq!(s.gateway(&["revoke", "1"]), (false, "subline-terminal: no device 1\n".into()));
}

#[test]
fn looking_changes_nothing_of_the_session_and_changes_are_pushed() {
    let s = Served::start("look", &[]);
    let d = s.pair(&s.token());
    let mut user = s.daemon.client();
    let size = Size { cols: 91, rows: 33, cell_width: 8, cell_height: 16 };
    user.send(Request::New { name: Some("mine".into()), size, cwd: None, command: Vec::new() });
    user.until_text("$");
    s.cli(&["new", "-d", "other"]);
    let id = s.session("other");
    s.cli(&["send", "other", "echo be''fore\n"]);
    wait("output nobody saw", || (s.listed("other")["unseen"] == true).then_some(()));

    let mut stream = s.stream(&d, &format!("?session={id}"));
    stream.until_text("before");
    s.cli(&["send", "other", "echo af''ter\n"]);
    let changed = stream.until_text("after");
    assert_eq!(changed["whole"], false, "only what changed");
    let other = s.listed("other");
    assert_eq!((&other["unseen"], &other["windows"]), (&json!(true), &json!(0)));

    let mut mine = s.stream(&d, &format!("?session={}", s.session("mine")));
    assert_eq!(mine.until("the screen", |m| m["type"] == "screen")["cols"], 91);
    s.cli(&["send", "mine", "stty size\n"]);
    mine.until_text("33 91");
    assert_eq!(s.listed("mine")["windows"], 1);
}

#[test]
fn a_link_made_in_a_session_is_not_shown_to_a_device_that_reads() {
    let s = Served::start("link", &["--input"]);
    let reads = s.gateway(&["pair", "--read-only"]).1;
    let d = s.pair(reads.split_once("#pair=").unwrap().1.split_whitespace().next().unwrap());
    let mut user = s.daemon.client();
    // The link is wrapped, and its code is not.
    let size = Size { cols: 40, rows: 40, cell_width: 8, cell_height: 16 };
    user.send(Request::New { name: Some("desk".into()), size, cwd: None, command: Vec::new() });
    user.until_text("$");
    let mut stream = s.stream(&d, &format!("?session={}", s.session("desk")));
    let mut sent = stream.until("the screen", |m| m["type"] == "screen").to_string();
    s.cli(&["send", "desk", &format!("'{GATEWAY}' pair\n")]);
    while !sent.contains("One device may") {
        sent += &stream.next().unwrap().to_string();
    }
    let shown = s.cli(&["capture", "desk"]);
    let token = shown.split_once("#pair=").unwrap().1.split_whitespace().next().unwrap();
    assert_eq!(token.len(), 22, "{shown}");
    assert!(shown.contains('▀') && !sent.contains('▀'), "{sent}");
    for piece in [&token[..11], &token[11..]] {
        assert!(!sent.contains(piece), "{piece} in {sent}");
    }
    let mut list = s.stream(&d, "");
    let all = list.until("the sessions", |m| m["type"] == "sessions" && m.to_string().contains("One device may")).to_string();
    assert!(!all.contains(token) && all.contains("#pair=•"), "{all}");
}

#[test]
fn sessions_come_in_the_sidebars_order_without_what_is_private() {
    let s = Served::start("list", &[]);
    let d = s.pair(&s.token());
    for args in [&["lead"][..], &["last"], &["--parent", "lead", "child"]] {
        s.cli(&[&["new", "-d"], args].concat());
    }
    let mut stream = s.stream(&d, "");
    let all = stream.until("the sessions", |m| m["type"] == "sessions" && m["order"].as_array().unwrap().len() == 3);
    let names: Vec<_> = all["changed"].as_array().unwrap().iter().map(|c| (c["name"].as_str().unwrap(), c["depth"].as_u64().unwrap())).collect();
    assert_eq!(names, [("lead", 0), ("child", 1), ("last", 0)]);
    assert!(all["changed"][0].get("agents").is_none());
}

#[test]
fn a_device_types_text_and_keys() {
    let s = Served::start("types", &["--input"]);
    let d = s.pair(&s.token());
    s.stream(&d, "").until("the greeting", |m| m["type"] == "hello" && m["input"] == true);
    s.cli(&["new", "-d", "sh"]);
    let id = s.session("sh");
    let input = |body: Value| s.post("/api/input", Some(&d), &body);
    assert_eq!(input(json!({ "session": id, "text": "echo 한글 '<b>'", "enter": true })).status, 200);
    s.shows("sh", "\n한글 <b>");
    assert_eq!(input(json!({ "session": id, "text": "echo two", "enter": false })).status, 200);
    assert_eq!(input(json!({ "session": id, "key": "enter" })).status, 200);
    s.shows("sh", "\ntwo");

    for wrong in [
        json!({ "session": id }),
        json!({ "session": id, "key": "f1" }),
        json!({ "session": id, "key": "--file" }),
        json!({ "session": id, "key": "enter", "text": "x" }),
        json!({ "session": id, "text": "a\u{1b}[201~b", "enter": true }),
        json!({ "session": id, "text": "one\ntwo", "enter": false }),
        json!({ "session": id, "text": "x".repeat(40_000), "enter": true }),
        json!({ "session": id, "text": "x", "more": true }),
        json!({ "session": "sh", "key": "enter" }),
    ] {
        assert_eq!(input(wrong.clone()).status, 400, "{}", wrong.to_string().get(..60).unwrap_or_default());
    }
    assert_eq!(input(json!({ "session": id, "text": "x".repeat(100_000), "enter": true })).status, 413);
    let gone = input(json!({ "session": 999, "key": "enter" }));
    assert_eq!((gone.status, gone.json()["refused"].as_str()), (409, Some("terminal")));
}

#[test]
fn what_is_sent_goes_in_whole_though_the_phone_is_gone() {
    let s = Served::start("gone", &["--input"]);
    let d = s.pair(&s.token());
    // It draws nothing of what it is given, which `send` waits a second for before Enter.
    s.cli(&["run", "-d", "--name", "silent", "--", "sh", "-c", "stty -echo; echo ready; read line; echo got $line; sleep 60"]);
    s.shows("silent", "ready");
    let body = json!({ "session": s.session("silent"), "text": "whole", "enter": true }).to_string();
    let head = format!("POST /api/input HTTP/1.1\r\nHost: 127.0.0.1:{0}\r\nOrigin: http://127.0.0.1:{0}\r\nContent-Type: application/json\r\n", s.port);
    // Until the daemon goes on, the command is there to be found, however long that takes.
    s.signal_daemon("-STOP");
    let gone = s.send(&format!("{head}Cookie: {}\r\nX-Subline-Key: {}\r\nContent-Length: {}\r\n\r\n{body}", d.cookie, d.key, body.len()));
    let socket = s.daemon.socket().to_owned();
    wait("the command that types it", || {
        let all = subline_terminal_testkit::processes_with("SUBLINE_TERMINAL_SOCKET", &socket);
        let sends = |pid: &i32| std::fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|line| line.windows(6).any(|w| w == b"\0send\0"));
        (!cfg!(target_os = "linux") || all.iter().any(sends)).then_some(())
    });
    drop(gone);
    s.signal_daemon("-CONT");
    s.shows("silent", "got whole");
}

#[test]
fn text_the_user_did_not_send_is_told_of_before_it_is_typed_over() {
    let s = Served::start("draft", &["--input"]);
    let d = s.pair(&s.token());
    s.cli(&["run", "-d", "--name", "cat", "--", "cat"]);
    let mut user = s.daemon.client();
    user.send(Request::Attach { name: "cat".into(), size: Size { cols: 80, rows: 24, cell_width: 0, cell_height: 0 } });
    user.send(Request::Input("mine ".into()));
    user.sessions();
    let body = |anyway: bool| json!({ "session": s.session("cat"), "text": "phone", "enter": true, "anyway": anyway });
    let first = s.post("/api/input", Some(&d), &body(false));
    assert_eq!((first.status, first.json()), (409, json!({ "refused": "draft" })));
    let file = |anyway: bool| json!({ "session": s.session("cat"), "text": "/a.jpg", "paste": true, "anyway": anyway });
    assert_eq!(s.post("/api/input", Some(&d), &file(false)).json(), json!({ "refused": "draft" }));
    assert!(!s.cli(&["capture", "cat"]).contains("phone") && !s.cli(&["capture", "cat"]).contains("a.jpg"));
    assert_eq!(s.post("/api/input", Some(&d), &body(true)).status, 200);
    s.shows("cat", "mine phone");
    // A path is a draft too: words of another program do not go with it unasked.
    assert_eq!(s.post("/api/input", Some(&d), &file(false)).status, 200);
    assert_eq!(s.post("/api/input", Some(&d), &body(false)).json(), json!({ "refused": "draft" }));
}

#[test]
fn words_go_with_the_file_before_them_and_not_with_text_typed_at_the_desk_since() {
    let s = Served::start("after", &["--input"]);
    let d = s.pair(&s.token());
    s.cli(&["run", "-d", "--name", "cat", "--", "cat"]);
    let of = s.session("cat");
    let mut user = s.daemon.client();
    user.send(Request::Attach { name: "cat".into(), size: Size { cols: 80, rows: 24, cell_width: 0, cell_height: 0 } });
    user.sessions();
    let attach = || {
        let put = s.post("/api/input", Some(&d), &json!({ "session": of, "text": "/a.jpg", "paste": true }));
        assert_eq!(put.status, 200);
        put.json()["used"].as_u64().unwrap()
    };
    let words = |text: &str, used: u64| s.post("/api/input", Some(&d), &json!({ "session": of, "text": text, "enter": true, "after": used }));
    assert_eq!(words(" is this", attach()).status, 200);
    s.shows("cat", "/a.jpg is this");

    let used = attach();
    // Sent at the desk, where another text is begun.
    user.send(Request::Input("\r".into()));
    user.send(Request::Input("half a thought".into()));
    user.sessions();
    assert_eq!(words("and this", used).json(), json!({ "refused": "draft" }));
    assert!(!s.cli(&["capture", "cat"]).contains("and this"));
}

#[test]
fn typing_takes_both_the_server_and_the_device_that_may() {
    let mut s = Served::start("read", &[]);
    let key = json!({ "session": 1, "key": "enter" });
    let reads = s.pair(&s.token());
    let refused = s.post("/api/input", Some(&reads), &key);
    assert_eq!((refused.status, refused.json()["refused"].as_str()), (403, Some("input")));

    // Started again so that devices type, the one let in to read still only reads.
    let _ = s.child.kill();
    let _ = s.child.wait();
    let mut again = s.daemon.command(GATEWAY, &["--input", "--listen", &s.port.to_string()]).stdout(Stdio::null()).spawn().unwrap();
    wait("the server", || TcpStream::connect(("127.0.0.1", s.port)).ok());
    s.stream(&reads, "").until("the greeting", |m| m["type"] == "hello" && m["input"] == false);
    assert_eq!(s.post("/api/input", Some(&reads), &key).status, 403);
    let link = |args: &[&str]| s.gateway(args).1.split_once("#pair=").unwrap().1.split_whitespace().next().unwrap().to_owned();
    let types = s.pair(&link(&["pair"]));
    assert_ne!(s.post("/api/input", Some(&types), &key).status, 403);
    let another = s.pair(&link(&["pair", "--read-only"]));
    assert_eq!(s.post("/api/input", Some(&another), &key).status, 403);
    let _ = again.kill();
    let _ = again.wait();
}

#[test]
fn a_connection_that_never_asks_is_ended_and_there_is_an_end_to_them() {
    let s = Served::start("limits", &[]);
    let d = s.pair(&s.token());
    let huge = s.send(&format!("GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nX: {}\r\n\r\n", "x".repeat(20_000)));
    let mut answer = String::new();
    let _ = BufReader::new(huge).read_line(&mut answer);
    assert!(!answer.contains(" 200 "), "{answer}");

    // A device's fifth page ends its first.
    let mut pages: Vec<Stream> = (0..5).map(|_| s.stream(&d, "")).collect();
    let mut first = pages.remove(0);
    while first.next().is_some() {}
    pages[3].until("the greeting", |m| m["type"] == "hello");
    drop(pages);

    let mut idle: Vec<TcpStream> = (0..64).map(|_| s.send("GET / HTTP/1.1\r\n")).collect();
    // One past the most is closed without an answer, while those there wait to be ended.
    wait("a connection too many", || {
        let mut one = s.send("");
        one.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
        matches!(one.read(&mut [0; 1]), Ok(0)).then_some(())
    });
    idle[0].set_read_timeout(Some(WITHIN * 2)).unwrap();
    let _ = idle[0].read_to_end(&mut Vec::new()).expect("ended by the server");
    drop(idle);
    wait("room again", || {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| s.ask("GET /", &[], "").status)).is_ok_and(|status| status == 200).then_some(())
    });
}

#[test]
fn a_page_that_goes_has_nothing_watched_for_it() {
    let s = Served::start("goes", &[]);
    let d = s.pair(&s.token());
    s.cli(&["run", "-d", "--name", "quiet", "--", "sleep", "60"]);
    let socket = s.daemon.socket().to_owned();
    let watching = || {
        let all = subline_terminal_testkit::processes_with("SUBLINE_TERMINAL_SOCKET", &socket);
        all.iter()
            .filter(|pid| {
                std::fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|line| line.ends_with(b"--watch\0") || line.windows(8).any(|w| w == b"--watch\0"))
            })
            .count()
    };
    let mut stream = s.stream(&d, &format!("?session={}", s.session("quiet")));
    stream.until("the screen", |m| m["type"] == "screen");
    if cfg!(target_os = "linux") {
        assert_eq!(watching(), 3, "the sessions, the screen and what is asked");
    }
    drop(stream);
    wait("nothing to be watched", || (watching() == 0).then_some(()));
}

#[test]
fn it_goes_on_through_a_hot_restart_of_the_daemon() {
    let s = Served::start("restart", &[]);
    let d = s.pair(&s.token());
    s.cli(&["new", "-d", "sh"]);
    let mut stream = s.stream(&d, &format!("?session={}", s.session("sh")));
    s.cli(&["send", "sh", "echo be''fore\n"]);
    stream.until_text("before");
    let new = s.daemon.dir.join("subline-terminald-new");
    subline_terminal_testkit::reinstall(&s.daemon.program, &new);
    let restarted = output(s.daemon.command(program("subline-terminal", "subline-terminal"), &["daemon", "restart"]).env("SUBLINE_TERMINALD", &new));
    assert!(restarted.status.success());
    s.cli(&["send", "sh", "echo af''ter\n"]);
    stream.until_text("after");
}

#[test]
fn what_it_starts_ends_with_it_and_one_is_served_at_a_time() {
    let mut s = Served::start("ends", &[]);
    assert_eq!(
        s.gateway(&["--listen", "127.0.0.1:0"]),
        (false, "subline-terminal: a page is served already: `subline-terminal serve pair` lets another device in\n".into())
    );
    let d = s.pair(&s.token());
    s.cli(&["run", "-d", "--name", "quiet", "--", "sleep", "60"]);
    let mut stream = s.stream(&d, &format!("?session={}", s.session("quiet")));
    stream.until("the screen", |m| m["type"] == "screen");
    // Killed, it cannot end them itself.
    s.child.kill().unwrap();
    s.child.wait().unwrap();
    let socket = s.daemon.socket().to_owned();
    s.cli(&["kill", "quiet"]);
    wait("its commands to end", || {
        let left = subline_terminal_testkit::processes_with("SUBLINE_TERMINAL_SOCKET", &socket);
        (left.iter().all(|&pid| pid == s.daemon.child.id() as i32)).then_some(())
    });
    assert!(!s.gateway(&["pair"]).0, "nothing to pair with");
}

/// An agent's hook that holds a request in session `of`: its connection and the request's number.
fn holds(s: &Served, of: u64, tool: &str, input: &Value, questions: Vec<Question>) -> (Client, u64) {
    let asked = Permission {
        session: SessionId(of),
        agent: "claude".into(),
        tool: tool.into(),
        input: input.to_string(),
        always: vec!["always allow Bash(make:*) (kept in session)".into()],
        questions,
        cwd: Some("/work/a\u{202e}b".into()),
    };
    let mut hook = s.daemon.client();
    hook.send(Request::Permission { asked, for_ms: 60_000, again: None });
    let id = hook.until("the request held", |n| match n {
        Notice::AskHeld { id } => Some(*id),
        _ => None,
    });
    (hook, id)
}

fn decided(hook: &mut Client) -> Option<Decision> {
    hook.until("the decision", |n| match n {
        Notice::Decided(d) => Some(d.clone()),
        _ => None,
    })
}

/// What the page of session `of` is told of request `id`.
fn asked(stream: &mut Stream, id: u64) -> Value {
    let told = stream.until("the request", |m| m["type"] == "asks" && m["new"].as_array().unwrap().iter().any(|a| a["id"] == id));
    told["new"].as_array().unwrap().iter().find(|a| a["id"] == id).unwrap().clone()
}

/// A server whose devices answer, two of them let in, and a session with its page on the first.
fn answering(name: &str) -> (Served, [Device; 2], u64, Stream) {
    let s = Served::start(name, &["--answer"]);
    let first = s.pair(&s.token());
    let link = s.gateway(&["pair", "--answer"]).1;
    let second = s.pair(link.split_once("#pair=").unwrap().1.split_whitespace().next().unwrap());
    s.cli(&["run", "-d", "--name", "agent", "--", "sleep", "60"]);
    let of = s.session("agent");
    let mut stream = s.stream(&first, &format!("?session={of}"));
    stream.until("the greeting", |m| m["type"] == "hello" && m["answer"] == true && m["input"] == false);
    (s, [first, second], of, stream)
}

#[test]
fn a_request_is_shown_whole_and_answered_once_whoever_is_first() {
    let (s, [a, b], of, mut stream) = answering("ask");
    let long = format!("make {}\u{202e} && rm -rf x", "y".repeat(100_000));
    let (mut hook, id) = holds(&s, of, "Bash", &json!({ "command": long }), Vec::new());
    let ask = asked(&mut stream, id);
    assert_eq!((&ask["tool"], &ask["fields"]), (&json!("Bash"), &json!([{ "name": "command", "text": long, "json": false }])));
    assert_eq!(ask["cwd"], "/work/a\u{202e}b", "the page writes out what is not seen");
    s.stream(&b, "").until("the list to say who asks", |m| m["type"] == "sessions" && m["changed"][0]["permissions"] == json!([id]));

    let answer = |device: &Device, body: Value| s.post("/api/answer", Some(device), &body);
    let changed = answer(&a, json!({ "id": id, "digest": "another", "answer": "allow" }));
    assert_eq!((changed.status, changed.json()), (409, json!({ "refused": "changed" })));
    let unfit = answer(&a, json!({ "id": id, "digest": ask["digest"], "answer": { "always": 2 } }));
    assert_eq!((unfit.status, unfit.json()["refused"].as_str()), (409, Some("terminal")));
    for wrong in [json!("later"), json!({ "always": -1 }), json!({ "deny": "a\u{1b}[2J" }), json!(null)] {
        assert_eq!(answer(&a, json!({ "id": id, "digest": ask["digest"], "answer": wrong })).status, 400, "{wrong}");
    }

    let allow = json!({ "id": id, "digest": ask["digest"], "answer": { "always": 1 } });
    let deny = json!({ "id": id, "digest": ask["digest"], "answer": { "deny": "no" } });
    // Both are on their way before either is answered.
    let both = [(&a, allow), (&b, deny)].map(|(device, body)| s.begin_post("/api/answer", Some(device), &body)).map(Answer::read);
    let mut ends = both.each_ref().map(|one| (one.status, one.json()["refused"].as_str().map(str::to_owned)));
    let won = if ends[0].0 == 200 { Decision::Always(0) } else { Decision::Deny("no".into()) };
    ends.sort();
    assert_eq!(ends, [(200, None), (409, Some("gone".into()))]);
    assert_eq!(decided(&mut hook), Some(won.clone()));
    let how = if won == Decision::Always(0) { "always" } else { "denied" };
    stream.until("how it ended", |m| m["type"] == "asks" && m["over"] == json!([{ "id": id, "how": how }]));
}

#[test]
fn a_question_is_answered_with_what_was_chosen_and_nothing_else() {
    let (s, [a, _], of, mut stream) = answering("question");
    let red = Choice { label: "Red".into(), description: "warm".into() };
    let question = |several| Question { text: "Which?".into(), header: "Colour".into(), options: vec![red.clone()], several, other: true };
    let (mut hook, id) = holds(&s, of, "AskUserQuestion", &json!({}), vec![question(false), question(true)]);
    let ask = asked(&mut stream, id);
    assert_eq!((&ask["questions"][0]["options"][0]["label"], &ask["questions"][1]["several"]), (&json!("Red"), &json!(true)));
    let answer = |what: Value| s.post("/api/answer", Some(&a), &json!({ "id": id, "digest": ask["digest"], "answer": what }));
    assert_eq!(answer(json!("allow")).status, 409);
    assert_eq!(answer(json!({ "choose": [[r#"["S","M"]"#], ["Red", "--other"]] })).status, 200);
    assert_eq!(decided(&mut hook), Some(Decision::Choose(vec![vec![r#"["S","M"]"#.into()], vec!["Red".into(), "--other".into()]])));
}

#[test]
fn answering_takes_a_device_that_may_and_is_still_let_in() {
    let (s, [a, b], of, _stream) = answering("may");
    assert!(s.gateway(&["pair", "--input"]).1.contains("served without --input"));
    let link = s.gateway(&["pair", "--read-only"]).1;
    let reads = s.pair(link.split_once("#pair=").unwrap().1.split_whitespace().next().unwrap());
    let (mut hook, id) = holds(&s, of, "Bash", &json!({ "command": "make" }), Vec::new());
    let mut stream = s.stream(&reads, &format!("?session={of}"));
    stream.until("the greeting", |m| m["type"] == "hello" && m["answer"] == false);
    let body = json!({ "id": id, "digest": asked(&mut stream, id)["digest"], "answer": "allow" });
    let refused = s.post("/api/answer", Some(&reads), &body);
    assert_eq!((refused.status, refused.json()["refused"].as_str()), (403, Some("answer")), "it sees the request all the same");
    assert_eq!(s.post("/api/answer", None, &body).status, 401);
    let devices = s.gateway(&["devices"]).1;
    assert!(devices.contains("1\ta browser\tanswers\t") && devices.contains("3\ta browser\treads\t"), "{devices}");
    assert!(s.gateway(&["revoke", "1"]).0);
    assert_eq!(s.post("/api/answer", Some(&a), &body).status, 401, "revoked");
    assert_eq!(s.listed("agent")["permissions"], json!([id]), "none of them answered it");
    assert_eq!(s.post("/api/answer", Some(&b), &body).status, 200);
    assert_eq!(decided(&mut hook), Some(Decision::Allow));
}

#[test]
fn a_device_revoked_while_its_answer_is_on_the_way_does_not_answer() {
    let (s, [a, _], of, mut stream) = answering("withdrawn");
    let (mut hook, id) = holds(&s, of, "Bash", &json!({ "command": "make" }), Vec::new());
    let body = json!({ "id": id, "digest": asked(&mut stream, id)["digest"], "answer": "allow" });
    // A daemon that stands still keeps the server at reading the request again.
    s.signal_daemon("-STOP");
    let sent = s.begin_post("/api/answer", Some(&a), &body);
    wait("the request being read again", || {
        let all = output(Command::new("ps").args(["-eo", "ppid=,args="])).stdout;
        let ours = s.child.id().to_string();
        String::from_utf8_lossy(&all).lines().any(|l| l.split_whitespace().next() == Some(&ours) && l.ends_with("permissions --json")).then_some(())
    });
    let revoked = s.gateway(&["revoke", "1"]).0;
    s.signal_daemon("-CONT");
    assert!(revoked);
    assert_eq!(Answer::read(sent).status, 401);
    assert_eq!(s.listed("agent")["permissions"], json!([id]), "it still waits");
    s.cli(&["answer", &id.to_string(), "deny"]);
    assert_eq!(decided(&mut hook), Some(Decision::Deny(String::new())));
}

#[test]
fn a_request_with_a_link_that_lets_a_device_in_is_not_allowed_unseen() {
    let (s, [a, _], of, mut stream) = answering("covered");
    let (mut hook, id) = holds(&s, of, "Bash", &json!({ "command": "echo x#pair=AbCdEfGh" }), Vec::new());
    let ask = asked(&mut stream, id);
    assert!(ask["covered"] == true && !ask.to_string().contains("AbCdEfGh"), "{ask}");
    let answer = |what: Value| s.post("/api/answer", Some(&a), &json!({ "id": id, "digest": ask["digest"], "answer": what }));
    assert_eq!(answer(json!("allow")).json()["refused"], "covered");
    assert_eq!(answer(json!({ "deny": "" })).status, 200);
    assert_eq!(decided(&mut hook), Some(Decision::Deny(String::new())));
}

/// A picture as a phone takes it, with a place in it.
fn taken_here() -> Vec<u8> {
    let xmp = b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta exif:GPSLatitude='37,33.99N'/>";
    [&b"\xff\xd8\xff\xe1"[..], &(xmp.len() as u16 + 2).to_be_bytes(), xmp, b"\xff\xda\0\x02drawn\xff\xd9"].concat()
}

/// `bytes` sent as file `name`, with these headers in place of the ones a page sends.
fn send_file(s: &Served, d: &Device, name: &str, bytes: &[u8], other: &[(&str, &str)]) -> Answer {
    let origin = s.origin();
    let mut headers = vec![
        ("Origin", origin.as_str()),
        ("Content-Type", "application/octet-stream"),
        ("Cookie", &d.cookie),
        ("X-Subline-Key", &d.key),
        ("X-Subline-Name", name),
    ];
    headers.retain(|(name, _)| !other.iter().any(|(o, _)| o == name));
    headers.extend(other.iter().filter(|(_, value)| !value.is_empty()));
    let mut head = format!("POST /api/file HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n", s.port);
    if !other.iter().any(|(name, _)| *name == "Content-Length") {
        head += &format!("Content-Length: {}\r\n", bytes.len());
    }
    for (name, value) in headers {
        head += &format!("{name}: {value}\r\n");
    }
    let mut stream = s.send(&format!("{head}\r\n"));
    // One that is refused may be cut off before all of it is sent.
    let _ = stream.write_all(bytes);
    Answer::read(stream)
}

#[test]
fn a_picture_is_kept_privately_without_its_place_and_its_path_is_pasted() {
    let folder = subline_terminal_testkit::Scratch::new("web-files");
    let s = Served::with("files", &["--input"], |c| c.env("TMPDIR", &*folder));
    let d = s.pair(&s.token());
    s.stream(&d, "").until("the greeting", |m| m["type"] == "hello" && m["file_limit"] == 100 << 20);
    let sent = send_file(&s, &d, "..%2F..%2F%ED%95%9C%20%24(id)%E2%80%AE'.jpg", &taken_here(), &[]);
    assert_eq!((sent.status, &sent.json()["place_removed"]), (200, &json!(true)), "{}", sent.body);
    let word = sent.json()["word"].as_str().unwrap().to_owned();
    assert!(word.starts_with(&format!("'{}/slt-upload-", folder.display())) && word.ends_with("/한 $(id)_'\\''.jpg'"), "{word}");
    let kept: Vec<PathBuf> = std::fs::read_dir(&*folder).unwrap().map(|e| e.unwrap().path()).collect();
    let [only] = kept.as_slice() else { panic!("{kept:?}") };
    let file = std::fs::read_dir(only).unwrap().next().unwrap().unwrap().path();
    assert_eq!(std::fs::read(&file).unwrap(), b"\xff\xd8\xff\xda\0\x02drawn\xff\xd9");
    let mode = |p: &Path| std::os::unix::fs::PermissionsExt::mode(&p.metadata().unwrap().permissions()) & 0o777;
    assert_eq!((mode(only), mode(&file)), (0o700, 0o600));

    // The word goes in as a paste where the program asked for them, and nothing sends it.
    s.cli(&["run", "-d", "--name", "agent", "--", "sh", "-c", "printf '\\033[?2004h'; stty -echo -icanon; echo ready; cat -v"]);
    s.shows("agent", "ready");
    let id = s.session("agent");
    let input = |body: Value| s.post("/api/input", Some(&d), &body).status;
    assert_eq!(input(json!({ "session": id, "text": "/tmp/a.jpg", "paste": true })), 200);
    s.shows("agent", "^[[200~/tmp/a.jpg^[[201~");
    for wrong in [json!({ "session": id, "text": "x", "paste": true, "enter": true }), json!({ "session": id, "key": "enter", "paste": true })] {
        assert_eq!(input(wrong), 400);
    }
    assert_eq!(send_file(&s, &d, "notes.txt", b"plain", &[]).json()["place_removed"], false);
}

#[test]
fn a_file_is_taken_only_whole_within_the_limit_and_from_a_device_that_types() {
    let folder = subline_terminal_testkit::Scratch::new("web-files-refused");
    let config = folder.join("config/subline-terminal");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::create_dir(folder.join("tmp")).unwrap();
    std::fs::write(config.join("config.toml"), "[remote]\nupload_limit = 1\n").unwrap();
    let s = Served::with("files-refused", &["--input", "--answer"], |c| c.env("TMPDIR", folder.join("tmp")).env("XDG_CONFIG_HOME", folder.join("config")));
    let d = s.pair(&s.token());
    let link = s.gateway(&["pair", "--answer"]).1;
    let answers = s.pair(link.split_once("#pair=").unwrap().1.split_whitespace().next().unwrap());
    assert_eq!(send_file(&s, &answers, "a", b"x", &[]).status, 403);
    let wrong = Device { key: "x".into(), ..d.clone() };
    assert_eq!(send_file(&s, &wrong, "a", b"x", &[]).status, 401);
    for (other, status) in [
        (("Origin", "http://evil.example"), 403),
        (("Origin", ""), 403),
        (("Content-Type", "text/plain"), 415),
        (("X-Subline-Name", ""), 400),
        (("X-Subline-Name", "%f"), 400),
        // Said to be larger than it may be, it is refused before it is sent.
        (("Content-Length", "1048577"), 413),
    ] {
        assert_eq!(send_file(&s, &d, "a", b"x", &[other]).status, status, "{other:?}");
    }
    // Without a length it is counted as it comes.
    let long = format!("100001\r\n{}\r\n0\r\n\r\n", "x".repeat(0x100001));
    assert_eq!(send_file(&s, &d, "a", long.as_bytes(), &[("Content-Length", ""), ("Transfer-Encoding", "chunked")]).status, 413);
    // Removed while it sends.
    let gone = s.pair(s.gateway(&["pair"]).1.split_once("#pair=").unwrap().1.split_whitespace().next().unwrap());
    let number = s.gateway(&["devices"]).1.lines().last().unwrap().split('\t').next().unwrap().to_owned();
    let head = format!(
        "POST /api/file HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\nOrigin: {}\r\nContent-Type: application/octet-stream\r\n\
         Cookie: {}\r\nX-Subline-Key: {}\r\nX-Subline-Name: a\r\nContent-Length: 4\r\nExpect: 100-continue\r\n\r\n",
        s.port,
        s.origin(),
        gone.cookie,
        gone.key
    );
    let mut stream = s.send(&head);
    // The server asks for the body once it let the device in.
    let mut asked = [0; 25];
    stream.read_exact(&mut asked).unwrap();
    assert_eq!(&asked, b"HTTP/1.1 100 Continue\r\n\r\n");
    stream.write_all(b"ab").unwrap();
    s.gateway(&["revoke", &number]);
    stream.write_all(b"cd").unwrap();
    assert_eq!(Answer::read(stream).status, 401);
    let damaged = send_file(&s, &d, "a.jpg", &taken_here()[..20], &[]);
    assert_eq!((damaged.status, damaged.json()["refused"].as_str()), (422, Some("damaged")));
    assert_eq!(std::fs::read_dir(folder.join("tmp")).unwrap().count(), 0, "nothing of them is kept");
}

/// A stand-in for `slc` in `folder`, first on the PATH the server is given.
fn with_slc(folder: &Path, script: &str) -> impl FnOnce(&mut Command) -> &mut Command {
    let slc = folder.join("slc");
    std::fs::write(&slc, format!("#!/bin/sh\ncd '{}'\n{script}\n", folder.display())).unwrap();
    std::fs::set_permissions(&slc, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", folder.display(), std::env::var("PATH").unwrap());
    move |c| c.env("PATH", path).env("SUBLINE_TERMINAL_ID", "7")
}

#[test]
fn work_starts_only_from_a_device_that_may_and_only_as_slc_lists_it() {
    let folder = subline_terminal_testkit::Scratch::new("web-work");
    let slc = with_slc(
        &folder,
        r##"case "$*" in
  'phone projects --json') echo '[{"id":"ab12","project":"shop","agent":"claude"}]' ;;
  'phone start ab12 --json --branch fix/cart') cat > told; echo "${SUBLINE_TERMINAL_ID-none}" > session; echo '{"session":12,"notes":["Setup command not run"]}' ;;
  *) echo "slc: no such project http://x/#pair=secret" >&2; exit 1 ;;
esac"##,
    );
    let s = Served::with("work", &["--input", "--start"], slc);
    let d = s.pair(&s.token());
    let link = s.gateway(&["pair", "--input"]).1;
    let types = s.pair(link.split_once("#pair=").unwrap().1.split_whitespace().next().unwrap());
    s.stream(&types, "").until("the greeting", |m| m["type"] == "hello" && m["start"] == false);
    s.stream(&d, "").until("the greeting", |m| m["type"] == "hello" && m["start"] == true);
    let work = json!({ "project": "ab12", "branch": "fix/cart", "text": "fix\n--it $(id)" });
    for path in ["/api/projects", "/api/start"] {
        let refused = s.post(path, Some(&types), &work);
        assert_eq!((refused.status, refused.json()["refused"].as_str()), (403, Some("start")));
        assert_eq!(s.post(path, None, &work).status, 401);
    }
    assert!(!folder.join("told").exists());

    assert_eq!(s.post("/api/projects", Some(&d), &json!({})).json()["projects"][0]["project"], "shop");
    let begun = s.post("/api/start", Some(&d), &work);
    assert_eq!((begun.status, begun.json()), (200, json!({ "session": 12, "notes": ["Setup command not run"] })));
    assert_eq!(std::fs::read_to_string(folder.join("told")).unwrap(), "fix\n--it $(id)");
    assert_eq!(std::fs::read_to_string(folder.join("session")).unwrap(), "none\n", "it is no command of the session `serve` runs in");
    s.until("Device 1 started an agent in session 12");

    for (wrong, status) in [
        (json!({ "project": "--help", "text": "x" }), 400),
        (json!({ "project": "ab12", "text": " " }), 400),
        (json!({ "project": "ab12", "text": "a\u{1b}b" }), 400),
        (json!({ "project": "ab12", "text": "x", "branch": "--force" }), 400),
        (json!({ "project": "ab12", "text": "x", "branch": "a b" }), 400),
        (json!({ "project": "ab12", "text": "x", "agent": "sh" }), 400),
        (json!({ "project": "zz", "text": "x" }), 409),
    ] {
        let refused = s.post("/api/start", Some(&d), &wrong);
        assert_eq!(refused.status, status, "{wrong}");
        assert!(!refused.body.contains("secret") && !refused.body.contains("slc: "), "{}", refused.body);
    }
    s.gateway(&["revoke", "1"]);
    assert_eq!(s.post("/api/start", Some(&d), &work).status, 401);
}

#[test]
fn without_slc_the_page_says_what_is_missing() {
    let folder = subline_terminal_testkit::Scratch::new("web-no-slc");
    let s = Served::with("no-slc", &["--start"], |c| c.env("PATH", &*folder));
    let d = s.pair(&s.token());
    s.until("Nothing can be started from a phone yet: slc");
    let refused = s.post("/api/projects", Some(&d), &json!({}));
    assert_eq!((refused.status, refused.json()["refused"].as_str()), (409, Some("slc")));
}
