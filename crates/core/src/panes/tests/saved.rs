use super::*;

fn named(p: u32) -> String {
    format!("s{p}")
}

#[test]
fn a_new_window_of_sessions_in_even_is_written_to_be_laid_out_again() {
    let names: Vec<String> = ["a", "b", "c"].map(str::to_owned).to_vec();
    let saved = even_of(&names, Dir::Column);
    let mut args = write_args(&saved);
    assert_eq!(args.join(" "), "restore even column 3 333 pane a 334 pane b 333 pane c");
    assert_eq!(read_args(&args.iter().map(String::as_str).collect::<Vec<_>>()), Some(restore(saved.clone(), false)));
    args.push("retile".to_owned());
    assert_eq!(read_args(&args.iter().map(String::as_str).collect::<Vec<_>>()), Some(restore(saved, true)));
    assert_eq!(read_args(&["restore", "even", "pane", "a", "retile", "view", "bsp", "pane", "b"]), None, "retile after the views");
    assert_eq!(
        read_args(&["restore", "even", "pane", "retile"]).map(|r| r.shown.layout.names().join(",")),
        Some("retile".to_owned()),
        "a session named retile"
    );
}

#[test]
fn handed_on_and_back_the_layout_is_the_same() {
    let mut l = stacked(4);
    l.split(1, 5, Side::Bottom, ROOM).unwrap();
    let saved = l.to_saved(3, true, named);
    assert_eq!((saved.mode, saved.focus, saved.zoom), (Mode::MasterStack, 3, true));
    let back = Layout::from_saved(&saved, |name| name[1..].parse().ok()).unwrap();
    assert_eq!(shape(back.layout.root()), shape(l.root()));
    assert_eq!((back.focus, back.zoom), (3, true));
    let below = stacked_as(BELOW, 4);
    let args = write_args(&below.to_saved(2, false, named));
    assert_eq!(args.join(" "), "restore master-stack column 2 667 pane s1 333 row 3 333 pane s2 334 pane s3 333 pane s4 focus 1");
    let read = read_args(&args.iter().map(String::as_str).collect::<Vec<_>>()).unwrap().shown.layout;
    let back = Layout::from_saved(&read, |name| name[1..].parse().ok()).unwrap();
    assert_eq!((shape(back.layout.root()), back.layout.master(), back.focus), (shape(below.root()), Some(1), 2), "the stack below as the tree has it");
}

#[test]
fn permille_that_do_not_add_up_are_taken_in_proportion() {
    use layout::SavedNode as Saved;
    let saved = |children: Vec<(u16, Saved)>| proto::SavedLayout { mode: Mode::Bsp, root: Saved::Split { dir: Dir::Row, children }, focus: 0, zoom: false };
    let back = Layout::<u32>::from_saved(&saved(vec![(500, Saved::Pane("1".into())), (250, Saved::Pane("2".into()))]), |n| n.parse().ok()).unwrap();
    let Node::Split { children, .. } = back.layout.root() else { panic!("a split") };
    assert!((children[0].0 - 2.0 / 3.0).abs() < 1e-6 && (children[1].0 - 1.0 / 3.0).abs() < 1e-6, "{children:?}");
    let back = Layout::<u32>::from_saved(&saved(vec![(0, Saved::Pane("1".into())), (0, Saved::Pane("2".into()))]), |n| n.parse().ok()).unwrap();
    assert_eq!(shape(back.layout.root()), "row(500:1 500:2)", "nothing: even");
    let thirds = Layout::with_root(Mode::Bsp, split(Dir::Row, (1..=3).map(|p| (1.0 / 3.0, pane(p))).collect()));
    let layout::SavedNode::Split { children, .. } = thirds.to_saved(1, false, named).root else { panic!("a split") };
    assert_eq!(children.iter().map(|(p, _)| *p).collect::<Vec<_>>(), [333, 334, 333]);
}

#[test]
fn panes_of_sessions_not_opened_are_closed_and_the_nearest_takes_the_focus() {
    let saved = stacked(4).to_saved(1, true, named);
    let without = |gone: &'static [&'static str]| move |name: &str| (!gone.contains(&name)).then(|| name[1..].parse::<u32>().unwrap());
    let back = Layout::from_saved(&saved, without(&["s1"])).unwrap();
    assert_eq!(shape(back.layout.root()), "row(667:2 333:column(501:3 499:4))", "the master gone: the stack's first promoted");
    assert_eq!((back.focus, back.zoom), (2, false), "the nearest in front order, not zoomed");
    let back = Layout::from_saved(&stacked(4).to_saved(3, true, named), without(&["s3"])).unwrap();
    assert_eq!((back.focus, back.zoom), (2, false), "of two as near, the one before");
    let back = Layout::from_saved(&saved, without(&["s3"])).unwrap();
    assert_eq!((back.focus, back.zoom), (1, true), "the focused one kept");
    assert!(Layout::from_saved(&saved, without(&["s1", "s2", "s3", "s4"])).is_none());
    let below = stacked_as(BELOW, 4).to_saved(0, false, named);
    let back = Layout::from_saved(&below, without(&["s1"])).unwrap();
    assert_eq!(shape(back.layout.root()), "column(667:2 333:row(501:3 499:4))", "below, the master gone: the stack's first promoted");
}

/// Ten panes whose names need quoting or look like words of the format.
fn awkward() -> proto::SavedLayout {
    let names = ["with space", "tab\there", "new\nline", "--name", "", "focus", "zoom", "pane", "row", "2"];
    let mut l = Layout::new(Mode::MasterStack, 0);
    for p in 1..names.len() as u32 {
        l.root.split(l.panes()[p as usize - 1], p, if p % 2 == 0 { Side::Right } else { Side::Bottom }, 0.5);
    }
    l.to_saved(4, true, |p| names[p as usize].to_owned())
}

fn words(args: &[String]) -> Vec<&str> {
    args.iter().map(String::as_str).collect()
}

#[test]
fn a_layout_is_written_as_arguments_and_read_back_whatever_its_names() {
    let saved = awkward();
    let args = write_args(&saved);
    assert_eq!(read_args(&words(&args)).map(|r| r.shown.layout).as_ref(), Some(&saved));
}

#[test]
fn focus_0_and_no_zoom_are_left_unwritten() {
    let saved = awkward();
    let args = write_args(&saved);
    let unzoomed = proto::SavedLayout { focus: 0, zoom: false, ..saved };
    let plain = write_args(&unzoomed);
    assert_eq!(plain, args[..args.len() - 3], "focus 0 and no zoom left unwritten");
    assert_eq!(read_args(&words(&plain)).map(|r| r.shown.layout), Some(unzoomed));
}

#[test]
fn a_layout_written_by_hand_is_read_and_written_back_the_same() {
    let example = "restore master-stack row 2 667 pane A 333 column 2 500 pane B 500 pane C focus 2 zoom";
    let read = read_args(&example.split(' ').collect::<Vec<_>>()).unwrap().shown.layout;
    assert_eq!((read.mode, read.focus, read.zoom), (Mode::MasterStack, 2, true));
    assert_eq!(write_args(&read).join(" "), example);
    let back = Layout::from_saved(&read, |n| Some(n.as_bytes()[0] as u32)).unwrap();
    assert_eq!(back.layout.panes(), [b'A' as u32, b'B' as u32, b'C' as u32]);
}

#[test]
fn arguments_that_are_not_a_layout_are_refused() {
    for wrong in [
        "restore",
        "restore tabs pane A",
        "restore bsp pane",
        "restore bsp row 0",
        "restore bsp row 2 500 pane A",
        "restore bsp pane A extra",
        "restore bsp pane A zoom focus 1",
        "attach A",
    ] {
        assert_eq!(read_args(&wrong.split(' ').collect::<Vec<_>>()), None, "{wrong}");
    }
}

#[test]
fn restoring_shows_a_session_once_and_gives_a_share_of_none_some_room() {
    let saved =
        read_args(&["restore", "bsp", "row", "3", "0", "pane", "a", "500", "pane", "b", "500", "pane", "a", "focus", "2", "zoom"]).unwrap().shown.layout;
    let mut next = 0;
    let restored = Layout::from_saved(&saved, |_| {
        next += 1;
        Some(next)
    })
    .unwrap();
    assert_eq!(restored.layout.panes(), [1, 2], "the second pane of a left out");
    assert!(restored.layout.arrange(ROOM).tile(1).unwrap().cols > 0);
    assert_eq!((restored.focus, restored.zoom), (2, false), "the nearest kept; not the one zoomed");
}
