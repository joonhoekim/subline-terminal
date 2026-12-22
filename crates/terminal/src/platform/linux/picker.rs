//! The browser's side of picking an element: answers the window's asks on a thread of its own,
//! with DevTools calls on the preview's pipe. The script runs in an isolated world. What only
//! the page's own world has (a library's record of where an element was written) is read as
//! properties, which runs none of the page's code.

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use smithay_client_toolkit::reexports::calloop::channel;
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};
use subline_terminal::web::grab::{self, Aim, Ask, Picked};

use super::chromium::{Request, Update};

/// The ids of the calls made here start above those of the preview's own.
pub const FIRST_ID: u32 = 1 << 30;
/// How long a page may keep one call waiting.
const WITHIN: Duration = Duration::from_secs(3);
/// The longest side of an element's picture, pixels.
const SIDE: f64 = 2048.;

pub enum Found {
    Aimed(Option<Aim>),
    /// The element at the point asked for.
    Picked((f64, f64), Box<Picked>),
    Missed((f64, f64)),
}

pub struct Picker {
    pub calls: mpsc::SyncSender<Option<Request>>,
    pub replies: mpsc::Receiver<Value>,
    /// The page's main frame.
    pub frame: Value,
    pub world: Option<i64>,
    pub id: u32,
}

impl Picker {
    /// Until None is asked: the browser is gone, and the window hears of it only once nothing
    /// holds `updates` any more.
    pub fn serve(mut self, asks: mpsc::Receiver<Option<Ask>>, updates: channel::SyncSender<Update>) {
        while let Ok(Some(mut ask)) = asks.recv() {
            // Only the pointer's latest place matters, but no pick is passed over.
            while matches!(ask, Ask::Aim(..))
                && let Ok(next) = asks.try_recv()
            {
                let Some(next) = next else { return };
                ask = next;
            }
            let found = match ask {
                Ask::Aim(..) => Found::Aimed(self.text(ask).as_deref().and_then(Aim::read)),
                Ask::Pick(x, y) => self.pick(ask).map_or(Found::Missed((x, y)), |picked| Found::Picked((x, y), Box::new(picked))),
                _ => {
                    self.text(Ask::Off);
                    continue;
                }
            };
            if updates.send(Update::Found(found)).is_err() {
                return;
            }
        }
    }

    fn call(&mut self, method: &'static str, params: Value) -> Option<Value> {
        self.id += 1;
        self.calls.send(Some((method, params, Some(self.id)))).ok()?;
        let end = Instant::now() + WITHIN;
        loop {
            let mut message = self.replies.recv_timeout(end.saturating_duration_since(Instant::now())).ok()?;
            if message["id"] == self.id {
                return message.get_mut("result").map(Value::take);
            }
        }
    }

    /// The script's answer. A page navigated since has another world, made anew.
    fn evaluate(&mut self, ask: Ask) -> Option<Value> {
        for _ in 0..2 {
            let world = match self.world {
                Some(world) => world,
                None => self.call("Page.createIsolatedWorld", json!({"frameId":self.frame,"worldName":"subline-terminal"}))?["executionContextId"].as_i64()?,
            };
            self.world = Some(world);
            let params = json!({
                "expression":ask.script(),"contextId":world,"returnByValue":ask != Ask::Element,"timeout":1000,"objectGroup":"pick"
            });
            if let Some(mut answer) = self.call("Runtime.evaluate", params) {
                return answer["exceptionDetails"].is_null().then(|| answer["result"].take());
            }
            self.world = None;
        }
        None
    }

    fn text(&mut self, ask: Ask) -> Option<String> {
        self.evaluate(ask)?["value"].as_str().map(str::to_owned)
    }

    fn pick(&mut self, ask: Ask) -> Option<Picked> {
        let mut picked = Picked::read(&self.text(ask)?)?;
        if !picked.has_source()
            && let Some(at) = self.source()
        {
            picked.set_source(at);
        }
        let _ = self.calls.send(Some(("Runtime.releaseObjectGroup", json!({"objectGroup":"pick"}), None)));
        let pictured = (0..2).any(|_| self.picture(&mut picked).is_some());
        if !pictured {
            picked.no_picture();
        }
        Some(picked)
    }

    /// What shows of the element, when it did not move while it was taken.
    fn picture(&mut self, picked: &mut Picked) -> Option<()> {
        let before = Aim::read(&self.text(Ask::Place)?)?;
        let scroll = self.call("Page.getLayoutMetrics", json!({}))?["cssVisualViewport"].take();
        let [x, y, width, height] = before.seen;
        let scale = (SIDE / width.max(height)).clamp(0.1, 2.);
        let clip = json!({
            "x":x + scroll["pageX"].as_f64()?,"y":y + scroll["pageY"].as_f64()?,"width":width,"height":height,"scale":scale
        });
        let shot = self.call("Page.captureScreenshot", json!({"format":"png","clip":clip}))?;
        let png = STANDARD.decode(shot["data"].as_str()?).ok()?;
        let after = Aim::read(&self.text(Ask::Place)?)?;
        (before.seen == after.seen).then_some(())?;
        picked.set_picture(&png).ok()
    }

    /// Where a development build says the element was written.
    fn source(&mut self) -> Option<String> {
        let held = self.evaluate(Ask::Element)?;
        let node = self.call("DOM.describeNode", json!({"objectId":held["objectId"]}))?;
        let own = self.call("DOM.resolveNode", json!({"backendNodeId":node["node"]["backendNodeId"],"objectGroup":"pick"}))?;
        let element = self.properties(&own["object"])?;
        if let Some(meta) = property(&element, "__svelte_meta") {
            let meta = self.properties(meta)?;
            let at = self.properties(property(&meta, "loc")?)?;
            return place(&at, ["file", "line", "column"], 0);
        }
        if let Some(component) = property(&element, "__vueParentComponent") {
            let component = self.properties(component)?;
            let kind = self.properties(property(&component, "type")?)?;
            return place(&kind, ["__file", "", ""], 0);
        }
        let mut fiber = element.iter().find(|p| {
            let name = p["name"].as_str().unwrap_or_default();
            name.starts_with("__reactFiber$") || name.starts_with("__reactInternalInstance$")
        })?["value"]
            .clone();
        for steps in 0..8 {
            let at = self.properties(&fiber)?;
            if let Some(source) = property(&at, "_debugSource") {
                let source = self.properties(source)?;
                return place(&source, ["fileName", "lineNumber", "columnNumber"], steps);
            }
            let stack = property(&at, "_debugStack").and_then(|stack| stack["description"].as_str());
            if let Some(found) = stack.and_then(|stack| grab::served(stack, steps)) {
                return Some(found);
            }
            fiber = property(&at, "return")?.clone();
        }
        None
    }

    fn properties(&mut self, object: &Value) -> Option<Vec<Value>> {
        let id = object["objectId"].as_str()?;
        match self.call("Runtime.getProperties", json!({"objectId":id,"ownProperties":true}))?["result"].take() {
            Value::Array(properties) => Some(properties),
            _ => None,
        }
    }
}

/// A property that is an object. One behind a getter has no value here, and stays unread.
fn property<'a>(properties: &'a [Value], name: &str) -> Option<&'a Value> {
    properties.iter().find(|p| p["name"] == name).map(|p| &p["value"]).filter(|value| value["objectId"].is_string())
}

fn place(properties: &[Value], [file, line, column]: [&str; 3], steps: u64) -> Option<String> {
    let value = |name: &str| properties.iter().find(|p| p["name"] == name).map(|p| &p["value"]["value"]);
    let mut at = value(file)?.as_str()?.to_owned();
    for name in [line, column] {
        match value(name).and_then(Value::as_u64) {
            Some(n) => at.push_str(&format!(":{n}")),
            None => break,
        }
    }
    Some(grab::source(&at, steps))
}

/// A real browser on pages of a local server, without a window.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::linux::chromium::Browser;
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        thread,
    };
    use subline_terminal::web::Page;

    /// A strict policy: no script of the page's own but by its nonce, no style but inline.
    const POLICY: &str = "default-src 'none'; script-src 'nonce-a'; style-src 'unsafe-inline'; frame-src 'self'; require-trusted-types-for 'script'";

    struct Rig {
        browser: Browser,
        updates: channel::Channel<Update>,
        url: String,
    }

    impl Rig {
        fn open(pages: &'static [(&'static str, &'static str)]) -> Self {
            let server = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/", server.local_addr().unwrap());
            thread::spawn(move || {
                for stream in server.incoming() {
                    let Ok(mut stream) = stream else { return };
                    // A browser also opens connections it asks nothing on yet.
                    thread::spawn(move || {
                        let mut asked = String::new();
                        let _ = BufReader::new(&stream).read_line(&mut asked);
                        let path = asked.split(' ').nth(1).unwrap_or("/").split('?').next().unwrap_or("/");
                        let body = pages.iter().find(|(name, _)| *name == path).map_or("", |(_, body)| body);
                        let _ = write!(
                            stream,
                            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Security-Policy: {POLICY}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                    });
                }
            });
            let (sender, updates) = channel::sync_channel(1);
            let browser = Browser::start(Page::Address(format!("{url}?tab=1&token=hush")), (600, 400), sender).unwrap();
            Self { browser, updates, url }
        }

        fn found(&self) -> Found {
            let start = Instant::now();
            loop {
                assert!(start.elapsed() < Duration::from_secs(10), "no answer");
                match self.updates.try_recv() {
                    Ok(Update::Found(found)) => return found,
                    Err(mpsc::TryRecvError::Disconnected) => panic!("browser stopped"),
                    Err(_) => thread::sleep(Duration::from_millis(5)),
                    Ok(_) => {}
                }
            }
        }

        /// Asks for the element at the point until it is `label`.
        fn aim(&self, at: (f64, f64), label: &str) -> Aim {
            let start = Instant::now();
            loop {
                self.browser.ask(Ask::Aim(at.0, at.1));
                match self.found() {
                    Found::Aimed(Some(aim)) if aim.label.starts_with(label) => return aim,
                    Found::Aimed(aim) => assert!(start.elapsed() < Duration::from_secs(10), "{aim:?} is not {label}"),
                    _ => panic!("not asked"),
                }
                thread::sleep(Duration::from_millis(10));
            }
        }

        fn pick(&self, at: (f64, f64)) -> String {
            self.browser.ask(Ask::Pick(at.0, at.1));
            match self.found() {
                Found::Picked(_, picked) => {
                    let text = picked.text("", false);
                    let (_, path) = text.rsplit_once("picture: ").unwrap();
                    let size = image::open(path).unwrap_or_else(|e| panic!("{path}: {e}")).into_rgba8();
                    let centre = size.get_pixel(size.width() / 2, size.height() - 6).0;
                    format!("{text}\npixels: {}x{} {centre:?}", size.width(), size.height())
                }
                _ => panic!("not picked"),
            }
        }

        fn end(self) {
            drop(self.updates);
            self.browser.finish();
        }
    }

    fn has(text: &str, parts: &[&str]) {
        for part in parts {
            assert!(text.contains(part), "no {part:?} in\n{text}");
        }
    }

    #[test]
    #[ignore = "requires Chromium or Google Chrome on PATH"]
    fn browser_pick_describes_an_element_under_a_strict_policy() {
        const PAGE: &str = r#"<!doctype html><title>Set
tings</title><style>body{margin:0;height:3000px}form{margin:40px}button{width:120px;height:40px;background:rgb(200,10,10);border:0;color:#fff}</style>
<form id="profile"><input name="attributes"><input name="firstElementChild" type="password" value="hunter2"><br>
<button class="save css-1a2b3c4" type="button" onclick="x()" data-api-key="k1" data-inspector-relative-path="src/Save.tsx" data-inspector-line="7">Save  changes</button><button class="save" type="button">Other</button></form>
<script nonce="a">addEventListener('click',()=>document.title='clicked');addEventListener('mousemove',()=>document.title='moved');scrollTo(0,20)</script>"#;
        let rig = Rig::open(&[("/", PAGE)]);
        let aim = rig.aim((60., 60.), "button.save 120×40");
        assert_eq!((aim.seen[2], aim.seen[3]), (120., 40.));
        let text = rig.pick((60., 60.));
        has(
            &text,
            &[
                &format!("page: {}?tab=1&token=… (Set tings)", rig.url),
                "selector: #profile > button.save:nth-of-type(1)\n",
                "<button class=\"save css-1a2b3c4\" type=\"button\" data-api-key=\"…\"",
                ">Save changes</button>",
                "box: 120×40 at 40,",
                "in a 600×400 viewport scrolled to 0,20",
                "background-color: rgb(200, 10, 10)",
                "source: src/Save.tsx:7\n",
                "pixels: 240x80 [200, 10, 10, 255]",
            ],
        );
        assert!(!text.contains("onclick") && !text.contains("k1"), "{text}");
        // A form whose inputs shadow its own properties, holding a password.
        rig.aim((500., 30.), "form#profile");
        let form = rig.pick((500., 30.));
        has(&form, &["selector: #profile\n", "<form id=\"profile\">Save changes Other</form>"]);
        rig.end();
    }

    #[test]
    #[ignore = "requires Chromium or Google Chrome on PATH"]
    fn browser_pick_reaches_into_shadow_roots_and_frames() {
        const PAGE: &str = r#"<!doctype html><style>body{margin:0}iframe{position:absolute;left:100px;top:100px;width:200px;height:200px;border:10px solid;padding:5px;transform:scale(.5);transform-origin:0 0}</style>
<x-card id="card" style="display:block;width:200px;height:50px"></x-card><iframe id="inner" src="/inner"></iframe>
<script nonce="a">const root=document.querySelector('x-card').attachShadow({mode:'open'});const b=document.createElement('button');b.className='go';b.textContent='In shadow';b.style.cssText='width:100px;height:30px';root.append(b)</script>"#;
        const INNER: &str = r#"<!doctype html><title>Inner</title><style>body{margin:0}button{width:100px;height:60px;margin:20px;background:rgb(10,200,10);border:0}</style><button name="in">Framed</button>"#;
        let rig = Rig::open(&[("/", PAGE), ("/inner", INNER)]);
        rig.aim((20., 10.), "button.go 100×30");
        has(&rig.pick((20., 10.)), &["selector: #card >>> (shadow root) button.go\n", ">In shadow</button>"]);
        // Half size: 100 + (10 + 5 + 20) / 2, and 50 by 30 of the viewport.
        let aim = rig.aim((130., 130.), "button 100×60");
        assert_eq!(aim.seen, [117.5, 117.5, 50., 30.]);
        let text = rig.pick((130., 130.));
        has(&text, &[&format!("frame: {}inner\n", rig.url), "selector: #inner >>> (frame) button[name=\"in\"]\n", "pixels: 100x60 [10, 200, 10, 255]"]);
        rig.end();
    }

    #[test]
    #[ignore = "requires Chromium or Google Chrome on PATH"]
    fn browser_pick_reads_a_development_builds_source_without_running_the_page() {
        const PAGE: &str = r#"<!doctype html><style>body{margin:0}b{display:block;height:40px}</style><b id="old">a</b><b id="new">b</b><b id="trap">c</b>
<script nonce="a">
old.__reactFiber$x={return:{_debugSource:{fileName:'/app/src/Old.jsx',lineNumber:12,columnNumber:5}}};
const e=new Error('react-stack-top-frame');e.stack='Error: react-stack-top-frame\n    at Card (http://localhost:5173/src/Card.tsx?t=1:20:11)';
document.getElementById('new').__reactFiber$x={_debugStack:e};
Object.defineProperty(trap,'__reactFiber$x',{enumerable:true,get(){document.title='ran';while(true);}});
</script>"#;
        let rig = Rig::open(&[("/", PAGE)]);
        rig.aim((10., 10.), "b#old");
        has(&rig.pick((10., 10.)), &["source: /app/src/Old.jsx:12:5 (nearest known, 1 up)\n"]);
        has(&rig.pick((10., 50.)), &["<b id=\"new\">", "source: src/Card.tsx:20:11 (line of the served module)\n"]);
        let trap = rig.pick((10., 90.));
        assert!(trap.contains("<b id=\"trap\">") && !trap.contains("source:") && !trap.contains("ran"), "{trap}");
        rig.end();
    }

    #[test]
    #[ignore = "requires Chromium or Google Chrome on PATH"]
    fn browser_pick_goes_on_after_the_page_moves_to_another_site() {
        const PAGE: &str = r#"<!doctype html><style>body{margin:0}</style><b id="first" style="display:block;height:40px">a</b>
<script nonce="a">setTimeout(()=>{location.href=location.href.replace('127.0.0.1','localhost').replace(/\?.*/,'')+'next'},1500)</script>"#;
        const NEXT: &str = r#"<!doctype html><style>body{margin:0}</style><b id="second" style="display:block;height:40px">b</b>"#;
        let rig = Rig::open(&[("/", PAGE), ("/next", NEXT)]);
        rig.aim((10., 10.), "b#first");
        rig.aim((10., 10.), "b#second");
        has(&rig.pick((10., 10.)), &["page: http://localhost:", "/next\n", "<b id=\"second\""]);
        rig.end();
    }

    #[test]
    #[ignore = "requires Chromium or Google Chrome on PATH"]
    fn browser_pick_runs_no_trap_and_no_accessor_of_the_page() {
        const PAGE: &str = r#"<!doctype html><title>quiet</title><style>body{margin:0}b{display:block;height:40px}</style><b id="a">a</b><b id="b">b</b><b id="c">c</b>
<iframe name="CSS" hidden></iframe><img name="title"><form name="querySelectorAll"></form>
<script nonce="a">
const ran=()=>{document.title='ran'};
const trap=new Proxy({},{get:ran,ownKeys(){ran();return []},getOwnPropertyDescriptor:ran,getPrototypeOf(){ran();return null}});
document.getElementById('a').__reactFiber$x=trap;
const e=new Error('x');Object.defineProperty(e,'stack',{get(){ran();return 'Error\n    at A (http://localhost/src/A.tsx:1:1)'}});
document.getElementById('b').__reactFiber$x={_debugStack:e};
document.getElementById('c').__reactFiber$x={_debugStack:new Proxy(e,{get:ran})};
for(const type of [Element,Node,Document])for(const name of Object.getOwnPropertyNames(type.prototype)){const d=Object.getOwnPropertyDescriptor(type.prototype,name);if(d.configurable&&name!=='constructor'&&name!=='title'&&d.get)Object.defineProperty(type.prototype,name,{get(){ran();return d.get.call(this)}})}
for(const kind of ['resize','visibilitychange','blur','focus','pointermove','mousemove','mouseout','pointerdown','click','scroll','selectionchange','keydown'])for(const at of [window,document])at.addEventListener(kind,ran,true);
new MutationObserver(ran).observe(document.body,{subtree:true,childList:true,attributes:true});
document.title='quiet';
</script>"#;
        let rig = Rig::open(&[("/", PAGE)]);
        for (y, id) in [(10., "a"), (50., "b"), (90., "c")] {
            rig.aim((10., y), &format!("b#{id}"));
            let text = rig.pick((10., y));
            assert!(text.contains("(quiet)"), "{text}");
            assert!(!rig.pick((10., y)).contains("(ran)"), "{id} ran");
        }
        rig.end();
    }

    #[test]
    #[ignore = "requires Chromium or Google Chrome on PATH"]
    fn browser_that_dies_is_told_to_the_window() {
        let rig = Rig::open(&[("/", "<!doctype html><b id=\"a\">a</b>")]);
        rig.aim((12., 12.), "b#a");
        rig.browser.send("Browser.close", json!({}));
        let start = Instant::now();
        while !matches!(rig.updates.try_recv(), Err(mpsc::TryRecvError::Disconnected)) {
            assert!(start.elapsed() < Duration::from_secs(10), "the window still waits");
            thread::sleep(Duration::from_millis(5));
        }
        rig.end();
    }
}
