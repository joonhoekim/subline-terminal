//! The list of sessions beside the panes: a session dragged onto the panes, going to a session
//! of another tree, and the marked sessions moved to a new window.

use super::helpers::*;
use super::rig::{self, Rig, Win, key};

/// A window on session `name` with the list beside it, `others` made before it without one.
/// Leave room for the list beside split panes even when the desktop tiles the test windows.
fn listed(name: &str, others: &[&str]) -> Option<(Rig, Win)> {
    let mut rig = Rig::anywhere(name)?;
    rig.configure("size = 9\n[sessions]\nsidebar = true");
    for other in others {
        rig.cli(&["new", "-d", other]);
    }
    let win = rig.open(&["new", name]);
    win.until("the prompt, the others listed", |s| Win::at_prompt(s) && others.iter().all(|o| side_row(s, o).is_some()));
    Some((rig, win))
}

/// The modifier a press marks a session in the list with: Cmd on macOS, Ctrl elsewhere.
const MARK: u32 = if cfg!(target_os = "macos") { key::LOGO } else { key::CTRL };

/// The session's parent in `ls --json`, by name.
fn parent_of(rig: &Rig, name: &str) -> Option<String> {
    let list: serde_json::Value = serde_json::from_str(&rig.cli(&["ls", "--json"])).unwrap();
    let list = list.as_array().unwrap();
    let parent = list.iter().find(|s| s["name"] == name)?["parent"].clone();
    list.iter().find(|s| s["id"] == parent).map(|s| s["name"].as_str().unwrap().to_owned())
}

#[test]
fn a_session_dragged_from_the_list_onto_a_panes_right_side_opens_beside_it() {
    let Some((rig, win)) = listed("lead", &["other"]) else { return };
    let s = win.state().unwrap();
    let from = side_row(&s, "other").unwrap();
    let r: Vec<f64> = s["panes"][0]["rect"].as_array().unwrap().iter().map(f).collect();
    let middle = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    let right = (r[0] + r[2] * 0.8, middle.1);
    rig.point(from);
    rig.button(true);
    rig.point((from.0 + 12.0, from.1));
    rig.point(middle);
    rig.point(right);
    rig.button(false);
    let s = win.until("other beside lead, with the keys", |s| pane_names(s) == ["lead", "other"] && s["focus"] == 1);
    rig.shot("dragged");
    assert_eq!(s["layout"]["tree"]["dir"], "row", "{}", s["layout"]);
    rig::wait("other in lead's group", || (parent_of(&rig, "other").as_deref() == Some("lead")).then_some(()));
}

#[test]
fn going_to_a_session_of_another_tree_switches_the_view_and_coming_back_brings_the_panes_again() {
    let Some((rig, win)) = listed("home", &["away"]) else { return };
    rig.chord(&[key::CTRL, key::SHIFT, key::D]);
    let split = win.until("two panes with away listed", |s| pane_names(s).len() == 2 && Win::at_prompt(s) && side_row(s, "away").is_some());
    let both = pane_names(&split);
    rig.click(side_row(&split, "away").unwrap());
    let s = win.until("a view of away alone with home listed", |s| pane_names(s) == ["away"] && side_row(s, "home").is_some());
    rig.shot("away");
    rig.click(side_row(&s, "home").unwrap());
    let s = win.until("home's view again", |s| pane_names(s) == both && s["name"] == "home");
    assert_eq!(s["focus"], 0, "the keys on home's pane");
}

#[test]
fn the_marked_sessions_moved_to_a_new_window_leave_this_one_for_it() {
    let Some((rig, win)) = listed("stay", &[]) else { return };
    for n in [2, 3] {
        rig.chord(&[key::CTRL, key::SHIFT, key::D]);
        win.until("another pane at its prompt", |s| pane_names(s).len() == n && Win::at_prompt(s));
    }
    let s = win.until("the list's tree", |s| pane_names(s).iter().all(|n| side_row(s, n).is_some()));
    let names = pane_names(&s);
    let (first, second) = (names[1].clone(), names[2].clone());
    assert_eq!(s["name"], second.as_str(), "the keys on the last split");
    // Marked with the session the keys are on.
    rig.key(MARK, true);
    rig.click(side_row(&s, &first).unwrap());
    rig.key(MARK, false);
    // The click comes through the compositor and the right button through the probe: the
    // right button waits until the click has given the list the keys.
    win.until("the click on the list", |s| s["side_focus"] == true);
    rig.right_click(side_row(&s, &first).unwrap());
    let s = win.until("the menu of the marked", |s| !s["menu"].is_null());
    rig.shot("marked-menu");
    rig.click(menu_item(&s, "새 창으로 옮기기"));
    let s = win.until("the new window", |s| pane_names(s) == [first.clone(), second.clone()]);
    rig.shot("moved");
    assert_eq!((s["layout"]["mode"].as_str(), &s["focus"]), (Some("even"), &serde_json::json!(0)), "{}", s["layout"]);
    let rect = |pane: usize| -> Vec<f64> { s["panes"][pane]["rect"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect() };
    let (a, b) = (rect(0), rect(1));
    let (wide, tall) = (b[0] + b[2] - a[0], b[1] + b[3] - a[1]);
    let side_by_side = wide >= tall;
    assert_eq!(s["layout"]["tree"]["dir"], if side_by_side { "row" } else { "column" }, "along the longer side of {wide}×{tall}: {}", s["layout"]);
    let shares: Vec<f64> = s["layout"]["tree"]["children"].as_array().unwrap().iter().map(|c| c[0].as_f64().unwrap()).collect();
    assert_eq!(shares, [0.5, 0.5], "the same size");
    rig::wait("this window with stay alone", || {
        let printed: serde_json::Value = serde_json::from_str(&rig.cli(&["layout", "--of", "stay", "--json"])).ok()?;
        (printed["root"]["session"] == "stay").then_some(())
    });
}
