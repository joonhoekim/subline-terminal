//! Spikes for the macOS window (docs/plan.md), to check what is hardest before the real window
//! is written on it. Not part of the terminal.
//!
//! - `macos-spike ime [LOG]` (S2): a view of its own as the input method's client, logging
//!   every call the input method makes, to check Hangul composition.
//! - `macos-spike draw [LOG] [POINTS]` (S3): cells drawn with Metal through the terminal's
//!   own font code.

#[cfg(target_os = "macos")]
mod draw;
#[cfg(target_os = "macos")]
#[path = "../../terminal/src/font.rs"]
mod font;
#[cfg(target_os = "macos")]
mod ime;
#[cfg(target_os = "macos")]
mod keyboard;

#[cfg(target_os = "macos")]
static LOG: std::sync::OnceLock<(std::time::Instant, std::sync::Mutex<Option<std::fs::File>>)> = std::sync::OnceLock::new();

/// A line to stderr and the log file, with the seconds since the start.
#[cfg(target_os = "macos")]
fn log(line: impl AsRef<str>) {
    use std::io::Write;
    let (start, file) = LOG.get_or_init(|| (std::time::Instant::now(), std::sync::Mutex::new(None)));
    let line = format!("{:8.3} {}", start.elapsed().as_secs_f64(), line.as_ref());
    eprintln!("{line}");
    if let Ok(mut file) = file.lock()
        && let Some(file) = file.as_mut()
    {
        let _ = writeln!(file, "{line}");
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let mode = args.first().map(String::as_str).unwrap_or("ime");
        let path = args.get(1).cloned().unwrap_or_else(|| format!("macos-spike-{mode}.log"));
        LOG.get_or_init(|| (std::time::Instant::now(), std::sync::Mutex::new(std::fs::File::create(&path).ok())));
        log(format!("{mode}, log in {path}"));
        match mode {
            "draw" => draw::main(args.get(2).and_then(|p| p.parse().ok()).unwrap_or(13.0)),
            _ => ime::main(),
        }
    }
}
