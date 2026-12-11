//! A session shown beside another: one pane of one window is told to, and its answer goes to
//! who asked.

use subline_terminal_proto::{Act, Notice, Request, SessionId, Size, Ticket};

use super::helpers::*;

#[test]
fn one_windows_pane_is_told_to_show_a_session_beside_and_its_answer_goes_to_who_asked() {
    let daemon = start("beside");
    let mut used = attached(&daemon, "lead");
    let mut other = daemon.client();
    other.send(Request::Attach { name: "lead".into(), size: SIZE });
    other.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    used.send(Request::Input(line("echo typed", "echo typed")));
    // Attached last, it owns the session: but it draws it in a terminal of its own.
    let mut here = daemon.client();
    here.send(Request::AttachBytes { name: "lead".into(), size: SIZE, cwd: None });
    here.until("the bytes", |n| matches!(n, Notice::Bytes(_)).then_some(()));
    let lead = info_of(&used.sessions(), "lead").id;

    let mut cli = run_beside(&daemon, lead, "worker");
    let (name, focus, ticket) = told_to_show(&mut used);
    assert_eq!((name.as_str(), focus), ("worker", false));
    // The pane the window opens.
    let wide = Size { cols: 100, rows: 30, ..SIZE };
    let mut pane = daemon.client();
    pane.send(Request::Attach { name: "worker".into(), size: wide });
    pane.until("the worker at the pane's size", |n| matches!(n, Notice::Screen(s) if s.cols == 100).then_some(()));
    used.send(Request::Shown { ticket, result: Ok(()) });
    let (id, result) = shown(&mut cli);
    assert_eq!(result, Ok(()));

    let list = cli.sessions();
    let worker = info_of(&list, "worker");
    assert_eq!((worker.id, worker.parent, worker.attached), (id, Some(lead), 1), "the connection that asked left it");
    assert_eq!(info_of(&list, "lead").parent, None);
    for c in [&mut other, &mut here] {
        c.sessions();
        assert!(!c.notices.iter().any(|n| matches!(n, Notice::ShowBeside { .. })), "one window told");
    }
    cli.send(Request::named("worker", Act::Peek { offset: 0, rows: 1 }));
    let cols = cli.until("the look", |n| match n {
        Notice::Peek { screen: Some(s), .. } => Some(s.cols),
        _ => None,
    });
    assert_eq!(cols, 100, "the pane's size, not the asking connection's");
}

#[test]
fn with_no_window_showing_the_session_asking_the_answer_is_no_at_once() {
    let daemon = start("beside-none");
    let mut lead = attached(&daemon, "lead");
    let id = info_of(&lead.sessions(), "lead").id;
    lead.send(Request::Detach);
    // Answered after the detach on the same connection: the daemon has it.
    lead.sessions();
    let mut here = daemon.client();
    here.send(Request::AttachBytes { name: "lead".into(), size: SIZE, cwd: None });
    here.until("the bytes", |n| matches!(n, Notice::Bytes(_)).then_some(()));
    let mut cli = run_beside(&daemon, id, "worker");
    let (_, result) = shown(&mut cli);
    assert_eq!(result, Err("no window shows lead".into()));
    assert_eq!(info_of(&cli.sessions(), "worker").parent, Some(id), "beside it all the same");
    cli.send(Request::named("worker", Act::ShowBeside { of: SessionId(999), focus: true, place: None }));
    assert!(shown(&mut cli).1.is_err(), "asked from no session");
    cli.send(Request::named("nope", Act::ShowBeside { of: id, focus: true, place: None }));
    cli.until("no such session", |n| matches!(n, Notice::Error(e) if e == "no session nope").then_some(()));
}

#[test]
fn a_window_gone_before_it_answers_is_an_answer_of_no_and_an_answer_not_the_told_ones_is_dropped() {
    let daemon = start("beside-gone");
    let mut window = attached(&daemon, "lead");
    let lead = info_of(&window.sessions(), "lead").id;
    let mut other = daemon.client();
    other.send(Request::Attach { name: "lead".into(), size: SIZE });
    other.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    // The owner, attached last, draws it as bytes: of the windows' panes the one typed into last
    // is told.
    window.send(Request::Input(line("echo typed", "echo typed")));
    window.sessions();
    let mut here = daemon.client();
    here.send(Request::AttachBytes { name: "lead".into(), size: SIZE, cwd: None });
    here.until("the bytes", |n| matches!(n, Notice::Bytes(_)).then_some(()));

    let mut cli = run_beside(&daemon, lead, "worker");
    let (_, _, ticket) = told_to_show(&mut window);
    other.send(Request::Shown { ticket, result: Err("not mine to answer".into()) });
    other.send(Request::Shown { ticket: Ticket(ticket.0 + 7), result: Ok(()) });
    other.sessions();
    cli.sessions();
    assert!(!cli.notices.iter().any(|n| matches!(n, Notice::Shown { .. })), "answers of a pane not told");
    window.send(Request::Shown { ticket, result: Ok(()) });
    assert_eq!(shown(&mut cli).1, Ok(()), "the told one's");

    cli.send(Request::named("worker", Act::ShowBeside { of: lead, focus: false, place: None }));
    let (_, _, again) = told_to_show(&mut window);
    assert!(again > ticket);
    drop(window);
    assert_eq!(shown(&mut cli).1, Err("the window closed before it answered".into()));
}

#[test]
fn the_place_asked_for_goes_to_the_window_as_it_was_given() {
    use subline_terminal_proto::layout::{Place, Share, Side};

    let daemon = start("beside-place");
    let mut window = attached(&daemon, "lead");
    let lead = info_of(&window.sessions(), "lead").id;
    let mut cli = run_beside(&daemon, lead, "worker");
    let (_, _, ticket) = told_to_show(&mut window);
    window.send(Request::Shown { ticket, result: Ok(()) });
    assert_eq!(shown(&mut cli).1, Ok(()));
    let place = Place { side: Side::Above, size: Some(Share::Cells(12)) };
    cli.send(Request::named("worker", Act::ShowBeside { of: lead, focus: true, place: Some(place) }));
    let told = window.until("told where", |n| match n {
        Notice::ShowBeside { name, focus, place, .. } => Some((name.clone(), *focus, *place)),
        _ => None,
    });
    assert_eq!(told, ("worker".into(), true, Some(place)));
}

#[test]
fn a_windows_layout_is_asked_of_the_pane_beside_would_choose_and_its_answer_goes_to_who_asked() {
    use subline_terminal_proto::layout::{Dir, Mode, PaneNode, WindowLayout};

    let daemon = start("beside-layout");
    let mut window = attached(&daemon, "lead");
    let lead = info_of(&window.sessions(), "lead").id;
    let mut cli = daemon.client();
    let laid = |c: &mut Client| {
        c.until("the layout", |n| match n {
            Notice::Layout(result) => Some(result.clone()),
            _ => None,
        })
    };
    let told = |c: &mut Client| {
        c.until("asked for the layout", |n| match n {
            Notice::TellLayout { ticket } => Some(*ticket),
            _ => None,
        })
    };

    cli.send(Request::numbered(lead, Act::Layout));
    let ticket = told(&mut window);
    // An answer of the other kind to that ticket is not this one's.
    window.send(Request::Shown { ticket, result: Ok(()) });
    let pane = |session: &str, focused| PaneNode::Pane { session: session.into(), cols: 40, rows: 24, focused };
    let root = PaneNode::Split { dir: Dir::Row, children: vec![(500, pane("lead", true)), (500, pane("w", false))] };
    let layout = WindowLayout { mode: Mode::Bsp, root };
    window.send(Request::Layout { ticket, result: Ok(layout.clone()) });
    assert_eq!(laid(&mut cli), Ok(layout));
    assert!(!cli.notices.iter().any(|n| matches!(n, Notice::Shown { .. })));

    cli.send(Request::named("lead", Act::Layout));
    let again = told(&mut window);
    assert!(again > ticket);
    drop(window);
    assert_eq!(laid(&mut cli), Err("the window closed before it answered".into()));
    cli.send(Request::named("lead", Act::Layout));
    assert_eq!(laid(&mut cli), Err("no window shows lead".into()));
    cli.send(Request::named("nope", Act::Layout));
    cli.until("no such session", |n| matches!(n, Notice::Error(e) if e == "no session nope").then_some(()));
}

/// `Arrange` goes to the window `Layout` would ask, which answers as it answers that.
#[test]
fn a_window_asked_to_arrange_its_panes_answers_with_its_layout() {
    use subline_terminal_proto::layout::{Mode, PaneNode, WindowLayout};

    let daemon = start("beside-arrange");
    let mut cli = daemon.client();
    let laid = |c: &mut Client| {
        c.until("the layout", |n| match n {
            Notice::Layout(result) => Some(result.clone()),
            _ => None,
        })
    };
    let mut window = attached(&daemon, "lead");
    let mut arranged = |answer: Result<WindowLayout, String>| {
        cli.send(Request::named("lead", Act::Arrange));
        let ticket = window.until("asked to arrange", |n| match n {
            Notice::Arrange { ticket } => Some(*ticket),
            _ => None,
        });
        window.send(Request::Layout { ticket, result: answer.clone() });
        assert_eq!(laid(&mut cli), answer);
    };
    arranged(Ok(WindowLayout { mode: Mode::Auto, root: PaneNode::Pane { session: "lead".into(), cols: 80, rows: 24, focused: true } }));
    arranged(Err("no room".into()));
}
