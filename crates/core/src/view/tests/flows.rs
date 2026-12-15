//! What passes between the sessions of two panes: the marks that show it, where they are as
//! time goes, and when there are none.

use std::time::Instant;

use proto::MessageKind::{Read, Typed};

use super::*;
use crate::palette::ThemeColor;

/// The daemon tells pane `to`'s connection that something passed to its session from `from`.
fn passed(rig: &mut Rig, to: PaneId, from: &str, kind: proto::MessageKind) {
    let conn = rig.view.panes.all[&to].conn.id();
    rig.view.notice(conn, Notice::Message { from: from.into(), kind });
}

/// The rectangles drawn in the colour marks of `kind` have, and how opaque each is, the head's
/// first.
fn marks(rig: &Rig, kind: proto::MessageKind) -> Vec<(Rect, f32)> {
    let config = &rig.view.shared.config;
    marks_in(rig, if kind == Typed { config.flow_typed_color.color() } else { config.flow_read_color.color() })
}

/// The rectangles of marks drawn in `color`, and how opaque each is.
fn marks_in(rig: &Rig, color: proto::Color) -> Vec<(Rect, f32)> {
    let color = rig.view.shared.palette.rgb(color);
    let a = rig.view.arrangement();
    rig.view.chrome(&a).into_iter().filter(|l| l.bg == color && l.text.is_empty()).map(|l| (l.rect, l.alpha)).collect()
}

/// The marks on their way: the sessions each goes between, and how far along it is.
fn on_their_way(rig: &Rig) -> Vec<(String, String, f32)> {
    let name = |id: PaneId| rig.view.panes.all[&id].name.clone();
    rig.view.flows_shown(&rig.view.arrangement()).into_iter().map(|m| (name(m.from), name(m.to), m.far)).collect()
}

fn way(rig: &Rig) -> Vec<(f32, f32)> {
    rig.view.flows_shown(&rig.view.arrangement()).remove(0).way
}

fn within(r: Rect, (x, y): (f32, f32)) -> bool {
    x >= r.x && x <= r.right() && y >= r.y && y <= r.bottom()
}

fn time(rig: &Rig) -> Duration {
    Duration::from_secs_f32(rig.view.shared.config.flow_duration / 1000.0)
}

/// A mark typed from the third pane to the first, and its first frame drawn at the time returned.
fn typed_mark() -> (Rig, [PaneId; 3], Instant) {
    let (mut rig, panes, _) = three_panes();
    passed(&mut rig, panes[2], "s", Typed);
    let begun = Instant::now();
    assert!(rig.view.animate(begun));
    (rig, panes, begun)
}

/// The border the first pane and the stack share.
fn shared_border(rig: &Rig) -> Rect {
    rig.view.arrangement().tiles.borders.iter().map(|b| b.line).find(|l| l.h > l.w).unwrap()
}

#[test]
fn a_mark_passed_asks_for_a_frame_and_for_frames_until_it_ends() {
    let (mut rig, [_, _, third], _) = three_panes();
    assert!(!rig.view.moving() && redraws(&mut rig) == 0);
    passed(&mut rig, third, "s", Typed);
    assert_eq!(redraws(&mut rig), 1, "a frame for it");
    assert!(rig.view.moving(), "and frames until it ends");
    assert!(marks(&rig, Read).is_empty(), "typed, in its own colour");
}

#[test]
fn a_mark_goes_from_the_senders_pane_along_the_border_into_the_receivers() {
    let (mut rig, [first, _, third], _) = three_panes();
    passed(&mut rig, third, "s", Typed);
    let (from, to) = (tile_of(&rig, first).rect, tile_of(&rig, third).rect);
    let way = way(&rig);
    assert!(within(from, way[0]) && within(to, *way.last().unwrap()), "{way:?}");
    let border = shared_border(&rig);
    assert!(way[1..way.len() - 1].iter().all(|p| p.0 == border.x + 0.5), "between its ends, on the border the two share: {way:?}");
}

#[test]
fn the_frame_that_first_draws_a_mark_is_its_start_with_its_head_inside_the_senders_pane_solid() {
    let (rig, [first, ..], _) = typed_mark();
    let head = marks(&rig, Typed)[0];
    assert!(head.1 == 1.0 && within(tile_of(&rig, first).rect, (head.0.x, head.0.y)), "{head:?}");
    assert_eq!(head.0.h, 6.0, "three pixels at a scale of two: thicker than the border's one");
}

#[test]
fn part_of_the_way_the_head_of_a_mark_is_on_the_border_and_the_tail_behind_it_fainter_piece_by_piece() {
    let (mut rig, [first, _, third], begun) = typed_mark();
    let (from, to) = (tile_of(&rig, first).rect, tile_of(&rig, third).rect);
    let border = shared_border(&rig);
    assert!(rig.view.animate(begun + time(&rig).mul_f32(0.35)));
    let shown = marks(&rig, Typed);
    let head = shown[0];
    assert!(head.0.w == 6.0 && head.0.x == border.x - 2.0, "on the border, across it: {head:?}");
    assert!(head.0.y > from.y + from.h / 2.0 && head.0.bottom() < to.y + to.h / 2.0, "between the two middles: {head:?}");
    let faint: Vec<f32> = shown.iter().map(|m| m.1).collect();
    assert!(faint.len() > 5 && faint.windows(2).all(|pair| pair[1] <= pair[0]) && *faint.last().unwrap() < 0.1, "{faint:?}");
}

#[test]
fn at_the_end_the_head_of_a_mark_is_inside_the_receivers_pane_while_the_tail_follows_it_in() {
    let (mut rig, [_, _, third], begun) = typed_mark();
    let to = tile_of(&rig, third).rect;
    let end = way(&rig).last().unwrap().0;
    assert!(rig.view.animate(begun + time(&rig).mul_f32(0.8)));
    let head = marks(&rig, Typed)[0];
    assert!(within(to, (head.0.x, head.0.y)) && head.0.right() >= end - 0.5 && head.1 < 1.0, "{head:?}");
}

#[test]
fn a_mark_whose_time_is_over_is_taken_away_by_one_more_frame_and_then_there_are_none() {
    let (mut rig, _, begun) = typed_mark();
    assert!(rig.view.animate(begun + time(&rig)), "a frame that takes it away");
    assert!(marks(&rig, Typed).is_empty() && !rig.view.moving());
    rig.frame();
    rig.view.effects();
    assert!(!rig.view.animate(begun + time(&rig) * 2), "nothing more to draw");
    assert_eq!(redraws(&mut rig), 0);
}

#[test]
fn what_is_read_goes_the_other_way_in_another_colour() {
    let (mut rig, [first, second, _], _) = three_panes();
    // A program in the first pane's session read of the second's: told to the first pane.
    passed(&mut rig, first, "t", Read);
    assert_eq!(on_their_way(&rig), [("t".to_owned(), "s".to_owned(), 0.0)]);
    let way = way(&rig);
    assert!(within(tile_of(&rig, second).rect, way[0]) && within(tile_of(&rig, first).rect, *way.last().unwrap()), "{way:?}");
    assert!(!marks(&rig, Read).is_empty() && marks(&rig, Typed).is_empty());
}

/// How long the rectangles of a mark `width` across are along its way altogether, buffer
/// pixels.
fn drawn_length(shown: &[(Rect, f32)], width: f32) -> f32 {
    shown.iter().map(|(r, _)| r.w * r.h / width).sum()
}

#[test]
fn a_mark_is_drawn_as_thick_and_as_long_as_set_and_in_the_colours_set() {
    let (mut rig, [_, second, third], _) = three_panes();
    let cell = rig.view.shared.fonts.cell_width;
    passed(&mut rig, third, "s", Typed);
    rig.view.hold_flows(Some(0.35));
    let head = marks(&rig, Typed)[0].0;
    assert_eq!(head.w.min(head.h), 6.0, "by default three pixels at a scale of two");
    let default = drawn_length(&marks(&rig, Typed), 6.0);

    rig.view.shared.config.flow_width = 5.0;
    let shown = marks(&rig, Typed);
    assert!(shown[0].0.w.min(shown[0].0.h) == 10.0 && shown.iter().all(|(r, _)| r.w == 10.0 || r.h == 10.0), "five pixels at a scale of two: {shown:?}");
    rig.view.shared.config.flow_width = 3.0;

    // Tails shorter than the way gone so far, so that it is all drawn.
    for cells in [4.0, 8.0] {
        rig.view.shared.config.flow_tail = cells;
        let length = drawn_length(&marks(&rig, Typed), 6.0);
        assert!((length - cells * cell).abs() <= 6.0, "{cells} cells: {length}, a cell {cell}");
    }
    rig.view.shared.config.flow_tail = 0.0;
    let shown = marks(&rig, Typed);
    assert!(drawn_length(&shown, 6.0) <= 2.0 * 6.0 && shown.iter().all(|(_, alpha)| *alpha == 1.0), "the head alone: {shown:?}");
    rig.view.shared.config.flow_tail = 24.0;

    let config = &mut rig.view.shared.config;
    (config.flow_typed_color, config.flow_read_color) = (ThemeColor::Magenta, ThemeColor::BrightYellow);
    assert!(marks_in(&rig, tui::ACCENT).is_empty(), "no longer the default's colour");
    assert_eq!(drawn_length(&marks_in(&rig, ThemeColor::Magenta.color()), 6.0), default, "the same mark in the colour set");
    rig.view.hold_flows(None);
    passed(&mut rig, second, "s", Read);
    rig.view.hold_flows(Some(0.35));
    assert!(!marks_in(&rig, ThemeColor::BrightYellow.color()).is_empty() && marks_in(&rig, tui::GREEN).is_empty(), "a read in its colour set");
}

#[test]
fn a_mark_that_turns_is_drawn_on_whole_pixels_in_rectangles_that_do_not_overlap() {
    let (mut rig, [_, _, third], _) = three_panes();
    passed(&mut rig, third, "s", Typed);
    assert_eq!(way(&rig).len(), 4, "out of the master, along the border, into the stack's last");
    let mut turned = false;
    for step in 0..=40 {
        rig.view.hold_flows(Some(step as f32 / 40.0));
        let shown: Vec<Rect> = marks(&rig, Typed).into_iter().map(|(rect, _)| rect).collect();
        for (i, r) in shown.iter().enumerate() {
            // Across its way a rectangle is as wide as the mark, and there on whole pixels.
            let (across, down) = (r.h == 6.0 && r.y.fract() == 0.0, r.w == 6.0 && r.x.fract() == 0.0);
            assert!(across || down, "{r:?} at step {step}");
            for other in &shown[i + 1..] {
                let (w, h) = (r.right().min(other.right()) - r.x.max(other.x), r.bottom().min(other.bottom()) - r.y.max(other.y));
                assert!(w <= 0.0 || h <= 0.0, "{r:?} and {other:?} overlap at step {step}");
                // At a corner the one takes the corner's square and the other begins at its side.
                let (flat, tall) = if r.w > r.h { (r, other) } else { (other, r) };
                let level = (flat.y == tall.y || flat.bottom() == tall.bottom()) && (flat.x == tall.right() || flat.right() == tall.x);
                let plumb = (flat.x == tall.x || flat.right() == tall.right()) && (flat.y == tall.bottom() || flat.bottom() == tall.y);
                turned |= (flat.w > flat.h) != (tall.w > tall.h) && (level || plumb);
            }
        }
    }
    assert!(turned, "it was drawn round a corner");
}

#[test]
fn with_reads_turned_off_only_what_is_typed_is_shown() {
    let (mut rig, [first, second, _], _) = three_panes();
    rig.view.shared.config.flow_reads = false;
    passed(&mut rig, first, "t", Read);
    assert!(on_their_way(&rig).is_empty() && !rig.view.moving());
    assert_eq!(redraws(&mut rig), 0);
    passed(&mut rig, second, "s", Typed);
    assert_eq!(on_their_way(&rig).len(), 1, "what is typed still shows");
}

#[test]
fn a_burst_shows_as_marks_a_third_of_the_way_apart() {
    let (mut rig, [_, second, third], _) = three_panes();
    for _ in 0..5 {
        passed(&mut rig, second, "s", Typed);
    }
    assert_eq!(on_their_way(&rig).len(), 1, "those that came together are one mark");
    assert_eq!(redraws(&mut rig), 1);
    let begun = Instant::now();
    rig.view.animate(begun);
    let whole = time(&rig);
    let at = |part: f32| begun + whole.mul_f32(part);
    rig.view.animate(at(0.2));
    passed(&mut rig, second, "s", Typed);
    assert_eq!(on_their_way(&rig).len(), 1, "not a third of the way along yet: part of the same mark");
    // Another kind, and another pair of panes, have marks of their own.
    passed(&mut rig, second, "s", Read);
    passed(&mut rig, third, "s", Typed);
    assert_eq!(on_their_way(&rig).len(), 3);

    let same = |rig: &Rig| rig.view.flows_shown(&rig.view.arrangement()).iter().filter(|m| m.to == second && m.kind == Typed).count();
    // A message, and the frame that first draws its mark if it has one.
    let passed_at = |rig: &mut Rig, part: f32| {
        rig.view.animate(at(part));
        passed(rig, second, "s", Typed);
        rig.view.animate(at(part));
        same(rig)
    };
    assert_eq!(passed_at(&mut rig, 0.34), 2, "a third along: the next follows it");
    assert_eq!(passed_at(&mut rig, 0.5), 2, "the one that follows is not a third along");
    assert_eq!(passed_at(&mut rig, 0.68), 3);
    assert_eq!(passed_at(&mut rig, 0.99), 3, "three on their way, a third apart: no fourth before the first ends");
    assert_eq!(passed_at(&mut rig, 1.02), 3, "the first ended, and the next follows the last");
    rig.view.animate(at(3.0));
    assert!(on_their_way(&rig).is_empty() && !rig.view.moving());
}

/// Nothing is on its way, nothing is to be drawn, and no frame is asked for.
fn nothing_is_shown(rig: &mut Rig) {
    assert!(on_their_way(rig).is_empty() && !rig.view.moving());
    assert_eq!(redraws(rig), 0);
    assert!(!rig.view.animate(Instant::now()));
}

#[test]
fn nothing_is_shown_from_a_session_in_no_pane_of_the_window() {
    let (mut rig, [_, second, _], _) = three_panes();
    rig.frame();
    passed(&mut rig, second, "elsewhere", Typed);
    nothing_is_shown(&mut rig);
}

#[test]
fn nothing_is_shown_from_the_pane_itself() {
    let (mut rig, [_, second, _], _) = three_panes();
    rig.frame();
    passed(&mut rig, second, "t", Typed);
    nothing_is_shown(&mut rig);
}

#[test]
fn nothing_is_shown_while_one_pane_is_shown_alone() {
    let (mut rig, [_, second, _], _) = three_panes();
    rig.view.set_zoom(true);
    rig.frame();
    rig.view.effects();
    passed(&mut rig, second, "s", Typed);
    nothing_is_shown(&mut rig);
}

#[test]
fn nothing_is_shown_under_a_page_over_the_panes() {
    let (mut rig, [_, second, _], _) = three_panes();
    rig.view.open_settings();
    rig.frame();
    rig.view.effects();
    passed(&mut rig, second, "s", Typed);
    nothing_is_shown(&mut rig);
}

#[test]
fn nothing_is_shown_with_the_setting_off() {
    let (mut rig, [_, second, _], _) = three_panes();
    rig.view.shared.config.flow = false;
    rig.frame();
    rig.view.effects();
    passed(&mut rig, second, "s", Typed);
    nothing_is_shown(&mut rig);
}

#[test]
fn a_pane_closed_while_a_mark_is_on_its_way_to_it_takes_the_mark_with_it() {
    let (mut rig, [first, second, _], _) = three_panes();
    passed(&mut rig, second, "s", Typed);
    assert_eq!(on_their_way(&rig).len(), 1);
    rig.view.animate(Instant::now());
    rig.view.close_pane(second, None);
    assert!(rig.view.animate(Instant::now()));
    assert!(on_their_way(&rig).is_empty() && rig.view.panes.all.contains_key(&first));
}

#[test]
fn a_mark_takes_as_long_as_the_setting_says_and_follows_a_border_moved() {
    let (mut rig, [first, _, third], _) = three_panes();
    rig.view.shared.config.flow_duration = 2000.0;
    passed(&mut rig, third, "s", Typed);
    let begun = Instant::now();
    rig.view.animate(begun);
    rig.view.animate(begun + Duration::from_millis(1000));
    assert_eq!(on_their_way(&rig), [("s".to_owned(), "u".to_owned(), 0.5)]);
    // The way is worked out from the panes as they are at each frame.
    let before = way(&rig);
    let room = rig.view.room();
    let border = rig.view.arrangement().tiles.borders.iter().find(|b| b.line.h > b.line.w).cloned().unwrap();
    assert!(rig.view.panes.tree.move_border(&border.node, border.after, border.line.x - 200.0, room));
    let after = way(&rig);
    assert!(after[1].0 < before[1].0 - 100.0, "{before:?} {after:?}");
    assert!(within(tile_of(&rig, first).rect, after[0]));
    rig.view.animate(begun + Duration::from_millis(2000));
    assert!(on_their_way(&rig).is_empty());
}

/// A mark typed to the second pane, drawn and its time held at half.
fn held() -> (Rig, [PaneId; 3]) {
    let (mut rig, panes, _) = three_panes();
    passed(&mut rig, panes[1], "s", Typed);
    rig.view.animate(Instant::now());
    rig.view.effects();
    rig.view.hold_flows(Some(0.5));
    (rig, panes)
}

#[test]
fn a_mark_held_for_a_picture_is_drawn_where_it_is_held_and_no_frames_are_asked_for() {
    let (mut rig, _) = held();
    assert_eq!(redraws(&mut rig), 1, "drawn where it is held");
    rig.frame();
    assert!(!rig.view.moving() && !rig.view.animate(Instant::now() + Duration::from_secs(60)), "no frames asked for while it is held");
    assert!(!marks(&rig, Typed).is_empty(), "held past its time, it is still drawn");
}

#[test]
fn the_probe_tells_a_mark_with_how_far_it_is_and_its_way_in_logical_pixels() {
    let (rig, _) = held();
    let state = serde_json::to_value(rig.view.probe_state()).unwrap();
    let flow = &state["flows"][0];
    assert_eq!((&flow["from"], &flow["to"], &flow["kind"], &flow["far"]), (&"s".into(), &"t".into(), &"typed".into(), &0.5.into()), "{flow}");
    let scale = rig.view.shared.scale as f32;
    let first = way(&rig)[0];
    assert_eq!(flow["way"][0], serde_json::json!([first.0 / scale, first.1 / scale]));
}

#[test]
fn a_pane_closed_while_the_time_is_held_takes_its_mark_and_the_probe_does_not_tell_it() {
    let (mut rig, [_, second, _]) = held();
    rig.view.close_pane(second, None);
    assert!(serde_json::to_value(rig.view.probe_state()).unwrap()["flows"].as_array().unwrap().is_empty());
}

#[test]
fn the_time_of_a_mark_goes_on_from_its_start_once_it_is_let_go() {
    let (mut rig, _) = held();
    rig.view.hold_flows(None);
    assert!(rig.view.moving(), "its time goes on, from its start");
    let begun = Instant::now();
    rig.view.animate(begun);
    assert_eq!(on_their_way(&rig)[0].2, 0.0);
    rig.view.animate(begun + time(&rig));
    assert!(serde_json::to_value(rig.view.probe_state()).unwrap()["flows"].as_array().unwrap().is_empty());
}
