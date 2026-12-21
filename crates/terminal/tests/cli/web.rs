//! A captured web question has one answer, without any escape sequences on stdout.
use std::{
    fs,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use subline_terminal_proto as proto;

fn cli(dir: &std::path::Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_subline-terminal"));
    cmd.env("SUBLINE_TERMINAL_SOCKET", dir.join("sock")).env(proto::env::ID_VAR, "21").env_remove(proto::remote::VAR).current_dir(dir).args(["web"]);
    cmd
}

#[test]
fn link_only_preserves_the_document_without_escaping_the_session() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::write(dir.join("page.html"), "<p>content").unwrap();
    let output = cli(dir).args(["--link", "page.html"]).output().unwrap();
    assert!(output.status.success());
    let key = proto::web_key(std::str::from_utf8(&output.stdout).unwrap().trim()).unwrap();
    assert_eq!(fs::read(dir.join("web").join(key)).unwrap(), b"<p>content");
}

#[test]
fn live_pages_cannot_wait_for_an_answer() {
    let temp = tempfile::tempdir().unwrap();
    for args in [&["--wait", "https://example.org"][..], &["--timeout", "12", "-"], &["--wait", "--timeout", "0", "-"]] {
        let result = cli(temp.path()).args(args).output().unwrap();
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
    }
}

#[test]
fn the_captured_command_returns_just_the_answer_and_retires_its_button() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::write(dir.join("page.html"), "<p>choose").unwrap();
    for action in ["submit", "cancel"] {
        let mut child = cli(dir).args(["--wait", "--timeout", "8", "page.html"]).stderr(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let marker = dir.join("web/wait-21");
        let start = Instant::now();
        let key = loop {
            if let Ok(link) = fs::read_to_string(&marker)
                && let Some(name) = proto::web_key(&link)
            {
                break dir.join("web").join(name);
            }
            assert!(child.try_wait().unwrap().is_none() && start.elapsed() < Duration::from_secs(6));
            std::thread::sleep(Duration::from_millis(10));
        };
        let data = r#"{"mode":"wide"}"#;
        let reply = if action == "submit" { data } else { "" };
        let mut answer = tempfile::NamedTempFile::new_in(dir).unwrap();
        std::io::Write::write_all(&mut answer, reply.as_bytes()).unwrap();
        answer.persist_noclobber(key.with_extension("answer")).unwrap();
        let result = child.wait_with_output().unwrap();
        assert_eq!(result.status.success(), action == "submit");
        assert_eq!(result.stdout, if action == "submit" { format!("{data}\n").into_bytes() } else { vec![] });
        assert!(!key.exists() && !marker.exists() && !key.with_extension("answer").exists());
    }
}
