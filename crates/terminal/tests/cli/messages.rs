//! What passes between two sessions: the windows that show them are told what a program in one
//! sends to the other and reads of it with the commands.

use subline_terminal_proto::{MessageKind, Notice};
use subline_terminal_testkit::{
    daemon::{Client, Daemon},
    has_bash, output, poll,
};

use crate::helpers::{Cli, Tmux, id, start, window_on};

/// Sessions `lead` and `w`, and a window on each.
struct Two {
    daemon: Daemon,
    lead: u64,
    at_lead: Client,
    at_w: Client,
}

/// What the windows were told: the one on `w`, and the one on `lead`.
type Told = (Vec<(String, MessageKind)>, Vec<(String, MessageKind)>);

fn typed() -> Vec<(String, MessageKind)> {
    vec![("lead".into(), MessageKind::Typed)]
}

fn read() -> Vec<(String, MessageKind)> {
    vec![("w".into(), MessageKind::Read)]
}

impl Two {
    fn start(name: &str) -> Self {
        let daemon = start(name);
        for name in ["lead", "w"] {
            daemon.bash_session(name, None);
        }
        // A wait for it to be idle ends at once, and not once it was quiet for a while.
        daemon.run_in(id(&daemon, "w"), &["status", "idle"]).unwrap();
        Self { lead: id(&daemon, "lead"), at_lead: window_on(&daemon, "lead"), at_w: window_on(&daemon, "w"), daemon }
    }

    /// `subline-terminal ARGS` run by a program in `lead`.
    fn within(&self, args: &[&str]) {
        self.daemon.run_in(self.lead, args).unwrap_or_else(|e| panic!("{args:?}: {e}"));
    }

    /// The messages the windows were told of since this was last asked, once the daemon did all
    /// the commands before asked of it.
    fn told(&mut self) -> Told {
        let of = |window: &mut Client| {
            window.sessions();
            std::mem::take(&mut window.notices)
                .into_iter()
                .filter_map(|n| if let Notice::Message { from, kind } = n { Some((from, kind)) } else { None })
                .collect()
        };
        (of(&mut self.at_w), of(&mut self.at_lead))
    }
}

#[test]
fn what_a_program_sends_to_another_session_is_told_as_typed() {
    if !has_bash() {
        return;
    }
    let mut two = Two::start("messages-send");
    two.within(&["send", "w", "echo sent\n"]);
    assert_eq!(two.told(), (typed(), vec![]));
    two.within(&["send", "w", "echo entered", "--enter"]);
    assert_eq!(two.told(), (typed(), vec![]), "send --enter: one message, though it writes twice");
}

#[test]
fn what_a_program_reads_of_another_session_is_told_as_read() {
    if !has_bash() {
        return;
    }
    let mut two = Two::start("messages-read");
    // capture looks twice, the state wait waited for reached the caller, and status printed it.
    for args in [&["capture", "w", "-n", "2"][..], &["history", "w"], &["wait", "w", "--for", "idle"], &["status", "--of", "w"]] {
        two.within(args);
        assert_eq!(two.told(), (vec![], read()), "{args:?}: read, once");
    }
}

#[test]
fn a_command_that_types_and_reads_what_came_is_told_as_both() {
    if !has_bash() {
        return;
    }
    let mut two = Two::start("messages-both");
    two.within(&["exec", "w", "--", "echo run"]);
    assert_eq!(two.told(), (typed(), read()), "exec: the line typed, its output read, once each");
    two.within(&["send", "w", "echo settled\n", "--wait", "200ms"]);
    assert_eq!(two.told(), (typed(), read()), "send --wait: typed, and its settling read");
}

#[test]
fn a_command_that_failed_or_ran_out_of_time_handed_nothing_over() {
    if !has_bash() {
        return;
    }
    let mut two = Two::start("messages-failed");
    let within = |args: &[&str]| output(two.daemon.cli(args).env("SUBLINE_TERMINAL_ID", two.lead.to_string())).status;
    assert_eq!(within(&["wait", "w", "--for", "error", "--timeout", "1"]).code(), Some(124));
    assert!(!within(&["capture", "nothing"]).success());
    assert_eq!(two.told(), (vec![], vec![]));
}

/// There is no sender.
#[test]
fn commands_run_outside_a_session_are_no_messages() {
    if !has_bash() {
        return;
    }
    let mut two = Two::start("messages-outside");
    two.daemon.run(&["send", "w", "echo outside\n"]).unwrap();
    // `exec` types only at a prompt: the line sent before it has ended.
    poll("the line sent to end", || {
        let history = two.daemon.run(&["history", "w"]).unwrap();
        if history.lines().last().is_some_and(|l| l.ends_with("\techo outside") && !l.starts_with('…')) { Ok(()) } else { Err(history) }
    });
    for args in [&["exec", "w", "--", "echo outside"][..], &["capture", "w", "-n", "2"], &["wait", "w", "--for", "idle"]] {
        two.daemon.run(args).unwrap();
    }
    assert_eq!(two.told(), (vec![], vec![]));
}

#[test]
fn send_keys_run_as_tmux_is_told_as_typed() {
    if !has_bash() {
        return;
    }
    let mut two = Two::start("messages-tmux");
    let pane = format!("%{}", id(&two.daemon, "w"));
    Tmux::of(&two.daemon, "lead").run(&["send-keys", "-t", &pane, "echo keys", "Enter"]).unwrap();
    assert_eq!(two.told(), (typed(), vec![]));
}
