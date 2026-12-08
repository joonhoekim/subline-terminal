//! What every platform's window does the same way around its view: the daemon's notices read
//! on a thread of their own, a program of the desktop's run apart from the window, and the
//! tests' questions answered (`probe`).

pub mod probe;

use std::{io, process::Command};

use subline_terminal_proto::{self as proto, Notice};

use crate::view::LinkId;

/// Reads the daemon's notices on connection `link` on a thread of its own (`Effect::Listen`).
/// Each goes to `deliver`, then `None` once the connection closed or the daemon went; `deliver`
/// is called on that thread, and takes them to where the view is (`View::heard`).
pub fn listen(link: LinkId, mut stream: proto::Stream, deliver: impl Fn(LinkId, Option<Notice>) + Send + 'static) {
    std::thread::spawn(move || {
        while let Ok(Some(notice)) = proto::read::<Notice>(&mut stream) {
            deliver(link, Some(notice));
        }
        deliver(link, None);
    });
}

/// Starts `command` on its own: the window does not wait for it, and a thread takes its end so
/// that it does not stay behind as a zombie.
pub fn spawn_detached(command: &mut Command) -> io::Result<()> {
    let mut child = command.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use subline_terminal_proto::{self as proto, Notice};

    use super::*;

    #[test]
    fn the_notices_are_delivered_in_order_and_then_the_end() {
        let (mut daemon, window) = proto::Stream::pair().unwrap();
        let (heard, hears) = mpsc::channel();
        listen(LinkId::numbered(7), window, move |link, notice| drop(heard.send((link, notice))));
        proto::write(&mut daemon, &Notice::Title("one".into())).unwrap();
        proto::write(&mut daemon, &Notice::Bell).unwrap();
        drop(daemon);
        let got: Vec<(LinkId, Option<Notice>)> = hears.iter().collect();
        assert_eq!(got, [(LinkId::numbered(7), Some(Notice::Title("one".into()))), (LinkId::numbered(7), Some(Notice::Bell)), (LinkId::numbered(7), None)]);
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_cannot_be_started_is_an_error_and_one_that_can_is_not_waited_for() {
        assert!(spawn_detached(&mut Command::new("/no/such/program/here")).is_err());
        let started = std::time::Instant::now();
        spawn_detached(Command::new("sh").args(["-c", "sleep 2"])).unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }
}
