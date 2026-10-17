//! The window run as it is, in a headless subline, driven by real input.

mod rig;

use std::time::{Duration, Instant};

use rig::{Rig, Win, key};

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
fn holding_then_dragging_selects_and_letting_go_copies() {
    let Some((mut rig, win)) = shell("select") else { return };
    rig.type_text("echo alpha beta gamma\n");
    let s = win.until("the echo", |s| Win::has_line(s, "alpha beta gamma"));
    let row = row_of(&s, "alpha beta gamma");
    rig.touch(&[&[Win::cell(&s, row, 1)]], 16, false);
    win.until("the word held", |s| s["selection"] == "alpha");
    rig.touch_more(&[&[Win::cell(&s, row, 8), Win::cell(&s, row, 14)]], 30, true);
    win.until("copied", |s| s["copied"] == "alpha beta gamma");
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
fn the_picker_attaches_on_a_tap() {
    let Some(mut rig) = Rig::start("picker") else { return };
    let mut first = rig.open(&["new", "kept"]);
    first.until("the prompt", Win::at_prompt);
    rig.close();
    rig::wait("the window to go", || first.gone().then_some(()));
    let picker = rig.open(&[]);
    let s = picker.until("the session listed", |s| s["picker"].as_array().is_some_and(|rows| rows.iter().any(|r| r.as_str().unwrap().contains("kept"))));
    let rows: Vec<String> = s["picker"].as_array().unwrap().iter().map(|r| r.as_str().unwrap().to_owned()).collect();
    let row = rows.iter().position(|r| r.contains("kept")).unwrap();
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
    let new = rig.dir.join("bin/new");
    std::fs::copy(&program, &new).unwrap();
    std::fs::rename(&new, &program).unwrap();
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

/// As on the tablet: a big display at twice the pixels.
#[test]
fn ctrl_c_stops_a_flood_soon_on_a_big_display() {
    let Some(mut rig) = Rig::start_with("flood2", (2560, 1600), 2) else { return };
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
fn ctrl_shift_r_renames_the_session() {
    let Some((rig, win)) = shell("before") else { return };
    rig.chord(&[key::CTRL, key::SHIFT, key::R]);
    win.until("the picker, renaming", |s| s["picker"].as_array().is_some_and(|r| r.iter().any(|r| r.as_str().unwrap().contains("before의 새 이름: before"))));
    for _ in 0.."before".len() {
        rig.chord(&[key::BACKSPACE]);
    }
    rig.type_text("after\n");
    rig::wait("the new name", || rig.cli(&["ls"]).lines().any(|l| l.starts_with("after\t")).then_some(()));
}

#[test]
fn ctrl_shift_comma_opens_the_settings_file() {
    let Some((rig, _win)) = shell("open") else { return };
    rig.chord(&[key::CTRL, key::SHIFT, key::COMMA]);
    let opened = rig::wait("the file opened", || std::fs::read_to_string(rig.dir.join("opened")).ok());
    let path = rig.dir.join("cfg/subline-terminal/config.toml");
    assert_eq!(opened.trim(), path.display().to_string());
    assert!(std::fs::read_to_string(&path).unwrap().contains("config schema"), "made with a pointer to the schema");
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

#[test]
fn a_title_bar_of_its_own_when_asked_and_its_button_closes() {
    let Some(mut rig) = Rig::start("bar") else { return };
    rig.configure("[window]\ndecorations = \"client\"\n");
    let mut win = rig.open(&["new", "bar"]);
    let s = win.until("the prompt", Win::at_prompt);
    assert!(!s["close"].is_null(), "a close button");
    let rows = s["rows"].as_u64().unwrap();
    rig.shot("bar");
    rig.configure("[window]\ndecorations = \"none\"\n");
    win.until("no bar", |s| s["close"].is_null() && s["rows"].as_u64() > Some(rows));
    rig.configure("[window]\ndecorations = \"client\"\n");
    let s = win.until("the bar again", |s| !s["close"].is_null() && s["rows"].as_u64() == Some(rows));
    let c = &s["close"];
    rig.point((f(&c[0]) + f(&c[2]) / 2.0, f(&c[1]) + f(&c[3]) / 2.0));
    rig.button(true);
    rig.button(false);
    rig::wait("the window to go", || win.gone().then_some(()));
    assert!(rig.cli(&["ls"]).lines().any(|l| l.starts_with("bar\tdetached")));
}
