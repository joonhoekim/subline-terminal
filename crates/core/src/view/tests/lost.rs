//! A window on another machine whose connection is lost: what it keeps and says, when it tries
//! again, and what it says of the sessions once it is back.

use super::*;

fn unreached() -> Refusal {
    Refusal::Unreached("no route".into())
}

/// A session of number `id`.
fn numbered(name: &str, id: u64) -> proto::SessionInfo {
    proto::SessionInfo { id: SessionId(id), pid: Some(id as u32 + 1000), ..info(name) }
}

/// A window on machine `box` with session `s` and, beside it, `t`; `more` are in the list too.
fn on_box(more: &[proto::SessionInfo]) -> Rig {
    let mut rig = panes_in(Rig::on_machine("box", Start::New(None)), false);
    rig.beside("t", &["left on the screen"]);
    let mut sessions = vec![numbered("s", 1), numbered("t", 2)];
    sessions.extend_from_slice(more);
    rig.window(Notice::Sessions(sessions));
    rig.drain();
    rig
}

/// The connection lost for good: past the quick tries, one try failed with `why`.
fn lost(rig: &mut Rig, why: Refusal) {
    rig.far.borrow_mut().answers.push_back(Err(why));
    rig.view.conn_ended(rig.view.conns.window.id());
    rig.view.link.lost.as_mut().unwrap().quick_until = Instant::now();
    work_ends(rig);
}

/// The machine reached again, up for `up`, its daemon having `sessions`.
fn back(rig: &mut Rig, up: Option<Duration>, sessions: Vec<proto::SessionInfo>) {
    rig.far.borrow_mut().answers.push_back(Ok(up));
    press_key(rig, Keysym::Return);
    work_ends(rig);
    assert!(rig.view.away(), "the sessions are awaited");
    rig.window(Notice::Sessions(sessions));
    assert!(!rig.view.away());
}

fn line(rig: &Rig) -> String {
    rig.view.probe_state().context.map(|c| c.0).unwrap_or_default()
}

fn tries(rig: &Rig) -> usize {
    rig.far.borrow().tries.len()
}

/// The names the panes shown are attached to on connections opened since `since`.
fn attached_since(rig: &mut Rig, since: usize) -> Vec<String> {
    let n = rig.daemon.borrow().len();
    let mut names: Vec<String> = (since..n).filter_map(|i| attach_asked(&rig.requests_on(i))).collect();
    names.sort();
    names
}

#[test]
fn a_window_on_another_machine_stays_as_it_was_and_says_when_it_tries_again() {
    let mut rig = on_box(&[]);
    lost(&mut rig, unreached());
    assert!(!rig.view.exited() && rig.view.panes.all.len() == 2);
    assert!(rig.view.panes.all.values().any(|p| p.screen.as_ref().is_some_and(|s| s.text()[0] == "left on the screen")));
    assert_eq!(line(&rig), format!("{} · {}", (lang::t().lost)("box"), (lang::t().lost_next)(2)));
    let pill = rig.view.topbar().unwrap().buttons.into_iter().find(|(b, _)| *b == TopButton::Remote).unwrap().1.text;
    assert_eq!(pill, format!("⇄ box · {}", lang::t().remote_lost));
}

#[test]
fn scrolling_while_disconnected_stays_on_the_rows_there_are() {
    let mut rig = on_box(&[]);
    let mut s = screen(&["kept"], Modes::default());
    s.history = 100;
    rig.notice(Notice::Screen(s));
    lost(&mut rig, unreached());
    rig.view.act(bindings::Action::ScrollPageUp);
    for _ in 0..100 {
        rig.frame();
    }
    let pane = rig.view.pane();
    assert_eq!((pane.history.offset(), pane.history.motion.px), (0, 0.0));
}

#[test]
fn the_tries_come_at_growing_intervals_that_end_growing() {
    let mut rig = on_box(&[]);
    lost(&mut rig, unreached());
    let mut waits = Vec::new();
    for _ in 0..9 {
        let l = rig.view.link.lost.as_mut().unwrap();
        waits.push(l.next.unwrap().saturating_duration_since(Instant::now()).as_secs_f64().round() as u64);
        let before = tries(&rig);
        rig.view.tick();
        assert_eq!(tries(&rig), before, "not before its time");
        rig.view.link.lost.as_mut().unwrap().next = Some(Instant::now());
        rig.view.tick();
        assert_eq!(tries(&rig), before + 1);
        work_ends(&mut rig);
    }
    assert_eq!(waits, [2, 5, 10, 20, 30, 60, 120, 300, 300]);
    assert!(rig.far.borrow().tries.iter().all(|asked| !asked), "ssh is to ask nothing");
}

#[test]
fn a_connection_that_went_just_now_is_tried_at_every_tick_at_first() {
    let mut rig = on_box(&[]);
    rig.view.link.steady_from = Instant::now() - Duration::from_secs(100);
    rig.view.conn_ended(rig.view.conns.window.id());
    for n in 1..4 {
        assert_eq!(tries(&rig), n);
        work_ends(&mut rig);
        rig.view.tick();
    }
}

#[test]
fn enter_or_a_press_on_the_line_tries_at_once_and_ssh_may_ask_the_user() {
    let mut rig = on_box(&[]);
    lost(&mut rig, unreached());
    press_key(&mut rig, Keysym::Return);
    assert_eq!(rig.far.borrow().tries, [false, true]);
    press_key(&mut rig, Keysym::Return);
    assert_eq!(tries(&rig), 2, "not again while the user may be answering");
    work_ends(&mut rig);
    // The middle is the border between the panes.
    let r = rig.view.window_line_rect();
    let at = middle(&rig, Rect { w: r.w / 2.0, ..r });
    left_press(&mut rig, at);
    left_release(&mut rig, at);
    assert_eq!(rig.far.borrow().tries, [false, true, true]);
    work_ends(&mut rig);
    rig.view.open_remote();
    press_key(&mut rig, Keysym::Return);
    assert_eq!(rig.far.borrow().tries, [false, true, true, true], "first in the remote dialog");
}

#[test]
fn an_ssh_that_would_ask_the_user_is_not_tried_again_by_itself() {
    let mut rig = on_box(&[]);
    lost(&mut rig, Refusal::Asks("Permission denied (password).".into()));
    assert_eq!(line(&rig), (lang::t().lost_asks)("box"));
    assert!(rig.view.link.lost.as_ref().unwrap().next.is_none());
    for _ in 0..5 {
        rig.view.tick();
    }
    assert_eq!(tries(&rig), 1);
    rig.far.borrow_mut().signs.shared = true;
    rig.view.tick();
    assert_eq!(rig.far.borrow().tries, [false, false], "the user logged in elsewhere: there is a connection to share");
}

#[test]
fn another_protocol_is_said_and_waits_for_the_user() {
    let mut rig = on_box(&[]);
    lost(&mut rig, Refusal::Version("the daemon on box speaks protocol 99".into()));
    assert!(line(&rig).contains("protocol 99"), "{}", line(&rig));
    assert!(rig.view.link.lost.as_ref().unwrap().next.is_none());
}

#[test]
fn the_network_or_the_machine_coming_back_tries_at_once() {
    let mut rig = on_box(&[]);
    rig.far.borrow_mut().signs.from = vec!["10.0.0.2".parse().unwrap()];
    lost(&mut rig, unreached());
    rig.view.tick();
    rig.far.borrow_mut().signs.from.clear();
    rig.view.tick();
    assert_eq!(tries(&rig), 1, "the network went");
    rig.far.borrow_mut().signs.from = vec!["10.0.0.2".parse().unwrap()];
    rig.view.tick();
    assert_eq!(tries(&rig), 2, "and is back, on the same address");
    work_ends(&mut rig);
    rig.view.tick();
    assert_eq!(tries(&rig), 2);
    rig.view.link.ticked -= Duration::from_secs(3600);
    rig.view.tick();
    assert_eq!(tries(&rig), 3, "the machine slept");
}

#[test]
fn after_a_sleep_a_daemon_that_does_not_answer_is_taken_as_lost() {
    let mut rig = on_box(&[]);
    rig.view.link.ticked -= Duration::from_secs(3600);
    rig.view.tick();
    assert!(rig.requests().contains(&Request::List), "asked whether it is there");
    let late = |rig: &mut Rig| {
        if let Some(by) = &mut rig.view.link.answers_by {
            *by = Instant::now();
        }
        rig.view.tick();
    };
    rig.window(Notice::Sessions(vec![numbered("s", 1), numbered("t", 2)]));
    late(&mut rig);
    assert!(!rig.view.away(), "it answered");
    rig.view.link.ticked -= Duration::from_secs(3600);
    rig.view.tick();
    late(&mut rig);
    assert!(rig.view.away());
}

#[test]
fn what_is_typed_while_disconnected_is_said_to_go_nowhere_and_is_not_sent_later() {
    let mut rig = on_box(&[]);
    lost(&mut rig, unreached());
    rig.key(&key('x'));
    assert_eq!(line(&rig), (lang::t().lost_untyped)("box"));
    rig.view.paste("pasted".into());
    rig.hold(ctrl_shift());
    rig.key(&key('T'));
    rig.key(&key('F'));
    rig.hold(Modifiers::default());
    assert!(rig.view.pane().find.is_none(), "finding asks the daemon");
    assert_eq!(rig.view.pane().name, "s", "a new session is not begun either");
    rig.view.choose(picker::Choice::Attach("elsewhere".into()));
    assert_eq!(rig.view.panes.all.len(), 2, "and the panes are not left for another session");
    let since = rig.daemon.borrow().len();
    back(&mut rig, None, vec![numbered("s", 1), numbered("t", 2)]);
    assert_eq!(attached_since(&mut rig, since), ["s", "t"]);
    assert!(rig.inputs().is_empty());
    rig.key(&key('y'));
    assert_eq!(rig.inputs(), [b"y"]);
}

#[test]
fn the_panes_go_back_to_their_sessions_by_the_names_they_have_now() {
    let mut rig = on_box(&[]);
    lost(&mut rig, unreached());
    let since = rig.daemon.borrow().len();
    back(&mut rig, Some(Duration::ZERO), vec![numbered("renamed", 1), numbered("t", 2)]);
    assert_eq!(attached_since(&mut rig, since), ["renamed", "t"]);
    assert!(rig.view.shared.told.is_none(), "nothing ended");
}

#[test]
fn a_session_that_ended_meanwhile_is_named_and_its_pane_closed() {
    let mut rig = on_box(&[]);
    lost(&mut rig, unreached());
    let since = rig.daemon.borrow().len();
    back(&mut rig, None, vec![numbered("s", 1)]);
    assert_eq!(line(&rig), (lang::t().lost_ended)("box", "t"));
    assert_eq!(rig.view.panes.all.len(), 1);
    assert_eq!(attached_since(&mut rig, since), ["s"]);
    rig.key(&key('x'));
    assert_eq!(line(&rig), "", "read: it is out of the way of what is typed");
}

#[test]
fn a_machine_that_rebooted_is_told_and_its_new_sessions_are_not_taken_for_the_old() {
    let mut rig = on_box(&[numbered("u", 3), numbered("v", 4)]);
    rig.view.link.since -= Duration::from_secs(3600);
    lost(&mut rig, unreached());
    let since = rig.daemon.borrow().len();
    // The new daemon numbers from the first again.
    back(&mut rig, Some(Duration::from_secs(60)), vec![proto::SessionInfo { pid: Some(7), ..numbered("other", 1) }]);
    assert_eq!(line(&rig), (lang::t().lost_rebooted)("box", "s, t, u +1"));
    assert!(!rig.view.exited());
    assert_eq!(attached_since(&mut rig, since), ["other"], "one pane is left, on a session that is there");
}

#[test]
fn a_daemon_started_anew_is_told_apart_from_a_reboot() {
    let mut rig = on_box(&[]);
    rig.view.link.since -= Duration::from_secs(3600);
    lost(&mut rig, unreached());
    back(&mut rig, Some(Duration::from_secs(100_000)), vec![]);
    assert_eq!(line(&rig), (lang::t().lost_restarted)("box", "s, t"));
    assert!(!rig.view.exited());
}

#[test]
fn a_connection_that_goes_again_before_the_sessions_come_is_lost_again() {
    let mut rig = on_box(&[]);
    lost(&mut rig, unreached());
    rig.far.borrow_mut().answers.push_back(Ok(None));
    press_key(&mut rig, Keysym::Return);
    work_ends(&mut rig);
    let before = tries(&rig);
    let conn = rig.view.link.lost.as_ref().unwrap().back.as_ref().unwrap().conns[0].id();
    rig.view.heard(conn, None);
    assert!(rig.view.away());
    assert_eq!(tries(&rig), before, "after a pause, or it would go on without end");
    due(&mut rig);
    assert_eq!(tries(&rig), before + 1);
}

/// The next try's time come.
fn due(rig: &mut Rig) {
    let next = &mut rig.view.link.lost.as_mut().unwrap().next;
    assert!(next.is_some_and(|at| at > Instant::now()));
    *next = Some(Instant::now());
    rig.view.tick();
}

#[test]
fn a_connection_that_goes_each_time_soon_after_it_came_is_tried_at_growing_intervals() {
    let mut rig = on_box(&[]);
    let mut waits = Vec::new();
    for n in 0..4 {
        rig.far.borrow_mut().answers.push_back(Ok(None));
        rig.view.conn_ended(rig.view.conns.window.id());
        if n > 0 {
            let next = rig.view.link.lost.as_ref().unwrap().next.unwrap();
            waits.push(next.saturating_duration_since(Instant::now()).as_secs_f64().round() as u64);
            due(&mut rig);
        }
        assert_eq!(tries(&rig), n + 1);
        work_ends(&mut rig);
        rig.window(Notice::Sessions(vec![numbered("s", 1), numbered("t", 2)]));
        assert!(!rig.view.away());
    }
    assert_eq!(waits, [2, 5, 10]);
}

#[test]
fn the_connection_a_try_itself_left_up_is_no_sign_to_try_again() {
    for why in [Refusal::Failed("no daemon".into()), Refusal::Version("protocol 99".into())] {
        let mut rig = on_box(&[]);
        rig.far.borrow_mut().answers.push_back(Err(why));
        rig.view.conn_ended(rig.view.conns.window.id());
        rig.view.link.lost.as_mut().unwrap().quick_until = Instant::now();
        rig.far.borrow_mut().signs.shared = true;
        work_ends(&mut rig);
        rig.view.tick();
        assert_eq!(tries(&rig), 1);
    }
}

#[test]
fn what_was_typed_last_and_not_answered_is_said_to_be_in_doubt() {
    for (answered, doubted) in [(false, true), (true, false)] {
        let mut rig = on_box(&[]);
        rig.key(&key('x'));
        if answered {
            rig.notice(Notice::Screen(screen(&["$ x"], Modes::default())));
        }
        lost(&mut rig, unreached());
        assert_eq!(line(&rig).contains(lang::t().lost_doubted), doubted, "{}", line(&rig));
    }
}

#[test]
fn a_daemon_started_anew_with_the_same_numbers_and_names_is_not_taken_for_the_old_one() {
    let mut rig = on_box(&[]);
    lost(&mut rig, unreached());
    back(&mut rig, None, vec![proto::SessionInfo { pid: Some(7), ..numbered("s", 1) }]);
    assert_eq!(line(&rig), (lang::t().lost_restarted)("box", "s, t"));
}

#[test]
fn a_session_whose_program_was_replaced_is_still_the_same() {
    let mut rig = on_box(&[]);
    lost(&mut rig, unreached());
    let since = rig.daemon.borrow().len();
    back(&mut rig, None, vec![proto::SessionInfo { pid: Some(7), ..numbered("s", 1) }, numbered("t", 2)]);
    assert_eq!(attached_since(&mut rig, since), ["s", "t"]);
    assert!(rig.view.shared.told.is_none());
}

#[test]
fn a_long_wait_is_not_drawn_every_second() {
    let mut rig = on_box(&[]);
    lost(&mut rig, unreached());
    let mut said = std::collections::HashSet::new();
    for left in 1..=300 {
        rig.view.link.lost.as_mut().unwrap().next = Some(Instant::now() + Duration::from_secs(left));
        said.insert(line(&rig));
    }
    assert!(said.len() <= 20, "{}", said.len());
}

#[test]
fn a_disconnected_window_can_be_closed() {
    let mut rig = on_box(&[]);
    lost(&mut rig, unreached());
    rig.view.close();
    assert!(rig.view.exited());
}

const CHANGED: &str = "the host key on the way to box has changed, which may be an attack: `ssh box` says which";

/// What the labels of `lines` read, one after the other, those cut short by their place cut.
fn read(rig: &Rig, labels: &[Label]) -> String {
    let cell = rig.view.shared.fonts.cell_width;
    let mut rows: Vec<&Label> = labels.iter().filter(|l| !l.text.is_empty()).collect();
    rows.sort_by(|a, b| a.rect.y.total_cmp(&b.rect.y));
    let shown = |l: &&Label| l.text.trim().chars().take(((l.rect.w / cell) as usize).saturating_sub(2)).collect::<String>();
    rows.iter().map(shown).collect::<Vec<_>>().join(" ")
}

#[test]
fn a_host_key_that_changed_is_said_whole_with_the_command_in_a_narrow_window() {
    for width in [240, 330, 480, 900] {
        let mut rig = on_box(&[]);
        rig.view.set_size((width, 400));
        lost(&mut rig, Refusal::Asks(CHANGED.into()));
        let lines = rig.view.context_lines(&rig.view.arrangement());
        let labels = &lines.iter().find(|l| l.context.words == CHANGED).unwrap().labels;
        let said = read(&rig, labels);
        assert!(said.contains(CHANGED), "{width}: {said}");
        assert!(labels.iter().all(|l| l.rect.y >= 0.0), "within the window");
        // A press on any of its rows tries again.
        let top = labels.iter().map(|l| l.rect).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
        let s = rig.view.shared.scale;
        assert!(rig.view.on_context_line((f64::from(top.x + 4.0) / s, f64::from(top.y + 4.0) / s)));
    }
}

#[test]
fn the_remote_dialog_says_whole_why_a_machine_is_not_reached() {
    use crate::command_palette::Reach;
    let mut rig = on_box(&[]);
    rig.view.set_size((330, 400));
    rig.view.open_remote();
    let before = rig.view.palette_rows().unwrap()[0].1[0].rect;
    rig.view.palette.as_mut().unwrap().typed("lab");
    rig.view.palette.as_mut().unwrap().reach = Some(Reach::Failed("me@lab".into(), CHANGED.into()));
    let lines = rig.view.context_lines(&rig.view.arrangement());
    let labels = &lines.iter().find(|l| l.pane.is_none()).unwrap().labels;
    assert!(read(&rig, labels).contains(CHANGED), "{}", read(&rig, labels));
    let after = rig.view.palette_rows().unwrap()[0].1[0].rect;
    let why = labels.iter().map(|l| l.rect.y).fold(f32::MAX, f32::min);
    assert!(after.y < before.y && after.bottom() <= why + 0.5, "what is found lies above it");
}

#[test]
fn an_error_on_the_line_stays_in_a_window_of_five_rows_of_large_text() {
    for width in [330, 900] {
        let mut rig = on_box(&[]);
        let small = rig.view.shared.fonts.cell_height;
        while rig.view.shared.fonts.cell_height < small * 2.0 {
            let before = rig.view.shared.fonts.cell_height;
            rig.view.perform(bindings::Action::FontBigger);
            assert!(rig.view.shared.fonts.cell_height > before);
        }
        let (row, scale) = (rig.view.shared.fonts.cell_height, rig.view.shared.scale as f32);
        rig.view.set_size((width, (row * 7.0 / scale) as u32));
        lost(&mut rig, Refusal::Asks(CHANGED.into()));
        let area = rig.view.area();
        let lines = rig.view.context_lines(&rig.view.arrangement());
        let labels = &lines.iter().find(|l| l.context.words == CHANGED).unwrap().labels;
        assert!(labels.iter().all(|l| l.rect.y >= area.y && l.rect.bottom() <= area.bottom()), "{width}");
        let said = read(&rig, labels);
        assert!(said.contains("which"), "its end, with what to do: {said}");
        if width == 900 {
            assert!(said.contains(CHANGED), "{said}");
        }
    }
}
