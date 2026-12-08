//! `stub-daemon SOCKET [PROTOCOL]`: a daemon of another protocol on SOCKET, as far as a hello
//! tells, until it is ended; without PROTOCOL, the one before the first published. For the tests
//! of what the commands and the install scripts do about one
//! (`subline_terminal_testkit::stub_daemon`).

use subline_terminal_proto::Listener;
use subline_terminal_testkit::stub_daemon;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (socket, version) = match args.as_slice() {
        [socket] => (socket, Some(stub_daemon::UNPUBLISHED)),
        [socket, version] => (socket, version.parse().ok()),
        _ => (&String::new(), None),
    };
    let Some(version) = version else {
        eprintln!("usage: stub-daemon SOCKET [PROTOCOL]");
        std::process::exit(2);
    };
    match Listener::bind(socket) {
        Ok(listener) => stub_daemon::serve(listener, version, |_| {}),
        Err(err) => {
            eprintln!("stub-daemon: {socket}: {err}");
            std::process::exit(1);
        }
    }
}
