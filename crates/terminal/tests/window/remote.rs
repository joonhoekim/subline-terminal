//! A window on another machine. A daemon of the test's own stands for the machine, and an `ssh`
//! that runs the command it is given there, until it is cut.

use std::{path::PathBuf, process::Child};

use super::rig::{Rig, Win, key, wait};

/// The stand-in for ssh. In the rig's folder, `cut` ends every connection and refuses new ones,
/// `ask` has it ask for the password `geheim`, and `stale` stands for a shared connection that
/// is up and does not answer; while `hold` is there no file is received. Each run is written
/// down in `ssh.log`.
const SSH: &str = r#"#!/bin/bash
r=$XDG_RUNTIME_DIR batch= control= exit=
while [ $# -gt 0 ]; do case $1 in
    -o) case $2 in BatchMode=yes) batch=1;; ControlPath=*) control=${2#ControlPath=};; esac; shift 2;;
    -O) exit=1; shift 2;;
    --) shift; break;;
    *) break;;
esac; done
shift
control=${control//\"/}
[ -n "$exit" ] && { echo "exit" >> "$r/ssh.log"; exit 0; }
echo "${batch:+batch }$*" >> "$r/ssh.log"
[ -e "$r/stale" ] && [ -e "$control" ] && exec sleep 60
[ -e "$r/cut" ] && { echo "ssh: connect to host box port 22: No route to host" >&2; exit 255; }
if [ -e "$r/ask" ]; then
    [ -n "$batch" ] && { echo "me@box: Permission denied (publickey,password)." >&2; exit 255; }
    for i in 1 2 3; do
        [ "$("$SSH_ASKPASS" "me@box's password: ")" = geheim ] && { rm "$r/ask"; break; }
        echo "Permission denied, please try again." >&2
    done
    [ -e "$r/ask" ] && { echo "me@box: Permission denied (publickey,password)." >&2; exit 255; }
fi
case $* in *--receive) while [ -e "$r/hold" ]; do sleep 0.05; done;; esac
unset SUBLINE_TERMINAL_REMOTE
export SUBLINE_TERMINAL_SOCKET=$r/there/sock TMPDIR=$r/there/tmp
exec 3<&0
bash -c "$*" <&3 &
child=$!
exec 3<&-
while kill -0 $child 2>/dev/null; do
    [ -e "$r/cut" ] && { kill $child; exit 255; }
    sleep 0.05
done
wait $child
"#;

struct Far {
    rig: Rig,
    win: Win,
    daemon: Child,
}

impl Far {
    /// A window on `box`'s session `s`, at its prompt, on a display of `size`.
    fn open(name: &str, size: (u32, u32), settings: &str) -> Option<Self> {
        let mut rig = Rig::start_with(name, size, 1.0)?;
        rig.configure(&format!("window.topbar = true\n{settings}"));
        std::fs::create_dir_all(rig.dir.join("there/tmp")).unwrap();
        let ssh = rig.dir.join("bin/ssh");
        std::fs::write(&ssh, SSH).unwrap();
        std::fs::set_permissions(&ssh, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let daemon = Self::daemon(&rig);
        let win = rig.open(&["remote", "box", "new", "s"]);
        win.until("the prompt", Win::at_prompt);
        Some(Self { rig, win, daemon })
    }

    /// The machine's daemon.
    fn daemon(rig: &Rig) -> Child {
        let socket = rig.dir.join("there/sock");
        let child = rig.command(rig.dir.join("bin/subline-terminald")).env("SUBLINE_TERMINAL_SOCKET", &socket).spawn().unwrap();
        wait("the machine's daemon", || std::os::unix::net::UnixStream::connect(&socket).ok());
        child
    }

    fn file(&self, name: &str) -> PathBuf {
        self.rig.dir.join(name)
    }

    fn cut(&self) {
        std::fs::write(self.file("cut"), "").unwrap();
    }

    fn mend(&self) {
        std::fs::remove_file(self.file("cut")).unwrap();
    }

    /// Waits for the window's line to have `words`.
    fn says(&self, words: &str) {
        self.win.until(words, |s| s["context"][0].as_str().is_some_and(|w| w.contains(words)));
    }

    fn enter(&self) {
        self.rig.chord(&[key::ENTER]);
    }
}

impl Drop for Far {
    fn drop(&mut self) {
        // No window comes back to start another daemon there.
        let _ = std::fs::write(self.file("cut"), "");
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

#[test]
fn a_window_on_another_machine_outlives_the_loss_of_its_connection() {
    let Some(far) = Far::open("away", (1200, 800), "") else { return };
    far.rig.type_text("seq 100; echo before\n");
    far.win.until("the echo", |s| Win::has_line(s, "before"));
    far.cut();
    far.says("뒤에 다시 시도");
    far.rig.shot("lost");
    let s = far.win.state().unwrap();
    assert!(Win::has_line(&s, "before"), "the last screen stays");
    far.rig.point(Win::cell(&s, 5, 5));
    far.rig.wheel(-200.0);
    far.win.until("the wheel to come to rest", |s| s["scrolling"] == false);
    far.rig.shot("lost-scrolled");
    far.rig.type_text("lost");
    far.says("보내지 않음");
    far.rig.shot("lost-typed");
    far.mend();
    far.enter();
    far.win.until("the line gone", |s| s["context"].is_null());
    far.rig.type_text("echo after\n");
    let s = far.win.until("the session again", |s| Win::has_line(s, "after"));
    assert!(Win::has_line(&s, "$ echo after"), "what was typed meanwhile is not there: {:?}", Win::lines(&s));
}

#[test]
fn a_shared_connection_that_does_not_answer_is_replaced() {
    let Some(far) = Far::open("stale", (1200, 800), "") else { return };
    let control = far.file("remote/box/ssh");
    std::fs::write(far.file("stale"), "").unwrap();
    std::fs::write(&control, "").unwrap();
    far.cut();
    far.win.until("lost", |s| !s["context"].is_null());
    far.mend();
    // It has 8 seconds to answer.
    far.win.until("attached again", |s| s["context"].is_null());
    assert!(!control.exists());
    let log = std::fs::read_to_string(far.file("ssh.log")).unwrap();
    assert!(log.lines().any(|l| l == "exit"), "the one that did not answer is ended: {log}");
}

#[test]
fn an_ssh_that_wants_a_password_waits_for_the_user() {
    let Some(far) = Far::open("ask", (640, 360), "") else { return };
    std::fs::write(far.file("ask"), "").unwrap();
    far.cut();
    far.win.until("lost", |s| !s["context"].is_null());
    far.mend();
    far.says("비밀번호");
    far.rig.shot("lost-asks");
    let log = std::fs::read_to_string(far.file("ssh.log")).unwrap();
    assert!(log.lines().filter(|l| l.ends_with("--check")).all(|l| l.starts_with("batch ")), "nothing is asked: {log}");
    far.enter();
    far.says("box › ");
    far.rig.type_text("wrong");
    far.says("box › •••••▏");
    far.enter();
    far.says("box › ▏");
    far.rig.shot("asked-again");
    far.rig.type_text("geheim");
    far.says("box › ••••••▏");
    far.rig.shot("asked");
    far.enter();
    far.win.until("attached again", |s| s["context"].is_null());
    assert!(!far.file("ask").exists(), "ssh asked once the user wanted it to");
    let said = std::fs::read_to_string(far.file("ssh.log")).unwrap();
    assert!(!said.contains("geheim"));
    assert!(!Win::lines(&far.win.state().unwrap()).concat().contains("geheim"), "none of it went to the session");
}

#[test]
fn a_daemon_started_anew_is_told_and_the_window_goes_on() {
    let Some(mut far) = Far::open("anew", (1200, 800), "") else { return };
    far.cut();
    far.says("뒤에 다시 시도");
    far.daemon.kill().unwrap();
    far.daemon.wait().unwrap();
    let _ = std::fs::remove_file(far.file("there/sock"));
    far.daemon = Far::daemon(&far.rig);
    far.mend();
    far.enter();
    far.says("끝난 세션: s");
    far.rig.shot("lost-anew");
    far.win.until("a session", Win::at_prompt);
}

/// `names` put on the clipboard as files a file manager copied, made in the rig's folder.
fn copy_files(far: &Far, files: &[(&str, &[u8])]) -> bool {
    let list: String = files
        .iter()
        .map(|(name, bytes)| {
            let path = far.file(name);
            std::fs::write(&path, bytes).unwrap();
            format!("file://{}\r\n", path.display().to_string().replace(' ', "%20"))
        })
        .collect();
    far.rig.copy_board_as("text/uri-list", &list)
}

#[test]
fn files_pasted_are_copied_to_the_machine_and_their_paths_typed() {
    use std::os::unix::fs::PermissionsExt;
    let Some(far) = Far::open("files", (1200, 800), "") else { return };
    // More than a pipe holds, and not text.
    let large: Vec<u8> = (0..3_000_000u32).map(|i| (i * 7) as u8).collect();
    std::fs::write(far.file("hold"), "").unwrap();
    if !copy_files(&far, &[("large one.bin", &large), ("two.txt", b"second")]) {
        eprintln!("skipped: no wl-copy");
        return;
    }
    far.rig.type_text("ls -l ");
    far.rig.chord(&[key::CTRL, key::SHIFT, key::V]);
    far.says("large one.bin");
    far.rig.type_text(" # end\n");
    far.says("친 것은 기다린다");
    far.rig.shot("upload");
    std::fs::remove_file(far.file("hold")).unwrap();
    let s = far.win.until("both listed", |s| Win::lines(s).iter().any(|l| l.contains("3000000")) && Win::at_prompt(s));
    let typed = Win::lines(&s).concat();
    assert!(typed.find("large one.bin") < typed.find("two.txt") && typed.contains("# end"), "{typed}");
    far.rig.shot("uploaded");

    let mut received: Vec<PathBuf> = std::fs::read_dir(far.file("there/tmp")).unwrap().map(|e| e.unwrap().path()).collect();
    received.sort();
    assert_eq!(received.len(), 2, "{received:?}");
    assert_eq!(std::fs::read(received[0].join("large one.bin")).unwrap(), large);
    assert_eq!(std::fs::read(received[1].join("two.txt")).unwrap(), b"second");
    assert_eq!(received[0].metadata().unwrap().permissions().mode() & 0o777, 0o700);
}

#[test]
fn a_copy_cancelled_leaves_nothing_there_and_a_folder_is_refused() {
    let Some(far) = Far::open("cancel", (640, 360), "") else { return };
    std::fs::write(far.file("hold"), "").unwrap();
    if !copy_files(&far, &[("a rather long name for a small window, and then some more of it.txt", &[0; 500_000])]) {
        eprintln!("skipped: no wl-copy");
        return;
    }
    far.rig.chord(&[key::CTRL, key::SHIFT, key::V]);
    far.says("%");
    far.rig.shot("upload-small");
    far.rig.chord(&[key::ESC]);
    far.says("취소했다");
    std::fs::remove_file(far.file("hold")).unwrap();
    std::fs::create_dir(far.file("folder")).unwrap();
    assert!(far.rig.copy_board_as("text/uri-list", &format!("file://{}\r\n", far.file("folder").display())));
    far.rig.chord(&[key::CTRL, key::SHIFT, key::V]);
    far.says("폴더다");
    assert_eq!(std::fs::read_dir(far.file("there/tmp")).unwrap().count(), 0);
}
