//! `push`: a message of a program's own, sent with the command of the settings.

use std::os::unix::fs::PermissionsExt;

use crate::helpers::{Cli, start};

#[test]
fn push_sends_with_the_command_of_the_settings_and_says_when_there_is_none() {
    let daemon = start("push");
    let why = daemon.run(&["push", "hello"]).unwrap_err();
    assert!(why.contains("push.command"), "{why}");
    let send = daemon.dir.join("send");
    std::fs::write(&send, "#!/bin/sh\nprintf '%s\\n' \"$1|$2\" >> \"$(dirname \"$0\")/pushed\"\n").unwrap();
    std::fs::set_permissions(&send, PermissionsExt::from_mode(0o755)).unwrap();
    let settings = daemon.dir.join("subline-terminal");
    std::fs::create_dir_all(&settings).unwrap();
    std::fs::write(settings.join("config.toml"), format!("[push]\ncommand = [{:?}, \"{{title}}\", \"{{text}}\"]\n", send.display().to_string())).unwrap();
    assert_eq!(daemon.run(&["push", "--title", "Build", "it", "passed"]).unwrap().trim(), "sent");
    daemon.run(&["push", "--test"]).unwrap();
    let said = std::fs::read_to_string(daemon.dir.join("pushed")).unwrap();
    assert_eq!(said, "Build|it passed\nsubline-terminal|A test message: push.command works\n");
    std::fs::write(&send, "#!/bin/sh\necho refused >&2; exit 1\n").unwrap();
    assert!(daemon.run(&["push", "again"]).unwrap_err().contains("refused"));
}

#[test]
fn push_with_no_daemon_running_starts_one() {
    let daemon = start("push-starts");
    let (program, started) = (daemon.dir.join("terminald"), daemon.dir.join("started"));
    std::fs::write(&program, format!("#!/bin/sh\n: > '{}'\n", started.display())).unwrap();
    std::fs::set_permissions(&program, PermissionsExt::from_mode(0o755)).unwrap();
    let mut push = daemon.cli(&["push", "--test"]);
    push.env("SUBLINE_TERMINAL_SOCKET", daemon.dir.join("nowhere")).env("SUBLINE_TERMINALD", &program);
    assert!(!push.output().unwrap().status.success(), "what was started is no daemon");
    assert!(started.exists());
}

#[test]
fn push_without_a_text_is_a_wrong_use() {
    let daemon = start("push-usage");
    for words in [&["push"][..], &["push", "--title", "T"], &["push", "--test", "text"], &["push", "--titel", "x"]] {
        assert_eq!(daemon.ended(words).1, Some(2), "{words:?}");
    }
}
