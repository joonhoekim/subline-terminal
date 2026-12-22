//! What the page shows and types, through the commands of `subline-terminal`: their JSON keeps
//! a promise between versions, which the daemon's protocol does not. A daemon replaced by a new
//! version is spoken to by the new version's command, and this server goes on.

use std::{
    io,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex, PoisonError, Weak},
    time::Duration,
};

use serde_json::Value;
use subline_terminal_proto::env;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::Command,
    sync::watch,
    task::JoinHandle,
    time::{sleep, timeout},
};

use crate::{asks::Held, files};

/// How long a command that is to end may run.
pub const ENDS_WITHIN: Duration = Duration::from_secs(20);
/// The time between two starts of a command that watches.
const AGAIN: Duration = Duration::from_secs(1);

pub struct Terminal {
    program: PathBuf,
    sessions: Mutex<Weak<Watched>>,
    asks: Mutex<Weak<Watched<Held>>>,
}

/// What a command that watches says now: none before it said anything, an error when it ended.
pub type Latest<T = Value> = Option<Result<Arc<T>, ()>>;

/// A command that watches, run while this is held.
pub struct Watched<T = Value> {
    pub latest: watch::Receiver<Latest<T>>,
    task: JoinHandle<()>,
}

impl<T> Drop for Watched<T> {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// How a command ended: its exit code (none when a signal ended it), what it printed and what
/// it said of an error.
pub struct Ended {
    pub code: Option<i32>,
    pub out: String,
    pub error: String,
}

impl Terminal {
    /// The `subline-terminal` beside this program, else the one on PATH.
    pub fn new() -> Self {
        let name = format!("subline-terminal{}", std::env::consts::EXE_SUFFIX);
        let beside = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join(&name))).filter(|p| p.is_file());
        Self { program: beside.unwrap_or_else(|| name.into()), sessions: Mutex::default(), asks: Mutex::default() }
    }

    /// A command of the user's, wherever this server was started: in a session it would be that
    /// session's, whose messages are drawn and which may be kept from answering.
    fn command(&self, args: &[&str]) -> Command {
        Self::command_of(&self.program, args)
    }

    fn command_of(program: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(program);
        command.args(args).env_remove(env::ID_VAR).env_remove(env::NAME_VAR);
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
        command
    }

    /// `subline-terminal ARGS` given `input` on standard input, run to its end.
    pub async fn run(&self, args: &[&str], input: &str) -> io::Result<Ended> {
        self.run_program(&self.program, args, input, ENDS_WITHIN).await
    }

    /// The same of another program, which may take as long as `within`.
    pub async fn run_program(&self, program: &Path, args: &[&str], input: &str, within: Duration) -> io::Result<Ended> {
        let mut child = Self::command_of(program, args).stdin(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let (mut stdin, input) = (child.stdin.take(), input.to_owned());
        let write = async move {
            if let Some(stdin) = &mut stdin {
                // A command that reads none of it ends all the same.
                let _ = stdin.write_all(input.as_bytes()).await;
            }
        };
        let done = async { tokio::join!(write, child.wait_with_output()).1 };
        let out = timeout(within, done).await.map_err(|_| io::Error::new(io::ErrorKind::TimedOut, format!("{} did not end in time", program.display())))??;
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        Ok(Ended { code: out.status.code(), out: text(&out.stdout), error: text(&out.stderr) })
    }

    /// What `subline-terminal ARGS` prints, a line of JSON at a time, given to `each`, until it ends.
    async fn each_line(&self, args: &[&str], mut each: impl FnMut(Value)) -> io::Result<()> {
        let mut child = self.command(args).spawn()?;
        let Some(out) = child.stdout.take() else { return Ok(()) };
        let mut out = BufReader::new(out);
        let mut line = Vec::new();
        loop {
            line.clear();
            if (&mut out).take(LONGEST_LINE).read_until(b'\n', &mut line).await? == 0 {
                child.wait().await?;
                return Ok(());
            }
            // The lines after one that cannot be read are still told.
            match serde_json::from_slice(&line) {
                Ok(value) => each(value),
                Err(e) => eprintln!("subline-terminal serve: subline-terminal {}: {e}", args.join(" ")),
            }
        }
    }

    /// `subline-terminal ARGS` run again whenever it ends. What `run` gives, for each time, makes
    /// what is kept of its lines.
    fn watch<T, F>(self: &Arc<Self>, args: Vec<String>, run: impl Fn() -> F + Send + 'static) -> Watched<T>
    where
        T: Send + Sync + 'static,
        F: FnMut(Value) -> T + Send,
    {
        let (tx, latest) = watch::channel(None);
        let terminal = self.clone();
        let task = tokio::spawn(async move {
            loop {
                let words: Vec<&str> = args.iter().map(String::as_str).collect();
                let mut kept = run();
                if let Err(e) = terminal.each_line(&words, |line| drop(tx.send(Some(Ok(Arc::new(kept(line))))))).await {
                    eprintln!("subline-terminal serve: subline-terminal {}: {e}", args.join(" "));
                }
                let _ = tx.send(Some(Err(())));
                sleep(AGAIN).await;
            }
        });
        Watched { latest, task }
    }

    /// The sessions, watched by one command however many pages show them.
    pub fn sessions(self: &Arc<Self>) -> Arc<Watched> {
        shared(&self.sessions, || self.watch(vec!["ls".into(), "--watch".into()], || |line| line))
    }

    /// The requests agents wait for an answer to, watched by one command as the sessions are.
    pub fn asks(self: &Arc<Self>) -> Arc<Watched<Held>> {
        let run = || {
            let mut held = Held::default();
            move |line: Value| {
                held.told(&line);
                held.clone()
            }
        };
        shared(&self.asks, || self.watch(vec!["permissions".into(), "--watch".into()], run))
    }

    /// The last `rows` rows of session `id`.
    pub fn screen(self: &Arc<Self>, id: u64, rows: usize) -> Watched {
        self.watch(["capture", &format!("#{id}"), "--json", "--watch", "-n", &rows.to_string()].map(str::to_owned).into(), || |line| line)
    }

    /// When session `id` was last used at a window, as `ls --json` tells it; None when it is not known.
    pub async fn used(&self, id: u64) -> Option<u64> {
        let list: Vec<Value> = serde_json::from_str(&self.run(&["ls", "--json"], "").await.ok()?.out).ok()?;
        list.iter().find(|s| s["id"] == id)?["used_ms"].as_u64()
    }

    /// Whether the settings let agents' requests be held for an answer; so when it is not known.
    pub async fn holds_requests(&self) -> bool {
        self.run(&["config", "get", "agents.hold_permissions"], "").await.map_or(true, |ended| ended.out.trim() != "false")
    }

    /// The most bytes a device may send of one file.
    pub async fn file_limit(&self) -> u64 {
        files::limit(&self.run(&["config", "get", "remote.upload_limit"], "").await.map_or(String::new(), |ended| ended.out))
    }

    /// The colours of the settings, as JSON; null when they cannot be had.
    pub async fn colors(&self) -> Value {
        match self.run(&["config", "colors"], "").await {
            Ok(ended) => serde_json::from_str(&ended.out).unwrap_or_default(),
            Err(_) => Value::Null,
        }
    }
}

/// The one there is, else a new one.
fn shared<T>(place: &Mutex<Weak<Watched<T>>>, new: impl FnOnce() -> Watched<T>) -> Arc<Watched<T>> {
    let mut place = place.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(watched) = place.upgrade() {
        return watched;
    }
    let watched = Arc::new(new());
    *place = Arc::downgrade(&watched);
    watched
}

/// More than the most rows asked for come to.
const LONGEST_LINE: u64 = 64 * 1024 * 1024;
