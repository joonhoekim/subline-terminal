//! `names`: names that no session has, for sessions whose work gives them none.

use super::{Result, proto};

/// Prints `count` names that no session has, one to a line.
pub fn print_names(count: usize) -> Result<()> {
    let sessions = match super::connect_to_running()? {
        Some(mut daemon) => super::sessions(&mut daemon)?,
        None => Vec::new(),
    };
    for name in proto::names::free(count, |name| sessions.iter().any(|s| s.name == name))? {
        println!("{name}");
    }
    Ok(())
}
