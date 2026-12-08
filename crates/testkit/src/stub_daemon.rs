//! A daemon of another protocol, as far as a client can tell: it answers every hello with that
//! protocol and nothing else. The example `stub-daemon` runs one as a process of its own, for
//! tests that end it.

use std::path::{Path, PathBuf};

use subline_terminal_proto::{self as proto, Listener, Notice, Request, compat::BASELINE};

/// The protocol before the first published one: a daemon that speaks it cannot be asked to hot
/// restart.
pub const UNPUBLISHED: u32 = BASELINE - 1;

/// Answers on `listener` as a daemon of protocol `version` for as long as it is there; `asked`
/// is given every request a client sent.
pub fn serve(listener: Listener, version: u32, mut asked: impl FnMut(Request)) {
    for mut stream in listener.incoming().flatten() {
        while let Ok(Some(request)) = proto::read::<Request>(&mut stream) {
            let hello = matches!(request, Request::Hello { .. });
            asked(request);
            if hello && proto::write(&mut stream, &Notice::Hello { version, build: "stub".into() }).is_err() {
                break;
            }
        }
    }
}

/// The example `stub-daemon` built beside `built`, a program of this workspace's build; built
/// now when it is not there. `stub-daemon SOCKET [PROTOCOL]` answers on SOCKET until it is
/// ended, as a daemon of [`UNPUBLISHED`] when no protocol is given.
pub fn program(built: &Path) -> PathBuf {
    let program = built.with_file_name("examples").join(format!("stub-daemon{}", std::env::consts::EXE_SUFFIX));
    if !program.is_file() {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let made =
            std::process::Command::new(cargo).args(["build", "-p", "subline-terminal-testkit", "--example", "stub-daemon"]).status().is_ok_and(|s| s.success());
        assert!(made, "building the example stub-daemon");
    }
    program
}
