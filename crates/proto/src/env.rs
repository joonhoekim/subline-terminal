//! The environment a session's programs are given: what a client sends of its own for the
//! sessions it starts, and the variables that mean something to the daemon and its clients.

use std::path::PathBuf;

/// The settings' `shell` in the environment a client sends, for the daemon to start sessions
/// with; never in a session's own.
pub const SHELL_VAR: &str = "SUBLINE_TERMINAL_SHELL";

/// What a program sets for the programs it runs about its own run, which a session started from
/// one of those does not take over: Claude Code's, which would tell the Claude Code in the
/// session that it runs under another (as its child, which keeps no transcript) and hand it the
/// other's session, process and messaging socket. Its settings (`CLAUDE_CODE_USE_BEDROCK` and
/// the like) are not among them.
pub const RUN_VARS: [&str; 12] = [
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
];

/// A session's [`crate::SessionInfo::id`], in its programs' environment.
pub const ID_VAR: &str = "SUBLINE_TERMINAL_ID";

/// The session this process runs in, by its environment.
pub fn own_session() -> Option<u64> {
    std::env::var(ID_VAR).ok()?.parse().ok()
}

/// Set to 1 in a session's environment when the settings ask for the shell's integration over
/// ssh (`shell_integration.ssh`): bash's integration then wraps `ssh`.
pub const SSH_VAR: &str = "SUBLINE_TERMINAL_SSH";

static SHELL: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
static SSH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the sessions this process's connections start take the integration over ssh.
pub fn set_ssh(on: bool) {
    SSH.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The shell this process's connections ask for (empty: the daemon's own choice).
pub fn set_shell(command: &str) {
    *SHELL.lock().unwrap_or_else(|e| e.into_inner()) = command.trim().to_owned();
}

/// This process's environment as `Request::Environment` carries it, with the shell asked for
/// and without what `subline-terminal claude` gives Claude Code's process alone ([`without_shim`]).
pub fn environment() -> Vec<Vec<u8>> {
    with_shell(without_shim(std::env::vars_os()).into_iter().map(|(k, v)| [os_bytes(&k), b"=".to_vec(), os_bytes(&v)].concat()).collect())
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

/// The variables a `Request::Environment` carries, as `environment` made them.
pub fn parse_environment(vars: &[Vec<u8>]) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    vars.iter()
        .filter_map(|v| {
            let at = v.iter().position(|&b| b == b'=')?;
            Some((os_string(&v[..at]), os_string(&v[at + 1..])))
        })
        .collect()
}

/// `env` with the shell this process asks for in place of any it had, and whether its
/// sessions take the integration over ssh.
pub fn with_shell(mut env: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    let key = format!("{SHELL_VAR}=");
    env.retain(|v| !v.starts_with(key.as_bytes()));
    let shell = SHELL.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if !shell.is_empty() {
        env.push(format!("{key}{shell}").into_bytes());
    }
    let ssh = format!("{SSH_VAR}=");
    env.retain(|v| !v.starts_with(ssh.as_bytes()));
    if SSH.load(std::sync::atomic::Ordering::Relaxed) {
        env.push(format!("{ssh}1").into_bytes());
    }
    env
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
    fn the_shell_asked_for_goes_with_the_environment_in_place_of_one_there() {
        let env = vec![b"A=1".to_vec(), format!("{SHELL_VAR}=old").into_bytes()];
        set_shell(" zsh -l ");
        assert_eq!(with_shell(env.clone()), [b"A=1".to_vec(), format!("{SHELL_VAR}=zsh -l").into_bytes()]);
        set_shell("");
        assert_eq!(with_shell(env), [b"A=1".to_vec()]);
    }

    #[test]
    fn the_environment_sent_reads_back_as_its_variables() {
        let vars = vec![b"A=1".to_vec(), b"B=x=y".to_vec(), b"EMPTY=".to_vec(), b"NOEQUALS".to_vec()];
        let pair = |k: &str, v: &str| (std::ffi::OsString::from(k), std::ffi::OsString::from(v));
        assert_eq!(parse_environment(&vars), [pair("A", "1"), pair("B", "x=y"), pair("EMPTY", "")]);
    }
}
