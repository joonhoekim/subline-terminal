//! The shell integration taken along to another computer: `ssh` wrapped in a session's shell,
//! and `shell-integration ssh`, what it runs there.

use subline_terminal_testkit::{bash, daemon::Daemon, has_bash, output};

use crate::helpers::{Cli, program, said, settings, start, text};

/// A bash session `s` where `ssh` is a stand-in that says what it was given; one host's settings
/// have a RemoteCommand.
fn with_ssh(daemon: &Daemon) {
    let bin = daemon.dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let fake = "#!/bin/sh\ncase \"$*\" in *-G*) case \"$*\" in *tmuxhost*) echo 'remotecommand tmux';; esac; exit 0;; esac\nfor a in \"$@\"; do case $a in command\\ -v*) echo '<there>';; *) echo \"<$a>\";; esac; done\n";
    program(&bin.join("ssh"), fake);
    // A login bash's own files put the system's folders first: the one with this ssh goes before them after.
    for rc in [".bashrc", ".bash_profile"] {
        std::fs::write(daemon.dir.join(rc), format!("PS1='$ '\nPATH='{}':$PATH\n", bin.display())).unwrap();
    }
    let mut new = daemon.cli(&["new", "-d", "s"]);
    new.env("SHELL", bash()).env("HOME", &daemon.dir).env("SUBLINE_TERMINAL_BIN", env!("CARGO_BIN_EXE_subline-terminal"));
    said(&mut new).unwrap();
}

/// As [`with_ssh`], the settings asking for the integration to go along.
fn taken_along(daemon: &Daemon) {
    std::fs::write(settings(daemon), "[shell_integration]\nssh = true\n").unwrap();
    with_ssh(daemon);
}

/// The lines the stand-in wrote for `line`. bash on macOS now and then writes one of its own
/// between them (`child setpgid … Operation not permitted`, when it and the child it starts
/// both set the child's group).
fn ssh(daemon: &Daemon, line: &str) -> String {
    text(&output(&mut daemon.cli(&["exec", "s", "--", line])).stdout).lines().filter(|l| l.starts_with('<')).collect()
}

#[test]
fn a_plain_ssh_asks_for_a_bash_with_the_integration_there_when_the_settings_ask() {
    if !has_bash() {
        return;
    }
    let daemon = start("ssh");
    taken_along(&daemon);
    assert_eq!(ssh(&daemon, "ssh host"), "<-t><host><there>");
    assert_eq!(ssh(&daemon, "ssh -p 2222 -i key me@host"), "<-t><-p><2222><-i><key><me@host><there>", "options with what they take");
}

#[test]
fn an_ssh_that_is_not_for_a_shell_is_left_as_it_was_typed() {
    if !has_bash() {
        return;
    }
    let daemon = start("ssh-other");
    taken_along(&daemon);
    assert_eq!(ssh(&daemon, "ssh host uptime"), "<host><uptime>", "a command is the user's");
    assert_eq!(ssh(&daemon, "ssh -N -L 8080:localhost:80 host"), "<-N><-L><8080:localhost:80><host>", "a forward alone");
    assert_eq!(ssh(&daemon, "ssh -T host"), "<-T><host>");
    assert_eq!(ssh(&daemon, "ssh tmuxhost"), "<tmuxhost>", "a RemoteCommand of the settings is kept");
    assert_eq!(ssh(&daemon, "ssh host < /dev/null"), "<host>", "not at a terminal");
    assert_eq!(ssh(&daemon, "ssh -V"), "<-V>");
}

#[test]
fn ssh_is_not_wrapped_without_the_setting() {
    if !has_bash() {
        return;
    }
    let daemon = start("ssh-plain");
    with_ssh(&daemon);
    assert_eq!(ssh(&daemon, "ssh host"), "<host>");
}

#[test]
fn shell_integration_ssh_prints_a_line_that_falls_back_to_the_shell_there() {
    let daemon = start("ssh-line");
    let there = daemon.run(&["shell-integration", "ssh"]).unwrap();
    assert!(there.starts_with("command -v bash") && there.contains("bash --rcfile <(echo ") && there.ends_with("exec \"${SHELL:-sh}\" -l"), "{there}");
}
