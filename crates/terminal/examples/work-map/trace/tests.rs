//! Intervals use observation time, including on a tree change without a status change.
use super::*;

fn member(id: u64, parent: Option<u64>) -> Node {
    Node {
        id: SessionId(id),
        parent: parent.map(SessionId),
        name: format!("node-{id}"),
        state: Some((Activity::Busy, true)),
        quiet_after: None,
        holders: vec![],
    }
}

#[test]
fn only_overlapping_reported_members_count_and_a_simultaneous_handoff_is_not_a_peak() {
    let mut trace = Trace::new(SessionId(1));
    let mut team = [member(1, None), member(2, Some(1)), member(3, Some(1)), member(4, Some(3))];
    team[2].state = Some((Activity::Busy, false));
    team[3].state = Some((Activity::Waiting, false));
    trace.update(0, &team);
    team[2].state = Some((Activity::Busy, true));
    trace.update(5, &team);
    team[1].state = None;
    team[3].state = Some((Activity::Busy, true));
    trace.update(10, &team);
    let report = trace.report(20);
    assert_eq!(report["peak"], 2);
    assert_eq!(report["parallel"], 15);
    assert_eq!(report["lanes"][2]["busy"], 15);
    assert_eq!(report["lanes"][3]["waiting"], 0);
}

#[test]
fn a_reparented_member_has_a_gap_and_does_not_expose_outside_sessions() {
    let mut t = Trace::new(SessionId(3));
    let mut team = [member(1, Some(2)), member(2, Some(3)), member(3, Some(9)), member(9, None)];
    t.update(0, &team);
    t.passed(1, SessionId(1), SessionId(2), MessageKind::Read);
    team[1].parent = Some(SessionId(9));
    t.update(4, &team);
    t.passed(5, SessionId(3), SessionId(1), MessageKind::Typed);
    team[0].name = "renamed".into();
    team[0].parent = Some(SessionId(3));
    t.update(9, &team);
    t.passed(11, SessionId(3), SessionId(1), MessageKind::Typed);
    let data = t.report(14);
    assert_eq!(data["lanes"].as_array().unwrap().len(), 3);
    let lane = &data["lanes"][2];
    assert_eq!(lane["name"], "renamed");
    assert_eq!(lane["busy"], 9);
    assert_eq!(lane["spans"][0]["parent"], 1);
    assert_eq!(lane["spans"][1]["parent"], 0);
    assert_eq!(data["messages"], json!([{"at":1,"from":2,"to":1,"kind":"read"},{"at":11,"from":0,"to":2,"kind":"typed"}]));
}

#[test]
fn waiting_is_not_a_lock_and_several_locks_do_not_double_count_time() {
    let mut t = Trace::new(SessionId(1));
    let mut team = [member(1, None), member(2, Some(1))];
    team[1].state = Some((Activity::Waiting, true));
    t.update(0, &team);
    team[1].holders = vec![Some(SessionId(1)), None, Some(SessionId(7)), Some(SessionId(1))];
    t.update(4, &team);
    t.update(5, &team);
    let data = t.report(10);
    let lane = &data["lanes"][1];
    assert_eq!(lane["waiting"], 10);
    assert_eq!(lane["locked"], 6);
    assert_eq!(lane["spans"][1]["holders"], json!([null, 0]));
}

#[test]
fn a_session_name_is_data_even_if_it_contains_html() {
    let mut t = Trace::new(SessionId(1));
    let mut root = member(1, None);
    root.name = "</script><b>untrusted</b>".into();
    t.update(0, &[root]);
    let page = t.html(20, false);
    assert!(!page.contains("</script><b>"));
    assert!(page.contains(r"\u003c/script>\u003cb>untrusted"));
}

#[test]
fn demo_has_three_busy_members_and_two_different_kinds_of_wait() {
    let report = demo().report(60_000);
    assert_eq!(report["peak"], 3);
    assert_eq!(report["parallel"], 36_000);
    assert_eq!(report["lanes"][3]["locked"], 12_000);
    assert_eq!(report["lanes"][3]["busyLocked"], 3_000);
    assert_eq!(report["lanes"][1]["waiting"], 9_000);
}
