//! The machines a window may be opened on ([`crate::view`]'s palette): those reached before,
//! then the hosts ssh's settings name.

use std::path::{Path, PathBuf};

/// The machines to offer, the one reached last first, then the hosts of `~/.ssh/config`; not
/// `current`, the one this window is on.
pub(crate) fn known(current: Option<&str>) -> Vec<String> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let hosts = home.map(|h| ssh_hosts(&h.join(".ssh"))).unwrap_or_default();
    let mut all: Vec<String> = Vec::new();
    for host in subline_terminal_proto::remote::recent().into_iter().chain(hosts) {
        if Some(host.as_str()) != current && !all.contains(&host) {
            all.push(host);
        }
    }
    all
}

/// The names of `Host` lines in `config` of the folder `ssh` and the files it includes, in
/// order: those that are patterns (`*`, `?`, `!`) left out.
fn ssh_hosts(ssh: &Path) -> Vec<String> {
    let mut hosts = Vec::new();
    read_config(&ssh.join("config"), ssh, 0, &mut hosts);
    hosts
}

fn read_config(file: &Path, ssh: &Path, depth: usize, hosts: &mut Vec<String>) {
    let Ok(text) = std::fs::read_to_string(file) else { return };
    for line in text.lines() {
        let line = line.trim();
        let (keyword, rest) = line.split_once(|c: char| c.is_whitespace() || c == '=').unwrap_or((line, ""));
        let rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '=');
        if keyword.eq_ignore_ascii_case("host") {
            for name in rest.split_whitespace().filter(|n| !n.contains(['*', '?', '!'])) {
                if !hosts.iter().any(|h| h == name) {
                    hosts.push(name.to_owned());
                }
            }
        } else if keyword.eq_ignore_ascii_case("include") && depth < 4 {
            for pattern in rest.split_whitespace() {
                for included in matching(&ssh_path(pattern, ssh)) {
                    read_config(&included, ssh, depth + 1, hosts);
                }
            }
        }
    }
}

/// An `Include`'s path: `~` the home folder, a relative one in the folder of ssh's settings.
fn ssh_path(pattern: &str, ssh: &Path) -> PathBuf {
    match pattern.strip_prefix("~/") {
        Some(rest) => ssh.parent().unwrap_or(ssh).join(rest),
        None => ssh.join(pattern),
    }
}

/// The files `path` names, `*` in its last part matching any characters, in name order.
fn matching(path: &Path) -> Vec<PathBuf> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if !name.contains('*') {
        return vec![path.to_owned()];
    }
    let mut found: Vec<PathBuf> = path
        .parent()
        .and_then(|d| std::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| glob(&name, &e.file_name().to_string_lossy()))
        .map(|e| e.path())
        .collect();
    found.sort();
    found
}

/// Whether `name` is what `pattern` says, each `*` any characters.
fn glob(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == name,
        Some((head, rest)) => name.strip_prefix(head).is_some_and(|n| (0..=n.len()).filter(|&i| n.is_char_boundary(i)).any(|i| glob(rest, &n[i..]))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hosts_of_ssh_settings_and_what_they_include_are_offered_but_not_patterns() {
        let dir = std::env::temp_dir().join(format!("slt-machines-{}", std::process::id()));
        let ssh = dir.join(".ssh");
        std::fs::create_dir_all(ssh.join("config.d")).unwrap();
        std::fs::write(ssh.join("config"), "Include config.d/*.conf\nHost box lab-*\n  HostName 10.0.0.2\nhost=gpu !x\nHost *\n  ServerAliveInterval 5\n")
            .unwrap();
        std::fs::write(ssh.join("config.d/work.conf"), "Host work-a work-b\n").unwrap();
        std::fs::write(ssh.join("config.d/notes.txt"), "Host not-included\n").unwrap();
        assert_eq!(ssh_hosts(&ssh), ["work-a", "work-b", "box", "gpu"]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
