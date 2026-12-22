//! The shells' integration the daemon gives the sessions it starts, and what it types to them.

use base64::{Engine, engine::general_purpose::STANDARD};

/// bash's integration, which the daemon gives every bash it starts after the user's ~/.bashrc
/// (and `subline-terminal shell-integration bash` prints): prompt marks (OSC 133) and the folder
/// (OSC 7) for jumping between commands and opening new windows there; the prompt itself from
/// `subline-terminal prompt` (the settings' prompt.theme), or as bash had it when that says
/// nothing ("shell"); the last command's status and time for it; a key ([`REDRAW`]) to draw
/// the prompt again; where a command starts and how it ended (133 C, D).
pub const BASH: &str = include_str!("integration.bash");

/// What bash reads at the far end of ssh before the integration: what a login bash reads.
const BASH_FAR_START: &str = "[ -f /etc/profile ] && . /etc/profile
if [ -f ~/.bash_profile ]; then . ~/.bash_profile
elif [ -f ~/.bash_login ]; then . ~/.bash_login
elif [ -f ~/.profile ]; then . ~/.profile
fi
";

/// The command the wrapped `ssh` runs at the far end: bash with the integration when bash and
/// base64 are there, else the login shell as ssh would have started it. The integration goes
/// in the command line, as base64 so that no shell's quoting bends it; nothing is written there.
pub fn ssh_command() -> String {
    let rc = STANDARD.encode(format!("{BASH_FAR_START}{BASH}"));
    format!(
        "command -v bash >/dev/null 2>&1 && command -v base64 >/dev/null 2>&1 && exec env TERM_PROGRAM=subline-terminal bash -c 'exec bash --rcfile <(echo {rc} | base64 -d) -i'; exec \"${{SHELL:-sh}}\" -l"
    )
}

/// PowerShell's integration, which the daemon gives every PowerShell it starts after the user's
/// profile (and `subline-terminal shell-integration powershell` prints): the prompt's marks
/// (OSC 133, with the last command's status, and where a command starts when PSReadLine reads
/// it) and the folder (OSC 7) around the prompt the user has.
pub const POWERSHELL: &str = include_str!("integration.ps1");

/// What the daemon types to a shell at its prompt to have the prompt drawn again.
pub const REDRAW: &[u8] = b"\x1b[57400~";

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn only_the_two_subline_terminal_names_install_the_prompt_hooks() {
        #[cfg(unix)]
        let mut shell = {
            let mut bash = Command::new("bash");
            bash.env_remove("BASH_ENV").env_remove("__st_on").args(["--noprofile", "--norc", "-c"]);
            bash.arg(format!("{BASH}\nif declare -F __st_prompt >/dev/null; then echo active; fi"));
            bash
        };
        #[cfg(windows)]
        let mut shell = {
            let mut powershell = Command::new("powershell.exe");
            powershell.args(["-NoProfile", "-NonInteractive", "-Command"]);
            powershell.arg(format!("{POWERSHELL}\nif ($global:__st_on) {{ 'active' }}"));
            powershell
        };
        for (program, expected) in [
            ("subline-terminal", "active"),
            (crate::env::TERM_PROGRAM, "active"),
            ("subline-terminal+other", ""),
            ("subline-terminal+kitty-extra", ""),
            ("kitty", ""),
        ] {
            let output = match shell.env("TERM_PROGRAM", program).output() {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    eprintln!("skipped: {:?} not found", shell.get_program());
                    return;
                }
                result => result.unwrap(),
            };
            assert!(output.status.success(), "{program}: {}", String::from_utf8_lossy(&output.stderr));
            assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), expected, "{program}");
        }
    }

    #[test]
    fn the_far_ends_bash_reads_what_a_login_bash_does_and_then_the_integration() {
        let command = ssh_command();
        assert!(command.contains("exec env TERM_PROGRAM=subline-terminal bash "));
        let rc = command.split("<(echo ").nth(1).and_then(|rest| rest.split(' ').next()).expect("the file bash is given");
        assert!(rc.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b)), "nothing a shell would read as its own");
        assert_eq!(String::from_utf8(STANDARD.decode(rc).unwrap()).unwrap(), format!("{BASH_FAR_START}{BASH}"));
    }
}
