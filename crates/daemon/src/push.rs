//! Messages sent to the user with a command of theirs (`push.command`), which reaches a phone
//! with no window open: at most so many at a time and in a minute, the rest merged into one.

use std::{
    collections::VecDeque,
    io::{Read, Write},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use subline_terminal_proto::Activity;

use crate::ids::ClientId;

/// How long the command has.
const WITHIN: Duration = Duration::from_secs(20);
/// How many run at a time, and how many start in a minute.
const AT_ONCE: usize = 3;
const IN_MINUTE: usize = 10;
const MINUTE_MS: u64 = 60_000;
/// How many messages wait at most: of more, how many there were is said.
const WAIT: usize = 100;
/// The bytes of a message's title and text, and of what the command says of its failure.
const TITLE: usize = 200;
const TEXT: usize = 4000;
const SAID: u64 = 2000;
/// How long a command that runs has left once a hot restart is asked for.
const GRACE: Duration = Duration::from_secs(1);

/// A message to be sent. A hot restart hands it over as it is written here, so it does not
/// change shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Message {
    title: String,
    text: String,
    /// The state it tells of, in the words of `status`; empty for a message of a program's own.
    state: String,
    /// The session it is of, when it is one's.
    session: String,
}

impl Message {
    pub(crate) fn new(title: &str, text: &str, session: &str) -> Self {
        let line: String = title.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        let text: String = text.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
        Self { title: cut(line.trim(), TITLE), text: cut(text.trim(), TEXT), state: String::new(), session: session.to_owned() }
    }

    /// Session `name` came to `state`, with `note`: nothing else of the session is said.
    pub(crate) fn of_state(name: &str, state: Activity, note: &str) -> Self {
        let text = if note.is_empty() { state.word().to_owned() } else { format!("{}: {note}", state.word()) };
        Self { state: state.word().into(), ..Self::new(name, &text, name) }
    }

    /// `messages` as one, a line each.
    fn merged(messages: &[Self], dropped: usize) -> Self {
        let mut lines: Vec<String> = messages.iter().map(|m| format!("{} · {}", m.title, m.text.replace('\n', " "))).collect();
        if dropped > 0 {
            lines.push(format!("and {dropped} more"));
        }
        Self::new(&format!("{} messages", messages.len() + dropped), &lines.join("\n"), "")
    }

    /// `word` of the command with what it names in braces put in, once: what is put in is not
    /// looked at again.
    fn put_in(&self, word: &str) -> String {
        let named = [("{title}", &self.title), ("{text}", &self.text), ("{state}", &self.state), ("{session}", &self.session)];
        let (mut out, mut rest) = (String::new(), word);
        while let Some(at) = rest.find('{') {
            out.push_str(&rest[..at]);
            rest = &rest[at..];
            match named.iter().find(|(name, _)| rest.starts_with(name)) {
                Some((name, value)) => {
                    out.push_str(value);
                    rest = &rest[name.len()..];
                }
                None => {
                    out.push('{');
                    rest = &rest[1..];
                }
            }
        }
        out + rest
    }

    fn json(&self) -> Vec<u8> {
        let told = serde_json::json!({ "title": self.title, "text": self.text, "state": self.state, "session": self.session });
        format!("{told}\n").into_bytes()
    }
}

/// The first `most` bytes of `text` at most, whole characters, with a sign that there was more.
fn cut(text: &str, most: usize) -> String {
    if text.len() <= most {
        return text.to_owned();
    }
    format!("{}…", &text[..text.floor_char_boundary(most - '…'.len_utf8())])
}

/// How a command that ran ended.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Outcome {
    Sent,
    Failed(String),
    /// Ended for a hot restart before it was done.
    Stopped,
}

/// The client that waits to hear what became of its message.
type Asker = Option<ClientId>;

#[derive(Default)]
pub(crate) struct Pushes {
    waiting: VecDeque<(Message, Asker)>,
    /// How many could not even wait.
    dropped: usize,
    running: Vec<Running>,
    /// When the commands of the last minute started, milliseconds since the Unix epoch.
    started: VecDeque<u64>,
    last: u64,
}

struct Running {
    push: u64,
    message: Message,
    asker: Asker,
    ended: Arc<Mutex<Option<Outcome>>>,
    /// For a hot restart: what ends the command early, and the thread that waits for it.
    #[cfg(unix)]
    stop: Arc<AtomicBool>,
    #[cfg(unix)]
    waits: Option<std::thread::JoinHandle<()>>,
}

impl Pushes {
    pub(crate) fn add(&mut self, message: Message, asker: Asker) {
        if self.waiting.len() < WAIT {
            self.waiting.push_back((message, asker));
        } else {
            self.dropped += 1;
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// Those that wait are not sent.
    pub(crate) fn forget(&mut self) {
        (self.waiting, self.dropped) = (VecDeque::new(), 0);
    }

    /// What may be sent at `now`: the one that waits, or those that do as one.
    fn next(&mut self, now: u64) -> Option<(Message, Asker)> {
        while self.started.front().is_some_and(|at| now >= at.saturating_add(MINUTE_MS)) {
            self.started.pop_front();
        }
        if self.waiting.is_empty() || self.running.len() >= AT_ONCE || self.started.len() >= IN_MINUTE {
            return None;
        }
        self.started.push_back(now);
        if self.waiting.len() == 1 && self.dropped == 0 {
            return self.waiting.pop_front();
        }
        let all: Vec<Message> = self.waiting.drain(..).map(|(m, _)| m).collect();
        Some((Message::merged(&all, std::mem::take(&mut self.dropped)), None))
    }

    /// Sends with `command` what may be sent at `now`. `ended` is told the push's number when
    /// its command ended, from another thread. Those that asked and are to wait are given back.
    pub(crate) fn send(&mut self, command: &[String], now: u64, ended: impl Fn(u64) + Clone + Send + 'static) -> Vec<ClientId> {
        while let Some((message, asker)) = self.next(now) {
            self.last += 1;
            let push = self.last;
            let (stop, outcome) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(None)));
            let tell = {
                let (outcome, ended) = (outcome.clone(), ended.clone());
                move |how| {
                    *outcome.lock().unwrap_or_else(PoisonError::into_inner) = Some(how);
                    ended(push);
                }
            };
            let waits = match start(command, &message) {
                Ok(child) => {
                    let (input, stop, program) = (message.json(), stop.clone(), command[0].clone());
                    Some(std::thread::spawn(move || tell(wait_for(child, input, &stop, &program))))
                }
                Err(why) => {
                    tell(Outcome::Failed(why));
                    None
                }
            };
            #[cfg(windows)]
            drop(waits);
            self.running.push(Running {
                push,
                message,
                asker,
                ended: outcome,
                #[cfg(unix)]
                stop,
                #[cfg(unix)]
                waits,
            });
        }
        self.waiting.iter_mut().filter_map(|(_, asker)| asker.take()).collect()
    }

    /// How long from `now` until one that waits may be sent, unless a command's end is waited for.
    pub(crate) fn wait(&self, now: u64) -> Option<Duration> {
        let first = self.started.front().filter(|_| !self.waiting.is_empty() && self.running.len() < AT_ONCE)?;
        Some(Duration::from_millis(first.saturating_add(MINUTE_MS).saturating_sub(now)))
    }

    /// The command of `push` ended: how, and who is to hear. One stopped waits again.
    pub(crate) fn ended(&mut self, push: u64) -> Option<(Outcome, Asker)> {
        let at = self.running.iter().position(|r| r.push == push)?;
        let run = self.running.remove(at);
        let how = run.ended.lock().unwrap_or_else(PoisonError::into_inner).take()?;
        if how == Outcome::Stopped {
            self.waiting.push_front((run.message, run.asker));
            return None;
        }
        Some((how, run.asker))
    }

    /// A hot restart comes: the commands that run are given a moment. The threads to wait for.
    #[cfg(unix)]
    pub(crate) fn stop(&mut self) -> Vec<std::thread::JoinHandle<()>> {
        for r in &self.running {
            r.stop.store(true, Ordering::Relaxed);
        }
        self.running.iter_mut().filter_map(|r| r.waits.take()).collect()
    }

    /// The messages the next daemon is to send: those that wait, and those whose command was
    /// stopped.
    #[cfg(unix)]
    pub(crate) fn unsent(&self) -> Vec<Message> {
        let done = |r: &&Running| matches!(*r.ended.lock().unwrap_or_else(PoisonError::into_inner), Some(Outcome::Sent | Outcome::Failed(_)));
        let stopped = self.running.iter().filter(|r| !done(r)).map(|r| r.message.clone());
        stopped.chain(self.waiting.iter().map(|(m, _)| m.clone())).collect()
    }
}

fn start(command: &[String], message: &Message) -> Result<Child, String> {
    let (program, words) = command.split_first().ok_or("no command")?;
    let mut run = Command::new(program);
    run.args(words.iter().map(|w| message.put_in(w)));
    let vars = [("TITLE", &message.title), ("TEXT", &message.text), ("STATE", &message.state), ("SESSION", &message.session)];
    run.envs(vars.map(|(name, value)| (format!("SUBLINE_TERMINAL_PUSH_{name}"), value)));
    run.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    // A group of its own: what it started ends with it when its time is up.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut run, 0);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut run, windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    run.spawn().map_err(|err| format!("{program}: {err}"))
}

/// `child` given `input`, to its end or to that of its time.
fn wait_for(mut child: Child, input: Vec<u8>, stop: &AtomicBool, program: &str) -> Outcome {
    if let Some(mut stdin) = child.stdin.take() {
        // One that does not read it is no failure.
        std::thread::spawn(move || drop(stdin.write_all(&input)));
    }
    let said = Arc::new(Mutex::new(Vec::new()));
    let reads = child.stderr.take().map(|stderr| {
        let said = said.clone();
        std::thread::spawn(move || {
            let mut stderr = stderr;
            let mut read = Vec::new();
            let _ = stderr.by_ref().take(SAID).read_to_end(&mut read);
            *said.lock().unwrap_or_else(PoisonError::into_inner) = read;
            let _ = std::io::copy(&mut stderr, &mut std::io::sink());
        })
    });
    let mut by = Instant::now() + WITHIN;
    let mut stopping = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(err) => return Outcome::Failed(format!("{program}: {err}")),
        }
        if !stopping && stop.load(Ordering::Relaxed) {
            stopping = true;
            by = by.min(Instant::now() + GRACE);
        }
        if Instant::now() >= by {
            kill(&mut child);
            let _ = child.wait();
            return if stopping { Outcome::Stopped } else { Outcome::Failed(format!("{program}: not done in {} s", WITHIN.as_secs())) };
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    if status.success() {
        return Outcome::Sent;
    }
    // What it started may keep its errors open.
    let by = Instant::now() + Duration::from_millis(200);
    while reads.as_ref().is_some_and(|r| !r.is_finished()) && Instant::now() < by {
        std::thread::sleep(Duration::from_millis(5));
    }
    let said = String::from_utf8_lossy(&said.lock().unwrap_or_else(PoisonError::into_inner)).trim().replace('\n', " ");
    let said = said.strip_prefix(program).and_then(|s| s.strip_prefix(": ")).unwrap_or(&said);
    Outcome::Failed(if said.is_empty() { format!("{program}: {status}") } else { format!("{program}: {said} ({status})") })
}

#[cfg(unix)]
fn kill(child: &mut Child) {
    // Safety: the group is the child's own, which is not waited for yet, so its number is no
    // other's.
    unsafe {
        libc::kill(-(child.id() as i32), libc::SIGKILL);
    }
}

#[cfg(windows)]
fn kill(child: &mut Child) {
    let _ = child.kill();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(title: &str, text: &str) -> Message {
        Message::new(title, text, "s")
    }

    #[test]
    fn a_message_is_one_line_of_title_and_text_of_a_length() {
        let m = message(" a\nb\u{1b} ", &format!("{}\u{7}\nmore", "가".repeat(2000)));
        assert_eq!(m.title, "a b");
        assert!(m.text.len() <= TEXT && m.text.ends_with('…') && !m.text.contains('\u{7}'));
        let told = Message::of_state("api", Activity::Waiting, "which one?");
        assert_eq!((told.title.as_str(), told.text.as_str(), told.state.as_str()), ("api", "waiting: which one?", "waiting"));
        assert_eq!(Message::of_state("api", Activity::Done, "").text, "done");
    }

    #[test]
    fn a_word_takes_what_it_names_once() {
        let m = message("{text}", "it's {title} & $HOME");
        assert_eq!(m.put_in("Title: {title}"), "Title: {text}");
        assert_eq!(m.put_in("{\"m\": {text}} {other} {"), "{\"m\": it's {title} & $HOME} {other} {");
        let json: serde_json::Value = serde_json::from_slice(&m.json()).unwrap();
        assert_eq!((json["title"].as_str(), json["session"].as_str()), (Some("{text}"), Some("s")));
    }

    #[test]
    fn past_what_a_minute_takes_the_rest_go_as_one() {
        let mut p = Pushes::default();
        for i in 0..IN_MINUTE {
            p.add(message(&i.to_string(), "x"), None);
            assert_eq!(p.next(1000).map(|(m, _)| m.title), Some(i.to_string()));
        }
        p.add(message("a", "one\ntwo"), None);
        p.add(message("b", "three"), None);
        assert_eq!(p.next(2000), None);
        assert_eq!(p.wait(2000), Some(Duration::from_millis(MINUTE_MS - 1000)));
        let (all, _) = p.next(1000 + MINUTE_MS).unwrap();
        assert_eq!((all.title.as_str(), all.text.as_str()), ("2 messages", "a · one two\nb · three"));
        assert_eq!((p.next(1000 + MINUTE_MS), p.wait(1000 + MINUTE_MS)), (None, None));
        for _ in 0..WAIT + 5 {
            p.add(message("c", "d"), None);
        }
        let (all, _) = p.next(1000 + MINUTE_MS).unwrap();
        assert_eq!(all.title, format!("{} messages", WAIT + 5));
    }
}
