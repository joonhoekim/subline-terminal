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

#[test]
fn the_topbar_tells_the_session_folder_and_program_and_its_buttons_work() {
    let Some(mut rig) = Rig::start_without_keyboard("top") else { return };
    rig.configure("[window]\ntopbar = true\n");
    let win = rig.open(&["new", "top"]);
    win.until("the prompt", Win::at_prompt);
    rig.type_text("cd /\n");
    rig.type_text("sh -c 'echo started; sleep 30'\n");
    let s = win.until("the folder and the program", |s| s["topbar"][0].as_str().is_some_and(|w| w == "top · / · sh" || w == "top · / · sleep"));
    rig.shot("topbar");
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
fn the_command_palette_finds_and_does_an_action_and_puts_on_a_theme() {
    let Some(mut rig) = Rig::start_without_keyboard("palette") else { return };
    rig.configure("[window]\ntopbar = true\n");
    let win = rig.open(&["new", "palette"]);
    win.until("the prompt", Win::at_prompt);
    rig.chord(&[key::CTRL, key::SHIFT, key::P]);
    win.until("the palette", |s| !s["palette"].is_null());
    rig.type_text("find");
    let s = win.until("find found first", |s| s["palette"][1].as_array().and_then(|r| r.last()).is_some_and(|w| w == "찾기"));
    assert_eq!(s["context"][0], "명령 › find▏");
    rig.chord(&[key::ENTER]);
    win.until("finding, the palette gone", |s| !s["find"].is_null() && s["palette"].is_null());
    rig.chord(&[key::ESC]);
    let s = win.until("not finding", |s| s["find"].is_null());
    rig.tap(top_button(&s, "palette"));
    win.until("the palette from the topbar", |s| !s["palette"].is_null());
    rig.type_text("dracula");
    let s = win.until("the theme found", |s| s["palette"][1].as_array().and_then(|r| r.last()).is_some_and(|w| w == "dracula"));
    rig.shot("palette");
    let at = &s["palette"][3];
    let rows = s["palette"][1].as_array().unwrap().len() as f64;
    // The rows go up from the line, the best found lowest.
    rig.tap((f(&at[0]) + f(&at[2]) / 2.0, f(&at[1]) + f(&at[3]) * (rows - 0.5)));
    win.until("the palette gone", |s| s["palette"].is_null());
    let path = rig.dir.join("cfg/subline-terminal/config.toml");
    rig::wait("the theme written", || std::fs::read_to_string(&path).ok().filter(|t| t.contains("theme = \"dracula\"")).map(|_| ()));
}

#[test]
fn the_command_history_tells_how_each_command_ended_and_goes_to_it() {
    let Some(mut rig) = Rig::start_without_keyboard("history") else { return };
    rig.configure("[window]\ntopbar = true\n");
    let win = rig.open(&["new", "history"]);
    win.until("the prompt", Win::at_prompt);
    rig.type_text("seq 1 80; false\n");
    win.until("the output", |s| Win::has_line(s, "80") && Win::at_prompt(s));
    rig.type_text("echo done\n");
    win.until("done", |s| Win::has_line(s, "done") && Win::at_prompt(s));
    rig.chord(&[key::CTRL, key::SHIFT, key::H]);
    let s = win.until("both commands", |s| s["commands"][0].as_array().is_some_and(|r| r.len() == 2));
    let rows: Vec<String> = s["commands"][0].as_array().unwrap().iter().map(|r| r.as_str().unwrap().to_owned()).collect();
    assert!(rows[0].starts_with("✗1 seq 1 80; false") && rows[1].starts_with("✓ echo done"), "{rows:?}");
    assert_eq!(s["commands"][1], 0, "the newest chosen");
    rig.shot("history");
    rig.chord(&[key::ESC]);
    let s = win.until("closed", |s| s["commands"].is_null());
    rig.tap(top_button(&s, "history"));
    let s = win.until("from the topbar", |s| s["commands"][0].as_array().is_some_and(|r| r.len() == 2));
    let r = &s["commands"][2][0];
    rig.tap((f(&r[0]) + 4.0, f(&r[1]) + f(&r[3]) / 2.0));
    win.until("gone back to the first command", |s| s["commands"].is_null() && s["offset"].as_u64() > Some(0) && Win::lines(s)[0].contains("seq 1 80"));
}

#[test]
fn a_title_bar_of_its_own_when_asked_and_its_button_closes() {
    let Some(mut rig) = Rig::start("bar") else { return };
    rig.configure("[window]\ndecorations = \"client\"\n");
    let mut win = rig.open(&["new", "bar"]);
    let s = win.until("the prompt", Win::at_prompt);
    assert!(!s["close"].is_null(), "a close button");
    let rows = s["rows"].as_u64().unwrap();
    rig.shot("bar");
    rig.configure("[window]\ndecorations = \"none\"\ntopbar = false\n");
    win.until("no bar", |s| s["close"].is_null() && s["topbar"].is_null() && s["rows"].as_u64() > Some(rows));
    rig.configure("[window]\ndecorations = \"none\"\n");
    win.until("the topbar without the close button", |s| s["close"].is_null() && !s["topbar"].is_null() && s["rows"].as_u64() == Some(rows));
    rig.configure("[window]\ndecorations = \"client\"\n");
    let s = win.until("the bar again", |s| !s["close"].is_null() && s["rows"].as_u64() == Some(rows));
    let c = &s["close"];
    rig.point((f(&c[0]) + f(&c[2]) / 2.0, f(&c[1]) + f(&c[3]) / 2.0));
    rig.button(true);
    rig.button(false);
    rig::wait("the window to go", || win.gone().then_some(()));
    assert!(rig.cli(&["ls"]).lines().any(|l| l.starts_with("bar\tdetached")));
}
