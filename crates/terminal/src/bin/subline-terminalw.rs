//! subline-terminalw: what the Start menu and Explorer open on Windows. A program of the window
//! subsystem, it starts the subline-terminal beside it with the same arguments and no console,
//! its messages into `terminal.log` beside the daemon's socket, and ends.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() {
    use std::os::windows::process::CommandExt;

    use windows_sys::Win32::{
        System::Threading::CREATE_NO_WINDOW,
        UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow},
    };

    let Ok(exe) = std::env::current_exe() else { return };
    let mut terminal = std::process::Command::new(exe.with_file_name("subline-terminal.exe"));
    terminal.args(std::env::args_os().skip(1)).creation_flags(CREATE_NO_WINDOW).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null());
    if let Ok(log) = subline_terminal_proto::paths::terminal_log() {
        terminal.stderr(log);
        if std::env::var_os("RUST_BACKTRACE").is_none() {
            terminal.env("RUST_BACKTRACE", "1");
        }
    }
    // Safety: a plain call; the window may come to the front as this program's would.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    let _ = terminal.spawn();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("subline-terminalw is for Windows: run subline-terminal");
    std::process::exit(2);
}
