# subline-terminal design

[한국어](design.ko.md)

subline-terminal is a terminal whose sessions outlive its windows. The daemon `subline-terminald` owns the sessions, and the terminal `subline-terminal` opens windows and draws the sessions. A session keeps running in the daemon when its window is closed or the desktop session restarts. It runs on Linux (Wayland), macOS and Windows.

Three things were needed from tmux, `new -s`, `ls` and `attach -t`: a session lives apart from its window, and is chosen from a list and attached again. Those three made as a GUI are the centre of it. The main use is keeping long-running programs (agents such as Claude Code) alive whatever happens to the window.

What the design documents say is the current behaviour. Numbers are starting values, and for what the settings can change, `subline-terminal config schema` shows the description, the kind and the default. What is not decided yet is in [Open questions](open-questions.md), and what is not done yet in the [Roadmap](roadmap.md). How to use it is in the [Guide](guide.md).

## Layers

| Layer | What it does |
| --- | --- |
| The daemon `subline-terminald` | Owns the sessions: the PTY's master, the interpreted screen and scrollback, the name and the state. It keeps reading and interpreting the output when there is no window |
| The terminal `subline-terminal` | In each window, the list of sessions at the left (the sidebar) and the attached sessions at the right (one in each pane). It draws the state the daemon hands over and sends input. Starting a new session, switching to another and ending one are done in the window |
| The window manager | Places the windows. It knows nothing of what is in the terminal |

## Principles

They are what decides when decisions conflict.

1. **Sessions live apart from windows.** Closing a window detaches from its session, and ending the session is a separate act. A session lives on after logging out, and goes on when the daemon is replaced by a new version ([Sessions and the daemon](design/sessions.md)). A reboot ends the programs, and nothing starts them again by itself.
2. **Interpreted state is handed over, not bytes.** The daemon interprets the PTY's output, and the terminal gets only the cells that show and draws them. So attaching again costs nothing, and the daemon knows a session's screen, title and status while there is no window ([Between the daemon and the terminal](design/protocol.md)).
3. **Placing windows is the window manager's work.** Putting several windows side by side (layout, size, focus) is done by the platform's window manager. The [panes](design/panes.md) inside a window are for users without a tiling window manager, and on platforms that have one they are the same feature with the same keys.
4. **The terminal's cells come first.** Anything always shown is expensive, even one line. A panel kept open for long resizes the session, and a panel looked at for a moment covers it and leaves its size alone. Only two places hold the keys for long: the terminal and the sidebar ([Around the terminal](design/window.md)).
5. **A program's keys go to the program.** There is no prefix key. The terminal's actions are on Ctrl+Shift (on macOS also on Cmd, where there is a convention), and no default key uses Alt ([Keys](design/keys.md)).
6. **No particular program is depended on.** A session's status is told with commands and escape sequences that any program can use. What is specific to an agent is only a converter from its hooks to those general commands ([Session status](design/status.md)).
7. **One core that does not depend on a window.** There is one core that takes input, changes state and returns what the window must do (the crate `crates/core`), and each platform's window draws it and passes input on ([The window on each platform](#the-window-on-each-platform)).
8. **Linux is the main platform.** Linux's behaviour is not changed to support macOS and Windows. The other platforms keep the same shape, without what would be expensive there ([macOS](design/macos.md), [Windows](design/windows.md)).
9. **subline is not depended on.** There is no code that needs [subline](https://github.com/joonhoekim/subline) to be running.

## The window on each platform

- The core is a crate of its own (`crates/core`) and does not depend on a crate of a window system or of the OS. It takes input, changes state and returns what the window must do as `Effect`s: drawing again, the title, the clipboard and the primary selection, a request to paste, opening links and files, notifications, the input method's cursor, moving and closing the window, the colours for the window's frame, whether there is a topbar, a new window, becoming the newly installed program, reading the notices of a connection to the daemon, the pointer's shape, timers and the like.
- With every key and pointer event the window passes the modifiers held at that moment.
- The window supplies the times that it has: the time that moves what moves by itself (inertial scrolling and the like) and the times of finger and trackpad events.
- The core opens the connections to the daemon. The window passes one thing that opens a connection (`Connector`), reads the notices that come from the connection and passes them to the core.
- What the platforms' windows do alike (the thread that reads notices, starting programs, the [probe](testing.md#probe) server, a window's default size) is in the core too.
- The core makes what is to be drawn into a frame's vertices. The window only uploads to the glyph atlas (the `Texture` trait) and draws ([Drawing](design/drawing.md)).
- There is no trait for a window backend or for a screen, and no general list widget.
- The Linux window uses Wayland directly with smithay-client-toolkit. Unifying on winit would lose the times of Wayland events, the pinch, the primary selection and text-input-v3.
- The macOS and Windows windows do not use winit either, because the input method has to be handled directly ([macOS](design/macos.md), [Windows](design/windows.md)).

| What | What is used |
| --- | --- |
| Window and input | Linux: smithay-client-toolkit, the input method by text-input-v3. macOS: AppKit (objc2). Windows: Win32, the input method by IMM32 |
| Drawing | Linux: GLES (glow + EGL). macOS: Metal. Windows: Direct3D 11 |
| Fonts | cosmic-text (shaping, fallback fonts, swash rasterising), a glyph atlas |
| Interpreting | `alacritty_terminal` |
| Serialisation | postcard, frames with their length in front |

The software that is included and the projects referred to are in [NOTICE.md](../NOTICE.md).

## What it does not do

- Tabs inside the terminal. Sessions are switched in the sidebar.
- Shell integration for zsh and fish ([Shell integration](design/shell-integration.md)).
- Starting programs again after a reboot without being asked. Opening a session again is the user's choice.
- Grouping by git worktree, and showing ports and pull requests in the sidebar. The [slc workbench](guide.md) shows projects and worktrees.

What is not there for each topic is in that topic's document.

## Design documents

**Sessions and the daemon**

- [Sessions and the daemon](design/sessions.md): a session's name and state, the commands that open one, a command's options, where the daemon lives, hot restart
- [Between the daemon and the terminal](design/protocol.md): the channel that hands interpreted state over, versions, sending the screen, reading without attaching
- [passthrough attach](design/attach-here.md): attaching inside another terminal (`attach --here`)
- [Locks on shared resources](design/locks.md): `lock` and `locks`, who holds and who waits, when a lock is let go, through a hot restart
- [Answering an agent's permission requests from elsewhere](design/permissions.md): `permissions` and `answer`, which agents hold a request, when it is over, who can answer

**The window**

- [The list of sessions: the sidebar](design/sidebar.md): the list's shape, the preview, the last lines, changing the order, marking several
- [Around the terminal](design/window.md): the topbar, the context lines, the command history, the settings and help pages, the command palette
- [Panes inside a window](design/panes.md): panes, the layout modes, docking, the window's connections to the daemon
- [A program starting a session beside it](design/beside.md): a program in a session starting a session in the pane beside its own, reading the window's layout
- [tmux compatibility](design/tmux.md): the agent teams of Claude Code in panes (`subline-terminal claude`)
- [Messages between sessions](design/flow.md): what one pane's session types into another's or reads of it, shown moving along the borders

**Input**

- [Keys](design/keys.md): the rules for choosing default keys, the keys of each screen, the categories of keys
- [Input](design/input.md): the order a press is taken in, mouse reporting, fingers, the trackpad, paste protection, links and file paths, hints, selecting text with the keyboard

**Drawing**

- [Drawing](design/drawing.md): scrolling by the pixel and inertia, pinch zoom, the scrollbar, unwrapping lines, fonts, colour themes and the OS's light or dark mode, frames
- [Pictures](design/pictures.md): Kitty graphics, Sixel and iTerm2 inline files

**Talking with programs**

- [What programs expect and ask](design/programs.md): the kitty keyboard, colours, the clipboard, notifications, queries, progress
- [Shell integration](design/shell-integration.md): prompt marks, a command's result, the built-in prompt, telling when a command ends, remote shells
- [Session status](design/status.md): told status and guessed status, OSC 7501, `status`, `peers`, `wait` and `say`, the hooks of Claude Code, Codex, Gemini CLI and OpenCode
- [What an agent is given](design/agents.md): the skill that teaches an agent the commands, how it is installed, what is for one agent alone
- [Working with Orca](design/orca.md): the roles of Orca and subline-terminal, sessions an Orca agent starts, seeing Orca, the harness and orchestration, proposals and open questions
- [The page in a phone's browser](design/web.md): the page of `serve`, how it reaches the sessions, letting a device in and what it may do, what is checked of a request and the limits, the threat model
- [Sessions on another machine](design/remote.md): what works now, the way `remote` attaches to another machine's daemon through ssh (the relay and `proxy`), what a client in remote mode does not do

**Platforms**

- [macOS](design/macos.md): the AppKit window and the input method, the Cmd key, many windows in one process, where the daemon lives, signing, opening scripts, notifications
- [Windows](design/windows.md): the Win32 window and the input method, ConPTY, the absence of hot restart, the shell, touch and the touchpad, distribution, what it does not have

**Others**

- [Open questions](open-questions.md): what is not decided yet
- [Roadmap](roadmap.md): what is not done yet, and ideas
- [Architecture](architecture.md): the crates and which depends on which, the daemon's and the window's models, where to start reading
- [Testing](testing.md): what to run for which change, how to use the tools
- [Releasing](releasing.md): the rules for numbering versions, the order in which a release is made, the release workflow
- [Install](install.md), [Guide](guide.md), [Prompt themes](prompt-themes.md)
