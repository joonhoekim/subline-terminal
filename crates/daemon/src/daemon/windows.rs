//! The windows, each known by what it calls itself on its connections.

use std::collections::{BTreeMap, HashMap};

use subline_terminal_proto::{Notice, WindowInfo};

use super::Daemon;
use crate::ids::ClientId;

/// The numbers the windows are known by to the user: small ones, in the order they were opened.
#[derive(Default)]
pub(super) struct Numbers {
    of: HashMap<u64, u64>,
    last: u64,
}

impl Daemon {
    /// `client` is a connection of the window that calls itself `token`.
    pub(super) fn of_window(&mut self, client: ClientId, token: u64) {
        let Some(c) = self.clients.get_mut(&client) else { return };
        c.window = Some(token);
        let Numbers { of, last } = &mut self.windows;
        of.entry(token).or_insert_with(|| {
            *last += 1;
            *last
        });
    }

    /// The windows with no connection left are forgotten.
    pub(super) fn windows_gone(&mut self) {
        let clients = &self.clients;
        self.windows.of.retain(|token, _| clients.values().any(|c| c.window == Some(*token)));
    }

    /// The connections of each window, those used last first.
    fn by_window(&self) -> BTreeMap<u64, Vec<ClientId>> {
        let mut windows: BTreeMap<u64, Vec<ClientId>> = BTreeMap::new();
        for (id, c) in &self.clients {
            if let Some(number) = c.window.and_then(|token| self.windows.of.get(&token)) {
                windows.entry(*number).or_default().push(*id);
            }
        }
        for of in windows.values_mut() {
            of.sort_by_key(|id| std::cmp::Reverse((self.clients[id].focused, self.clients[id].used_ms, *id)));
        }
        windows
    }

    pub(super) fn list_windows(&self) -> Vec<WindowInfo> {
        let info = |(number, of): (u64, Vec<ClientId>)| {
            let clients = || of.iter().map(|id| &self.clients[id]);
            WindowInfo {
                number,
                focused: clients().any(|c| c.focused),
                used_ms: clients().map(|c| c.used_ms).max().unwrap_or_default(),
                sessions: clients().filter_map(|c| c.session).collect(),
            }
        };
        self.by_window().into_iter().map(info).collect()
    }

    /// Window `number` brought to the front, at the pane used last; `client` is told when it is
    /// not there.
    pub(super) fn raise_window(&self, client: ClientId, number: u64, token: Option<String>) {
        let windows = self.by_window();
        match windows.get(&number).and_then(|of| of.iter().find(|id| self.clients[id].session.is_some())) {
            Some(pane) => self.reply(*pane, Notice::Raise { token }),
            None => self.reply(client, Notice::Error(format!("no window {number}"))),
        }
    }
}
