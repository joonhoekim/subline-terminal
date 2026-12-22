//! `permissions`, what agents wait for that can be answered from here, and `answer`; and how
//! an agent's hook holds a request for them.

use std::{
    collections::BTreeSet,
    io::Write,
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use subline_terminal_core::config::Config;
use subline_terminal_proto::{self as proto, Decision, Notice, PERMISSION_MS, Pending, Permission, Request};

use super::{Result, now_ms, peers::ago};

/// How long the daemon is tried again once the connection closed (a hot restart).
const AGAIN: Duration = Duration::from_secs(5);

/// Holds `asked` in the daemon until it is answered or over: what was decided, none when
/// nothing was. Through a hot restart it is held on, under its number.
pub(super) fn hold(asked: &Permission) -> Option<Decision> {
    let by = Instant::now() + Duration::from_millis(PERMISSION_MS);
    let mut id = None;
    let mut daemon = super::connect_to_running().ok()??;
    loop {
        let left = by.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        // The daemon lets it go in time; were it stuck, this ends all the same.
        daemon.set_read_timeout(Some(left + AGAIN)).ok()?;
        if proto::write(&mut daemon, &Request::Permission { asked: asked.clone(), for_ms: left.as_millis() as u64, again: id }).is_ok() {
            loop {
                match proto::read::<Notice>(&mut daemon) {
                    Ok(Some(Notice::AskHeld { id: held })) => id = Some(held),
                    Ok(Some(Notice::Decided(decision))) => return decision,
                    Ok(Some(Notice::Error(_))) => return None,
                    Ok(Some(_)) => {}
                    Ok(None) | Err(_) => break,
                }
            }
        }
        daemon = again()?;
    }
}

/// A new connection once one closed; none when no daemon answers for [`AGAIN`].
fn again() -> Option<proto::Stream> {
    let by = Instant::now() + AGAIN;
    loop {
        match super::connect() {
            Ok(daemon) => return Some(daemon),
            Err(_) if Instant::now() < by => thread::sleep(Duration::from_millis(100)),
            Err(_) => return None,
        }
    }
}

/// How often a watcher looks whether it is still read.
const LOOKS_EACH: Duration = Duration::from_secs(1);

fn pending(daemon: &mut proto::Stream) -> Result<Vec<Pending>> {
    super::ask(daemon, &Request::Permissions { watch: false }, |notice| match notice {
        Notice::Permissions(list) => Some(list),
        _ => None,
    })
}

/// `permissions [--json]`: what is held now.
pub fn list(json: bool) -> Result<()> {
    let list = match super::connect_to_running()? {
        Some(mut daemon) => pending(&mut daemon)?,
        None => Vec::new(),
    };
    if json {
        println!("{}", Value::Array(list.iter().map(to_json).collect()));
        return Ok(());
    }
    if list.is_empty() && !Config::load().0.holds_permissions() {
        eprintln!("subline-terminal: agents hold no requests while agents.hold_permissions is off");
    }
    let now = now_ms();
    list.iter().for_each(|p| print!("{}", shown(p, now)));
    Ok(())
}

/// `permissions --watch`: a line of JSON for each request held now, and then for each that
/// comes and goes, through the daemon's hot restarts, until nobody reads them.
pub fn watch() -> Result<i32> {
    let mut daemon = super::connect_to_running()?.ok_or("no daemon")?;
    // The daemon may be silent for hours, and is waited for all that time.
    thread::spawn(|| {
        while !super::screen::reader_gone() {
            thread::sleep(LOOKS_EACH);
        }
        std::process::exit(0);
    });
    let mut known = BTreeSet::new();
    let mut out = std::io::stdout();
    loop {
        // A connection that closed at once is as one that closes later.
        let _ = proto::write(&mut daemon, &Request::Permissions { watch: true });
        while let Ok(Some(notice)) = proto::read::<Notice>(&mut daemon) {
            let lines = match notice {
                Notice::Permissions(list) => changes(&mut known, &list),
                Notice::Asked(p) => {
                    known.insert(p.id);
                    vec![event(&p)]
                }
                Notice::AskOver { id, how } => {
                    known.remove(&id);
                    vec![over(id, Some(how.word()))]
                }
                Notice::Error(why) => return Err(format!("{why}; run permissions --watch again").into()),
                _ => continue,
            };
            for line in lines {
                writeln!(out, "{line}")?;
            }
            out.flush()?;
        }
        daemon = again().ok_or_else(super::no_daemon)?;
    }
}

/// The lines that take one who was told `known` to the requests of `list`: those over
/// meanwhile, how is not known, and those that came.
fn changes(known: &mut BTreeSet<u64>, list: &[Pending]) -> Vec<Value> {
    let now: BTreeSet<u64> = list.iter().map(|p| p.id).collect();
    let mut lines: Vec<Value> = known.difference(&now).map(|id| over(*id, None)).collect();
    lines.extend(list.iter().filter(|p| !known.contains(&p.id)).map(event));
    *known = now;
    lines
}

fn event(p: &Pending) -> Value {
    let mut line = to_json(p);
    line["event"] = json!("pending");
    line
}

fn over(id: u64, how: Option<&str>) -> Value {
    json!({ "event": "over", "id": id, "how": how })
}

fn to_json(p: &Pending) -> Value {
    let question = |q: &proto::Question| {
        let options: Vec<Value> = q.options.iter().map(|o| json!({ "label": o.label, "description": o.description })).collect();
        json!({ "question": q.text, "header": q.header, "options": options, "several": q.several, "other": q.other })
    };
    json!({
        "id": p.id,
        "session": p.asked.session,
        "session_name": p.name,
        "agent": p.asked.agent,
        "tool": p.asked.tool,
        "cwd": p.asked.cwd,
        "input": serde_json::from_str(&p.asked.input).unwrap_or_else(|_| json!(p.asked.input)),
        "always": p.asked.always,
        "questions": p.asked.questions.iter().map(question).collect::<Vec<_>>(),
        "since_ms": p.since_ms,
        "until_ms": p.until_ms,
    })
}

/// A request for a person to read: all of its input, as what is not shown cannot be judged.
fn shown(p: &Pending, now: u64) -> String {
    let input = match serde_json::from_str::<Value>(&p.asked.input) {
        Ok(v) => format!("{v:#}"),
        Err(_) => p.asked.input.clone(),
    };
    let mut out = format!("{}  {}  {} asks for {} ({} ago)\n", p.id, visible(&p.name), visible(&p.asked.agent), visible(&p.asked.tool), ago(p.since_ms, now));
    if let Some(cwd) = &p.asked.cwd {
        out += &format!("  in {}\n", visible(&proto::paths::homely(cwd, std::env::home_dir().as_deref())));
    }
    out.extend(input.lines().map(|line| format!("    {}\n", visible(line))));
    out.extend(p.asked.always.iter().enumerate().map(|(n, words)| format!("  always {}: {}\n", n + 1, visible(words))));
    for (n, q) in p.asked.questions.iter().enumerate() {
        out += &format!("  question {}{}: {}\n", n + 1, if q.several { " (several)" } else { "" }, visible(&q.text));
        out.extend(q.options.iter().map(|o| format!("    - {}\n", visible(&o.label))));
    }
    out
}

/// `text` with what a terminal would act on or hide written out: control characters, and those
/// that turn the direction of the text, take no room or look like a space.
fn visible(text: &str) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{ad}' | '\u{61c}')
            || matches!(c, '\u{115f}' | '\u{1160}' | '\u{180e}' | '\u{3164}' | '\u{ffa0}' | '\u{e0000}'..='\u{e0fff}')
    };
    text.chars().fold(String::with_capacity(text.len()), |mut out, c| {
        if hidden(c) {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
        out
    })
}

/// `answer ID allow | always [N] | deny [REASON] | choose ANSWER...`.
pub fn answer(id: &str, words: &[&str]) -> Result<()> {
    let Ok(id) = id.parse::<u64>() else {
        return super::usage(format!("not a request's number: {id} (permissions lists them)"));
    };
    // The place is counted from 1 where a person reads it.
    let nth = |n: &str| n.parse::<u32>().ok().and_then(|n| n.checked_sub(1));
    let (decision, any) = match words {
        ["allow"] => (Decision::Allow, false),
        ["always"] => (Decision::Always(0), true),
        ["always", n] => match nth(n) {
            Some(at) => (Decision::Always(at), false),
            None => return super::usage(format!("not the number of a lasting choice: {n}")),
        },
        ["deny", why @ ..] => (Decision::Deny(why.join(" ")), false),
        ["choose", answers @ ..] if !answers.is_empty() => (Decision::Choose(answers.iter().map(|a| chosen(a)).collect()), false),
        _ => return super::usage(""),
    };
    let from = proto::env::own_session();
    if from.is_some() && Config::load().0.user_answers() {
        return Err(format!("request {id} is the user's to answer (agents.answers = \"user\"): not from inside a session").into());
    }
    let mut daemon = super::connect_to_running()?.ok_or("no daemon")?;
    if any && let Some(p) = pending(&mut daemon)?.iter().find(|p| p.id == id && p.asked.always.len() > 1) {
        let choices: String = p.asked.always.iter().enumerate().map(|(n, words)| format!("\n  always {}: {}", n + 1, visible(words))).collect();
        return Err(format!("request {id} has several lasting choices, say which:{choices}").into());
    }
    super::acted(&mut daemon, &Request::Answer { id, decision, from })
}

/// The answer to one question: a JSON array of texts is several of its options.
fn chosen(word: &str) -> Vec<String> {
    let several = word.starts_with('[').then(|| serde_json::from_str::<Vec<String>>(word).ok()).flatten();
    several.unwrap_or_else(|| vec![word.to_owned()])
}

#[cfg(test)]
mod tests {
    use subline_terminal_proto::{Choice, Question, SessionId};

    use super::*;

    fn pending(id: u64, input: &str) -> Pending {
        let asked = Permission {
            session: SessionId(3),
            agent: "claude".into(),
            tool: "Bash".into(),
            input: input.into(),
            always: vec!["always allow make".into()],
            questions: Vec::new(),
            cwd: None,
        };
        Pending { id, asked, name: "worker".into(), since_ms: 1000, until_ms: 9000 }
    }

    #[test]
    fn a_request_is_shown_with_all_of_its_input_and_nothing_a_terminal_acts_on() {
        let out = shown(&pending(7, r#"{"command":"make \u001b[2K\u009b1m\u202e x"}"#), 5000);
        assert!(out.starts_with("7  worker  claude asks for Bash (4s ago)\n"), "{out}");
        assert!(out.contains(r"make \u001b[2K\u{9b}1m\u{202e} x"), "{out}");
        assert!(out.ends_with("  always 1: always allow make\n"));
        assert_eq!(visible("a\u{61c}\u{ad}\u{3164}\u{e0041} 한글 é"), r"a\u{61c}\u{ad}\u{3164}\u{e0041} 한글 é");
        let mut there = pending(7, "{}");
        there.asked.cwd = Some("/r/a\n\u{202e}b".into());
        assert!(shown(&there, 5000).contains(&format!("\n  in {}\n", r"/r/a\u{a}\u{202e}b")), "{}", shown(&there, 5000));
        assert!(!out.contains("  in "), "none is told of a hook that told none");
        let question = Question {
            text: "Which?".into(),
            header: String::new(),
            options: vec![Choice { label: "Red".into(), description: String::new() }],
            several: true,
            other: true,
        };
        let mut asks = pending(8, "{}");
        asks.asked.questions = vec![question];
        assert!(shown(&asks, 0).ends_with("  question 1 (several): Which?\n    - Red\n"));
    }

    #[test]
    fn a_watcher_that_connects_again_is_told_what_came_and_went() {
        let mut known = BTreeSet::new();
        assert_eq!(changes(&mut known, &[pending(1, "{}"), pending(2, "{}")]).len(), 2);
        let lines = changes(&mut known, &[pending(2, "{}"), pending(3, "{}")]);
        assert_eq!(lines[0], json!({ "event": "over", "id": 1, "how": null }));
        assert_eq!((lines.len(), &lines[1]["id"], &lines[1]["event"]), (2, &json!(3), &json!("pending")));
    }

    #[test]
    fn a_json_array_answers_with_several_options_and_other_words_with_themselves() {
        assert_eq!(chosen("Red"), ["Red"]);
        assert_eq!(chosen(r#"["Red","Blue"]"#), ["Red", "Blue"]);
        assert_eq!(chosen("[draft] later"), ["[draft] later"]);
    }
}
