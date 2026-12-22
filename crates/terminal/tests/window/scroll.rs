//! Looking back: the wheel, a finger thrown, the keys and the scrollbar, and what output does
//! to a view that is not at the bottom.

use super::helpers::*;
use super::rig::{Rig, Win, key};

#[test]
fn the_wheel_scrolls_back_and_down_again() {
    let Some((rig, win)) = shell("wheel") else { return };
    rig.type_text("seq 1 300\n");
    let s = win.until("the numbers", |s| Win::has_line(s, "300") && Win::at_prompt(s));
    rig.point(middle(&s));
    rig.wheel(-400.0);
    win.until("looking back", |s| s["offset"].as_u64() > Some(10) && !Win::at_prompt(s));
    rig.wheel(4000.0);
    win.until("the bottom again", |s| s["offset"] == 0 && f(&s["scroll_px"]) == 0.0 && Win::at_prompt(s));
}

#[test]
fn a_thrown_finger_slides_on() {
    let Some((mut rig, win)) = shell("fling") else { return };
    rig.type_text("seq 1 2000\n");
    let s = win.until("the numbers", |s| Win::has_line(s, "2000") && Win::at_prompt(s));
    let scale = f(&s["scale"]);
    let (x, y) = middle(&s);
    // Thrown down: 300 px in 80 ms.
    let throw: Vec<(f64, f64)> = (0..=10).map(|i| (x, y - 150.0 + 30.0 * i as f64)).collect();
    rig.touch(&[&throw], 8, true);
    let rest = win.until("the slide to stop", |s| !s["scrolling"].as_bool().unwrap() && f(&s["scroll_px"]) > 0.0);
    assert!(f(&rest["scroll_px"]) > 300.0 * scale * 1.5, "slid on past the finger: {}", rest["scroll_px"]);
    assert!(rest["offset"].as_u64() > Some(0));
}

#[test]
fn the_bottom_pulled_up_gives_a_little_and_springs_back() {
    let Some((mut rig, win)) = shell("spring") else { return };
    rig.type_text("seq 1 300\n");
    let s = win.until("the numbers", |s| Win::has_line(s, "300") && Win::at_prompt(s));
    let scale = f(&s["scale"]);
    let (x, y) = middle(&s);
    let pull: Vec<(f64, f64)> = (0..=10).map(|i| (x, y + 100.0 - 20.0 * i as f64)).collect();
    rig.touch(&[&pull], 50, false);
    let held = win.until("pulled past the end", |s| f(&s["scroll_px"]) < 0.0);
    assert!(f(&held["scroll_px"]) > -200.0 * scale, "resisted: {}", held["scroll_px"]);
    rig.touch_more(&[&[(x, y - 100.0)]], 16, true);
    win.until("sprung back", |s| f(&s["scroll_px"]) == 0.0 && !s["scrolling"].as_bool().unwrap());
}

#[test]
fn the_top_springs_back_to_the_first_line() {
    let Some((mut rig, win)) = shell("top") else { return };
    rig.type_text("seq 1 60\n");
    let s = win.until("the numbers", |s| Win::has_line(s, "60") && Win::at_prompt(s));
    let (x, y) = middle(&s);
    let throw: Vec<(f64, f64)> = (0..=10).map(|i| (x, y - 200.0 + 40.0 * i as f64)).collect();
    rig.touch(&[&throw], 8, true);
    // The rows come from the daemon once the view is over them.
    let rest = win.until("the slide to stop", |s| !s["scrolling"].as_bool().unwrap() && f(&s["scroll_px"]) > 0.0 && s["offset"] == s["shown_offset"]);
    let top = f(&rest["history"]) * f(&rest["cell"][1]) * f(&rest["scale"]);
    assert_eq!(f(&rest["scroll_px"]), top);
    assert_eq!(Win::lines(&rest)[0], "$ seq 1 60");
}

#[test]
fn output_while_looking_back_leaves_the_view_still() {
    let Some((rig, win)) = shell("still") else { return };
    rig.type_text("seq 1 300\n");
    let s = win.until("the numbers", |s| Win::has_line(s, "300") && Win::at_prompt(s));
    rig.point(middle(&s));
    rig.wheel(-400.0);
    let up = win.until("looking back", |s| s["offset"].as_u64() > Some(10) && s["offset"] == s["shown_offset"]);
    let history = up["history"].as_u64().unwrap();
    rig.cli(&["send", "still", "seq 1000 1050\r"]);
    let after = win.until("more history", |s| s["history"].as_u64() >= Some(history + 50) && s["offset"] == s["shown_offset"]);
    assert_eq!(Win::lines(&after), Win::lines(&up), "the view moved");
    rig.wheel(1e6);
    win.until("the new output at the bottom", |s| Win::has_line(s, "1050") && Win::at_prompt(s));
}

#[test]
fn output_while_looking_back_is_marked_and_a_tap_on_the_mark_goes_down() {
    let Some((mut rig, win)) = shell("unseen") else { return };
    rig.type_text("seq 1 300\n");
    let s = win.until("the numbers", |s| Win::has_line(s, "300") && Win::at_prompt(s));
    rig.point(middle(&s));
    rig.wheel(-400.0);
    let up = win.until("looking back", |s| s["offset"].as_u64() > Some(10) && s["offset"] == s["shown_offset"]);
    assert!(up["badge"].is_null(), "nothing new yet");
    rig.cli(&["send", "unseen", "seq 1000 1050\r"]);
    let marked = win.until("the mark", |s| !s["badge"].is_null());
    rig.shot("unseen");
    let b = &marked["badge"];
    rig.tap((f(&b[0]) + f(&b[2]) / 2.0, f(&b[1]) + f(&b[3]) / 2.0));
    win.until("at the bottom, unmarked", |s| s["offset"] == 0 && s["badge"].is_null() && Win::has_line(s, "1050"));
}

#[test]
fn scrolling_down_by_hand_takes_the_mark_of_new_output_away() {
    let Some((rig, win)) = shell("unseen-wheel") else { return };
    rig.type_text("seq 1 300\n");
    let s = win.until("the numbers", |s| Win::has_line(s, "300") && Win::at_prompt(s));
    rig.point(middle(&s));
    rig.wheel(-400.0);
    win.until("looking back", |s| s["offset"].as_u64() > Some(10));
    rig.cli(&["send", "unseen-wheel", "seq 2000 2050\r"]);
    win.until("the mark", |s| !s["badge"].is_null());
    rig.wheel(1e6);
    win.until("unmarked", |s| s["offset"] == 0 && s["badge"].is_null());
}

#[test]
fn shift_and_the_page_keys_scroll() {
    // The on-screen keyboard comes up a moment after the window and takes some of its rows.
    let Some((rig, win)) = shell_without_keyboard("pages", None) else { return };
    rig.type_text("seq 1 300\n");
    let s = win.until("the numbers", |s| Win::has_line(s, "300") && Win::at_prompt(s));
    let rows = s["rows"].as_u64().unwrap();
    rig.chord(&[key::SHIFT, key::PAGEUP]);
    win.until("a page up", |s| s["offset"].as_u64() == Some(rows - 1));
    rig.chord(&[key::SHIFT, key::HOME]);
    win.until("the top", |s| s["offset"] == s["history"] && Win::lines(s)[0] == "$ seq 1 300");
    rig.chord(&[key::SHIFT, key::PAGEDOWN]);
    win.until("a page down", |s| s["offset"].as_u64() == Some(s["history"].as_u64().unwrap() - (rows - 1)));
    rig.chord(&[key::SHIFT, key::END]);
    win.until("the bottom", |s| s["offset"] == 0 && Win::at_prompt(s));
}

#[test]
fn output_while_looking_back_with_the_history_full_leaves_the_view_still() {
    let Some((rig, win)) = shell("full") else { return };
    rig.type_text("seq 1 12000\n");
    let s = win.until("the numbers", |s| Win::has_line(s, "12000") && Win::at_prompt(s));
    rig.point(middle(&s));
    rig.wheel(-400.0);
    let up = win.until("looking back", |s| s["offset"].as_u64() > Some(10) && s["offset"] == s["shown_offset"]);
    rig.cli(&["send", "full", "seq 20000 20050; printf '\\033]52;c;ZW5k\\007'\r"]);
    let after = win.until("the output, to its end", |s| s["copied"] == "end" && !s["badge"].is_null() && s["offset"] == s["shown_offset"]);
    assert_eq!(Win::lines(&after), Win::lines(&up), "the view moved");
}

/// A window looking back a little, its scrollbar showing, the prompts ticked on it.
fn with_scrollbar(name: &str) -> Option<(Rig, Win, serde_json::Value)> {
    let (rig, win) = shell(name)?;
    std::fs::write(rig.dir.join("home/int.sh"), rig.cli(&["shell-integration", "bash"])).unwrap();
    rig.type_text(". ~/int.sh\n");
    rig.type_text("seq 1 200\n");
    rig.type_text("seq 1 200\n");
    let s = win.until("the output", |s| Win::lines(s).iter().filter(|l| *l == "200").count() == 1 && Win::at_prompt(s));
    assert!(s["scrollbar"].is_null(), "none at the bottom, still");
    rig.point(middle(&s));
    rig.wheel(-400.0);
    let up = win.until("the bar with the prompts' ticks", |s| s["scrollbar"][2].as_u64() >= Some(3));
    Some((rig, win, up))
}

#[test]
fn the_scrollbar_shows_where_the_view_is_and_its_thumb_drags_it() {
    let Some((rig, win, up)) = with_scrollbar("sbar") else { return };
    let (top, height) = (f(&up["scrollbar"][0]), f(&up["scrollbar"][1]));
    rig.shot("scrollbar");
    // A little in from the edge, which the compositor keeps.
    let x = f(&up["size"][0]) - 14.0;
    // Looking back, the window is not lifted above the on-screen keyboard as it was.
    rig.locate();
    rig.point((x, top + height / 2.0));
    rig.button(true);
    // To the top of what is in sight: the window may be lifted above the on-screen keyboard.
    rig.point((x, 40.0 - rig.origin().1));
    rig.button(false);
    win.until("far up", |s| s["offset"].as_u64().unwrap() * 2 > s["history"].as_u64().unwrap() && f(&s["scrollbar"][0]) < top);
}

#[test]
fn a_finger_on_the_scrollbars_track_takes_the_view_there_and_the_bar_goes_at_the_bottom() {
    let Some((mut rig, win, up)) = with_scrollbar("strack") else { return };
    let x = f(&up["size"][0]) - 14.0;
    let low = f(&up["size"][1]) - 4.0;
    rig.touch(&[&[(x, low - 30.0), (x, low - 15.0), (x, low), (x, low)]], 30, true);
    let s = win.until("the bottom", |s| s["offset"] == 0);
    assert!(!s["scrollbar"].is_null(), "still there a moment");
    win.until("and gone after it", |s| s["scrollbar"].is_null());
}

#[test]
fn looking_back_does_not_tell_a_cursor_out_of_sight() {
    let Some((rig, win)) = shell("lift") else { return };
    rig.type_text("seq 1 200\n");
    win.until("x", |s| Win::at_prompt(s) && Win::has_line(s, "200"));
    // The cursor on the bottom row lifts the window above the keyboard, as it should.
    rig.locate();
    // The on-screen keyboard is up in the rig; a cursor told below it would lift the window,
    // and the pointer would land elsewhere on it.
    rig.chord(&[key::SHIFT, key::PAGEUP]);
    win.until("looking back", |s| s["offset"].as_u64() > Some(10));
    rig.settle();
    rig.point((100.0, 400.0));
    win.until("the pointer where it is", |s| s["pointer"][1] == 400.0);
}

#[test]
fn scrolling_about_without_output_is_not_new_output() {
    let Some((rig, win)) = shell("nonew") else { return };
    rig.type_text("seq 1 2000\n");
    let s = win.until("the numbers", |s| Win::has_line(s, "2000") && Win::at_prompt(s));
    rig.point(middle(&s));
    for _ in 0..10 {
        rig.wheel(-300.0);
        rig.wheel(-300.0);
        rig.wheel(200.0);
    }
    for _ in 0..10 {
        rig.wheel(300.0);
        rig.wheel(-100.0);
    }
    let s = win.until("still again", |s| s["offset"].as_u64() > Some(0) && s["offset"] == s["shown_offset"] && s["scrolling"] == false);
    assert!(s["badge"].is_null(), "no new output came");
}
