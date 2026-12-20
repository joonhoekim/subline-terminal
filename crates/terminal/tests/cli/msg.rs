//! Handover between independent CLI processes, with no daemon or shared reader cursor.

use crate::helpers::{finish, said, terminal, text};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Child, Stdio},
};
use subline_terminal_testkit::{Scratch, output};

fn board() -> Scratch {
    let dir = Scratch::new("msg");
    said(terminal().current_dir(&*dir).args(["msg", "init", "notes"])).unwrap();
    dir
}

fn writer(dir: &Path, id: u64, topic: &str, body: &str) -> Child {
    let file = dir.join(format!("input-{id}"));
    fs::write(&file, body).unwrap();
    terminal()
        .current_dir(dir)
        .env("SUBLINE_TERMINAL_ID", id.to_string())
        .args(["msg", "post", "notes", topic])
        .stdin(fs::File::open(file).unwrap())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn read(dir: &Path, options: &[&str]) -> Vec<Value> {
    let lines = said(terminal().current_dir(dir).args(["msg", "read", "notes"]).args(options)).unwrap();
    lines.lines().map(|s| serde_json::from_str(s).unwrap()).collect()
}

#[test]
fn readers_keep_their_own_place_in_the_same_board() {
    let dir = board();
    for (id, topic, body) in [(1, "test", "test 1"), (2, "build", "build"), (3, "test", "한글\nsecond line\n")] {
        let out = finish(writer(&dir, id + 10, topic, body));
        assert!(out.status.success(), "{}", text(&out.stderr));
        assert_eq!(text(&out.stdout), format!("{id}\n"));
    }
    let notes = read(&dir, &["--after", "1", "--topic", "test"]);
    assert_eq!(notes, [json!({"id":3,"key":null,"session":13,"topic":"test","text":"한글\nsecond line\n"})]);
    assert!(read(&dir, &["--after", "3"]).is_empty());
    assert_eq!(read(&dir, &[]).len(), 3);
}

#[test]
fn concurrent_posts_each_publish_a_whole_record_with_a_different_number() {
    let dir = board();
    let writers: Vec<_> = (1..=8).map(|id| writer(&dir, id, "test", &format!("result {id}"))).collect();
    let mut records = Vec::new();
    for (i, child) in writers.into_iter().enumerate() {
        let out = finish(child);
        assert!(out.status.success(), "{}", text(&out.stderr));
        let id = text(&out.stdout).trim().parse::<u64>().unwrap();
        records.push(json!({"id":id,"key":null,"session":i+1,"topic":"test","text":format!("result {}",i+1)}));
    }
    records.sort_by_key(|r| r["id"].as_u64());
    assert_eq!(read(&dir, &[]), records);
}

#[test]
fn an_interrupted_post_does_not_publish_or_reserve_an_id() {
    let dir = board();
    fs::write(dir.join("notes/.pending"), "{\"text\":").unwrap();
    assert!(read(&dir, &[]).is_empty());
    assert_eq!(text(&finish(writer(&dir, 1, "check", "ready")).stdout), "1\n");
    assert_eq!(read(&dir, &[])[0]["text"], "ready");
}

#[test]
fn a_bad_topic_or_body_does_not_consume_a_slot() {
    let dir = board();
    for (topic, body) in [("two words", "a"), ("test", " \n"), ("test", &"a".repeat(16385)[..])] {
        assert!(!finish(writer(&dir, 1, topic, body)).status.success());
    }
    assert!(read(&dir, &[]).is_empty());
}

#[test]
fn a_board_must_be_new_and_readers_do_not_make_one_on_a_typo() {
    let dir = board();
    for (op, name) in [("init", "notes"), ("read", "other"), ("read", ".")] {
        let out = output(terminal().current_dir(&*dir).args(["msg", op, name]));
        assert!(!out.status.success());
    }
    assert!(!dir.join("other").exists());
}

#[cfg(unix)]
#[test]
fn a_link_is_not_a_message() {
    let dir = board();
    assert!(finish(writer(&dir, 1, "test", "no")).status.success());
    std::os::unix::fs::symlink("1.json", dir.join("notes/2.json")).unwrap();
    let out = output(terminal().current_dir(&*dir).args(["msg", "read", "notes"]));
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
}

#[test]
fn concurrent_retries_share_one_receipt_only_for_the_same_note() {
    let dir = board();
    let input = dir.join("body");
    fs::write(&input, "checked").unwrap();
    let post = |topic: &str| {
        terminal()
            .current_dir(&*dir)
            .env_remove("SUBLINE_TERMINAL_ID")
            .args(["msg", "post", "notes", topic, "--key", "parser-2.check"])
            .stdin(fs::File::open(&input).unwrap())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let children = [post("review"), post("review"), post("review")];
    for child in children {
        let out = finish(child);
        assert!(out.status.success(), "{}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "1\n");
    }
    assert!(!finish(post("other")).status.success());
    fs::write(&input, "checked\n").unwrap();
    assert!(!finish(post("review")).status.success());
    assert_eq!(read(&dir, &[]), [json!({"id":1,"key":"parser-2.check","topic":"review","session":null,"text":"checked"})]);
}

#[cfg(unix)]
#[test]
fn directory_and_files_are_private_even_with_a_shared_parent() {
    use std::os::unix::fs::PermissionsExt;
    let dir = board();
    assert!(finish(writer(&dir, 1, "test", "kept")).status.success());
    for name in ["notes", "notes/subline-terminal-msg-v1.txt", "notes/1.json"] {
        assert_eq!(fs::metadata(dir.join(name)).unwrap().permissions().mode() & 0o077, 0);
    }
}

#[test]
fn missing_or_damaged_records_do_not_look_like_an_empty_board() {
    let dir = board();
    let r = dir.join("notes/1.json");
    assert!(finish(writer(&dir, 1, "test", "result")).status.success());
    assert!(finish(writer(&dir, 2, "test", "newer")).status.success());
    fs::write(&r, "{").unwrap();
    let check = || {
        let out = output(terminal().current_dir(&*dir).args(["msg", "read", "notes"]));
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    };
    check();
    fs::remove_file(r).unwrap();
    check();
    assert!(!finish(writer(&dir, 3, "test", "other")).status.success());
}

#[test]
fn an_invalid_cursor_is_not_silently_reset() {
    let dir = board();
    for (after, code) in [("later", 2), ("1", 1)] {
        let out = output(terminal().current_dir(&*dir).args(["msg", "read", "notes", "--after", after]));
        assert_eq!(out.status.code(), Some(code));
    }
}

#[test]
fn the_empty_board_identifies_its_reader_even_without_a_skill() {
    let dir = board();
    let guide = fs::read_to_string(dir.join("notes/subline-terminal-msg-v1.txt")).unwrap();
    assert!(guide.contains("subline-terminal msg read DIR"));
    assert!(guide.contains("subline-terminal help msg"));
    assert!(read(&dir, &[]).is_empty());
}
