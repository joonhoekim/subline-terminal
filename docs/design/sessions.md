# Sessions and the daemon

[← Design](../design.md) · [한국어](sessions.ko.md)

A session is one shell with a name, and the daemon `subline-terminald` owns it. The daemon holds the PTY's master, the interpreted screen and scrollback, the name and the state, and keeps reading and interpreting the output even when there is no window. A session lives on when its window is closed, when the desktop session restarts and when the user logs out. That is why this program exists.

There is a hot restart so that sessions are not lost when the daemon is replaced by a new version either. A reboot ends the sessions.

## Name and state

- A session is one shell with a name.
- An unnamed shell gets a random free name from `names`, such as `turing` or `noether`. If all are taken, it gets the first free number.
- When the name given to a new session is already there, the daemon gives the first free one of `name-1`, `name-2`. When a name is typed in the window, a name that is taken is not sent, and the window says so on the spot ([Sidebar](sidebar.md)).
- When a session is renamed (`Act::Rename { to, numbered }`) to a name that is taken, the daemon refuses. When the request has `numbered`, it does not refuse and gives the first free one of `name-1`, `name-2`. The window and `rename NAME NEW` ask without `numbered`, and [tmux compatibility](tmux.md) asks with `numbered`.
- `names [COUNT]` prints names from a list in the binary that no session has (one whose program ended included), picked at random. They are for sessions whose work gives them no name, such as [members](agents.md#the-skill) the user asks for without a purpose: the names an agent makes up itself come again and again, and get numbers. It does not keep the names, so one that another session takes meanwhile gets a number as above.
- The daemon gives each session a number (`SessionInfo::id`), and the number stays when the name changes. A program in the session knows that number from `SUBLINE_TERMINAL_ID` in its environment.
- Where a command takes a NAME (`--parent`, `--of` and lists of names too), `.` is the session the command is called from (`SUBLINE_TERMINAL_ID`) and `#N` the session numbered N. The CLI sends these as `Target::Id`. Any other word is a name (`Target::Name`).
  - An agent names its own session without its name. Names change and `SUBLINE_TERMINAL_SESSION` is the first one, so a name may lead to typing into, or ending, another session that took it.
  - A number without `#` is a name, as names that are numbers (`1`, `2`) are common.
  - Outside a session `.` is an error (1).
  - `attach`, which opens a window, and `attach --here` attach by name, so the CLI finds the session's name now in the list and uses it.
- There are three states.

  | State | Meaning |
  | --- | --- |
  | Attached | The number of windows that show it. When a window is split, it is the number of panes that show it ([Panes](panes.md)). A terminal attached with `attach --here` is counted too |
  | Detached | No window shows it. The session is running |
  | Ended | The program has ended and the session [stays](#a-session-that-ended-by-itself). It holds the exit code and is in the list until the user clears it away |

- Closing the window detaches (the session lives).
- Ending is a separate act: the shell ends, or the user chooses "End the session".
- A session the user ended is removed from the list at once. One that ended by itself is removed or stays as ended by the rules [below](#a-session-that-ended-by-itself).

## The commands that open a session

### Opened without arguments

- The setting `start` decides.

  | Value | What it opens |
  | --- | --- |
  | `recent` (default) | The layouts that closed windows kept with the daemon, when there are any ([Panes](panes.md)). When there are none, the most recently used of the sessions that have not ended and are attached to no window. When there is none of those either, a new session |
  | `new` | A new session |

- Every place that starts the terminal without arguments, such as a window manager's terminal key, follows this one setting.
- `new [NAME]`, `attach NAME` and `run` have nothing to do with this setting.
- `last` has nothing to do with this setting either: it takes no layout out and opens by the rest of `recent`'s order (the most recently used session that is not attached, and a new session when there is none).
- However it is opened, the setting `sessions.sidebar` decides whether it opens with the sidebar shown ([Sidebar](sidebar.md)).

### A session that runs a program

- `subline-terminal run [--name NAME] [--] PROGRAM [ARGS...]` opens a new session that runs that program in place of a shell, and attaches to it.
- The program runs with its argv as given (it does not go through a shell).
- The name is `--name`, and without it the program's file name (on Windows without its extension). When it is taken, `-1`, `-2` is added.
- `--name`, `-d` and `--beside` are written before the program, in any order. Everything after `--` and from the program's name on is the program's arguments.
- The environment, the folder and `TERM` are the same as a shell's session. Shell integration is not put in, and the settings' `shell` does not change `SHELL` either.
- Whether the session stays after the program ends is in [A session that ended by itself](#a-session-that-ended-by-itself).
- The daemon keeps, with that program, that the session was started with a program and the file name of the command it was started with. While it runs, that program is the program in front in the session ([What programs expect](programs.md#the-folder-and-the-program-in-front)). So the guess of the status, `peers`, the topbar and the sidebar treat it as a program started from a shell ([Session status](status.md#guessed-status)).
- It is the command a desktop uses to start a program in a terminal (a `Terminal=true` app, "run in a terminal").

### Making one without a window

- `new -d [NAME]` and `run -d [--name NAME] [--] PROGRAM [ARGS...]` open no window: they only make the session, print its name and end. It is tmux's `new -d`. `-d` is also written `--detached`.
- The session starts in the folder the command was run in.
- The session's size is 80 × 24, and when a window attaches it becomes that window's size.
- `--parent NAME` (`new -d --parent NAME [NAME]`, `run -d --parent NAME …`) puts the new session under the session NAME ([The parent](sidebar.md#the-parent)). A program outside the sessions uses it to gather the sessions it starts under one in the sidebar.
- When the session of `--parent` is not there or has ended, no session is made and it ends with 1.
- `--parent` is used with `-d` only. A session shown beside has the session it is beside as its parent ([A program starting a session beside it](beside.md#the-parent)).

## A command's options

- A command's options are written in any order. They end at `--` or at the first word that is not one of them.
- An option given twice: the first is used. The repeat is dropped with its value, a warning (`subline-terminal: --name given again: the first is kept`) is printed on stderr, and the command goes on.
  - A program that builds a command line by adding options to it (a script, an agent) still runs the command it first meant when it puts an option in twice. The warning shows the mistake.
  - Two names of one option (`-d`, `--detached`) are the same option.
- The value of an option that takes one is the next word, even when it begins with `-` (`--name -x`). The value of `send --wait` may be left out, so the next word is its value only when it does not begin with `-`.
- A program whose name is the same as an option, such as `-d`, comes after `--` (`run -d -- -d`).
- The commands of tmux compatibility read options as tmux does ([Reading the command line](tmux.md#reading-the-command-line)).
- Words a command does not take end it with 2: no such command, an unknown option, an option whose value cannot be read (`--timeout soon`), a word missing. It prints the reason on stderr when there is one, and the command's usage. A session that is not there and other failures end with 1, a time to wait that ran out with 124 (`timeout`'s convention).
  - Scripts and agents tell "the command was written wrong" from "no such session" by the exit code alone.

## A session that two windows show

- Two windows can show the same session.
- The PTY's size follows the window that used the session last (attached, gave input or took the focus). The daemon keeps that client as the session's `owner`.
- When a window that is not the owner changes its size, the daemon only writes that size down, and applies it when that window uses the session.
- When the window that is the owner detaches, the window that is left becomes the owner and the session takes that window's size.
- When the session's size changes (the window that is the owner changed its size, another window became the owner, or the window that is the owner detached), the daemon sends the screen at the new size to the other windows that show the session at once. It does not wait for the program to draw again.
- The bell, notifications, the clipboard and the notification that a long-running command ended also go only to the window that is the owner. When there is no owner, they go to every window that shows the session.
- When no window shows the session, the bell stays as a mark in the list, and notifications and the notification that a command ended go to one window, the one opened last, with the session's name.
- When a window is split, it is the pane in place of the window ([Panes](panes.md)).

## Environment and shell

- A session starts with the environment told by the connection that made it. On each connection, a client tells the environment after the versions are matched (`Request::Environment`).
- The environment told is the client process's variables (the variables of another process, when the window was opened for that process) with the `shell` and `shell_integration.ssh` of the settings that the window or command read put over them. The side that opens the connection passes the settings, so each window of one process sends its own settings.
- A command that makes no session (`ls`, `kill`, `send` and so on) tells its own variables only, without settings.
- A session of a connection that told no environment starts with the daemon's environment.
- So the environment of the place where the daemon was first started (an SSH shell, inside another program) does not get into the sessions.
- A session starts in the folder the client gives. A session of a connection that gives none (a client on another machine: [Sessions on another machine](remote.md)) starts in `HOME` of its environment, so that the folder the daemon was started in does not get into the sessions.
- The terminal's variables are put over that: `TERM=xterm-256color`, `COLORTERM=truecolor`, `TERM_PROGRAM=subline-terminal+kitty`, `SUBLINE_TERMINAL_SESSION` (the session's name when its program started: after a rename, a respawn gives the new name), `SUBLINE_TERMINAL_ID` (the session's number), and, when there is a `subline-terminal` beside the daemon, `SUBLINE_TERMINAL_BIN` (the path of that file).
- What is not put into a session from the client's environment: the `XDG_ACTIVATION_TOKEN` and `DESKTOP_STARTUP_ID` given by what opened the window, and the variables Claude Code sets for its children ([tmux compatibility](tmux.md)), and the identity variables and tokens Orca sets for its agents ([Working with Orca](orca.md#orcas-environment-in-a-session)).
- The shell is chosen in this order.
  1. The settings' `shell` (a command line). It goes in `SUBLINE_TERMINAL_SHELL` of the environment the client sends to the daemon. This variable is not left in the session's environment.
  2. `SHELL` of the client's environment (the daemon's, for a client that told no environment).
  3. The user's shell as the system knows it, and `/bin/sh` when there is none.
- A shell chosen by the settings' `shell` becomes the session's `SHELL` too (a program in the session that starts "the user's shell" starts the same shell).
- When `shell` is empty, each platform chooses. What macOS and Windows choose is in [macOS](macos.md) and [Windows](windows.md).
- The conditions under which shell integration is put in are in [Shell integration](shell-integration.md).

## Ending

- When a session is ended, it is removed from the list, and the windows that showed it are told that it ended.
- SIGHUP is sent to the shell's process group and to the process group in front.
- A group still there after 1 second is sent SIGKILL, and then the shell is reaped. This wait is done on another thread.
- Ending an ended session only removes it from the list.
- A session whose parent is the removed session becomes a top-level session ([The sidebar's tree](sidebar.md#when-a-parent-ends)). So do the children of a session that ended by itself.
- How a session is ended on Windows is in [Windows](windows.md).

### A session that ended by itself

A session whose program ended by itself is removed from the list at once when the user saw it end and nothing is left to read. The windows that showed it do the same as [when a session is cleared away](panes.md#a-pane-whose-session-ended).

| When it ends | The session |
| --- | --- |
| A window (a terminal attached with `attach --here` too) shows it, and a shell ended (with any exit code) | Is removed |
| A window shows it, and a program started with `run` ended with 0 | Is removed |
| A window shows it, and a program started with `run` ended with another code | Stays as ended |
| There is no exit code (killed by a signal, the PTY lost) | Stays as ended |
| No window shows it (the command that starts it with `run -d` or `new -d` does not show it either) | Stays as ended |

- A shell's exit code is its last command's and does not mean an error. So a shell's code is not looked at.
- The sessions that stay are to be read later: the output of a program that ended with an error, the result of work run with `run -d` (`capture`, `wait --exit-code`).
- The CLI can read retained results. The window [moves on](panes.md#a-pane-whose-session-ended) whatever the exit code.
- Before it is removed, the list is sent once with the session ended and its exit code. A `wait` or `events` that is running gets the exit code from there.

### A session ended for lack of memory

- When the kernel ends a session's program for lack of memory, the list keeps that (`out_of_memory`) and the windows tell of it with their line and a notification. If it looked as though the program had ended by itself, there would be no way to find the cause.
- It is taken to be so when the program ended by SIGKILL and `oom_kill` in `memory.events` of the daemon's cgroup (v2) grew within the 5 seconds before. One kill counted stands for one session. A program started with `run` that ended with 137 counts too, since `sh -c` tells so of what it ran; a shell that ended with 137 does not, since that is its last command's code. Another process of the cgroup killed at that moment can still be mistaken for it. Anybody can send SIGKILL, so the signal alone does not tell. Where that file cannot be read (another OS, cgroup v1) nothing is told.
- It is known only of the program that started the session. When a command inside a shell was ended, the shell says `Killed`.

## The size of the scrollback

- Each session keeps `scroll.history` rows. A cell is 24 bytes, so 10,000 rows of 100 cells are 24 MB. Rows take memory as they fill, so a session with little output takes little. The limit of 100,000 rows is 240 MB for one session at that width.
- A changed setting reaches running sessions too. Made smaller, it does not remove rows a session already has: text lost to a slip in the settings could not be brought back. That session grows no further than what it has.

## Muted sessions

- The daemon holds a session's `muted` and hands it over in a hot restart. Held by each window, it would have to be set again in every new one.
- When the parent is muted, the sessions under it tell nothing either. Muting the one session that started many workers makes them all quiet.
- What is muted is the telling, not the status. The list, `wait` and `events` are as before. So a permission question of a muted session shows in the list, and is not told.

## Where the daemon lives

- The terminal starts the daemon when it first needs it: when it cannot attach to the socket it starts the daemon and attaches again (it waits up to 5 seconds).
- The commands that start it are opening a window, `new -d`, `run -d`, `run --beside`, `attach --here`, `claude` and `daemon restart`. The other commands (`ls`, `kill`, `send`, `capture` and so on) do not start a daemon when there is none: `ls` prints nothing and ends with 0, and the rest end with an error.
- The program started is the one `SUBLINE_TERMINALD` names, without it the `subline-terminald` beside `subline-terminal`, and without that the one on PATH.
- When a daemon already answers on the socket, the newly started daemon ends at once.
- When it is started it is detached into a new session (setsid) with its standard input and output at `/dev/null`, so it stays when the window or terminal that started it ends.
- When the daemon starts it closes the fds its starter had open, keeping only standard input, output and error. Left open, every program of a session would inherit them, and whoever reads the starter's pipe would wait until the daemon ends. A daemon started by a hot restart does not close them: what is open is the PTYs and the socket handed over.
- It is not put in the systemd user service (`user@<uid>.service`): with linger off, that goes down with the last login session.
- A process left in the login session's cgroup lives when logind has `KillUserProcesses=no` (the default of most distributions). That the daemon lives after logging out depends on this setting.
- On a machine with `KillUserProcesses=yes` the daemon does nothing about it. How to keep it alive there is in [Open questions](../open-questions.md).
- Where the daemon lives and when it ends on macOS and Windows is in [macOS](macos.md) and [Windows](windows.md).

## Socket

- The socket is `$XDG_STATE_HOME/subline-terminal/sock` (`~/.local/state` when `XDG_STATE_HOME` is not set or is not an absolute path). macOS is the same.
- It is not put in `/run/user/<uid>`: that is deleted when the last login session ends.
- The folder's permissions are 0700.
- When `SUBLINE_TERMINAL_SOCKET` is set, that path is used (for tests, and for starting a development daemon apart). It is looked at first on every platform.
- Where it is on Windows is in [Windows](windows.md).

## Hot restart

Replacing the daemon with a new version would end the sessions it owns. So there is a hot restart.

### The daemon

- The daemon execs the new program while holding the PTYs' fds and the listening socket (`--resume` is given the state's fd and the socket's fd). The PID stays, so the sessions' programs are still the daemon's children.
- The sessions' state is handed over in a memfd. A terminal's state is handed over as the VT bytes that draw it again (the dump), and the new daemon feeds the dump to a new terminal of the same size.
- Every connection is dropped and the windows attach again.
- The daemon tells the stamp of its own program file as it was when the daemon started (its size and modification time) in `Notice::Hello`.
- The client of a command that starts the daemon ([Where the daemon lives](#where-the-daemon-lives)) compares that stamp with the stamp of the daemon file it would start, and when they differ it requests a hot restart with that file (`Request::HotRestart`). It requests one too when the daemon's protocol is older. When that daemon already is the file it would start (`SUBLINE_TERMINALD` points at a build of another protocol), it makes no request and ends with an error. When it cannot find the daemon file it would start, it does not compare and attaches as it is.
- `subline-terminal daemon restart` does only this.
- The build the daemon became may speak another protocol than the client, as when going back to an earlier version (the new `subline-terminal`, given the earlier daemon with `SUBLINE_TERMINALD`). The sessions go on, but that client cannot talk to the daemon: it tells what the daemon became and that the sessions go on. `daemon restart` did what it was asked and ends with 0, and any other command ends with an error.
- No request is made to a daemon whose protocol is earlier than the first one published, because there are no messages shared with it ([Between the daemon and the terminal](protocol.md)). Any command that meets such a daemon only says hello, and ends with an error that gives that daemon's pid (when the system tells it) and how to end it. `ls` too prints that error and not an empty list.
- `subline-terminal daemon restart --end-sessions` ends such a daemon by its pid (only the very process that answered the hello), waits up to 5 seconds for the socket to stop answering, and then starts this version's daemon. There is no way to take the sessions over, so that daemon's sessions end with it. When the pid is not known, it does not end the daemon and ends with the same error. When the daemon is not such a daemon, it is the same as `daemon restart`.
- `subline-terminal daemon status` only says hello, and tells which of the cases above the running daemon is in, with one line and its exit code ([Guide](../guide.md#windows-and-sessions)). It neither starts nor replaces a daemon. The install script asks with this before it changes anything ([Install](../install.md#the-running-daemon)).
- The client that made the request waits up to 5 seconds for the daemon to drop the connection, and then attaches again. When the connection is not dropped in that time, it ends with an error.
- When the program requested is already its own, or when a hot restart is already under way, the daemon refuses (`Notice::Error`).
- When the daemon's protocol is newer than the client's, the client makes no request and tells the user to open a new window (it does not go back to the old version).
- When there are programs of sessions that are being ended, the daemon waits up to 1.5 seconds before it execs.
- When it cannot exec, the daemon starts reading the PTYs again and tells the client that made the request why.
- It does not stop in the middle of an escape sequence or a character. After it is told to stop reading, it reads for up to 200ms more to get the rest.
- What a synchronized update is holding back is drawn before it is handed over.
- Titles and notifications that came while it was stopping are handed over too. When many events are waiting, they are taken for 200ms only, and after that only that a program ended and a program's queries are taken.
- Input not yet written to the program (typed text, answers to queries) is handed over too.
- After the sessions are restored, SIGWINCH is sent to the program in front (a full-screen program draws again. This is because there are things the dump could not carry).
- When a program taken over has already been reaped or its PTY cannot be read, that session becomes an ended session without an exit code.
- What is handed over and what is not:

  | Handed over | Not handed over |
  | --- | --- |
  | The name, the number, the title, the size, the folder the shell told, the exit code, the name of the program the session was started with | Progress |
  | The times of the last output, use and notification, the time a window last saw it, the bell | The connections and the `owner` (the windows attach again) |
  | The told status and note, the told last lines ([Session status](status.md)) | The colours the window told |
  | The pictures, the layouts the windows kept, the sessions' parents and folding ([The sidebar's tree](sidebar.md#the-tree)), the number of the last `ticket` given ([Starting beside](beside.md)) | |
  | The order of the list, the number for the next session | |
  | Whether there is text the user typed and did not send ([Text the user is typing](agents.md#text-the-user-is-typing)) | |
  | Whether another session started the session, whether its status is kept until nobody is there, the messages to the phone not sent yet ([Sending to a phone](status.md#sending-to-a-phone)) | How many messages were sent in the last minute |

### The format of the state handed over

- The state is one record, and each session has its own record inside it. A record is its fields written one after another. A session's record has its length in front, so it can be skipped without knowing all its fields. There is no version in the bytes.
- The baseline is the fields of the first version published. All of those fields must be there, and state written by a build earlier than that is not read.
- The format grows in one way only.
  - A new field is added after the last field of its record. When the bytes end before that field, a build that did not have the field wrote them, and the field is read as its default.
  - A field is not removed, the order is not changed, and the way a field is written is not changed.
  - The bytes after the last known field are not read. They are a newer build's fields.
  - When the bytes end in the middle of a field, it is an error, and none of the state is taken.
- Fields that are added together are written as one field (a tuple). This is so that bytes with the first of them and without the later ones are an error.
- A daemon that could not read the state writes that to stderr, closes the PTYs that were open across the exec, which ends their programs (it waits up to 1 second for them to end and reaps them), and starts on the same socket without sessions.

### The dump

- The dump carries every line of the scrollback and the screen with its colours, and after them the cursor, the modes and the title.
- The modes it carries: autowrap, origin, insert, LNM, 1005, 1007, 1042, the application modes of the cursor keys and the keypad, the cursor's shape and whether it shows, the mouse, focus, bracketed paste and kitty keyboard modes the program turned on, and 2031, 2048 and 1016, which the parser does not know and the daemon keeps itself.
- It also carries the saved cursor, the character sets, the pen, the colours the program set, the colour and shape of underlines, and hyperlinks (OSC 8).
- The scroll region and the tab stops are not carried, because `alacritty_terminal` does not make them public.
- A full-screen program's screen is carried, and the screen under it is not.
- The same dump is used for [passthrough attach](attach-here.md). There it does not carry origin, 1007 and 1042, and writes the cells of pictures as blank cells.

### Windows that were open

After the daemon is hot restarted, a window that was open decides what to do in this order.

1. When its own program file has changed (installed again in the same place: `install.sh`, a package), it execs that file and becomes a window of the new version.
2. Otherwise it becomes the `subline-terminal` on PATH. This is only when that is not its own program, the running daemon differs from the daemon it would start, and the daemon beside that program is the running daemon (when the running daemon's protocol is newer and its stamp is not received: when the daemon beside that program differs from the daemon it would start). With nix, which installs each version in a different folder, the old window's folder is as it was, so the new version can be found through PATH only.
3. When it is neither, it attaches again as the same program.

- Without this order, on nix an old window would try to go back to the old daemon (when the protocol is the same) or fail to attach and close (when the protocol differs).
- When it attaches again, it opens the window's connection and every pane's connection together. When even one cannot be opened it closes them all, and tries again every 500ms. Meanwhile the window draws and takes input, and the context line shows that it is connecting again.
- When they cannot be opened after 10 seconds, the window closes.
- The daemon hands over how many windows showed each session, and the new daemon counts those windows as attached for 10 seconds, until they attach again. So a session a window showed does not become `detached` in the lists of that time (`ls`, the sidebar), and another window does not take it for one that no window shows and open it. Bells and notifications go by the windows really attached.
- When the daemon is gone and the socket does not answer, the window's connection starts a new daemon. The window stops while it waits for the daemon it started.
- How a window gets its panes and the sessions it showed back when it attaches again is in [Panes](panes.md).
- macOS hands the state over by another means than a memfd, and Windows has no hot restart. [macOS](macos.md), [Windows](windows.md).

## Reboot

- A reboot ends the sessions and their programs. Claude Code goes on with `claude --continue`.
- No program is started again by itself after a reboot. A command that was running may not be safe to run twice.
