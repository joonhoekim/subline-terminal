//! The shells' integration the daemon gives the sessions it starts, and what it types to them.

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
    let rc = base64(format!("{BASH_FAR_START}{BASH}").as_bytes());
    format!(
        "command -v bash >/dev/null 2>&1 && command -v base64 >/dev/null 2>&1 && exec env TERM_PROGRAM=subline-terminal bash -c 'exec bash --rcfile <(echo {rc} | base64 -d) -i'; exec \"${{SHELL:-sh}}\" -l"
    )
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() { TABLE[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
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
    #[test]
    fn base64_pads_what_does_not_fill_three_bytes() {
        let text = |s: &str| super::base64(s.as_bytes());
        assert_eq!([text(""), text("f"), text("fo"), text("foo"), text("foob")], ["", "Zg==", "Zm8=", "Zm9v", "Zm9vYg=="]);
    }
}
