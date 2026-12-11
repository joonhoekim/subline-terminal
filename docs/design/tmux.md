# tmux compatibility

[← Design](../design.md) · [한국어](tmux.ko.md)

When the agent teams of Claude Code run inside tmux, they start teammates in tmux panes (when `teammateMode` is `tmux`, or is `auto` and `TMUX` is set). `subline-terminal claude [ARGS...]` has Claude Code use this terminal's [panes](panes.md) in place of tmux. It is for macOS and Linux only.

Two things do it. Only Claude Code's process is given the mark of being inside tmux, and this program is put at the very front of its PATH under the name `tmux`. That `tmux` carries out the tmux commands Claude Code calls with this terminal's sessions: a pane is a session, and a new pane is [starting beside](beside.md).

The commands it takes are those that Claude Code 2.1.335 calls when it starts a teammate. They are commands Claude Code uses internally, so they can change with each version. So there is a test that calls the commands Claude Code calls when it starts and names a teammate, in that order ([Tests](#tests)).

## subline-terminal claude

- It runs `claude --teammate-mode tmux ARGS...` in the session it is called in.
- `--teammate-mode tmux` goes before the user's arguments. A subcommand of Claude Code (`mcp` and the like) is still read after it.
- When it is called outside a session (there is no `SUBLINE_TERMINAL_ID`), it writes the reason and ends with 1.
- When there is no daemon, it starts one.
- On Windows it writes that it is not supported and ends with 1.

That process alone is given three things.

- `TMUX=<daemon socket>,<daemon pid>,0`: the mark that there is a tmux, in the same format as tmux's. The pid is that of the process at the other end of the socket (macOS `LOCAL_PEERPID`, Linux `SO_PEERCRED`). When it cannot be known, it is 0.
- `TMUX_PANE=%<that session's id>`.
- `tmux` at the very front of PATH: the shim's folder is put at the very front of PATH, and where the same folder was already there it is taken out.

`TMUX` is not set for the whole session. Other programs would then take themselves to be inside tmux.

## The leader taking itself to be inside tmux

When `TMUX` is set, Claude Code takes the leader itself to be inside tmux too. So this happens.

- When it starts, it asks about the terminal with `display-message`. The shim answers as tmux does.
- When it writes to the clipboard, it first calls `tmux load-buffer -w -`, and sends OSC 52 once as it is and once wrapped in tmux passthrough.
  - The shim takes `load-buffer -w` and writes, through the daemon, to the clipboard of the window that shows that session (`Act::Clipboard`, [Sessions by id](#sessions-by-id) below).
  - The daemon sends `Notice::Clipboard` to that session's owner window, as with OSC 52. When there is no owner or the owner does not show that session, it sends it to every window that shows that session.
  - When the owner is a client that shows it with `attach --here`, the daemon sends nothing: the OSC 52 sent as it is goes to the outer terminal.
- It draws pictures only when the answer is that there is tmux passthrough. The shim answers that there is no passthrough (`allow-passthrough` is `off`). So the leader of `subline-terminal claude` draws no pictures. Whether to take passthrough and have it draw pictures is in [Open questions](../open-questions.md).

## The program named tmux

- `tmux` is a link to the subline-terminal binary. It is at `tmux-shim/tmux` in the folder of the daemon's socket.
- It is checked every time `subline-terminal claude` is called, and made again when it is not there or points elsewhere.
- When its own name is `tmux`, the binary takes only the commands below.

### Reading the command line

- It is read as tmux reads it: flags can be joined as in `-dP`, and a value is in the same word (`-t%3`) or the next word. The options end at `--` or at the first word that is not an option (a single `-` is not an option either). When the same option is given several times, the last value is used (for `-e` all are used).
- Shortened names are taken too: `splitw`, `display`, `lsp`, `send`, `killp`, `selectp`, `respawnp`, `show`, `loadb`, `selectl`, `resizep`, `set`, `setw`.
- Joining commands with `\;` is not read: `;` stays as a word of that command.
- The global options in front, `-S PATH` and `-L NAME`, are taken and ignored. Claude Code puts `-S <what is before the first comma of TMUX>` on every call.

### Panes and windows

- A pane id `%N` is a session id.
- A window `@N` and a tmux session name are the id of the leader (the session that called `subline-terminal claude`, `TMUX_PANE`).
- Without `-t` it is `TMUX_PANE`. When there is no `TMUX_PANE` either, it ends with 1.
- `-t` takes `%N`, `@N`, a session name `N` and after it `:0` (there is one window) and `.P` (the pane's place, the order of `list-panes`). So it also takes the `N:0.P` that `split-window -P` prints.
- When a window is named, it is that window's first pane.
- A pane's window: the leader's window is the leader itself (also when the leader is a session started beside another session). Another session's window is that session's parent (`parent`), and its own id when there is none.

### Sessions by id

- The shim resolves its target to a session id, and sends the requests that change something by id too: `Request::Session(Target::Id(id), act)`.
- The `Act`s the shim uses are `Respawn { command, cwd }`, `Send`, `Kill`, `Rename { to, numbered }`, `Clipboard` and `SetParent`.
- So while two teammates are started at once, it does not touch the wrong session when another session's name changes or another session takes an old name.
- The shim sends `Rename` with `numbered`: the daemon chooses in one step a name no other session uses (`to`, `to-1`, …), and leaves the name alone when it is already one of those.
- When there is no session of that id, the daemon refuses and the shim ends with 1.

## The commands it takes

### -V

- It prints `tmux 3.4`.

### display-message

`display-message -p [-t T] [-F FORMAT | FORMAT]`: it fills the format with that pane's values and prints it. When `-F` and `FORMAT` are given together, it ends with 1.

| Variable | Value |
| --- | --- |
| `#{pane_id}` | `%` and the session id |
| `#{window_id}` | `@` and the window's id |
| `#{session_name}` | The window's id |
| `#{window_index}` | Always 0 |
| `#{pane_index}` | The order of `list-panes` |
| `#{pane_title}` | The session's name |
| `#{pane_dead}` | 1 for an ended session, otherwise 0 |
| `#{pane_current_command}` | The program running in front (`SessionInfo.program`). It is empty when the program the session started is itself in front, or for an ended session |
| `#{pane_current_path}` | The session's folder. It is empty when it is not known |

The terminal's fields asked at the start are answered with fixed values.

| Variable | Value |
| --- | --- |
| `client_termtype` | `subline-terminal` |
| `allow-passthrough` | `off` |
| `focus-events` | `on` |
| `pane_top`, `pane_left` | 0 |
| `status` | `off` |
| `status-position` | `bottom` |
| `window_bigger` | 0 |

- An unknown variable is empty, and `##` is `#`. Any other `#` is left as it is.
- Without `-p` (text shown on the status line) it does nothing and ends with 0.

### split-window

`split-window [-bdfhvIPZ] [-l N] [-p N] [-t T] [-c DIR] [-e NAME=VALUE]... [-F FORMAT] [-- COMMAND...]`: it is `run --beside` (the shell when there is no `COMMAND`).

- The new session's environment is the shim's environment (without [What a new session is not given](#what-a-new-session-is-not-given)) with `-e` added. A variable of the same name takes the value of `-e`.
- The new pane opens from the pane `-t` names (when it names a window, its first pane). The direction and the size become `--side` and `--size` of `run --beside` ([Place](beside.md#place)).

  | Flag | What it becomes |
  | --- | --- |
  | `-h` | `--side right`, `left` with `-b` |
  | `-v` | `--side below`, `above` with `-b` |
  | `-l N` | `--size`: N columns with `-h`, N rows with `-v` |
  | `-l N%`, `-p N` | `--size N%` |

  - When `-l` and `-p` are both given, it is `-l`.
  - Without `-h` or `-v`, `-b`, `-l` and `-p` are ignored, and the layout mode decides where the new pane goes. tmux splits with `-v` then, but a call that gives no direction is left to the layout mode.
  - When `-h` and `-v` are both given, it is the last one.
  - A size that cannot be read (not a number, 0, 100% or more) ends with 1 and makes no session.
  - `-f`, `-Z` and `-I` are taken and ignored.
- The new session's parent is the window (its first pane) of the pane `-t` names. When it names a teammate, it is still the leader. So a teammate's parent is one level deep (unless the user changes it by dragging in the list).
  - When the reference pane is not the window's first pane, after showing it beside, `Act::SetParent` sets the parent back to the window's first pane. Showing beside makes the reference session the parent.
- The calls with which Claude Code starts teammates come to this.
  - The first teammate is `-t <leader> -h -l 70%`: the leader's pane is split to the right and the new pane gets 70%.
  - The second is `-t <first teammate> -v`: the first teammate's pane is halved, one above the other.
  - So the leader is at the left and the teammates are stacked at the right. When there is no room, it is not shown and the reason is written to stderr (the teammate runs).
  - The `select-layout main-vertical` and `resize-pane -x 30%` after it do nothing ([Commands that do nothing](#commands-that-do-nothing)). So from the third on, unless the layout mode is auto, the panes split are not made even again. Whether to make them even is in [Open questions](../open-questions.md#select-layout-in-tmux-compatibility).
- With `-P` it prints the new pane in the format of `-F` (without it, as tmux does, `#{session_name}:#{window_index}.#{pane_index}`).
- Without `-d` the new pane takes the keys, as in tmux (`--focus`). Claude Code always gives `-d`.
- The daemon decides the session's name from the program's file name (`-1`, `-2`, … when another session uses it). For a shell's command line it is that shell's name, and without `COMMAND` it is the first number not in use.
- The folder is `-c`, and without it the shim's folder.
- It uses `beside` (the `place`, `start` and `show` of `run --beside`) as it is, on the connection that made the session. The reason it could not be shown is written to stderr.
- When the session was made, it prints that id and ends with 0 even when the window could not show it (the teammate runs, and can be seen in the sidebar). It ends with 1 only when the pane of `-t` is not there or the session could not be made.

How `COMMAND` is read (the same for `respawn-pane`):

- One word is a shell's command line (`$SHELL -c`, `/bin/sh` when `$SHELL` is not an absolute path).
- But when a word that is only a program's name (letters, digits and `_-./`) is on PATH, it is run directly and the session gets that name (`cat`). When it is not on PATH (a builtin or an alias of the shell), it is passed to the shell.
- Several words are a program and its arguments.

### respawn-pane

`respawn-pane [-k] [-t T] [-c DIR] [-e NAME=VALUE]... [-- COMMAND...]`: it ends that session's program and starts `COMMAND` in the same session (the id, the name, the parent) ([Changing the program](beside.md)).

- Claude Code first makes the pane with `cat`, and sends the teammate's command with this (`/bin/sh -c '…'` or one word).
- `COMMAND` is read as in `split-window`. Without it, it is the shell.
- It ends the program without `-k` too.
- The folder is `-c`, and without it the session's folder.
- The environment is the same as in `split-window`: not the earlier program's, but the shim's environment with `-e` added.
- It starts in an ended session too.

### list-panes

`list-panes [-as] [-t T] [-F FORMAT]`: it prints the window's panes, one to a line.

- The window is the window of the pane `-t` names.
- `-a` and `-s` are taken and ignored. There is one window.
- The window's first pane (the leader) is the first line, and after it come the sessions whose parent it is (`parent`) in the order they were made (the order of the ids).
- A removed session is not in the list, and an ended session stays (`#{pane_dead}` is 1).
- Without `-F` it prints as `#{pane_index}: [#{pane_title}] #{pane_id}`.

### send-keys

`send-keys [-t T] [-l] KEYS...`: Claude Code does not call it when it starts a teammate, but other tools made for tmux often use it, so it is there.

- Text is sent as it is, and a key's name is sent as its bytes: `Enter`, `Escape`, `Tab`, `BTab`, `Space`, `BSpace`, the arrow keys (`Up`, `Down`, `Left`, `Right`), `Home`, `End`, `PageUp` (`PPage`), `PageDown` (`NPage`), `Delete` (`DC`), `Insert` (`IC`), `C-letter`, `M-letter`.
- Nothing is put between the words.
- With `-l` everything is text.
- For an ended session it ends with 1.

### kill-pane

- `kill-pane -t T`: it ends the session and removes it from the list.

### select-pane

`select-pane -t T [-T TITLE] [-P STYLE]`

- `-T` becomes that session's name (`-1`, `-2`, … when it is the same as another session's). The note is not used, because it is overwritten every time the teammate tells its status.
- The focus is not moved, so without `-T` (also when it is empty) it does nothing.
- `-P` is taken and ignored.

### show-options

`show-options -Av -t T default-shell`: it prints the shell's path.

- The path is the shim's `$SHELL` (it is the shell of the leader's session), and `/bin/sh` when that is not an absolute path.
- Without `-v` it is `default-shell path`.
- `-A`, `-g`, `-p`, `-q`, `-w` and `-t` are taken and ignored.
- Any other option ends with 1.

### load-buffer

`load-buffer [-w] [-b NAME] [-t T] -`

- With `-w` it sends stdin to the clipboard. With a file's path in place of `-`, it is that file.
- The window that gets it is the window that shows the session of `TMUX_PANE`. `-b` and `-t` are taken and ignored.
- Bytes that are not UTF-8 become U+FFFD.
- Without `-w` it only puts it in tmux's buffer, and there is no such buffer, so it reads it, drops it and ends with 0. Claude Code calls this only when `-w` fails.

### Commands that do nothing

- Commands that change only the shape and options (`select-layout`, `resize-pane`, `set-option`, `set-window-option`) do nothing and end with 0. Their flags and arguments are not read.
- For each teammate Claude Code calls `set-option -p remain-on-exit` and `pane-border-format`, `select-layout main-vertical` and `resize-pane -x 30%`.

### Unknown commands and failures

- Any other command, an unknown flag of a command it takes, and a command line that could not be read (an option without its value, a `-t` that could not be read, arguments left over) end with 1.
- The command line is then left on stderr and in the terminal's log (`terminal.log` beside the daemon's socket). This is so that what a new version of Claude Code calls can be seen.
- When a command that was read fails (a pane that is not there, not being able to attach to the daemon and the like), it writes to stderr only and ends with 1. The shim does not start a daemon.

## What a new session is not given

A new session is not given `TMUX`, `TMUX_PANE` and the PATH the shim added. This is so that a teammate does not start teammates again inside itself, and does not take the leader's pane for its own.

- These three also go to the programs Claude Code starts (the shell tool and the like), so they are taken out when a client sends its process's environment to the daemon (`proto::env::process_vars`). So `run --beside`, `run -d`, `new -d` and a window opened from inside it do not pass them on either.
- On macOS, when a window is handed to an app that is already running, the calling process's environment is sent to the app as it is, and the app uses that environment for that window's sessions.
- `TMUX` is taken out only when it names this daemon's socket (and `TMUX_PANE` with it then), and a real tmux's is left.
- The shim's folder is taken out of PATH.
- `CLAUDECODE`, `CLAUDE_CODE_ENTRYPOINT` and the like, which Claude Code sets for its children, are taken out by the daemon in every session (`proto::env::RUN_VARS`). So a `claude` in a shell pane the shim started does not take itself to be inside another Claude Code.
- Claude Code's teammate command gives what it needs again on the command line (`env CLAUDECODE=1 …`).

## Structure

- `main` first looks at whether its own name (`argv[0]`) is `tmux` (Unix only).
- Reading the command line and filling the format (`#{…}`) are in one file, `crates/terminal/src/cli/tmux.rs`.
- What it does uses the CLI's existing functions (`beside::start`, `beside::show`, the list of sessions) and `Request::Session`.
- Opening the terminal's log file is done in one place, the core's `window::terminal_log` (shared with the macOS app and Windows' `subline-terminalw`).

## Tests

- One CLI test (`claude_code_starts_its_teammates_in_sessions_beside_its_own_through_tmux`) calls the commands Claude Code calls when it starts a teammate, in that order.
  - It looks at the arguments `subline-terminal claude` gives `claude`, at `TMUX`, `TMUX_PANE`, PATH and the link.
  - It calls `-V`, `display-message`, `list-panes`, `split-window -d … -- cat`, `set-option`, `show-options -Av default-shell`, `respawn-pane -k`, `select-pane -T`, the second teammate's `split-window`, `select-layout`, `resize-pane`, `send-keys` and `kill-pane` in turn, and each time looks at the session's id, name and `parent` and at the environment the teammate got.
  - It looks at whether an unknown command ends with 1 and is left in `terminal.log`.
- There is a CLI test that looks at whether the sessions of `run -d` and `run --beside` called in Claude Code's environment (`TMUX`, `TMUX_PANE`, the shim's PATH, `CLAUDECODE`) do not get those, and do get a real tmux's `TMUX`.
- There is a CLI test that looks at whether `split-window -t <teammate> -v -l 8` tells the window that shows that teammate to put it below, 8 rows, and whether the new session's parent is the leader.
- There is a CLI test that looks at whether the text of `load-buffer -w -` goes to the window that shows the session as `Notice::Clipboard`, and whether text without `-w` does not.
- Reading the command line, the direction and size of `split-window`, the forms of `-t`, the order of panes, filling the format, key names and reading `COMMAND` are looked at by the unit tests of `crates/terminal/src/cli/tmux.rs`.
- There is no tmux compatibility on Windows ([Panes inside a window](panes.md)).
