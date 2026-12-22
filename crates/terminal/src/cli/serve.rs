//! `serve`: the page for a phone's browser, which a program of its own serves
//! (`subline-terminal-gateway`, in `crates/gateway`). An installation may do without it.

use std::{io::ErrorKind, path::PathBuf, process::Command};

use super::Result;

/// The gateway beside this program, else the one on PATH.
fn program() -> PathBuf {
    let name = format!("subline-terminal-gateway{}", std::env::consts::EXE_SUFFIX);
    let own = std::env::current_exe().and_then(|exe| exe.canonicalize()).ok();
    own.and_then(|exe| Some(exe.parent()?.join(&name))).filter(|p| p.is_file()).unwrap_or_else(|| name.into())
}

/// `words` handed to the gateway, which takes this process's place where there is a way.
pub fn run(words: &[&str]) -> Result<i32> {
    let mut command = Command::new(program());
    command.args(words);
    #[cfg(unix)]
    let e = std::os::unix::process::CommandExt::exec(&mut command);
    #[cfg(not(unix))]
    let e = match command.status() {
        Ok(status) => return Ok(status.code().unwrap_or(1)),
        Err(e) => e,
    };
    Err(match e.kind() {
        ErrorKind::NotFound => "subline-terminal-gateway is not installed: it serves the page, and is a program beside subline-terminal".into(),
        _ => format!("{}: {e}", command.get_program().display()).into(),
    })
}
