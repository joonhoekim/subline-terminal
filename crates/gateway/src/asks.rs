//! What agents ask permission for, as a page is told it, and the answers it sends: from the
//! JSON of `permissions` to the words of `answer`.

use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    sync::Arc,
};

use serde::Deserialize;
use serde_json::{Value, json};

use subline_terminal_proto::paths::{ending, homely};

use crate::{changes::covered, secret};

/// How many requests that are over are remembered, for the pages that still show them.
const MOST_OVER: usize = 64;
/// Past this many parts, or bytes of them, an input is given as the JSON it is: a page would
/// take long to lay out more.
const MOST_FIELDS: usize = 300;
const LARGEST_FIELDS: usize = 1 << 20;
/// The most characters of a folder's path that are shown: a few rows of a phone.
const LONGEST_FOLDER: usize = 120;
/// The most text an answer has, in bytes.
pub const LONGEST_ANSWER: usize = 16 * 1024;

/// A request that waits.
pub struct Ask {
    session: u64,
    /// Known by it when it is read again: what is asked, by whom and for what session.
    pub digest: String,
    /// A link that lets a device in is in it and is not shown, so it is not all there to judge.
    pub covered: bool,
    shown: Value,
}

impl Ask {
    /// The number and the request of an entry of `permissions --json`.
    pub fn read(entry: &Value) -> Option<(u64, Self)> {
        let (id, session) = (entry["id"].as_u64()?, entry["session"].as_u64()?);
        // Not the session's name nor the times: one renamed, or held on through a hot restart,
        // asks the same.
        let digest = secret::hash(&json!(["session", "agent", "tool", "cwd", "input", "always", "questions"].map(|key| &entry[key])).to_string());
        // Covered while it is whole: cut, a link in it would not be known for one.
        let folder = entry["cwd"].as_str().map(|cwd| (cwd, covered(cwd)));
        let mut hidden = folder.as_ref().is_some_and(|(cwd, shown)| cwd != shown);
        let cwd = folder.map(|(_, shown)| ending(&homely(&shown, std::env::home_dir().as_deref()), LONGEST_FOLDER));
        let shown = cover(
            json!({
                "id": id,
                "digest": digest,
                "agent": entry["agent"],
                "tool": entry["tool"],
                "cwd": cwd,
                "fields": fields(&entry["input"]),
                "always": entry["always"],
                "questions": entry["questions"],
            }),
            &mut hidden,
        );
        let mut ask = Self { session, digest, covered: hidden, shown };
        ask.shown["covered"] = hidden.into();
        Some((id, ask))
    }
}

/// `value` with the tokens of links that let a device in covered in its texts; whether any was.
fn cover(value: Value, hidden: &mut bool) -> Value {
    match value {
        Value::String(text) => {
            let shown = covered(&text);
            *hidden |= shown != text;
            shown.into()
        }
        Value::Array(all) => all.into_iter().map(|v| cover(v, hidden)).collect(),
        Value::Object(all) => Value::Object(all.into_iter().map(|(key, v)| (key, cover(v, hidden))).collect()),
        other => other,
    }
}

/// All of a tool's input as named texts. Numbers are written here: a browser would round them.
fn fields(input: &Value) -> Vec<Value> {
    let (mut out, mut size) = (Vec::new(), 0);
    if walk(String::new(), input, &mut out, &mut size) {
        return out;
    }
    let pretty = format!("{input:#}");
    vec![json!({ "name": "", "text": if pretty.len() > LARGEST_FIELDS { input.to_string() } else { pretty }, "json": true })]
}

/// The parts of `value`, called `name`, added to `out`; false when they are too many.
fn walk(name: String, value: &Value, out: &mut Vec<Value>, size: &mut usize) -> bool {
    match value {
        Value::Object(all) if !all.is_empty() => {
            let mut all: Vec<(&String, &Value)> = all.iter().collect();
            // What an edit takes away is before what it puts there.
            if let (Some(new), Some(old)) = (all.iter().position(|(k, _)| k.starts_with("new")), all.iter().position(|(k, _)| k.starts_with("old")))
                && new < old
            {
                let put = all.remove(new);
                all.insert(old, put);
            }
            all.into_iter().all(|(key, v)| {
                let plain = !key.is_empty() && key.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-');
                let key = if plain { key.clone() } else { Value::from(key.as_str()).to_string() };
                walk(if name.is_empty() { key } else { format!("{name}.{key}") }, v, out, size)
            })
        }
        Value::Array(all) if all.iter().any(|v| !(v.is_number() || v.is_boolean() || v.is_null())) => {
            all.iter().enumerate().all(|(i, v)| walk(format!("{name}[{}]", i + 1), v, out, size))
        }
        leaf => {
            let text = leaf.as_str().map_or_else(|| leaf.to_string(), str::to_owned);
            *size += name.len() + text.len();
            out.push(json!({ "name": name, "text": text, "json": !leaf.is_string() }));
            out.len() <= MOST_FIELDS && *size <= LARGEST_FIELDS
        }
    }
}

/// The requests held now, and how the last ones ended.
#[derive(Clone, Default)]
pub struct Held {
    asks: BTreeMap<u64, Arc<Ask>>,
    over: VecDeque<(u64, Option<String>)>,
}

impl Held {
    /// A line of `permissions --watch` taken in.
    pub fn told(&mut self, line: &Value) {
        if line["event"] == "over"
            && let Some(id) = line["id"].as_u64()
        {
            self.asks.remove(&id);
            if self.over.len() >= MOST_OVER {
                self.over.pop_front();
            }
            self.over.push_back((id, line["how"].as_str().map(str::to_owned)));
        } else if let Some((id, ask)) = Ask::read(line) {
            self.asks.insert(id, Arc::new(ask));
        }
    }
}

/// The requests of one session as a page has them.
pub struct Asks {
    session: u64,
    sent: HashMap<u64, String>,
}

impl Asks {
    pub fn of(session: u64) -> Self {
        Self { session, sent: HashMap::new() }
    }

    /// What makes the requests the page has those of `held`; none when they are.
    pub fn to(&mut self, held: &Held) -> Option<Value> {
        let now: Vec<(&u64, &Arc<Ask>)> = held.asks.iter().filter(|(_, ask)| ask.session == self.session).collect();
        let how = |id: &u64| held.over.iter().rev().find(|(over, _)| over == id).and_then(|(_, how)| how.clone());
        let gone = self.sent.keys().filter(|id| !now.iter().any(|(there, _)| there == id));
        let over: Vec<Value> = gone.map(|id| json!({ "id": id, "how": how(id) })).collect();
        let new: Vec<Value> = now.iter().filter(|(id, ask)| self.sent.get(id) != Some(&ask.digest)).map(|(_, ask)| ask.shown.clone()).collect();
        self.sent = now.into_iter().map(|(id, ask)| (*id, ask.digest.clone())).collect();
        (!over.is_empty() || !new.is_empty()).then(|| json!({ "type": "asks", "new": new, "over": over }))
    }
}

/// What a page answers with.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Allow,
    /// With the lasting choice of this number, from 1.
    Always(u32),
    /// Refused, with a reason that may be empty.
    Deny(String),
    /// The answers to each question.
    Choose(Vec<Vec<String>>),
}

impl Decision {
    /// The words of `answer ID` that say it; none when it has text that is not to be sent.
    pub fn words(&self) -> Option<Vec<String>> {
        let texts: Vec<&String> = match self {
            Self::Allow | Self::Always(_) => Vec::new(),
            Self::Deny(why) => vec![why],
            Self::Choose(answers) => answers.iter().flatten().collect(),
        };
        let control = |text: &&String| text.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t'));
        if texts.iter().any(control) || texts.iter().map(|t| t.len()).sum::<usize>() > LONGEST_ANSWER {
            return None;
        }
        Some(match self {
            Self::Allow => vec!["allow".into()],
            Self::Always(n) => vec!["always".into(), n.to_string()],
            Self::Deny(why) if why.trim().is_empty() => vec!["deny".into()],
            Self::Deny(why) => vec!["deny".into(), why.clone()],
            // Always as an array: a text that looks like one is not taken for several.
            Self::Choose(answers) => std::iter::once("choose".to_owned()).chain(answers.iter().map(|a| json!(a).to_string())).collect(),
        })
    }

    pub fn word(&self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Always(_) => "always",
            Self::Deny(_) => "deny",
            Self::Choose(_) => "choose",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u64, session: u64, input: Value) -> Value {
        json!({ "event": "pending", "id": id, "session": session, "session_name": "s", "agent": "claude", "tool": "Bash", "input": input,
            "always": ["always allow Bash(make:*)"], "questions": [], "since_ms": 1, "until_ms": 2 })
    }

    fn texts(input: &Value) -> Vec<(String, String)> {
        fields(input).iter().map(|f| (f["name"].as_str().unwrap().to_owned(), f["text"].as_str().unwrap().to_owned())).collect()
    }

    #[test]
    fn all_of_an_input_is_told_in_named_parts() {
        let edits = json!({ "file_path": "/a", "new_string": "n", "old_string": "o", "edits": [{ "oldString": "", "newString": "y\n" }], "at": [1, 2], "none": {}, "a.b c": 1 });
        let own = |all: &[(&str, &str)]| all.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect::<Vec<_>>();
        assert_eq!(
            texts(&edits),
            own(&[
                (r#""a.b c""#, "1"),
                ("at", "[1,2]"),
                ("edits[1].oldString", ""),
                ("edits[1].newString", "y\n"),
                ("file_path", "/a"),
                ("none", "{}"),
                ("old_string", "o"),
                ("new_string", "n"),
            ])
        );
        assert_eq!(texts(&json!("only words")), own(&[("", "only words")]));
        assert_eq!(texts(&json!({ "n": 12345678901234567890u64 })), own(&[("n", "12345678901234567890")]), "not rounded");
    }

    #[test]
    fn an_input_of_very_many_parts_is_told_whole_as_json() {
        let many: Vec<Value> = (0..5000).map(|n| json!({ "n": n })).collect();
        let all = fields(&json!({ "many": many }));
        assert_eq!((all.len(), all[0]["json"].as_bool()), (1, Some(true)));
        assert!(all[0]["text"].as_str().unwrap().contains("4999"));
        let deep = (0..100).fold(json!("end"), |v, _| json!({ "k".repeat(2000): v, "x": 1 }));
        let all = fields(&json!([deep]));
        assert!(all[0]["text"].as_str().unwrap().len() < 2 * LARGEST_FIELDS && all[0]["text"].as_str().unwrap().contains("end"));
    }

    #[test]
    fn a_page_is_told_its_sessions_requests_once_and_how_they_ended() {
        let (mut held, mut page) = (Held::default(), Asks::of(3));
        assert_eq!(page.to(&held), None);
        held.told(&entry(7, 3, json!({ "command": "make" })));
        held.told(&entry(8, 4, json!({ "command": "of another" })));
        let told = page.to(&held).unwrap();
        assert_eq!((told["new"].as_array().unwrap().len(), &told["new"][0]["id"], &told["over"]), (1, &json!(7), &json!([])));
        assert_eq!(page.to(&held), None);
        held.told(&json!({ "event": "over", "id": 7, "how": "allowed" }));
        assert_eq!(page.to(&held).unwrap()["over"], json!([{ "id": 7, "how": "allowed" }]));
        // Back after a hot restart, and then with other content.
        held.told(&entry(7, 3, json!({ "command": "make" })));
        assert_eq!(page.to(&held).unwrap()["new"].as_array().unwrap().len(), 1);
        held.told(&entry(7, 3, json!({ "command": "rm" })));
        assert_eq!(page.to(&held).unwrap()["new"][0]["fields"][0]["text"], "rm");
        assert_eq!(page.to(&Held::default()).unwrap()["over"], json!([{ "id": 7, "how": null }]), "the daemon is gone");
    }

    #[test]
    fn a_request_is_known_again_by_what_it_asks() {
        let digest = |entry: &Value| Ask::read(entry).unwrap().1.digest;
        let first = entry(7, 3, json!({ "command": "make" }));
        let mut same = first.clone();
        (same["session_name"], same["until_ms"]) = (json!("renamed"), json!(9));
        assert_eq!(digest(&first), digest(&same));
        for (key, value) in
            [("session", json!(4)), ("tool", json!("Read")), ("cwd", json!("/other")), ("input", json!({})), ("always", json!([])), ("questions", json!([1]))]
        {
            let mut other = first.clone();
            other[key] = value;
            assert_ne!(digest(&first), digest(&other), "{key}");
        }
    }

    #[test]
    fn the_folder_is_told_short_with_its_end_and_not_when_there_is_none() {
        let told = |cwd: Value| {
            let mut asks = entry(1, 1, json!({}));
            asks["cwd"] = cwd;
            Ask::read(&asks).unwrap().1.shown["cwd"].clone()
        };
        let home = std::env::home_dir().unwrap();
        assert_eq!(told(json!(home.join("a").to_str().unwrap())), json!(format!("~{}a", std::path::MAIN_SEPARATOR)));
        let long = told(json!(format!("/{}/build", "deep/".repeat(100))));
        assert!(long.as_str().unwrap().starts_with('…') && long.as_str().unwrap().ends_with("/build"));
        assert_eq!(long.as_str().unwrap().chars().count(), LONGEST_FOLDER);
        assert_eq!((told(json!(null)), Ask::read(&entry(1, 1, json!({}))).unwrap().1.shown["cwd"].clone()), (json!(null), json!(null)));
    }

    #[test]
    fn a_link_that_lets_a_device_in_is_covered_and_said_to_be() {
        let (_, ask) = Ask::read(&entry(1, 1, json!({ "command": "open http://x/#pair=AbCdEf now" }))).unwrap();
        assert!(ask.covered && ask.shown["covered"] == true && !ask.shown.to_string().contains("AbCdEf"));
        assert!(!Ask::read(&entry(1, 1, json!({ "command": "make" }))).unwrap().1.covered);
        let mut there = entry(1, 1, json!({}));
        there["cwd"] = json!(format!("/http://x/#pair=AbCdEf{}", "/d".repeat(LONGEST_FOLDER / 2 - 2)));
        let (_, ask) = Ask::read(&there).unwrap();
        assert!(ask.covered && !ask.shown.to_string().contains("bCdEf"), "{}", ask.shown);
    }

    #[test]
    fn an_answer_is_the_words_of_the_command() {
        let words = |answer: Value| serde_json::from_value::<Decision>(answer).unwrap().words();
        let own = |all: &[&str]| Some(all.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>());
        assert_eq!(words(json!("allow")), own(&["allow"]));
        assert_eq!(words(json!({ "always": 2 })), own(&["always", "2"]));
        assert_eq!(words(json!({ "deny": " " })), own(&["deny"]));
        assert_eq!(words(json!({ "deny": "--help me" })), own(&["deny", "--help me"]));
        assert_eq!(words(json!({ "choose": [["Red"], [r#"["S"]"#, "M"]] })), own(&["choose", r#"["Red"]"#, r#"["[\"S\"]","M"]"#]));
        assert_eq!(words(json!({ "deny": "a\u{1b}[2J" })), None);
        assert_eq!(words(json!({ "choose": [["x".repeat(LONGEST_ANSWER + 1)]] })), None);
    }
}
