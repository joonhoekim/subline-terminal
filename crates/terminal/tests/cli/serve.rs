//! `serve`: it is another program, which an installation may be without.

use std::process::Command;

use subline_terminal_testkit::{Scratch, reinstall};

use crate::helpers::{program, said};

#[test]
fn serve_hands_its_words_to_the_gateway_beside_it_and_says_so_when_there_is_none() {
    let dir = Scratch::new("cli-serve");
    let alone = dir.join("subline-terminal");
    reinstall(env!("CARGO_BIN_EXE_subline-terminal").as_ref(), &alone);
    let serve = |words: &[&str]| said(Command::new(&alone).arg("serve").args(words).env("PATH", &*dir));
    assert!(serve(&["devices"]).unwrap_err().contains("subline-terminal-gateway is not installed"));
    program(&dir.join("subline-terminal-gateway"), "#!/bin/sh\necho \"$# $*\"\n");
    assert_eq!(serve(&["--input", "--listen", "a b"]).unwrap(), "3 --input --listen a b\n");
}
