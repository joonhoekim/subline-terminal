//! A headless browser for one preview. DevTools messages travel on inherited
//! descriptors, never a listening port. Chrome's sandbox stays enabled.

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use smithay_client_toolkit::reexports::calloop::channel;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::Shutdown,
    os::{
        fd::AsRawFd,
        unix::{net::UnixStream, process::CommandExt},
    },
    process::{Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};
use subline_terminal::web::{Page, grab::Ask};

use super::picker::{self, Found, Picker};

pub enum Update {
    Frame(image::RgbaImage),
    Address(String),
    Loading(bool),
    /// What the page has where the user picks.
    Found(Found),
}

/// A method, its parameters, and the id its reply is awaited by, when it is.
pub type Request = (&'static str, Value, Option<u32>);

pub struct Browser {
    pipe: UnixStream,
    input: mpsc::SyncSender<Option<Request>>,
    asks: mpsc::Sender<Option<Ask>>,
    viewport: Arc<Mutex<(u32, u32)>>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.pipe.shutdown(Shutdown::Both);
    }
}

impl Browser {
    pub fn start(page: Page, size: (u32, u32), updates: channel::SyncSender<Update>) -> io::Result<Self> {
        let (pipe, child) = UnixStream::pair()?;
        let (input, commands) = mpsc::sync_channel(256);
        let (asks, asked) = mpsc::channel();
        let ends = asks.clone();
        let socket = pipe.try_clone()?;
        let events = input.clone();
        let viewport = Arc::new(Mutex::new(size));
        let requested = viewport.clone();
        let worker = thread::Builder::new().spawn(move || {
            let Ok(profile) = tempfile::tempdir() else { return };
            let mut profile_arg = std::ffi::OsString::from("--user-data-dir=");
            profile_arg.push(profile.path());
            let fd = child.as_raw_fd();
            let browser = ["chromium", "chromium-browser", "google-chrome", "google-chrome-stable"].into_iter().find_map(|name| {
                let mut cmd = Command::new(name);
                cmd.stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .args(["--headless", "--remote-debugging-pipe", "--disable-background-networking", "--no-first-run", "--no-default-browser-check"])
                    .arg(&profile_arg)
                    .arg("about:blank");
                // Safety: the socket lives through spawn and the child only calls dup2 and reads errno.
                unsafe {
                    cmd.pre_exec(move || {
                        let (first, second) = if fd == 3 { (4, 3) } else { (3, 4) };
                        if libc::dup2(fd, first) < 0 || libc::dup2(first, second) < 0 {
                            return Err(io::Error::last_os_error());
                        }
                        Ok(())
                    });
                }
                cmd.spawn().ok()
            });
            drop(child);
            let Some(mut browser) = browser else { return };
            if let Err(error) = run(&socket, page, requested, commands, events, updates, asked) {
                subline_terminal_core::window::error(&format!("web viewer: {error}"));
            }
            let _ = ends.send(None);
            let _ = socket.shutdown(Shutdown::Both);
            for _ in 0..20 {
                if matches!(browser.try_wait(), Ok(Some(_))) {
                    return;
                }
                thread::sleep(Duration::from_millis(50));
            }
            let _ = browser.kill();
            let _ = browser.wait();
        })?;
        Ok(Self { pipe, input, asks, viewport, worker: Some(worker) })
    }

    /// On process exit, allow the worker to reap Chrome and remove the temporary profile.
    pub fn finish(mut self) {
        let _ = self.pipe.shutdown(Shutdown::Both);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }

    pub fn send(&self, method: &'static str, params: Value) {
        let _ = self.input.try_send(Some((method, params, None)));
    }

    /// Asks for the element at a point. The answer is an [`Update::Found`].
    pub fn ask(&self, ask: Ask) {
        let _ = self.asks.send(Some(ask));
    }

    /// The writer checks the latest size on every wake, even when input fills the queue.
    pub fn resize(&self, size: (u32, u32)) {
        *self.viewport.lock().unwrap() = size;
        let _ = self.input.try_send(None);
    }
}

fn metrics((width, height): (u32, u32)) -> Value {
    json!({"width":width, "height":height, "deviceScaleFactor":1, "mobile":false})
}

fn screencast() -> Value {
    json!({"format":"jpeg","quality":92})
}

fn send(mut socket: &UnixStream, id: u32, session: Option<&str>, method: &str, params: Value) -> io::Result<()> {
    let mut message = json!({"id":id,"method":method,"params":params});
    if let Some(session) = session {
        message["sessionId"] = session.into();
    }
    let mut bytes = serde_json::to_vec(&message)?;
    bytes.push(0);
    socket.write_all(&bytes)
}

fn receive(reader: &mut impl BufRead) -> io::Result<Value> {
    let mut bytes = Vec::new();
    reader.take(32 * 1024 * 1024).read_until(0, &mut bytes)?;
    if bytes.pop() != Some(0) {
        return Err(io::Error::other("incomplete browser message"));
    }
    Ok(serde_json::from_slice(&bytes)?)
}

fn reply(reader: &mut impl BufRead, id: u32) -> io::Result<Value> {
    loop {
        let mut message = receive(reader)?;
        if message["id"] == id {
            return message.get_mut("result").map(Value::take).ok_or_else(|| io::Error::other(format!("browser setup failed {id}")));
        }
    }
}

/// Restart the screencast after a resize. A static page can otherwise keep the
/// last frame at its old size until the next input changes the page.
fn write_commands(
    socket: &UnixStream,
    session: &str,
    commands: mpsc::Receiver<Option<Request>>,
    viewport: &Mutex<(u32, u32)>,
    mut size: (u32, u32),
) -> io::Result<()> {
    let mut id = 13u32;
    let mut issue = |method, params, awaited: Option<u32>| {
        let result = send(socket, awaited.unwrap_or(id), Some(session), method, params);
        id = (id + 1) % picker::FIRST_ID;
        result
    };
    for command in commands {
        let next = *viewport.lock().unwrap();
        if size != next {
            issue("Page.stopScreencast", json!({}), None)?;
            issue("Emulation.setDeviceMetricsOverride", metrics(next), None)?;
            issue("Page.startScreencast", screencast(), None)?;
            size = next;
        }
        if let Some((method, params, id)) = command {
            issue(method, params, id)?;
        }
    }
    Ok(())
}

fn run(
    socket: &UnixStream,
    page: Page,
    viewport: Arc<Mutex<(u32, u32)>>,
    commands: mpsc::Receiver<Option<Request>>,
    events: mpsc::SyncSender<Option<Request>>,
    updates: channel::SyncSender<Update>,
    asks: mpsc::Receiver<Option<Ask>>,
) -> io::Result<()> {
    let mut reader = BufReader::new(socket);
    send(socket, 1, None, "Target.createTarget", json!({"url":"about:blank"}))?;
    let target = reply(&mut reader, 1)?["targetId"].take();
    send(socket, 2, None, "Target.attachToTarget", json!({"targetId":target,"flatten":true}))?;
    let result = reply(&mut reader, 2)?;
    let session = result["sessionId"].as_str().ok_or_else(|| io::Error::other("missing browser session"))?;
    send(socket, 3, None, "Browser.setDownloadBehavior", json!({"behavior":"deny"}))?;
    let size = *viewport.lock().unwrap();
    send(socket, 4, Some(session), "Emulation.setDeviceMetricsOverride", metrics(size))?;
    reply(&mut reader, 4)?;
    send(socket, 5, Some(session), "Page.enable", json!({}))?;
    let html = match &page {
        Page::Address(_) => None,
        Page::Snapshot(path) => Some(std::fs::read_to_string(path)?),
        Page::Question(_) => {
            send(socket, 10, Some(session), "Runtime.enable", json!({}))?;
            reply(&mut reader, 10)?;
            send(socket, 9, Some(session), "Runtime.addBinding", json!({"name":"sltRespond"}))?;
            reply(&mut reader, 9)?;
            // A sandboxed child frame needs a site for its parent. Serve a
            // synthetic origin on the private pipe before navigating to it.
            send(socket, 12, Some(session), "Fetch.enable", json!({"patterns":[{"urlPattern":"*"}]}))?;
            reply(&mut reader, 12)?;
            None
        }
    };
    if let Some(html) = html {
        send(socket, 6, Some(session), "Page.setDocumentContent", json!({"frameId":target,"html":html}))?;
        reply(&mut reader, 6)?;
    }
    send(socket, 7, Some(session), "Page.startScreencast", screencast())?;
    const REVIEW: &str = "https://review.invalid/";
    if matches!(&page, Page::Question(_)) {
        send(socket, 8, Some(session), "Page.navigate", json!({"url":REVIEW}))?;
    } else if let Page::Address(url) = &page {
        send(socket, 8, Some(session), "Page.navigate", json!({"url":url}))?;
    }

    let writer = socket.try_clone()?;
    let session = session.to_owned();
    let requested = viewport.clone();
    thread::Builder::new().spawn(move || {
        let _ = write_commands(&writer, &session, commands, &requested, size);
        let _ = writer.shutdown(Shutdown::Both);
    })?;

    // A question's answer goes to the command that asks. Nothing of it is picked.
    let (replies, awaited) = mpsc::channel();
    if !matches!(&page, Page::Question(_)) {
        let picker = Picker { calls: events.clone(), replies: awaited, frame: target.clone(), world: None, id: picker::FIRST_ID };
        let updates = updates.clone();
        thread::Builder::new().spawn(move || picker.serve(asks, updates))?;
    }

    let enqueue = |(method, params)| events.send(Some((method, params, None))).map_err(|_| io::Error::other("closed"));
    loop {
        let message = receive(&mut reader)?;
        if message["id"].as_u64().is_some_and(|id| id > picker::FIRST_ID.into()) {
            let _ = replies.send(message);
            continue;
        }
        let params = &message["params"];
        match message["method"].as_str() {
            Some("Fetch.requestPaused") => {
                let id = &params["requestId"];
                let response = if let Page::Question(question) = &page
                    && params["request"]["url"] == REVIEW
                    && params["frameId"] == target
                {
                    (
                        "Fetch.fulfillRequest",
                        json!({"requestId":id,"responseCode":200,"responseHeaders":[{"name":"Content-Type","value":"text/html; charset=utf-8"}],"body":STANDARD.encode(question.html())}),
                    )
                } else {
                    ("Fetch.failRequest", json!({"requestId":id,"errorReason":"BlockedByClient"}))
                };
                enqueue(response)?;
            }
            Some("Runtime.bindingCalled") if params["name"] == "sltRespond" => {
                if let Page::Question(question) = &page
                    && params["payload"].as_str().is_some_and(|s| question.submit(s))
                {
                    enqueue(("Runtime.evaluate", json!({"expression":"window.sltComplete(true)"})))?;
                }
            }
            Some("Page.screencastFrame") => {
                let bytes = STANDARD.decode(params["data"].as_str().unwrap_or_default()).map_err(io::Error::other)?;
                let frame = image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg).map_err(io::Error::other)?.into_rgba8();
                if frame.dimensions() == *viewport.lock().unwrap() {
                    updates.send(Update::Frame(frame)).map_err(|_| io::Error::other("closed"))?;
                }
                enqueue(("Page.screencastFrameAck", json!({"sessionId":params["sessionId"]})))?;
            }
            Some(kind @ ("Page.frameStartedLoading" | "Page.frameStoppedLoading")) if params["frameId"] == target => {
                updates.send(Update::Loading(kind == "Page.frameStartedLoading")).map_err(|_| io::Error::other("closed"))?;
            }
            Some("Page.frameNavigated") if params["frame"]["parentId"].is_null() && !matches!(&page, Page::Question(_)) => {
                if let Some(url) = params["frame"]["url"].as_str().filter(|u| u.starts_with("https://") || u.starts_with("http://")) {
                    updates.send(Update::Address(url.chars().take(512).collect())).map_err(|_| io::Error::other("closed"))?;
                }
            }
            Some("Page.javascriptDialogOpening") => {
                enqueue(("Page.handleJavaScriptDialog", json!({"accept":false})))?;
            }
            Some("Target.detachedFromTarget" | "Inspector.targetCrashed") => return Ok(()),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_input_queue_keeps_the_last_resize() {
        let (pipe, peer) = UnixStream::pair().unwrap();
        pipe.set_write_timeout(Some(Duration::from_secs(1))).unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let (input, commands) = mpsc::sync_channel(1);
        let size = (320, 240);
        let viewport = Arc::new(Mutex::new(size));
        let browser = Browser { pipe: UnixStream::pair().unwrap().0, viewport: viewport.clone(), input, asks: mpsc::channel().0, worker: None };
        browser.resize((480, 320));
        browser.resize((640, 480));
        drop(browser);
        write_commands(&pipe, "preview", commands, &viewport, size).unwrap();
        let mut reader = BufReader::new(peer);
        assert_eq!(receive(&mut reader).unwrap()["method"], "Page.stopScreencast");
        let resize = receive(&mut reader).unwrap();
        assert_eq!(resize["method"], "Emulation.setDeviceMetricsOverride");
        assert_eq!(resize["params"], metrics((640, 480)));
        assert_eq!(receive(&mut reader).unwrap()["method"], "Page.startScreencast");
    }

    /// A real browser, no window or network. Resizing a static page supplies a
    /// fresh frame without waiting for the click that changes its colour.
    #[test]
    #[ignore = "requires Chromium or Google Chrome on PATH"]
    fn browser_click() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        write!(file, r#"<body style="background:red" onclick="document.body.style.background='blue'"></body>"#).unwrap();
        let (updates, frames) = channel::sync_channel(1);
        let browser = Browser::start(Page::Snapshot(file.path().into()), (320, 240), updates).unwrap();
        let wait = |channel: usize, size: (u32, u32)| {
            let start = std::time::Instant::now();
            loop {
                assert!(start.elapsed() < Duration::from_secs(10), "no frame with channel {channel} at {size:?}");
                match frames.try_recv() {
                    Ok(Update::Frame(image)) if image.dimensions() == size => {
                        let pixel = image.get_pixel(50, 50);
                        if pixel[channel] > 200 && pixel[2 - channel] < 30 {
                            break;
                        }
                    }
                    Err(mpsc::TryRecvError::Disconnected) => panic!("browser stopped"),
                    _ => thread::sleep(Duration::from_millis(10)),
                }
            }
        };
        wait(0, (320, 240));
        browser.resize((601, 315));
        wait(0, (601, 315));
        for height in (240..315).rev() {
            browser.resize((320, height));
        }
        wait(0, (320, 240));
        for (kind, buttons) in [("mousePressed", 1), ("mouseReleased", 0)] {
            browser.send("Input.dispatchMouseEvent", json!({"type":kind,"button":"left","buttons":buttons,"x":50,"y":50,"clickCount":1}));
        }
        wait(2, (320, 240));
        drop(frames);
        browser.finish();
    }

    #[test]
    fn replies_skip_events_and_stop_at_the_next_message() {
        let mut input = &b"{\"method\":\"Page.frameNavigated\"}\0{\"id\":2,\"result\":{\"a\":1}}\0{\"id\":3,\"error\":{}}\0truncated"[..];
        assert_eq!(reply(&mut input, 2).unwrap(), json!({"a":1}));
        assert!(reply(&mut input, 3).is_err());
        assert!(receive(&mut input).is_err());
    }
}
