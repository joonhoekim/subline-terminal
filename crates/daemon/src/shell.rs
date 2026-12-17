//! The shells' start with the terminal's integration after the user's own.

/// What the bash it starts reads before the terminal's part: on macOS what a login bash reads, as
/// Terminal starts one there (a login bash would not read --rcfile), and on Windows as Git Bash's
/// own window starts one; elsewhere ~/.bashrc.
#[cfg(any(target_os = "macos", windows))]
const BASH_START: &str = "# Written by subline-terminald for the bash it starts: what a login bash reads, then the terminal's part.
[ -f /etc/profile ] && . /etc/profile
if [ -f ~/.bash_profile ]; then . ~/.bash_profile
elif [ -f ~/.bash_login ]; then . ~/.bash_login
elif [ -f ~/.profile ]; then . ~/.profile
fi
";
#[cfg(not(any(target_os = "macos", windows)))]
const BASH_START: &str = "# Written by subline-terminald for the bash it starts: your own ~/.bashrc, then the terminal's part.
[ -f ~/.bashrc ] && . ~/.bashrc
";

/// The file bash starts with: [`BASH_START`], then the terminal's integration; written anew by
/// each daemon, next to its socket.
pub fn bash_rc() -> Option<std::path::PathBuf> {
    let path = subline_terminal_proto::paths::local_socket_dir().ok()?.join("bash-rc");
    let text = format!("{BASH_START}{}", subline_terminal_proto::shell_integration::BASH);
    if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
        std::fs::write(&path, text).ok()?;
    }
    Some(path)
}

/// PowerShell's arguments for its integration after the user's profile: given as an encoded
/// command, which no execution policy stops and no quoting bends.
#[cfg(windows)]
pub fn powershell_args() -> Vec<String> {
    use base64::Engine;
    let utf16: Vec<u8> = subline_terminal_proto::shell_integration::POWERSHELL.encode_utf16().flat_map(u16::to_le_bytes).collect();
    ["-NoLogo", "-NoExit", "-EncodedCommand"].map(String::from).into_iter().chain([base64::engine::general_purpose::STANDARD.encode(utf16)]).collect()
}
