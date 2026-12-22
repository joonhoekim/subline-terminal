//! What the CLI's unit tests share: sessions as the daemon lists them, and a repository as git
//! lays it out.

use std::path::{Path, PathBuf};

use subline_terminal_core::worktree::real;
use subline_terminal_proto::{Activity, SessionId, SessionInfo, Status};

pub fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("subline-terminal-status-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    real(&dir)
}

/// A repository at `dir/main` with a linked worktree at `dir/wt`, as git lays them out.
pub fn repo(dir: &Path) {
    std::fs::create_dir_all(dir.join("main/.git/worktrees/wt")).unwrap();
    std::fs::create_dir_all(dir.join("main/src")).unwrap();
    std::fs::create_dir_all(dir.join("wt/src")).unwrap();
    std::fs::write(dir.join("wt/.git"), format!("gitdir: {}\n", dir.join("main/.git/worktrees/wt").display())).unwrap();
    std::fs::write(dir.join("main/.git/worktrees/wt/commondir"), "../..\n").unwrap();
}

pub fn session(id: u64, cwd: &Path, program: Option<&str>, status: Option<Activity>) -> SessionInfo {
    SessionInfo {
        name: format!("s{id}"),
        title: String::new(),
        attached: 0,
        ended: None,
        active_ms: 0,
        used_ms: 0,
        unseen: false,
        bell: false,
        cwd: Some(cwd.to_string_lossy().into_owned()),
        program: program.map(str::to_owned),
        id: SessionId(id),
        status: status.map(|state| Status { state, note: String::new(), since_ms: 0 }),
        notified_ms: 0,
        progress: None,
        parent: None,
        tail: Vec::new(),
        folded: false,
        pid: None,
        dir: None,
        said_ms: None,
        told: None,
        hook_ms: None,
        agents: Vec::new(),
        locks: Vec::new(),
        permissions: Vec::new(),
        taken_ms: None,
        background: None,
        muted: false,
        out_of_memory: false,
    }
}
