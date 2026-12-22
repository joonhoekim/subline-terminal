//! A hot restart, becoming a newer daemon without losing a session: the sessions' state goes
//! into a memfd, the PTY fds and the listening socket are kept open, and this process execs
//! the new program with `--resume STATE LISTENER`. It keeps the PID, so the programs stay its
//! children.

mod exec;
mod state;

pub(crate) use exec::{abandon, exec, read_state};
pub(crate) use state::{Saved, SavedDraft, SavedLife, SavedLock, SavedLocker, SavedPictures, SavedProgram, SavedSession, SavedTold};
