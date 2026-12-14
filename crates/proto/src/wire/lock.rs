//! Locks on resources the daemon's clients share, by name (`subline-terminal lock`).

use serde::{Deserialize, Serialize};

use super::SessionId;
#[cfg(doc)]
use super::{Notice, Request, SessionInfo};

/// Who holds a lock or waits for it: a client connection that asked with [`Request::Lock`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Locker {
    /// The session the asking program runs in; none outside a session.
    pub session: Option<SessionId>,
    /// The asking process.
    pub pid: u32,
    /// What it runs while it holds the lock, as a command line.
    pub command: String,
    /// Milliseconds since the Unix epoch it took the lock, or began to wait for it.
    pub since_ms: u64,
}

/// A lock someone holds: the answer to [`Request::Locks`] has one for each.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockInfo {
    pub name: String,
    pub holder: Locker,
    /// Those waiting for it, in the order they take it.
    pub waiters: Vec<Locker>,
}

/// A lock a program in a session holds or waits for ([`SessionInfo::locks`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionLock {
    pub name: String,
    /// Milliseconds since the Unix epoch it took the lock, or began to wait for it.
    pub since_ms: u64,
    /// Who holds it while the session waits for it; none while the session holds it.
    pub holder: Option<Locker>,
}
