//! The environment a session's programs are given: what a client sends of its own for the
//! sessions it starts, and the variables that mean something to the daemon and its clients.

use std::path::PathBuf;

use crate::SessionId;

/// Some programs look for the graphics protocol in TERM_PROGRAM instead of
/// querying the terminal. Keep TERM on the widely available xterm terminfo.
pub const TERM_PROGRAM: &str = "subline-terminal+kitty";

/// The settings' `shell` in the environment a client sends, for the daemon to start sessions
/// with; never in a session's own.
pub const SHELL_VAR: &str = "SUBLINE_TERMINAL_SHELL";

/// What a program sets for the programs it runs about its own run, which a session started from
/// one of those does not take over (with [`RUN_VAR_PREFIXES`]; [`is_run_var`] asks both).
///
/// - Claude Code's would tell the Claude Code in the session that it runs under another (as its
///   child, which keeps no transcript) and hand it the other's session, process and messaging
///   socket.
/// - Codex's, Gemini CLI's and OpenCode's would tell a hook in the session that another agent's
///   tool started it ([`AGENT_TOOL_VARS`]).
/// - Orca's name the Orca agent, pane and workspace a process belongs to, and hand it that
///   agent's tokens: an `orca` command in the session would send and take that agent's mail, and
///   a Claude Code in it would report its status as that pane's (through the hooks Orca installs
///   for every Claude Code). They are the inherited identity Orca 1.4.300 removes from its own
///   environment when it starts, and may change with Orca's version.
///
/// The programs' settings stay: `CLAUDE_CODE_USE_BEDROCK` and the like, `ORCA_CLI_COMMAND`,
/// `ORCA_USER_DATA_PATH`, the Orca a command reaches (`ORCA_ENVIRONMENT`), and
/// `ORCA_STRUCTURED_SESSION`, which names no agent and makes `orca` refuse to guess from the
/// folder which Orca pane it speaks for.
pub const RUN_VARS: [&str; 34] = [
    "AI_AGENT",
    "CLAUDECODE",
    "CLAUDE_CODE_CHILD_NOTES_DIR",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_EFFORT",
    "CLAUDE_PID",
    "CODEX_THREAD_ID",
    "GEMINI_CLI",
    "OPENCODE_TERMINAL",
    "ORCA_ACP_DIRECT_MCP_AGENT",
    "ORCA_AGENT_LAUNCH",
    "ORCA_AGENT_LAUNCH_TOKEN",
    "ORCA_AGENT_PANE",
    "ORCA_AGENT_SESSION_ID",
    "ORCA_AGENT_SESSION_SPAWN_TOKEN",
    "ORCA_AGENT_SESSION_TOOL_TOKEN",
    "ORCA_BOT_TOOLS_TOKEN",
    "ORCA_CLAUDE_AGENT_STATUS_SETTINGS",
    "ORCA_CLAUDE_HOOK_PLUGIN_DIR",
    "ORCA_MCP_TOKEN",
    "ORCA_PANE_KEY",
    "ORCA_PROJECT_GROUP_ID",
    "ORCA_SHARED_TOOL_PROCESS_PROVIDER",
    "ORCA_TAB_ID",
    "ORCA_TERMINAL_HANDLE",
    "ORCA_WORKSPACE_ID",
    "ORCA_WORKSPACE_ROOT",
    "ORCA_WORKTREE_ID",
];

/// Of [`RUN_VARS`], what Claude Code, Codex, Gemini CLI and OpenCode set for the commands their
/// tools run. A program that has one was started by an agent, not at the terminal.
pub const AGENT_TOOL_VARS: [&str; 4] = ["CLAUDECODE", "CODEX_THREAD_ID", "GEMINI_CLI", "OPENCODE_TERMINAL"];

/// The beginnings of the names of more of [`RUN_VARS`]: Orca's hook endpoint and token for a
/// pane's agent, its agent teams, and the orchestration host the agent was started by.
pub const RUN_VAR_PREFIXES: [&str; 3] = ["ORCA_AGENT_HOOK_", "ORCA_AGENT_TEAMS_", "ORCA_ORCHESTRATION_COMPATIBILITY_"];

/// Whether a session leaves out the variable `name` ([`RUN_VARS`], [`RUN_VAR_PREFIXES`]). The
/// name is matched as written: Windows, whose names ignore case, asks with it in capitals.
pub fn is_run_var(name: &str) -> bool {
    RUN_VARS.contains(&name) || RUN_VAR_PREFIXES.iter().any(|p| name.starts_with(p))
}

/// A session's [`crate::SessionInfo::id`], in its programs' environment.
pub const ID_VAR: &str = "SUBLINE_TERMINAL_ID";

/// A session's name as it was when its program started, in the program's environment.
pub const NAME_VAR: &str = "SUBLINE_TERMINAL_SESSION";

/// The session this process runs in, by its environment.
pub fn own_session() -> Option<SessionId> {
    std::env::var(ID_VAR).ok()?.parse().ok()
}

/// Set to 1 in a session's environment when the settings ask for the shell's integration over
/// ssh (`shell_integration.ssh`): bash's integration then wraps `ssh`.
pub const SSH_VAR: &str = "SUBLINE_TERMINAL_SSH";

/// What a connection tells the daemon of the sessions it starts ([`crate::Request::Environment`]):
/// the settings' part, and whose variables they go with. A client makes one from its settings
/// for each connection it opens.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionEnv {
    /// The settings' `shell`, a command line; empty leaves the choice to the daemon.
    pub shell: String,
    /// The settings' `shell_integration.ssh`: the sessions' shells take the integration along
    /// over ssh.
    pub ssh: bool,
    /// The variables (`KEY=value` each, as [`process_vars`] gives them) when they are not this
    /// process's own: those of the process a window was opened for.
    pub given: Option<Vec<Vec<u8>>>,
}

impl SessionEnv {
    /// The variables as `Request::Environment` carries them: those given, else this process's,
    /// with [`SHELL_VAR`] and [`SSH_VAR`] as the settings say in place of any among them.
    pub fn vars(&self) -> Vec<Vec<u8>> {
        let mut vars = self.given.clone().unwrap_or_else(process_vars);
        let (shell, ssh) = (format!("{SHELL_VAR}="), format!("{SSH_VAR}="));
        vars.retain(|v| !v.starts_with(shell.as_bytes()) && !v.starts_with(ssh.as_bytes()));
        let command = self.shell.trim();
        if !command.is_empty() {
            vars.push(format!("{shell}{command}").into_bytes());
        }
        if self.ssh {
            vars.push(format!("{ssh}1").into_bytes());
        }
        vars
    }
}

/// This process's environment, `KEY=value` each, without what `subline-terminal claude` gives
/// Claude Code's process alone ([`without_shim`]).
pub fn process_vars() -> Vec<Vec<u8>> {
    without_shim(std::env::vars_os()).into_iter().map(|(k, v)| [os_bytes(&k), b"=".to_vec(), os_bytes(&v)].concat()).collect()
}

/// The folder of the link `subline-terminal claude` puts first on Claude Code's PATH as `tmux`.
pub fn shim_dir() -> Option<PathBuf> {
    Some(crate::paths::socket_path().parent()?.join("tmux-shim"))
}

/// `vars` without what `subline-terminal claude` gives Claude Code's process alone, which the
/// programs it starts inherit: `TMUX` when it names this daemon's socket and `TMUX_PANE` with
/// it, and the shim's folder on `PATH`. A program in a session started from them would take
/// itself for one in that tmux pane. A `TMUX` of a real tmux stays.
pub fn without_shim(vars: impl IntoIterator<Item = (std::ffi::OsString, std::ffi::OsString)>) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    let mut vars: Vec<_> = vars.into_iter().collect();
    let socket = crate::paths::socket_path();
    let ours = vars.iter().any(|(k, v)| k == "TMUX" && v.to_string_lossy().split(',').next().is_some_and(|s| std::path::Path::new(s) == socket));
    if ours {
        vars.retain(|(k, _)| k != "TMUX" && k != "TMUX_PANE");
    }
    if let Some(shim) = shim_dir() {
        for (_, v) in vars.iter_mut().filter(|(k, _)| k == "PATH") {
            if let Ok(path) = std::env::join_paths(std::env::split_paths(v).filter(|p| *p != shim)) {
                *v = path;
            }
        }
    }
    vars
}

/// The variables a `Request::Environment` carries, as [`SessionEnv::vars`] made them.
pub fn parse_environment(vars: &[Vec<u8>]) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    vars.iter()
        .filter_map(|v| {
            let at = v.iter().position(|&b| b == b'=')?;
            Some((os_string(&v[..at]), os_string(&v[at + 1..])))
        })
        .collect()
}

/// The bytes of an OS string as `Request::Environment` carries them: as they are on Unix, UTF-8
/// on Windows.
pub fn os_bytes(s: &std::ffi::OsStr) -> Vec<u8> {
    #[cfg(unix)]
    return std::os::unix::ffi::OsStrExt::as_bytes(s).to_owned();
    #[cfg(windows)]
    return s.to_string_lossy().into_owned().into_bytes();
}

pub fn os_string(bytes: &[u8]) -> std::ffi::OsString {
    #[cfg(unix)]
    return <std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(bytes).to_owned();
    #[cfg(windows)]
    return String::from_utf8_lossy(bytes).into_owned().into();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agents_identity_is_a_run_var_and_a_programs_settings_are_not() {
        for name in [
            "CLAUDECODE",
            "CODEX_THREAD_ID",
            "GEMINI_CLI",
            "OPENCODE_TERMINAL",
            "ORCA_AGENT_SESSION_ID",
            "ORCA_TERMINAL_HANDLE",
            "ORCA_PANE_KEY",
            "ORCA_AGENT_HOOK_PORT",
            "ORCA_AGENT_TEAMS_SHIM_BIN",
        ] {
            assert!(is_run_var(name), "{name}");
        }
        assert!(AGENT_TOOL_VARS.iter().all(|v| is_run_var(v)));
        for name in [
            "CLAUDE_CODE_USE_BEDROCK",
            "ORCA_STRUCTURED_SESSION",
            "ORCA_CLI_COMMAND",
            "ORCA_USER_DATA_PATH",
            "ORCA_ENVIRONMENT",
            "ORCA_AGENT_HOOK",
            "orca_pane_key",
            "PATH",
        ] {
            assert!(!is_run_var(name), "{name}");
        }
    }

    #[test]
    fn what_subline_terminal_claude_gave_its_process_is_not_handed_on_but_a_real_tmuxs_is() {
        let var = |k: &str, v: &std::ffi::OsStr| (std::ffi::OsString::from(k), v.to_owned());
        let shim = shim_dir().unwrap();
        let path = std::env::join_paths([shim.clone(), "/bin".into(), shim]).unwrap();
        let mut ours = crate::paths::socket_path().into_os_string();
        ours.push(",42,0");
        let given = [var("TMUX", &ours), var("TMUX_PANE", "%3".as_ref()), var("PATH", &path), var("HOME", "/h".as_ref())];
        assert_eq!(without_shim(given.clone()), [var("PATH", "/bin".as_ref()), var("HOME", "/h".as_ref())]);
        let real = [var("TMUX", "/tmp/tmux-1/default,42,0".as_ref()), var("TMUX_PANE", "%3".as_ref())];
        assert_eq!(without_shim(real.clone()), real);
    }

    #[test]
    fn the_settings_shell_and_ssh_go_with_the_variables_in_place_of_those_there() {
        let given = Some(vec![b"A=1".to_vec(), format!("{SHELL_VAR}=old").into_bytes(), format!("{SSH_VAR}=1").into_bytes()]);
        let env = SessionEnv { shell: " zsh -l ".into(), ssh: false, given: given.clone() };
        assert_eq!(env.vars(), [b"A=1".to_vec(), format!("{SHELL_VAR}=zsh -l").into_bytes()]);
        let env = SessionEnv { shell: String::new(), ssh: true, given };
        assert_eq!(env.vars(), [b"A=1".to_vec(), format!("{SSH_VAR}=1").into_bytes()]);
    }

    #[test]
    fn without_variables_given_the_process_own_go() {
        let vars = SessionEnv { shell: "fish".into(), ..SessionEnv::default() }.vars();
        assert_eq!(vars.last().unwrap(), &format!("{SHELL_VAR}=fish").into_bytes());
        assert_eq!(vars[..vars.len() - 1], process_vars().into_iter().filter(|v| !v.starts_with(SHELL_VAR.as_bytes())).collect::<Vec<_>>());
    }

    #[test]
    fn the_environment_sent_reads_back_as_its_variables() {
        let vars = vec![b"A=1".to_vec(), b"B=x=y".to_vec(), b"EMPTY=".to_vec(), b"NOEQUALS".to_vec()];
        let pair = |k: &str, v: &str| (std::ffi::OsString::from(k), std::ffi::OsString::from(v));
        assert_eq!(parse_environment(&vars), [pair("A", "1"), pair("B", "x=y"), pair("EMPTY", "")]);
    }
}
