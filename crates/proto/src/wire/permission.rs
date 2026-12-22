//! Permissions and questions an agent waits for in a session, which a client may answer in the
//! user's place (`subline-terminal permissions`, `answer`).

use serde::{Deserialize, Serialize};

use super::SessionId;
#[cfg(doc)]
use super::{Notice, Request};

/// The longest the daemon holds a request ([`Request::Permission`]), in milliseconds: less
/// than the 10 minutes Claude Code gives a hook, so that the hook ends before it is ended.
pub const PERMISSION_MS: u64 = 570_000;

/// What an agent's hook asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Permission {
    pub session: SessionId,
    /// The agent's command name (`claude`).
    pub agent: String,
    /// The tool it wants to use, as the agent names it.
    pub tool: String,
    /// What it wants to use it with, as JSON.
    pub input: String,
    /// The agent's own lasting choices ("always allow…"), in words; empty when it has none.
    pub always: Vec<String>,
    /// What it asks the user, for a tool that asks: answered with [`Decision::Choose`].
    pub questions: Vec<Question>,
    /// The folder it is to run in, as the agent's hook was told; none when it was told none.
    pub cwd: Option<String>,
}

/// A question of an agent, answered with one of its options, or with other words where it takes them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub text: String,
    /// A word or two for what it is about; may be empty.
    pub header: String,
    pub options: Vec<Choice>,
    /// Several options may be chosen.
    pub several: bool,
    /// Words that are none of its options are an answer too.
    pub other: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub label: String,
    pub description: String,
}

/// A request held until it is answered or over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    /// Its number, never another request's while the sessions live.
    pub id: u64,
    pub asked: Permission,
    /// The name of the session it is of.
    pub name: String,
    /// Milliseconds since the Unix epoch it was asked, and when it is let go.
    pub since_ms: u64,
    pub until_ms: u64,
}

/// An answer to a [`Pending`] request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Decision {
    Allow,
    /// Allowed, with the lasting choice of this place in [`Permission::always`].
    Always(u32),
    /// Refused, with a reason for the agent; may be empty.
    Deny(String),
    /// The answer to each of [`Permission::questions`]: labels, or other words.
    Choose(Vec<Vec<String>>),
}

/// How a request ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Over {
    /// Answered with a [`Decision`].
    Allowed,
    Always,
    Denied,
    Chosen,
    /// Answered in the agent, or the agent went on without an answer.
    Elsewhere,
    /// Nobody answered in time.
    Expired,
    /// Its session or its program ended.
    Ended,
}

impl Over {
    pub fn word(self) -> &'static str {
        match self {
            Self::Allowed => "allowed",
            Self::Always => "always",
            Self::Denied => "denied",
            Self::Chosen => "chosen",
            Self::Elsewhere => "elsewhere",
            Self::Expired => "expired",
            Self::Ended => "ended",
        }
    }
}
