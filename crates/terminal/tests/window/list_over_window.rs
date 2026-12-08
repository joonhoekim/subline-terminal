//! Tests of the sessions' list that covered the window (the probe's `picker`), all ignored: the
//! sessions are listed in the sidebar now, and the sessions' key gives it the keys. They wait
//! to be written again for the sidebar, read through the probe's `sidebar`, `side_focus`,
//! `browse`, `ended` and `side_origin`, and its `context` for what is asked on the line along
//! the bottom. Each test's `#[ignore]` says what it waits for.

use super::helpers::*;
use super::rig::{self, Rig, Win, key};
#[test]
#[ignore = "waits for the sessions listed over a window opened with no session named (the probe's `picker`): such a window now starts a session or shows the most recent one, and the sessions are listed in the sidebar (the probe's `sidebar`)"]
fn the_picker_attaches_on_a_tap() {
    let Some(mut rig) = Rig::start("picker") else { return };
    let mut first = rig.open(&["new", "kept"]);
    first.until("the prompt", Win::at_prompt);
    rig.close();
    rig::wait("the window to go", || first.gone().then_some(()));
    rig.configure_raw("start = \"new\"\n[prompt]\ntheme = \"shell\"\n");
    let mut fresh = rig.open(&[]);
    fresh.until("a new session, as start = new says", |s| s["picker"].is_null() && s["name"] != "kept" && Win::at_prompt(s));
    rig.close();
    rig::wait("the window to go", || fresh.gone().then_some(()));
    rig.configure_raw("language = \"ko\"\n[prompt]\ntheme = \"shell\"\n");
    let picker = rig.open(&[]);
    let s = picker.until("the session listed", |s| s["picker"].as_array().is_some_and(|rows| rows.iter().any(|r| r.as_str().unwrap().contains("kept"))));
    let rows: Vec<String> = s["picker"].as_array().unwrap().iter().map(|r| r.as_str().unwrap().to_owned()).collect();
    let row = rows.iter().position(|r| r.contains("○ kept")).unwrap();
    rig.tap(Win::cell(&s, row, 4));
    picker.until("attached", |s| s["picker"].is_null() && s["name"] == "kept" && Win::at_prompt(s));
}

#[test]
#[ignore = "waits for the sessions' page over the window after the settings' (the probe's `picker`): leaving the settings for the sessions now closes the page and gives the sidebar the keys (the probe's `sidebar` and `side_focus`)"]
fn ctrl_shift_comma_shows_the_settings_which_change_the_window_at_once() {
    let Some((mut rig, win)) = shell("settings") else { return };
    rig.chord(&[key::CTRL, key::SHIFT, key::COMMA]);
    win.until("the settings page", |s| picker_rows(s).iter().any(|r| r.contains("── 글자")));
    // The pages' own shortcuts go between them too.
    rig.chord(&[key::CTRL, key::SHIFT, key::L]);
    win.until("the sessions page", |s| picker_rows(s).iter().any(|r| r.contains("○") || r.contains("●")));
    rig.chord(&[key::CTRL, key::SHIFT, key::COMMA]);
    win.until("the settings again", |s| picker_rows(s).iter().any(|r| r.contains("── 글자")));
    rig.type_text("prompt.theme");
    rig.chord(&[key::RIGHT]);
    win.until("the theme drawn", |s| picker_rows(s).iter().filter(|r| r.contains("ls -l")).count() >= 2);
    rig.shot("theme-preview");
    rig.chord(&[key::ENTER]);
    win.until("the themes listed", |s| {
        picker_rows(s).iter().any(|r| r.contains("테마 찾기")) && picker_rows(s).iter().filter(|r| r.contains("ls -l")).count() >= 6
    });
    rig.shot("theme-gallery");
    rig.chord(&[key::ESC]);
    win.until("the page again", |s| picker_rows(s).iter().any(|r| r.contains("찾기 › prompt.theme")));
    for _ in 0.."prompt.theme".len() {
        rig.chord(&[key::BACKSPACE]);
    }
    rig.type_text("size");
    win.until("found", |s| picker_rows(s).iter().any(|r| r.contains("찾기 › size")));
    rig.chord(&[key::RIGHT]);
    rig.chord(&[key::RIGHT]);
    win.until("bigger at once", |s| f(&s["font_size"]) == 16.0);
    let path = rig.dir.join("cfg/subline-terminal/config.toml");
    assert!(std::fs::read_to_string(&path).unwrap().contains("size = 16"));
    // The file in the desktop's editor, from its button.
    rig.locate(&win);
    let s = win.state().unwrap();
    let rows = picker_rows(&s);
    let row = rows.iter().position(|r| r.contains("파일  열기")).unwrap_or_else(|| panic!("{rows:#?}"));
    let col = unicode_width::UnicodeWidthStr::width(&rows[row][..rows[row].find("파일  열기").unwrap()]) + 1;
    rig.tap(Win::cell(&s, row, col));
    let opened = rig::wait("the file opened", || std::fs::read_to_string(rig.dir.join("opened")).ok());
    assert_eq!(opened.trim(), path.display().to_string());
    // ^Tab to the sessions, Esc back to the shell, the size kept.
    rig.chord(&[key::CTRL, key::TAB]);
    win.until("the sessions page", |s| picker_rows(s).iter().any(|r| r.contains("○") || r.contains("●")));
    rig.chord(&[key::ESC]);
    win.until("back", |s| s["picker"].is_null() && f(&s["font_size"]) == 16.0);
}

#[test]
#[ignore = "reads the words of the sessions' list over the window (the probe's `picker`), which the sessions' key no longer opens: it gives the sidebar the keys, and the list's words are in the probe's `sidebar`"]
fn the_language_set_changes_the_words_at_once() {
    let Some((rig, win)) = shell("lang") else { return };
    rig.chord(&[key::CTRL, key::SHIFT, key::L]);
    win.until("Korean", |s| picker_rows(s).iter().any(|r| r.contains("╭─ 세션 ─ 설정")));
    rig.configure("language = \"en\"");
    win.until("English", |s| {
        picker_rows(s).iter().any(|r| r.contains("╭─ Sessions ─ Settings")) && picker_rows(s).iter().any(|r| r.contains("shown in this window"))
    });
    rig.shot("lang-en");
    rig.chord(&[key::CTRL, key::TAB]);
    win.until("the settings in English", |s| picker_rows(s).iter().any(|r| r.contains("── Text")));
    rig.shot("lang-en-settings");
    rig.configure("language = \"ja\"");
    win.until("Japanese", |s| picker_rows(s).iter().any(|r| r.contains("セッション")));
    rig.shot("lang-ja-settings");
}

fn state_of(rig: &Rig, name: &str) -> String {
    rig.cli(&["ls"]).lines().find(|l| l.starts_with(&format!("{name}\t"))).map(|l| l.split('\t').nth(1).unwrap().to_owned()).unwrap_or_default()
}

#[test]
#[ignore = "chooses a session on the list over the window (the probe's `picker`), which the sessions' key no longer opens: it gives the sidebar the keys, and the list is in the probe's `sidebar`"]
fn the_list_over_a_session_switches_this_window_or_opens_another() {
    let Some(mut rig) = Rig::start("list") else { return };
    let mut first = rig.open(&["new", "two"]);
    first.until("the prompt", Win::at_prompt);
    rig.close();
    rig::wait("the window to go", || first.gone().then_some(()));
    let win = rig.open(&["new", "one"]);
    win.until("the prompt", Win::at_prompt);
    rig.type_text("echo in-one\n");
    let before = win.until("the echo", |s| Win::has_line(s, "in-one"));

    rig.chord(&[key::CTRL, key::SHIFT, key::L]);
    let s = win.until("the list over it", |s| picker_rows(s).iter().any(|r| r.contains("이 창에 붙어 있음")));
    assert_eq!(s["name"], "one", "still attached");
    assert!(state_of(&rig, "one").starts_with("attached"));
    rig.chord(&[key::ESC]);
    win.until("back as it was", |s| s["picker"].is_null() && Win::lines(s) == Win::lines(&before));

    // Typed, the other is found; Enter shows it in this window, the first left running.
    rig.chord(&[key::CTRL, key::SHIFT, key::L]);
    win.until("the list", |s| !s["picker"].is_null());
    rig.type_text("tw");
    win.until("found", |s| picker_rows(s).iter().any(|r| r.contains("찾기 › tw")) && !picker_rows(s).iter().any(|r| r.contains(" one ")));
    rig.chord(&[key::ENTER]);
    win.until("switched", |s| s["picker"].is_null() && s["name"] == "two" && Win::at_prompt(s));
    assert_eq!(state_of(&rig, "one"), "detached");

    // Shift+Enter on one opens a window of its own on it (which takes the probe over).
    rig.chord(&[key::CTRL, key::SHIFT, key::L]);
    win.until("the list", |s| !s["picker"].is_null());
    rig.type_text("one");
    rig.chord(&[key::SHIFT, key::ENTER]);
    win.until("a new window on one", |s| s["name"] == "one" && s["picker"].is_null());
    rig::wait("both shown", || (state_of(&rig, "one").starts_with("attached") && state_of(&rig, "two").starts_with("attached")).then_some(()));
}

#[test]
#[ignore = "taps the buttons beside a session's details on the list over the window (the probe's `picker`): that list and its details are gone, and a session is ended from the sidebar (the probe's `sidebar`)"]
fn the_lists_buttons_open_a_window_and_end_a_session_asked_twice() {
    let Some(mut rig) = Rig::start("buttons") else { return };
    let mut first = rig.open(&["new", "gone"]);
    first.until("the prompt", Win::at_prompt);
    rig.close();
    rig::wait("the window to go", || first.gone().then_some(()));
    let win = rig.open(&["new", "here"]);
    win.until("the prompt", Win::at_prompt);
    rig.chord(&[key::CTRL, key::SHIFT, key::L]);
    let s = win.until("the list", |s| picker_rows(s).iter().any(|r| r.contains("gone")));
    rig.locate(&win);
    let at = |s: &serde_json::Value, text: &str| {
        let rows = picker_rows(s);
        let row = rows.iter().position(|r| r.contains(text)).unwrap_or_else(|| panic!("no {text:?} in {rows:#?}"));
        Win::cell(s, row, unicode_width::UnicodeWidthStr::width(&rows[row][..rows[row].find(text).unwrap()]) + 1)
    };
    // A tap chooses the row; its details show its buttons.
    rig.tap(at(&s, "gone"));
    let s = win.until("gone chosen", |s| picker_rows(s).iter().any(|r| r.contains("떨어져 있음 ·")));
    rig.tap(at(&s, "끝내기"));
    let s = win.until("asked", |s| picker_rows(s).iter().any(|r| r.contains("정말? 한 번 더")));
    rig.tap(at(&s, "정말?"));
    win.until("ended", |s| !picker_rows(s).iter().any(|r| r.contains("gone")));
    assert!(!rig.cli(&["ls"]).contains("gone"));
    assert_eq!(win.state().unwrap()["name"], "here");
}

#[test]
#[ignore = "waits for the question on the list over the window (the probe's `picker`), which the sessions' key no longer opens: the sidebar has the keys, and what it asks is on the line along the bottom (the probe's `context`)"]
fn ctrl_d_twice_ends_every_other_session() {
    let Some(mut rig) = Rig::start("others") else { return };
    for name in ["a", "b"] {
        let mut w = rig.open(&["new", name]);
        w.until("the prompt", Win::at_prompt);
        rig.close();
        rig::wait("the window to go", || w.gone().then_some(()));
    }
    let win = rig.open(&["new", "keep"]);
    win.until("the prompt", Win::at_prompt);
    rig.chord(&[key::CTRL, key::SHIFT, key::L]);
    win.until("the list", |s| picker_rows(s).iter().any(|r| r.contains(" b ")));
    rig.chord(&[key::CTRL, key::D]);
    win.until("asked", |s| picker_rows(s).iter().any(|r| r.contains("세션 2개를 모두 끝낸다")));
    rig.chord(&[key::CTRL, key::D]);
    rig::wait("only this one", || (rig.cli(&["ls"]).lines().count() == 1).then_some(()));
    assert!(state_of(&rig, "keep").starts_with("attached"));
}

#[test]
#[ignore = "waits for the name being typed on the list over the window (the probe's `picker`): a session is renamed on the line along the bottom now (the probe's `context`), where a name taken is refused"]
fn a_name_taken_stays_as_typed_to_be_mended() {
    let Some(mut rig) = Rig::start("taken") else { return };
    let mut first = rig.open(&["new", "taken"]);
    first.until("the prompt", Win::at_prompt);
    rig.close();
    rig::wait("the window to go", || first.gone().then_some(()));
    let win = rig.open(&["new", "mine"]);
    win.until("the prompt", Win::at_prompt);
    rig.chord(&[key::CTRL, key::SHIFT, key::R]);
    win.until("renaming", |s| picker_rows(s).iter().any(|r| r.contains("새 이름 › mine")));
    for _ in 0.."mine".len() {
        rig.chord(&[key::BACKSPACE]);
    }
    rig.type_text("taken\n");
    win.until("refused, the name kept", |s| picker_rows(s).iter().any(|r| r.contains("새 이름 › taken") && r.contains("같은 이름")));
    rig.type_text("2\n");
    win.until("renamed as mended", |s| s["name"] == "taken2");
    assert!(state_of(&rig, "taken2").starts_with("attached"));
}
