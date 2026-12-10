//! `board`: a file drawn in a session.

use subline_terminal_testkit::wait;

use crate::helpers::{Cli, start};

/// `board` draws a file from the top in its session and draws it again when it changes; a file
/// not there yet is said so, and drawn once written.
#[test]
fn board_draws_a_file_again_when_it_changes() {
    let daemon = start("board");
    let file = daemon.dir.join("progress.md");
    let bin = env!("CARGO_BIN_EXE_subline-terminal");
    daemon.run(&["run", "-d", "--name", "board", "--", bin, "board", file.to_str().unwrap()]).unwrap();
    let screen = || daemon.run(&["capture", "board", "--rows"]).unwrap_or_default();
    wait("the board to say the file is not there", || screen().contains("not written yet").then_some(()));
    std::fs::write(&file, "# Progress\nlovelace: busy\nhopper: done\n").unwrap();
    wait("the file drawn", || screen().contains("hopper: done").then_some(()));
    std::fs::write(&file, "# Progress\nall done\n").unwrap();
    wait("the file drawn again", || {
        let s = screen();
        (s.contains("all done") && !s.contains("hopper")).then_some(())
    });
    daemon.run(&["kill", "board"]).unwrap();
}
