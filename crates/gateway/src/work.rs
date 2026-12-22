//! New work from a device: an agent started with an instruction in a project the user allowed.
//! `slc` (subline-code) does it, when it is installed: it keeps the list of what is allowed,
//! knows how each agent is started and makes the worktree. This only passes on what was chosen.

use std::{
    io::{self, Write},
    sync::Arc,
    time::Duration,
};

use hyper::{Request, Response, StatusCode, body::Incoming};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    changes::covered,
    server::{Body, Server, body, json_of, refused, said},
    store::Device,
    terminal::Terminal,
};

const PROGRAM: &str = "slc";
/// A worktree of a large project takes its time.
const STARTS_WITHIN: Duration = Duration::from_secs(5 * 60);
/// The longest instruction and branch, in bytes.
const TEXT: usize = 32 * 1024;
const BRANCH: usize = 200;

/// Why `slc` did not do what it was asked.
pub enum Trouble {
    Missing,
    /// In its words.
    Said(String),
    /// It may or may not have done it.
    Unknown(io::Error),
}

impl Trouble {
    pub fn said(&self) -> String {
        match self {
            Self::Missing => "slc (subline-code) is not installed, and it is what starts agents".into(),
            Self::Said(why) => why.clone(),
            Self::Unknown(e) => format!("slc: {e}"),
        }
    }

    fn response(self) -> Response<Body> {
        match self {
            Self::Missing => refused(StatusCode::CONFLICT, "slc"),
            Self::Said(why) => json_of(StatusCode::CONFLICT, &json!({ "refused": "work", "said": why })),
            Self::Unknown(e) => crate::server::failed(&e),
        }
    }
}

impl Terminal {
    async fn slc(&self, args: &[&str], input: &str, within: Duration) -> Result<Value, Trouble> {
        let ended = self.run_program(PROGRAM.as_ref(), args, input, within).await.map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => Trouble::Missing,
            _ => Trouble::Unknown(e),
        })?;
        match ended.code {
            Some(0) => serde_json::from_str(&ended.out).map_err(|e| Trouble::Unknown(e.into())),
            Some(_) => Err(Trouble::Said(said(ended.error.trim_start_matches("Error: "), "it failed"))),
            None => Err(Trouble::Unknown(io::Error::other("it was ended"))),
        }
    }

    /// Where an agent may be started, and which, as `slc` lists it.
    pub async fn projects(&self) -> Result<Value, Trouble> {
        let list = self.slc(&["phone", "projects", "--json"], "", crate::terminal::ENDS_WITHIN).await?;
        if list.as_array().is_some_and(Vec::is_empty) {
            return Err(Trouble::Said("no project is allowed. On the computer: slc phone projects add FOLDER".into()));
        }
        Ok(list)
    }
}

/// `value` with every text in it as a page may be given it.
fn shown(value: &Value) -> Value {
    match value {
        Value::String(text) => covered(text).into(),
        Value::Array(all) => all.iter().map(shown).collect(),
        Value::Object(all) => Value::Object(all.iter().map(|(k, v)| (k.clone(), shown(v))).collect()),
        other => other.clone(),
    }
}

impl Server {
    /// Tells a device what it may start.
    pub async fn projects(&self, request: Request<Incoming>, device: &Device) -> Response<Body> {
        if !self.may.and(device.may).start {
            return refused(StatusCode::FORBIDDEN, "start");
        }
        if let Err(response) = body::<Value>(request).await {
            return response;
        }
        match self.terminal.projects().await {
            Ok(list) => json_of(StatusCode::OK, &json!({ "projects": shown(&list) })),
            Err(why) => why.response(),
        }
    }

    /// Starts an agent for a device.
    pub async fn start(self: Arc<Self>, request: Request<Incoming>, device: &Device) -> Response<Body> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Work {
            /// The project and its agent, by the word `slc` gave them.
            project: String,
            /// A new one, with a worktree of its own.
            branch: Option<String>,
            text: String,
        }
        if !self.may.and(device.may).start {
            return refused(StatusCode::FORBIDDEN, "start");
        }
        let Work { project, branch, text } = match body(request).await {
            Ok(work) => work,
            Err(response) => return response,
        };
        let word = |w: &str| !w.is_empty() && w.len() <= 64 && w.bytes().all(|b| b.is_ascii_alphanumeric());
        let named = |b: &str| !b.is_empty() && b.len() <= BRANCH && !b.starts_with('-') && !b.chars().any(|c| c.is_control() || c.is_whitespace());
        if !word(&project) || text.trim().is_empty() || text.len() > TEXT {
            return refused(StatusCode::BAD_REQUEST, "work");
        }
        if text.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t')) {
            return refused(StatusCode::BAD_REQUEST, "control");
        }
        if branch.as_deref().is_some_and(|b| !named(b)) {
            return refused(StatusCode::BAD_REQUEST, "branch");
        }
        // A task of its own, as with what is typed: a phone that goes does not end it half done.
        let device = device.id;
        let started = tokio::spawn(async move {
            // One after another, so that a second press finds the branch of the first.
            let _turn = self.starting.lock().await;
            if !self.store.holds(device) {
                return Ok(None);
            }
            let mut args = vec!["phone", "start", &project, "--json"];
            args.extend(branch.iter().flat_map(|b| ["--branch", b.as_str()]));
            let begun = self.terminal.slc(&args, &text, STARTS_WITHIN).await?;
            // The terminal it runs in may be gone; the agent is started.
            let _ = writeln!(io::stdout(), "Device {device} started an agent in session {}", begun["session"]);
            Ok(Some(begun))
        });
        match started.await.unwrap_or_else(|e| Err(Trouble::Unknown(io::Error::other(e)))) {
            Ok(Some(begun)) => json_of(StatusCode::OK, &json!({ "session": begun["session"], "notes": shown(&begun["notes"]) })),
            Ok(None) => refused(StatusCode::UNAUTHORIZED, "device"),
            Err(why) => why.response(),
        }
    }
}
