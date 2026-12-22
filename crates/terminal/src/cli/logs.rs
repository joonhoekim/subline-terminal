//! `logs`: where the daemon and the windows write their errors, and the last of them.

use subline_terminal_proto::{log, paths};

use super::Result;

pub fn show(count: usize) -> Result<()> {
    let local = paths::local_socket_path().with_file_name("terminal.log");
    let mut windows = vec![paths::window_log()];
    if windows[0] != local {
        windows.push(local);
    }
    let logs = std::iter::once(("the daemon", paths::daemon_log())).chain(windows.into_iter().map(|path| ("windows", path)));
    for (at, (whose, path)) in logs.enumerate() {
        if at > 0 {
            println!();
        }
        println!("{} ({whose})", path.display());
        match log::tail(&path, count) {
            Ok(None) => println!("  no errors written"),
            Ok(Some(lines)) => lines.iter().for_each(|line| println!("  {line}")),
            Err(err) => println!("  cannot be read: {err}"),
        }
    }
    Ok(())
}
