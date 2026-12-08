//! Prompts: those the shell's integration marks, to jump between, and those the themes draw.

use super::helpers::*;
use super::rig::{Rig, Win, key};
#[test]
fn a_theme_chosen_redraws_the_open_prompts_keeping_the_line_typed() {
    let Some((rig, win)) = shell("redraw") else { return };
    rig.type_text("echo kept");
    win.until("typed", |s| Win::lines(s).iter().any(|l| l == "$ echo kept"));
    rig.chord(&[key::CTRL, key::SHIFT, key::COMMA]);
    win.until("the settings page", |s| picker_rows(s).iter().any(|r| r.contains("── 글자")));
    rig.type_text("prompt.theme");
    rig.chord(&[key::RIGHT]);
    win.until("told", |s| picker_rows(s).iter().any(|r| r.contains("세션 1개에 바로 적용")));
    // On to line (two rows), then minimal: no row of the old prompts is left.
    rig.chord(&[key::RIGHT]);
    win.until("line", |s| Win::lines(s).iter().filter(|l| !l.is_empty()).count() == 2);
    rig.chord(&[key::RIGHT]);
    let s = win.until("minimal", |s| Win::lines(s).iter().filter(|l| !l.is_empty()).count() == 1);
    assert!(Win::lines(&s)[0].ends_with("echo kept"), "{:#?}", Win::lines(&s));
    rig.chord(&[key::LEFT]);
    rig.chord(&[key::LEFT]);
    rig.chord(&[key::ESC]);
    rig.chord(&[key::ESC]);
    let s = win
        .until("the new prompt, the line kept", |s| s["picker"].is_null() && Win::lines(s).iter().any(|l| l.contains('\u{e0b0}') && l.ends_with("echo kept")));
    assert!(!Win::lines(&s).iter().any(|l| l == "$ echo kept"), "the old prompt gone: {:#?}", Win::lines(&s));
    rig.type_text("\n");
    let s = win.until("run", |s| Win::has_line(s, "kept"));
    assert_eq!(Win::lines(&s).iter().filter(|l| l.ends_with("echo kept")).count(), 1, "{:#?}", Win::lines(&s));
}

#[test]
fn prompts_marked_by_the_shell_to_jump_between_and_copy_an_output() {
    let Some((rig, win)) = shell("prompts") else { return };
    std::fs::write(rig.dir.join("home/int.sh"), rig.cli(&["shell-integration", "bash"])).unwrap();
    // One at a time: typed ahead, the tty's echo lands before the next prompt.
    rig.type_text(". ~/int.sh\n");
    win.until("sourced", |s| Win::has_line(s, "$ . ~/int.sh") && Win::at_prompt(s));
    rig.type_text("clear\n");
    win.until("cleared", |s| Win::lines(s).iter().filter(|l| !l.is_empty()).count() == 1 && Win::at_prompt(s));
    for (line, last) in [("seq 1 80", "80"), ("echo out-a; echo out-b", "out-b"), ("seq 100 140", "140")] {
        rig.type_text(&format!("{line}\n"));
        win.until(line, |s| Win::has_line(s, last) && Win::at_prompt(s));
    }
    rig.chord(&[key::CTRL, key::SHIFT, key::Y]);
    win.until("the last output copied", |s| s["copied"].as_str().is_some_and(|t| t.starts_with("100\n101\n") && t.ends_with("\n140")));
    rig.chord(&[key::CTRL, key::SHIFT, key::Z]);
    let s = win.until("a prompt at the top", |s| s["offset"].as_u64() > Some(0) && s["offset"] == s["shown_offset"] && Win::lines(s)[0].starts_with("$ "));
    let first = Win::lines(&s)[0].clone();
    assert_eq!(first, "$ seq 100 140", "the last command's prompt, just out of sight");
    rig.chord(&[key::CTRL, key::SHIFT, key::Z]);
    win.until("the one above", |s| s["offset"] == s["shown_offset"] && Win::lines(s)[0] == "$ echo out-a; echo out-b");
    rig.chord(&[key::CTRL, key::SHIFT, key::Z]);
    win.until("and above", |s| s["offset"] == s["shown_offset"] && Win::lines(s)[0] == "$ seq 1 80");
    rig.chord(&[key::CTRL, key::SHIFT, key::X]);
    rig.chord(&[key::CTRL, key::SHIFT, key::X]);
    win.until("down again", |s| s["offset"] == s["shown_offset"] && Win::lines(s)[0] == "$ echo out-a; echo out-b");
    rig.chord(&[key::CTRL, key::SHIFT, key::X]);
    win.until("and down", |s| s["offset"] == s["shown_offset"] && Win::lines(s)[0] == first);
    rig.chord(&[key::CTRL, key::SHIFT, key::X]);
    win.until("at the bottom", |s| s["offset"] == 0);
}

/// The last line with anything on it.
fn last_line(s: &serde_json::Value) -> String {
    Win::lines(s).into_iter().rev().find(|l| !l.is_empty()).unwrap_or_default()
}

#[test]
fn the_prompt_is_the_themes_and_changes_with_the_setting() {
    let Some(mut rig) = Rig::start("prompt") else { return };
    rig.configure_raw("[prompt]\ntheme = \"minimal\"\n");
    std::fs::create_dir_all(rig.dir.join("home/far/away")).unwrap();
    let win = rig.open(&["new", "prompt"]);
    win.until("the theme's prompt", |s| last_line(s).ends_with('›'));
    rig.type_text("cd ~/far/away\n");
    win.until("the folder in it", |s| last_line(s) == "away ›");
    rig.type_text("false\n");
    win.until("the failure in it", |s| last_line(s) == "away ✘ 1 ›");
    // Another theme in the settings: the next prompt is drawn by it.
    rig.configure_raw("[prompt]\ntheme = \"line\"\n");
    rig.type_text("sleep 2.1\n");
    let s = win.until("two lines, the time taken", |s| {
        let lines = Win::lines(s);
        let n = lines.iter().rposition(|l| !l.is_empty()).unwrap_or(0);
        n > 0 && lines[n] == "╰─❯" && lines[n - 1].starts_with("╭─ ~/far/away") && lines[n - 1].contains("2.1s")
    });
    rig.shot("prompt-line");
    // shell: the prompt bash's own setup made.
    rig.configure_raw("[prompt]\ntheme = \"shell\"\n");
    rig.type_text("\n");
    win.until("the shell's own", Win::at_prompt);
    let _ = s;
}
