//! The prompts drawn again as the theme changes.

use std::{os::unix::fs::PermissionsExt, process::Command};

use subline_terminal_proto::{Notice, Request};
use subline_terminal_testkit::{bash, bash_marks_commands, daemon::Client, wait};

use super::helpers::*;

/// The sessions drawn again at once, when every shell is told to.
fn redraw(a: &mut Client) -> Vec<String> {
    a.send(Request::RedrawPrompts);
    a.until("what was drawn again", |n| match n {
        Notice::Redrawn(r) => Some(r.now.clone()),
        _ => None,
    })
}

#[test]
fn a_prompt_told_again_to_be_drawn_while_it_is_drawn_is_drawn_once_more_after() {
    if !bash_marks_commands() {
        return;
    }
    let daemon = start("redraw-twice");
    let at = |name: &str| daemon.dir.join(name);
    let theme = |name: &str| std::fs::write(at("theme"), format!("{name}\n")).unwrap();
    assert!(Command::new("mkfifo").arg(at("gate")).status().unwrap().success());
    theme("one");
    // What draws the prompt, the old one gone already: while `hold` is there it stops after it
    // read the theme, until something is written to `gate`.
    let drawer = "#!/bin/sh\nread -r theme < ~/theme\n[ ! -e ~/hold ] || { : > ~/held; read -r _ < ~/gate; }\nprintf '%s> ' \"$theme\"\n";
    std::fs::write(at("drawer"), drawer).unwrap();
    std::fs::set_permissions(at("drawer"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let rc = "SUBLINE_TERMINAL_BIN=~/drawer\n";
    let mut a = bash_session(&daemon, &bash().to_string_lossy(), rc, "b", "one>");
    a.send(Request::Input(b"echo kept".to_vec()));
    a.until_text("one> echo kept");
    std::fs::write(at("hold"), "").unwrap();
    theme("two");
    assert_eq!(redraw(&mut a), ["b"]);
    wait("the prompt being drawn", || at("held").exists().then_some(()));
    theme("three");
    assert_eq!(redraw(&mut a), ["b"], "told while it is drawn");
    std::fs::remove_file(at("hold")).unwrap();
    std::fs::write(at("gate"), "\n").unwrap();
    a.until_line("three> echo kept");
    let screen = a.screen.as_ref().unwrap().text();
    assert_eq!(screen.iter().filter(|l| !l.is_empty()).count(), 1, "in the old one's place: {screen:?}");
}
