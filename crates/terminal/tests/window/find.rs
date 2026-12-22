//! Finding in what the session printed, and long lines shown whole to move along sideways.

use super::helpers::*;
use super::rig::{Win, key};

#[test]
fn finding_goes_to_each_match_and_esc_stops() {
    let Some((rig, win)) = shell("find") else { return };
    rig.type_text("echo needle; for i in 1 2 3; do echo needle-$i; seq 1 60; done\n");
    win.until("the output", |s| Win::has_line(s, "60") && Win::at_prompt(s));
    rig.chord(&[key::CTRL, key::SHIFT, key::F]);
    win.until("the bar", |s| !s["find"].is_null());
    rig.type_text("needle-");
    // The command line counts too. The extra line makes every shorter query match
    // more often, so four results can only be the reply to the complete query.
    let s = win.until("four found for needle-", |s| s["find"][0] == "needle-" && s["find"][1] == 4);
    let line = &s["context"];
    assert!(line[0].as_str().is_some_and(|w| w.starts_with("찾기: needle-")), "{line}");
    let (top, h) = (f(&line[1][1]), f(&line[1][3]));
    assert!(top + h > f(&s["size"][1]) - 2.0 * f(&s["pad"]) - 1.0, "along the bottom: {line}");
    rig.shot("find");
    let s = win.until("the newest shown", |s| s["offset"].as_u64() > Some(0) && s["offset"] == s["shown_offset"]);
    assert!(Win::has_line(&s, "needle-3"), "{:?}", Win::lines(&s));
    rig.chord(&[key::ENTER]);
    win.until("the next one up", |s| s["find"][2] == 1 && Win::has_line(s, "needle-2") && s["offset"] == s["shown_offset"]);
    rig.chord(&[key::SHIFT, key::ENTER]);
    win.until("back down", |s| s["find"][2] == 0 && Win::has_line(s, "needle-3"));
    rig.chord(&[key::ESC]);
    win.until("the bar gone", |s| s["find"].is_null() && s["context"].is_null());
    rig.type_text("echo typed\n");
    win.until("keys to the shell again", |s| Win::has_line(s, "typed"));
}

#[test]
fn toggle_wrap_shows_long_lines_whole_and_wraps_them_again() {
    let Some((rig, win)) = shell("unwrap") else { return };
    rig.type_text("printf 'a%.0s' {1..300}; echo; echo short\n");
    let s = win.until("the long line, wrapped", |s| Win::has_line(s, "short") && Win::at_prompt(s));
    let cols = s["cols"].as_u64().unwrap() as usize;
    assert!(Win::lines(&s).iter().any(|l| l.len() == cols && l.chars().all(|c| c == 'a')), "wrapped at {cols}");
    rig.chord(&[key::CTRL, key::SHIFT, key::G]);
    let s = win.until("whole", |s| s["unwrap"] == true && Win::lines(s).iter().any(|l| l.len() == 300 && l.chars().all(|c| c == 'a')));
    assert!(s["screen_cols"].as_u64() >= Some(300));
    rig.chord(&[key::CTRL, key::SHIFT, key::G]);
    win.until("wrapped again", |s| s["unwrap"] == false && s["screen_cols"] == s["cols"]);
}

#[test]
fn a_finger_across_and_shift_with_the_wheel_move_along_long_lines() {
    let Some((mut rig, win)) = shell("along") else { return };
    rig.chord(&[key::CTRL, key::SHIFT, key::G]);
    rig.type_text("printf 'a%.0s' {1..300}; echo\n");
    win.until("the long line whole", |s| s["screen_cols"].as_u64() >= Some(300) && Win::at_prompt(s));
    rig.locate();
    let s = win.now();
    let (x, y) = middle(&s);

    // A finger across: along the lines, the rows still.
    let across: Vec<(f64, f64)> = (0..=10).map(|i| (x + 100.0 - 20.0 * i as f64, y + i as f64)).collect();
    rig.touch(&[&across], 30, true);
    let s = win.until("moved along", |s| f(&s["along_px"]) > 150.0 && !s["scrolling"].as_bool().unwrap());
    assert_eq!(s["offset"], 0, "not up or down");
    // Shift and the wheel go along too, and back to the start.
    rig.point((x, y));
    rig.key(key::SHIFT, true);
    rig.wheel(-1e5);
    rig.key(key::SHIFT, false);
    win.until("back at the start", |s| f(&s["along_px"]) == 0.0);
}

#[test]
fn the_view_follows_the_cursor_along_a_long_line_typed() {
    let Some((rig, win)) = shell("along-typed") else { return };
    rig.chord(&[key::CTRL, key::SHIFT, key::G]);
    win.until("unwrapped", |s| s["unwrap"] == true);
    rig.type_text(&format!("echo {}", "b".repeat(250)));
    win.until("along with the cursor", |s| f(&s["along_px"]) > 0.0);
    rig.chord(&[key::CTRL, key::C]);
    rig.chord(&[key::CTRL, key::SHIFT, key::G]);
    win.until("wrapped again, at the start", |s| s["unwrap"] == false && f(&s["along_px"]) == 0.0 && s["screen_cols"] == s["cols"]);
}

#[test]
fn finding_in_long_lines_shown_whole_goes_along_to_the_match() {
    let Some((rig, win)) = shell("findlong") else { return };
    rig.chord(&[key::CTRL, key::SHIFT, key::G]);
    rig.type_text("printf 'a%.0s' {1..250}; echo needle; echo end\n");
    win.until("the output", |s| Win::has_line(s, "end") && Win::at_prompt(s));
    rig.chord(&[key::CTRL, key::SHIFT, key::F]);
    rig.type_text("needle");
    let s = win.until("found far along", |s| s["find"][1].as_u64() >= Some(1) && f(&s["along_px"]) > 0.0);
    assert!(s["screen_cols"].as_u64() > Some(250));
}

#[test]
fn a_bar_along_the_bottom_shows_where_the_view_is_along_and_drags_it() {
    let Some((rig, win)) = shell_without_keyboard("alongbar", None) else { return };
    rig.chord(&[key::CTRL, key::SHIFT, key::G]);
    rig.type_text("printf 'a%.0s' {1..600}; echo\n");
    // A frame between the line and its end goes along with the cursor, and shows the bar for a
    // moment.
    let s = win.until("the long line, and no bar at the start", |s| {
        s["screen_cols"].as_u64() >= Some(600) && Win::at_prompt(s) && f(&s["along_px"]) == 0.0 && s["along_bar"].is_null()
    });
    rig.point(middle(&s));
    rig.key(key::SHIFT, true);
    rig.wheel(100.0);
    rig.key(key::SHIFT, false);
    let s = win.until("the bar", |s| !s["along_bar"].is_null() && f(&s["along_px"]) > 0.0);
    let (left, width, y) = (f(&s["along_bar"][0]), f(&s["along_bar"][1]), f(&s["along_bar"][2]));
    rig.point((left + width / 2.0, y + 3.0));
    rig.button(true);
    rig.point((f(&s["size"][0]) - 2.0, y + 3.0));
    rig.button(false);
    let far = win.until("dragged to the end", |s| f(&s["along_px"]) > 1000.0);
    rig.point((left + width / 2.0, y + 3.0));
    let (left, width) = (f(&far["along_bar"][0]), f(&far["along_bar"][1]));
    rig.point((left + width / 2.0, y + 3.0));
    rig.button(true);
    rig.point((0.0, y + 3.0));
    rig.button(false);
    win.until("back at the start", |s| f(&s["along_px"]) == 0.0);
    win.until("and the bar gone after a moment", |s| s["along_bar"].is_null());
}
