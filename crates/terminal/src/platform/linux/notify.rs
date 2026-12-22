//! Notifications through the desktop's service on the session bus, whose clicks come back with
//! a token to come to the front. Without a bus or a service on it, `notify-send` puts them up.

use std::{
    collections::{BTreeMap, HashMap},
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};

use smithay_client_toolkit::reexports::calloop;
use subline_terminal_core::window::spawn_detached;
use subline_terminal_proto::SessionId;
use zbus::{
    MatchRule,
    blocking::{Connection, MessageIterator, connection::Builder},
    message,
    zvariant::Value,
};

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// How long the service has to answer.
const WITHIN: Duration = Duration::from_secs(5);
/// The notifications whose clicks are awaited at most: a service that does not tell when one
/// closes leaves the oldest behind.
const KEPT: usize = 256;

/// A click on a notification.
pub struct Click {
    pub session: Option<(SessionId, String)>,
    pub token: Option<String>,
}

struct Post {
    title: String,
    body: String,
    session: Option<(SessionId, String)>,
}

/// Puts the window's notifications up in a thread of its own, which starts at the first.
pub struct Notifier {
    clicks: calloop::channel::Sender<Click>,
    posts: Option<Sender<Post>>,
}

impl Notifier {
    /// Clicks go to `clicks`.
    pub fn new(clicks: calloop::channel::Sender<Click>) -> Self {
        Self { clicks, posts: None }
    }

    pub fn post(&mut self, title: String, body: String, session: Option<(SessionId, String)>) {
        let posts = self.posts.get_or_insert_with(|| {
            let (posts, received) = channel();
            let clicks = self.clicks.clone();
            std::thread::spawn(move || put_up(received, &clicks));
            posts
        });
        let _ = posts.send(Post { title, body, session });
    }
}

fn put_up(posts: Receiver<Post>, clicks: &calloop::channel::Sender<Click>) {
    let mut service = None;
    for post in posts {
        if service.is_none() {
            service = Service::connect(clicks.clone()).ok();
        }
        match service.as_ref().map(|s| s.post(&post)) {
            Some(Ok(())) => continue,
            // It may have been put up all the same: a second would be one too many.
            Some(Err(zbus::Error::InputOutput(err))) if err.kind() == std::io::ErrorKind::TimedOut => {
                eprintln!("subline-terminal: the notification service does not answer");
                continue;
            }
            // It refused this one (too many at once, for one): the connection is as good as before.
            Some(Err(zbus::Error::MethodError(..))) => {}
            // Asked for anew at the next.
            Some(Err(_)) => service = None,
            None => {}
        }
        let words = ["--app-name=subline-terminal", "--", &post.title, &post.body];
        if let Err(err) = spawn_detached(std::process::Command::new("notify-send").args(words)) {
            eprintln!("subline-terminal: a notification not put up: notify-send: {err}");
        }
    }
}

/// A notification put up, by its id.
#[derive(Default)]
struct Shown {
    session: Option<(SessionId, String)>,
    /// Told just before the click it is for.
    token: Option<String>,
}

type AllShown = Arc<Mutex<BTreeMap<u32, Shown>>>;

struct Service {
    bus: Connection,
    shown: AllShown,
    /// It offers clicks, and reads the body as markup.
    actions: bool,
    markup: bool,
}

impl Service {
    fn connect(clicks: calloop::channel::Sender<Click>) -> zbus::Result<Self> {
        let bus = Builder::session()?.method_timeout(WITHIN).build()?;
        let offers: Vec<String> = bus.call_method(Some(SERVICE), PATH, Some(SERVICE), "GetCapabilities", &())?.body().deserialize()?;
        let offers = |what: &str| offers.iter().any(|o| o == what);
        let rule = MatchRule::builder().msg_type(message::Type::Signal).interface(SERVICE)?.path(PATH)?.build();
        let signals = MessageIterator::for_match_rule(rule, &bus, Some(64))?;
        let shown = AllShown::default();
        std::thread::spawn({
            let shown = shown.clone();
            move || {
                for signal in signals.map_while(Result::ok) {
                    if let Some(click) = heard(&signal, &shown)
                        && clicks.send(click).is_err()
                    {
                        return;
                    }
                }
            }
        });
        Ok(Self { bus, shown, actions: offers("actions"), markup: offers("body-markup") })
    }

    fn post(&self, post: &Post) -> zbus::Result<()> {
        let body = if self.markup { escaped(&post.body) } else { post.body.clone() };
        let actions: &[&str] = if self.actions { &["default", ""] } else { &[] };
        let hints = HashMap::from([("desktop-entry", Value::from(super::APP_ID))]);
        // Held until the id is known: a click on it waits for that.
        let mut shown = self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        let told = ("subline-terminal", 0u32, "", post.title.as_str(), body.as_str(), actions, hints, -1i32);
        let id: u32 = self.bus.call_method(Some(SERVICE), PATH, Some(SERVICE), "Notify", &told)?.body().deserialize()?;
        shown.insert(id, Shown { session: post.session.clone(), token: None });
        while shown.len() > KEPT {
            shown.pop_first();
        }
        Ok(())
    }
}

/// What the service told: a click on one of this window's notifications.
fn heard(signal: &zbus::Message, shown: &AllShown) -> Option<Click> {
    let header = signal.header();
    let member = header.member()?.as_str();
    let body = signal.body();
    let mut shown = shown.lock().unwrap_or_else(PoisonError::into_inner);
    match member {
        "ActivationToken" => {
            let (id, token): (u32, String) = body.deserialize().ok()?;
            shown.get_mut(&id)?.token = Some(token);
            None
        }
        "ActionInvoked" => {
            let (id, action): (u32, String) = body.deserialize().ok()?;
            let one = shown.get_mut(&id).filter(|_| action == "default")?;
            Some(Click { session: one.session.clone(), token: one.token.take() })
        }
        "NotificationClosed" => {
            let (id, _why): (u32, u32) = body.deserialize().ok()?;
            shown.remove(&id);
            None
        }
        _ => None,
    }
}

/// `text` as markup that reads as it.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
