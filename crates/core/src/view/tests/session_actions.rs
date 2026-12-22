//! What is done to the session shown and copied of it, and what the window says of sessions and
//! of the daemon.

use super::*;
use crate::bindings::Action;

fn copied(rig: &mut Rig) -> Option<String> {
    rig.view.effects().into_iter().find_map(|e| if let Effect::Clipboard(text) = e { Some(text) } else { None })
}

fn words(rig: &Rig) -> String {
    rig.view.context().map(|c| c.words).unwrap_or_default()
}

fn mutes(rig: &mut Rig) -> Vec<bool> {
    rig.requests().into_iter().filter_map(|r| if let Request::Session(_, Act::Mute(to)) = r { Some(to) } else { None }).collect()
}

#[test]
fn a_pane_tells_which_window_it_is_of() {
    let mut rig = Rig::new(Start::New(None));
    let told = |rig: &mut Rig, conn| rig.sent_on(conn).into_iter().find_map(|r| if let Request::Window(n) = r { Some(n) } else { None });
    assert_eq!(told(&mut rig, 1), Some(rig.view.shared.window));
}

#[test]
fn muting_goes_on_and_off_and_is_said() {
    let mut rig = beside_sidebar(&[]);
    rig.view.perform(Action::MuteSession);
    assert_eq!(mutes(&mut rig), [true]);
    assert_eq!(words(&rig), (lang::t().muted)("s"));
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, muted: true, ..info("s") }]));
    rig.view.perform(Action::MuteSession);
    assert_eq!(mutes(&mut rig), [false]);
    assert_eq!(words(&rig), (lang::t().unmuted)("s"));
}

#[test]
fn a_sessions_name_and_number_are_copied_as_the_commands_take_them() {
    let mut rig = beside_sidebar(&[]);
    rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, id: SessionId(12), ..info("s") }]));
    rig.drain();
    rig.view.perform(Action::CopySessionName);
    assert_eq!(copied(&mut rig).as_deref(), Some("s"));
    rig.view.perform(Action::CopySessionId);
    assert_eq!(copied(&mut rig).as_deref(), Some("#12"));
}

#[test]
fn the_terminal_is_reset_by_the_daemon_that_holds_its_modes() {
    let mut rig = beside_sidebar(&[]);
    rig.view.perform(Action::ResetTerminal);
    assert!(rig.requests().contains(&Request::named("s", Act::Reset)));
}

#[test]
fn the_recent_rows_are_copied_without_the_blank_ones_round_them() {
    let mut rig = beside_sidebar(&[]);
    rig.view.perform(Action::CopyContext);
    assert!(rig.requests().iter().any(|r| matches!(r, Request::Session(_, Act::Peek { offset: 0, rows: 200 }))));
    let rows = Some(screen(&["", "$ make", "", "done", ""], Modes::default()));
    rig.notice(Notice::Peek { name: "s".into(), screen: rows.clone() });
    assert_eq!(copied(&mut rig).as_deref(), Some("$ make\n\ndone"));
    assert_eq!(words(&rig), (lang::t().context_copied)(3));
    rig.notice(Notice::Peek { name: "s".into(), screen: rows });
    assert_eq!(copied(&mut rig), None, "asked for once");
}

#[test]
fn a_line_is_above_the_first_new_row_until_the_daemon_takes_it_back() {
    let mut rig = beside_sidebar(&[]);
    rig.notice(Notice::Screen(screen(&["old", "new", "newer", "$ "], Modes::default())));
    let line = |rig: &Rig| rig.view.fresh_line(&rig.view.arrangement(), rig.view.panes.focus);
    assert!(line(&rig).is_none());
    rig.view.perform(Action::NewOutput);
    assert_eq!(words(&rig), lang::t().no_new_output);
    rig.notice(Notice::New { up: Some(2) });
    let lower = line(&rig).expect("a line").rect;
    rig.notice(Notice::New { up: Some(3) });
    let upper = line(&rig).expect("a line").rect;
    let row = rig.view.shared.scale; // Rows are higher than the line is thick.
    assert!(lower.y - upper.y > row as f32, "one row up: {upper:?} {lower:?}");
    rig.notice(Notice::New { up: Some(40) });
    assert!(line(&rig).is_none(), "above what is shown");
    rig.notice(Notice::New { up: Some(2) });
    rig.view.shared.config.mark_new = false;
    assert!(line(&rig).is_none(), "scroll.mark_new");
    rig.view.shared.config.mark_new = true;
    rig.notice(Notice::New { up: None });
    assert!(line(&rig).is_none());
}

#[test]
fn a_session_ended_for_lack_of_memory_is_told_of_once_and_not_as_one_that_ended_by_itself() {
    let ended = |name, muted| proto::SessionInfo { ended: Some(Exit { code: Some(137) }), out_of_memory: true, muted, ..info(name) };
    let other = || proto::SessionInfo { id: SessionId(5), ..info("other") };
    let shown = || {
        let mut rig = beside_sidebar(&[]);
        rig.window(Notice::Sessions(vec![proto::SessionInfo { attached: 1, ..info("s") }, other()]));
        rig.drain();
        rig
    };
    let told = |rig: &mut Rig| rig.view.effects().into_iter().filter(|e| matches!(e, Effect::Notify { .. })).count();
    let mut rig = shown();
    rig.window(Notice::Sessions(vec![ended("s", false), other()]));
    assert_eq!(words(&rig), (lang::t().ended_out_of_memory)("s"));
    assert_eq!(told(&mut rig), 1);
    rig.window(Notice::Sessions(vec![ended("s", false), other()]));
    assert_eq!(told(&mut rig), 0, "once");

    let mut rig = shown();
    rig.window(Notice::Sessions(vec![ended("s", true), other()]));
    assert_eq!(told(&mut rig), 0, "muted: the window's line alone");
    let mut rig = shown();
    let lead = proto::SessionInfo { muted: true, ..other() };
    rig.window(Notice::Sessions(vec![proto::SessionInfo { parent: Some(SessionId(5)), ..ended("s", false) }, lead]));
    assert_eq!(told(&mut rig), 0, "under a muted one");
    assert_eq!(words(&rig), (lang::t().ended_out_of_memory)("s"));
}

#[test]
fn a_daemon_thought_silent_is_told_of_until_anything_is_heard_of_it() {
    let mut rig = beside_sidebar(&[]);
    rig.view.health.silent = true;
    assert_eq!(words(&rig), lang::t().daemon_silent);
    rig.window(Notice::Alive);
    assert_ne!(words(&rig), lang::t().daemon_silent);
    let mut rig = Rig::on_machine("box", Start::New(None));
    rig.view.health.silent = true;
    assert_eq!(words(&rig), (lang::t().remote_silent)("box"), "the way there may be what hangs");
}
