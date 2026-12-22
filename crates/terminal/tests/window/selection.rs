//! Selecting, the clipboard and the primary selection, the menu a hold opens, and links.

use super::helpers::*;
use std::path::Path;

use super::rig::{self, Rig, Win, key};

fn row_of(state: &serde_json::Value, line: &str) -> usize {
    Win::lines(state).iter().position(|l| l == line).unwrap_or_else(|| panic!("no line {line:?}"))
}

#[test]
fn holding_then_dragging_selects_and_the_menu_copies() {
    let Some((mut rig, win)) = shell("select") else { return };
    rig.type_text("echo alpha beta gamma\n");
    let s = win.until("the echo", |s| Win::has_line(s, "alpha beta gamma"));
    let row = row_of(&s, "alpha beta gamma");
    rig.touch(&[&[Win::cell(&s, row, 1)]], 16, false);
    win.until("the word held", |s| s["selection"] == "alpha");
    rig.touch_more(&[&[Win::cell(&s, row, 8), Win::cell(&s, row, 14)]], 30, true);
    let m = win.until("the menu", |s| !s["menu"].is_null());
    assert_eq!(menu_words(&m), ["복사", "세션에 보내기…", "붙여넣기", "새 창", "새 pane", "오른쪽에 나누기", "아래에 나누기"]);
    assert!(m["copied"].is_null(), "nothing copied before it is asked");
    rig.shot("menu");
    rig.tap(menu_item(&m, "복사"));
    win.until("copied", |s| s["copied"] == "alpha beta gamma" && s["menu"].is_null() && s["selection"].is_null());
    if let Some(board) = rig.paste_board() {
        assert_eq!(board, "alpha beta gamma");
    }
}

#[test]
fn pasting_goes_in_brackets_when_asked() {
    let Some((rig, win)) = shell("paste") else { return };
    if !rig.copy_board("one\ntwo") {
        eprintln!("skipped: no wl-copy");
        return;
    }
    rig.type_text("printf '\\e[?2004hready\\n'; cat -v\n");
    win.until("cat, in brackets", |s| Win::has_line(s, "ready") && s["bracketed_paste"] == true);
    rig.chord(&[key::CTRL, key::SHIFT, key::V]);
    win.until("the pasted text", |s| {
        let lines = Win::lines(s);
        // The tty's echo and cat's copy of the first line.
        lines.iter().any(|l| l == "^[[200~one") && lines.iter().any(|l| l.starts_with("two^[[201~"))
    });
    rig.chord(&[key::CTRL, key::C]);
    win.until("the prompt", Win::at_prompt);
}

#[test]
fn lines_are_copied_without_the_indentation_they_share() {
    let Some((rig, win)) = shell("indent") else { return };
    rig.type_text("clear; printf '\\tif a\\n\\t\\tb\\n\\n\\tend\\n'\n");
    let s = win.until("the lines", |s| Win::lines(s).iter().any(|l| l.trim() == "end") && Win::at_prompt(s));
    let row = Win::lines(&s).iter().position(|l| l.trim() == "if a").unwrap();
    // Four rows by the keys: the prompt is on the row below them.
    rig.chord(&[key::CTRL, key::SHIFT, key::SPACE]);
    rig.type_text("kVkkk");
    win.until("the rows selected", |s| s["select"].is_object() || !s["context"].is_null());
    rig.shot("indent-keys");
    rig.type_text("Y");
    win.until("copied by the keys", |s| s["copied"] == "if a\n\tb\n\nend\n");

    // The same with the mouse, from inside the first line's indentation, by the menu. The menu's
    // button goes past the compositor and could come before the drag's end: the primary
    // selection is the drag's, which has no newline after it, once the button is let go.
    rig.point(Win::cell(&s, row, 2));
    rig.button(true);
    rig.point(Win::cell(&s, row + 1, 5));
    rig.point(Win::cell(&s, row + 3, 12));
    rig.button(false);
    win.until("the lines selected", |s| s["primary"].as_str().is_some_and(|t| t.ends_with("end")) && s["selection"].is_string());
    rig.right_click(Win::cell(&s, row + 1, 5));
    let m = win.until("the menu", |s| !s["menu"].is_null());
    rig.shot("indent-menu");
    rig.click(menu_item(&m, "들여쓰기 없이 복사"));
    win.until("copied by the menu", |s| s["copied"] == "if a\n\tb\n\nend");
}

#[test]
fn select_all_then_copy() {
    let Some((rig, win)) = shell("all") else { return };
    rig.type_text("echo one; echo two\n");
    win.until("the echo", |s| Win::has_line(s, "two"));
    rig.chord(&[key::CTRL, key::SHIFT, key::A]);
    win.until("all selected", |s| s["selection"].as_str().is_some_and(|t| t.contains("one\ntwo\n$")));
    rig.chord(&[key::CTRL, key::SHIFT, key::C]);
    win.until("copied", |s| s["copied"].as_str().is_some_and(|t| t.starts_with("$ echo one; echo two\none\ntwo\n$")));
}

#[test]
fn osc_52_puts_text_on_the_clipboard() {
    let Some((rig, win)) = shell("osc52") else { return };
    rig.type_text("printf '\\e]52;c;aGVsbG8gd29ybGQ=\\a'\n");
    win.until("copied", |s| s["copied"] == "hello world");
    if let Some(board) = rig.paste_board() {
        assert_eq!(board, "hello world");
    }
}

#[test]
fn a_selection_is_the_primary_selection() {
    let Some((rig, win)) = shell("primary") else { return };
    rig.type_text("echo primary-text\n");
    let s = win.until("the echo", |s| Win::has_line(s, "primary-text"));
    let row = row_of(&s, "primary-text");
    rig.point(Win::cell(&s, row, 0));
    rig.button(true);
    rig.point(Win::cell(&s, row, 11));
    rig.button(false);
    win.until("the primary", |s| s["primary"] == "primary-text");
    if let Some(p) = rig.paste_primary() {
        assert_eq!(p, "primary-text");
    }
}

/// What the window opened, a line each.
fn opened(rig: &Rig) -> String {
    std::fs::read_to_string(rig.dir.join("opened")).unwrap_or_default()
}

/// Ctrl and a click on an address written as text in the session.
fn ctrl_click_an_address(rig: &Rig, win: &Win) {
    rig.type_text("echo see https://example.com/a.\n");
    let s = win.until("the link", |s| Win::has_line(s, "see https://example.com/a."));
    let row = row_of(&s, "see https://example.com/a.");
    rig.key(key::CTRL, true);
    rig.click(Win::cell(&s, row, 10));
    rig.key(key::CTRL, false);
}

#[test]
fn ctrl_click_opens_an_address_without_the_full_stop_after_it() {
    let Some((rig, win)) = shell("links") else { return };
    ctrl_click_an_address(&rig, &win);
    rig::wait("the address opened", || (opened(&rig).trim() == "https://example.com/a").then_some(()));
}

#[test]
fn the_menu_of_a_hyperlink_held_opens_it() {
    let Some((mut rig, win)) = shell("hyperlink") else { return };
    rig.type_text("printf '\\e]8;;https://hyper.example/\\e\\\\here\\e]8;;\\e\\\\\\n'\n");
    let s = win.until("the link", |s| Win::has_line(s, "here"));
    let here = row_of(&s, "here");
    rig.touch(&[&[Win::cell(&s, here, 1)]], 16, false);
    win.until("held", |s| s["selection"] == "here");
    rig.touch_more(&[&[Win::cell(&s, here, 1)]], 16, true);
    let m = win.until("the menu", |s| !s["menu"].is_null());
    assert_eq!(menu_words(&m)[0], "링크 열기");
    rig.tap(menu_item(&m, "링크 열기"));
    rig::wait("the hyperlink opened", || (opened(&rig).trim() == "https://hyper.example/").then_some(()));
    assert!(win.now()["copied"].is_null(), "opened, not copied");
}

#[test]
fn a_link_opens_in_a_new_window_of_a_browser_that_takes_one_without_the_windows_activation_token() {
    let Some(mut rig) = Rig::start("new-window") else { return };
    let token = [("XDG_ACTIVATION_TOKEN", "old-token"), ("DESKTOP_STARTUP_ID", "old-id")];
    let win = rig.open_in(Path::new(env!("CARGO_BIN_EXE_subline-terminal")), &["new", "new-window"], &token);
    win.until("the prompt", Win::at_prompt);
    let script = |path: std::path::PathBuf, body: &str| {
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    };
    script(rig.dir.join("bin/xdg-mime"), r#"[ "$2" = default ] && [ "$3" = x-scheme-handler/https ] && echo firefox.desktop"#);
    script(rig.dir.join("bin/firefox"), r#"echo "$@" "[$XDG_ACTIVATION_TOKEN$DESKTOP_STARTUP_ID]" >> "$XDG_RUNTIME_DIR/opened""#);
    std::fs::create_dir_all(rig.dir.join("data/applications")).unwrap();
    std::fs::write(rig.dir.join("data/applications/firefox.desktop"), "[Desktop Entry]\nType=Application\nExec=firefox %u\n").unwrap();
    ctrl_click_an_address(&rig, &win);
    rig::wait("the link in a new window", || (opened(&rig).trim() == "--new-window https://example.com/a []").then_some(()));
}

fn menu_words(s: &serde_json::Value) -> Vec<String> {
    s["menu"].as_array().map(|m| m.iter().map(|i| i[0].as_str().unwrap().to_owned()).collect()).unwrap_or_default()
}

#[test]
fn a_selection_goes_to_the_session_pressed_in_the_list_and_waits_there_without_enter() {
    let Some(mut rig) = Rig::anywhere("quote") else { return };
    rig.configure("size = 9\n[sessions]\nsidebar = true");
    rig.cli(&["new", "-d", "other"]);
    let win = rig.open(&["new", "quote"]);
    win.until("the prompt, the other listed", |s| Win::at_prompt(s) && side_row(s, "other").is_some());
    rig.type_text("clear; echo alpha beta\n");
    let s = win.until("the echo", |s| Win::has_line(s, "alpha beta"));
    let row = row_of(&s, "alpha beta");
    rig.point(Win::cell(&s, row, 0));
    rig.button(true);
    rig.point(Win::cell(&s, row, 5));
    rig.point(Win::cell(&s, row, 12));
    rig.button(false);
    win.until("the line selected", |s| s["selection"] == "alpha beta");
    rig.right_click(Win::cell(&s, row, 3));
    let m = win.until("the menu", |s| !s["menu"].is_null());
    rig.shot("send-menu");
    rig.click(menu_item(&m, "세션에 보내기…"));
    let s = win.until("a session asked for", |s| s["context"].to_string().contains("1행을 보낼 세션을 고른다"));
    rig.shot("send-asks");
    rig.click(side_row(&s, "other").unwrap());
    let s = win.until("other shown with the text in its input", |s| s["name"] == "other" && Win::lines(s).iter().any(|l| l.contains("> alpha beta")));
    rig.shot("sent");
    assert!(Win::lines(&s).iter().any(|l| l.contains("session quote:")), "{:?}", Win::lines(&s));
    assert!(!Win::lines(&s).iter().any(|l| l.contains("not found")), "nothing was run");
}
