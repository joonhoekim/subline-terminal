//! What the page shows and types, through the commands of `subline-terminal`: their JSON keeps
//! a promise between versions, which the daemon's protocol does not. A daemon replaced by a new
//! version is spoken to by the new version's command, and this server goes on.

use std::{
    io,
    path::PathBuf,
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

/// How long a command that is to end may run.
const ENDS_WITHIN: Duration = Duration::from_secs(20);
/// The time between two starts of a command that watches.
const AGAIN: Duration = Duration::from_secs(1);

pub struct Terminal {
    program: PathBuf,
    sessions: Mutex<Weak<Watched>>,
}

/// What a command that watches printed last: none before it did, an error when it ended.
pub type Latest = Option<Result<Arc<Value>, ()>>;

/// A command that watches, run while this is held.
pub struct Watched {
    pub latest: watch::Receiver<Latest>,
    task: JoinHandle<()>,
}

impl Drop for Watched {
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
        Self { program: beside.unwrap_or_else(|| name.into()), sessions: Mutex::default() }
    }

    /// A command of the user's, wherever this server was started: in a session it would be that
    /// session's, whose messages are drawn and which may be kept from answering.
    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(&self.program);
        command.args(args).env_remove(env::ID_VAR).env_remove(env::NAME_VAR);
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
        command
    }

    /// `subline-terminal ARGS` given `input` on standard input, run to its end.
    pub async fn run(&self, args: &[&str], input: &str) -> io::Result<Ended> {
        let mut child = self.command(args).stdin(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let (mut stdin, input) = (child.stdin.take(), input.to_owned());
        let write = async move {
            if let Some(stdin) = &mut stdin {
                // A command that reads none of it ends all the same.
                let _ = stdin.write_all(input.as_bytes()).await;
            }
        };
        let done = async { tokio::join!(write, child.wait_with_output()).1 };
        let out = timeout(ENDS_WITHIN, done).await.map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "subline-terminal did not end in time"))??;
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
            each(serde_json::from_slice(&line)?);
        }
    }

    /// `subline-terminal ARGS` run again whenever it ends, its latest line kept.
    fn watch(self: &Arc<Self>, args: Vec<String>) -> Watched {
        let (tx, latest) = watch::channel(None);
        let terminal = self.clone();
        let task = tokio::spawn(async move {
            loop {
                let words: Vec<&str> = args.iter().map(String::as_str).collect();
                if let Err(e) = terminal.each_line(&words, |line| drop(tx.send(Some(Ok(Arc::new(line)))))).await {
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
        let mut shared = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(watched) = shared.upgrade() {
            return watched;
        }
        let watched = Arc::new(self.watch(vec!["ls".into(), "--watch".into()]));
        *shared = Arc::downgrade(&watched);
        watched
    }

    /// The last `rows` rows of session `id`.
    pub fn screen(self: &Arc<Self>, id: u64, rows: usize) -> Watched {
        self.watch(["capture", &format!("#{id}"), "--json", "--watch", "-n", &rows.to_string()].map(str::to_owned).into())
    }

    /// The colours of the settings, as JSON; null when they cannot be had.
    pub async fn colors(&self) -> Value {
        match self.run(&["config", "colors"], "").await {
            Ok(ended) => serde_json::from_str(&ended.out).unwrap_or_default(),
            Err(_) => Value::Null,
        }
    }
}

/// More than the most rows asked for come to.
const LONGEST_LINE: u64 = 64 * 1024 * 1024;
