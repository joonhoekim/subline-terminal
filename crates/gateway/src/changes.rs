//! What a page is sent of the sessions and of a screen: only what changed since it was last
//! sent them.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::{qr, store::IN_LINK};

/// The fields of a session of `ls --json` the page shows. The rest (conversations, the commands
/// that open them again) stays on this machine.
const SHOWN: &[&str] = &[
    "id",
    "name",
    "title",
    "state",
    "exit_code",
    "cwd",
    "dir",
    "branch",
    "program",
    "unseen",
    "bell",
    "progress",
    "status",
    "tail",
    "depth",
    "folded",
    "permissions",
    "display_state",
    "display_inferred",
];

/// The time since the last output is shown in minutes: a program that writes does not have the
/// session sent again for each second of it.
const ACTIVE_EACH_MS: u64 = 10_000;

/// Characters that turn the direction of the text around them: with them a command that waits to
/// be allowed reads as another.
fn turns(c: char) -> bool {
    matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// `text` with the token of a link that lets a device in covered: a device that only reads would
/// let itself in again as one that types.
pub fn covered(text: &str) -> String {
    let Some((before, after)) = text.split_once(IN_LINK) else { return text.to_owned() };
    let end = after.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).unwrap_or(after.len());
    format!("{before}{IN_LINK}{}{}", "•".repeat(end), covered(&after[end..]))
}

/// A field of a session as a page is given it.
fn told(value: &Value) -> Value {
    match value {
        Value::String(text) => covered(&text.replace(turns, "")).into(),
        Value::Array(all) => all.iter().map(told).collect(),
        Value::Object(all) => Value::Object(all.iter().map(|(key, value)| (key.clone(), told(value))).collect()),
        other => other.clone(),
    }
}

/// `screen` without the links that let a device in, and their codes.
fn without_links(mut screen: Value) -> Value {
    let rows = screen["rows"].as_array_mut().into_iter().flatten();
    for run in rows.filter_map(|row| row["runs"].as_array_mut()).flatten() {
        let Some(text) = run["text"].as_str() else { continue };
        let linked = run["link"].as_str().is_some_and(|link| link.contains(IN_LINK));
        let text = match () {
            () if linked => "•".repeat(text.chars().count()),
            () if qr::drew(run) => " ".repeat(text.chars().count()),
            () if text.contains(IN_LINK) => covered(text),
            () => continue,
        };
        run["text"] = text.into();
        if linked && let Some(run) = run.as_object_mut() {
            run.remove("link");
        }
    }
    screen
}

fn shown(session: &Value) -> Value {
    let mut out: serde_json::Map<String, Value> = SHOWN.iter().map(|&key| (key.to_owned(), told(&session[key]))).collect();
    // The page writes out what turns the text of a name: left out, a name would pass for another.
    for name in ["name", "title"] {
        if let Some(text) = session[name].as_str() {
            out.insert(name.into(), covered(text).into());
        }
    }
    out.insert("active_ms".into(), (session["active_ms"].as_u64().unwrap_or(0) / ACTIVE_EACH_MS * ACTIVE_EACH_MS).into());
    out.into()
}

/// The sessions as a page has them.
#[derive(Default)]
pub struct Sessions {
    order: Option<Vec<u64>>,
    sent: HashMap<u64, Value>,
}

impl Sessions {
    /// What makes the sessions the page has those of `list`; none when they are.
    pub fn to(&mut self, list: &Value) -> Option<Value> {
        let mut list: Vec<&Value> = list.as_array().into_iter().flatten().collect();
        list.sort_by_key(|s| s["row"].as_u64());
        let now: Vec<(u64, Value)> = list.into_iter().filter_map(|s| Some((s["id"].as_u64()?, shown(s)))).collect();
        let order: Vec<u64> = now.iter().map(|(id, _)| *id).collect();
        let changed: Vec<Value> = now.iter().filter(|(id, s)| self.sent.get(id) != Some(s)).map(|(_, s)| s.clone()).collect();
        if changed.is_empty() && self.order.as_ref() == Some(&order) {
            return None;
        }
        self.sent = now.into_iter().collect();
        self.order = Some(order.clone());
        Some(json!({ "type": "sessions", "order": order, "changed": changed }))
    }
}

/// A screen as a page has it.
#[derive(Default)]
pub struct Screen {
    sent: Option<Value>,
}

fn rows(screen: &Value) -> &[Value] {
    screen["rows"].as_array().map_or(&[], Vec::as_slice)
}

impl Screen {
    /// What makes the screen the page has `new`: how many rows to take off its top, how many
    /// there are then, and the rows that are others. None when it has it.
    pub fn to(&mut self, new: &Value) -> Option<Value> {
        let new = without_links(new.clone());
        if self.sent.as_ref() == Some(&new) {
            return None;
        }
        let was = self.sent.as_ref().filter(|was| was["cols"] == new["cols"]);
        let (old, now) = (was.map_or(&[][..], rows), rows(&new));
        let gone = scrolled(old, now);
        let changed: Vec<Value> = now.iter().enumerate().filter(|(i, row)| old.get(gone + i) != Some(row)).map(|(i, row)| json!([i, row])).collect();
        let message = json!({
            "type": "screen",
            "whole": was.is_none(),
            "cols": new["cols"],
            "first": new["first"],
            "full_screen": new["full_screen"],
            "cursor": new["cursor"],
            "gone": gone,
            "count": now.len(),
            "rows": changed,
        });
        self.sent = Some(new);
        Some(message)
    }
}

/// How many rows of `old` new output pushed off the top to make `new`: 0 unless enough of what
/// is left says so.
fn scrolled(old: &[Value], new: &[Value]) -> usize {
    let same = |gone: usize| old[gone..].iter().zip(new).filter(|(a, b)| a == b).count();
    let in_place = same(0);
    if in_place * 2 >= old.len().min(new.len()) {
        return 0;
    }
    // Rows change at the bottom, where a program draws its input: the upper half of what is
    // left has to be the same, and to have something on it.
    let empty = |row: &Value| row["runs"].as_array().is_none_or(Vec::is_empty);
    let fits = |gone: &usize| {
        let left = (old.len() - gone).min(new.len());
        let upper = left.div_ceil(2);
        let (a, b) = (&old[*gone..gone + upper], &new[..upper]);
        a == b && a.iter().any(|row| !empty(row))
    };
    (1..old.len()).find(fits).filter(|&gone| same(gone) > in_place).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(text: &str) -> Value {
        json!({ "runs": if text.is_empty() { json!([]) } else { json!([{ "text": text }]) } })
    }

    fn screen(texts: &[&str]) -> Value {
        json!({ "cols": 80, "first": 0, "full_screen": false, "cursor": null, "rows": texts.iter().map(|t| row(t)).collect::<Vec<_>>() })
    }

    /// What a page that follows the messages has.
    fn follow(steps: &[&[&str]]) -> Vec<Value> {
        let (mut sent, mut page, mut messages) = (Screen::default(), Vec::<Value>::new(), Vec::new());
        for step in steps {
            let new = screen(step);
            let Some(m) = sent.to(&new) else { continue };
            if m["whole"] == true {
                page.clear();
            }
            page.drain(..m["gone"].as_u64().unwrap() as usize);
            page.resize(m["count"].as_u64().unwrap() as usize, Value::Null);
            for change in m["rows"].as_array().unwrap() {
                page[change[0].as_u64().unwrap() as usize] = change[1].clone();
            }
            assert_eq!(page, rows(&new), "{m}");
            messages.push(m);
        }
        messages
    }

    #[test]
    fn a_row_that_changes_is_sent_alone_and_nothing_when_none_does() {
        let m = follow(&[&["a", "b", "c"], &["a", "b", "c"], &["a", "x", "c"], &["a", "x"], &[], &["n"]]);
        assert_eq!(m.len(), 5);
        assert_eq!((&m[1]["rows"], &m[1]["whole"], &m[1]["gone"]), (&json!([[1, row("x")]]), &json!(false), &json!(0)));
    }

    #[test]
    fn rows_that_scrolled_are_not_sent_again() {
        let m = follow(&[&["1", "2", "3", "4", "5", "6", "> "], &["3", "4", "5", "6", "7", "8", "> "], &["3", "4", "5", "6", "7", "8", "> hi"]]);
        assert_eq!((&m[1]["gone"], &m[1]["rows"]), (&json!(2), &json!([[4, row("7")], [5, row("8")], [6, row("> ")]])));
        assert_eq!((&m[2]["gone"], &m[2]["rows"]), (&json!(0), &json!([[6, row("> hi")]])));
    }

    #[test]
    fn another_screen_is_sent_as_it_is() {
        follow(&[&["a", "", "", "b"], &["", "", "c", "d"], &["x", "y", "z", "w"], &["w", "y", "z", "x"]]);
    }

    #[test]
    fn a_link_that_lets_a_device_in_is_not_shown() {
        let token = "AbC-_0123456789abcdefg";
        let link = format!("http://127.0.0.1:7780/#pair={token}");
        let code = json!({ "text": "█▀▄ ", "fg": 16, "bg": 231 });
        let runs = json!([
            // Wrapped anywhere, its pieces are known by the link they are of.
            { "text": &link[..40], "link": link },
            { "text": &link[40..], "link": link },
            code,
            { "text": format!("a {link}, b") },
            { "text": "█▀▄ ", "fg": 2 },
            { "text": "see", "link": "https://a.b" },
        ]);
        let m = Screen::default().to(&json!({ "cols": 80, "rows": [{ "runs": runs }] })).unwrap();
        let sent = m.to_string();
        assert!(!sent.contains(token) && !sent.contains(&token[12..]), "{sent}");
        let runs = &m["rows"][0][1]["runs"];
        assert_eq!((&runs[2]["text"], &runs[4]["text"], &runs[5]["link"]), (&json!("    "), &json!("█▀▄ "), &json!("https://a.b")));
        assert_eq!(runs[3]["text"], format!("a http://127.0.0.1:7780/#pair={}, b", "•".repeat(token.len())));
        let list = Sessions::default().to(&json!([{ "id": 1, "row": 0, "tail": [link] }])).unwrap();
        assert!(!list.to_string().contains(token));
    }

    #[test]
    fn what_a_session_waits_for_reads_in_the_order_it_was_written() {
        let s = json!({ "id": 1, "row": 0, "name": "\u{2067}a\u{2069}", "status": { "state": "waiting", "note": "rm \u{202e}txt.eliforp" }, "tail": ["\u{200f}한글 אב"] });
        let sent = Sessions::default().to(&json!([s])).unwrap();
        let s = &sent["changed"][0];
        assert_eq!((&s["status"]["note"], &s["tail"]), (&json!("rm txt.eliforp"), &json!(["한글 אב"])));
        assert_eq!(s["name"], "\u{2067}a\u{2069}", "the page writes it out");
    }

    #[test]
    fn sessions_come_in_the_trees_order_and_only_those_changed() {
        let s = |id: u64, row: u64, name: &str| json!({ "id": id, "row": row, "name": name, "active_ms": 12_345, "agents": ["private"] });
        let mut sessions = Sessions::default();
        let first = sessions.to(&json!([s(1, 0, "a"), s(2, 2, "b"), s(3, 1, "c")])).unwrap();
        assert_eq!((&first["order"], first["changed"].as_array().unwrap().len()), (&json!([1, 3, 2]), 3));
        assert_eq!((&first["changed"][0]["active_ms"], first["changed"][0].get("agents")), (&json!(10_000), None));
        assert_eq!(sessions.to(&json!([s(1, 0, "a"), s(2, 2, "b"), s(3, 1, "c")])), None);
        let renamed = sessions.to(&json!([s(1, 0, "a"), s(3, 1, "d")])).unwrap();
        assert_eq!((&renamed["order"], &renamed["changed"][0]["name"]), (&json!([1, 3]), &json!("d")));
        assert_eq!(Sessions::default().to(&json!([])).unwrap()["order"], json!([]), "that there are none is told");
    }
}
