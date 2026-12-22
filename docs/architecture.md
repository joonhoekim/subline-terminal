# Architecture

[← Design](design.md) · [한국어](architecture.ko.md)

Where the design documents say what is done, this document says how the code is divided and where to open it. The table of what each crate and folder does is in [AGENTS.md](../AGENTS.md#structure). Change this document too when the structure changes.

## Crates

```mermaid
graph LR
  terminal["subline-terminal (crates/terminal)"]
  surface["subline-terminal-surface (crates/surface)"]
  core["subline-terminal-core (crates/core)"]
  daemon["subline-terminald (crates/daemon)"]
  gateway["subline-terminal-gateway (crates/gateway)"]
  proto["subline-terminal-proto (crates/proto)"]
  terminal --> core --> proto
  core --> surface --> proto
  terminal --> proto
  daemon --> proto
  gateway --> proto
```

- `crates/proto` holds only what the daemon and a client must agree on. The daemon and the window know nothing of each other and share this crate only.
- `crates/daemon` is the program that owns the sessions. It does not depend on the core: it runs without a window, and is not built again when the window's code changes.
- `crates/gateway` is the program that serves the page for a phone's browser. Of `crates/proto` it uses only the socket path, the names of the environment variables and the keeping of files that arrive, and it reaches the sessions with `subline-terminal`'s commands ([The page in a phone's browser](design/web.md)).
- `crates/surface` decides how input reaches a program, how selection and copy work, how the viewport follows new output and scroll gestures, and where picture cells lie on a terminal screen. It shapes text and provides colour emoji pixels. It resolves cell colours and selection contrast and supplies geometry for box drawing, block elements, Powerline and text decorations. A host translates events into keys and cell coordinates and handles focus, sockets, the clipboard and drawing. Other hosts use the same rules without creating a whole window.
- `crates/core` is the state of one window and its frame. It uses no crate of a window system or of the OS, so it is tested without a window and the three platforms behave alike. The commands that open no window also take from it the settings, the built-in prompt, the rules for guessing a session's status and the rules for what a window opens with.
- `crates/terminal` is the binary. It reads the command line and passes it to a command that opens no window (`cli/`) or to that platform's window (`platform/`).
- `crates/testkit` is used by tests only (`dev-dependencies`).
- The `pub` of the core is only what the binary uses. So the list of `pub` items is the contract between the window and the core, and `tools/core-surface.py` finds a `pub` that is not used ([Testing](testing.md#what-to-run-for-a-change)).

## The daemon

The design of sessions is in [Sessions and the daemon](design/sessions.md).

### Sessions and programs

- A session (`Session`) holds what stays when the program changes: the number and the name, the size, the `owner`, the colours the window told, the folder the shell told, the times it was used, the parent session and the folding.
- A program (`Program`) is the one thing a session runs now: the terminal its output is read into (`alacritty_terminal::Term`), the clients attached by bytes (`Tap`), the pictures, the title, the told status and the last lines. When a session is given another program ([A program starting a session beside it](design/beside.md)), the `Program` is replaced by a new one.
- Whether the program runs is its `Life`: running with a thread reading the PTY (`Running`), running but with the reading stopped for a hot restart (`Stopped`), ended (`Ended`). The thread that reads the PTY owns it, and the daemon has the channel that sends input to that thread and the PTY's number.
- `Daemon` holds the sessions, the clients and the layouts of closed windows. A client's requests are divided by their scope (`daemon/requests/`): those about the daemon and all sessions, those about the session that client sees, those about a session named by its name or number.

### Threads and locks

- Two threads for each client: one reads requests and passes them to `Daemon`, one writes notices in order. When several screens are waiting, the writing thread sends only the last one, and only the lines that changed ([Between the daemon and the terminal](design/protocol.md)).
- For each running program one thread reads the PTY into the terminal and tells what happened through a channel.
- One thread reads that channel and passes it to `Daemon`, and sends the screens of the sessions that changed to the clients once a frame.
- `Daemon` is inside one mutex. Each program has three locks that it shares with the thread reading its PTY (the terminal, the tap, the pictures).
- The locks are taken in the order `Daemon`, the terminal, then the tap or the pictures. The tap and the pictures are not held together, and neither are the locks of two programs. The thread that reads a PTY does not take `Daemon`'s lock and tells through the channel only. The reason for this order is written at `Program` in `crates/daemon/src/program.rs`.
- A lock is taken again even when a thread panicked while holding it. A panic in one client's request does not stop the other sessions.

### Hot restart

The daemon stops the threads that read the PTYs, writes the sessions' state to a file without a name, and execs the new program with that file, the listening socket and the PTYs open. The new daemon reads that state and makes the sessions again. The format of the state handed over and the rules by which that format grows are in [Sessions and the daemon](design/sessions.md#hot-restart), and the code is `crates/daemon/src/hot_restart/` and `daemon/hot_restart.rs`. Windows does not have it ([Windows](design/windows.md)).

## The window

### View

- `View` (`crates/core/src/view/`) is the state of one window. The window passes what happens through its methods: keys, the pointer, fingers, the input method's text, text to paste, the size, the daemon's notices, timers.
- `View` collects what the window must do as `Effect`s (`View::effects`) and makes what is to be drawn into a frame (`View::frame`). It does not call the window system itself.
- `View` opens the connections to the daemon. There is one for the window (the list, what is done to sessions that are not shown) and one for each pane. The window passes the way to open a connection as a `Connector`, and tests pass a pair of sockets.
- The fields of `View` are grouped by what they hold (the panes, the sidebar, the pointer, the fingers, the input method and the like), and the files follow those groups.

There are two state machines to know.

- `Opening` (`view/opening.rs`): what the window asks the daemon and waits for after it gets its first size, depending on what it was opened with ([Panes inside a window](design/panes.md)).
- `KeysTo` (`view/input.rs`): where one key goes. Of what is up, the one that comes first in the order takes the key. The context lines have an order of their own ([Around the terminal](design/window.md)).

### The platforms' windows

A platform's window (`linux/`, `macos/`, `windows/` in `crates/terminal/src/platform/`) does three things.

- It turns that system's events into calls of `View`'s methods. With key and pointer events it passes the modifiers held at that moment.
- It carries out the `Effect`s: the title, the clipboard, notifications, a new window, timers and the like.
- It draws the frame. A frame is an order of draw calls (`Frame::passes`): for each pane, clipped to its rectangle, the cells' backgrounds, the pictures and the text, and last what is over the panes (the headers, the borders, the sidebar, the context lines and the like). The text comes from one atlas texture, the pictures from a texture for each picture.

What the windows do alike (the thread that reads notices, starting programs, the probe server, the terminal's log) is in the core's `window` module. What differs by platform is in [macOS](design/macos.md) and [Windows](design/windows.md), and drawing is in [Drawing](design/drawing.md).

On macOS `crates/terminal` also exposes the same `TermView` and Metal renderer as `Embedded`. The host owns the AppKit window and event loop. Explicit attachment checks a session ID with the running local daemon. It never starts or replaces the daemon. The host supplies the window controls and the sidebar starts collapsed. The same `View` as in a desktop window manages sessions and panes. The host reads the focused session and whether replacement must wait. Removing the view leaves sessions running.

## The protocol

A message is postcard with its length in front, and there are two enums: requests (`Request`) and notices (`Notice`). A client and a daemon of different versions share only the four messages at the front, and with them the client asks the daemon for a hot restart. The rules for changing the messages are in [AGENTS.md](../AGENTS.md#structure), and the channel and the way the screen is sent are in [Between the daemon and the terminal](design/protocol.md).

## Where to start

| What is to be done | Where to open |
| --- | --- |
| Adding a setting key | `crates/core/src/config.rs`: the field of `Config` and its default in `Config::default()`, and one row of the `KNOBS` table (the name, the kind, the description, how it is read and written). Reading the file, `config schema` and the settings page follow that table |
| Adding an action of the terminal and its key | `crates/core/src/bindings.rs`: `Action` and one row of the `ACTIONS` table (the name in `[keys]`, the description, the default key; macOS has a table of its own). What it does is in `View::perform` in `view/actions.rs`. The command palette and the help come from the table |
| Adding something the window must do | `Effect` in `crates/core/src/view/effect.rs`, and the places where the three platforms' windows take an `Effect` |
| Handover notes that outlive sessions | `crates/terminal/src/cli/msg.rs`. Each job uses a local directory without the daemon |
| Adding a request or a notice | The messages of `crates/proto` (added at the end of the enum, and `VERSION` raised), the daemon's `daemon/requests/`, the sending side (`crates/core/src/view/` or `crates/terminal/src/cli/`) |
| Changing the phone's page | The HTML, CSS and JavaScript in `crates/gateway/src/page/`. What is sent to the page is in `changes.rs` (which picks only what changed) and `server.rs`, what the commands print in `crates/terminal/src/cli/` (`screen.rs`, `list.rs`) |
| Recognising something in a program's output | `crates/daemon/src/scan.rs` (what the parser drops) and `answers.rs` (the answers to queries); what it does to `Daemon` is in `daemon/events.rs` |
| Drawing something on the screen | `crates/core/src/view/draw.rs` (the steps of a frame) and `crates/core/src/scene/` |
| Testing the window's behaviour | `crates/core/src/view/tests/` ([Testing](testing.md#layers)) |
