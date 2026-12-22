//! JSON as settings files have it, with comments and commas after the last member, changed in
//! place: an edit writes only the text of what it adds or takes, so the rest of the file,
//! its comments and its layout stay as the user has them.

use std::ops::Range;

use serde_json::Value;

/// Deeper than any settings; a file of brackets alone does not end the program.
const DEEPEST: usize = 100;

#[derive(Debug)]
struct Node {
    span: Range<usize>,
    kind: Kind,
}

#[derive(Debug)]
enum Kind {
    /// Its members: the name and the value. The name's start is the member's.
    Object(Vec<(usize, String, Node)>),
    Array(Vec<Node>),
    Plain(Value),
}

impl Node {
    fn value(&self) -> Value {
        match &self.kind {
            Kind::Object(members) => members.iter().map(|(_, name, node)| (name.clone(), node.value())).collect(),
            Kind::Array(items) => items.iter().map(Self::value).collect(),
            Kind::Plain(value) => value.clone(),
        }
    }

    /// The spans of what it holds.
    fn children(&self) -> Vec<Range<usize>> {
        match &self.kind {
            Kind::Object(members) => members.iter().map(|(start, _, node)| *start..node.span.end).collect(),
            Kind::Array(items) => items.iter().map(|n| n.span.clone()).collect(),
            Kind::Plain(_) => Vec::new(),
        }
    }
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
}

impl Parser<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn wrong<T>(&self, what: &str) -> Result<T, String> {
        let line = self.text[..self.at].matches('\n').count() + 1;
        Err(format!("line {line}: {what}"))
    }

    /// Past the blanks and the comments.
    fn skip(&mut self) -> Result<(), String> {
        loop {
            let blank = self.rest().len() - self.rest().trim_start_matches([' ', '\t', '\r', '\n', '\u{feff}']).len();
            self.at += blank;
            if self.rest().starts_with("//") {
                self.at += self.rest().find('\n').unwrap_or(self.rest().len());
            } else if self.rest().starts_with("/*") {
                match self.rest().find("*/") {
                    Some(end) => self.at += end + 2,
                    None => return self.wrong("a comment that does not end"),
                }
            } else {
                return Ok(());
            }
        }
    }

    fn eats(&mut self, c: char) -> bool {
        let there = self.rest().starts_with(c);
        self.at += if there { c.len_utf8() } else { 0 };
        there
    }

    fn string(&mut self) -> Result<String, String> {
        let bytes = self.rest().as_bytes();
        let mut end = 1;
        while let Some(b) = bytes.get(end) {
            match b {
                b'\\' => end += 2,
                b'"' => {
                    let Ok(text) = serde_json::from_str(&self.rest()[..=end]) else { return self.wrong("not a string of JSON") };
                    self.at += end + 1;
                    return Ok(text);
                }
                _ => end += 1,
            }
        }
        self.wrong("a string that does not end")
    }

    fn node(&mut self, depth: usize) -> Result<Node, String> {
        if depth > DEEPEST {
            return self.wrong("too deep");
        }
        self.skip()?;
        let start = self.at;
        let kind = if self.eats('{') {
            let mut members = Vec::new();
            loop {
                self.skip()?;
                if self.eats('}') {
                    break Kind::Object(members);
                }
                let member = self.at;
                if !self.rest().starts_with('"') {
                    return self.wrong("a member's name was expected");
                }
                let name = self.string()?;
                self.skip()?;
                if !self.eats(':') {
                    return self.wrong("a `:` was expected");
                }
                members.push((member, name, self.node(depth + 1)?));
                self.skip()?;
                if !self.eats(',') && !self.rest().starts_with('}') {
                    return self.wrong("a `,` or a `}` was expected");
                }
            }
        } else if self.eats('[') {
            let mut items = Vec::new();
            loop {
                self.skip()?;
                if self.eats(']') {
                    break Kind::Array(items);
                }
                items.push(self.node(depth + 1)?);
                self.skip()?;
                if !self.eats(',') && !self.rest().starts_with(']') {
                    return self.wrong("a `,` or a `]` was expected");
                }
            }
        } else if self.rest().starts_with('"') {
            Kind::Plain(Value::String(self.string()?))
        } else {
            let end = self.rest().find(|c: char| !(c.is_ascii_alphanumeric() || "+-.".contains(c))).unwrap_or(self.rest().len());
            let Ok(value) = serde_json::from_str(&self.rest()[..end]) else { return self.wrong("not a value of JSON") };
            self.at += end;
            Kind::Plain(value)
        };
        Ok(Node { span: start..self.at, kind })
    }
}

/// A step to a value: a member's name, or a place in an array.
#[derive(Debug, Clone, Copy)]
pub enum Step<'a> {
    Name(&'a str),
    At(usize),
}

/// A settings file's text, which is always one that can be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text(String);

impl Text {
    /// `text`, an empty one as an object with nothing in it; else the line and what is wrong.
    pub fn read(text: &str) -> Result<Self, String> {
        let text = Self(if text.trim().is_empty() { "{}\n".into() } else { text.into() });
        text.parse().map(|_| text)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn value(&self) -> Value {
        self.root().value()
    }

    fn parse(&self) -> Result<Node, String> {
        let mut parser = Parser { text: &self.0, at: 0 };
        let node = parser.node(0)?;
        parser.skip()?;
        if parser.rest().is_empty() { Ok(node) } else { parser.wrong("more than one value") }
    }

    fn root(&self) -> Node {
        self.parse().expect("a text that was read, and edits that keep it one")
    }

    /// The value at `path`. Of members with one name the last counts, as for those who read it.
    fn at<'n>(root: &'n Node, path: &[Step]) -> Option<&'n Node> {
        path.iter().try_fold(root, |node, step| match (&node.kind, step) {
            (Kind::Object(members), Step::Name(name)) => members.iter().rfind(|(_, n, _)| n == name).map(|(_, _, node)| node),
            (Kind::Array(items), Step::At(i)) => items.get(*i),
            _ => None,
        })
    }

    /// The blanks the line of `at` begins with.
    fn indent(&self, at: usize) -> &str {
        let line = &self.0[self.0[..at].rfind('\n').map_or(0, |n| n + 1)..];
        &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
    }

    /// Adds `value` at the end of the object or array at `path`, in an object as `name`.
    pub fn add(&mut self, path: &[Step], name: Option<&str>, value: &Value) {
        let root = self.root();
        let Some(node) = Self::at(&root, path) else { return };
        let children = node.children();
        let close = node.span.end - 1;
        let eol = if self.0.contains("\r\n") { "\r\n" } else { "\n" };
        // One step in, as the file has it from its first line on.
        let step = root.children().first().map(|c| self.indent(c.start)).filter(|i| !i.is_empty()).unwrap_or("  ").to_owned();
        let outer = self.indent(node.span.start).to_owned();
        let inner = children.last().map_or(format!("{outer}{step}"), |c| self.indent(c.start).to_owned());
        let lines = children.first().is_none_or(|first| self.0[node.span.start..first.start].contains('\n'))
            || children.last().is_some_and(|last| self.0[last.end..close].contains('\n'));
        let written = if lines { serde_json::to_string_pretty(value) } else { serde_json::to_string(value) }.unwrap_or_default();
        let written: Vec<String> = written
            .lines()
            .enumerate()
            .map(|(i, line)| {
                let text = line.trim_start_matches(' ');
                if i == 0 { text.to_owned() } else { format!("{inner}{}{text}", step.repeat((line.len() - text.len()) / 2)) }
            })
            .collect();
        let named = name.map(|n| format!("{}: ", Value::from(n))).unwrap_or_default();
        let added = format!("{named}{}", written.join(eol));
        // What follows the last member, a comment too, stays with it.
        let end = self.0[..close].trim_end().len();
        let after = if lines { format!("{eol}{inner}{added}") } else { format!(" {added}") };
        let blanks = if children.is_empty() { format!("{eol}{outer}") } else { self.0[end..close].to_owned() };
        self.0.replace_range(end..close, &format!("{after}{blanks}"));
        if let Some(last) = children.last()
            && self.comma(last.end, end).is_none()
        {
            self.0.insert(last.end, ',');
        }
    }

    /// Where a comma is in `from..to`, between two values, outside the comments.
    fn comma(&self, from: usize, to: usize) -> Option<usize> {
        let mut parser = Parser { text: &self.0[..to], at: from };
        parser.skip().ok()?;
        parser.rest().starts_with(',').then_some(parser.at)
    }

    /// Takes away what is at `path`, with its comma. An object or array left with nothing in it,
    /// no comment either, is closed up.
    pub fn take(&mut self, path: &[Step]) {
        let Some((last, above)) = path.split_last() else { return };
        let root = self.root();
        let Some(node) = Self::at(&root, above) else { return };
        let index = match (&node.kind, last) {
            (Kind::Object(members), Step::Name(name)) => members.iter().rposition(|(_, n, _)| n == name),
            (Kind::Array(items), Step::At(i)) => (*i < items.len()).then_some(*i),
            _ => None,
        };
        let Some(index) = index else { return };
        let children = node.children();
        let (child, open, close) = (children[index].clone(), node.span.start, node.span.end - 1);
        let after = self.comma(child.end, children.get(index + 1).map_or(close, |c| c.start));
        let mut end = after.map_or(child.end, |comma| comma + 1);
        let before = self.0[..child.start].trim_end().len();
        let own_line = self.0[before..child.start].contains('\n');
        let mut start = if own_line { before } else { child.start };
        if own_line {
            // Up to the end of its last line, when nothing else is on it.
            let blanks = self.0[end..].len() - self.0[end..].trim_start_matches([' ', '\t']).len();
            if self.0[end + blanks..].starts_with(['\r', '\n']) {
                end += blanks;
            } else {
                start = child.start;
            }
        } else if self.0[end..].starts_with(' ') && index + 1 < children.len() {
            end += 1;
        }
        // The blanks before it are those after the bracket or the member that is last now.
        let mut close = close - (end - start);
        self.0.replace_range(start..end, "");
        if after.is_none()
            && let Some(previous) = index.checked_sub(1).map(|i| children[i].end)
            && let Some(comma) = self.comma(previous, start)
        {
            self.0.remove(comma);
            close -= 1;
            if !own_line {
                let kept = self.0[..close].strip_suffix(' ').map_or(close, str::len);
                self.0.replace_range(kept..close, "");
            }
        }
        if children.len() == 1 && self.0[open + 1..close].trim().is_empty() {
            self.0.replace_range(open + 1..close, "");
        }
    }

    /// Puts the string `with` in place of the value at `path`.
    pub fn set(&mut self, path: &[Step], with: &str) {
        let root = self.root();
        if let Some(node) = Self::at(&root, path) {
            self.0.replace_range(node.span.clone(), &Value::from(with).to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use Step::{At, Name};

    fn text(text: &str) -> Text {
        Text::read(text).unwrap()
    }

    #[test]
    fn comments_and_last_commas_are_read_over_and_mistakes_have_their_line() {
        let read = text("\u{feff}// a\n{ /* b */ \"x\": [1, -2.5e3, true,], // c\n \"u\": \"\\u00e9//\", }\n// d\n");
        assert_eq!(read.value(), json!({ "x": [1, -2.5e3, true], "u": "é//" }));
        assert_eq!(text("").value(), json!({}));
        for (wrong, line) in [
            ("{\n\"a\": 1\n\"b\": 2}", "line 3"),
            ("{\n\"a", "line 2"),
            ("{} {}", "line 1"),
            ("/* x", "line 1"),
            ("{\"a\": nope}", "line 1"),
            ("[1 2]", "line 1"),
        ] {
            assert!(Text::read(wrong).unwrap_err().starts_with(line), "{wrong:?}: {:?}", Text::read(wrong));
        }
        assert!(Text::read(&"[".repeat(5000)).unwrap_err().contains("too deep"));
    }

    #[test]
    fn what_is_added_and_taken_again_leaves_the_file_as_it_was() {
        for before in [
            "{}\n",
            "{\n  \"model\": \"x\"\n}\n",
            "{\n    \"model\": \"x\" // mine\n    // the end\n}",
            "{\n\t\"a\": {\n\t\t\"b\": 1\n\t}\n}\n",
            "{\r\n  \"model\": \"x\"\r\n}\r\n",
            "{\"model\": \"x\"}",
            "{ \"model\": \"x\" }",
        ] {
            let mut t = text(before);
            t.add(&[], Some("hooks"), &json!({ "Stop": [{ "n": 1 }] }));
            assert_eq!(t.value()["hooks"], json!({ "Stop": [{ "n": 1 }] }), "{}", t.as_str());
            t.take(&[Name("hooks")]);
            assert_eq!(t.as_str(), before);
        }
    }

    #[test]
    fn what_is_added_is_written_as_the_file_is() {
        let mut t = text("{\n    \"hooks\": {\n        \"Stop\": [\n            1 // one\n        ],\n    },\n}\n");
        t.add(&[Name("hooks"), Name("Stop")], None, &json!({ "a": [2] }));
        t.add(&[Name("hooks")], Some("End"), &json!([]));
        let expected = "{\n    \"hooks\": {\n        \"Stop\": [\n            1, // one\n            {\n                \"a\": [\n                    2\n                ]\n            }\n        ],\n        \"End\": []\n    },\n}\n";
        assert_eq!(t.as_str(), expected);
        let mut t = text("{ \"a\": [1] }");
        t.add(&[Name("a")], None, &json!({ "b": 2 }));
        assert_eq!(t.as_str(), "{ \"a\": [1, {\"b\":2}] }");
    }

    #[test]
    fn taking_leaves_the_neighbours_and_their_comments() {
        let mut t = text("{\n  // first\n  \"a\": 1,\n  // second\n  \"b\": 2, // of b\n  \"c\": [1, 2, 3]\n}\n");
        t.take(&[Name("c"), At(1)]);
        t.take(&[Name("a")]);
        assert_eq!(t.as_str(), "{\n  // first\n  // second\n  \"b\": 2, // of b\n  \"c\": [1, 3]\n}\n");
        t.take(&[Name("c"), At(1)]);
        t.take(&[Name("c"), At(0)]);
        assert_eq!(t.as_str(), "{\n  // first\n  // second\n  \"b\": 2, // of b\n  \"c\": []\n}\n");
        t.take(&[Name("c")]);
        t.take(&[Name("b")]);
        assert_eq!(t.value(), json!({}), "{}", t.as_str());
        assert!(t.as_str().contains("// of b") && t.as_str().contains("// second"));
        t.take(&[Name("none"), Name("b")]);
    }

    #[test]
    fn of_two_members_with_one_name_the_last_is_meant() {
        let mut t = text("{\"a\": [1], \"a\": [2]}");
        t.set(&[Name("a"), At(0)], "x\"");
        assert_eq!(t.as_str(), "{\"a\": [1], \"a\": [\"x\\\"\"]}");
        assert_eq!(t.value(), json!({ "a": ["x\""] }));
    }
}
