//! Files pasted into or dropped on a window on another machine: copied first, their paths typed
//! after, what is typed meanwhile in its place.

use super::*;

/// A window on machine `box` with a session at its prompt; the copies come to `copies`.
fn on_box(copies: impl IntoIterator<Item = Result<Vec<String>, Trouble>>) -> Rig {
    let mut rig = Rig::on_machine("box", Start::New(None));
    rig.attached(&["$ "], Modes::default());
    rig.far.borrow_mut().copies.extend(copies);
    rig
}

fn there(paths: &[&str]) -> Result<Vec<String>, Trouble> {
    Ok(paths.iter().map(|p| p.to_string()).collect())
}

fn files(names: &[&str]) -> Vec<Content> {
    names.iter().map(|n| Content::Bytes(n.to_string(), Vec::new())).collect()
}

fn typed(rig: &mut Rig) -> String {
    String::from_utf8(rig.inputs().concat()).unwrap()
}

fn told(rig: &Rig) -> String {
    rig.view.shared.told.as_ref().map(|t| t.words.clone()).unwrap_or_default()
}

fn type_keys(rig: &mut Rig, text: &str) {
    for c in text.chars() {
        rig.key(&key(c));
    }
}

#[test]
fn files_are_copied_and_their_paths_typed_in_order_with_what_was_typed_meanwhile_after() {
    let mut rig = on_box([there(&["/tmp/u1/a b.png", "/tmp/u2/c.txt"])]);
    type_keys(&mut rig, "look ");
    rig.view.send_files(files(&["a b.png", "c.txt"]), Vec::new(), None);
    type_keys(&mut rig, " at");
    assert_eq!(typed(&mut rig), "look ", "the rest waits");
    let line = rig.view.probe_state().context.unwrap().0;
    assert!(line.contains("a b.png") && line.contains("box") && line.contains("0%") && line.contains("(1/2)"), "{line}");
    assert!(line.contains(lang::t().upload_waits), "{line}");
    work_ends(&mut rig);
    assert_eq!(typed(&mut rig), "'/tmp/u1/a b.png' /tmp/u2/c.txt at");
    assert!(rig.view.probe_state().context.is_none());
    assert_eq!(rig.far.borrow().sent, [(vec!["a b.png".to_owned(), "c.txt".to_owned()], 100 << 20)]);
}

#[test]
fn the_paths_go_in_brackets_when_the_program_asked() {
    let mut rig = on_box([there(&["/tmp/a"])]);
    rig.notice(Notice::Screen(screen(&["$ "], Modes { bracketed_paste: true, ..Modes::default() })));
    rig.view.send_files(files(&["a"]), Vec::new(), None);
    work_ends(&mut rig);
    assert_eq!(typed(&mut rig), "\x1b[200~/tmp/a\x1b[201~");
}

#[test]
fn files_pasted_while_others_are_copied_go_after_them() {
    let mut rig = on_box([there(&["/tmp/one"]), there(&["/tmp/two"])]);
    rig.view.send_files(files(&["one"]), Vec::new(), None);
    type_keys(&mut rig, " and ");
    rig.view.send_files(files(&["two"]), Vec::new(), None);
    type_keys(&mut rig, "!");
    assert_eq!(rig.far.borrow().sent.len(), 1, "one after the other");
    work_ends(&mut rig);
    assert_eq!(typed(&mut rig), "/tmp/one and ");
    work_ends(&mut rig);
    assert_eq!(typed(&mut rig), "/tmp/two!");
}

#[test]
fn esc_cancels_and_what_was_typed_goes_no_further_than_an_enter() {
    let mut rig = on_box([]);
    rig.view.send_files(files(&["a"]), Vec::new(), None);
    type_keys(&mut rig, "what is it");
    rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    type_keys(&mut rig, "next");
    press_key(&mut rig, Keysym::Escape);
    assert_eq!(typed(&mut rig), "what is it", "no message is sent without its file, and Esc is not typed");
    assert!(rig.view.pane().upload.is_none());
    assert!(told(&rig).contains(lang::t().upload_cancelled) && told(&rig).contains(lang::t().upload_unsent), "{}", told(&rig));
    // Its end, heard late, is of no copy any more.
    work_ends(&mut rig);
    type_keys(&mut rig, "x");
    assert_eq!(typed(&mut rig), "x");
}

#[test]
fn a_press_at_the_right_of_the_line_cancels_and_one_on_its_words_does_not() {
    let mut rig = on_box([]);
    rig.view.send_files(files(&["a"]), Vec::new(), None);
    let labels = rig.view.context_line().unwrap();
    for (label, there) in [(1, true), (2, false)] {
        let at = middle(&rig, labels[label].rect);
        left_press(&mut rig, at);
        left_release(&mut rig, at);
        assert_eq!(rig.view.pane().upload.is_some(), there);
    }
}

#[test]
fn why_files_were_not_copied_is_said_and_what_was_typed_goes_on() {
    let t = lang::t();
    let cases = [
        (Trouble::Folder("src".into()), (t.upload_folder)("src")),
        (Trouble::Large("film".into()), (t.upload_large)("film", 100)),
        (Trouble::Refused("a".into(), "No space left on device".into()), (t.upload_failed)("a", "No space left on device")),
    ];
    for (trouble, words) in cases {
        let mut rig = on_box([Err(trouble)]);
        rig.view.send_files(files(&["a"]), Vec::new(), None);
        type_keys(&mut rig, "x");
        work_ends(&mut rig);
        assert_eq!((told(&rig), typed(&mut rig)), (words, "x".into()));
    }
}

#[test]
fn a_connection_lost_ends_the_copy_and_nothing_of_it_is_typed_later() {
    let mut rig = on_box([there(&["/tmp/a"])]);
    rig.view.send_files(files(&["a"]), Vec::new(), None);
    type_keys(&mut rig, "x");
    rig.view.conn_ended(rig.view.conns.window.id());
    assert_eq!(told(&rig), format!("{} · {}", (lang::t().upload_cut)("box"), lang::t().upload_untyped));
    assert!(rig.view.pane().upload.is_none() && rig.inputs().is_empty());
}

#[test]
fn an_enter_after_files_that_failed_is_not_sent_though_later_files_came() {
    let mut rig = on_box([Err(Trouble::Refused("a".into(), "full".into())), there(&["/tmp/b"])]);
    rig.view.send_files(files(&["a"]), Vec::new(), None);
    rig.view.send_files(files(&["b"]), Vec::new(), None);
    type_keys(&mut rig, "look");
    rig.key(&Key { keysym: Keysym::Return, utf8: Some("\r".into()) });
    work_ends(&mut rig);
    work_ends(&mut rig);
    assert_eq!(typed(&mut rig), "/tmp/blook", "no message goes without its first file");
    assert!(told(&rig).contains(lang::t().upload_unsent), "{}", told(&rig));
}

#[test]
fn files_go_to_the_pane_they_are_dropped_on_and_stay_its_when_another_has_the_keys() {
    let mut rig = panes_in(on_box([there(&["/tmp/a"])]), false);
    let first = rig.view.panes.focus;
    let other = rig.beside("t", &["$ "]);
    let at = middle(&rig, rig.view.arrangement().tile(other).body);
    rig.view.send_files(files(&["a"]), Vec::new(), Some(at));
    assert_eq!(rig.view.panes.focus, other);
    rig.view.focus_pane(first);
    type_keys(&mut rig, "here");
    let end = rig.view.panes.all[&other].upload.is_some();
    assert!(end);
    assert_eq!(typed(&mut rig), "here", "another pane's typing does not wait");
    rig.view.focus_pane(other);
    work_ends(&mut rig);
    assert_eq!(typed(&mut rig), "/tmp/a");
}

#[test]
fn going_to_another_session_ends_the_copy_for_the_one_before() {
    let mut rig = on_box([there(&["/tmp/a"])]);
    rig.view.send_files(files(&["a"]), Vec::new(), None);
    rig.view.show_here("other".into());
    assert!(rig.view.pane().upload.is_none() && told(&rig) == lang::t().upload_cancelled);
}

#[test]
fn files_waiting_for_a_copy_given_up_are_given_up_with_it() {
    let mut rig = on_box([Err(Trouble::Cancelled), there(&["/tmp/two"])]);
    rig.view.send_files(files(&["one"]), Vec::new(), None);
    rig.view.send_files(files(&["two"]), Vec::new(), None);
    type_keys(&mut rig, "x");
    rig.view.show_here("other".into());
    assert!(rig.view.pane().upload.is_none(), "none goes on to the session shown next");
    assert_eq!((typed(&mut rig).as_str(), rig.far.borrow().sent.len()), ("x", 1));
}

#[test]
fn far_too_much_typed_while_files_are_copied_is_refused_aloud() {
    let mut rig = on_box([there(&["/tmp/a"])]);
    rig.view.send_files(files(&["a"]), Vec::new(), None);
    rig.view.paste("x".repeat(2 << 20));
    assert_eq!(told(&rig), lang::t().upload_full);
    work_ends(&mut rig);
    assert_eq!(typed(&mut rig), "/tmp/a");
}

#[test]
fn files_are_not_taken_where_no_session_has_the_keys_and_on_this_machine_they_are_not_copied() {
    let mut rig = on_box([]);
    rig.view.open_palette();
    rig.view.send_files(files(&["a"]), Vec::new(), None);
    assert!(rig.far.borrow().sent.is_empty());
    assert_eq!(told(&rig), lang::t().upload_nowhere);
    let mut here = Rig::new(Start::New(None));
    here.attached(&["$ "], Modes::default());
    here.view.send_files(files(&["a"]), Vec::new(), None);
    assert!(here.far.borrow().sent.is_empty());
}

#[test]
fn a_path_is_quoted_for_the_shell_of_the_machine_it_is_on() {
    use subline_terminal_proto::remote::upload::quoted;
    assert_eq!(quoted("/tmp/it's"), "'/tmp/it'\\''s'");
    assert_eq!(quoted("C:\\it's"), "'C:\\it''s'");
}
