//! `hook AGENT`, for the hooks of Claude Code, Codex, Gemini CLI and OpenCode: what the agent
//! does in a session, told as the commands any program has (`status`, `say`, `peers`). Each
//! agent's events are in a module of its own; what connects them is in `setup`.

mod claude;
mod codex;
mod gemini;
mod jsonc;
mod opencode;
pub mod setup;

use std::{
    io::Read,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};
use subline_terminal_core::config::Config;
use subline_terminal_proto::{self as proto, Activity, Decision, Permission, Question, Request, SessionId, Teller};

use super::list::{all, own_in};
use super::peers::peers_told;
use super::status::{Beside, Note, last_lines, set_own, set_said};

/// An agent whose hook events are known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    Claude,
    Codex,
    Gemini,
    OpenCode,
}

impl Agent {
    pub const ALL: [Self; 4] = [Self::Claude, Self::Codex, Self::Gemini, Self::OpenCode];

    /// Its command's name, which `hook` takes.
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Gemini => "gemini",
            Self::OpenCode => "opencode",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.name() == name)
    }

    /// What its event `input` is, told from the folder `here`.
    fn event(self, input: &Value, here: &Path) -> Hook {
        match self {
            Self::Claude => claude::event(input, here),
            Self::Codex => codex::event(input, here),
            Self::Gemini => gemini::event(input, here),
            Self::OpenCode => opencode::event(input, here),
        }
    }

    fn beside(self, input: &Value) -> Beside {
        match self {
            Self::Claude => claude::tells_beside(input),
            Self::Codex => beside(input, "codex resume"),
            Self::Gemini => beside(input, "gemini --resume"),
            Self::OpenCode => beside(input, "opencode --session"),
        }
    }

    /// Whether this process is the hook of the agent at the session's terminal: not of one that
    /// another agent's tool started, nor of a server that several windows share.
    fn at_terminal(self) -> bool {
        match self {
            Self::Claude => claude::at_terminal(std::env::var("CLAUDE_CODE_ENTRYPOINT").ok().as_deref()),
            Self::Codex => !started_by_agent() && !codex::in_shared_server(),
            Self::Gemini | Self::OpenCode => !started_by_agent(),
        }
    }

    /// What it asks to be allowed or answered at `input`, of one whose hook can return that:
    /// Codex shows its own prompt only after the hook, and Gemini CLI takes no decision.
    fn asks(self, input: &Value) -> Option<Asks> {
        match self {
            Self::Claude => claude::asks(input),
            Self::OpenCode => opencode::asks(input),
            Self::Codex | Self::Gemini => None,
        }
    }

    /// `decision` as its hook prints it.
    fn decided(self, input: &Value, decision: &Decision) -> Value {
        match self {
            Self::OpenCode => opencode::decided(input, decision),
            _ => claude::decided(input, decision),
        }
    }

    /// The requests over by the event `input`. OpenCode's plugin ends the hook that holds one.
    fn over(self, input: &Value) -> Option<Over> {
        match self {
            Self::Claude => claude::over(input),
            _ => None,
        }
    }

    /// `text` as the agent takes it from its hook into the prompt's context.
    fn context(self, input: &Value, text: String) -> String {
        match self {
            Self::Gemini if !text.is_empty() => {
                json!({ "hookSpecificOutput": { "hookEventName": input["hook_event_name"], "additionalContext": text } }).to_string()
            }
            _ => text,
        }
    }
}

/// Whether the environment is that of a command an agent's tool runs: the agents mark it so,
/// and leave their hooks without the mark.
fn started_by_agent() -> bool {
    proto::env::AGENT_TOOL_VARS.iter().any(|v| std::env::var_os(v).is_some())
}

/// What a hook event is, in the commands any program can use: `status` (`Some(None)` for
/// `status clear`), `peers` (`Some(true)` for `--changed`), and `say` (empty for none).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Hook {
    pub status: Option<Option<(Activity, Note)>>,
    pub peers: Option<bool>,
    pub say: Option<String>,
    /// The agent took what was typed: a prompt, or the command that clears the conversation.
    pub taken: bool,
}

impl Hook {
    /// The session came to `state`, its note as it was.
    fn at(state: Activity) -> Self {
        Self { status: Some(Some((state, Note::Keep))), ..Self::default() }
    }

    /// The conversation begins: at rest, nothing noted, the other sessions told.
    fn starts(input: &Value) -> Self {
        let taken = input["source"] == "clear";
        Self { status: Some(Some((Activity::Idle, Note::Set(String::new())))), peers: Some(false), say: Some(String::new()), taken }
    }

    /// A prompt was taken: at work on something new.
    fn prompted(input: &Value) -> Self {
        Self { status: Some(Some((Activity::Busy, Note::Set(String::new())))), peers: Some(true), say: asked(input), taken: true }
    }

    /// A tool wrote `files`, or none.
    fn wrote(files: Vec<String>, here: &Path) -> Self {
        let note = if files.is_empty() { Note::Keep } else { Note::Edited(files, here.to_owned()) };
        Self { status: Some(Some((Activity::Busy, note))), ..Self::default() }
    }

    /// The agent ends.
    fn ends() -> Self {
        Self { status: Some(None), say: Some(String::new()), ..Self::default() }
    }

    fn saying(self, say: Option<String>) -> Self {
        Self { say, ..self }
    }
}

/// A permission or a question an event asks for: [`Permission`]'s members of the agent's.
#[derive(Debug, PartialEq, Eq)]
pub struct Asks {
    pub tool: String,
    pub input: String,
    pub always: Vec<String>,
    pub questions: Vec<Question>,
}

/// Which of a session's requests an event shows to be over.
#[derive(Debug, PartialEq, Eq)]
pub enum Over {
    All,
    /// Those for this tool with this input.
    Tool(String, String),
}

/// The member `key` of `input` when it is text with anything in it.
fn text(input: &Value, key: &str) -> Option<String> {
    input[key].as_str().filter(|t| !t.trim().is_empty()).map(str::to_owned)
}

/// The prompt's last lines as a session shows them.
fn asked(input: &Value) -> Option<String> {
    text(input, "prompt").map(|asked| last_lines(&asked).iter().map(|line| format!("› {line}\n")).collect())
}

/// What a tool is to do with `input`, in a line: its command, file or address, else its input.
fn does(tool: &str, input: &Value) -> String {
    let named = ["command", "file_path", "notebook_path", "path", "url", "query", "pattern"].iter().find_map(|k| text(input, k));
    match named.or_else(|| input.as_object().filter(|o| !o.is_empty()).map(|_| input.to_string())) {
        Some(what) => format!("{tool}: {what}"),
        None => tool.to_owned(),
    }
}

/// What an event tells beside the status: the folder the agent works in, its transcript, and
/// the command that opens the conversation again, `resume` and the conversation's id.
fn beside(input: &Value, resume: &str) -> Beside {
    Beside {
        dir: text(input, "cwd").map(PathBuf::from),
        transcript: text(input, "transcript_path"),
        resume: text(input, "session_id").map(|id| format!("{resume} {id}")),
        taken: false,
        background: None,
    }
}

/// The longest event read: one is a tool's input and output at most.
const LONGEST: u64 = 32 << 20;

/// `hook AGENT`: the event on stdin, done as `status`, `say` and `peers` would. Outside a
/// session, or with no daemon, nothing; it never fails, which would stop the agent.
pub fn run(agent: Agent) {
    if proto::env::own_session().is_none() && std::env::var_os(proto::env::NAME_VAR).is_none() {
        return;
    }
    if !agent.at_terminal() {
        return;
    }
    let Ok(list) = all() else { return };
    let mut bytes = Vec::new();
    let _ = std::io::stdin().take(LONGEST).read_to_end(&mut bytes);
    let input: Value = serde_json::from_slice(&bytes).unwrap_or_default();
    let here = input["cwd"].as_str().map(PathBuf::from).or_else(|| std::env::current_dir().ok()).unwrap_or_default();
    let hook = agent.event(&input, &here);
    if let Some(status) = hook.status {
        let _ = set_own(&list, status, Teller::Hook, Beside { taken: hook.taken, ..agent.beside(&input) });
    }
    if let (Some(said), Some(id)) = (&hook.say, own_in(&list)) {
        let _ = set_said(id, said);
    }
    if let (Some(changed), Ok(list)) = (hook.peers, all()) {
        print!("{}", agent.context(&input, peers_told(&list, &here, changed)));
    }
    let Some(own) = own_in(&list) else { return };
    if let Some(over) = agent.over(&input).filter(|_| list.iter().any(|s| s.id == own && !s.permissions.is_empty())) {
        let only = match over {
            Over::All => None,
            Over::Tool(tool, input) => Some((tool, input)),
        };
        let _ = super::connect().map(|mut daemon| super::acted(&mut daemon, &Request::PermissionsOver { session: own, only }));
    }
    if let Some(asks) = agent.asks(&input).filter(|_| Config::load().0.holds_permissions())
        && let Some(decision) = hold(agent, own, asks, folder(&input))
    {
        println!("{}", agent.decided(&input, &decision));
    }
}

/// What was decided on `asks` of session `session` from elsewhere; none when nothing was, and
/// the agent asks as it would without a hook.
fn hold(agent: Agent, session: SessionId, asks: Asks, cwd: Option<String>) -> Option<Decision> {
    let Asks { tool, input, always, questions } = asks;
    super::permissions::hold(&Permission { session, agent: agent.name().into(), tool, input, always, questions, cwd })
}

/// The folder a tool of the event `input` is to run in. One that is not whole says nothing.
fn folder(input: &Value) -> Option<String> {
    text(input, "cwd").filter(|dir| Path::new(dir).is_absolute())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_tells_the_conversation_with_the_command_that_opens_it_again() {
        let input = json!({ "cwd": "/r", "transcript_path": null, "session_id": "7" });
        let resume = |agent: Agent| agent.beside(&input).resume.unwrap();
        assert_eq!(Agent::ALL.map(resume), ["claude --resume 7", "codex resume 7", "gemini --resume 7", "opencode --session 7"]);
        assert_eq!(Agent::Codex.beside(&input).transcript, None);
    }

    #[test]
    fn the_folder_of_a_request_is_a_whole_path_or_none() {
        let here = std::env::temp_dir().to_string_lossy().into_owned();
        assert_eq!(folder(&json!({ "cwd": here })), Some(here));
        for none in [json!({}), json!({ "cwd": "" }), json!({ "cwd": "~/a" }), json!({ "cwd": 1 })] {
            assert_eq!(folder(&none), None, "{none}");
        }
    }

    #[test]
    fn only_gemini_takes_what_the_hook_prints_as_json() {
        let input = json!({ "hook_event_name": "BeforeAgent" });
        assert_eq!(Agent::Codex.context(&input, "others".into()), "others");
        let printed: Value = serde_json::from_str(&Agent::Gemini.context(&input, "others\n".into())).unwrap();
        assert_eq!(printed, json!({ "hookSpecificOutput": { "hookEventName": "BeforeAgent", "additionalContext": "others\n" } }));
        assert_eq!(Agent::Gemini.context(&input, String::new()), "", "nothing to tell is no JSON");
    }

    #[test]
    fn what_a_tool_does_is_its_command_its_file_or_its_input() {
        assert_eq!(does("Bash", &json!({ "command": "make", "description": "build" })), "Bash: make");
        assert_eq!(does("Edit", &json!({ "file_path": "/r/a" })), "Edit: /r/a");
        assert_eq!(does("mcp__x", &json!({ "n": 1 })), "mcp__x: {\"n\":1}");
        assert_eq!(does("Stop", &json!({})), "Stop");
    }
}
