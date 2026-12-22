//! What ssh asks while a window reaches a machine (a password, a passphrase, a one-time code, an
//! unknown host key), asked in the window. ssh runs its askpass program for each question: this
//! program, which takes the question to the window over a socket only this user can open, and
//! prints the answer for ssh to read. The answer is in no argument, no variable and no file.

use std::{
    collections::VecDeque,
    ffi::OsString,
    io::{self, Read, Write},
    net::Shutdown,
    path::PathBuf,
    process::Command,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use crate::{Listener, Stream};

/// The variable that names the window's socket to the askpass program ssh starts.
pub const VAR: &str = "SUBLINE_TERMINAL_ASKPASS";

/// The longest question or answer, bytes.
const MOST: usize = 16 * 1024;

/// What kind of answer ssh waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A password, a passphrase, a one-time code: not shown as it is typed.
    Secret,
    /// Whether the key of a machine never seen before is right.
    HostKey,
    /// Yes or no.
    Confirm,
    /// Nothing: something the user has to do elsewhere, as touching a security key.
    Notice,
    /// Whether to go on though a host key is not the one known: never the window's to accept.
    ChangedKey,
}

/// What ssh told its askpass program: `hint` is `SSH_ASKPASS_PROMPT`'s value.
fn kind(hint: &str, said: &str) -> Kind {
    match hint {
        "confirm" => Kind::Confirm,
        "none" => Kind::Notice,
        // What a machine asks begins with whose words they are: `(me@box) `.
        _ if said.contains("(yes/no") && said.trim_start().starts_with("The authenticity of host") => Kind::HostKey,
        _ if said.contains("(yes/no") && said.contains("continue connecting") => Kind::ChangedKey,
        _ => Kind::Secret,
    }
}

/// Text overwritten once it is let go of.
#[derive(Default)]
pub struct Secret(Vec<u8>);

impl Secret {
    /// `text` at its end, but no control characters, and none past what ssh reads.
    pub fn push(&mut self, text: &str) {
        for c in text.chars().filter(|c| !c.is_control()) {
            if self.0.len() + c.len_utf8() > 1000 {
                return;
            }
            // Growing would leave a copy behind.
            if self.0.capacity() == 0 {
                self.0.reserve_exact(1024);
            }
            self.0.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
        }
    }

    pub fn pop(&mut self) {
        let len = self.text().char_indices().next_back().map_or(0, |(at, _)| at);
        self.0[len..].fill(0);
        self.0.truncate(len);
    }

    pub fn clear(&mut self) {
        self.0.fill(0);
        std::hint::black_box(&self.0);
        self.0.clear();
    }

    pub fn text(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap_or_default()
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.clear();
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret")
    }
}

/// A question of ssh's. Let go of unanswered, ssh is told that there is no answer.
#[derive(Debug)]
pub struct Question {
    /// What ssh said, no control characters but its line ends.
    pub said: String,
    pub kind: Kind,
    /// It was asked before while the machine was being reached: that answer was not taken.
    pub again: bool,
    stream: Stream,
    gone: Arc<AtomicBool>,
}

impl Question {
    pub fn answer(mut self, answer: &str) {
        let _ = send(&mut self.stream, 1, answer.as_bytes());
    }

    /// ssh waits for it no more.
    pub fn gone(&self) -> bool {
        self.gone.load(Ordering::SeqCst)
    }
}

impl Drop for Question {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

/// Between a machine being reached and the window: the questions, and whether the window gave up.
#[derive(Clone)]
pub struct Talk(Arc<Shared>);

struct Shared {
    questions: Mutex<VecDeque<Question>>,
    asked: Mutex<Vec<String>>,
    cancelled: AtomicBool,
    wake: Box<dyn Fn() + Send + Sync>,
}

fn locked<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|e| e.into_inner())
}

impl Talk {
    /// `wake` is called, on another thread, when a question came or is gone.
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Arc::new(Shared { questions: Mutex::default(), asked: Mutex::default(), cancelled: AtomicBool::new(false), wake: Box::new(wake) }))
    }

    /// The next question, in the order they came.
    pub fn take(&self) -> Option<Question> {
        locked(&self.0.questions).pop_front()
    }

    /// The machine is no longer to be reached: its ssh is ended.
    pub fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::SeqCst);
        locked(&self.0.questions).clear();
    }

    pub fn cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::SeqCst)
    }

    /// What the askpass program on `stream` asks ([`ask`]), put to the window.
    pub fn hear(&self, mut stream: Stream) -> io::Result<()> {
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        let (_, hint) = receive(&mut stream)?;
        let (_, said) = receive(&mut stream)?;
        let said = String::from_utf8_lossy(&said);
        let kind = kind(&String::from_utf8_lossy(&hint), &said);
        if kind == Kind::ChangedKey {
            return send(&mut stream, 1, b"no");
        }
        let said: String = said.trim().chars().filter(|c| *c == '\n' || !c.is_control()).collect();
        stream.set_read_timeout(None)?;
        let gone = Arc::new(AtomicBool::new(false));
        let mut end = stream.try_clone()?;
        {
            let mut asked = locked(&self.0.asked);
            let again = kind == Kind::Secret && asked.contains(&said);
            asked.push(said.clone());
            if self.cancelled() {
                return Ok(());
            }
            locked(&self.0.questions).push_back(Question { said, kind, again, stream, gone: gone.clone() });
        }
        (self.0.wake)();
        let talk = self.clone();
        std::thread::spawn(move || {
            // It sends nothing more: what is read is its end.
            let _ = end.read(&mut [0]);
            gone.store(true, Ordering::SeqCst);
            (talk.0.wake)();
        });
        Ok(())
    }
}

/// The socket on which the askpass programs of one ssh reach the window, while it is held.
pub(super) struct Door {
    path: PathBuf,
    closed: Arc<AtomicBool>,
}

impl Door {
    pub(super) fn open(talk: &Talk) -> io::Result<Self> {
        static OPENED: AtomicUsize = AtomicUsize::new(0);
        let name = format!("ask{}-{}", std::process::id(), OPENED.fetch_add(1, Ordering::Relaxed));
        let path = super::dir(&crate::paths::local_socket_path(), "_").with_file_name(name);
        crate::paths::made(&path)?;
        // One of a process of the same number that ended without removing it.
        let _ = std::fs::remove_file(&path);
        let listener = Listener::bind(&path)?;
        let closed = Arc::new(AtomicBool::new(false));
        let (talk, over) = (talk.clone(), closed.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if over.load(Ordering::SeqCst) {
                    return;
                }
                if let Ok(stream) = stream {
                    let _ = talk.hear(stream);
                }
            }
        });
        Ok(Self { path, closed })
    }

    /// Has `ssh`, and an ssh it starts for a machine on the way, ask through here. A user who
    /// told ssh to use an askpass program of theirs before any terminal keeps it: it may be one
    /// that remembers passphrases.
    pub(super) fn tell(&self, ssh: &mut Command) -> io::Result<()> {
        let own = std::env::var_os("SSH_ASKPASS").is_some_and(|p| !p.is_empty())
            && std::env::var("SSH_ASKPASS_REQUIRE").is_ok_and(|r| matches!(r.as_str(), "force" | "prefer"));
        if !own {
            ssh.env("SSH_ASKPASS", program()?).env("SSH_ASKPASS_REQUIRE", "force").env(VAR, &self.path);
        }
        Ok(())
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::SeqCst);
        let _ = Stream::connect(&self.path);
        let _ = std::fs::remove_file(&self.path);
    }
}

/// This program's file, also when a newer one was installed in its place since it started.
fn program() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let replaced = exe.to_str().and_then(|p| p.strip_suffix(" (deleted)")).map(PathBuf::from).filter(|p| p.is_file());
    Ok(replaced.unwrap_or(exe))
}

/// The askpass program ssh started with `said`, `socket` the window's ([`VAR`]): its exit code.
pub fn pass(socket: &OsString, said: &str) -> i32 {
    let hint = std::env::var("SSH_ASKPASS_PROMPT").unwrap_or_default();
    let Ok(mut answer) = Stream::connect(socket).and_then(|window| ask(window, &hint, said)) else { return 1 };
    answer.push(b'\n');
    let printed = io::stdout().write_all(&answer).and_then(|()| io::stdout().flush());
    answer.fill(0);
    std::hint::black_box(&answer);
    i32::from(printed.is_err())
}

/// What the window at the other end of `window` answers to `said`, `hint` telling what kind of
/// question it is as ssh does in `SSH_ASKPASS_PROMPT`. An error when there is no answer.
pub fn ask(mut window: Stream, hint: &str, said: &str) -> io::Result<Vec<u8>> {
    send(&mut window, 0, hint.as_bytes())?;
    send(&mut window, 0, &said.as_bytes()[..said.floor_char_boundary(MOST)])?;
    Ok(receive(&mut window)?.1)
}

fn send(to: &mut Stream, tag: u8, bytes: &[u8]) -> io::Result<()> {
    to.write_all(&[tag])?;
    to.write_all(&(bytes.len() as u32).to_le_bytes())?;
    to.write_all(bytes)
}

fn receive(from: &mut Stream) -> io::Result<(u8, Vec<u8>)> {
    let (mut tag, mut len) = ([0], [0; 4]);
    from.read_exact(&mut tag)?;
    from.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len > MOST {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = vec![0; len];
    from.read_exact(&mut bytes)?;
    Ok((tag[0], bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_never_seen_is_asked_about_and_one_that_differs_is_not_the_windows_to_accept() {
        let unknown = "The authenticity of host 'box (10.0.0.2)' can't be established.\nED25519 key fingerprint is SHA256:abc.\nAre you sure you want to continue connecting (yes/no/[fingerprint])? ";
        assert_eq!(kind("", unknown), Kind::HostKey);
        assert_eq!(kind("", "Are you sure you want to continue connecting (yes/no)? "), Kind::ChangedKey);
        assert_eq!(kind("", &format!("(me@box) {unknown}")), Kind::ChangedKey, "a machine's own words are no key to accept");
        assert_eq!(kind("", "me@box's password: "), Kind::Secret);
        assert_eq!(kind("confirm", "Allow use of key?"), Kind::Confirm);
        assert_eq!(kind("none", "Confirm user presence for key"), Kind::Notice);
    }

    /// What the askpass program is told when it asks `said`.
    fn asked(talk: &Talk, said: &'static str) -> std::thread::JoinHandle<io::Result<Vec<u8>>> {
        let (program, window) = Stream::pair().unwrap();
        program.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let asks = std::thread::spawn(move || ask(program, "", said));
        talk.hear(window).unwrap();
        asks
    }

    #[test]
    fn a_question_is_answered_once_and_one_let_go_of_has_no_answer() {
        let talk = Talk::new(|| {});
        let first = asked(&talk, "Password:\x1b[2J ");
        let question = talk.take().unwrap();
        assert_eq!((question.said.as_str(), question.again), ("Password:[2J", false));
        question.answer("geheim");
        assert_eq!(first.join().unwrap().unwrap(), b"geheim");
        let second = asked(&talk, "Password:\x1b[2J ");
        let question = talk.take().unwrap();
        assert!(question.again, "the answer before was not taken");
        drop(question);
        assert!(second.join().unwrap().is_err());
        assert_eq!(asked(&talk, "Are you sure you want to continue connecting (yes/no)? ").join().unwrap().unwrap(), b"no");
        assert!(talk.take().is_none(), "and the window is not asked");
    }

    #[test]
    fn a_question_whose_ssh_ended_is_gone() {
        let (woken, wakes) = std::sync::mpsc::channel();
        let talk = Talk::new(move || woken.send(()).unwrap_or_default());
        let (mut program, window) = Stream::pair().unwrap();
        send(&mut program, 0, b"none").unwrap();
        send(&mut program, 0, b"touch the key").unwrap();
        talk.hear(window).unwrap();
        let question = talk.take().unwrap();
        wakes.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(!question.gone());
        drop(program);
        wakes.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(question.gone());
    }

    #[test]
    fn what_is_typed_loses_its_control_characters_and_its_last_letter() {
        let mut secret = Secret::default();
        secret.push("a한\r\n");
        assert_eq!(secret.text(), "a한");
        secret.pop();
        assert_eq!(secret.text(), "a");
        secret.pop();
        secret.pop();
        assert_eq!(secret.text(), "");
        assert_eq!(format!("{secret:?}"), "Secret");
    }
}
