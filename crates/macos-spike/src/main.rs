//! A spike for the macOS window (docs/plan.md S2): a view of its own as the input method's
//! client, logging every call the input method makes, so Hangul composition can be checked
//! before the real window is written on it. Not part of the terminal.

#[cfg(target_os = "macos")]
mod ime;
#[cfg(target_os = "macos")]
mod keyboard;

fn main() {
    #[cfg(target_os = "macos")]
    ime::main();
}
