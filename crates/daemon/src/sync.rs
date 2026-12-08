//! Locking what the daemon's threads share.

use std::sync::{Mutex, MutexGuard};

/// The lock, taken even when a thread panicked holding it: a panic answering one client leaves
/// the other sessions served, not every thread after it.
pub(crate) fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}
