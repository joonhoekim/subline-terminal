//! One slc session per local window. Only its first appearance in the session list is
//! matched by name. A session that takes the name later is a different session.

use std::{
    ffi::OsStr,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

use super::*;

#[derive(Default)]
pub(super) struct Slc {
    pub(super) program: Option<String>,
    host: Option<Host>,
    pub(super) opening: Option<ConnId>,
}

struct Host {
    name: String,
    id: Option<SessionId>,
}

fn executable(path: &Path) -> bool {
    if !path.is_absolute() {
        return false;
    }
    let Ok(metadata) = path.metadata() else { return false };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(windows)]
    {
        path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    }
}

fn program(bin: Option<&OsStr>, path: Option<&OsStr>) -> Option<String> {
    if let Some(bin) = bin {
        return bin.to_str().filter(|_| executable(Path::new(bin))).map(str::to_owned);
    }
    let path = path?;
    let mut relative = false;
    for dir in std::env::split_paths(path) {
        if !dir.is_absolute() {
            relative = true;
            continue;
        }
        let file = dir.join(if cfg!(windows) { "slc.exe" } else { "slc" });
        if executable(&file) {
            return if relative || cfg!(windows) { file.to_str().map(str::to_owned) } else { Some("slc".into()) };
        }
    }
    None
}

impl Slc {
    pub(super) fn new(local: bool) -> Self {
        let program = if local { program(std::env::var_os("SLC_BIN").as_deref(), std::env::var_os("PATH").as_deref()) } else { None };
        Self { program, ..Self::default() }
    }

    pub(super) fn set_env(&mut self, env: &[Vec<u8>]) {
        let vars = proto::env::parse_environment(env);
        let get = |key: &str| vars.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_os_str());
        self.program = program(get("SLC_BIN"), get("PATH"));
    }

    pub(super) fn start(&mut self, sessions: &[proto::SessionInfo], conn: ConnId, size: Size) -> Request {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let program = self.program.clone().expect("the button has a program");
        loop {
            let name = format!("slc-view-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
            if !sessions.iter().any(|s| s.name == name) {
                self.host = Some(Host { name: name.clone(), id: None });
                self.opening = Some(conn);
                return Request::New { name: Some(name), size, cwd: None, command: vec![program, "--window".into()] };
            }
        }
    }

    pub(super) fn name(&self) -> Option<&str> {
        self.host.as_ref().map(|h| h.name.as_str())
    }

    /// The pane and the window have separate connections. Either the attachment or the list
    /// that first includes the new session can come first.
    pub(super) fn listed(&mut self, sessions: &[proto::SessionInfo]) {
        let Some(host) = &mut self.host else { return };
        if let Some(id) = host.id {
            if let Some(s) = sessions.iter().find(|s| s.id == id) {
                host.name.clone_from(&s.name);
            } else {
                self.host = None;
                self.opening = None;
            }
        } else {
            host.id = sessions.iter().find(|s| s.name == host.name).map(|s| s.id);
        }
    }

    pub(super) fn attached(&mut self, conn: ConnId, name: &str, sessions: &[proto::SessionInfo]) {
        if self.opening != Some(conn) {
            return;
        }
        let Some(host) = &mut self.host else { return };
        let number = name.strip_prefix(&host.name).and_then(|suffix| suffix.strip_prefix('-')).and_then(|n| n.parse::<u64>().ok());
        if name != host.name && number.is_none() {
            return;
        }
        self.opening = None;
        if name != host.name || host.id.is_none() {
            name.clone_into(&mut host.name);
            host.id = None;
            self.listed(sessions);
        }
    }
}

impl View {
    pub(super) fn offers_slc(&self) -> bool {
        !self.embedded && self.machine.is_none() && (self.slc.program.is_some() || self.slc.host.is_some())
    }

    pub(super) fn showing_slc(&self) -> bool {
        self.panes.all.len() == 1 && self.slc.name().is_some_and(|name| name == self.pane().name)
    }

    /// A workbench opened with the button or run as a program in a shell.
    pub(super) fn slc_pane(&self, id: PaneId) -> bool {
        let program = self.info_of(id).and_then(|s| s.program.as_deref());
        // A launcher such as env can remain the reported program after exec.
        // Use the same reserved session prefix that slc uses to identify workbenches.
        self.showing_slc()
            || self.panes.all[&id].name.starts_with("slc-view-")
            || matches!(program.and_then(|p| p.rsplit(['/', '\\']).next()), Some("slc" | "subline-code" | "slc.exe" | "subline-code.exe"))
    }

    /// The workbench owns the whole window, including while its attachment is pending.
    pub(super) fn slc_mode(&self) -> bool {
        self.slc.opening.is_some() || self.showing_slc()
    }

    pub(super) fn toggle_slc(&mut self) {
        if !self.offers_slc() || self.conns.reconnecting.is_some() || self.panes.all.values().any(|p| p.awaited != 0 || p.name.is_empty() || p.gone) {
            return;
        }
        self.page = None;
        self.palette = None;
        self.pane_mut().command_history = None;
        self.side_unfocus();
        if self.showing_slc() {
            return self.back_from_slc(true);
        }
        if let Some(host) = &self.slc.host {
            if host.id.is_none() {
                return;
            }
            let name = host.name.clone();
            let saved = self.views.iter().position(|v| v.layout.names().contains(&name.as_str())).map(|i| self.views.remove(i));
            self.leave_view();
            if !saved.is_some_and(|v| self.restore(v, false)) {
                self.show_here(name);
            }
            if self.panes.all.len() == 1 {
                self.slc.opening = Some(self.pane().conn.id());
                self.sync_list();
            }
            return;
        }
        self.leave_view();
        let size = self.grid_of(self.panes.focus);
        let request = self.slc.start(&self.sidebar.list.sessions, self.pane().conn.id(), size);
        self.show_session(request);
        self.sync_list();
    }

    /// The most recent layout still has its original focus even when slc was opened from a split.
    pub(super) fn back_from_slc(&mut self, keep: bool) {
        let saved = (!self.views.is_empty()).then(|| self.views.remove(0));
        if keep {
            self.leave_view();
        } else {
            self.slc.opening = None;
            self.slc.host = None;
        }
        if let Some(saved) = saved
            && self.restore(saved, false)
        {
            return;
        }
        let size = self.grid_of(self.panes.focus);
        self.show_session(Request::New { name: None, size, cwd: None, command: Vec::new() });
    }
}
