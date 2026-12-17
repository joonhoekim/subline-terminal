//! `remote HOST [COMMAND...]`: a command, or a window, on another machine's daemon through ssh
//! ([`proto::remote`]).

use std::{error::Error, process::Command};

use subline_terminal_proto as proto;

/// Reaches `host` with ssh in this terminal first ([`proto::remote::reach`]), then runs this
/// program again on `words` with [`proto::remote::VAR`] naming `host`, and ends as that does.
pub fn run(host: &str, words: &[&str]) -> Result<i32, Box<dyn Error>> {
    proto::remote::reach(host)?;
    let mut again = Command::new(std::env::current_exe()?);
    again.args(words).env(proto::remote::VAR, host);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(again.exec().into())
    }
    #[cfg(windows)]
    {
        Ok(again.status()?.code().unwrap_or(1))
    }
}
