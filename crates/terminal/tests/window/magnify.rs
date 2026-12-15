//! Magnifying by a pinch of fingers or of the touchpad, and moving about the magnified page.

use super::helpers::*;
use super::rig::{Rig, Win};

#[test]
fn pinching_magnifies_and_is_sharp_once_the_fingers_leave() {
    let Some((mut rig, win)) = shell("pinch") else { return };
    rig.type_text("ls -la /\n");
    let s = win.until("the listing", Win::at_prompt);
    let (x, y) = middle(&s);
    let a: Vec<(f64, f64)> = (0..=15).map(|i| (x - 50.0 - 10.0 * i as f64, y)).collect();
    let b: Vec<(f64, f64)> = (0..=15).map(|i| (x + 50.0 + 10.0 * i as f64, y)).collect();
    rig.touch(&[&a, &b], 16, false);
    let pinching = win.until("magnified while pinching", |s| f(&s["zoom"]) > 2.0);
    assert_eq!(pinching["sharp"], false);
    let shot = rig.dir.join("pinch.png");
    rig.screenshot(&shot);
    assert!(colours(&shot) > 2, "the pinched frame is drawn");
    rig.touch_more(&[&[*a.last().unwrap()], &[*b.last().unwrap()]], 16, true);
    win.until("sharp once settled", |s| s["sharp"] == true && f(&s["zoom"]) > 2.0);
}

#[test]
fn a_double_tap_on_the_magnified_page_comes_back_to_none() {
    let Some((mut rig, win)) = shell("double-tap") else { return };
    let (x, y) = middle(&magnified(&mut rig, &win));
    rig.tap((x, y));
    rig.tap((x, y));
    win.until("back to none", |s| f(&s["zoom"]) == 1.0 && s["pan"][0] == 0.0 && s["pan"][1] == 0.0);
}

#[test]
fn a_touchpad_pinch_magnifies_and_does_not_move_the_page() {
    let Some((rig, win)) = shell("pad-pinch") else { return };
    rig.type_text("ls -la /\n");
    let s = win.until("the listing", Win::at_prompt);
    rig.point(middle(&s));
    let pinch = |gesture: serde_json::Value| rig.ipc(serde_json::json!({ "touchpad": { "gesture": gesture } }));
    let update = |dx: f64, dy: f64, scale: f64| serde_json::json!({ "pinch-update": { "dx": dx, "dy": dy, "scale": scale, "rotation": 0.0 } });
    pinch(serde_json::json!({ "pinch-begin": { "fingers": 2 } }));
    pinch(update(0.0, 0.0, 1.5));
    pinch(update(0.0, 0.0, 2.5));
    let zoomed = win.until("magnified while pinching", |s| f(&s["zoom"]) > 2.0);
    assert_eq!(zoomed["sharp"], false);
    pinch(update(-40.0, -30.0, 2.5));
    pinch(serde_json::json!({ "pinch-end": { "cancelled": false } }));
    let settled = win.until("sharp once settled", |s| s["sharp"] == true && f(&s["zoom"]) > 2.0);
    assert_eq!(settled["zoom"], zoomed["zoom"]);
    let still = |i: usize| (f(&settled["pan"][i]) - f(&zoomed["pan"][i])).abs() < 1.0;
    assert!(still(0) && still(1), "the fingers moving in a pinch do not move the page: {zoomed} to {settled}");
}

#[test]
fn two_fingers_on_the_touchpad_move_the_magnified_page() {
    let Some((mut rig, win)) = shell("pad-move") else { return };
    let settled = magnified(&mut rig, &win);
    rig.point(middle(&settled));
    // Two fingers scrolling, down and right: the page goes up and left with them.
    for _ in 0..5 {
        rig.ipc(serde_json::json!({ "pad-scroll": { "dx": 8.0, "dy": 6.0 } }));
    }
    rig.ipc(serde_json::json!({ "pad-scroll": { "dx": 0.0, "dy": 0.0 } }));
    let (x, y) = (f(&settled["pan"][0]), f(&settled["pan"][1]));
    win.until("moved across and down", |s| f(&s["pan"][0]) < x - 20.0 && f(&s["pan"][1]) < y - 20.0 && s["zoom"] == settled["zoom"]);
}

/// Zoomed about twice by a pinch at the window's middle; the state once sharp.
fn magnified(rig: &mut Rig, win: &Win) -> serde_json::Value {
    let s = win.state().unwrap();
    let (x, y) = middle(&s);
    let a: Vec<(f64, f64)> = (0..=10).map(|i| (x - 50.0 - 5.0 * i as f64, y)).collect();
    let b: Vec<(f64, f64)> = (0..=10).map(|i| (x + 50.0 + 5.0 * i as f64, y)).collect();
    rig.touch(&[&a, &b], 16, true);
    win.until("sharp once settled", |s| s["sharp"] == true && f(&s["zoom"]) > 1.5)
}

#[test]
fn a_magnified_page_thrown_slides_on() {
    let Some((mut rig, win)) = shell("glide") else { return };
    let s = magnified(&mut rig, &win);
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
}

#[test]
fn a_magnified_page_pulled_past_its_edge_gives_and_springs_back() {
    let Some((mut rig, win)) = shell("edge") else { return };
    let s = magnified(&mut rig, &win);
    let (x, y) = middle(&s);
    let scale = f(&s["scale"]);
    let pull: Vec<(f64, f64)> = (0..=20).map(|i| (x - 400.0 + 50.0 * i as f64, y)).collect();
    rig.touch(&[&pull], 50, false);
    let held = win.until("past the edge", |s| f(&s["pan"][0]) > 0.0);
    assert!(f(&held["pan"][0]) < 1000.0 * scale * 0.5, "resisted: {}", held["pan"][0]);
    rig.touch_more(&[&[(x + 600.0, y)]], 16, true);
    win.until("back at the edge", |s| f(&s["pan"][0]) == 0.0 && !s["scrolling"].as_bool().unwrap());
}

/// A finger drawn slowly down the window by `by` logical pixels (up when negative) from `from`,
/// once the page or the history went with it and is still again.
fn drawn(rig: &mut Rig, win: &Win, from: (f64, f64), by: f64) {
    let at = |s: &serde_json::Value| (s["pan"].clone(), s["scroll_px"].clone());
    let before = at(&win.state().unwrap());
    let stroke: Vec<(f64, f64)> = (0..=20).map(|i| (from.0, from.1 + by * i as f64 / 20.0)).collect();
    rig.touch(&[&stroke], 40, true);
    win.until("moved and still", |s| at(s) != before && s["scrolling"] == false);
}

#[test]
fn a_magnified_page_moved_past_its_top_scrolls_the_history() {
    let Some((mut rig, win)) = shell("zhist") else { return };
    rig.type_text("seq 1 300\n");
    win.until("the numbers", |s| Win::has_line(s, "300") && Win::at_prompt(s));
    rig.locate();
    let s = magnified(&mut rig, &win);
    let zoom = f(&s["zoom"]);
    let (x, _) = middle(&s);
    // Down a long way, slowly, in the part in sight (the window may be lifted above the
    // keyboard): to the page's top, then on into the history.
    let top = 300.0f64.max(40.0 - rig.origin().1);
    for _ in 0..5 {
        drawn(&mut rig, &win, (x, top), 400.0);
        if win.state().unwrap()["offset"].as_u64() > Some(5) {
            break;
        }
    }
    let bottom = f(&s["size"][1]) - 20.0;
    let up = win.until("back in the history", |s| s["offset"].as_u64() > Some(5) && !s["scrolling"].as_bool().unwrap());
    assert_eq!(f(&up["pan"][1]), 0.0, "the page at its top");
    assert_eq!(f(&up["zoom"]), zoom, "still magnified");
    // Up again: the page to its bottom, then the history down to the live screen.
    for _ in 0..10 {
        if win.state().unwrap()["offset"] == 0 {
            break;
        }
        drawn(&mut rig, &win, (x, bottom), -400.0);
    }
    win.until("the live screen", |s| s["offset"] == 0 && f(&s["scroll_px"]) == 0.0 && !s["scrolling"].as_bool().unwrap());
}
