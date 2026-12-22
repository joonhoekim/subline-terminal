//! What the programs in a session ask of the window and hear from it: keys, the mouse, focus,
//! notifications, colours, the cursor, pictures, and a flood of output stopped.

use std::time::{Duration, Instant};

use super::helpers::*;
use super::rig::{self, Rig, Win, key};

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

/// How many times longer than on a machine with nothing else to do some work takes now: what a
/// thread waits for a tenth of a second of its own CPU time, against that tenth.
fn busy() -> f64 {
    let ran = || {
        let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // Safety: the clock is written into a timespec of this function's.
        assert_eq!(unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) }, 0);
        Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
    };
    let work = Duration::from_millis(100);
    let (since, before) = (Instant::now(), ran());
    while ran() - before < work {
        std::hint::spin_loop();
    }
    since.elapsed().div_duration_f64(work).max(1.0)
}

/// The flood may keep Ctrl+C waiting for a second at most, on a machine that is not busy with
/// other things: on one that is, all that takes part waits for its turns as well.
fn flood(rig: &Rig, win: &Win) {
    rig.type_text("yes\n");
    win.until("the flood", |s| Win::lines(s).iter().filter(|l| *l == "y").count() > 20);
    win.until("the flood going on", |s| s["history"].as_u64() >= Some(5000));
    let before = busy();
    let t = Instant::now();
    rig.chord(&[key::CTRL, key::C]);
    win.until("the prompt", Win::at_prompt);
    let took = t.elapsed();
    let busy = before.max(busy());
    eprintln!("Ctrl+C to the prompt in a flood: {took:?}, the machine {busy:.1} times as slow as alone");
    assert!(took < Duration::from_secs(1).mul_f64(busy), "took {took:?}, the machine {busy:.1} times as slow as alone");
}

#[test]
fn shift_enter_at_the_shell_prompt_does_not_run_the_line() {
    let Some((rig, win)) = shell("newline") else { return };
    rig.type_text("echo first");
    rig.chord(&[key::SHIFT, key::ENTER]);
    rig.type_text("echo second");
    let draft = win.until("the second command in the draft", |s| Win::lines(s).iter().any(|l| l.contains("echo second")));
    assert!(!Win::has_line(&draft, "first"));
    rig.type_text("\n");
    win.until("both commands ran on Enter", |s| Win::has_line(s, "first") && Win::has_line(s, "second"));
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
fn a_program_that_asks_hears_that_the_focus_went_to_another_window() {
    let Some((mut rig, first)) = shell("focus") else { return };
    rig.type_text("printf '\\e[?1004hready\\n'; cat -v\n");
    first.until("cat", |s| Win::has_line(s, "ready"));
    let other = rig.open(&["new", "other"]);
    other.until("the other prompt", Win::at_prompt);
    first.until("told focus went", |s| !s["focused"].as_bool().unwrap() && Win::lines(s).iter().any(|l| l.contains("^[[O")));
}

#[test]
fn only_a_window_that_is_not_looked_at_shows_its_programs_notification() {
    let Some((mut rig, first)) = shell("unfocused") else { return };
    let other = rig.open(&["new", "other"]);
    other.until("the other prompt, with the keys", |s| s["focused"] == true && Win::at_prompt(s));
    first.until("no longer looked at", |s| s["focused"] == false);
    rig.cli(&["send", "other", "printf '\\033]9;seen\\007'; echo printed\r"]);
    other.until("the printf done", |s| Win::at_prompt(s) && Win::has_line(s, "printed"));
    rig.cli(&["send", "unfocused", "printf '\\033]777;notify;Claude;waiting\\007'\r"]);
    let said = rig::wait("the notification", || std::fs::read_to_string(rig.dir.join("notified")).ok().filter(|n| n.ends_with('\n')));
    // The one from the window looked at, which came first, is not there.
    assert_eq!(said, "--app-name=subline-terminal -- Claude waiting\n");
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
    // The echo goes off before the question: an answer that came before `read` would be echoed.
    rig.type_text("stty -echo; printf '\\e]11;?\\a' > /dev/tty; read -r -s -t 2 -d $'\\a' a; echo \"<${a#?}>\" | cat -v; stty echo\n");
    win.until("the answer", |s| Win::has_line(s, "<]11;rgb:1010/2020/3030>"));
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
}

#[test]
fn shift_wheel_reaches_a_workbench_started_through_a_launcher() {
    let Some((rig, win)) = shell("slc-view-mouse") else { return };
    mouse_app(&rig, &win, "\\e[?1002h\\e[?1006h");
    let s = win.state().unwrap();
    rig.point(Win::cell(&s, 2, 4));
    rig.key(key::SHIFT, true);
    rig.wheel(60.0);
    rig.wheel(-60.0);
    rig.key(key::SHIFT, false);
    win.until("shift and both wheel directions", |s| shows(s, "^[[<69;5;3M") && shows(s, "^[[<68;5;3M"));
}

#[test]
fn a_drag_with_shift_selects_where_a_program_asked_for_the_mouse() {
    let Some((rig, win)) = shell("mouse-shift") else { return };
    mouse_app(&rig, &win, "\\e[?1002h\\e[?1006h");
    let s = win.state().unwrap();
    rig.key(key::SHIFT, true);
    rig.point(Win::cell(&s, 0, 2));
    rig.button(true);
    rig.point(Win::cell(&s, 0, 7));
    rig.button(false);
    rig.key(key::SHIFT, false);
    win.until("a selection", |s| s["selection"] == "printf");
}

#[test]
fn a_tap_on_a_program_that_asks_for_the_mouse_is_a_click() {
    let Some((mut rig, win)) = shell("mtouch") else { return };
    mouse_app(&rig, &win, "\\e[?1000h\\e[?1006h");
    let s = win.state().unwrap();
    let row = Win::lines(&s).iter().position(|l| l == "ready").unwrap() + 4;
    rig.tap(Win::cell(&s, row, 2));
    win.until("a click", |s| shows(s, &format!("^[[<0;3;{0}M^[[<0;3;{0}m", row + 1)));
}

#[test]
fn a_finger_drawn_over_a_program_that_asks_for_the_mouse_is_the_wheel() {
    let Some((mut rig, win)) = shell("mtouch-wheel") else { return };
    mouse_app(&rig, &win, "\\e[?1000h\\e[?1006h");
    let s = win.state().unwrap();
    let row = Win::lines(&s).iter().position(|l| l == "ready").unwrap() + 4;
    let (x, y) = Win::cell(&s, row, 10);
    let drag: Vec<(f64, f64)> = (0..=10).map(|i| (x, y - 6.0 * i as f64)).collect();
    rig.touch(&[&drag], 30, true);
    win.until("the wheel, down as the finger goes up", |s| shows(s, "^[[<65;11;"));
    assert_eq!(win.state().unwrap()["offset"], 0, "no scrolling of its own");
}

#[test]
fn a_captured_image_command_offers_a_thumbnail_without_typing_or_drawing_in_the_pty() {
    let Some((rig, win)) = shell_anywhere("preview") else { return };
    let file = std::fs::File::create(rig.dir.join("one.png")).unwrap();
    let mut writer = png::Encoder::new(file, 32, 16).write_header().unwrap();
    writer.write_image_data(&[200; 32 * 16]).unwrap();
    writer.finish().unwrap();
    let list: serde_json::Value = serde_json::from_str(&rig.cli(&["ls", "--json"])).unwrap();
    image::RgbaImage::new(32, 16).save(rig.dir.join("two.webp")).unwrap();
    let offer = |id: u64, path: &str| {
        let mut command = rig.command(env!("CARGO_BIN_EXE_subline-terminal"));
        command.current_dir(&rig.dir).env("SUBLINE_TERMINAL_ID", id.to_string());
        let out = subline_terminal_testkit::output(command.args(["image", path]));
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, "Picture preview in subline-terminal (32 × 16)\n".as_bytes());
        assert!(out.stderr.is_empty());
    };
    let id = list[0]["id"].as_u64().unwrap();
    offer(id, "one.png");
    let dir = rig.dir.join(format!("st.sock.pictures-{id}"));
    let marker = tempfile::Builder::new().prefix("child-203-").tempfile_in(&dir).unwrap();
    assert!(subline_terminal_proto::paths::picture_child(&dir).is_none());
    marker.as_file().try_lock_shared().unwrap();
    offer(203, "two.webp");
    let state = win.state().unwrap();
    assert_eq!(state["picture_cells"], 0);
    assert!(Win::at_prompt(&state));
    rig.shot("captured-image");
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
