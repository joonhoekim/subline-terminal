//! The git working tree a folder is in, read from git's own files.

use std::path::{Path, PathBuf};

/// A git working tree: its top folder, its own git folder, and the repository's, which a
/// linked worktree shares with the main one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tree {
    pub root: PathBuf,
    pub(crate) git: PathBuf,
    pub repo: PathBuf,
}

impl Tree {
    /// The branch checked out, else the commit, short.
    pub fn branch(&self) -> Option<String> {
        let head = std::fs::read_to_string(self.git.join("HEAD")).ok()?;
        let head = head.trim();
        Some(match head.strip_prefix("ref: ") {
            Some(r) => r.strip_prefix("refs/heads/").unwrap_or(r).to_owned(),
            None => head.chars().take(7).collect(),
        })
    }
}

/// The working tree `dir` is in, by the `.git` found going up.
pub fn tree(dir: &Path) -> Option<Tree> {
    for at in dir.ancestors() {
        let git = at.join(".git");
        if git.is_dir() {
            return Some(Tree { root: real(at), git: real(&git), repo: real(&git) });
        }
        if git.is_file() {
            let text = std::fs::read_to_string(&git).ok()?;
            let gitdir = at.join(text.strip_prefix("gitdir:")?.trim());
            let common = std::fs::read_to_string(gitdir.join("commondir")).map_or_else(|_| gitdir.clone(), |c| gitdir.join(c.trim()));
            return Some(Tree { root: real(at), git: real(&gitdir), repo: real(&common) });
        }
    }
    None
}

/// `p` with its links followed, as a tree's folders are; itself when it cannot be read.
pub fn real(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("subline-terminal-worktree-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        real(&dir)
    }

    /// A repository at `dir/main` with a linked worktree at `dir/wt`, as git lays them out.
    fn repo(dir: &Path) {
        std::fs::create_dir_all(dir.join("main/.git/worktrees/wt")).unwrap();
        std::fs::create_dir_all(dir.join("main/src")).unwrap();
        std::fs::create_dir_all(dir.join("wt/src")).unwrap();
        std::fs::write(dir.join("wt/.git"), format!("gitdir: {}\n", dir.join("main/.git/worktrees/wt").display())).unwrap();
        std::fs::write(dir.join("main/.git/worktrees/wt/commondir"), "../..\n").unwrap();
    }

    #[test]
    fn a_linked_worktree_is_its_own_tree_of_the_same_repository() {
        let dir = scratch("tree");
        repo(&dir);
        let main = tree(&dir.join("main/src")).unwrap();
        let wt = tree(&dir.join("wt/src")).unwrap();
        assert_eq!(main.root, dir.join("main"));
        assert_eq!(wt.root, dir.join("wt"));
        assert_eq!(main.repo, dir.join("main/.git"));
        assert_eq!(wt.repo, main.repo);
        assert_eq!(tree(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_linked_worktree_tells_its_branch() {
        let dir = scratch("branch");
        repo(&dir);
        std::fs::write(dir.join("main/.git/HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(dir.join("main/.git/worktrees/wt/HEAD"), "0123456789abcdef\n").unwrap();
        assert_eq!(tree(&dir.join("main")).unwrap().branch().as_deref(), Some("main"));
        assert_eq!(tree(&dir.join("wt")).unwrap().branch().as_deref(), Some("0123456"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
