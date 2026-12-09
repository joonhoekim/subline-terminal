//! The shell a session runs: the environment and the shell its client asks for, and the
//! integration that marks bash's and PowerShell's prompts.

#[cfg(unix)]
use std::{
    process::Command,
    time::{Duration, Instant},
};

use subline_terminal_proto::{self as proto, Notice, Request};
#[cfg(windows)]
use subline_terminal_testkit::wait;

use super::helpers::*;

#[cfg(unix)]
#[test]
fn the_prompt_after_a_killed_program_turns_off_what_it_left_on() {
    if !has_bash() {
        return;
    }
    let daemon = start("left-on");
    let mut a = daemon.client();
    a.send(Request::Environment(bash_env(&daemon, &[])));
    a.send(Request::New { name: Some("b".into()), size: SIZE, cwd: None, command: Vec::new() });
    a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    a.until_text("$");
    a.send(Request::Input(b"printf '\\033[?1002h\\033[?1006h\\033[>1u'; sleep 30\n".to_vec()));
    a.until("the modes on", |n| matches!(n, Notice::Screen(s) if s.modes.mouse && s.modes.kitty != 0).then_some(()));
    a.send(Request::Input(b"\x03".to_vec()));
    a.until("the modes off at the prompt", |n| matches!(n, Notice::Screen(s) if !s.modes.mouse && s.modes.kitty == 0).then_some(()));
}

#[test]
fn a_session_takes_the_environment_of_the_client_that_starts_it() {
    let daemon = start("env");
    let mut a = daemon.client();
    #[cfg(unix)]
    let (env, unset) = (vec![format!("HOME={}", daemon.dir.display()), format!("SHELL={SHELL}"), "PS1=$ ".into(), "FROM_CLIENT=mine".into()], ("", ""));
    // cmd shows a variable it has not as it was written.
    #[cfg(windows)]
    let (env, unset) = (
        vec![
            format!("HOME={}", daemon.dir.display()),
            format!("SHELL={}", system("cmd.exe").display()),
            format!("SystemRoot={}", std::env::var("SystemRoot").unwrap()),
            "PROMPT=$$$S".into(),
            "FROM_CLIENT=mine".into(),
        ],
        ("%FROM_DAEMON%", "%FROM_CLIENT%"),
    );
    a.send(Request::Environment(env.iter().map(|v| v.clone().into_bytes()).collect()));
    a.send(Request::New { name: Some("told".into()), size: SIZE, cwd: None, command: Vec::new() });
    a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    a.send(Request::Input(line("echo \"<$FROM_DAEMON|$FROM_CLIENT|$TERM_PROGRAM>\"", "echo \"<%FROM_DAEMON%|%FROM_CLIENT%|%TERM_PROGRAM%>\"")));
    a.until_text(&format!("<{}|mine|subline-terminal>", unset.0));
    // A client that tells none: the daemon's own.
    let mut b = daemon.client();
    b.send(Request::New { name: Some("untold".into()), size: SIZE, cwd: None, command: Vec::new() });
    b.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    b.send(Request::Input(line("echo \"<$FROM_DAEMON|$FROM_CLIENT>\"", "echo \"<%FROM_DAEMON%|%FROM_CLIENT%>\"")));
    b.until_text(&format!("<leaked|{}>", unset.1));
}

#[test]
fn a_session_runs_the_shell_the_clients_settings_ask_for_and_not_the_variable() {
    let daemon = start("chosen-shell");
    let mut a = daemon.client();
    #[cfg(unix)]
    let (env, shell, typed, unset, own) = (
        vec!["PS1=$ ".to_owned()],
        r#"/bin/sh -c "echo chosen-shell; exec /bin/sh""#.to_owned(),
        "echo \"<$SUBLINE_TERMINAL_SHELL|$MARK>\"",
        "",
        vec![SHELL.to_owned(), "-c".into(), "echo own-program; exec /bin/sh".into()],
    );
    #[cfg(windows)]
    let (env, shell, typed, unset, own) = (
        vec![format!("SystemRoot={}", std::env::var("SystemRoot").unwrap()), "PROMPT=$$$S".into()],
        format!("\"{}\" /d /k echo chosen-shell", system("cmd.exe").display()),
        "echo \"<%SUBLINE_TERMINAL_SHELL%|%MARK%>\"",
        "%SUBLINE_TERMINAL_SHELL%",
        vec![system("cmd.exe").display().to_string(), "/d".into(), "/k".into(), "echo".into(), "own-program".into()],
    );
    let mut env: Vec<Vec<u8>> = env.into_iter().map(String::into_bytes).collect();
    env.push(format!("HOME={}", daemon.dir.display()).into_bytes());
    env.push(b"MARK=told".to_vec());
    env.push(format!("{}={shell}", proto::env::SHELL_VAR).into_bytes());
    a.send(Request::Environment(env));
    a.send(Request::New { name: Some("chosen".into()), size: SIZE, cwd: None, command: Vec::new() });
    a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    a.until_text("chosen-shell");
    a.send(Request::Input(line(typed, typed)));
    a.until_text(&format!("<{unset}|told>"));
    #[cfg(unix)]
    {
        a.send(Request::Input(b"echo \"<$SHELL>\"\n".to_vec()));
        a.until_text("</bin/sh>");
    }
    // A program of its own comes before it.
    a.send(Request::New { name: Some("own".into()), size: SIZE, cwd: None, command: own });
    a.until_text("own-program");
}

#[cfg(target_os = "macos")]
#[test]
fn on_macos_bash_reads_what_a_login_bash_reads() {
    let daemon = start("login");
    std::fs::write(daemon.dir.join(".bash_profile"), "export FROM_PROFILE=profile\nPS1='$ '\n").unwrap();
    std::fs::write(daemon.dir.join(".bashrc"), "export FROM_BASHRC=bashrc\n").unwrap();
    let mut a = daemon.client();
    a.send(Request::Environment(bash_env(&daemon, &[])));
    a.send(Request::New { name: Some("login".into()), size: SIZE, cwd: None, command: Vec::new() });
    a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    // ~/.bash_profile, as Terminal's login bash; ~/.bashrc only when that reads it; then the
    // terminal's part.
    a.send(Request::Input(b"echo \"<$FROM_PROFILE|$FROM_BASHRC|$(type -t __st_prompt)>\"\n".to_vec()));
    a.until_text("<profile||function>");
}

#[cfg(target_os = "macos")]
#[test]
fn an_old_bash_has_its_prompts_marked_and_runs_nothing_half_typed() {
    let daemon = start("bash3");
    let mut a = bash_session(&daemon, "/bin/bash", "PS1='$ '\n", "old", "$");
    a.send(Request::Input(b"echo half".to_vec()));
    a.until_text("echo half");
    // Its prompt says it cannot draw it again: nothing is sent to it.
    a.send(Request::RedrawPrompts);
    let redrawn = a.until("what was drawn again", |n| match n {
        Notice::Redrawn(r) => Some(r.clone()),
        _ => None,
    });
    assert!(redrawn.next.contains(&"old".to_owned()) && redrawn.now.is_empty(), "{redrawn:?}");
    a.send(Request::Input(b"-$((1+1))\n".to_vec()));
    a.until_text("half-2");
    let screen = a.screen.as_ref().unwrap().text();
    assert!(!screen.iter().any(|l| l.contains("57400") || l.contains("bad substitution")), "{screen:?}");
}

#[cfg(target_os = "macos")]
#[test]
fn an_old_bash_tells_how_each_command_ended_and_nothing_for_a_line_that_ran_none() {
    let daemon = start("bash3-ended");
    drop(bash_session(&daemon, "/bin/bash", "PS1='$ '\n", "old", "$"));
    let mut o = Outside::attach(&daemon, "old", SIZE, None);
    o.client.send(Request::Input(b"false\n\ntrue\n\n(exit 7)\necho last\n".to_vec()));
    let ended = |bytes: &[u8]| -> Vec<String> {
        let text = String::from_utf8_lossy(bytes);
        text.split("\x1b]133;D;").skip(1).map(|rest| rest.split('\x07').next().unwrap_or_default().to_owned()).collect()
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while ended(&o.bytes).len() < 4 {
        assert!(Instant::now() < deadline, "the four commands' ends: {:?}", String::from_utf8_lossy(&o.bytes));
        o.take(Duration::from_millis(50));
    }
    assert_eq!(ended(&o.bytes), ["1", "0", "7", "0"], "one for each command, none for the empty lines");
}

#[cfg(target_os = "macos")]
#[test]
fn an_old_bashs_prompt_hook_may_end_in_a_semicolon_or_a_comment() {
    for (i, hook) in ["hook=$((hook+1));", "hook=$((hook+1)) # a comment", "hook=$((hook+1))\n"].iter().enumerate() {
        let daemon = start(&format!("bash3-hook-{i}"));
        let mut a = bash_session(&daemon, "/bin/bash", &format!("PS1='$ '\nPROMPT_COMMAND='{hook}'\n"), "b", "$");
        a.send(Request::Input(b"echo \"ran-$hook-${PS1:0:2}\"\n".to_vec()));
        a.until("the hook run, and the prompt ours", |n| match n {
            Notice::Screen(s) => s.text().iter().any(|l| l.starts_with("ran-") && l.contains("\\[") && !l.starts_with("ran--")).then_some(()),
            _ => None,
        });
        let screen = a.screen.as_ref().unwrap().text();
        assert!(!screen.iter().any(|l| l.contains("syntax error")), "{screen:?}");
    }
}

#[cfg(unix)]
#[test]
fn the_users_prompt_hooks_in_an_array_run_before_the_prompt_is_marked() {
    if !has_bash() {
        return;
    }
    let version = Command::new(bash()).args(["-c", "echo $((BASH_VERSINFO[0] * 100 + BASH_VERSINFO[1]))"]).output().unwrap();
    if String::from_utf8_lossy(&version.stdout).trim().parse::<u32>().unwrap_or(0) < 501 {
        eprintln!("skipped: the bash on PATH has no array of prompt hooks");
        return;
    }
    let daemon = start("hooks");
    drop(bash_session(&daemon, &bash().to_string_lossy(), "PS1='$ '\nPROMPT_COMMAND=(: 'PS1=\"user> \"')\n", "b", "user>"));
    let mut o = Outside::attach(&daemon, "b", SIZE, None);
    o.client.send(Request::Input(b"\n".to_vec()));
    let deadline = Instant::now() + Duration::from_secs(10);
    let marked = b"\x1b]133;A;redo\x07user> ";
    while !o.bytes.windows(marked.len()).any(|w| w == marked) {
        assert!(Instant::now() < deadline, "the prompt marked around the user's: {:?}", String::from_utf8_lossy(&o.bytes));
        o.take(Duration::from_millis(50));
    }
}

#[cfg(unix)]
#[test]
fn a_prompt_is_drawn_again_with_the_line_typed_and_at_a_continued_line_nothing_is() {
    if !bash_marks_commands() {
        return;
    }
    let daemon = start("redraw");
    // Each prompt drawn says its number.
    let rc = "PS2='more> '\nPROMPT_COMMAND='PS1=\"p$((++k))$ \"'\n";
    let mut a = bash_session(&daemon, &bash().to_string_lossy(), rc, "b", "p1$");
    let redraw = |a: &mut Client| {
        a.send(Request::RedrawPrompts);
        let redrawn = a.until("what was drawn again", |n| match n {
            Notice::Redrawn(r) => Some(r.clone()),
            _ => None,
        });
        assert_eq!(redrawn.now, ["b"], "{redrawn:?}");
    };
    // A command continued on a second line: no empty line goes into it, and the prompt after
    // it erases none of its output.
    a.send(Request::Input(b"printf '<%s>\\n' one \"a\n".to_vec()));
    a.until_text("more>");
    redraw(&mut a);
    a.send(Request::Input(b"b\"\necho next-$((1+1))\n".to_vec()));
    a.until_text("next-2");
    let screen = a.screen.as_ref().unwrap().text();
    let from = screen.iter().position(|l| l == "<one>").unwrap_or_else(|| panic!("{screen:?}"));
    assert_eq!(screen[from..from + 4], ["<one>", "<a", "b>", "p2$ echo next-$((1+1))"], "{screen:?}");
    // At a prompt: a new one in the old one's place, the line typed in it.
    a.send(Request::Input(b"echo ke".to_vec()));
    a.until_text("p3$ echo ke");
    redraw(&mut a);
    a.until_text("p4$ echo ke");
    a.send(Request::Input(b"pt-$((1+1))\n".to_vec()));
    a.until_text("kept-2");
    let screen = a.screen.as_ref().unwrap().text();
    assert!(screen.contains(&"p4$ echo kept-$((1+1))".to_owned()) && !screen.iter().any(|l| l.starts_with("p3$")), "{screen:?}");
}

#[cfg(unix)]
#[test]
fn a_session_does_not_take_over_the_run_of_the_claude_code_it_was_started_from() {
    if !has_bash() {
        return;
    }
    let daemon = start("run-vars");
    let mut a = daemon.client();
    let run: Vec<String> = proto::env::RUN_VARS.iter().map(|v| format!("{v}=1")).collect();
    let mut vars: Vec<&str> = run.iter().map(String::as_str).collect();
    vars.push("CLAUDE_CODE_USE_BEDROCK=1");
    a.send(Request::Environment(bash_env(&daemon, &vars)));
    a.send(Request::New { name: Some("c".into()), size: SIZE, cwd: None, command: Vec::new() });
    a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    let taken: String = proto::env::RUN_VARS.iter().map(|v| format!("${{{v}}}")).collect();
    a.send(Request::Input(format!("echo \"<{taken}|$CLAUDE_CODE_USE_BEDROCK>\"\n").into_bytes()));
    a.until_text("<|1>");
}

#[cfg(unix)]
#[test]
fn a_session_does_not_take_over_the_orca_agent_it_was_started_from() {
    if !has_bash() {
        return;
    }
    let daemon = start("orca-vars");
    let mut a = daemon.client();
    let identity = [
        "ORCA_TERMINAL_HANDLE",
        "ORCA_AGENT_SESSION_ID",
        "ORCA_AGENT_SESSION_SPAWN_TOKEN",
        "ORCA_PANE_KEY",
        "ORCA_AGENT_HOOK_PORT",
        "ORCA_AGENT_HOOK_TOKEN",
        "ORCA_AGENT_TEAMS_TEAM_ID",
    ];
    let settings = ["ORCA_STRUCTURED_SESSION", "ORCA_CLI_COMMAND", "ORCA_USER_DATA_PATH", "ORCA_ENVIRONMENT"];
    let vars: Vec<String> = identity.iter().chain(&settings).map(|v| format!("{v}=1")).collect();
    a.send(Request::Environment(bash_env(&daemon, &vars.iter().map(String::as_str).collect::<Vec<_>>())));
    a.send(Request::New { name: Some("o".into()), size: SIZE, cwd: None, command: Vec::new() });
    a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    let read = |names: &[&str]| names.iter().map(|v| format!("${{{v}}}")).collect::<String>();
    a.send(Request::Input(format!("echo \"<{}|{}>\"\n", read(&identity), read(&settings)).into_bytes()));
    a.until_text("<|1111>");
}

#[cfg(target_os = "macos")]
#[test]
fn on_macos_a_session_has_a_utf8_locale_and_not_the_apps_variables() {
    let daemon = start("locale");
    let mut a = daemon.client();
    a.send(Request::Environment(bash_env(&daemon, &["__CFBundleIdentifier=io.example.app", "XPC_SERVICE_NAME=application.io.example", "XPC_FLAGS=0x0"])));
    a.send(Request::New { name: Some("locale".into()), size: SIZE, cwd: None, command: Vec::new() });
    a.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    a.send(Request::Input(b"echo \"<${LANG##*.}|$__CFBundleIdentifier|$XPC_SERVICE_NAME|$XPC_FLAGS>\"\n".to_vec()));
    a.until_text("<UTF-8|||>");
    // A locale the client has stays.
    let mut b = daemon.client();
    b.send(Request::Environment(bash_env(&daemon, &["LANG=C"])));
    b.send(Request::New { name: Some("c".into()), size: SIZE, cwd: None, command: Vec::new() });
    b.until("attached", |n| matches!(n, Notice::Attached { .. }).then_some(()));
    b.send(Request::Input(b"echo \"<$LANG>\"\n".to_vec()));
    b.until_text("<C>");
}

#[cfg(windows)]
#[test]
fn on_windows_powershell_tells_its_folder_and_marks_its_prompts() {
    let daemon = start("powershell");
    let folder = daemon.dir.join("a b");
    std::fs::create_dir_all(&folder).unwrap();
    let mut a = powershell(&daemon, "ps", &daemon.dir);
    let cwd = |a: &mut Client| {
        a.send(Request::Cwd);
        a.until("the folder", |n| match n {
            Notice::Cwd(cwd) => Some(cwd.clone()),
            _ => None,
        })
    };
    assert_eq!(cwd(&mut a), Some(daemon.dir.clone()));
    a.send(Request::Input("cd 'a b'; '한' + '글'\r".as_bytes().to_vec()));
    a.until_text("한글");
    wait("the new folder", || (cwd(&mut a) == Some(folder.clone())).then_some(()));
    a.send(Request::Prompts);
    let prompts = a.until("the prompts", |n| match n {
        Notice::Prompts(p) => Some(p.clone()),
        _ => None,
    });
    assert!(prompts.len() >= 2, "{prompts:?}");
}
