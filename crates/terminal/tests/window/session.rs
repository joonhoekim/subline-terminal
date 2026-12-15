//! A window and its session: what is typed reaches it, a window closed leaves it, and it is
//! renamed from the window.

use super::helpers::*;
use super::rig::{self, Rig, Win, key};

#[test]
fn typed_text_reaches_the_session_and_shows() {
    let Some((rig, win)) = shell_anywhere("typed") else { return };
    rig.type_text("echo 'hi there'\n");
    let s = win.until("the echo", |s| Win::has_line(s, "hi there"));
    assert_eq!(s["name"], "typed");
    assert_eq!(s["title"], "typed");
}

#[test]
fn run_opens_a_session_of_the_program() {
    let Some(mut rig) = Rig::start("run") else { return };
    let win = rig.open(&["run", "--", "sh", "-c", "echo ran-it; sleep 30"]);
    win.until("the program's output", |s| s["name"] == "sh" && Win::lines(s).iter().any(|l| l == "ran-it"));
}

#[test]
fn closing_leaves_the_session_and_attaching_shows_it_again() {
    let Some((mut rig, mut win)) = shell("back") else { return };
    rig.type_text("echo marker-1\n");
    win.until("the echo", |s| Win::has_line(s, "marker-1"));
    rig.close();
    rig::wait("the window to go", || win.gone().then_some(()));
    assert!(rig.cli(&["ls"]).lines().any(|l| l.starts_with("back\tdetached")), "{}", rig.cli(&["ls"]));
    let again = rig.open(&["attach", "back"]);
    again.until("the same screen", |s| Win::has_line(s, "marker-1") && Win::at_prompt(s));
}

#[test]
fn ctrl_shift_w_closes_the_window_and_leaves_the_session() {
    let Some((rig, mut win)) = shell("closew") else { return };
    rig.chord(&[key::CTRL, key::SHIFT, key::W]);
    rig::wait("the window to go", || win.gone().then_some(()));
    assert!(rig.cli(&["ls"]).lines().any(|l| l.starts_with("closew\tdetached")));
}

#[test]
fn ctrl_shift_r_renames_the_session_on_the_line_along_the_bottom() {
    let Some(mut rig) = Rig::start("before") else { return };
    rig.configure("[sessions]\nsidebar = true");
    let win = rig.open(&["new", "before"]);
    win.until("the prompt", Win::at_prompt);
    rig.chord(&[key::CTRL, key::SHIFT, key::R]);
    let s = win.until("renaming on the line", |s| s["context"][0].as_str().is_some_and(|w| w.starts_with("새 이름 › before")));
    rig.shot("rename");
    assert!(s["side_focus"] == true, "the list has the keys");
    for _ in 0.."before".len() {
        rig.chord(&[key::BACKSPACE]);
    }
    rig.type_text("after\n");
    rig::wait("the new name", || rig.cli(&["ls"]).lines().any(|l| l.starts_with("after\t")).then_some(()));
    let s = win.until("the list's keys on the line", |s| s["context"][0].as_str().is_some_and(|w| w.starts_with("Esc")));
    assert!(!Win::lines(&s).is_empty());
}

#[test]
fn a_new_window_opens_in_the_sessions_folder() {
    let Some((rig, win)) = shell("cwd") else { return };
    std::fs::create_dir_all(rig.dir.join("home/somewhere")).unwrap();
    rig.type_text("cd ~/somewhere\n");
    win.until("there", |s| Win::lines(s).iter().filter(|l| *l == "$").count() == 1 && Win::lines(s).iter().any(|l| l.contains("cd ~/somewhere")));
    rig.chord(&[key::CTRL, key::SHIFT, key::N]);
    // The new window takes the probe over.
    win.until("the new window", |s| s["name"] != "cwd" && Win::at_prompt(s));
    rig::wait("it to have the keys", || rig.window().map(|_| ()));
    win.until("the keys", |s| s["focused"] == true);
    rig.type_text("pwd\n");
    win.until("in the same folder", |s| Win::lines(s).iter().any(|l| l.ends_with("/home/somewhere")));
}
