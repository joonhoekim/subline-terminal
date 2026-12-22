//! What lies around the session: the topbar and its buttons, the command palette, the command
//! history, and a title bar of the window's own.

use super::helpers::*;
use super::rig::{self, Rig, Win, key};

fn top_button(s: &serde_json::Value, name: &str) -> (f64, f64) {
    let (_, r) = s["topbar"][1]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| (b[0].as_str().unwrap(), &b[1]))
        .find(|(g, _)| *g == name)
        .unwrap_or_else(|| panic!("no {name} in {}", s["topbar"]));
    (f(&r[0]) + f(&r[2]) / 2.0, f(&r[1]) + f(&r[3]) / 2.0)
}

/// A shell in a window with the topbar, and no on-screen keyboard.
fn shell_with_topbar(name: &str) -> Option<(Rig, Win)> {
    shell_without_keyboard(name, Some("[window]\ntopbar = true\n"))
}

#[test]
fn the_topbar_tells_the_session_folder_and_program() {
    let Some((rig, win)) = shell_with_topbar("top") else { return };
    rig.type_text("cd /\n");
    rig.type_text("sh -c 'echo started; sleep 30'\n");
    win.until("the folder and the program", |s| s["topbar"][0].as_str().is_some_and(|w| w == "top · / · sh" || w == "top · / · sleep"));
    rig.shot("topbar");
}

#[test]
fn the_topbars_buttons_open_and_close_what_they_name() {
    let Some((mut rig, win)) = shell_with_topbar("buttons") else { return };
    let s = win.now();
    rig.tap(top_button(&s, "find"));
    win.until("finding", |s| !s["find"].is_null());
    rig.tap(top_button(&s, "find"));
    win.until("not finding", |s| s["find"].is_null());
    rig.tap(top_button(&s, "sidebar"));
    win.until("the sidebar", |s| !s["sidebar"].is_null());
    rig.tap(top_button(&s, "palette"));
    win.until("the palette", |s| !s["palette"].is_null());
}

#[test]
fn the_command_palette_finds_an_action_and_enter_does_it() {
    let Some((rig, win)) = shell("palette") else { return };
    rig.chord(&[key::CTRL, key::SHIFT, key::P]);
    win.until("the palette", |s| !s["palette"].is_null());
    rig.type_text("find");
    // It is the first found before all of the word is typed.
    win.until("find typed, and found first", |s| {
        s["context"][0] == "명령 › find▏" && s["palette"][1].as_array().and_then(|r| r.last()).is_some_and(|w| w == "찾기")
    });
    rig.chord(&[key::ENTER]);
    win.until("finding, the palette gone", |s| !s["find"].is_null() && s["palette"].is_null());
}

#[test]
fn a_theme_tapped_in_the_command_palette_is_written_to_the_settings() {
    let Some((mut rig, win)) = shell_without_keyboard("palette-theme", None) else { return };
    rig.chord(&[key::CTRL, key::SHIFT, key::P]);
    win.until("the palette", |s| !s["palette"].is_null());
    rig.type_text("dracula");
    // All of the word is typed, and the rows are drawn where they stay: down to the line.
    let s = win.until("the theme found", |s| {
        let (at, rows) = (&s["palette"][3], s["palette"][1].as_array().map_or(0, Vec::len));
        s["palette"][0] == "dracula"
            && rows > 0
            && s["palette"][1][rows - 1] == "dracula"
            && (f(&at[1]) + f(&at[3]) * rows as f64 - f(&s["context"][1][1])).abs() < 0.5
    });
    rig.shot("palette");
    let at = &s["palette"][3];
    let rows = s["palette"][1].as_array().unwrap().len() as f64;
    // The rows go up from the line, the best found lowest.
    rig.tap((f(&at[0]) + f(&at[2]) / 2.0, f(&at[1]) + f(&at[3]) * (rows - 0.5)));
    win.until("the palette gone", |s| s["palette"].is_null());
    let path = rig.dir.join("cfg/subline-terminal/config.toml");
    rig::wait("the theme written", || std::fs::read_to_string(&path).ok().filter(|t| t.contains("theme = \"dracula\"")).map(|_| ()));
}

/// A shell that ran a long command that failed and then a short one, at its prompt.
fn shell_with_two_commands(name: &str) -> Option<(Rig, Win)> {
    let (rig, win) = shell_with_topbar(name)?;
    rig.type_text("seq 1 80; false\n");
    win.until("the output", |s| Win::has_line(s, "80") && Win::at_prompt(s));
    rig.type_text("echo done\n");
    win.until("done", |s| Win::has_line(s, "done") && Win::at_prompt(s));
    Some((rig, win))
}

#[test]
fn the_command_history_tells_how_each_command_ended() {
    let Some((rig, win)) = shell_with_two_commands("history") else { return };
    rig.chord(&[key::CTRL, key::SHIFT, key::H]);
    let s = win.until("both commands", |s| s["commands"][0].as_array().is_some_and(|r| r.len() == 2));
    let rows: Vec<String> = s["commands"][0].as_array().unwrap().iter().map(|r| r.as_str().unwrap().to_owned()).collect();
    assert!(rows[0].starts_with("✗1 seq 1 80; false") && rows[1].starts_with("✓ echo done"), "{rows:?}");
    assert_eq!(s["commands"][1], 0, "the newest chosen");
    rig.shot("history");
    rig.chord(&[key::ESC]);
    win.until("closed", |s| s["commands"].is_null());
}

#[test]
fn a_command_tapped_in_the_history_is_gone_back_to() {
    let Some((mut rig, win)) = shell_with_two_commands("history-tap") else { return };
    let s = win.now();
    rig.tap(top_button(&s, "history"));
    let s = win.until("from the topbar", |s| s["commands"][0].as_array().is_some_and(|r| r.len() == 2));
    let r = &s["commands"][2][0];
    rig.tap((f(&r[0]) + 4.0, f(&r[1]) + f(&r[3]) / 2.0));
    win.until("gone back to the first command", |s| s["commands"].is_null() && s["offset"].as_u64() > Some(0) && Win::lines(s)[0].contains("seq 1 80"));
}

/// A shell in a window that draws a title bar of its own. Without the on-screen keyboard, which
/// comes up a moment after the window and takes some of its rows.
fn shell_with_title_bar(name: &str) -> Option<(Rig, Win)> {
    shell_without_keyboard(name, Some("[window]\ndecorations = \"client\"\n"))
}

#[test]
fn the_title_bar_and_the_topbar_come_and_go_with_the_settings() {
    let Some((rig, win)) = shell_with_title_bar("bar") else { return };
    let s = win.now();
    assert!(!s["close"].is_null(), "a close button");
    let rows = s["rows"].as_u64().unwrap();
    rig.shot("bar");
    rig.configure("[window]\ndecorations = \"none\"\ntopbar = false\n");
    win.until("no bar", |s| s["close"].is_null() && s["topbar"].is_null() && s["rows"].as_u64() > Some(rows));
    rig.configure("[window]\ndecorations = \"none\"\n");
    win.until("the topbar without the close button", |s| s["close"].is_null() && !s["topbar"].is_null() && s["rows"].as_u64() == Some(rows));
    rig.configure("[window]\ndecorations = \"client\"\n");
    win.until("the bar again", |s| !s["close"].is_null() && s["rows"].as_u64() == Some(rows));
}

#[test]
fn the_title_bars_button_closes_the_window_and_leaves_the_session() {
    let Some((rig, mut win)) = shell_with_title_bar("bar-close") else { return };
    let s = win.now();
    let c = &s["close"];
    rig.click((f(&c[0]) + f(&c[2]) / 2.0, f(&c[1]) + f(&c[3]) / 2.0));
    rig::wait("the window to go", || win.gone().then_some(()));
    assert!(rig.cli(&["ls"]).lines().any(|l| l.starts_with("bar-close\tdetached")));
}
