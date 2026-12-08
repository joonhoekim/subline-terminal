//! The window on each platform: it turns what the system tells it (keys, the pointer, fingers,
//! the input method, the daemon's notices) into calls on core's `View`, does what the view asks
//! of it (`Effect`), and draws the frames the view builds.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use self::windows::run;
#[cfg(target_os = "linux")]
pub use linux::run;
#[cfg(target_os = "macos")]
pub use macos::run;

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn run(_: subline_terminal_core::start::Start) -> Result<(), Box<dyn std::error::Error>> {
    Err("no window here: ls, kill, send and the others without one work".into())
}
