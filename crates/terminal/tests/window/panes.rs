//! Panes: a split and a session opened beside, the panes kept over a hot restart and a closed
//! window, and borders and headers dragged.

use subline_terminal_testkit::reinstall;

use super::helpers::*;
use super::rig::{self, Rig, Win, key};

/// The settings of the tests that know where master stack puts the panes, whatever the
/// window's size.
const MASTER_STACK: &str = "[panes]\nlayout = \"master-stack\"\n";

#[test]
fn a_split_opens_a_new_session_beside_and_both_panes_take_typing() {
    let Some(mut rig) = Rig::anywhere("split") else { return };
    rig.configure(MASTER_STACK);
    let win = rig.open(&["new", "split"]);
    win.until("the prompt", Win::at_prompt);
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
    // Under the session it was split from.
    assert!(ls.lines().any(|l| l.trim_start().starts_with(&format!("{new}\t"))), "{ls}");
    // Closing a pane leaves its session.
    rig.chord(&[key::CTRL, key::SHIFT, key::W]);
    win.until("one pane", |s| s["panes"].as_array().unwrap().len() == 1);
    assert!(rig.cli(&["ls"]).lines().any(|l| l.starts_with("split\tdetached")), "{}", rig.cli(&["ls"]));
}

#[test]
fn run_beside_typed_in_the_windows_shell_opens_a_pane_and_the_keys_stay_in_that_shell() {
    let Some((rig, win)) = shell_anywhere("lead") else { return };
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
    assert_eq!(worker["parent"], id("lead"), "{ls}");
}

/// Output that comes faster than the window draws is shown as it stands by the next frame: the
/// window does not fall behind it.
#[test]
fn a_window_whose_panes_print_without_end_still_answers() {
    let Some((rig, win)) = shell_anywhere("lead") else { return };
    for n in 0..3 {
        rig.type_text(&format!("subline-terminal run --beside --name loud{n} -- sh -c 'while :; do echo loud; sleep 0.005; done'\n"));
        win.until("another pane printing", |s| s["panes"].as_array().unwrap().len() == n + 2 && Win::at_prompt(s));
    }
    for n in 0..3 {
        rig.type_text(&format!("echo heard-$((40+{n}))\n"));
        win.until("typed while they print", |s| Win::has_line(s, &format!("heard-{}", 40 + n)));
    }
}

#[test]
fn run_beside_at_a_side_splits_the_shells_pane_and_layout_tells_where_it_went() {
    let Some((rig, win)) = shell_anywhere("lead") else { return };
    rig.type_text("subline-terminal run --beside --side above --size 6r --name log -- sh\n");
    let s = win.until("the log's pane above, the keys left", |s| pane_names(s) == ["log", "lead"] && s["focus"] == 1 && Win::at_prompt(s));
    assert_eq!(s["panes"][0]["rows"], 6, "{s}");
    let path = rig.dir.join("layout.json");
    rig.type_text(&format!("subline-terminal layout --json > '{}'\n", path.display()));
    let printed: serde_json::Value = rig::wait("the layout", || serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok());
    assert_eq!(printed["root"]["split"], "column", "{printed}");
    assert_eq!(printed["root"]["children"][0]["session"], "log");
    assert_eq!(printed["root"]["children"][0]["rows"], 6);
    assert_eq!(printed["root"]["children"][1]["focused"], true);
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
    // The window that comes back gets the on-screen keyboard a moment after it shows its panes:
    // with it the panes would be compared at two heights.
    let Some(mut rig) = Rig::start_without_keyboard("three") else { return };
    rig.configure(MASTER_STACK);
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
    rig.cli(&["daemon", "restart"]);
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
/// Without the on-screen keyboard, which a window opened again gets a moment after its panes.
fn three_panes(name: &str) -> Option<(Rig, Win)> {
    let mut rig = Rig::start_without_keyboard(name)?;
    rig.configure(MASTER_STACK);
    let win = rig.open(&["new", name]);
    win.until("the prompt", Win::at_prompt);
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

/// The direction of the root split.
fn root_dir(s: &serde_json::Value) -> String {
    s["layout"]["tree"]["dir"].as_str().unwrap_or_default().to_owned()
}

#[test]
fn set_below_the_stack_is_a_row_under_the_master_and_the_layout_turns_the_other_way_and_comes_back_closed() {
    let Some((mut rig, mut win)) = shell_without_keyboard("below", Some(&format!("{MASTER_STACK}stack = \"below\"\n"))) else { return };
    for n in [2, 3] {
        rig.chord(&[key::CTRL, key::SHIFT, key::D]);
        win.until("another pane at its prompt", |s| pane_count(s) == n && Win::at_prompt(s));
    }
    let s = win.state().unwrap();
    assert_eq!((s["layout"]["mode"].as_str(), root_dir(&s).as_str()), (Some("master-stack"), "column"));
    let r = rects(&s);
    let (master, left, right) = (&r[0], &r[1], &r[2]);
    assert!((master[2] - (left[2] + right[2])).abs() <= 2.0, "the master as wide as the stack's two together: {r:?}");
    assert!((left[1] - (master[1] + master[3])).abs() <= 2.0 && (right[1] - left[1]).abs() <= 2.0, "both under the master: {r:?}");
    assert!((right[0] - (left[0] + left[2])).abs() <= 2.0, "side by side: {r:?}");
    assert_eq!(s["focus"], 2, "the new pane at the row's end has the keys");
    rig.shot("stack-below");

    // The border under the master, from just above it: the stack's headers start on the line.
    let (master_rows, under) = (grid(&s, 0).1, grid(&s, 1));
    let border = s["layout"]["borders"].as_array().unwrap().iter().find(|b| b[0] == serde_json::json!([])).expect("the root's border").clone();
    let line: Vec<f64> = border[2].as_array().unwrap().iter().map(f).collect();
    let at = (line[0] + line[2] / 4.0, line[1] - 2.0);
    drag(&rig, at, (at.0, at.1 - 20.0), (at.0, at.1 - 60.0));
    let s = win.until("the master shorter, the stack taller", |s| grid(s, 0).1 < master_rows && grid(s, 1).1 > under.1 && grid(s, 2).1 > under.1);
    assert_eq!(grid(&s, 1).0, under.0, "as wide as it was");
    let (cols, rows) = grid(&s, 2);
    rig.type_text("stty size\n");
    let before = win.until("the session told its new height", |s| Win::has_line(s, &format!("{rows} {cols}")));

    rig.close();
    rig::wait("the window to go", || win.gone().then_some(()));
    win = rig.open(&[]);
    let after = win.until("the three panes back", |s| pane_count(s) == 3 && pane_names(s) == pane_names(&before));
    assert_eq!(root_dir(&after), "column", "the stack below as the tree kept it");
    for (a, b) in rects(&after).iter().zip(rects(&before)) {
        assert!(a.iter().zip(&b).all(|(a, b)| (a - b).abs() <= 2.0), "{a:?} where it was at {b:?}");
    }

    rig.chord(&[key::CTRL, key::SHIFT, key::P]);
    win.until("the palette", |s| !s["palette"].is_null());
    rig.type_text("transpose");
    win.until("the action found first", |s| s["palette"][1].as_array().and_then(|r| r.last()).is_some_and(|w| w == "pane 배치의 가로세로 바꾸기"));
    rig.chord(&[key::ENTER]);
    let s = win.until("the stack at the master's right", |s| s["palette"].is_null() && root_dir(s) == "row");
    let r = rects(&s);
    assert!((r[1][0] - (r[0][0] + r[0][2])).abs() <= 2.0 && (r[2][1] - (r[1][1] + r[1][3])).abs() <= 2.0, "one above another beside the master: {r:?}");
    assert_eq!(pane_names(&s), pane_names(&before), "front order as it was");
    rig.shot("stack-turned");
}
