//! The input method: where the cursor is, and what is composed as the keys move.

use super::*;

#[test]
fn a_frame_tells_the_input_method_where_the_cursor_is_once() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    let mut atlas = scene::Atlas::default();
    let frame = rig.view.frame(&mut atlas, &mut Nowhere);
    assert!(!frame.panes[0].vertices.is_empty());
    assert!(!rig.view.dirty());
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::ImeCursor(_))));
    rig.view.frame(&mut atlas, &mut Nowhere);
    assert!(!rig.view.effects().iter().any(|e| matches!(e, Effect::ImeCursor(_))), "told once while it stays");
}

#[test]
fn what_is_composed_goes_to_the_pane_it_was_typed_in_before_the_keys_move() {
    let mut rig = panes_rig(false);
    let other = rig.beside("t", &["$ "]);
    rig.view.ime.preedit = "한".into();
    rig.view.focus_pane(other);
    assert_eq!(rig.requests_on(1), [Request::Input("한".as_bytes().to_vec())]);
    assert!(rig.view.ime.preedit.is_empty());
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::DiscardComposing)));
}
