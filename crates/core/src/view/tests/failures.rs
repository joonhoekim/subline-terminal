//! What could not be done is said on the window's line, not only in the log.

use super::*;

/// What the window's line says as an alarm.
fn alarm(rig: &Rig) -> Option<&str> {
    rig.view.shared.told.as_ref().filter(|t| t.tone == Tone::Alarm).map(|t| t.words.as_str())
}

#[test]
fn a_setting_the_window_could_not_write_is_said_on_its_line() {
    let mut rig = beside_sidebar(&[]);
    std::fs::write(config::path(), "[window\n").unwrap();
    rig.view.edge_done();
    let said = alarm(&rig).expect("said");
    assert!(said.starts_with("sessions.sidebar_width") && said.contains(&config::path().display().to_string()), "{said}");

    std::fs::write(config::path(), "").unwrap();
    rig.view.shared.told = None;
    rig.view.edge_done();
    assert_eq!(alarm(&rig), None, "written, nothing to say");
}

#[test]
fn the_first_splits_hint_that_could_not_be_written_down_is_said_instead_of_it() {
    let mut rig = panes_rig(true);
    let file = config::path().with_file_name("not-a-folder");
    std::fs::write(&file, "").unwrap();
    rig.view.state_file = file.join("state.toml");
    split_by_key(&mut rig, "b");
    let said = alarm(&rig).expect("said");
    assert!(said.contains("state.toml"), "{said}");
}

#[test]
fn what_the_settings_file_has_wrong_when_it_is_read_again_is_said_on_the_windows_line() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    assert_eq!(alarm(&rig), None);
    std::fs::write(config::path(), "no-such-setting = 1\n").unwrap();
    rig.view.reload();
    let said = alarm(&rig).expect("said");
    assert!(said.starts_with("config.toml: ") && said.contains("no-such-setting"), "{said}");
}
