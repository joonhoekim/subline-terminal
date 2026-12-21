//! Only the surrounding review document knows this opening's reply token.
//! The command and the viewer exchange data in the existing private cache.

use super::{shell, waiting};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

const LIMIT: u64 = 1024 * 1024;

#[derive(Clone)]
pub struct Question {
    document: Arc<str>,
    token: String,
    request: PathBuf,
}

impl Question {
    pub(super) fn open(request: PathBuf) -> io::Result<Self> {
        let source = fs::read_to_string(&request)?;
        let (title, body) = source.split_once('\n').ok_or(io::ErrorKind::InvalidData)?;
        let key = tempfile::Builder::new().prefix("").rand_bytes(32).tempfile_in(request.parent().unwrap())?;
        let token = key.path().file_name().unwrap().to_string_lossy().into_owned();
        let document = shell(title, body).replace("@@KEY@@", &token).into();
        Ok(Self { document, token, request })
    }

    /// The title bar has the same request key as the row links, without
    /// their layout fragment. Reuse that document to preserve edits.
    pub fn anchored_at(&self, link: &str) -> bool {
        subline_terminal_proto::web_key(link).is_some_and(|key| self.request.file_name().is_some_and(|name| name == key))
    }

    pub fn html(&self) -> &str {
        &self.document
    }

    /// A second window, a closed request and messages from the embedded
    /// document cannot replace the command's first answer.
    pub fn submit(&self, message: &str) -> bool {
        self.record(message).is_ok()
    }

    fn record(&self, message: &str) -> io::Result<()> {
        let invalid = io::ErrorKind::InvalidData;
        if message.len() as u64 > LIMIT + 128 {
            return Err(invalid.into());
        }
        let data: serde_json::Value = serde_json::from_str(message)?;
        if data["key"].as_str() != Some(&self.token) || !waiting(&self.request) {
            return Err(invalid.into());
        }
        let body = match data["action"].as_str() {
            Some("submit") => serde_json::to_vec(data.get("value").ok_or(invalid)?)?,
            Some("cancel") => Vec::new(),
            _ => return Err(invalid.into()),
        };
        if body.len() as u64 > LIMIT {
            return Err(invalid.into());
        }
        let mut result = tempfile::NamedTempFile::new_in(self.request.parent().unwrap())?;
        result.write_all(&body)?;
        result.persist_noclobber(self.request.with_extension("answer"))?;
        Ok(())
    }
}

pub(super) fn wait(request: &Path, timeout: Duration) -> io::Result<Option<serde_json::Value>> {
    let answer = request.with_extension("answer");
    let start = Instant::now();
    loop {
        match answer.symlink_metadata() {
            Ok(meta) if meta.is_file() && meta.len() <= LIMIT => {
                let mut body = Vec::new();
                fs::File::open(&answer)?.take(LIMIT + 1).read_to_end(&mut body)?;
                if body.len() as u64 > LIMIT {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                return if body.is_empty() { Ok(None) } else { Ok(Some(serde_json::from_slice(&body)?)) };
            }
            Ok(_) => return Err(io::ErrorKind::InvalidData.into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
        let remaining = timeout.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(100).min(remaining));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_one_live_view_can_answer_and_the_result_is_data() {
        let temp = tempfile::tempdir().unwrap();
        let (owner, _) = super::super::request(temp.path(), "Title", "<h1>Body</h1>").unwrap();
        let path = owner.path().to_owned();
        let a = Question::open(path.clone()).unwrap();
        let b = Question::open(path.clone()).unwrap();
        assert_ne!(a.token, b.token);
        assert!(a.anchored_at(&format!("slt-web:{}#1/10", path.file_name().unwrap().to_string_lossy())));
        assert!(!a.anchored_at("slt-web:abcdefghijklmnopqrstuvwx.wait#1/10"));
        let cancel = json!({"key":a.token,"action":"cancel"}).to_string();
        assert!(!b.submit(&cancel));
        assert!(!a.submit("bad data"));
        assert!(!a.submit(&json!({"key":a.token,"action":"submit"}).to_string()));
        let value = json!({"selection":[1,2],"note":"$HOME\n\u{1b}[31m"});
        assert!(a.submit(&json!({"key":a.token,"action":"submit","value":value}).to_string()));
        assert!(!a.submit(&cancel));
        assert!(!b.submit(&json!({"key":b.token,"action":"cancel"}).to_string()));
        assert_eq!(wait(&path, Duration::ZERO).unwrap(), Some(value));
        drop(owner);
        fs::remove_file(path.with_extension("answer")).unwrap();
        assert!(!a.submit(&cancel));
    }

    #[test]
    fn null_cancel_and_timeout_are_distinct() {
        let temp = tempfile::tempdir().unwrap();
        for action in ["cancel", "submit"] {
            let (owner, _) = super::super::request(temp.path(), "Title", "<p>Body").unwrap();
            let path = owner.path();
            let question = Question::open(path.to_owned()).unwrap();
            assert_eq!(wait(path, Duration::ZERO).unwrap_err().kind(), io::ErrorKind::TimedOut);
            assert!(!question.submit(&"x".repeat(LIMIT as usize + 129)));
            assert!(question.submit(&json!({"action":action,"key":question.token,"value":null}).to_string()));
            assert_eq!(wait(path, Duration::ZERO).unwrap(), (action == "submit").then_some(serde_json::Value::Null));
        }
    }
}
