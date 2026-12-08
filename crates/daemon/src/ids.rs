//! The numbers the daemon tells things apart by, each a type of its own so that one is not
//! taken for another. The protocol and the state an upgrade hands over carry them as `u64`.

use std::fmt;

/// A session's number, which it keeps under any name, through a respawn and an upgrade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct SessionId(pub(crate) u64);

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A connection's number, in the order they were accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ClientId(pub(crate) u64);

/// The number a program's terminal and reader tell their events with. A session's first
/// program has the session's own; one that replaces it has a new one, so that what the
/// reader of the program before still tells is not taken as its.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Source(pub(crate) u64);

impl Source {
    /// That of a session's first program, and of its program after an upgrade.
    pub(crate) fn of(session: SessionId) -> Self {
        Self(session.0)
    }
}

/// The number a window is asked with to show a session beside another, and answers with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Ticket(pub(crate) u64);
