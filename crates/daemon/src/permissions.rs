//! The permissions and questions agents' hooks hold open for an answer
//! (`subline-terminal permissions`): in memory only, bounded in number and size.

use subline_terminal_proto::{Decision, Permission};

use crate::ids::{ClientId, SessionId};

/// The most a request may hold, in bytes. A larger one is refused, not cut: whoever answers
/// must see all of it.
const LARGEST: usize = 256 << 10;
/// The most all requests may hold together.
const ALL: usize = 1 << 20;
/// How many are held at once, and how many of one session.
const COUNT: usize = 64;
const EACH: usize = 16;

pub(crate) struct Held {
    pub id: u64,
    /// The connection of the hook that waits.
    pub client: ClientId,
    pub asked: Permission,
    /// Milliseconds since the Unix epoch it was asked, and when it is let go.
    pub since_ms: u64,
    pub until_ms: u64,
    /// The process group in front when it was asked: the agent's.
    pub group: i32,
    /// The agent itself reported that it waits (OSC 7501) while this was held: once it reports
    /// anything else, it has its answer.
    pub reported: bool,
}

#[derive(Default)]
pub(crate) struct Permissions(Vec<Held>);

impl Permissions {
    /// Whether `client` may hold `asked` too; else why not.
    pub(crate) fn room(&self, client: ClientId, asked: &Permission) -> Result<(), String> {
        let bytes = size(asked);
        let of_session = self.0.iter().filter(|h| h.asked.session == asked.session).count();
        match () {
            _ if self.0.iter().any(|h| h.client == client) => Err("this connection holds a request already".into()),
            _ if bytes > LARGEST => Err(format!("the request is too large to hold: {bytes} bytes, {LARGEST} at most")),
            _ if self.0.len() >= COUNT || of_session >= EACH => Err("too many requests are held".into()),
            _ if self.0.iter().map(|h| size(&h.asked)).sum::<usize>() + bytes > ALL => Err("the requests held are too large together".into()),
            _ => Ok(()),
        }
    }

    pub(crate) fn hold(&mut self, held: Held) {
        self.0.push(held);
    }

    pub(crate) fn get(&self, id: u64) -> Option<&Held> {
        self.0.iter().find(|h| h.id == id)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Held> {
        self.0.iter()
    }

    /// Those `over` says are over, taken out.
    pub(crate) fn take(&mut self, over: impl Fn(&Held) -> bool) -> Vec<Held> {
        self.0.extract_if(.., |h| over(h)).collect()
    }

    /// The agent of session `id` reported that it waits ([`Held::reported`]).
    pub(crate) fn waits(&mut self, id: SessionId) {
        self.0.iter_mut().filter(|h| h.asked.session == id).for_each(|h| h.reported = true);
    }

    pub(crate) fn of_session(&self, id: SessionId) -> Vec<u64> {
        self.0.iter().filter(|h| h.asked.session == id).map(|h| h.id).collect()
    }
}

fn size(asked: &Permission) -> usize {
    let choices = |q: &subline_terminal_proto::Question| q.options.iter().map(|o| o.label.len() + o.description.len() + 48).sum::<usize>();
    let questions: usize = asked.questions.iter().map(|q| q.text.len() + q.header.len() + 72 + choices(q)).sum();
    let cwd = asked.cwd.as_ref().map_or(0, String::len);
    asked.agent.len() + asked.tool.len() + asked.input.len() + cwd + asked.always.iter().map(|a| a.len() + 24).sum::<usize>() + questions
}

/// Whether `decision` answers `asked`; else why not.
pub(crate) fn fits(asked: &Permission, decision: &Decision) -> Result<(), String> {
    match decision {
        Decision::Deny(_) => Ok(()),
        Decision::Allow | Decision::Always(_) if !asked.questions.is_empty() => Err("it asks a question: choose an answer, or deny it".into()),
        Decision::Allow => Ok(()),
        Decision::Always(at) if asked.always.get(*at as usize).is_some() => Ok(()),
        Decision::Always(_) if asked.always.is_empty() => Err("the agent gives no lasting choice for it".into()),
        Decision::Always(_) => Err(format!("it has {} lasting choices", asked.always.len())),
        Decision::Choose(_) if asked.questions.is_empty() => Err("it asks no question: allow it or deny it".into()),
        Decision::Choose(answers) if answers.len() != asked.questions.len() => {
            Err(format!("it asks {} questions, and {} were answered", asked.questions.len(), answers.len()))
        }
        Decision::Choose(answers) => asked.questions.iter().zip(answers).try_for_each(|(q, a)| {
            let option = |said: &String| q.options.iter().any(|o| o.label == *said);
            match () {
                _ if a.is_empty() || (a.len() > 1 && !q.several) => Err(format!("one answer is wanted to: {}", q.text)),
                _ if !q.other && !a.iter().all(option) => Err(format!("only its options answer: {}", q.text)),
                _ => Ok(()),
            }
        }),
    }
}

#[cfg(test)]
mod tests {
    use subline_terminal_proto::Question;

    use super::*;

    fn asked(session: u64, input: usize) -> Permission {
        Permission {
            session: SessionId(session),
            agent: "claude".into(),
            tool: "Bash".into(),
            input: "x".repeat(input),
            always: Vec::new(),
            questions: Vec::new(),
            cwd: None,
        }
    }

    fn held(id: u64, session: u64, input: usize) -> Held {
        Held { id, client: ClientId(id), asked: asked(session, input), since_ms: 0, until_ms: 1, group: 0, reported: false }
    }

    #[test]
    fn requests_are_held_up_to_a_count_and_a_size() {
        let mut table = Permissions::default();
        assert!(table.room(ClientId(1), &asked(1, LARGEST)).is_err(), "one with its names is over the largest");
        assert!(table.room(ClientId(1), &asked(1, LARGEST - 10)).is_ok());
        let deep = Permission { cwd: Some("/x".repeat(10)), ..asked(1, LARGEST - 10) };
        assert!(table.room(ClientId(1), &deep).is_err(), "its folder counts too");
        (0..EACH as u64).for_each(|n| table.hold(held(n, 1, 1)));
        assert!(table.room(ClientId(100), &asked(1, 1)).is_err(), "a session's share");
        assert!(table.room(ClientId(100), &asked(2, 1)).is_ok());
        assert!(table.room(ClientId(3), &asked(2, 1)).is_err(), "one a connection");
        (0..(COUNT - EACH) as u64).for_each(|n| table.hold(held(100 + n, 2 + n, 1)));
        assert!(table.room(ClientId(999), &asked(999, 1)).is_err(), "all there may be");
        let mut table = Permissions::default();
        (0..4).for_each(|n| table.hold(held(n, n, LARGEST - 10)));
        assert!(table.room(ClientId(9), &asked(9, 100)).is_err(), "too large together");
    }

    #[test]
    fn an_answer_has_to_fit_what_is_asked() {
        let plain = asked(1, 1);
        let lasting = Permission { always: vec!["allow all".into()], ..asked(1, 1) };
        let question = |several| Question { text: "Which?".into(), header: String::new(), options: Vec::new(), several, other: true };
        let asks = Permission { questions: vec![question(false), question(true)], ..asked(1, 1) };
        let choose = |answers: &[&[&str]]| Decision::Choose(answers.iter().map(|a| a.iter().map(|s| (*s).to_owned()).collect()).collect());
        assert!(fits(&plain, &Decision::Allow).is_ok() && fits(&plain, &Decision::Always(0)).is_err() && fits(&plain, &choose(&[])).is_err());
        assert!(fits(&lasting, &Decision::Always(0)).is_ok() && fits(&lasting, &Decision::Always(1)).is_err());
        assert!(fits(&asks, &Decision::Allow).is_err(), "a question is not answered by a yes");
        assert!(fits(&asks, &Decision::Deny(String::new())).is_ok());
        assert!(fits(&asks, &choose(&[&["a"], &["b", "c"]])).is_ok());
        assert!(fits(&asks, &choose(&[&["a", "b"], &["c"]])).is_err(), "one of the first");
        let red = subline_terminal_proto::Choice { label: "Red".into(), description: String::new() };
        let options = Permission { questions: vec![Question { options: vec![red], other: false, ..question(false) }], ..asked(1, 1) };
        assert!(fits(&options, &choose(&[&["Red"]])).is_ok() && fits(&options, &choose(&[&["red"]])).is_err(), "no other words");
        assert!(fits(&asks, &choose(&[&["a"], &[]])).is_err() && fits(&asks, &choose(&[&["a"]])).is_err());
    }
}
