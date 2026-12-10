//! `subline-terminal prompt`: the prompt of the shell it is called from, as the settings' theme
//! draws it.

use std::path::Path;

use subline_terminal_core::{
    config::Config,
    prompt::{self, Context},
};

use super::words::{Opt, options};

#[cfg(windows)]
fn local_time() -> String {
    // Safety: GetLocalTime fills the struct given.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        t
    };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}

#[cfg(unix)]
fn local_time() -> String {
    // Safety: localtime_r fills the struct given from the time given.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return String::new();
        }
        format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
    }
}

/// As the shell's environment says; the last command's status and time given.
fn here(status: i32, duration_ms: Option<u64>) -> Context {
    let cwd = std::env::var("PWD").ok().or_else(|| std::env::current_dir().ok().map(|p| p.display().to_string())).unwrap_or_default();
    let host = std::env::var_os("SSH_CONNECTION").map(|_| {
        let user = std::env::var("USER").unwrap_or_default();
        #[cfg(windows)]
        let host = std::env::var("COMPUTERNAME").unwrap_or_default();
        #[cfg(unix)]
        let mut name = [0u8; 256];
        // Safety: gethostname writes at most the length given into the buffer.
        #[cfg(unix)]
        let host = if unsafe { libc::gethostname(name.as_mut_ptr().cast(), name.len()) } == 0 {
            String::from_utf8_lossy(&name[..name.iter().position(|&b| b == 0).unwrap_or(0)]).into_owned()
        } else {
            String::new()
        };
        format!("{user}@{host}")
    });
    Context {
        git: prompt::git_branch(Path::new(&cwd)),
        cwd,
        home: std::env::var("HOME").unwrap_or_default(),
        status,
        duration_ms,
        time: local_time(),
        session: std::env::var(subline_terminal_proto::env::NAME_VAR).ok().filter(|s| !s.is_empty()),
        host,
    }
}

/// The PS1 of the settings' prompt.theme for `prompt --status N --duration MS`; nothing for
/// "shell", the prompt bash has.
pub fn ps1(args: &[&str]) -> String {
    let asked = options(args, &[Opt::value(&["--status"]), Opt::value(&["--duration"])]);
    let arg = |name| asked.as_ref().and_then(|o| o.value(name));
    let (config, _) = Config::load();
    let Some(theme) = prompt::theme(&config.prompt_theme) else { return String::new() };
    let status = arg("--status").and_then(|s| s.parse().ok()).unwrap_or(0);
    let duration = arg("--duration").and_then(|s| s.parse().ok());
    prompt::render(&theme, &here(status, duration))
}
