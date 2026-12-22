# Open questions

[← Design](design.md) · [한국어](open-questions.ko.md)

This document collects what is not decided yet. Until it is decided, the "Now" written here is the behaviour, and an agent does not decide it on its own. Each item gives the current behaviour and, when something is known, what is "Known". Once decided, it is moved to that topic's document and removed from here. What is to be done and ideas are in the [Roadmap](roadmap.md).

## Sessions and the daemon

### Machines where logind ends the user's processes

- **Now**: the daemon stays in the login session's cgroup. When logind's `KillUserProcesses` is `no` (the default of most distributions) it lives on after logging out, and when it is `yes` it ends at logging out. The daemon does nothing of its own about it.
- **Known**: even started with `systemd-run --user --scope` it does not live on. With linger turned on, or as a user service, it lives on. A user service goes down with the last login session when linger is off.
- **Documents**: [Sessions and the daemon](design/sessions.md)

### Whether one process opens many windows on Linux

- **Now**: on Linux and Windows each window is a process. Only on macOS does one process open many windows.
- **Known**: the reason it is so on macOS is that with a process for each window there is a Dock icon for each window and cycling windows with Cmd+\` does not work.
- **Documents**: [macOS](design/macos.md)

### Two builds of the same size and modification time

- **Now**: the client judges whether the `subline-terminald` on disk is a different build from the running daemon by the program file's size and modification time. The modification times of the Nix store are all the same, so two builds whose sizes are the same too are not noticed as different builds and the daemon is not hot restarted.
- **Documents**: [Sessions and the daemon](design/sessions.md), [Install](install.md#nixos)

### Attaching to another machine's daemon

- **Now**: a window of `remote HOST` attaches to one machine's daemon through ssh. Showing the sessions of several machines in one sidebar is in the [Roadmap](roadmap.md#later).
- **Known**: `send --mark` takes MARK by the CLI's clock, and `wait --since` compares it with the times of states the daemon wrote by its own clock. On different machines, by as much as the two clocks differ, a state that finished fast is missed or an earlier state is counted. MARK has to come from the target daemon's clock, and waiting for sessions on several machines at once has a different MARK for each machine.
- **Known**: the marks of messages between sessions are drawn only between the panes of one window. How a message between panes of different machines shows is to be decided.
- **Known**: on that machine, the `subline-terminal` on the PATH an ssh command gets is run. The PATH of an ssh that is not interactive often has no `~/.local/bin` or `~/.cargo/bin`. A setting or an option that gives another path, or running it through a login shell, are the candidates.
- **Documents**: [Sessions on another machine](design/remote.md), [The command that waits for a status](design/status.md#the-command-that-waits-for-a-status), [Messages between sessions](design/flow.md), [passthrough attach](design/attach-here.md)

## Attaching inside another terminal

### `attach --here`'s command name

- **Now**: it is `attach --here NAME`. `attach NAME` opens a window.
- **Known**: a separate name (`here`, `tty`) is a candidate.
- **Documents**: [passthrough attach](design/attach-here.md)

### A key that detaches from `attach --here`

- **Now**: there is none. Closing the outer terminal detaches.
- **Known**: the question is whether a key like tmux's Ctrl+B d is needed.
- **Documents**: [passthrough attach](design/attach-here.md)

### A VS Code extension

- **Now**: there is none. `attach --here` is set in a terminal profile of VS Code ([Guide](guide.md#attaching-inside-another-terminal-vs-code-and-others)).
- **Known**: an extension would attach with the `Pseudoterminal` API and choose a session with a Quick Pick.

## The window

### What to leave of a collapsed sidebar

- **Now**: a collapsed sidebar is hidden completely. The other sessions' badges are summarised in the topbar.
- **Known**: leaving only the badges in a thin line is a candidate.
- **Documents**: [The list of sessions: the sidebar](design/sidebar.md)

### Folding old panes when the stack overflows

- **Now**: in master stack, when the stack has no room, the new pane is not added and the window's context line says so. The session stays in the list.
- **Known**: folding old panes to a header of one row is a candidate.
- **Documents**: [Panes inside a window](design/panes.md)

### The leader's pictures in tmux compatibility

- **Now**: the leader of `subline-terminal claude` draws no pictures. This is because the shim answers that there is no tmux passthrough.
- **Known**: accepting the passthrough would let it draw pictures.
- **Documents**: [tmux compatibility](design/tmux.md)

### select-layout in tmux compatibility

- **Now**: `select-layout` does nothing. Claude Code calls `select-layout main-vertical` each time it starts a teammate, but from the third teammate on, the pane of the teammate before is left halved (the right column is 1/2, 1/4, 1/4). In the layout mode auto they do not stay so, as the window [arranges its panes by itself](design/panes.md#arranging-by-itself) when a teammate is known as an agent.
- **Known**: tmux makes the panes of the right column even with `main-vertical`. Making that column even in the leader's window (as `equalize-panes` does) is a candidate. What stands in the way is that the shim would then change a layout the user changed.
- **Documents**: [tmux compatibility](design/tmux.md)

### The settings page and the list of sessions being one type

- **Now**: the pages that cover the window (the sessions, settings and help tabs) and the sidebar's list of sessions are one type in the code (`Picker`).
- **Documents**: [Around the terminal](design/window.md)

### A pane that was waiting for a session when the daemon goes away

- **Now**: when a pane has asked for a session (a new session, attaching by name, a session that runs a program) and the daemon goes away before the pane gets the daemon's answer, the request is not sent again after connecting again. The pane never got a session's name, so it is empty, and it is filled when a session is chosen in the sidebar. A pane that was showing a session attaches to its session again after connecting again.
- **Documents**: [Panes inside a window](design/panes.md)

### When the context line is not that of what takes the keys

- **Now**: the order keys are taken in and the order the context line is chosen in are separate. When two are up together, the context line is sometimes that of the one that does not take the keys.
  - When hints are shown while text is being selected with the keyboard, hints take the keys and the line is that of selecting text.
  - When hints or the command history are shown while a pane is being resized with keys, hints or the command history take the keys and the line is that of resizing.
  - When find is opened in an ended session, the find line shows but the characters typed do not go into find. The ended session takes the keys.
  - The pane's line puts resizing before hints, the command history and find, but hints and the command history take the keys before resizing does.
- **Documents**: [Around the terminal](design/window.md), [Keys](design/keys.md)

### Key releases that go to the program while something else takes the keys

- **Now**: a program that asked to be told of key releases (the kitty keyboard protocol) hears that a key was released unless the settings or help page is up or a pane is being resized with keys. It hears it also while find, the command palette, the command history, the sidebar, selecting text with the keyboard, hints or the paste question take the keys. It does not hear the press, only the release.
- **Documents**: [Keys](design/keys.md)

### Text the input method commits at the paste question, with hints and in an ended session

- **Now**: text the input method commits goes another way than keys. The pages, the command palette, the sidebar that has the keys and find take that text, and the command history drops it. Selecting text with the keyboard and resizing a pane are ended by that text. While the paste question is up, while hints are up or in a pane whose session ended, those take the keys, but text the input method commits goes to the session.
- **Documents**: [Input](design/input.md), [Keys](design/keys.md)

### Bringing another process's window to the front

- **Now**: when another window shows a session of the same tree, macOS brings that window of the same process to the front. On Linux and Windows, and on macOS when that window is another process's, the session opens in a new pane of this window.
- **Known**: another process's window can be told through the daemon (`Request::Raise`, used when a notification is clicked). What is left is the leave to come to the front. Wayland needs the activation token of the window pressed passed on (xdg-activation), and on Windows the process pressed must allow it with `AllowSetForegroundWindow`.
- **Documents**: [Panes inside a window](design/panes.md#a-view-for-each-tree)

### Several views left of one tree

- **Now**: when a parent's change makes two views left belong to one tree, going to a session of that tree goes to the view left most recently. The other view stays as it is.
- **Known**: joining the two views, or moving the panes of views left along with the tree when a parent changes, are candidates.
- **Documents**: [Panes inside a window](design/panes.md#a-view-for-each-tree)

### `next-session` stopping at a session not opened

- **Now**: `next-session`·`previous-session` count from the current session. When the next session of the same tree is not opened for want of room, the focus stays, so pressing again stops at the same session.
- **Known**: skipping the sessions not opened, or the window remembering the place counted, are candidates.
- **Documents**: [Panes inside a window](design/panes.md#a-view-for-each-tree)

### Closing the last pane of the view shown

- **Now**: the window closes and the views left go with it. Only the view shown is handed to the daemon, and not when it has one pane. It is the same when [Move to a new window] of the marked sessions closes all the panes of the view shown.
- **Known**: going to the most recent view left, when there is one, is a candidate.
- **Documents**: [Panes inside a window](design/panes.md#a-view-for-each-tree)

### A view left with the pane of a session another window shows

- **Now**: coming back to a view left attaches the pane of a session another window shows too. Both windows show the session, and the PTY size follows the one that typed or took the focus last. `pane-to-window` and [Move to a new window] close the panes of the view shown only, so the pane of a session moved stays in the views left too.
- **Known**: restoring a closed window's layout takes out the panes of sessions another window shows. Taking them out here too, or going to that window, are candidates.
- **Documents**: [Panes inside a window](design/panes.md#a-view-for-each-tree), [The list of sessions](design/sidebar.md#marked-sessions-in-a-new-window)

## Orca

### Which sessions the Orca archive script keeps

- **Now**: [`examples/orca/archive.sh`](../examples/orca/README.md) ends every session of the worktree Orca removes. The sessions an agent left to the user (a shell handed over, a dev server in use) are ended too.
- **Known**: a mark that tells the sessions to keep is needed. A naming rule (a suffix and the like), or keeping the sessions a window shows (`state` is `attached`), are candidates. A shell or a dev server is mostly of no use once its folder is gone.
- **Documents**: [Working with Orca](design/orca.md#cleaning-up)

## Drawing

### Whether to share subline's scroll physics

- **Now**: the terminal computes the inertia and the spring of scrolling itself.
- **Known**: using subline's `subline-motion` and `subline-gesture` crates was a candidate.
- **Documents**: [Drawing](design/drawing.md)

### Light or dark mode on Linux

- **Now**: the window on Linux does not read the OS's light or dark mode. Even with `colors.theme_light` and `colors.theme_dark` written, it uses the theme of `colors.theme`.
- **Known**: desktops tell the mode through the XDG desktop portal (`org.freedesktop.portal.Settings`) as `org.freedesktop.appearance` `color-scheme` (0 no preference, 1 dark, 2 light), and send the signal `SettingChanged` when it changes. The Linux window has a D-Bus client (`zbus`), which it connects only at its first notification. The core, the daemon and the protocol may not. What is left to decide is how a mode that changes while a theme is being previewed behaves. Commands such as `gdbus` and `busctl` are not used, because which of them a distribution has differs.
- **Documents**: [Drawing](design/drawing.md#colour-themes-and-the-oss-light-or-dark-mode)
