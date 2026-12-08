//! The numbers the daemon tells things apart by, each a type of its own so that one is not
//! taken for another. Those a client is told are the protocol's; the state a hot restart hands
//! over carries them as `u64`.

pub(crate) use subline_terminal_proto::{SessionId, Ticket};

/// A connection's number, in the order they were accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ClientId(pub(crate) u64);

/// The number a program's terminal and reader tell their events with. A session's first
/// program has the session's own; one that replaces it has a new one, so that what the
/// reader of the program before still tells is not taken as its.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Source(pub(crate) u64);

impl Source {
    /// That of a session's first program, and of its program after a hot restart.
    pub(crate) fn of(session: SessionId) -> Self {
        Self(session.0)
    }
}
