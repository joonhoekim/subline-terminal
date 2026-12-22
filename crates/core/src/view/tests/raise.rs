//! A click on a session's notification.

use super::*;

/// The desktop's token the window was asked to come to the front with.
fn activated(rig: &mut Rig) -> Option<Option<String>> {
    rig.view.effects().into_iter().find_map(|e| if let Effect::Activate(token) = e { Some(token) } else { None })
}

fn listed(rig: &mut Rig) {
    let sessions = ["s", "t", "away"].iter().zip(1..).map(|(name, id)| proto::SessionInfo { id: SessionId(id), ..info(name) }).collect();
    rig.window(Notice::Sessions(sessions));
}

#[test]
fn a_notification_clicked_goes_to_the_pane_of_its_session() {
    let mut rig = Rig::sided(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    let t = rig.beside("t", &["$ "]);
    listed(&mut rig);
    assert_ne!(rig.view.panes.focus, t);
    rig.view.focus(false);
    let conn = rig.view.panes.all[&t].conn.id();
    rig.drain();
    rig.view.notice(conn, Notice::Bell);
    let session = rig.view.effects().into_iter().find_map(|e| if let Effect::Notify { session, .. } = e { session } else { None });
    assert_eq!(session, Some((SessionId(2), "t".into())));
    rig.view.notification_clicked(Some((SessionId(2), "t".into())), Some("leave".into()));
    assert_eq!((rig.view.panes.focus, activated(&mut rig)), (t, Some(Some("leave".into()))));
}

#[test]
fn a_notification_clicked_of_a_session_shown_elsewhere_is_asked_of_the_daemon() {
    let mut rig = Rig::sided(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    listed(&mut rig);
    rig.drain();
    rig.view.notification_clicked(Some((SessionId(3), "away".into())), Some("leave".into()));
    assert!(activated(&mut rig).is_none());
    assert_eq!(rig.requests_on(0), [Request::Raise { id: SessionId(3), token: Some("leave".into()) }]);
    rig.window(Notice::Unshown { name: "away".into(), token: Some("leave".into()) });
    let opened = rig.view.effects().into_iter().find_map(|e| if let Effect::NewWindow { args, token, .. } = e { Some((args, token)) } else { None });
    assert_eq!(opened, Some((vec!["attach".into(), "away".into()], Some("leave".into()))));
    rig.view.notification_clicked(Some((SessionId(77), "gone".into())), None);
    assert_eq!(activated(&mut rig), Some(None), "of a session gone, the window it came from");
    rig.view.notification_clicked(Some((SessionId(3), "gone".into())), None);
    assert_eq!(activated(&mut rig), Some(None), "its number is another's, of a daemon started since");
    assert!(rig.requests_on(0).is_empty());
}

#[test]
fn a_pane_told_to_come_up_takes_the_keys() {
    let mut rig = Rig::sided(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    let t = rig.beside("t", &["$ "]);
    let conn = rig.view.panes.all[&t].conn.id();
    rig.view.notice(conn, Notice::Raise { token: None });
    assert_eq!((rig.view.panes.focus, activated(&mut rig)), (t, Some(None)));
}
