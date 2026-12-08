//! The window run as it is, in a headless subline, driven by real input.

#![cfg(unix)]

mod rig;

use std::time::{Duration, Instant};

use rig::{Rig, Win, key};
use subline_terminal_testkit::reinstall;

/// A shell in a window, at its prompt.
fn shell(name: &str) -> Option<(Rig, Win)> {
    let mut rig = Rig::start(name)?;
    let win = rig.open(&["new", name]);
    win.until("the prompt", Win::at_prompt);
    Some((rig, win))
}

fn f(v: &serde_json::Value) -> f64 {
    v.as_f64().unwrap()
}

fn row_of(state: &serde_json::Value, line: &str) -> usize {
    Win::lines(state).iter().position(|l| l == line).unwrap_or_else(|| panic!("no line {line:?}"))
}

fn middle(state: &serde_json::Value) -> (f64, f64) {
    (f(&state["size"][0]) / 2.0, f(&state["size"][1]) / 2.0)
}

#[test]
fn typed_text_reaches_the_session_and_shows() {
    let Some((rig, win)) = shell("typed") else { return };
    rig.type_text("echo 'hi there'\n");
    let s = win.until("the echo", |s| Win::has_line(s, "hi there"));
    assert_eq!(s["name"], "typed");
    assert_eq!(s["title"], "typed");
}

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
fn a_thrown_finger_slides_on_and_the_ends_spring_back() {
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

    // Back at the bottom, pulled up past the live screen: it gives a little, then springs back.
    rig.wheel(1e6);
    win.until("the bottom", |s| f(&s["scroll_px"]) == 0.0);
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
    let rest = win.until("the slide to stop", |s| !s["scrolling"].as_bool().unwrap() && f(&s["scroll_px"]) > 0.0);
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
    let after = win.until("more history", |s| s["history"].as_u64() >= Some(history + 50));
    assert_eq!(Win::lines(&after), Win::lines(&up), "the view moved");
    rig.wheel(1e6);
    win.until("the new output at the bottom", |s| Win::has_line(s, "1050") && Win::at_prompt(s));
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
    assert_eq!(menu_words(&m), ["복사", "붙여넣기", "새 창", "새 pane", "오른쪽에 나누기", "아래에 나누기"]);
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
fn pinching_zooms_and_a_double_tap_comes_back() {
    let Some((mut rig, win)) = shell("pinch") else { return };
    rig.type_text("ls -la /\n");
    let s = win.until("the listing", Win::at_prompt);
    let (x, y) = middle(&s);
    let a: Vec<(f64, f64)> = (0..=15).map(|i| (x - 50.0 - 10.0 * i as f64, y)).collect();
    let b: Vec<(f64, f64)> = (0..=15).map(|i| (x + 50.0 + 10.0 * i as f64, y)).collect();
    rig.touch(&[&a, &b], 16, false);
    let zooming = win.until("zoomed while pinching", |s| f(&s["zoom"]) > 2.0);
    assert_eq!(zooming["sharp"], false);
    let shot = rig.dir.join("pinch.png");
    rig.screenshot(&shot);
    assert!(colours(&shot) > 2, "the pinched frame is drawn");
    rig.touch_more(&[&[*a.last().unwrap()], &[*b.last().unwrap()]], 16, true);
    win.until("sharp once settled", |s| s["sharp"] == true && f(&s["zoom"]) > 2.0);
    rig.tap((x, y));
    rig.tap((x, y));
    win.until("back to none", |s| f(&s["zoom"]) == 1.0 && s["pan"][0] == 0.0 && s["pan"][1] == 0.0);
}

#[test]
fn a_touchpad_pinch_only_zooms_and_two_fingers_move_the_zoomed_page() {
    let Some((rig, win)) = shell("pad-pinch") else { return };
    rig.type_text("ls -la /\n");
    let s = win.until("the listing", Win::at_prompt);
    rig.point(middle(&s));
    let pinch = |gesture: serde_json::Value| rig.ipc(serde_json::json!({ "touchpad": { "gesture": gesture } }));
    let update = |dx: f64, dy: f64, scale: f64| serde_json::json!({ "pinch-update": { "dx": dx, "dy": dy, "scale": scale, "rotation": 0.0 } });
    pinch(serde_json::json!({ "pinch-begin": { "fingers": 2 } }));
    pinch(update(0.0, 0.0, 1.5));
    pinch(update(0.0, 0.0, 2.5));
    let zoomed = win.until("zoomed while pinching", |s| f(&s["zoom"]) > 2.0);
    assert_eq!(zoomed["sharp"], false);
    pinch(update(-40.0, -30.0, 2.5));
    pinch(serde_json::json!({ "pinch-end": { "cancelled": false } }));
    let settled = win.until("sharp once settled", |s| s["sharp"] == true && f(&s["zoom"]) > 2.0);
    assert_eq!(settled["zoom"], zoomed["zoom"]);
    let still = |i: usize| (f(&settled["pan"][i]) - f(&zoomed["pan"][i])).abs() < 1.0;
    assert!(still(0) && still(1), "the fingers moving in a pinch do not move the page: {zoomed} to {settled}");
    // Two fingers scrolling, down and right: the page goes up and left with them.
    for _ in 0..5 {
        rig.ipc(serde_json::json!({ "pad-scroll": { "dx": 8.0, "dy": 6.0 } }));
    }
    rig.ipc(serde_json::json!({ "pad-scroll": { "dx": 0.0, "dy": 0.0 } }));
    let (x, y) = (f(&settled["pan"][0]), f(&settled["pan"][1]));
    win.until("moved across and down", |s| f(&s["pan"][0]) < x - 20.0 && f(&s["pan"][1]) < y - 20.0 && f(&s["zoom"]) > 2.0);
}

/// Distinct colours in a screenshot.
fn colours(path: &std::path::Path) -> usize {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    let px = info.color_type.samples();
    let mut seen = std::collections::HashSet::new();
    for p in buf[..info.buffer_size()].chunks(px).step_by(7) {
        seen.insert(p[..3].to_vec());
        if seen.len() > 16 {
            break;
        }
    }
    seen.len()
}

#[test]
fn run_opens_a_session_of_the_program() {
    let Some(mut rig) = Rig::start("run") else { return };
    let win = rig.open(&["run", "--", "sh", "-c", "echo ran-it; sleep 30"]);
    win.until("the program's output", |s| s["name"] == "sh" && Win::lines(s).iter().any(|l| l == "ran-it"));
}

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
fn the_window_comes_back_after_the_daemon_upgrades() {
    let Some((rig, win)) = shell("upgrade") else { return };
    rig.type_text("echo before\n");
    win.until("the echo", |s| Win::has_line(s, "before"));
    let pid = rig.daemon_pid().expect("the daemon");
    // Another install: a new file in its place, as `install` does.
    let program = rig.dir.join("bin/subline-terminald");
    let copy = rig.dir.join("copy");
    std::fs::copy(&program, &copy).unwrap();
    reinstall(&copy, &program);
    rig.cli(&["upgrade"]);
    rig.type_text("echo after\n");
    win.until("typing on", |s| Win::has_line(s, "before") && Win::has_line(s, "after"));
    assert_eq!(rig.daemon_pid(), Some(pid), "the same process");
}

#[test]
fn ctrl_c_stops_a_flood_soon() {
    let Some((rig, win)) = shell("flood") else { return };
    flood(&rig, &win);
}

/// A big display at twice the pixels: more cells to draw for each screen of the flood.
#[test]
fn ctrl_c_stops_a_flood_soon_on_a_big_display() {
    let Some(mut rig) = Rig::start_with("flood2", (2560, 1600), 2.0) else { return };
    let win = rig.open(&["new", "flood2"]);
    win.until("the prompt", Win::at_prompt);
    flood(&rig, &win);
}

fn flood(rig: &Rig, win: &Win) {
    rig.type_text("yes\n");
    win.until("the flood", |s| Win::lines(s).iter().filter(|l| *l == "y").count() > 20);
    std::thread::sleep(Duration::from_millis(500));
    let t = Instant::now();
    rig.chord(&[key::CTRL, key::C]);
    win.until("the prompt", Win::at_prompt);
    let took = t.elapsed();
    eprintln!("Ctrl+C to the prompt in a flood: {took:?}");
    assert!(took < Duration::from_secs(1), "took {took:?}");
}

/// Zoomed about twice by a pinch at the window's middle; the state once sharp.
fn zoomed(rig: &mut Rig, win: &Win) -> serde_json::Value {
    let s = win.state().unwrap();
    let (x, y) = middle(&s);
    let a: Vec<(f64, f64)> = (0..=10).map(|i| (x - 50.0 - 5.0 * i as f64, y)).collect();
    let b: Vec<(f64, f64)> = (0..=10).map(|i| (x + 50.0 + 5.0 * i as f64, y)).collect();
    rig.touch(&[&a, &b], 16, true);
    win.until("sharp once settled", |s| s["sharp"] == true && f(&s["zoom"]) > 1.5)
}

#[test]
fn a_zoomed_page_thrown_slides_on_and_springs_back_from_its_edge() {
    let Some((mut rig, win)) = shell("glide") else { return };
    rig.type_text("ls -la /\n");
    win.until("the listing", Win::at_prompt);
    let s = zoomed(&mut rig, &win);
    let (x, y) = middle(&s);
    let scale = f(&s["scale"]);
    let start = f(&s["pan"][0]);
    // Thrown right by 100 px in 100 ms (subline holds the first 60 ms back): the page goes
    // further than the finger did.
    let throw: Vec<(f64, f64)> = (0..=10).map(|i| (x + 10.0 * i as f64, y)).collect();
    rig.touch(&[&throw], 10, true);
    win.until("the page moving", |s| f(&s["pan"][0]) != start);
    let rest = win.until("the slide to stop", |s| !s["scrolling"].as_bool().unwrap());
    let moved = f(&rest["pan"][0]) - start;
    assert!(moved > 100.0 * scale * 1.5 || f(&rest["pan"][0]) == 0.0, "slid on: {moved}");

    // Pulled past the left edge: it gives, then springs back to it.
    let pull: Vec<(f64, f64)> = (0..=20).map(|i| (x - 400.0 + 50.0 * i as f64, y)).collect();
    rig.touch(&[&pull], 50, false);
    let held = win.until("past the edge", |s| f(&s["pan"][0]) > 0.0);
    assert!(f(&held["pan"][0]) < 1000.0 * scale * 0.5, "resisted: {}", held["pan"][0]);
    rig.touch_more(&[&[(x + 600.0, y)]], 16, true);
    win.until("back at the edge", |s| f(&s["pan"][0]) == 0.0 && !s["scrolling"].as_bool().unwrap());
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

    // Scrolling down by hand takes the mark away too.
    rig.wheel(-400.0);
    win.until("looking back", |s| s["offset"].as_u64() > Some(10));
    rig.cli(&["send", "unseen", "seq 2000 2050\r"]);
    win.until("the mark", |s| !s["badge"].is_null());
    rig.wheel(1e6);
    win.until("unmarked", |s| s["offset"] == 0 && s["badge"].is_null());
}

fn font(s: &serde_json::Value) -> f64 {
    f(&s["font_size"])
}

#[test]
fn the_font_keys_change_the_size_and_put_it_back() {
    let Some((rig, win)) = shell("font") else { return };
    let cols = win.state().unwrap()["cols"].as_u64().unwrap();
    rig.chord(&[key::CTRL, key::EQUAL]);
    win.until("bigger", |s| font(s) == 15.0);
    rig.chord(&[key::CTRL, key::SHIFT, key::EQUAL]);
    let big = win.until("bigger with Shift", |s| font(s) == 16.0);
    assert!(big["cols"].as_u64().unwrap() < cols, "fewer columns fit");
    rig.chord(&[key::CTRL, key::MINUS]);
    win.until("smaller", |s| font(s) == 15.0);
    rig.chord(&[key::CTRL, key::ZERO]);
    win.until("back", |s| font(s) == 14.0 && s["cols"].as_u64() == Some(cols));
}

#[test]
fn the_window_follows_the_settings_file_as_it_changes() {
    let Some((rig, win)) = shell("reload") else { return };
    rig.configure("size = 20\n[colors]\nbackground = \"#102030\"\n");
    win.until("the new size and colour", |s| font(s) == 20.0 && s["background"] == "102030");
    rig.configure("size = 20\n[keys]\nfont-bigger = \"Ctrl+Shift+B\"\n");
    win.until("the colour back", |s| s["background"] == "1e1e2e");
    rig.chord(&[key::CTRL, key::EQUAL]);
    rig.chord(&[key::CTRL, key::SHIFT, key::B]);
    win.until("the new key, the old one off", |s| font(s) == 21.0);
    rig.chord(&[key::CTRL, key::ZERO]);
    win.until("back to the file's size", |s| font(s) == 20.0);
}

#[test]
fn shift_and_the_page_keys_scroll() {
    let Some((rig, win)) = shell("pages") else { return };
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
fn a_colour_theme_from_its_list_colours_the_window_at_once() {
    let Some((rig, win)) = shell("scheme") else { return };
    rig.type_text("printf '\\e[31mred\\e[0m \\e[34mblue\\e[0m\\n'\n");
    win.until("the colours", |s| Win::has_line(s, "red blue"));
    rig.chord(&[key::CTRL, key::SHIFT, key::COMMA]);
    win.until("the settings page", |s| picker_rows(s).iter().any(|r| r.contains("── 글자")));
    rig.type_text("colors.theme");
    rig.chord(&[key::ENTER]);
    win.until("the colour themes", |s| picker_rows(s).iter().any(|r| r.contains("색 테마 찾기")));
    // P: the window in the theme chosen as it is chosen, Esc back to its own, nothing written.
    rig.type_text("p");
    rig.chord(&[key::DOWN]);
    win.until("previewed", |s| s["background"] == "24273a");
    rig.shot("scheme-preview");
    rig.chord(&[key::ESC]);
    win.until("its own again", |s| s["background"] == "1e1e2e");
    assert!(!std::fs::read_to_string(rig.dir.join("cfg/subline-terminal/config.toml")).unwrap().contains("latte"));
    rig.chord(&[key::ENTER]);
    win.until("the colour themes again", |s| picker_rows(s).iter().any(|r| r.contains("색 테마 찾기")));
    rig.type_text("latte");
    rig.shot("scheme-gallery");
    rig.chord(&[key::ENTER]);
    win.until("light at once", |s| s["background"] == "eff1f5");
    rig.shot("scheme-light-settings");
    rig.chord(&[key::ESC]);
    rig.chord(&[key::ESC]);
    win.until("back", |s| s["picker"].is_null());
    rig.shot("scheme-light");
}

#[test]
fn a_font_from_its_list_is_the_windows_as_it_is_chosen() {
    let Some((rig, win)) = shell("font") else { return };
    let own = win.state().unwrap()["font"].as_str().unwrap().to_owned();
    rig.chord(&[key::CTRL, key::SHIFT, key::COMMA]);
    win.until("the settings page", |s| picker_rows(s).iter().any(|r| r.contains("── 글자")));
    rig.type_text("font");
    rig.chord(&[key::ENTER]);
    let listed = win.until("the fonts", |s| picker_rows(s).iter().any(|r| r.contains("글꼴 찾기")));
    assert!(picker_rows(&listed).iter().any(|r| r.contains("시스템 기본") && r.contains(&own)), "the system's first, named: {:?}", picker_rows(&listed));
    // Down the list the window follows; with one family of one width alone there is no other.
    let mut other = None;
    for _ in 0..3 {
        rig.chord(&[key::DOWN]);
        std::thread::sleep(std::time::Duration::from_millis(300));
        other = win.state().map(|s| s["font"].as_str().unwrap().to_owned()).filter(|f| *f != own);
        if other.is_some() {
            break;
        }
    }
    rig.shot("font-gallery");
    rig.chord(&[key::ESC]);
    win.until("its own again", |s| s["font"] == own.as_str());
    assert!(!std::fs::read_to_string(rig.dir.join("cfg/subline-terminal/config.toml")).unwrap().contains("font ="));
    let Some(other) = other else { return };
    rig.chord(&[key::ENTER]);
    win.until("the fonts again", |s| picker_rows(s).iter().any(|r| r.contains("글꼴 찾기")));
    rig.type_text(&other);
    rig.chord(&[key::ENTER]);
    win.until("written and the window's", |s| s["font"] == other.as_str());
    assert!(std::fs::read_to_string(rig.dir.join("cfg/subline-terminal/config.toml")).unwrap().contains(&format!("font = \"{other}\"")));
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

#[test]
fn config_check_and_schema() {
    let Some(rig) = Rig::start("check") else { return };
    rig.configure("size = 200\nfnt = 1\n");
    let (ok, out) = rig.try_cli(&["config", "check"]);
    assert!(!ok && out.contains("size: 200 is outside") && out.contains("fnt: no such setting"), "{out}");
    rig.configure("size = 16\n[keys]\ncopy = \"Ctrl+Shift+C\"\n");
    assert!(rig.try_cli(&["config", "check"]).0);
    let schema = rig.cli(&["config", "schema"]);
    assert!(schema.contains("`window.decorations`") && schema.contains("`keys.select-all`"));
}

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

#[test]
fn kitty_keys_when_the_program_asks_shift_enter_apart_from_enter() {
    let Some((rig, win)) = shell("kitty") else { return };
    rig.type_text("printf '\\e[>1uready\\n'; timeout 5 cat -v; printf '\\e[<u'\n");
    win.until("cat with the protocol on", |s| Win::has_line(s, "ready"));
    rig.chord(&[key::SHIFT, key::ENTER]);
    rig.chord(&[key::CTRL, key::KEY_A]);
    win.until("Shift+Enter and Ctrl+A as kitty writes them", |s| Win::lines(s).iter().any(|l| l.contains("^[[13;2u^[[97;5u")));
}

#[test]
fn focus_events_and_notifications_while_another_window_has_the_keys() {
    let Some((mut rig, first)) = shell("focus") else { return };
    rig.type_text("printf '\\e[?1004hready\\n'; cat -v\n");
    first.until("cat", |s| Win::has_line(s, "ready"));
    let other = rig.open(&["new", "other"]);
    other.until("the other prompt", Win::at_prompt);
    first.until("told focus went", |s| !s["focused"].as_bool().unwrap() && Win::lines(s).iter().any(|l| l.contains("^[[O")));
    rig.cli(&["send", "focus", "\x03"]);
    first.until("the prompt again", Win::at_prompt);
    rig.cli(&["send", "focus", "printf '\\033]777;notify;Claude;waiting\\007'\r"]);
    let said = rig::wait("the notification", || std::fs::read_to_string(rig.dir.join("notified")).ok());
    assert_eq!(said.trim(), "--app-name=subline-terminal -- Claude waiting");
    // The window looked at does not notify.
    rig.cli(&["send", "other", "\x15printf '\\033]9;seen\\007'\r"]);
    other.until("the printf done", |s| Win::at_prompt(s) && Win::lines(s).iter().any(|l| l.contains("printf")));
    std::thread::sleep(Duration::from_millis(200));
    assert!(!std::fs::read_to_string(rig.dir.join("notified")).unwrap().contains("seen"));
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
fn a_blinking_cursor_blinks() {
    let Some((rig, win)) = shell("blink") else { return };
    rig.type_text("printf '\\e[1 q'\n");
    win.until("blinking, off", |s| s["blinking"] == true && s["cursor_on"] == false);
    win.until("and on", |s| s["cursor_on"] == true);
    rig.type_text("printf '\\e[2 q'\n");
    win.until("steady", |s| s["blinking"] == false && s["cursor_on"] == true);
}

#[test]
fn programs_asking_hear_the_windows_colours() {
    let Some(mut rig) = Rig::start("askcolour") else { return };
    rig.configure("[colors]\nbackground = \"#102030\"\n");
    let win = rig.open(&["new", "askcolour"]);
    win.until("the prompt", Win::at_prompt);
    rig.type_text("printf '\\e]11;?\\a' > /dev/tty; read -r -s -t 2 -d $'\\a' a; echo \"<${a#?}>\" | cat -v\n");
    win.until("the answer", |s| Win::has_line(s, "<]11;rgb:1010/2020/3030>"));
}

/// A daemon of an earlier build (`$OLD_BUILD`: the folder with its subline-terminal and
/// subline-terminald) hands its sessions to this one, whatever the protocol.
#[test]
fn an_older_daemon_upgrades_to_this_one_keeping_its_sessions() {
    let Some(old) = std::env::var_os("OLD_BUILD").map(std::path::PathBuf::from) else {
        eprintln!("skipped: no $OLD_BUILD");
        return;
    };
    let Some(mut rig) = Rig::start("oldnew") else { return };
    let program = rig.dir.join("bin/subline-terminald");
    std::fs::copy(old.join("subline-terminald"), &program).unwrap();
    let win = rig.open_with(&old.join("subline-terminal"), &["new", "kept"]);
    win.until("the prompt", Win::at_prompt);
    rig.type_text("echo from-the-old-one\n");
    win.until("the echo", |s| Win::has_line(s, "from-the-old-one"));
    let pid = rig.daemon_pid().unwrap();
    reinstall(&std::path::Path::new(env!("CARGO_BIN_EXE_subline-terminal")).with_file_name("subline-terminald"), &program);
    rig.cli(&["upgrade"]);
    assert_eq!(rig.daemon_pid(), Some(pid));
    let again = rig.open(&["attach", "kept"]);
    again.until("the same session", |s| Win::has_line(s, "from-the-old-one"));
    rig.type_text("echo on\n");
    again.until("typing on", |s| Win::has_line(s, "on"));

    // The other way, with the window's program installed anew too: the window becomes the
    // program now on disk and attaches again.
    drop((win, again));
    let window = rig.dir.join("bin/subline-terminal");
    std::fs::copy(env!("CARGO_BIN_EXE_subline-terminal"), &window).unwrap();
    let mut later = rig.open_with(&window, &["attach", "kept"]);
    later.until("attached", |s| Win::has_line(s, "on"));
    for (from, to) in [(old.join("subline-terminald"), &program), (old.join("subline-terminal"), &window)] {
        reinstall(&from, to);
    }
    let out = rig.command(&window).arg("upgrade").output().unwrap();
    // A build that knows to leave a daemon of a newer protocol be (from protocol 17 on) does.
    if !out.status.success() {
        assert!(String::from_utf8_lossy(&out.stderr).contains("newer"), "{}", String::from_utf8_lossy(&out.stderr));
        rig.cli(&["send", "kept", "echo still-new\r"]);
        later.until("the window on the newer daemon", |s| Win::has_line(s, "still-new"));
        return;
    }
    let out = rig.command(&window).args(["send", "kept", "echo after-both\r"]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    later.until("the window back, on the old build", |s| Win::has_line(s, "after-both"));
    assert!(!later.gone(), "the same process, become the other program");
}

/// cat -v showing what a program that asked for the mouse (`modes`) hears.
fn mouse_app(rig: &Rig, win: &Win, modes: &str) {
    rig.type_text(&format!("printf '{modes}ready\\n'; cat -v\n"));
    win.until("cat, with the mouse", |s| Win::has_line(s, "ready"));
}

fn shows(s: &serde_json::Value, text: &str) -> bool {
    Win::lines(s).iter().any(|l| l.contains(text))
}

#[test]
fn a_program_that_asks_for_the_mouse_hears_clicks_drags_and_the_wheel() {
    let Some((rig, win)) = shell("mouse") else { return };
    mouse_app(&rig, &win, "\\e[?1002h\\e[?1006h");
    let s = win.state().unwrap();
    let row = Win::lines(&s).iter().position(|l| l == "ready").unwrap() + 2;
    rig.point(Win::cell(&s, row, 4));
    rig.button(true);
    rig.point(Win::cell(&s, row, 6));
    rig.button(false);
    rig.wheel(60.0);
    win.until("press, drag, release, wheel", |s| shows(s, &format!("^[[<0;5;{0}M^[[<32;7;{0}M^[[<0;7;{0}m^[[<65;7;{0}M", row + 1)));
    assert!(win.state().unwrap()["selection"].is_null(), "the program's, not a selection");
    // With Shift it is the terminal's.
    rig.key(key::SHIFT, true);
    rig.point(Win::cell(&s, 0, 2));
    rig.button(true);
    rig.point(Win::cell(&s, 0, 7));
    rig.button(false);
    rig.key(key::SHIFT, false);
    win.until("a selection", |s| s["selection"] == "printf");
}

#[test]
fn a_finger_on_a_program_that_asks_for_the_mouse_taps_and_wheels() {
    let Some((mut rig, win)) = shell("mtouch") else { return };
    mouse_app(&rig, &win, "\\e[?1000h\\e[?1006h");
    let s = win.state().unwrap();
    let row = Win::lines(&s).iter().position(|l| l == "ready").unwrap() + 4;
    rig.tap(Win::cell(&s, row, 2));
    win.until("a click", |s| shows(s, &format!("^[[<0;3;{0}M^[[<0;3;{0}m", row + 1)));
    let (x, y) = Win::cell(&s, row, 10);
    let drag: Vec<(f64, f64)> = (0..=10).map(|i| (x, y - 6.0 * i as f64)).collect();
    rig.touch(&[&drag], 30, true);
    win.until("the wheel, down as the finger goes up", |s| shows(s, "^[[<65;11;"));
    assert_eq!(win.state().unwrap()["offset"], 0, "no scrolling of its own");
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

#[test]
fn ctrl_click_and_holding_open_links() {
    let Some((mut rig, win)) = shell("links") else { return };
    rig.type_text("echo see https://example.com/a. ; printf '\\e]8;;https://hyper.example/\\e\\\\here\\e]8;;\\e\\\\\\n'\n");
    let s = win.until("the links", |s| Win::has_line(s, "here"));
    let row = row_of(&s, "see https://example.com/a.");
    rig.key(key::CTRL, true);
    rig.point(Win::cell(&s, row, 10));
    rig.button(true);
    rig.button(false);
    rig.key(key::CTRL, false);
    let log = rig.dir.join("opened");
    let opened = || std::fs::read_to_string(&log).unwrap_or_default();
    rig::wait("the address opened", || (opened().trim() == "https://example.com/a").then_some(()));
    let here = row_of(&s, "here");
    rig.touch(&[&[Win::cell(&s, here, 1)]], 16, false);
    win.until("held", |s| s["selection"] == "here");
    rig.touch_more(&[&[Win::cell(&s, here, 1)]], 16, true);
    let m = win.until("the menu", |s| !s["menu"].is_null());
    assert_eq!(menu_words(&m)[0], "링크 열기");
    rig.tap(menu_item(&m, "링크 열기"));
    rig::wait("the hyperlink opened", || opened().lines().any(|l| l == "https://hyper.example/").then_some(()));
    assert!(win.state().unwrap()["copied"].is_null(), "opened, not copied");
}

#[test]
fn finding_goes_to_each_match_and_esc_stops() {
    let Some((rig, win)) = shell("find") else { return };
    rig.type_text("for i in 1 2 3; do echo needle-$i; seq 1 60; done\n");
    win.until("the output", |s| Win::has_line(s, "60") && Win::at_prompt(s));
    rig.chord(&[key::CTRL, key::SHIFT, key::F]);
    win.until("the bar", |s| !s["find"].is_null());
    rig.type_text("needle-");
    // The command line has it too.
    let s = win.until("four found", |s| s["find"][1] == 4);
    assert_eq!(s["find"][0], "needle-");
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

#[test]
fn a_fractional_scale_draws_at_the_displays_pixels() {
    let Some(mut rig) = Rig::start_with("frac", (1800, 1200), 1.5) else { return };
    let win = rig.open(&["new", "frac"]);
    let s = win.until("the prompt at 1.5", |s| s["scale"] == 1.5 && Win::at_prompt(s));
    let (w, h) = (f(&s["size"][0]), f(&s["size"][1]));
    assert_eq!((f(&s["buffer"][0]), f(&s["buffer"][1])), ((w * 1.5).round(), (h * 1.5).round()));
    assert_eq!(f(&s["cell"][1]), (14.0f64 * 1.5 * 1.3).round() / 1.5, "cells of the font at its pixels");
    rig.type_text("echo sharp\n");
    win.until("typing", |s| Win::has_line(s, "sharp"));
    rig.shot("fractional");
}

#[test]
fn box_drawing_and_powerline_are_drawn() {
    let Some((rig, win)) = shell("boxes") else { return };
    std::fs::write(
        rig.dir.join("home/boxes.txt"),
        "┌──┬──┐ ╔══╦══╗ ┏━━┳━━┓ ╭──╮ ▁▂▃▄▅▆▇█ ░▒▓\n│ab│cd│ ║ab║cd║ ┃ab┃cd┃ │  │ ▖▗▘▙▚▛▜▝▞▟\n├──┼──┤ ╠══╬══╣ ┣━━╋━━┫ ╰──╯ ┄┅┆┇ ╱╲╳\n└──┴──┘ ╚══╩══╝ ┗━━┻━━┛  \u{e0b0}\u{e0b1}\u{e0b2}\u{e0b3}\u{e0b4}\u{e0b6} \u{e0b8}\u{e0ba}\u{e0bc}\u{e0be}\n",
    )
    .unwrap();
    rig.type_text("cat ~/boxes.txt\n");
    win.until("the boxes", |s| Win::lines(s).iter().any(|l| l.starts_with("└──┴──┘")) && Win::at_prompt(s));
    let shot = rig.dir.join("boxes.png");
    rig.settle();
    rig.screenshot(&shot);
    assert!(colours(&shot) > 2);
    rig.shot("boxes");
}

/// The colour of a pixel of a screenshot.
fn pixel(path: &std::path::Path, (x, y): (u32, u32)) -> [u8; 3] {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    let px = info.color_type.samples();
    let i = (y * info.width + x) as usize * px;
    [buf[i], buf[i + 1], buf[i + 2]]
}

#[test]
fn line_height_padding_and_opacity_from_the_settings() {
    let Some(mut rig) = Rig::start("looks") else { return };
    rig.configure("line_height = 2.0\n[window]\ntopbar = false\npadding = 20\n");
    let win = rig.open(&["new", "looks"]);
    let s = win.until("the prompt", Win::at_prompt);
    assert_eq!((f(&s["cell"][1]), f(&s["origin"][0]), f(&s["origin"][1])), (28.0, 20.0, 20.0));
    let at = rig.dir.join("opaque.png");
    rig.settle();
    rig.screenshot(&at);
    let (x, y) = (600, 500);
    assert_eq!(pixel(&at, (x, y)), [0x1e, 0x1e, 0x2e], "the background as it is");
    rig.configure("line_height = 2.0\n[window]\ntopbar = false\npadding = 20\nopacity = 0.5\n");
    win.until("half seen through", |s| s["background"] == "1e1e2e" && s["frames"].as_u64() > Some(0));
    rig::wait("a frame with the new opacity", || {
        rig.screenshot(&at);
        (pixel(&at, (x, y)) != [0x1e, 0x1e, 0x2e]).then_some(())
    });
}

#[test]
fn output_while_looking_back_with_the_history_full_leaves_the_view_still() {
    let Some((rig, win)) = shell("full") else { return };
    rig.type_text("seq 1 12000\n");
    let s = win.until("the numbers", |s| Win::has_line(s, "12000") && Win::at_prompt(s));
    rig.point(middle(&s));
    rig.wheel(-400.0);
    let up = win.until("looking back", |s| s["offset"].as_u64() > Some(10) && s["offset"] == s["shown_offset"]);
    rig.cli(&["send", "full", "seq 20000 20050\r"]);
    std::thread::sleep(Duration::from_millis(1500));
    let after = win.state().unwrap();
    assert_eq!(Win::lines(&after), Win::lines(&up), "the view moved");
}

#[test]
fn a_zoomed_page_moved_past_its_top_scrolls_the_history() {
    let Some((mut rig, win)) = shell("zhist") else { return };
    rig.type_text("seq 1 300\n");
    win.until("the numbers", |s| Win::has_line(s, "300") && Win::at_prompt(s));
    rig.locate(&win);
    let s = zoomed(&mut rig, &win);
    let zoom = f(&s["zoom"]);
    let (x, y) = middle(&s);
    // Down a long way, slowly, in the part in sight (the window may be lifted above the
    // keyboard): to the page's top, then on into the history.
    let top = 300.0f64.max(40.0 - rig.origin.1);
    for _ in 0..3 {
        let pull: Vec<(f64, f64)> = (0..=20).map(|i| (x, top + 20.0 * i as f64)).collect();
        rig.touch(&[&pull], 40, true);
        std::thread::sleep(Duration::from_millis(300));
    }
    let _ = y;
    let bottom = f(&s["size"][1]) - 20.0;
    let up = win.until("back in the history", |s| s["offset"].as_u64() > Some(5) && !s["scrolling"].as_bool().unwrap());
    assert_eq!(f(&up["pan"][1]), 0.0, "the page at its top");
    assert_eq!(f(&up["zoom"]), zoom, "still zoomed");
    // Up again: the page to its bottom, then the history down to the live screen.
    for _ in 0..10 {
        if win.state().unwrap()["offset"] == 0 {
            break;
        }
        let push: Vec<(f64, f64)> = (0..=20).map(|i| (x, bottom - 20.0 * i as f64)).collect();
        rig.touch(&[&push], 40, true);
        std::thread::sleep(Duration::from_millis(300));
    }
    win.until("the live screen", |s| s["offset"] == 0 && f(&s["scroll_px"]) == 0.0 && !s["scrolling"].as_bool().unwrap());
}

#[test]
fn the_scrollbar_shows_where_the_view_is_and_its_thumb_drags_it() {
    let Some((mut rig, win)) = shell("sbar") else { return };
    std::fs::write(rig.dir.join("home/int.sh"), rig.cli(&["shell-integration", "bash"])).unwrap();
    rig.type_text(". ~/int.sh\n");
    rig.type_text("seq 1 200\n");
    rig.type_text("seq 1 200\n");
    let s = win.until("the output", |s| Win::lines(s).iter().filter(|l| *l == "200").count() == 1 && Win::at_prompt(s));
    assert!(s["scrollbar"].is_null(), "none at the bottom, still");
    rig.point(middle(&s));
    rig.wheel(-400.0);
    let up = win.until("the bar with the prompts' ticks", |s| s["scrollbar"][2].as_u64() >= Some(3));
    let (top, height) = (f(&up["scrollbar"][0]), f(&up["scrollbar"][1]));
    rig.shot("scrollbar");
    // The thumb, dragged with the mouse to the top.
    // A little in from the edge, which the compositor keeps.
    let x = f(&up["size"][0]) - 14.0;
    rig.point((x, top + height / 2.0));
    rig.locate(&win);
    rig.point((x, top + height / 2.0));
    rig.button(true);
    // To the top of what is in sight: the window may be lifted above the on-screen keyboard.
    rig.point((x, 40.0 - rig.origin.1));
    rig.button(false);
    win.until("far up", |s| s["offset"].as_u64().unwrap() * 2 > s["history"].as_u64().unwrap() && f(&s["scrollbar"][0]) < top);
    // A finger on the track at the window's bottom: the thumb goes there, the view to the bottom.
    let low = f(&up["size"][1]) - 4.0;
    rig.touch(&[&[(x, low - 30.0), (x, low - 15.0), (x, low), (x, low)]], 30, true);
    let s = win.until("the bottom", |s| s["offset"] == 0);
    assert!(!s["scrollbar"].is_null(), "still there a moment");
    win.until("and gone after it", |s| s["scrollbar"].is_null());
}

#[test]
fn looking_back_does_not_tell_a_cursor_out_of_sight() {
    let Some((mut rig, win)) = shell("lift") else { return };
    rig.type_text("seq 1 200\n");
    win.until("x", |s| Win::at_prompt(s) && Win::has_line(s, "200"));
    // The cursor on the bottom row lifts the window above the keyboard, as it should.
    rig.locate(&win);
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
    std::thread::sleep(Duration::from_millis(500));
    let s = win.state().unwrap();
    assert!(s["offset"].as_u64() > Some(0));
    assert!(s["badge"].is_null(), "no new output came");
}

#[test]
fn toggle_wrap_shows_long_lines_whole_to_move_along_sideways() {
    let Some((mut rig, win)) = shell("unwrap") else { return };
    rig.type_text("printf 'a%.0s' {1..300}; echo; echo short\n");
    let s = win.until("the long line, wrapped", |s| Win::has_line(s, "short") && Win::at_prompt(s));
    let cols = s["cols"].as_u64().unwrap() as usize;
    assert!(Win::lines(&s).iter().any(|l| l.len() == cols && l.chars().all(|c| c == 'a')), "wrapped at {cols}");
    rig.chord(&[key::CTRL, key::SHIFT, key::G]);
    let s = win.until("whole", |s| s["unwrap"] == true && Win::lines(s).iter().any(|l| l.len() == 300 && l.chars().all(|c| c == 'a')));
    assert!(s["screen_cols"].as_u64() >= Some(300));
    rig.locate(&win);
    let s = win.state().unwrap();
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

    // Typing a long line, the view follows the cursor along.
    rig.type_text(&format!("echo {}", "b".repeat(250)));
    win.until("along with the cursor", |s| f(&s["along_px"]) > 0.0);
    rig.chord(&[key::CTRL, key::C]);
    rig.chord(&[key::CTRL, key::SHIFT, key::G]);
    win.until("wrapped again", |s| s["unwrap"] == false && f(&s["along_px"]) == 0.0 && s["screen_cols"] == s["cols"]);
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
    let Some(mut rig) = Rig::start_without_keyboard("alongbar") else { return };
    let win = rig.open(&["new", "alongbar"]);
    win.until("the prompt", Win::at_prompt);
    rig.chord(&[key::CTRL, key::SHIFT, key::G]);
    rig.type_text("printf 'a%.0s' {1..600}; echo\n");
    let s = win.until("the long line", |s| s["screen_cols"].as_u64() >= Some(600) && Win::at_prompt(s));
    assert!(s["along_bar"].is_null(), "none at the start");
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

fn menu_words(s: &serde_json::Value) -> Vec<String> {
    s["menu"].as_array().map(|m| m.iter().map(|i| i[0].as_str().unwrap().to_owned()).collect()).unwrap_or_default()
}

/// The middle of a menu item, logical pixels.
fn menu_item(s: &serde_json::Value, words: &str) -> (f64, f64) {
    let item = s["menu"].as_array().unwrap().iter().find(|i| i[0] == words).unwrap_or_else(|| panic!("no {words:?} in {:?}", s["menu"]));
    let r: Vec<f64> = item[1].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

fn picker_rows(s: &serde_json::Value) -> Vec<String> {
    s["picker"].as_array().map(|r| r.iter().map(|v| v.as_str().unwrap().to_owned()).collect()).unwrap_or_default()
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

#[test]
fn a_pictures_cells_without_the_picture_are_counted_and_left_blank() {
    let Some((rig, win)) = shell("picture") else { return };
    // U+10EEEE three times in colour 9, the first with the marks of row 0 and column 0.
    rig.type_text("printf '\\033[38;5;9m\\364\\216\\273\\256\\314\\205\\314\\205\\364\\216\\273\\256\\364\\216\\273\\256\\033[m.\\n'\n");
    let s = win.until("the picture's cells", |s| s["picture_cells"] == 3);
    assert!(Win::has_line(&s, "\u{10EEEE}\u{305}\u{305}\u{10EEEE}\u{10EEEE}."), "{:?}", Win::lines(&s));
    assert_eq!(s["pictured_cells"], 0);
    assert_eq!((s["pictures"].as_array().map(Vec::len), s["textures"].as_array().map(Vec::len)), (Some(0), Some(0)));
    rig.shot("picture-cells");
}

fn pane_names(s: &serde_json::Value) -> Vec<String> {
    s["panes"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn a_split_opens_a_new_session_beside_and_both_panes_take_typing() {
    let Some((rig, win)) = shell("split") else { return };
    rig.chord(&[key::CTRL, key::SHIFT, key::D]);
    let s = win.until("two panes, the new one at its prompt", |s| s["panes"].as_array().unwrap().len() == 2 && s["focus"] == 1 && Win::at_prompt(s));
    let new = pane_names(&s)[1].clone();
    assert_ne!(new, "split");
    rig.type_text("echo on-the-right\n");
    win.until("typed in the new pane", |s| s["name"] == new.as_str() && Win::has_line(s, "on-the-right"));
    rig.chord(&[key::CTRL, key::SHIFT, key::LEFT]);
    win.until("the keys back to the first", |s| s["focus"] == 0 && s["name"] == "split");
    rig.type_text("echo on-the-left\n");
    let s = win.until("typed in the first pane", |s| Win::has_line(s, "on-the-left"));
    assert!(!Win::has_line(&s, "on-the-right"), "each its own session");
    let ls = rig.cli(&["ls"]);
    assert!(ls.lines().any(|l| l.starts_with(&format!("{new}\t"))), "{ls}");
    // Closing a pane leaves its session.
    rig.chord(&[key::CTRL, key::SHIFT, key::W]);
    win.until("one pane", |s| s["panes"].as_array().unwrap().len() == 1);
    assert!(rig.cli(&["ls"]).lines().any(|l| l.starts_with("split\tdetached")), "{}", rig.cli(&["ls"]));
}

#[test]
fn run_beside_typed_in_the_windows_shell_opens_a_pane_and_the_keys_stay_in_that_shell() {
    let Some((rig, win)) = shell("lead") else { return };
    rig.type_text("echo \"<$(subline-terminal run --beside --name worker -- sh)>\"\n");
    let s = win.until("the worker's pane, the keys left", |s| pane_names(s) == ["lead", "worker"] && s["focus"] == 0 && Win::at_prompt(s));
    assert!(Win::has_line(&s, "<worker>"), "the name printed once the window answered");
    rig.type_text("echo still-$((6*7))\n");
    let s = win.until("typed in the shell that asked", |s| s["name"] == "lead" && Win::has_line(s, "still-42"));
    assert_eq!(s["focus"], 0);
    let ls = rig.cli(&["ls", "--json"]);
    let list: serde_json::Value = serde_json::from_str(&ls).unwrap();
    let id = |name: &str| list.as_array().unwrap().iter().find(|s| s["name"] == name).map(|s| s["id"].clone()).unwrap();
    let worker = list.as_array().unwrap().iter().find(|s| s["name"] == "worker").unwrap();
    assert_eq!(worker["beside"], id("lead"), "{ls}");
}

/// `subline-terminal claude` in the window's shell, with a claude that starts a teammate as
/// Claude Code 2.1.335 does: the teammate opens in a pane beside it and the keys stay.
#[test]
fn a_teammate_claude_starts_through_tmux_opens_beside_it_and_the_keys_stay() {
    use std::os::unix::fs::PermissionsExt;

    let Some((rig, win)) = shell("lead") else { return };
    let fake = rig.dir.join("fake");
    std::fs::create_dir_all(&fake).unwrap();
    let claude = fake.join("claude");
    let script = "#!/bin/sh\necho \"<$(tmux -S \"${TMUX%%,*}\" split-window -d -t \"$TMUX_PANE\" -h -l 70% -P -F '#{pane_id}' -- cat)>\"\n";
    std::fs::write(&claude, script).unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
    rig.type_text(&format!("PATH={}:$PATH subline-terminal claude\n", fake.display()));
    win.until("the teammate's pane, the keys left", |s| pane_names(s) == ["lead", "cat"] && s["focus"] == 0 && Win::at_prompt(s));
    let list: serde_json::Value = serde_json::from_str(&rig.cli(&["ls", "--json"])).unwrap();
    let cat = list.as_array().unwrap().iter().find(|s| s["name"] == "cat").unwrap()["id"].clone();
    win.until("its pane printed", |s| Win::has_line(s, &format!("<%{cat}>")));
}

#[test]
fn three_panes_come_back_as_they_were_when_the_window_is_installed_anew() {
    let Some(mut rig) = Rig::start("three") else { return };
    let window = rig.dir.join("bin/subline-terminal");
    std::fs::copy(env!("CARGO_BIN_EXE_subline-terminal"), &window).unwrap();
    let win = rig.open_with(&window, &["new", "three"]);
    win.until("the prompt", Win::at_prompt);
    rig.chord(&[key::CTRL, key::SHIFT, key::D]);
    win.until("two panes", |s| s["panes"].as_array().unwrap().len() == 2 && Win::at_prompt(s));
    rig.chord(&[key::CTRL, key::SHIFT, key::D]);
    let before = win.until("three panes", |s| s["panes"].as_array().unwrap().len() == 3 && Win::at_prompt(s));
    assert_eq!(before["layout"]["mode"], "master-stack");
    rig.type_text("echo in-the-third\n");
    win.until("the echo", |s| Win::has_line(s, "in-the-third"));
    let program = rig.dir.join("bin/subline-terminald");
    for (from, to) in [(program.clone(), &program), (window.clone(), &window)] {
        let copy = rig.dir.join("copy");
        std::fs::copy(&from, &copy).unwrap();
        reinstall(&copy, to);
    }
    rig.cli(&["upgrade"]);
    let after = win.until("the window back with its panes", |s| s["panes"].as_array().unwrap().len() == 3 && Win::has_line(s, "in-the-third"));
    assert_eq!(pane_names(&after), pane_names(&before));
    assert_eq!((&after["layout"]["mode"], &after["focus"]), (&before["layout"]["mode"], &before["focus"]));
    for (a, b) in rects(&after).iter().zip(rects(&before)) {
        assert!(a.iter().zip(&b).all(|(a, b)| (a - b).abs() <= 2.0), "{a:?} where it was at {b:?}");
    }
}

fn rects(s: &serde_json::Value) -> Vec<Vec<f64>> {
    s["panes"].as_array().unwrap().iter().map(|p| p["rect"].as_array().unwrap().iter().map(f).collect()).collect()
}

#[test]
fn a_window_of_three_panes_closed_opens_again_as_it_was_once() {
    let Some((mut rig, mut win)) = three_panes("again") else { return };
    rig.chord(&[key::CTRL, key::SHIFT, key::LEFT]);
    let before = win.until("the keys on the master", |s| s["focus"] == 0);
    rig.close();
    rig::wait("the window to go", || win.gone().then_some(()));
    // As the settings' `start = recent` says.
    let again = rig.open(&[]);
    let after = again.until("the three panes back", |s| pane_count(s) == 3 && pane_names(s) == pane_names(&before));
    assert_eq!((&after["layout"]["mode"], &after["focus"]), (&before["layout"]["mode"], &before["focus"]));
    for (a, b) in rects(&after).iter().zip(rects(&before)) {
        assert!(a.iter().zip(&b).all(|(a, b)| (a - b).abs() <= 2.0), "{a:?} where it was at {b:?}");
    }
    // Taken back once: another window shows a session alone.
    let another = rig.open(&[]);
    another.until("a window of one pane", |s| pane_count(s) == 1 && Win::at_prompt(s));
}

fn pane_count(s: &serde_json::Value) -> usize {
    s["panes"].as_array().unwrap().len()
}

/// A window on session `name` split twice: the master at the left, two stacked at its right.
fn three_panes(name: &str) -> Option<(Rig, Win)> {
    let (rig, win) = shell(name)?;
    for n in [2, 3] {
        rig.chord(&[key::CTRL, key::SHIFT, key::D]);
        win.until("another pane at its prompt", |s| pane_count(s) == n && Win::at_prompt(s));
    }
    Some((rig, win))
}

fn grid(s: &serde_json::Value, pane: usize) -> (u64, u64) {
    let p = &s["panes"][pane];
    (p["cols"].as_u64().unwrap(), p["rows"].as_u64().unwrap())
}

/// Presses at `from`, moves to `to` on the way through `via`, and lets go.
fn drag(rig: &Rig, from: (f64, f64), via: (f64, f64), to: (f64, f64)) {
    rig.point(from);
    rig.button(true);
    rig.point(via);
    rig.point(to);
    rig.button(false);
}

#[test]
fn dragging_a_border_resizes_the_two_panes_beside_it_and_their_sessions() {
    let Some((rig, win)) = three_panes("border") else { return };
    let s = win.state().unwrap();
    let ((master, master_rows), (top, top_rows), bottom) = (grid(&s, 0), grid(&s, 1), grid(&s, 2));
    let border = |s: &serde_json::Value, node: &[usize]| {
        let b = s["layout"]["borders"].as_array().unwrap().iter().find(|b| b[0] == serde_json::json!(node));
        let b = b.unwrap_or_else(|| panic!("no border at {node:?} in {}", s["layout"])).clone();
        let r: Vec<f64> = b[2].as_array().unwrap().iter().map(f).collect();
        (r[0], r[1], r[2], r[3])
    };
    let (x, y, _, h) = border(&s, &[]);
    // A quarter down, beside the top of the stack: halfway is where the bottom one's header starts.
    let at = (x, y + h / 4.0);
    drag(&rig, at, (at.0 - 40.0, at.1), (at.0 - 120.0, at.1));
    let s = win.until("the master narrower, the stack wider", |s| grid(s, 0).0 < master && grid(s, 1).0 > top);
    assert_eq!(grid(&s, 0).1, master_rows, "as tall as it was");
    assert_eq!(grid(&s, 1).0, grid(&s, 2).0, "the stack's panes as wide as each other");
    let (cols, rows) = grid(&s, 2);
    rig.type_text("stty size\n");
    win.until("the session told its new width", |s| Win::has_line(s, &format!("{rows} {cols}")));

    let (x, y, w, _) = border(&s, &[1]);
    // Just above it: the bottom pane's header starts on the line itself.
    let (master, at) = (grid(&s, 0), (x + w / 2.0, y - 2.0));
    drag(&rig, at, (at.0, at.1 + 20.0), (at.0, at.1 + 60.0));
    let s = win.until("the top of the stack taller", |s| grid(s, 1).1 > top_rows && grid(s, 2).1 < bottom.1);
    assert_eq!(grid(&s, 0), master, "the master left alone");
    let (cols, rows) = grid(&s, 2);
    rig.type_text("stty size\n");
    win.until("the session told its new height", |s| Win::has_line(s, &format!("{rows} {cols}")));
    rig.shot("border-dragged");
}

#[test]
fn a_stack_pane_dragged_by_its_header_to_the_left_edge_takes_a_third_there() {
    let Some((rig, win)) = three_panes("dock") else { return };
    let s = win.state().unwrap();
    let names = pane_names(&s);
    let cell_h = f(&s["cell"][1]);
    let rect = |pane: usize| -> Vec<f64> { s["panes"][pane]["rect"].as_array().unwrap().iter().map(f).collect() };
    let (bottom, master) = (rect(2), rect(0));
    let header = (bottom[0] + bottom[2] * 0.3, bottom[1] + cell_h / 2.0);
    let edge = (master[0] + 4.0, master[1] + master[3] / 2.0);
    drag(&rig, header, (master[0] + master[2] / 2.0, edge.1), edge);
    let s = win.until("three panes in a row, the dragged one first", |s| {
        pane_names(s) == [names[2].clone(), names[0].clone(), names[1].clone()] && s["layout"]["tree"]["children"].as_array().is_some_and(|c| c.len() == 3)
    });
    assert_eq!(s["focus"], 0, "the pane dragged has the keys");
    assert_eq!(s["name"], names[2].as_str(), "and is still on its session");
    let width = f(&s["panes"][0]["rect"][2]);
    let total: f64 = s["panes"].as_array().unwrap().iter().map(|p| f(&p["rect"][2])).sum();
    assert!((width / total - 1.0 / 3.0).abs() < 0.03, "a third: {width} of {total}");
    rig.shot("docked-left");
}
