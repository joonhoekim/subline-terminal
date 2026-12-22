# Guide

[한국어](guide.ko.md)

How to use subline-terminal. Installing is in [Install](install.md), why it behaves this way in [Design](design.md), and what is not done yet in the [Roadmap](roadmap.md).

## What it is

- `subline-terminald` (the daemon) owns the sessions. A session is one shell (or program) with a name.
- `subline-terminal` (the terminal) opens windows and draws the sessions. The left of a window is the list of sessions (the sidebar), the right is the attached session. When the right is split into several panes, each pane shows one session.
- A session keeps running in the daemon when its window is closed or is killed. The daemon starts by itself when the terminal first needs it. It is not started separately or registered as a service.
- Linux is Wayland only (there is no X11 window). macOS is 13 or newer. Windows is 10 1809 or newer.

## Install

Installing and updating on each platform are in [Install](install.md). Everywhere, run `tools/install.sh` in the repository, and on NixOS install with the flake.

- `subline-terminal` is long to type. The install script makes the short name `slt` in the same folder, as a symlink. `slt ls` is the same as `subline-terminal ls`.
- Other names can be symlinks too. The simplest way is to give the install script the names: `tools/install.sh --short slt,st` ([Install](install.md#the-short-name)).
- The commands below are all written with `subline-terminal`. Typed with the short name they are the same.

### What to know on macOS

- One process opens many windows. `subline-terminal new`, `attach` and `run` typed in a shell have the running app open a window. Each window starts sessions with the settings that window read (`shell`, `shell_integration.ssh`).
- Cmd+Q or closing the last window ends the app, and the sessions live on. Sessions end at logging out and at a reboot.
- Opening a shell script (`.command`, `.sh` and so on) with subline-terminal in Finder opens a window that runs it in that script's folder (choose it under "Open with" in the file's info). The window stays after the script ends.
- When Mission Control's Ctrl+number is on, Ctrl+1–9 does not reach the window (use Cmd+1–9).
- The stderr of an app started from Finder or the Dock (a panic's place and backtrace included) is kept in `terminal.log` ("Error logs" below). The file's size is looked at only when the app starts.
- zsh, the default shell of macOS, has no shell integration ("Shell integration" below), so the features that need the integration do not work. To use them, set `shell = "bash"`.

### What to know on Windows

- From the Start menu and File Explorer it is opened with `subline-terminalw.exe` (which starts `subline-terminal.exe` without a console window). Its stderr is kept in `%LOCALAPPDATA%\subline-terminal\terminal.log`.
- The settings file is `%USERPROFILE%\.config\subline-terminal\config.toml` (the same outside Git Bash). When no font is set it is Cascadia Mono, or Consolas when that is missing.
- Copy and paste convert line endings to Windows' own (CR LF).
- The shell is the program `SHELL` points at with a Windows path (bash, in a window opened from Git Bash), without it `pwsh.exe`, then `powershell.exe`. The PowerShell integration tells only the prompt's boundaries and the current folder. The built-in prompt themes work in bash only.
- There is one process for each window. Sessions end at logging off and at a reboot. Ending the daemon in Task Manager leaves the shells.
- Of the links that are Ctrl+clicked, only `http`, `https` and `mailto` addresses are opened by the browser and the mail program. File links and the settings file are opened in Notepad and folders in File Explorer, and programs are not run.
- What is not there: hot restart, notification banners (the taskbar button flashes), the window's opacity, `attach --here`, `subline-terminal claude`.
- When `conpty.dll` and `OpenConsole.exe` (Windows Terminal's) are beside the executable or on `PATH`, they are used in place of the system's conhost.

### Error logs

- The daemon and the windows write their errors to files in the folder of the daemon's socket (`~/.local/state/subline-terminal` by default, `%LOCALAPPDATA%\subline-terminal` on Windows): the daemon to `daemon.log`, the windows to `terminal.log`. Past 1MB a file is moved to the same name with `.old`, and the one before it is dropped.
- `subline-terminal logs [-n LINES]`: prints the path of each and its last LINES lines (20 by default). The times are UTC.
- Only what went wrong and the place of a panic are written, never what a terminal shows, typed text or prompts. A panic message put together at run time may quote the text being worked on, so the file has only its place, and the message goes to stderr alone.
- When the disk is full or the folder cannot be written, only the log is missing: the program goes on.

## Using it

### Windows and sessions

| What is done | Command |
| --- | --- |
| Opening a window (as the setting `start` says: the split window closed last, the most recent session, or a new session) | `subline-terminal` |
| Opening a window on the most recent session that no other window shows (a new session when there is none. A closed window's layout is not restored) | `subline-terminal last` |
| Opening a window on a new session | `subline-terminal new [NAME]` |
| Attaching to an existing session in a window | `subline-terminal attach NAME` |
| Attaching inside the current terminal (VS Code and others) | `subline-terminal attach --here [--create] NAME` |
| A session that runs a program in place of a shell (without `--name` the name is the program's file name) | `subline-terminal run [--name NAME] [--] PROGRAM [ARGS...]` |
| Making a session only, without a window (prints the name) | `subline-terminal new -d [--parent NAME] [--cwd FOLDER] [NAME]`, `subline-terminal run -d [--parent NAME] [--name NAME] [--] PROGRAM [ARGS...]` |
| Starting a session in the pane beside the current session (prints the name, "A program starting a session beside it" below) | `subline-terminal run --beside [--focus] [--of NAME] [--side SIDE [--size SIZE]] [--name NAME] [--] PROGRAM [ARGS...]`, `subline-terminal attach --beside [--focus] [--of NAME] [--side SIDE [--size SIZE]] NAME` |
| The panes of the window that shows the current session ("A program starting a session beside it" below) | `subline-terminal layout [--arrange] [--of NAME] [--json]` |
| Claude Code's teammates in the panes beside it (macOS, Linux, "Claude Code's agent teams" below) | `subline-terminal claude [ARGS...]` |
| The list of sessions (the name, the state and the title: lined up on a terminal, separated by tabs when piped) | `subline-terminal ls` |
| The list of sessions as JSON, one line each time it changes | `subline-terminal ls --json`, `subline-terminal ls --watch` |
| Status and `say` for a session and its descendants as JSON | `subline-terminal ls --reports NAME` |
| The current session (JSON), telling the current session's status | `subline-terminal self`, `subline-terminal status busy\|idle\|waiting\|done\|error [NOTE]`, `status clear` |
| The status and the note of other sessions (the name, the status and the note, separated by tabs) | `subline-terminal status --of NAME...` |
| Why the status of other sessions is so (what told it, the guessing rule, whether it is after MARK) | `subline-terminal status --of NAME... --why [--since MARK]` |
| Sending the user a message, to a phone for one ("Telling your phone" below), a test of that | `subline-terminal push [--title TITLE] TEXT`, `subline-terminal push --test` |
| The other sessions working in the same git work tree | `subline-terminal peers [--json]` |
| Waiting for one of several sessions (with `--all`, all of them) to come to a status | `subline-terminal wait NAME... [--all] [--for STATE[,STATE…]] [--next \| --since MARK] [--timeout 20m] [--exit-code]` |
| Waiting until the program took the text sent (needs the agent's hook) | `subline-terminal wait NAME --taken --since MARK [--timeout 1m]` |
| A line of JSON each time a session is made or ends, a status changes or a message passes between sessions | `subline-terminal events` |
| Ending a session | `subline-terminal kill NAME` |
| Ending every session of a git work tree (those whose folder or folder told to work in is in the one PATH is in; prints the names ended) | `subline-terminal kill --tree PATH` |
| Renaming a session (refused when another session has the name) | `subline-terminal rename NAME NEW` |
| Silencing a session and those under it, and undoing that | `subline-terminal mute NAME`, `subline-terminal unmute NAME` |
| The open windows (the number, `focused` when it has the focus, and the sessions shown, separated by tabs), and bringing one to the front (fails when the desktop does not give it the focus within a second) | `subline-terminal windows [--json]`, `subline-terminal windows front NUMBER` |
| Getting names no session has (COUNT of them, one without it; each on a line) | `subline-terminal names [COUNT]` |
| Sending text to a session (with `--file` a file's text, with `--enter` an Enter too, with `--paste` as a paste where the program asks for one, with `--mark` it prints the time `wait --since` takes) | `subline-terminal send NAME (TEXT \| --file PATH) [--enter \| --paste] [--mark] [--no-wait]` |
| Sending one key to a session | `subline-terminal send NAME --key KEY` |
| Reading a session's text (the scrollback too, with `-n` that many of the last lines, with `--rows` the screen's rows as they are) | `subline-terminal capture NAME [-n LINES] [--rows]` |
| Reading the screen with its colours as JSON (with `--watch` a line each time it changes) | `subline-terminal capture NAME --json [-n ROWS] [--watch]` |
| Seeing the sessions in a phone's browser ([below](#seeing-the-sessions-from-a-phone-serve)) | `subline-terminal serve [--input] [--answer] [--start]` |
| The commands typed in a session (the exit code, the time taken, the command) | `subline-terminal history NAME` |
| Running one line in a session and waiting for it to end | `subline-terminal exec NAME -- COMMAND...` |
| Replacing the daemon with the new version on the disk | `subline-terminal daemon restart` |
| Seeing what the running daemon is (changes nothing) | `subline-terminal daemon status` |
| Ending a daemon that cannot hand its sessions over and starting the new version's daemon | `subline-terminal daemon restart --end-sessions` |
| How to use all the commands | `subline-terminal help` (`--help`) |
| How to use one command | `subline-terminal help COMMAND` (`COMMAND --help`) |
| The version and its release date (also the protocol and the build of the daemon it starts) | `subline-terminal --version` |

- An unnamed shell gets a random free name from `names`, such as `turing` or `noether`. If all are taken, it gets the first free number. A session of `run` has the program's file name as its name. When another session uses the name given, `-1`, `-2` is added after it.
- Where a command takes a NAME, `.` or `#N` can be given in its place. `.` is the session the command is called from (`$SUBLINE_TERMINAL_ID`; outside a session it is an error), and `#N` the session numbered N (`id` in `ls --json`). The number stays when the session is renamed, so text is not typed into the wrong session when another took the old name meanwhile. A number without `#` (`52`) is a name.
- Exit codes: words a command does not take (no such command, an unknown or wrong option, a word missing) end it with 2, and it prints the command's usage on stderr. A session that is not there and other failures end with 1, a time to wait that ran out with 124 (as `timeout` does).
- Closing a pane or a window (Ctrl+Shift+W, on macOS also Cmd+W. With one pane the window closes) only detaches from the session. Attach again with `subline-terminal` or `attach NAME`. On attaching again, the screen and the scrollback are as the daemon kept them.
- The window lists only running sessions. A session leaves the window as soon as it ends, whatever its exit code. For results the daemon keeps, `ls` shows `ended`. Use `capture` and `wait --exit-code` to read them and `kill` to remove them.
- Two windows can show the same session. The session's size follows the window that last had input or took the focus. When that window changes the size, the other windows that show the same session soon get the screen at the new size.
- When the running daemon is of an earlier version, the commands that open a window or make a session, and `daemon restart`, hot restart that daemon and replace it with the new version with its sessions kept. A daemon older than the first protocol published cannot hand its sessions over: the command gives that daemon's pid and how to end it (`subline-terminal daemon restart --end-sessions`) and ends with an error. `daemon restart --end-sessions` ends that daemon and starts the new version's daemon. That daemon's sessions end with it. When the system does not give the pid, the command says to end the daemon process by hand (on Windows, in Task Manager).
- `daemon status` prints one line about the running daemon. The first word is its kind, and after it come `protocol=`, `pid=` and `build=`, as far as they are known. The exit code tells the kind too.

  | First word | Exit code | What is running |
  | --- | --- | --- |
  | `same` | 0 | A daemon of the build this `subline-terminal` starts. `daemon restart` has nothing to replace |
  | `none` | 10 | There is no daemon |
  | `restartable` | 11 | A daemon that `daemon restart` hot restarts |
  | `incompatible` | 12 | A daemon that cannot hand its sessions over. `daemon restart` ends with an error and `daemon restart --end-sessions` ends it |
  | `newer` | 13 | A daemon with a newer protocol. `daemon restart` ends with an error and the daemon stays as it is |
- Inside a session there are `SUBLINE_TERMINAL_SESSION` (the session's name when its program started) and `SUBLINE_TERMINAL_ID` (the session's number, the same when the name changes).

### Panes

One window is split into several panes to see sessions side by side. Each pane shows one session, and keys go to the pane that has the focus.

| Key (default) | Name in `[keys]` | What it does |
| --- | --- | --- |
| Ctrl+Shift+D | `split` | A new pane with a new session (in the current session's folder). The layout (`panes.layout`) decides where |
| (none, on macOS Cmd+D and Cmd+Shift+D) | `split-right`, `split-down` | Splitting right and down |
| (none) | `split-left`, `split-up` | Splitting left and up |
| Ctrl+Shift+←→↑↓ | `focus-left` and so on | To the pane on that side. When there are several, the one that had the focus last. In the leftmost pane ← goes to the sidebar's list of sessions, in the list ↑↓ choose a session and → goes to the pane |
| Ctrl+Shift+] · [ (on macOS also Cmd+] · [) | `next-pane`, `previous-pane` | The next and the previous pane |
| Ctrl+Shift+M | `promote-pane` | The focused pane to the master's place (in auto and master stack) |
| Ctrl+Shift+S | `resize-panes` | Changing size and place with the keys (below) |
| Ctrl+Shift+Enter (on macOS also Cmd+Shift+Enter) | `zoom-pane` | Showing the focused pane alone over the whole terminal area, and putting it back when pressed again |
| Ctrl+Shift+\\ | `fold-panes` | Folding every pane but the main one (the master, or the focused pane when there is none) to its header, and opening them all when pressed again. The folding button at the topbar's right does the same |
| Ctrl+Shift+I | `view-panes` | Folding the other panes and viewing their sessions in a new window, and opening them all when pressed again |
| (none) | `fold-pane` | Folding the focused pane, or keeping it open |
| (none) | `move-pane-left` and so on | Swapping places with the pane on that side |
| Ctrl+Shift+W (on macOS also Cmd+W) | `close-pane` | Closing the pane. The session stays in the list. The window closes when it is the last pane |
| (none) | `equalize-panes`, `retile-panes`, `arrange-panes`, `transpose-panes`, `pane-to-window`, `close-window` | Making the sizes even, laying out again in the layout's shape, arranging by what the sessions do (auto, below), turning the layout the other way, the pane's session to a new window, closing the window |

- The terminal has the panes' keys (←→↑↓, ] [, M, S, Enter, \\, I) only in a split window. With one pane they go to the program. While the sidebar shows, the terminal has ← even with one pane (it goes to the list), and while the list has the keys it has ↑↓→ too. Otherwise they go to the program. To move with other keys as well, give them to `focus-up`, `focus-left`, `focus-down` and `focus-right` in `[keys]`. At the first split the window's context line shows those keys once.
- Pressing or tapping another pane only moves the focus (it does not go to the program). Text being composed goes into the pane it was typed in before the focus moves.
- Scrolling with the wheel and with fingers, and the pinch, are taken by the pane under them (the focus stays).
- Dragging the border between panes changes their sizes, and pressing it twice makes them even. Dragged so small that only the header would show, a pane folds.
- During `resize-panes` (Ctrl+Shift+S, or the resizing button at the topbar's right while there are two panes or more) the pane's context line shows the keys. ←→ move the focused pane's right border (the left one when there is none) by 4 cells, and ↑↓ its bottom border (the top one when there is none) by 2 rows. With Shift it is four times that. Ctrl+arrow keys swap places with the pane on that side, `m` swaps with the master, and `s` or `=` makes them even (Ctrl+Shift+S and then S evens them, and the arrows adjust from there). These keys are changed by the `resize-…` names in `[keys]` (the table below). Esc and Enter end it, and any other key (Hangul input included) ends it too and does not go to the program. It also ends when the keys go to another pane, the sidebar or the palette, or when the window loses the focus. On macOS Spaces and Mission Control use Ctrl+arrow keys, so unless they are freed in System Settings, give `resize-move-…` other keys or use `move-pane-*` in the command palette. The session's size changes 0.1 seconds after the last key.
- Showing one pane alone (Ctrl+Shift+Enter, pressing the pane's header twice, [Pane alone] in the menu): the focused pane takes the whole terminal area without a header, and the topbar shows it, as `pane 2 of 3 alone`. The sessions of the hidden panes keep their size. Moving the focus, splitting or changing the layout undoes it first. It stays after a hot restart.
- A folded pane shows its header only (the status is there too). It opens when it is pressed or gets the focus, and folds again when the focus leaves. Its session keeps its size while it is folded. [Keep open] in the menu and `fold-pane` keep it from folding again.
- The new window `view-panes` (Ctrl+Shift+I) opens follows the main session's group: a session started beside the main one after that opens folded in this window and as a pane in the new one, and a session whose pane is closed in this window closes in the new one too. Opening sessions marked in the sidebar with [View in a new window] folds their panes in this window as well (`fold_viewed = false` turns it off).
- Pressing a pane's header only moves the focus. The ✕ at its right end closes that pane. Dragging the header (with a finger, after a long press) moves the pane: dropped on a side of another pane the two share that pane's place half and half, dropped on its centre the two swap places, and dropped on an edge of the terminal area it gets 1/3 of the area along that whole side. Where the panes could not keep their minimum size it is not moved, and the window's context line says so. Esc stops it.
- Dragging a session of the sidebar into the terminal area (with a finger, after a long press) opens it in a pane. Where it goes is as when dragging a pane's header, and dropped on a pane's centre that pane shows the session. The session dropped joins that pane's group. When this window already shows the session, its pane is moved. That is why a session in the list shows when it is let go without dragging, not when it is pressed.
- When there is no room to split (20 cells × 5 rows for each pane) nothing is opened, and the window's context line says so.
- When the window gets narrow, first the sidebar collapses (when the width the panes need at their smallest is not left), and when the panes still do not fit the focused pane shows large, under the headers of all the panes as titles. Pressing a title shows its pane (with `small = "alone"` the focused pane shows without titles). Meanwhile the focus keys change which pane shows, and splitting, [Open beside], moving, resizing, showing one pane alone and changing the layout are not done, with the reason said in the window's context line. It goes back when the window gets wider.
- The sidebar marks the sessions that the window's panes show. Choosing such a session moves the focus to that pane. Choosing the most recent session skips those sessions. [Open beside] in the sidebar's session menu and in the command palette, and Ctrl+Enter in the list (`list-open-beside`), open that session in a new pane.
- When a bell or a notification comes in a pane that is not focused, that pane's header gets a `!`. When the window has no focus, a notification is shown.
- The pane of a session removed from the list elsewhere closes (with one pane, it shows the session nearest to that one in the list that no other window shows. If all are shown, it shares one. Only an empty list starts a new session).
- When a window hot restarts, it opens its panes and layout as they were. The panes of sessions gone in the meantime are left out.
- When a window with two or more panes is closed, its layout (the layout mode, the shape, the ratios, the sessions, the focus, showing one pane alone) is kept with the daemon. A window opened with `start = "recent"` (`subline-terminal`) restores the layout closed most recently. Each time such a window is opened one closed window comes back, the most recent first, and when all are back it opens the most recent session. A session renamed in the meantime comes with its new name, and a session removed or shown by another window is left out as if its pane had been closed. On macOS, ending the app with Cmd+Q keeps the layouts of all windows (those with one pane too) with the daemon at once, and when the app is opened next those windows open again in the order they were opened. The layouts kept (those of the 8 most recent closings at most) are lost when the daemon ends or at a reboot.
- The layout is changed with [Layout: auto], [Layout: master stack], [Layout: BSP] and [Layout: even] in the command palette. The default is auto.
- Auto places the panes by what their sessions do: the main session takes the full height at the left, the agents (Claude Code and the like, and sessions that told a status with `subline-terminal status`) are in a grid at its right, and the rest (a dev server, a log, a shell) are in a low strip under the grid. The grid has the number of columns that shows the main session nearest to 80 columns × 24 rows and the agents nearest to 40 × 18. When the terminal area is taller than it is wide, the main session is at the top.
  - It arranges them by itself when a pane opens or closes and when a pane's session becomes an agent. The main pane stays; `promote-pane` makes another pane the main one. It does not arrange them when a pane is split in a given direction or moved by its header, or when the window is resized. With `auto_arrange = false` it does not arrange them by itself.
  - `arrange-panes` arranges them so once in any layout. The main pane is then the session that started the other panes' sessions. A program does it with `subline-terminal layout --arrange`.
- Master stack is one large pane (the master) and the panes in one line beside it (the stack). The stack is one above another at the master's right (`stack = "right"`), or the master takes the whole width at the top and the stack is side by side below it (`stack = "below"`). A new pane goes at the end of the stack.
- Even puts all the panes in one line at the same size. A new pane goes at the end of the line, and adding or closing a pane makes them the same size again. With `even_direction = "auto"` the line runs along the longer side of the terminal area. The line of `auto` turns with the window's size: when the other side grows longer by more than 10% the line runs along it, the panes' order and shares kept. A line set to `row` or `column`, and a layout whose shape docking or a directed split changed, stay when the window is resized, and `retile-panes` fits them again. [View in a new window] and [Move to a new window] of the sessions marked in the sidebar open the new window in even.
- `transpose-panes` ([Turn the layout the other way] in the command palette) turns that window's layout the other way: the stack at the right goes below, and the stack below goes to the right. The ratios of the sizes stay. The `stack` setting is where the stack is when a window is first split and when the layout is changed to master stack, and a split window stays as it was turned.
- The settings are in `[panes]`:

```toml
[panes]
layout = "auto"           # by what the sessions do, or "master-stack", "bsp": splits the focused pane in half along its longer side, "even": all the panes in one line at the same size
auto_arrange = true       # in auto, arranges the panes when one opens or closes
stack = "right"           # or "below": the master at the top, the stack side by side below it
master = 0.667            # the master's size in master stack (the width with the stack at the right, the height with it below)
even_direction = "auto"   # or "row" (side by side), "column" (one above another): the direction of even's line
dim = 0.3                 # dims the panes that are not focused, 0 leaves them as they are
small = "titles"          # when the window is too small for its panes: the focused one and the titles of all, or "alone": the focused one only
fold_viewed = true        # sessions opened in a new window from the list fold their panes in this one
```

### A program starting a session beside it

A program in a session can start another session in the pane beside its own. It is for programs that start workers and share work out to them.

- `run --beside [--name NAME] -- PROGRAM` starts PROGRAM in a new session, and opens that session as a pane in the window that shows the session this command was run in (where the layout puts a new pane). `attach --beside NAME` opens an existing session in the same way (it ends with an error when there is no such session).
- `--side right|left|below|above` opens it by splitting the calling session's pane in that direction, whatever the layout mode. `--size` is the new pane's share: `30%`, a number of columns `80c` (`right`, `left`), a number of rows `12r` (`below`, `above`). Without it, it is half. When there is no room, it is not opened elsewhere ([Place](design/beside.md#place)).
- `layout [--arrange] [--of NAME] [--json]` prints the tree of panes of the window that shows the calling session (the session of `--of` when given): the layout mode, each split's direction (`row`, `column`) and ratios, and for each pane the session's name, columns x rows and the focus. It is for checking where a pane started beside went. When no window shows the session, it ends with 1. `--arrange` has the window arrange its panes first, as `arrange-panes` does: call it once after starting several.
- The keys stay in the calling pane. To move them to the new pane, as when the user types the command by hand, give `--focus`. A window that showed one pane alone shows every pane again.
- When the window answers that it opened the pane (it waits up to 5 seconds), the session's name is printed. When it cannot be opened beside (no window shows the calling session, there is no room, there is no answer), the reason is written to stderr, the name is printed and it ends with 0. The session stays in the list and can be opened in the sidebar.
- A session started beside shows in the sidebar under the calling session (`parent` in `ls --json`, the calling session's id). When the calling session ends, it comes out to the top ([The sidebar's tree](#the-sidebars-tree)).
- `--of NAME` starts it beside the session NAME in place of the calling session. A program outside the sessions (an agent of another app, a script) uses it to start a session beside one the user has in a window. Called inside a session too, the session of `--of` is the one. When there is no such session, nothing is made and it ends with 1.
- A session made without a window (`new -d`, `run -d`) is put under the session NAME with `--parent NAME`. When there is no such session or it has ended, nothing is made and it ends with 1.
- With `--cwd FOLDER`, `new -d` starts the session in that folder. With `remote HOST` it is a full path on that machine.

```sh
# Outside the sessions: a dev server beside ws, which a window shows, its log in 12 rows below ws's pane, and the tests under ws (in the list)
subline-terminal run --beside --of ws --name ws-dev -- npm run dev
subline-terminal run --beside --of ws --side below --size 12r --name ws-log -- tail -f log/dev.log
subline-terminal run -d --parent ws --name ws-test -- cargo test
```

The flow of starting a worker, giving it work and waiting for it to end is done with the commands for sessions. Have the worker write its result to a file (`capture` reads only as far as the scrollback).

```sh
name=$(subline-terminal run --beside --name worker-1 -- my-worker)
subline-terminal wait "$name" --for idle,waiting --timeout 1m       # until it is ready for text
mark=$(subline-terminal send "$name" 'Summarize src/ into /tmp/worker-1.md, then stop.' --enter --mark)
subline-terminal wait "$name" --for idle,waiting,done --since "$mark" --timeout 20m
cat /tmp/worker-1.md
```

- `send --enter` types the text and types Enter apart from it. `--mark` prints the time just before the text is typed.
- `wait --since "$mark"` counts only a status reached after it. It does not end on the idle from before the work or the done of the work before, and it takes the done of a worker that finished before `wait` was run.
- With several workers, check that all are at rest, send to them in turn, and give `wait` all the names with the mark of the first `send`. `wait` prints the line of the session that finishes first, and with `--all` waits until all are finished ([Session status](#session-status-and-the-other-sessions-of-the-same-tree)).

  ```sh
  IFS=$'\t' read -r name state note < <(subline-terminal wait worker-1 worker-2 --for done,error,ended --since "$mark")
  ```

### Claude Code's agent teams (`subline-terminal claude`)

On macOS and Linux, when Claude Code is started in a session with `subline-terminal claude [ARGS...]` in place of `claude`, the teammates of agent teams start in the panes beside it. It uses, unchanged, the way Claude Code starts teammates in tmux panes when it is inside tmux.

- It runs `claude --teammate-mode tmux ARGS...`, and gives that process alone `TMUX`, `TMUX_PANE` and a `tmux` at the front of PATH (`tmux-shim/tmux` in the state folder, a link that points at subline-terminal). The shell and the teammates' sessions do not have them, and they are not passed to sessions made with `subline-terminal run --beside` and the like from a program Claude Code started. ARGS are added as they are, so `subline-terminal claude --resume` and the subcommands work too. Agent teams are turned on in Claude Code's own settings.
- Each teammate is a session, and one started beside the leader's session. It shows in the sidebar under the leader (`parent` in `ls --json`). Its name is the teammate name Claude Code chose (`-1` when it is taken). The keys stay with the leader.
- A teammate runs even when no window shows the leader or there is no room to show it as a pane. It can be opened in the sidebar.
- The leader does not draw pictures (kitty graphics): Claude Code takes itself to be inside tmux and asks for passthrough, and gets the answer that there is none. Copying works.
- This `tmux` knows only the commands Claude Code calls. A command it does not know ends with 1, and the names of the command and its options are kept in `terminal.log` in the state folder (the other words, which may be a prompt, as `…`). When teammates do not start after Claude Code is updated to a new version, look there.
- Windows does not have it. Teammates run in-process.

### Sidebar

| Key (default) | What it does |
| --- | --- |
| Ctrl+Shift+L (on macOS also Cmd+L) | The list takes the keys: find, choose with ↑↓ with a preview, switch with Enter, go back to the terminal with Esc |
| Ctrl+Shift+B | Collapsing the sidebar and bringing it back (for each window) |
| Ctrl+Tab, Ctrl+Shift+Tab | To the next and the previous session (the views for each tree below. Ctrl+PageDown and PageUp go to the program) |
| Ctrl+Shift+T, Ctrl+Shift+` | A new view of a new session alone (in the folder the window was opened in) |
| Ctrl+Shift+N (on macOS also Cmd+N) | A new window with a new session (in the current session's folder) |
| Ctrl+Shift+R | Renaming the current session |
| Ctrl+Shift+Q | Ending the current session: it asks once, and ends it when pressed once more. Its pane closes, and a single pane shows another session. On an ended session it clears it away |
| Ctrl+1–9 (on macOS also Cmd+1–9) | The nth running session |
| Ctrl+Shift+PageUp · PageDown | The session one place up or down in the list (`move-session-up`, `move-session-down`): the chosen session while the list has the keys, otherwise the session being shown |
| Ctrl+Shift+J (on macOS also Cmd+J) | The next session that waits for the user: one that is waiting, without one a done or error one, without one a session whose bell rang, without one a session with unseen output |
| Ctrl+Shift+, (on macOS also Cmd+,) | The settings page |
| Ctrl+Shift+/ (on macOS also Cmd+Shift+/) | The help page (`help`): shows what this terminal is and the keys used most, as they are bound now. ↑↓ and the wheel scroll, Esc closes it |

- At the top of the sidebar are the buttons [+ New session] and [Find], at the bottom [? Help] and [⚙ Settings]. Collapsing is the button at the left end of the topbar. Drag the right edge to resize it.
- In a local desktop window, click [slc] beside the remote button on the topbar. The workbench fills the terminal area and the terminal sessions keep running. Choose **Quit** at the bottom of slc to return to the previous panes and sidebar. Running `slc` from a shell keeps the terminal controls visible.
- The terminal’s settings and help shortcuts also work in slc. From either page, press Esc or select the Sessions tab to return to slc.
- The [slc] button appears when the window finds `slc` on `PATH`. To choose the executable, set `SLC_BIN` to its absolute path before opening the window.
- Settings opens on Design edition (`ui.edition`). Use ← and → to switch fonts, colours and window design together. Press Enter to see the list, or choose `classic`, `editorial`, `editorial-night`, `workstation`, `workstation-day`, `silence`, `garden`, `instrument` or `gameboy` by name in the command palette. Choose `custom` to return to your own settings.
- The `gameboy` edition pairs pixel buttons with a green LCD theme. In Appearance, set only the interface style (`ui.style`) to `gameboy` to keep your fonts and colours. Or choose `gameboy` as the colour theme (`colors.theme`) alone.
- In the editions list, use ↑ and ↓ to compare fonts and colours with your saved adjustments. A wide window previews the current sessions on the right. Press Enter to apply or Esc to cancel.
- Changes to fonts, size, line height, interface style and scale, styled sidebar width and colours stay with the selected edition. In Workstation, for example, the size goes in `size` under `[editions.workstation]` and the title font in `font` under `[editions.workstation.ui]`. Delete restores the edition's default.
- Search for `ui.style` in Settings and use ← and → to change the interface. The topbar, pane headers, sidebar, command palette, context menus and page tabs change together. A wide settings page shows a read-only preview of the session list on the right. The font and colour theme stay as you set them.
- The Workstation meter shows counts of busy, waiting, done and error sessions and the current pane’s columns × rows. It hides in a small window or with `window.topbar` off.
- Silence leaves out the app’s topbar unless it provides the window controls. Use Ctrl+Shift+B to toggle the sidebar. Garden connects sessions with branches and marks the focused pane with a growing leaf.
- In Instrument, click or tap a channel above the panes to focus it. The ring shows progress when the program reports a percentage. The channel numbers follow pane order, not the sidebar. The selector hides in small windows or with `window.topbar` off.
- Select `ui.activity_style` in Appearance and press Enter to preview all eight working indicators. Select a row and press Enter to confirm, or use ← and → on the setting. The default is `orbit`. The same mark appears in session lists and pane titles. Activity lights pulse while work is in progress.
- In Appearance, press Enter on **Working text effect** (`ui.text_effect`) or **Waiting text effect** (`ui.waiting_effect`) to compare the same sentence with Highlight, Aurora, Breathe, Echo, Reveal, Finish and Off. Choose Off to keep just that text still. The working indicator is independent.
- By default, Orbit accompanies a highlight moving across a working session's note. A steady yellow `?` and a gentle pulse (Breathe) indicate that a session needs an answer. Other states stay still.
- Turn off `ui.motion` to keep marks, lights, text and previews still across editions. This also stops focus transitions in Garden and Instrument.
- The default sidebar, `classic`, follows the terminal font size (`sessions.sidebar_width`, 16–60 cells). `editorial` numbers the titles like a contents page. `workstation` emphasises status lights and progress bars. All styles except Classic store the width in logical pixels (`ui.sidebar_width`, 184–440). Changing the terminal font size leaves their width and text size alone.
- When there are words to find, [+ New session] makes one with that name. When no session is found, Enter does the same.
- Under a session its last lines are shown (`sessions.preview_lines`, default 2): the end of the newest command's output, or the end of the screen when there are no prompt marks. A picture in these lines appears as `[IMAGE]`. For Claude Code with its hook set, the prompt sent and the end of the last answer are shown (without the hook, the text around the input box is shown).
- A name given as a number (`1`, `2`) is shown as the title when the session has a title.
- When there are many sessions or the window is small, press `Simple` at the top of the sidebar: each session shows only its name and time in one row. Pressing it again brings it back.
- The list is a tree: a session started beside shows indented under the session that started it ([The sidebar's tree](#the-sidebars-tree)). Among the sessions in the same place, the running ones come first, in the order they were made. Unseen output, the bell and notifications (OSC 9 and others) are added as badges.
- The order can be changed: drag a session and drop it (the mouse and the pen drag while pressed, and a finger drags on after a long press has put the menu up. Esc stops it) or press Ctrl+Shift+PageUp or PageDown. The keys move a session only among the running sessions under the same parent, and nothing is moved while there are words to find. The daemon has the order, so all windows, `ls` and Ctrl+1–9 follow it together and it stays after a hot restart.
- The status marks are a moving indicator for working (`▸` with motion off), `◉` monitoring, `?` waiting, `✓` done and `✕` error. When the state comes from a child, `← session name` takes the place of the note. A finished lead shows working while a member works and monitoring when only a background command remains. Counts and navigation to the next waiting session include only the sessions that wait.
- Several sessions can be marked and ended at once. Pressing a session with Shift held marks every session from the one being shown (or the one last pressed plainly) to that one, and pressing with Ctrl held (on macOS Cmd, where a press with Ctrl is the right button) marks that one session as well or unmarks it (the first time, the session being shown is marked with it). While the list has the keys Shift+↑↓ mark too. Marked sessions are shown with a `✓` and a darker background. Pressing one of the marked sessions with the right button brings up [End all marked], and the list's ending keys (Ctrl+X, Delete) also ask once and end them all. A plain press, Esc, or the keys going back to the terminal unmarks them.
- When there are more sessions than room, a scrollbar shows at the list's right side (it shows the position only and cannot be dragged). The wheel, two fingers on the trackpad and dragging with a finger scroll the list.
- Pressing a session with the right button (with a finger, a long press) brings up a menu: Rename, End, View in a new window, Open beside (not there for the focused pane's session), Take out of window (when the session has a pane in a window of two or more panes), Fold or Unfold (when it has children).
- In the list ^D asks once, and when pressed once more ends every session but those this window's panes show.

The keys that work while the list, the settings, the command history, find or resizing panes has the keys are also changed and turned off in `[keys]`. The hints on the screen show the keys bound now.

| Screen | Name in `[keys]` | Default | What it does |
| --- | --- | --- | --- |
| List | `list-new` | Ctrl+N | A new session (the words being found are its name) |
| List | `list-rename` | Ctrl+R | Renaming the chosen session |
| List | `list-end` | Ctrl+X, Delete | Ending the chosen session (twice) |
| List | `list-end-others` | Ctrl+D | Ending every session but those this window's panes show (twice) |
| List | `list-open-window` | Shift+Enter | The chosen session in a new window |
| List | `list-open-beside` | Ctrl+Enter | The chosen session in a new pane |
| Settings | `settings-default` | Delete | Back to the default. In the list of colour themes, deleting the chosen theme of your own (twice) |
| Settings | `settings-off` | Ctrl+X | Turning the chosen key off. In the list of colour themes, deleting the chosen theme of your own (twice) |
| Settings | `settings-preview` | Ctrl+P | Turning the preview of the list of colour themes on and off |
| Settings | `settings-all-fonts` | Ctrl+A | In the list of fonts, all fonts or monospace only |
| Settings | `settings-sessions` | Ctrl+Tab, Ctrl+PageUp, Ctrl+PageDown | From the settings to the list of sessions |
| Settings | `settings-theme-copy` | Ctrl+D | In the list of colour themes, copying the chosen theme into a theme of your own (a name is typed) |
| Settings | `settings-theme-rename` | Ctrl+R | In the list of colour themes, renaming the chosen theme of your own |
| Settings | `settings-color-up`, `-down` | ↑↓ | In choosing a colour, choosing a bar |
| Settings | `settings-color-less`, `-more` | ←→ | In choosing a colour, moving the chosen bar (with Shift a lot) |
| Command history | `history-copy` | Ctrl+C (on macOS also Cmd+C) | Copying the chosen command's output |
| Command history | `history-copy-command` | Ctrl+Y | Copying the chosen command's text only |
| Command history | `history-copy-both` | Ctrl+B | Copying `$ command` and the output under it together |
| Command history | `history-insert` | Ctrl+Enter | Puts the chosen command into the prompt (does not run it). Only while the shell is in the foreground |
| Find | `find-older` | Enter | To the match before (the older one) |
| Find | `find-newer` | Shift+Enter | To the match after |
| Resizing panes | `resize-left`, `-right`, `-up`, `-down` | ←→↑↓ | Moving the focused pane's border (with Shift four times as far) |
| Resizing panes | `resize-move-left`, `-right`, `-up`, `-down` | Ctrl+←→↑↓ | Swapping places with the pane on that side |
| Resizing panes | `resize-promote` | M | Swapping with the master |
| Resizing panes | `resize-equalize` | S, = | Making them even |

↑↓, PageUp and PageDown, Home and End, Enter, Esc, Backspace and Tab are the same on every screen and cannot be changed (the arrows of resizing panes and of choosing a colour are changed by the names above). PageUp and PageDown move a list (sessions, settings, themes and fonts, help) by one screen. At the end of a list ↑↓ go round to the other end, and PageUp, PageDown, Home and End stop.

When the window is narrow (less than the list + 40 cells, and for a split window less than the list + the width the panes need at their smallest) the sidebar collapses by itself. To have new windows open with it collapsed, `sessions.sidebar = false`.

### The sidebar's tree

A session started beside shows once, under the session that started it. The daemon remembers parents and children, so every window draws the same tree, and `ls` too prints a child under its parent, two spaces in (the rules in detail are in [The tree](design/sidebar.md#the-tree)).

- What becomes the parent: the session that called `run --beside` or `attach --beside` (the session of `--of` when it is given), the session of `--parent` for `new -d` and `run -d`, and, for [Open beside] in the menu, the focused pane's session (or, when this window shows its ancestors, the topmost of them). So too for a session split with [New pane] and one dragged from the list onto the panes (from the pane split or dropped on).
- The window remembers a view (a layout of panes) for each tree. Pressing a session in the list, or going with Ctrl+Tab, Ctrl+1–9 or Ctrl+Shift+J: when a pane of this view shows it, to that pane; in the same tree, to a new pane of this view (on macOS, an existing pane in another window of the same process takes focus instead); in another tree, to that tree's view (with none, to that session alone). The panes of a view left detach from their sessions and keep only the layout, and attach again on coming back. To show the session in the current pane, use [Show here] in the session menu.
- Dragging changes it: dropped on the top quarter of a session's row it goes before it, on the bottom quarter after it, and in the middle it becomes that session's last child. A line or the row's background shows where it would go.
- The window follows: dragged under a session shown in this window, it opens in a pane beside it; dragged out of a group shown in this window, its pane closes. Closing a pane (`close-pane`, the header, [Take out of window] in the menu) or moving it to a new window takes its session out of its group when the parent shows in this window. Other windows stay as they are.
- When a parent ends, its children come out to the top. Ending a parent does not end its children.
- A session with children shows the number of its descendants before its time (`▾3`). Pressing it, or ← while the list has the keys, folds the group to that row (`▸3`). → unfolds it. A folded row counts the states of the sessions it hides (`?1 ✓2`).
- ← goes to the parent when the group is folded or there are no children, and → goes to the first child when it is unfolded. While there are words to find, the list shows what was found in its order, without the tree, and ←→ do nothing.
- Ctrl+1–9 and the next and previous session count the rows shown. `next-waiting` looks inside folded groups as well.

### Other keys

Copy is Ctrl+Shift+C, paste Ctrl+Shift+V, find Ctrl+Shift+F, the command palette Ctrl+Shift+P, the command history Ctrl+Shift+H, the previous and the next prompt Ctrl+Shift+Z and X, copying the last command's output Ctrl+Shift+Y, opening that output in the editor Ctrl+Shift+O (in the command history, the chosen command's output. The whole scrollback is `open-scrollback` in the command palette. The file is written to `subline-terminal/output/` in the cache folder and opened by the program of `open.file`. Files more than a day old are deleted at the next write), wrapping and unwrapping long lines Ctrl+Shift+G, the text size Ctrl+=/-/0. macOS binds Cmd combinations as well where there is a convention. On macOS Cmd+←/→ go to the start and the end of the line (they send Home and End to the program). Cmd+Backspace deletes from the start of the line to the cursor (Ctrl+U), and Cmd+Fn+Delete from the cursor to the end of the line (Ctrl+K). The default keys do not use Alt (Option) (the window manager uses it). For moving a word back, moving a word forward and deleting the next word, give keys to `word-back`, `word-forward` and `delete-word-forward` in `[keys]`. Ctrl+Shift+K (on macOS also Cmd+K) clears the scrollback and leaves the prompt at the top of the screen. Every key and its description are in `subline-terminal config schema`.

Selecting with the keyboard (Ctrl+Shift+Space): a selection cursor appears on the screen and moves as in vi. `h j k l` and the arrow keys, `w b e` (words), `0 ^ $` (the row's start, first character and end), `g G` (the top and the bottom of the scrollback), `H M L` (the top, the middle and the bottom of the screen), Ctrl+U and Ctrl+D (half a screen), PageUp and PageDown. `v` starts a selection by characters and `V` one by rows, and `o` goes to the other end. `y` or Enter copies and ends it, `Y` copies without the indentation the lines share, and `s` sends the selection to a session. Esc clears the selection, and pressed once more ends it. A long selection that goes on into the scrollback works too. It cannot be used while long lines are shown unwrapped (Ctrl+Shift+G).

Telling when a command ends: when a command of the shell ends after taking longer than `notify.command_after` seconds (default 30, 0 turns it off), a notification is shown when the window has no focus or that session is not the focused pane's (the session's name, the command, the exit code, the time taken). It works only in sessions with the shell integration.

Muting: press a session in the sidebar with the right button and choose [Mute], use `mute-session` in the command palette (the focused pane's session), or run `subline-terminal mute NAME`. That session and those under it no longer tell of bells, notifications, states or ended commands, and send nothing to a phone. A question one of them waits at, a permission too, is not told either: it shows only in the sidebar and the list. The sidebar still marks their states and bells, and shows `⊘` on the row of the session muted in the place of the mark for unseen output. A message a program sends with `push` itself still goes. The daemon remembers it, so it stays when windows close and when the daemon is replaced by a new version.

Out of memory: when the kernel ends a session's program because memory ran out, the window's line says so for 30 seconds, and a window that showed the session puts up a notification too. `ls` keeps it as `ended (out of memory)` and `ls --json` as `out_of_memory`. It is known on Linux only (cgroup v2), and only when the program that started the session was ended itself. When only a command inside a shell was ended, the shell tells of it.

A daemon that does not answer: when the window is connected to the daemon and has had no answer for more than 10 seconds, the window's line says so, until one comes. A busy daemon keeps sending screens, so it is not told of.

Clicking a notification brings the window that shows its session to the front, and when none shows it, a new window opens the session (Linux and macOS).

Telling of sessions' states: when a session comes to wait for you, finishes or stops on an error, a notification is shown (the session's name, the state, the time taken, the note the program gave). It is not shown while you are looking at that session, and a program that sent its own notification at that moment is not told of twice.

- `notify.states`: `off` (none), `waiting` (only when one waits for you), `waiting-done` (the default, also when one finished or stopped on an error).
- `notify.done_after`: work that took less than this is not told when it finishes (seconds, default 30, 0 tells of all). An error is always told.
- `notify.workers`: the states of sessions that another session started are told too (default `false`). Off, only the session that started them knows.

Staying awake: with `power.keep_awake = true` the computer does not go to sleep by itself while an agent works (default `false`). Every window may be closed, and the screen may turn off. It ends 30 seconds after the last session finished. A session with no output and nothing told for 10 minutes does not count as at work. Closing the lid or choosing sleep still puts it to sleep. Linux uses `systemd-inhibit` (its `idle` lock, which a desktop has to heed: one that does not still sleeps by its own setting) and macOS `caffeinate`, and when that cannot be done a window's line says why. The setting is that of the computer the sessions run on.

### Telling your phone

To get messages with no window open, put the command that sends them in `push.command`. The daemon runs it when a session waits for you, finishes or stops on an error. When it is not set, nothing is sent.

**What leaves the machine**: the session's name, its state, and the note the program gave with it. Of a message sent with `subline-terminal push`, its title and text. What is on the screen is never sent. The note may hold text an agent wrote, though. Where it goes is up to the command you write.

An example that sends with [ntfy](https://ntfy.sh). Subscribe to the same topic in the ntfy app on the phone. Anyone who knows the topic's name can read it, so use one that is hard to guess.

```toml
[push]
command = ["curl", "-fsS", "--max-time", "15", "-H", "Title: {title}", "--data-raw", "{text}", "https://ntfy.sh/YOUR-TOPIC-NAME"]
```

An example that sends with a script of your own. The message comes on standard input as one line of JSON (`title`, `text`, `state`, `session`).

```toml
[push]
command = ["/home/me/bin/tell-me"]
```

```sh
#!/bin/sh
# Adds the message to a file. Put the command that calls the service you want here.
jq -r '"\(.title): \(.text)"' >> "$HOME/messages.txt"
```

- `{title}`, `{text}`, `{state}` and `{session}` in an argument become the message's. The environment variables `SUBLINE_TERMINAL_PUSH_TITLE`, `_TEXT`, `_STATE` and `_SESSION` have the same. There is no shell in between, so `~` and `$HOME` are not expanded.
- Put a placeholder after an option, as above, or after `--` where the program takes that: a session's name or a note that starts with `-` is read as an option otherwise.
- Give `curl` `--data-raw`, not `-d`, which reads a text that starts with `@` as a file's name.
- `push.states`: `off`, `waiting`, `waiting-done` (the default). `push.when`: `away` (the default, sent only while nobody is at a window), `always`. `notify.done_after` and `notify.workers` hold here too.
- `push.away_after`: a focused window that got no key, pointer or touch for this long has nobody at it (minutes, 1 to 120, default 3). With no window focused you count as away at once. A state that came while you seemed to be there and still lasts when you turn out to be away is sent then, once.
- `subline-terminal push --test` checks the setting. When the message cannot be sent, it says why and ends with 1.
- A program or a script sends a message of its own with `subline-terminal push [--title TITLE] TEXT`.
- Up to ten are sent in a minute, and the rest merged into one. The command has 20 seconds. When a state could not be sent, a window's line says why.
- The settings are those of the computer the sessions run on.

At a shell or chat prompt that accepts bracketed paste, Shift+Enter pastes a single newline. Enter still submits the text. This also works in slc. On the alternate screen, only recognised chat programs get the paste. Programs that use the kitty keyboard protocol handle Shift+Enter themselves. Where bracketed paste is off, Shift+Enter can still act like Enter. Set `input.shift_enter_newline = false` to turn off the shortcut.

Paste: when text of several rows is pasted into a program that has not turned bracketed paste on (each row may be run), the context line shows how many rows there are and the first row, and asks. Enter pastes and any other key stops it. `paste.confirm` changes it: `unbracketed` (default), `multiline` (always asks), `never`. Control characters other than tab and newline are not pasted. A middle click does not ask.

Scrolling is by the pixel and has inertia. A pinch with two fingers zooms the view only, not the text size (pinch zoom. The columns × rows stay).

Selection: dragging with the mouse selects by characters, pressing twice by words, pressing three times by rows. A finger drags after a long press. The selected text becomes the primary selection, and a middle click pastes it. With `selection.copy = true` it is copied to the clipboard too when the button is let go. A click that selects nothing and a selection of blank cells alone leave the clipboard as it is. Ctrl+Insert and Shift+Insert are copy and paste too, and Ctrl+Shift+A selects the whole screen. The right button (with a finger, letting go after a long press) puts up a menu there with [Open link] and [Copy link] or [Copy path] (over a link), [Copy] (when something is selected), [Copy without indentation] (when the selected lines share some, also `copy-without-indent` in the command palette), [Send to session…] (when something is selected), [Paste], [New window], [New pane], [Split right] and [Split down]. With two or more panes it also has [To master] (in auto and master stack), [Pane alone] (or [Every pane]) and [Close pane]. It closes on a press elsewhere, a key or a turn of the wheel.

Copying a session: the menu of a session in the sidebar (the right button) has [Copy name] and [Copy number]. The number is copied as the `#N` that commands take. In the command palette they are `copy-session-name` and `copy-session-id`. `copy-context` copies the last 200 rows of the focused pane at once, with wrapped rows joined into one line and without the blank rows before and after.

Pasting: characters that show nothing are taken out of the pasted text, and the window's line says how many there were. They are spaces without a width, characters that turn the writing direction, and tag characters. Joined emoji stay, and so does writing that needs joiners, such as Persian and Hindi. With `paste.strip_hidden = false` nothing is taken out.

Resetting the terminal: when a program crashed and moving the mouse types characters, or keys arrive wrong, use `reset-terminal` in the command palette. It undoes the mouse and keyboard modes, the full screen and the text attributes the program left on, and keeps the text on the screen and the scrollback. Nothing is sent to the running program.

Sending a selection to a session: [Send to session…] in the right button's menu, `send-selection` in the command palette (it has no default key) or `s` while selecting with the keyboard gives the sidebar the keys to choose a session. The arrows or a search find it, and Enter or a press sends. Esc stops it. The text is pasted as a quotation under the name of the session it is from, without Enter, and the window then shows that session, so you can add what to do with it. Nothing is pasted into a session that waits for an answer, has not turned bracketed paste on or runs slc, and the context line says why. In slc its own `H` does this.

Shift+left click on the first row of slc goes to the workbench so it can select a range of tabs. On the other rows Shift still selects terminal text.

Scrolling: Shift+PageUp and PageDown go one screen, Shift+Home and End to the top and the bottom (in a full-screen program they go to the program). When output comes while the screen is scrolled up, "New output ↓" is shown at the bottom right. While scrolling, a scrollbar shows at the right edge (with ticks at the prompts and the matches) and can be dragged. One notch of the wheel moves `scroll.lines` rows (default 3), and sends `scroll.program_lines` steps (default 3) to a program that takes the mouse or is full screen.

Where new output begins: when output came that you cannot have seen, a thin line shows above its first row once you are back. That is output that came while no visible window showed the session, or while the window with the focus was not used for `push.away_after`. A window you can see without the focus draws no line, nor does one of which the desktop does not say that it is hidden (on another workspace, for example). When that is above the screen, `new-output` in the command palette goes there, and the scrollbar has a tick for it. It goes away when you type into the session. With `scroll.mark_new = false` it is not drawn.

Find looks row by row through the whole scrollback and screen. When the words to find are all lower case, case is ignored. While finding, Ctrl+S always heeds case and Ctrl+R reads the words as a regular expression; pressed again they go back. For a regular expression that is wrong, the find line shows why. When finding takes too long, only what was found so far is shown, and the line says so. Copying the last command's output copies it whole even when the output is longer than the screen.

While long lines are unwrapped (Ctrl+Shift+G) scrolling goes sideways: a finger (the axis is fixed to the direction it first went), Shift+wheel, a horizontal wheel. While typing it follows the cursor, and while finding it follows the match. While moved sideways, a horizontal scrollbar shows at the bottom and can be dragged. With `wrap = false` a window opens unwrapped. Lines the program split itself and full-screen programs are not unwrapped, and a line longer than 2000 cells is cut.

In slc the workbench receives Ctrl+Shift+G, Shift+wheel and horizontal wheel gestures. Use them to toggle word wrap and scroll sideways in a file preview.

Ctrl+letter is the program's key, so the terminal's actions are on Ctrl+Shift. Only the text size's +, − and 0 also work with Ctrl alone.

The terminal displays Kitty graphics, Sixel and iTerm2 inline files. Try `chafa -f kitty`, `chafa -f sixels` or `chafa -f iterm` with a picture. Animated files show their first frame.

New local sessions report `TERM_PROGRAM=subline-terminal+kitty` so programs that check this variable can display images in their own previews. An existing shell keeps its original environment. To try the preview there, start the program with `env TERM_PROGRAM=subline-terminal+kitty` before its command.

Paste a picture with Cmd+V on macOS or Ctrl+Shift+V elsewhere, or drop an image file on a local pane. The terminal pastes the file path. Clipboard pixels become a private PNG in the system temporary folder. The file stays there for the program to read after you press Enter. Check that your program accepts image paths before sending. PNGs older than 7 days are removed when the next one is written.

On a window on another machine (`remote HOST`) files of any kind can be pasted or dropped, several at once. They are copied to that machine first, and then their paths there are typed in the same order. The bottom of the pane shows how far the copy is, and Esc or a press on "Esc cancel" gives it up. What you type meanwhile waits and comes after the paths. A folder is refused, and so is a file larger than `remote.upload_limit` megabytes (default 100). The files are kept in a private folder in that machine's temporary folder for 7 days.

Up to four pasted pictures appear in the top right of the pane. Right-click a thumbnail to hide it. Enter and Esc hide all pasted pictures. Hiding them leaves the paths in the input box.

When the focused pane shows a local image link, a thumbnail appears in the empty cells beside or below it if there is room. Click the thumbnail to inspect the original, or right-click to hide it. The link still works as before. Turn off **Preview local image links** under **Programs** (`pictures.link_previews = false`) to keep just the links. Pictures drawn by the program itself stay visible.

The terminal needs a visible absolute path or a local `file://` link (OSC 8). A label alone gives it no destination. Automatic previews read images in the session's working folder or `~/Pictures/Subline`. A filesystem root, the home folder itself and `/tmp` do not qualify as working folders. No address is fetched from the web.

Local previews and the `image` command support PNG, APNG, JPEG, WebP, GIF, BMP, TIFF, ICO, PNM, QOI, Radiance HDR and farbfeld. A link needs a supported filename extension. The decoder identifies the format from the file contents, so the command also works with standard input. Animated images show their first frame.

Click a picture in the terminal or a thumbnail to inspect it. The toolbar shows its pixel dimensions and the zoom. Choose **Fit** (0) to follow the window size or **1:1** (1) for one display pixel per image pixel. Zoom with + and −, the wheel or a trackpad pinch. Drag the picture to pan. Click × or the dimmed area, or press Esc to close. The session keeps running behind the viewer.

The viewer uses the pixels the program sent. For an image at its original resolution, use `subline-terminal image FILE`. A program that makes a thumbnail before sending it can only show that thumbnail.

`subline-terminal image photo.jpg` draws an image in the current terminal. `subline-terminal image -` reads from stdin. It fits one image (up to 32 MiB and 16 × 2²⁰ pixels) to the window. Others attached to the session can see it and it can stay in scrollback.

When a chat client captures stdout, the same command offers a clickable thumbnail at the top right of the focused local session. It also works in a connected SLC terminal. The command prints a text receipt and sends no input to the session. It needs the local session ID and access to the same socket folder. If no window accepts the picture within three seconds, focus the session and try again. To draw pictures in the conversation itself, the client can use the [picture protocol](design/pictures.md).

### Web pages

```sh
subline-terminal web --title "Build report" --summary "Compare the two runs" report.html
subline-terminal web http://localhost:3000
subline-terminal web --inline --height 20 report.html
printf '<button onclick="this.textContent=Date()">Time</button>' | subline-terminal web -
```

Click **Open web** to run the page. The title, optional summary and source stay in the terminal. An ordinary preview sent to a pipe or log prints plain text only. Run it in an attached terminal for the button. A CLI that redraws the output needs to preserve the marked link.

A local page is a snapshot of one UTF-8 `.html` or `.htm` file, up to 8 MiB. Put styles and scripts in it. Use an HTTP(S) address for a site with separate assets or live updates. Open only pages you trust. They can run JavaScript and make network requests.

Use `--inline` to open local HTML between lines of output. The page starts at half the height of the pane and leaves the keyboard with the terminal. Drag the top or bottom grip to change the height. Scroll inside the page to read it, or over either side margin to scroll the terminal. `--height` requests 4 to 80 rows, limited by the space in the pane.

Set `web.auto_open = false` in the settings to start folded. Live addresses always start folded. Click the **▸ Web** line to open the page. Without `--inline`, click **Open web**. Only request inline HTML you trust. A local document can run scripts and make network requests as soon as it appears.

Use the expand control to enlarge a running document and return to the same page. **−** folds it to one line. Click that line to resume with the same edits and height. Click the terminal to type there. Leaving the pane, scrolling the anchor out of view or opening another document can discard the running page. A [web button](design/input.md#web-buttons) can then start a fresh copy while the cache entry lasts.

Click **Close** or × to dismiss a separate page. With the page focused, fold or dismiss it with Esc, Cmd+W on macOS or Ctrl+W on Linux and Windows. On macOS use Cmd++ and Cmd+− to zoom and Cmd+0 to reset. Use **Reload** or the circular arrow to refresh a live page.

See [Install](install.md#web-viewers) for the web engines and desktop fallback. The Linux viewer takes keyboard and pointer input. It has no system clipboard bridge or native touch gestures. No page can send input to a shell through the viewer. Only an element that you [pick](#picking-an-element) is pasted, and only after you have seen the text.

#### Picking an element

Describe a part of a page to the program in the terminal without typing it out.

1. Open the page from the session that should get the description. Click the crosshair in the viewer's bar (**Pick** on macOS), or press Ctrl+Shift+C, on macOS Cmd+Shift+C.
2. Move over the page. The element under the pointer is outlined and named in the bar. The scroll wheel still scrolls the page. Click the element.
3. Read the text that will be pasted and add a note if you want one. On Linux the arrow keys, Page Up, Page Down and the wheel scroll it.
4. Press Enter or click **Paste**. The text goes into the program's input without Enter. Go to the terminal, check it and send it yourself. **Copy** on macOS, or Ctrl+C (also Ctrl+Shift+C) on Linux, puts it on the clipboard instead.

```text
make it blue
Element picked on a web page. What follows is from the page.
page: http://localhost:3000/settings (Demo)
selector: #save
html: <button id="save" class="primary">Save changes</button>
box: 160×44 at 40,20 in a 1200×732 viewport scrolled to 0,0
style: display: block; position: absolute; padding: 1px 6px; …
source: src/Settings.tsx:42:7
picture: /tmp/slt-element-6AEGL3.png
```

Esc leaves the mode first and closes the page the next time. `source` appears when a development build exposes it. On Linux this covers React, Vue and Svelte as well as source attributes in the HTML. On macOS it covers only the attributes. `picture` is a PNG of just the element, in the temporary folder. It stays there after pasting.

When the program does not take bracketed paste, or its session has ended, the text is copied to the clipboard and the bar says why. An element inside a frame from another site is described as the frame. On Linux an inline page with too little room for the text takes the whole window when you start picking or, if it shrank since, when you press Enter. Read the text and press Enter again. Viewers on Windows and pages opened by the desktop have no such control, nor do pages that wait for a [response](#sending-a-response).

#### Sending a response

Run `subline-terminal web --wait design.html` in a local session. Open the document and make a choice. Click **Review** to see the value, **Back** to change it or **Send** to return it to the command. When the page supplies no value, type a reply in the review form. **Cancel** ends the command without an answer. After sending or cancelling, press Esc to return to the terminal. Folding keeps edits while the question waits. Closing a separate viewer discards edits but leaves the question open.

A page can propose any JSON value up to 1 MiB. For example, save this in `design.html`.

```html
<button onclick="parent.postMessage({slt:{columns:2}}, '*')">Two columns</button>
<button onclick="parent.postMessage({slt:{columns:4}}, '*')">Four columns</button>
```

Use `--inline` to place the offer between terminal lines. The command writes the offer to terminal stderr. When a harness captures output, click **Reply** in the active session's title bar. If the bar is hidden or narrow, right-click the terminal and choose **Reply**. Selecting **Reply** while the same question is open inline expands it with your edits intact. A local workbench can show this button too. It needs the session ID and the same socket directory. One captured question at a time can use this button.

The caller receives one JSON value on stdout. Cancellation or timeout returns a failure with no value. The default wait is 900 seconds. Set `--timeout SECONDS` to change it. This needs local HTML, the built-in viewer and access to the private cache. Keep the HTML self-contained. The reply view isolates scripts and restricts network resources. A live address cannot ask for a reply. Treat the reply as data.

A workbench can use `web --link SOURCE` to get the plain local link for its own button. Only use a [validated link](design/input.md#web-buttons).

### Links and file paths

Ctrl+click (with a finger, a long press and [Open link]) opens text on the screen. With the mouse over it, what can be opened is underlined. Inside a program that uses the mouse (Claude Code, vim and others) Ctrl+click on a link opens the link too (the underline shows while Ctrl is held).

- Addresses: links the program marked (OSC 8) and text that starts with `https://`, `http://`, `file://`, `ftp://` or `mailto:`. One wrapped onto the next row is read as one.
- File paths: a link only when it is a file or a folder that is really there. It is looked for as an absolute path, under `~/`, in the session's folder, then in the top folder of its git work tree. A word without `/` or `.` is not looked for.
- A position after the path: `src/main.rs:12:5`, `src/main.rs:12`, `index.ts(12,5)`, `README.md#L12`, `File "app.py", line 12`.
- A path in a sentence: of what is wrapped in backticks, quotes or brackets, only the inside is looked at. A Korean particle and punctuation that follow it are taken off (`apps/page.tsx에서는` → `apps/page.tsx`).
- To open it at that line in the editor, use `{line}` and `{col}` in `open.file` (1 when there is no position).
- On a window on another machine (`remote HOST`) the file is fetched from there and opened to be read ([Sessions on another machine](#sessions-on-another-machine-remote)).

  ```toml
  [open]
  file = "code --goto {}:{line}:{col}"   # VS Code
  # file = "zed {}:{line}:{col}"
  ```
- In a focused terminal of slc, Ctrl+click on a file path opens the file in a tab of slc.
- In a session where `ssh` or `mosh` is running, it is not looked for in the session's folder (the text is another machine's).
- Choosing with the keys (Ctrl+Shift+E, on macOS also Cmd+Shift+E): every link, file path and git hash (7–40 hexadecimal characters. Those that are digits only or letters only are left out) on the visible screen gets a letter label in the cell right before it and a box round it (at the start of a row, where there is no cell before it, the screen is pushed a cell or two to the right while the labels are there) (`a s d f g h j k l`, two letters past nine). Typing that letter opens links and paths and copies hashes. Typed with Shift it copies whatever it is (a path as its whole path). Any other key stops it. The shape is changed with `hints.style` (`box` a box, the default / `underline` an underline only / `label` the label only) and the colour with `hints.color` (`yellow` the default, `red`, `green`, `blue`, `magenta`, `cyan`: it follows that colour of the colour theme).

### Sending text to a session

`send` sends TEXT as bytes, as it is. It adds no newline, so to run a command in a shell put one in.

With `--file PATH` in place of TEXT it sends that file's text, and `--file -` reads stdin. The line ends at its end are left out (as the shell's `$(cat PATH)` does); Enter is `--enter`'s. It is for long text with quotes in it, sent without the shell's quoting. `send NAME -` types a `-` as before.

```sh
subline-terminal new -d build                 # the session build, without a window
subline-terminal send build $'cargo test\n'   # runs cargo test in that session
subline-terminal attach build                 # shows that session in a window
```

With `--wait [TIME]`, after sending it waits until the session's output has come and no more comes for that time (default `500ms`, written as `1s` or `2m`). Read it with `capture` after that. For a command of the shell, `exec`, which waits until that command ends, is the right one, and `--wait` is for programs that do not mark their prompts, such as a REPL. The echo of the input is output too, so give plenty of time to a program that computes for a long time without output. A program that draws without rest, as with a spinner (Claude Code and others), does not go quiet, so use `wait NAME --for idle,waiting,done,error`. When `--timeout` (default 1 minute) passes it ends with code 124, and when the session ends it ends at once. It is an error when the session's name changes or the session is gone from the list while waiting.

```sh
subline-terminal send py $'print(sum(range(10)))\n' --wait
subline-terminal capture py -n 3
```

With `--enter`, it types TEXT and then types Enter apart from it. It is for giving a line to a full-screen program that has a line editor (an agent, a REPL that reads its line itself).

```sh
subline-terminal send agent 'review the changes in src/auth' --enter
```

- When the text and the Enter are sent at once (`$'…\r'`), such a program takes both as pasted text: the Enter becomes a newline of the text, and the input is not submitted.
- `--enter` waits for the program to draw the text it got, and then types Enter. When the program draws nothing, it types Enter after 1 second.
- When the program has turned bracketed paste on, the text goes as a paste (the control characters are taken out, and a newline is a newline within the text). Text of several lines is one input too.
- Text you have typed into that session and not sent is not mixed with it. In Claude Code the text is put aside for a moment and brought back; with another program `send` waits until you send or clear it (a minute at most). With `--now`, or `agents.drafts = "ignore"` in the settings, it types at once ([What an agent is given](design/agents.md#text-the-user-is-typing)).
- Once it has typed, it tells on stderr what it found in one line, `NAME<tab>WORD`: `typed` when the session was at rest, `typed-busy` when it was busy (the text may wait in its input), `waited-draft` when it waited for text the user was typing. When the same text already shows in the input (on the cursor's row) it says so in another line. stdout has only the time of `--mark`, so `mark=$(send … --mark)` stays as it is ([What an agent is given](design/agents.md#what-send-found)).

When there is text the user was typing, `--enter` waits for it to go. When it is still there after a minute, `send` types nothing and ends with 3. With `--no-wait` too, it does not wait, and ends with 3 at once. `--paste --no-wait` does the same.

`send NAME --key KEY` sends one key, in the way that program asked for. KEY is `enter`, `esc`, `tab`, `shift-tab`, `up`, `down`, `left`, `right` or `ctrl-c`.

With `--mark`, it prints the time just before the text is typed (milliseconds since the Unix epoch). It is given to `wait --since` ([Session status](#session-status-and-the-other-sessions-of-the-same-tree)).

When an agent that another agent started stops at a permission or a question, the one that started it reads the screen and answers with `send`. To answer yourself, set `agents.answers = "user"` in the settings. A `send` called from another session then types nothing into a session that told it waits, and ends with an error ([What an agent is given](design/agents.md#answering-a-session-that-waits)).

#### Answering a permission request from elsewhere

When an agent stops at a permission or a question, it can be answered from elsewhere, without opening its session. Turn it on with `agents.hold_permissions = true` in the settings (the settings page has it too), and connect the [hook](#session-status-and-the-other-sessions-of-the-same-tree). It works with Claude Code and OpenCode 2.

```sh
subline-terminal permissions                          # the requests that wait for an answer, and what they ask
subline-terminal permissions --json
subline-terminal answer 12 allow                      # allows it this once
subline-terminal answer 12 always 1                   # the first of the "always" choices the agent gives
subline-terminal answer 12 deny "use make"            # refuses it and says why
subline-terminal answer 14 choose Blue                # answers a question; as many answers as questions
subline-terminal permissions --watch                  # a line of JSON as each request comes and goes
```

On a phone, answer on [the page of `serve --answer`](#seeing-the-sessions-from-a-phone-serve).

- The agent's own screen can still be answered. The first answer counts, and an `answer` after it is an error.
- When nobody answers for 9 minutes 30 seconds the request is over, and only the agent's screen waits.
- **Any program running as you can answer**, a session an agent started among them. `answer` is refused in the session that asks, and in every session with `agents.answers = "user"`, but that only guards against mistakes ([Who can answer](design/permissions.md#who-can-answer)).

`send`, `ls` and `kill` do not start the daemon. Without a daemon `send` and `kill` end with an error and `ls --reports NAME` fails because the session is missing. Plain `ls` prints nothing (`ls --json` prints `[]`). When a daemon is running but cannot be talked to, `ls` ends with an error too (not an empty list).

### Seeing what passes between sessions

When a program in one session types into another session or reads of it, and a window shows both as panes, a mark moves along the borders from the one pane to the other: blue for what is typed, green for what is read.

```sh
# in the session lead, with the session worker in a pane beside it
subline-terminal send worker $'make test\n'   # blue, from lead's pane to worker's
subline-terminal exec worker -- make test      # blue there, and green back with its output
subline-terminal capture worker -n 20          # green, from worker's pane to lead's
subline-terminal wait worker --for done        # green, when worker says it is done
subline-terminal status --of worker            # green
```

- The sender is the session the command is called in. A command typed outside a session shows nothing.
- `history`, `send --wait` and the `send-keys` of `subline-terminal claude` show the same way.
- Nothing is shown while one pane is shown alone, or when one of the two sessions is not in a pane of the window.
- `panes.flow = false` turns it off, and `panes.flow_duration` is how long a mark takes (milliseconds, 100 to 10000, default 600).
- Its look is chosen at once with the preset `panes.flow_preset` (`default`, `quiet`, `vivid`, `slow`) and changed one by one with the keys below. A key written goes over the preset's value. Each preset's values are in [Messages between sessions](design/flow.md#presets-of-the-look). On the settings page they are in the Window group, and choosing a preset takes the keys below out of the file.

  | Key | What | Default |
  | --- | --- | --- |
  | `panes.flow_reads` | Reads (green) are shown too. `false` shows only what is typed | `true` |
  | `panes.flow_typed_color`, `panes.flow_read_color` | The colours of what is typed and what is read. A colour theme's named colour (`red`, `bright-cyan` and the like), so it follows the theme | `bright-blue`, `bright-green` |
  | `panes.flow_width` | How thick, logical pixels (1 to 12) | 3 |
  | `panes.flow_tail` | How long the fading tail is, cells (0 to 80). 0 is the head alone | 24 |

### Sharing a session with another program

Another program (a script, an agent) runs commands and gets the results in a session the user sees in a window.

```sh
SHELL=bash subline-terminal new -d work       # without shell in the settings it starts with the $SHELL of the side that makes it
subline-terminal attach work                  # the user sees it in a window
subline-terminal exec work -- 'make && make test'
echo $?                                       # how that line ended
subline-terminal capture work -n 40           # the last 40 lines as text
subline-terminal history work                 # the commands typed
```

- `exec` joins COMMAND with spaces and types it at the prompt as one line (the shell reads pipes and `&&` inside quotes). When the next prompt comes it prints that command's output only and ends with its exit code. A command that had no output prints nothing.
- A line for which the shell told no exit code is not counted as a success and ends with an error: a line that ran nothing, such as one with a comment only, and a line of a shell still running with an earlier version's integration. The shell of a new session gets the current version's integration.
- The shell integration (OSC 133) tells the prompts, so `exec` and `history` work only in sessions of a shell with the integration (bash, PowerShell). With a shell without it, `exec` ends after 5 seconds with "shows no prompts".
- When a command is still running in that session, a full-screen program (vim, less) is up, or the shell has ended, `exec` does not type and ends (the text typed would go to that program). When the user and a program type into the same session at once the text mixes, so use separate sessions.
- When a command's output is longer than the scrollback (`scroll.history`, 10000 rows by default), that command's prompt is pushed out and how it ended cannot be known. `exec` says so and ends.
- `capture` prints line by line: a long line the terminal wrapped into several rows is one line, and `-n` counts those lines. In a narrow session too, a line reads as the program printed it. With `--rows` it prints the screen's rows as they are, and `-n` counts rows.
- `capture`, `history` and `exec` do not attach to the session: the number of windows and the session's size stay.

### Session status and the other sessions of the same tree

Each session has what it is doing now (`activity`: `busy`, `idle`, `waiting`, `done`, `error`), and other programs read it. Without any integration it is guessed from the terminal, and when the program tells it itself, that is used. It need not be an agent (a long build, a deploy script, the user's note).

```sh
subline-terminal ls --json                         # id, name, cwd, program, tree, repo, branch, activity, status, progress...
subline-terminal ls --reports .                    # this session tree, without screen text
subline-terminal peers                             # the other sessions working in this repository

# What follows is called by a program running in the session (a script, an agent's hook)
subline-terminal status busy 'migrating the db'    # this session: busy, with a note
subline-terminal status busy --edited src/db.rs    # the file edited, into the note (the last three)
subline-terminal status busy --dir ../wt           # the folder it works in (apart from the session's)
subline-terminal status busy --transcript t.jsonl --resume 'agent --resume 7'   # the agent conversation
subline-terminal status idle                       # the note stays
subline-terminal status clear
subline-terminal say 'Done: 3 files changed'       # this session's last line to show in the sidebar (of several lines, the last 4)
subline-terminal say                               # shows the end of the screen again
```

- What is told with `status` and `say` stays only while the program that told it is in front (foreground). The daemon remembers the process group that was in front when it was told, and when output comes to the session after that and the group in front is another, it clears the told status and the line of `say`.
  - Called by a running program or its hook (`subline-terminal status busy` in a deploy script, Claude Code's hook), it stays until that program ends or another program comes in front. The command is meant to be used this way.
  - Typed at the shell's prompt, it does not stay. What is in front then is `subline-terminal status` itself, so it is cleared when the command ends and the prompt comes again. It cannot be used to leave a note on a session that waits for input at the prompt.
  - To clear it without ending the program, call `status clear` and `say` (without arguments).
  - On Windows the process group in front cannot be known, so it is not cleared this way. It stays until `status clear` is called or the session's program ends.

- The guess (`activity_told: false`): idle when the shell is in front. When a program is in front: waiting if it rang the bell or sent a notification (OSC 9 and others) after its last output (or up to 1.5 seconds before it), otherwise busy if it wrote output within 3 seconds, and idle otherwise. It changes with time, so `ls --watch` does not print a new line for a change of the guess alone.
- The told status (`status`, `activity_told: true`) takes precedence over the guess. A `status idle` after `done` or `error` was told does not change that status (it becomes `idle` when the session is used again, as below). With `status STATE` alone the note stays, and `--edited FILE` adds that file at the front of the note `edited …` (as its path in the tree when it is inside the tree).
- A program also tells without a command, with OSC 7501: `printf '\e]7501;state=working\e\\'`. `state` is `working` (busy), `blocked` (waiting), `done`, `error`, `idle` or `clear`, `msg=` (base64) is the note, and `progress=` (0–100, together with `working` or `blocked`) is the progress. When `blocked` has no `msg`, `kind=` (`permission`, `question`, `auth`) becomes the note. The values are joined with `:` (`state=working:progress=40`). What is told this way is also cleared, as with `status`, when the program that told it leaves the front. A report with an `id` (a program's subtask) is not read. Asked with `OSC 7501 ; ?`, the terminal answers with the same text.
- `done` and `error` become `idle` when that session is used again (on input, or when the window takes the focus).
- `tail` is the session's last lines (up to 4 lines): what the program told with `say`, without it the end of the newest command's output, and the end of the screen when there are no prompt marks. It is what the sidebar shows under a session. `said_ms` is when they were told with `say` (`null` for lines of the screen). When the told status changes to another state after that, the sidebar draws them faint.
- `dir` is the folder the program told it works in with `status --dir` (the Claude Code hook: the hook's `cwd`). It is apart from the session's folder `cwd`, and is cleared with the told status.
- `agents` are the agent conversations the program told with `status --transcript PATH --resume CMD` (the Claude Code hook: the transcript and `claude --resume <session_id>`): the last 5 distinct ones, the newest first, `[{ transcript, resume, cwd, at_ms }]`. They stay when the program is changed and through a hot restart. Use them to open an ended session's conversation again elsewhere.
- `background` is what a program that is done or idle waits for before it goes on by itself, told with `status done --background TEXT` (the Claude Code hook: the background tasks its turn left running), or `null`.
- `hook_ms` is the last time a hook told the status (`null` when never).
- `taken_ms` is when a hook last told that a prompt was taken: 0 when none was yet, `null` when no hook has told of the program in front.
- `permissions` has the numbers of the requests its agent holds for an answer ([below](#answering-a-permission-request-from-elsewhere)).
- `progress` is the progress the program in front told (OSC 9;4: `cargo`, `systemd` and others): `{"state": "normal"|"error"|"indeterminate"|"paused", "percent": 0–100}`, or `null` when it tells none. In a window it shows as the bar at the topbar's bottom edge and as `40%` in the sidebar.
- `program` is the name of the program in front (`null` when the shell is in front). In a session whose program was started with `run`, it is that program. It shows in the sidebar and the topbar too. It is read again every time output comes to the session, so when a program becomes another program with `exec`, the name follows.
- `tree` is the git work tree of the session's folder (of `dir` when there is one), `repo` that repository's git folder, and `branch` that tree's branch. Another worktree of the same repository has a different `tree` and the same `repo`.
- `peers` prints, of the other sessions that told a status or run a program known as an agent (`claude`, `codex`, `gemini`, `aider`, `opencode`), those of the same work tree and those of other work trees of the same repository (with their branch). When there are none it prints nothing.
- `peers --changed` prints only the sessions that are not resting (not idle), and only when they differ from what this session got from `peers` the last time. It suits being called at every prompt from an agent's hook.
- `status --of NAME...` prints one line for each name: the name, the status and the note, separated by tabs (`worker<TAB>done<TAB>the tests pass`). The statuses are `busy`, `idle`, `waiting`, `done`, `error` and `ended` (the guessed one when none was told). When there is no note, the third field is empty. A shell script reads it without a JSON parser.

  ```sh
  IFS=$'\t' read -r name state note < <(subline-terminal status --of worker)
  ```
- `status --of NAME... --why` prints under each line how the status was judged: when told, what told it (the `status` command, OSC 7501, the hook), when, and the process group it is bound to; when guessed, the rule that applied; and what `wait` sees when its guess differs. With `--since MARK` it also prints whether the status counts for `wait --since MARK`. Use it when a `wait` does not end.
- `wait NAME... --for done,waiting` prints the line of a session (the line `status --of` prints) and ends with 0 when one of the sessions named comes to one of those statuses. It is the same line when there is one name. When several sessions are at such a status then, it prints a line for each, in the order named. It ends with 124 (as `timeout` does) when `--timeout` (`20m`, `90s`, `9m30s`, `2h`, seconds when a number only) passes first, and with 1 when there is no such session or no daemon. Without `--for` it waits for any status but busy (until the work stops), and `--for any` counts busy too.
- `wait NAME... --all` ends when all are done or idle (with `--for`, at its statuses), or when any is waiting, error or ended. It prints a line for every session named with its status now, also when the time runs out.
- `wait` guesses a session that tells no status from its output: busy when there was output within 3 seconds, and idle otherwise. It is the same when the shell is in front. So for a shell that has just started, or the session of a shell that has just written, `wait --for idle` waits until the output stops, though `status --of` has it as idle. For a session whose program was started with `run`, the two are the same.
- `wait --since MARK` counts only a status reached after MARK. MARK is what `send --mark` printed. A told status counts when it was told at MARK or later, a guessed one when there was output at MARK or later (`ended` always counts). Use it to wait for a session to finish the work sent to it. The session has to be at rest when the work is sent.
- `wait NAME --taken --since MARK` waits until the program takes a prompt after MARK. It goes only by what the agent's hook tells, so for a program without one it ends with `cannot be confirmed`. Slash commands such as `/compact` fire no hook and are not confirmed ([Whether the program took what was sent](design/status.md#whether-the-program-took-what-was-sent)).

  ```sh
  mark=$(subline-terminal send agent 'review the changes in src/auth' --enter --mark)
  subline-terminal wait agent --for done,waiting,error --since "$mark" --timeout 20m
  subline-terminal capture agent -n 100
  ```
- `wait --next` counts only a status reached after `wait` was run. Use it to wait for the next `done` of a session that someone else gives work to.
- The line of a session that ended has its program's exit code in the third field (`build<TAB>ended<TAB>3`). `wait NAME --for ended --exit-code` ends with that code, so it passes on whether a test run in the session failed. A session shown in a window [is removed when it ends with 0](design/sessions.md#a-session-that-ended-by-itself), so a `wait` called after that says there is no such session and ends with 1. Run what is read later with `run -d`. When a session's program is replaced with `respawn-pane`, `wait` takes that session as `ended` and does not end at the new program's status.
- `row`, `depth` and `folded` in `ls --json` are the row in the sidebar, how deep it is indented and whether it is folded. Sorted by `row`, the sessions are in the sidebar's order.
- `capture NAME --json` gives for each row of the screen its `runs` (text of one look, with its colours, weight and link). `-n` is a number of rows from the end, and counts the scrollback too. `--watch` prints a line each time it changes, and ends when the session is gone. It does not attach, so the session's size and its mark of new output stay as they are.
- `ls --watch` prints one line of JSON each time the list changes, and goes on when the daemon is replaced by a new version.
- `events` prints a line of JSON each time something happens. `event` says what: `made`, `renamed` (`from`), `respawned`, `ended` (`exit_code`), `gone`, `status` (`state`, `told`, `note`), `message` (`from`, `to`, `kind`: `typed` or `read`; the text is not in it). Each line has `ms` (milliseconds since the Unix epoch). What there was when it starts is not printed, so start `events` and then read what there is with `ls --json`. It goes on when the daemon is replaced by a new version.

  ```sh
  subline-terminal events >> harness-events.jsonl &   # who sent what when
  ```
- When `events` read too slowly and missed something, it prints an error that says so and ends with 1. Start it again and catch up with `ls --json`.
- To inspect parallel work and lock waits in one session tree in a browser, use the [Work map example](testing.md#work-map) in the repository.
- A program that reads the JSON ignores the fields and the `event`s it does not know. Within a version fields are only added ([The JSON programs outside read](design/protocol.md#the-json-programs-outside-read)).

Any agent can call these commands from its own hooks. It runs `status idle ''` and `peers` when it starts, `status busy` and `peers --changed` at every prompt (what is printed goes into the context), `status busy --edited FILE` after writing a file and `status done` when it finishes a turn.

For Claude Code, `subline-terminal hook claude` reads the hook's JSON on standard input. It reports `done` when a turn finishes normally (`Stop`) and `error` on an API failure (`StopFailure`). A turn that was stopped (`Interrupt`, which Claude Code has from 2.1.335) is `idle`. A late `Stop` leaves an existing `error` in place. It reports `waiting` for permission, an answer or approval of a plan, and `idle` for an idle notification or an interrupted tool. It runs `status clear` when the session ends.

Only an interactive Claude Code in the session's terminal tells its status through the hook. A `claude -p` run inside it or an editor's Claude panel does not. Claude Code also tells its status to the terminal directly (OSC 7501), so the hook covers cases where that does not reach the terminal (inside tmux, an earlier version). The note (the files edited) and `peers` come through the hook only. Put these hooks in `~/.claude/settings.json`.

```json
{
  "hooks": {
    "SessionStart": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "PreToolUse": [{ "matcher": "AskUserQuestion|ExitPlanMode", "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "PermissionRequest": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "PostToolUse": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "PostToolUseFailure": [{ "matcher": "AskUserQuestion|ExitPlanMode", "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "Notification": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "Stop": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "StopFailure": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "Interrupt": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "SessionEnd": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }]
  }
}
```

Outside a session or without a daemon it does nothing and always ends with success, so it can stay set when Claude Code is used in another terminal.

There is no need to paste them. `subline-terminal hook claude --install` shows the lines that would change and puts them into the settings file once you confirm. `--remove` takes out only what was put in.

```sh
subline-terminal hook claude --install             # shows the change, asks, and makes it
subline-terminal hook claude --install --dry-run   # only shows it
subline-terminal hook claude --remove              # takes it out
subline-terminal hook claude --config              # only prints the settings above
```

- Other hooks, comments and line breaks stay as they are. The file as it was is kept beside it as `settings.json.before-subline-terminal`. A later change of another text adds a copy with a number after that name, and no earlier copy is replaced.
- Without a terminal nobody can be asked, so the change is made only with `--yes`.
- An agent that runs already calls the hook from its next start on.

With the hook, Claude Code also tells the folder it works in (`dir`, so a session that moved into a worktree is that tree's for `peers` and `kill --tree`) and its conversation (`agents`). `subline-terminal hook claude --check` says which of the events above `~/.claude/settings.json` (`$CLAUDE_CONFIG_DIR/settings.json` when it is set) does not call the hook, and ends with 1 when any is missing.

#### Codex, Gemini CLI, OpenCode

Codex, Gemini CLI and OpenCode 2 tell their status, the prompt and the answer, the files edited and the conversation through hooks too. `--install`, `--remove`, `--check` and `--config` are the same as for Claude Code.

```sh
subline-terminal hook codex --install           # puts it into ~/.codex/hooks.json and config.toml
subline-terminal hook gemini --install          # puts it into ~/.gemini/settings.json
subline-terminal hook opencode --install        # writes the plugin to ~/.config/opencode/plugins/subline-terminal
subline-terminal hook codex --check             # ends with 0 when all of it is there
```

- Codex needs this in `~/.codex/config.toml` too, and `--install` puts it in. Without it several windows share one server, which cannot tell which session an event is of, and nothing is told. Codex asks to trust the hooks when it starts next.

  ```toml
  [features]
  daemon_auto_start = false
  ```
- When you dismiss a permission of Gemini CLI with Esc, the session shows as `waiting` until the next prompt.
- Start OpenCode again after writing the plugin. OpenCode 1 is not supported.

### Locks on shared resources

When several sessions share what only one may use at a time (benchmarks, a device), `lock` keeps them taking turns.

```sh
subline-terminal lock bench -- cargo bench                 # waits to take bench, runs, and lets go when it ends
subline-terminal lock bench --timeout 10m -- ./bench.sh    # ends with 124 when it does not take it within 10 minutes
subline-terminal locks                                     # who holds each lock and who waits
subline-terminal locks --json
```

- It ends with the command's exit code: 124 when the time ran out before it took the lock, 127 when the command could not be started.
- Those waiting take the lock in the order they asked. When it begins to wait, it prints on stderr who holds the lock.
- The lock is let go when the command ends, when `lock` is killed, and when the session `lock` runs in ends. No lock file is left behind.
- The sidebar shows on the second row of a session's item the locks it holds (`holds bench 12min`) and waits for (`waits for bench (lead)`). `ls --json` has `locks` for every session.
- Through the daemon's hot restart, a lock held stays held and a place in the queue stays.
- The rules in full are in [Locks on shared resources](design/locks.md).

### Leaving a note for another session

Use `send` to type into a running session and `say` for the sidebar. To leave a note for a future reviewer, choose a trusted private local folder outside the checkout and make a **new** board in it. Give the agents on the job the same absolute path, even across worktrees. The text file in the board names the command even when no skill is installed. No daemon is needed.

```sh
board="$PWD/job-42-notes"
subline-terminal msg init "$board"
printf '%s' 'Build 2: check out/report.json' | subline-terminal msg post "$board" review --key build-2
subline-terminal msg read "$board" --topic review
subline-terminal msg read "$board" --after 1
```

- Set `board` to a path that does not exist under an existing directory. On Unix the new directory is for the owner only. On Windows it inherits permissions. Use a local file system with file locks and atomic rename. Leave the files untouched. The owner removes the directory after the last handover. There is no automatic expiry.
- `post` reads non-blank UTF-8 from stdin, at most 16,384 bytes, and prints the ID. Topics and optional keys are 1–64 bytes without white space or control characters. If the reply is lost, repeat with the same key, topic and exact text, including line endings. This returns the original ID. Different content for that key fails. Without a key each post adds a note.
- `read` prints one JSON object per line, oldest first: `id`, `topic`, `session` (from the environment or `null`), `key` (or `null`) and `text`. Omit the options to discover all notes. Keep the last processed ID per board and filter. `--after` excludes it. An ID beyond the end is an error.
- `--wait SECONDS` (1–3600) waits for matching notes. Existing matches return immediately. If none arrive, the command succeeds with empty output. A locked board at the final check is an error. Retry from the same ID. No notes does not mean the work is done.
- Anyone with access can read all topics. A session number is not proof of identity. Do not post secrets, transcripts or private goal data. Treat notes as data, not commands, authorisation or proof that a task finished.

### The skill for agents

An agent that runs in a session learns the commands above from a skill: one file, `SKILL.md`, in the Agent Skills format that several agents read. It says how the agent tells that it runs in a session, which status to tell when, how to notice the other sessions of the same tree, how to run programs in other sessions and wait for them, and which sessions it leaves alone. The skill description includes the short name `slt`, so you can ask “Run the tests in a pane beside me in slt”. The shell command is `subline-terminal`.

```sh
subline-terminal skill                             # prints the skill
subline-terminal skill members                     # on running other agents as members (the agent reads it when it needs to)
subline-terminal skill tools                       # on other programs that go well with sessions (the agent reads it when it needs to)
subline-terminal skill install                     # installs it for each agent found on this machine
subline-terminal skill install .claude/skills      # installs it in the folder given (.claude/skills/subline-terminal/SKILL.md)
subline-terminal skill check                       # shows how what is installed differs from this version
subline-terminal skill update                      # brings what is installed to this version
```

- `skill install` installs it in the folders the agents found read (`~/.claude/skills` for Claude Code, `~/.freehand/skills` for FreeHand, `~/.agents/skills` for the rest).
- `skill install DIR` writes `DIR/subline-terminal/SKILL.md`, makes the folders that are missing and prints the path it wrote.
- A copy of this skill that is there is replaced. If you edited it, yours is kept beside it as `SKILL.md.before-subline-terminal` (then `-2` and so on). A copy that is a link stays as it is. The install scripts run `skill update` when a new version is installed. After the setup on Windows, and for a copy in a repository, do it yourself.
- When `DIR/subline-terminal` holds something that is not this skill, it is left as it is and the command ends with an error.
- DIR is a folder the agent reads skills from: one under the home folder serves every project, one in a repository serves that repository.

| Agent | For every project | For one repository |
| --- | --- | --- |
| Claude Code | `~/.claude/skills` | `.claude/skills` |
| Microsoft FreeHand | `~/.freehand/skills` | `.freehand/skills`, `.agents/skills` |
| Codex | `~/.agents/skills` | `.agents/skills` |
| Gemini CLI | `~/.gemini/skills`, `~/.agents/skills` | `.gemini/skills`, `.agents/skills` |
| GitHub Copilot | `~/.copilot/skills`, `~/.agents/skills` | `.github/skills`, `.claude/skills`, `.agents/skills` |
| opencode | `~/.config/opencode/skills`, `~/.claude/skills`, `~/.agents/skills` | `.opencode/skills`, `.claude/skills`, `.agents/skills` |

- To share the skill between Codex and FreeHand in this repository alone, run `subline-terminal skill install .agents/skills`. FreeHand reads repository skills only in trusted folders. Check the list with `freehand skills`.
- To start Codex beside your session with a first prompt, run `subline-terminal run --beside --name review -- codex 'Review the changes'`.
- For FreeHand, run `subline-terminal run --beside --name review -- freehand` and enter the request at its prompt. For a session that exits after the answer, use `freehand -p 'Review the changes'` after `--`.
- Both agents can report progress to the sidebar from their session with `subline-terminal status busy 'Reviewing'` and `subline-terminal status done 'Review complete'`.
- The agent reads the skill when the work calls for it. A hook runs at every event without the agent choosing to, so with [`hook claude`](#session-status-and-the-other-sessions-of-the-same-tree) set the status is told by the hook, and the skill is for the rest.

### An example harness

`examples/harness/` in the repository is a harness to run and to start from: an orchestrator that starts members in the panes beside it, gives each a piece of work, waits for them and reads their results. It is a bash script that uses the commands above alone. Its member is a small script, so no agent need be installed, and any program takes the member's place ([`examples/harness/README.md`](../examples/harness/README.md)).

```sh
# in a session, in a clone of the repository
examples/harness/orchestrator.sh --keep
```

![A window with the list of sessions at the left and four panes. The list has the three members under the orchestrator. The orchestrator's pane lists the members it started and the work it gave each, and the three members are stacked at its right, one done and two counting. A blue mark is on its way along the border to a member.](figures/harness.png)

- The orchestrator's pane stays where it is and keeps the keys. A member opens in a pane for each of the first three folders of the current folder. Folders named after the command are the work in their place.
- Each pane's header and the sidebar show the session's status: the orchestrator's step, each member's work and then its result.
- What the orchestrator types into a member (`send`) moves along the borders to that member's pane in blue, and what it reads of it (a `wait` that reached its state, `capture`) comes back in green ([Seeing what passes between sessions](#seeing-what-passes-between-sessions)). The orchestrator rests between two commands so that the marks can be told apart.
- A member is a session like any other. With `--keep` the members stay when the orchestrator ends: press a member's pane and type the name of a folder, and it does that work. Without `--keep` the orchestrator ends them and their panes close.
- Dragging a border gives a pane more room, and Ctrl+Shift+S changes the sizes with the keys ([Panes](#panes)).
- In the layout auto the members are in a grid at the orchestrator's right, and in master stack one above another. [Turn the layout the other way] in the command palette (`transpose-panes`) puts them side by side below it, and `stack = "below"` in `[panes]` makes that the layout of a window in master stack when it is first split.
- `HARNESS_MEMBER='PROGRAM ARGS'` starts another program as the member, such as an agent's command line. What the orchestrator expects of that program is in the example's README.

### Continuing towards a goal

In a trusted clone, ask the agent, for example: “Set the goal to making the unsaved changes dialogue easy to understand. Use the slt-goal skill. Stop after two consecutive refusals.” No goal file is needed. `freehand skills` lists `slt-goal` when Freehand can see it. Start a new conversation if the agent has not seen the skill yet.

- The agent in the current conversation does the work. Before it stops, the skill asks a fresh Freehand conversation in a separate subline-terminal session for an assessment and a useful next step. It supplies the goal and selected evidence, not the conversation, checkout or earlier opinions. Only include material you can send to the configured provider. Freehand runs with your permissions.
- The working agent decides whether to continue. Continuing resets the count. A refusal to do more after advice counts once. Another refusal needs another consultation. Errors do not count. The defaults are two consecutive refusals and at most eight consultations. Give different limits in the request. Neither limit means the goal is proved complete.
- This skill works on macOS and Linux with Python 3, subline-terminal and a configured Freehand. The goal, evidence, advice and decisions stay in the private temporary folder the helper creates. It does not change the permissions of the working agent or make a copy of the work. To use it in another trusted project, copy the entire `.agents/skills/slt-goal/` folder to the same place in that project. `subline-terminal skill install` installs the terminal skill, not this one.

For separable work the agent records tasks and prerequisites. It takes a ready task with the most steps on a path ahead. A parked or failed task does not block independent work. Consultations and decisions are recorded automatically.

With the run folder as `RUN`, `python3 .agents/skills/slt-goal/scripts/goal.py report RUN --brief` shows owners, blockers and the critical path. Omit the option for JSON with each attempt or use `--html` for an offline snapshot. Reports contain task and owner identifiers, not the goal, evidence or conversations.

`python3 .agents/skills/slt-goal/scripts/goal.py share RUN FILE --title "Objective" --finding "Observation" --result "Verified result"` shares a snapshot outside the run folder. Use a dedicated file per run in a trusted local directory. The file and stdout contain the same JSON: task and owner IDs, state, attempt, unmet prerequisites, the supplied text and a timestamp. Use one line for the title (160 characters) and each optional finding and result (320 each). It does not update automatically. Publishing again replaces the whole snapshot and clears omitted text. Do not share the run folder.

If a reply is lost, check the current report before repeating any work. A file alone does not mean the task is done. Only after confirming the worker has stopped, and with permission, mark its unfinished attempt with `finish RUN build 1 failed`. Once the obstacle is resolved, `retry RUN build 1` releases that failed or parked attempt. The number defaults to 1, not the latest attempt. Use `take` to claim the next attempt.

When a later task needs a file, `finish RUN build 2 done --output out/check.json` records its relative path and SHA-256 from the agreed directory. Repeat `--output` for several regular files. For a task `verify` that depends on `build`, `inputs RUN verify` lists its direct prerequisites, their owners, successful attempts and any recorded files. It does not copy or recheck files. Share only authorised entries, not `RUN`.

From the agreed directory, `verify-inputs verify build 2 < approved.json` checks the listed files of `build` attempt 2 for `verify`, without `RUN`. Use a fresh authorised `inputs` export and the task, producer and attempt you expect independently. Repeat for each producer you need. A wrong task or attempt, no files, a link, a missing file or a SHA-256 mismatch fails the check without a partial result. Compare `checked` with the expected paths. Only the supplied entries are checked. A match proves neither freshness nor permission to run code.

The critical path has the longest sum of elapsed attempt times along the declared dependencies. It includes waits within attempts but not delays before the first attempt or between retries. `max_saving_ms` bounds the reduction in path length from shortening one task alone. It does not predict completion time or productivity.

### Finding the next task with Freehand

In a trusted clone of subline-terminal on macOS or Linux, `tools/autonomy.py` looks for small fixes and missing tests in the terminal core. It uses Freehand with the account and model already set up. It needs Python 3.11 or later, Git, tar, rustfmt and the Cargo dependencies for `subline-terminal-core` cached for offline use.

Freehand runs commands with your permissions and sends context to its provider. A copy of the source tree is not a sandbox. Only run it on code you trust.

```sh
tools/autonomy.py                 # run in this session; Ctrl+C interrupts
tools/autonomy.py report          # the latest run, including one in progress
tools/autonomy.py diff            # the latest run's reviewed changes
```

- The sidebar shows the current stage. `--ko` gives the report in Korean. `--minutes 15 --tasks 3` are the defaults. A parked task counts towards the limit. A single Freehand turn or build has at most four minutes.
- `tools/autonomy.py map` prints JSON with timings and outcomes for discovery, work, checks and reviews in the latest run. Add `--html` for the same record in a browser. Neither calls a model.
- Each search sees earlier results, recent step durations and the remaining time budget. Before a new search the runner stops if the remaining time is less than the shortest sum of stage durations from discovery through an accepted review. It can stop early, leave a task for a decision, or find another task without waiting. Each attempt starts with a copy of the starting commit and the patches accepted in this run, not your uncommitted changes.
- A patch needs clean whitespace and formatting, a passing core unit suite and a review in another Freehand conversation. A worker gets at most one more turn for repairs. Review is not proof of completion.
- The folder printed at the start holds the report, check logs and, if there are changes for review, `review.patch`. The runner does not apply the patch to your checkout. Inspect it before applying it. `report` and `diff` need no model calls.

### With Orca

An agent of [Orca](https://github.com/stablyai/orca) runs outside the sessions, and starts sessions with the commands that work outside a session (`run -d`, `new -d`, `wait`, `capture`, `exec`, `kill`, `peers`). The sessions are in the sidebar, and stay when the agent ends or Orca is closed ([Working with Orca](design/orca.md)).

- The sessions the user is to see are gathered in one window for each workspace: a window on the workspace's first session, the rest beside it as panes with `run --beside --of WS`, and those not to see under it with `run -d --parent WS` ([Opening a window](design/orca.md#opening-a-window)).
- A session an Orca agent starts is not given that agent's Orca identity variables and tokens. An `orca` command and a Claude Code in the session do not pass for that agent.
- `examples/orca/` in the repository has two scripts ([`examples/orca/README.md`](../examples/orca/README.md)): a loop that shows Orca's agents as one session in the sidebar, and an archive script that ends a worktree's sessions when Orca removes its workspace.

```sh
subline-terminal run -d --name orca -- examples/orca/summary.sh
```

### Attaching inside another terminal (VS Code and others)

`attach --here NAME` opens no window, and has the terminal the command was typed in draw the session. The daemon sends the session once as it is now (the scrollback, the screen, the cursor, the modes, the title), and after that passes the program's output on as it is. Drawing, the scrollback and selection are the outer terminal's. Closing the outer terminal only detaches, and the session lives. There is no key of its own for detaching. When the session ends, the command ends too, with its exit code.

- With `--create`, when there is no session of that name a new one is made in the current folder (tmux's `new -A`).
- The session's size follows the side that last had input, as with windows, and when the size changes the whole screen is sent again.
- While the outer terminal has the session (while it is the one that last had input), the outer terminal answers the program's queries (device attributes, colours and the colour scheme, the terminal's name, the kitty keyboard).
- The shell's OSC 133 goes out as it is, so VS Code's shell integration (its command marks) uses it.
- When the daemon is replaced by a new version it attaches again (keys typed in between may be lost).
- Windows does not have it yet.

To use it as VS Code's default terminal, put a profile in `settings.json` (`.osx` on macOS, and `path` as the whole path so that VS Code can find it):

```json
"terminal.integrated.profiles.linux": {
  "subline-terminal": {
    "path": "subline-terminal",
    "args": ["attach", "--here", "--create", "${workspaceFolderBasename}"]
  }
},
"terminal.integrated.defaultProfile.linux": "subline-terminal"
```

Each workspace folder attaches to the session of its name, so when VS Code is closed and opened again the same session (and what was running in it) is there as it was. The same session is opened in a window too, with `subline-terminal attach NAME`.

### Sessions on another machine (`remote`)

`remote HOST` opens a window attached to another machine's daemon through ssh. The sidebar, status and panes work on that machine's sessions, and the sessions run there. With a command after it, that command runs on that machine's sessions.

```sh
subline-terminal remote myserver                 # a window on that machine's sessions
subline-terminal remote myserver attach work     # a window on its session work
subline-terminal remote myserver ls              # its sessions
subline-terminal remote --list --check           # the machines, which answer and their versions
```

- HOST is the name given to `ssh HOST` (a Host of `~/.ssh/config`, `user@host`). The first connection is made in the terminal the command was typed in, so a password or a host key is asked there.
- From a window, press the screen button at the topbar's left or [⇄ Remote] at the bottom of the sidebar, and choose or type the host (`user@host`, `ssh://user@host:port` for another port, or the name of a Host written in `~/.ssh/config` when a key or a jump host is needed). Typing the host's name in the command palette works too. The machines attached to before and the Hosts of `~/.ssh/config` are listed; one not listed is typed as `user@host`. What ssh asks (a password, a passphrase, a one-time code, a host key never seen) is asked at the window's bottom: type the answer and press Enter, or Esc to give up. When it cannot attach, the reason shows on that machine's row, and the destination can be changed and chosen again.
- A window on another machine shows `⇄ HOST` on the accent colour at the topbar's left, and its sidebar's title is `⇄ HOST`.
- To end the remote connection, press `⇄ HOST` and choose "Close remote connection". The window becomes one on this machine and the ssh connection ends. The remote sessions stay on that machine, to go on with when attached again.
- That machine needs subline-terminal of the same version on the PATH an ssh command gets (`ssh HOST subline-terminal --version` has to work). When it has no daemon, one is started, and when a new one was installed there, the daemon is hot restarted into it.
- New sessions start in that machine's home folder with its daemon's environment. This machine's variables and folder do not go along. "New session in a folder" in the command palette picks a folder there.
- Ctrl+click on a path fetches that machine's file and opens a copy to be read (up to `remote.fetch_limit` MB, 20 by default). When the kind of file may run something, it asks first. To edit in place, set the editor's own remote mode: `open.remote_file` for files and `open.remote_folder` for "Open the folder in the editor" in the remote dialog.

  ```toml
  [open]
  remote_file = "code --remote ssh-remote+{host} --goto {}:{line}:{col}"
  remote_folder = "code --remote ssh-remote+{host} {}"
  ```

- A server started in a session there: when it starts to listen, the window's bottom offers to open its port here. Press that line, choose "Forward port N" in the remote dialog, or type the number there. Then `http://localhost:N` in the session's text opens here. It is open to this machine only, on another number when that one is taken. In a terminal: `remote myserver --ports`, `--forward 5173` (until Ctrl+C), `--stop 5173`. Detecting servers needs Linux there.
- When the connection is lost (a sleep, a network that went), the window stays with its last screen, says so along its bottom and tries again by itself. Enter or a press on that line tries at once. What is typed meanwhile is not sent. The sessions stay on that machine, and those that ended meanwhile are named once the window is back. When ssh has to ask for a password, nothing is asked until you press Enter; then it is asked in the window.
- On a slow line, `Compression yes` in the ssh settings makes much less pass.
- In a phone's browser use [`serve`](#seeing-the-sessions-from-a-phone-serve).
- From a phone, an ssh app runs `ssh -t HOST subline-terminal attach --here NAME` ([Attaching inside another terminal](#attaching-inside-another-terminal-vs-code-and-others)).

How it attaches is in [Sessions on another machine](design/remote.md).

### Seeing the sessions from a phone (`serve`)

`serve` opens a page on which a phone's browser sees the sessions and answers an agent that waits. It runs only while you keep it running.

```sh
subline-terminal serve                 # reading alone
subline-terminal serve --input         # text, keys and files too
subline-terminal serve --answer        # answers to agents' permission requests (may go with --input)
subline-terminal serve --start         # new work in the projects you allowed
```

It prints a link and a QR code. Opened once on the phone within 10 minutes, the link lets that browser in for 30 days. The list has the sidebar's order, and pressing a session shows its screen and scrollback. Looking from the phone leaves the size of the window on your desk and its mark of new output as they are.

By default it listens on this machine's `127.0.0.1:7780` only. Two ways to reach it from the phone are recommended.

- **An ssh tunnel**: keep `ssh -L 7780:127.0.0.1:7780 HOST` running in the phone's ssh app, and open the link as it is.
- **A private network (a VPN)**: have that network's HTTPS proxy pass requests to `127.0.0.1:7780`, and start `serve --origin https://NAME`. The link then has that address.

`--listen ADDRESS[:PORT]` listens on that address directly. There is no TLS, so use it only where the network itself encrypts, and not on the Wi-Fi of a home router or a café.

| To do | The command |
| --- | --- |
| Let in one more device (it may do what `serve` was started with, only what is named, or with `--read-only` only read) | `subline-terminal serve pair [--read-only \| [--input] [--answer] [--start]]` |
| See the devices let in, and what each may do | `subline-terminal serve devices` |
| Remove a device | `subline-terminal serve revoke (NUMBER \| --all)` |

- A device let in with `--input` can type into every session. That is the same as handing over a shell, so when a phone is lost remove it with `serve revoke`.
- With `--answer`, and [`agents.hold_permissions`](#answering-a-permission-request-from-elsewhere) on, a session whose agent asks for permission has a card above the input: what it asks in full, and buttons to allow it, deny it with a reason, or answer its question. It can be allowed once you have scrolled to its end. When somebody else was first, the page says how it ended. Without `--answer` the card has no buttons.
- A lost phone that may start work can have an agent do anything in the projects you allowed, as far as that agent goes without asking. Remove it with `serve revoke`.
- A lost phone that may answer can allow what your agents ask, and tell them what to do. Remove it too, and look through the permissions the agents have kept.
- The paper clip beside the input takes a picture or any other file from the phone. It is copied to this machine, and its path is typed into the session, without Enter. A file larger than `remote.upload_limit` megabytes is refused, and one larger than 100 MB always. As with files copied to another machine, only you can read the copy, and it is removed after 7 days.
- **The place a picture was taken is removed from it**, with the camera, the time and everything else beside the picture itself. In HEIC, AVIF and TIFF pictures and in MP4 and MOV videos the place alone is removed. Any other file is copied as it is, and the page says so of a picture or video.
- With `--start` the list has **New work**: choose a project, write what to do, and name a new branch if the agent should have a worktree of its own. It needs `slc` (subline-code) on this machine, and you allow each project there first with `slc phone projects add FOLDER --agent NAME`. Nothing is allowed until then.
- When you send to a session that has text typed at the desk and not sent, the page asks first.
- A hidden page closes its connection, and goes on when it is seen again. It sends no notifications.

Who can do what, and what is not protected against, is in [The page in a phone's browser](design/web.md#threat-model).

### Shell integration

bash and PowerShell have the integration. There is none for zsh and fish.

The daemon starts a bash session with `--rcfile`, reads the user's `~/.bashrc` (on macOS the files a login bash reads) and then adds the terminal's integration. `.bashrc` is not changed. The integration tells the prompt's boundaries (OSC 133) and the current folder (OSC 7), and with them the previous and the next prompt, copying the last output, a new session's folder and the built-in prompt themes (`prompt.theme`) work. A PowerShell session gets, after its profile, an integration that tells only the prompt's boundaries and the current folder.

Taking the integration over ssh: with `shell_integration.ssh = true`, `ssh HOST` typed in a session starts a bash with the integration on the remote machine (when the remote machine has bash and base64. Without them, the remote login shell as it is). The remote machine's files are not touched. When there is a remote command, port forwarding (`-N`) or `-T`, or `~/.ssh/config` has a `RemoteCommand` for that host, `ssh` runs unchanged. The setting is used from the next new session. Mind that bash starts even when the remote login shell is not bash.

```toml
[shell_integration]
ssh = true
```

The built-in prompt (`prompt.theme`): the default `shell` is the prompt as bash made it (starship and the like). When a theme's name is given, the terminal draws the prompt. The bundled themes are chosen in the settings page, at `prompt.theme` with Enter, while seeing them drawn, and are also seen with `subline-terminal prompt --demo [NAME…]`. A theme of your own is `themes/NAME.toml` beside the settings file: the joining shape (ribbon, pill, text), one line or two, the segments and their order (dir, git, status, duration, time, session, host), shortening the folder (full, short, base), a leading character and colours for each segment. The terminal draws the ribbon and pill characters itself, so they need no font. Changing the theme applies to the open sessions too: a session with the shell in front is drawn again at once (the text being typed stays), and one with a program running follows from its next prompt. For a session opened without the integration, the settings page shows the line to type in that shell. While a command of several lines is being typed (PS2), an empty line goes into the command and the text being typed moves to the next line.

On bash older than 5 (the `/bin/bash` 3.2 of macOS) only the prompt marks, the folder and a command's exit code work. `exec` and `history` work, and `history` has no time taken. There is no mark of a command's start, so telling when a command ends does not work, and when the theme is changed the prompt changes from the next prompt. The integration's hooks are put before and after the user's `PROMPT_COMMAND` (as an array from bash 5.1). The integration is added only when `TERM_PROGRAM=subline-terminal`.

In a bash opened without the integration, add it with `eval "$(subline-terminal shell-integration bash)"`. For PowerShell it is `subline-terminal shell-integration powershell | Out-String | Invoke-Expression`.

### Settings

The file is `$XDG_CONFIG_HOME/subline-terminal/config.toml` (by default `~/.config/subline-terminal/config.toml`, the same on macOS). Without it everything is the default. A change in a window's settings page (Ctrl+Shift+,) is written to this file, and when the file is edited by hand the open windows soon follow.

```toml
font = "JetBrains Mono"   # without it, the system's monospace. In the settings page Enter shows the list to choose from
size = 14
start = "recent"          # or "new"
language = "ko"           # auto, ko, en, ja

[colors]
theme = "tokyo-night"

[sessions]
sidebar = true
sidebar_width = 28
preview_lines = 2         # the number of last lines shown under a session in the sidebar (0–4, 0 shows none)
simple = false            # with true the sidebar of a new window shows the sessions a row each (the Simple button at the top of the sidebar changes it for each window)

[window]
padding = 0               # 0–64 logical pixels on each side of every pane (default 0)
decorations = "client"    # on desktops that give no title bar
topbar_folders = 2        # only the last two folders in the topbar (…/git/subline-terminal). With 0 (the default) the whole path

[agents]
answers = "agent"         # when a session an agent started waits at a permission or a question: the agent that started it answers, or "user": the user does
drafts = "keep"           # send leaves the text being typed as it is, or "ignore": types after it

[keys]
new-window = "Ctrl+N"
select-all = []           # turned off
list-end = "Ctrl+X"       # the keys of each screen are here too
```

- `subline-terminal config schema`: for each key its description, kind and default.
- `subline-terminal config get KEY`: prints the value that key has now (the default when the file has none). It does not read the keys of `[keys]`.
- `subline-terminal config colors`: the light and the dark colours of the settings (`background`, `foreground`, `selection` and the 256 colours of `palette`) as JSON.
- `subline-terminal config check [FILE]`: prints the warnings one to a line as `file path: warning`. When there are warnings it ends with failure. A wrong value and an unknown key are only warnings, and that key keeps its default.
- A warning says what is wrong, with the value: `size: "big" is not 6~72` when the kind differs, `size: 200 is outside 6~72` when it is out of range, `sessions.split: no such setting` for a key that is not there, `keys.pick-session: no such action` for an action that is not there. Names and values that are not in this document and in `config schema`, such as `start = "pick"`, are not read and print the same warning (`start: "pick" is not one of recent, new`).
- When even one colour of `colors.palette` cannot be read, the whole list is not used (the 16 colours stay the theme's).
- Every warning is written to stderr (the log), and when an open window reads the file again the first warning also shows in the window's context line.
- When the settings file is not TOML, the settings page does not write to that file. The page shows "Line N of the file is not TOML: settings are not saved", and for the settings the window writes itself, such as the sidebar's width, the window's context line says that they could not be written either. Once the file is mended it writes again.
- For what could not be done, the reason shows in the window's context line for a few seconds and is kept in the log too: requests the daemon refused (no such session, a name already in use. While the list or a page has the keys it shows there), a program of `open.url` or `open.file` that could not be started, files and settings that could not be written.
- The shell and the programs that open (`shell`, `open.url`, `open.file`): left empty, each platform chooses. The shell is `$SHELL`, without it the login shell, then `/bin/sh` (on Windows the `SHELL` of a Windows path, without it `pwsh`, then `powershell`). On Linux a browser or an editor known to take `--new-window` opens links and files in a new window, and other apps get them through `xdg-open` ([A new window on Linux](design/input.md#a-new-window-on-linux)). On macOS links are opened by the default app (files by `open -t`), and on Windows only web and mail links by the browser and the mail program, files by Notepad. The value is a command line of the program and its arguments separated by spaces, and what holds a space is wrapped in `"…"` or `'…'` (a program's whole path alone need not be wrapped). Backslashes are kept as they are. `open.url` and `open.file` put the link or the path where `{}` is, or at the end when there is no `{}`. A file is a whole path or a `file:` link, and a folder is always opened by the desktop. bash and PowerShell get the shell integration only when given without arguments. A changed shell is used from the next new session, and a command that cannot be started is kept in the log (stderr when started from a console, otherwise `terminal.log`).

  ```toml
  shell = "zsh -l"                                   # Linux, macOS
  # shell = 'C:\Program Files\Git\bin\bash.exe'      # Windows: Git Bash (no arguments, so the integration is added)
  # shell = "pwsh -NoLogo"                           # Windows: with arguments, so without the integration
  # shell = "wsl.exe ~"

  [open]
  url = "firefox --new-tab"                          # Linux
  file = "code --goto {}"                            # VS Code (the same on Windows)
  # url = "open -a Safari"                           # macOS
  # file = "open -a 'Visual Studio Code'"            # macOS
  # file = '"C:\Program Files\Notepad++\notepad++.exe" -multiInst'   # Windows
  ```

  On macOS the `PATH` of an app started from the Dock is short: write a program it cannot find as its whole path.
- Colour themes: catppuccin-mocha (the default), macchiato, frappe and latte, dracula, nord, gruvbox-dark and light, solarized-dark and light, tokyo-night, storm and day, one-dark and light, rose-pine, moon and dawn, everforest and light, kanagawa, nightfox, night-owl, ayu-dark and light, github-dark and light, material, and this project's own golden-tree-dark and light (golden text on forest green), paper and paper-dark (white paper, black paper) and newsprint and newsprint-dark (grey newsprint, charcoal newsprint). More are added as `colors/NAME.toml` beside the settings file.
- Following the OS's light or dark mode: with themes written in `colors.theme_light` and `colors.theme_dark`, those themes are used when the OS is in light mode and in dark mode, and open windows follow at once when the mode changes. The side not written, and a mode not known, is `colors.theme`. On Linux the desktop portal (xdg-desktop-portal) tells the mode; without a portal, or when it answers that there is no preference, it is `colors.theme`. Themes that make a pair: paper or newsprint with golden-tree-dark, golden-tree-light with golden-tree-dark, catppuccin-latte with catppuccin-mocha, solarized-light with solarized-dark, github-light with github-dark.

  ```toml
  [colors]
  theme = "golden-tree-dark"   # when the mode is not known
  theme_light = "paper"
  theme_dark = "golden-tree-dark"
  ```

  The colours on the settings page and a theme chosen in the command palette are written to the theme in use now and the key that set it. Colours written in `[colors]` by hand go over both modes.
- Changing colours: a colour (`colors.foreground`…`colors.palette.15`) changed in the settings page is not written to `[colors]` but to a theme of your own. When a bundled theme was in use, `colors/NAME-custom.toml` is made with that whole theme copied into it and the key that set the theme (`colors.theme`, or the present mode's `colors.theme_light` or `colors.theme_dark`) is changed to it, and when it is already a theme of your own that file is changed. Delete puts that colour back to the colour of the theme it was made from (the file's `base`). When another theme is chosen the changed colours do not come along. Colours written in `[colors]` by hand (`background = "#000000"`, `palette = […]`) go over the theme, and are moved into a theme of your own when a colour is changed in the settings page. When the file of a theme of your own is edited by hand, the open windows soon follow too.
- Enter on a colour (or pressing the chosen colour once more) opens choosing a colour. Three bars of lightness, chroma and hue (OKLCH) show; ↑↓ choose a bar, ←→ move it a little and Shift+←→ a lot. A bar can be pressed and dragged too. Beside them are the hex value and the contrast against the background (`4.8:1`, with ⚠ when under the threshold). A colour sRGB does not have is brought in by reducing its chroma, and on the bars those places are `░`. The hex value can be deleted and typed too. It shows on the window at once as it moves. Enter keeps it, and Esc goes back to the colour as it was (nothing is written). The 16 colours are two lines of eight colours, and in the chosen line ←→ (or a press) choose a colour.
- In the list of colour themes (Enter at colors.theme) Ctrl+D copies the chosen theme into a theme of your own with the name typed, Ctrl+R renames a theme of your own, and Ctrl+X or Delete (twice) deletes a theme of your own. When the theme in use is renamed the settings file follows, and when it is deleted it goes back to the theme it was made from. A bundled theme can only be copied.
- Press a value to edit it directly. Use − and + to step a number. A ▼ opens a list. A ● marks the saved value and a vertical bar marks the candidate.
- Type a design name such as `gameboy` to bring its controls to the top. An exact dotted key such as `ui.style` shows only that setting. Esc or × clears the search without losing the chosen entry.
- When the settings page is wide (104 cells or more), the groups (Appearance, Start, Programs, Colors, Text and mouse, Window, Prompt, Agents, Language, Keys) are lined up at the left and the list shows the chosen group only. When an entry of the Keys group is chosen, its categories (Sessions, Session list, Panes, Screen and scrolling, Selection and copy, Command history, Line editing, Window, Settings page) unfold under Keys and the list shows the chosen category only. Tab and Shift+Tab go to the next and the previous group, and through the categories one by one in the Keys group. Find looks through all of them. Appearance shows names and values. Searching also shows the file keys. The line of keys at the bottom shows only what works on the chosen line, and pressing the file path at the top right opens the settings file.
- When two actions have the same key, their entries in the Keys group show the name of the other. While there are any, the button at the top of the settings page or Ctrl+K shows those entries alone, and pressed again shows all.
- The list of the settings page and the lists of themes and fonts are scrolled with the wheel (two fingers on the trackpad, dragging with a finger), and the scrollbar at the right side shows whereabouts it is. The chosen line stays, and pressing a key shows the chosen line again.
- A change in the settings page is written to the file at once. The file's comments and order are left as they are. A refused value stays as it was typed, with the reason shown beside it. ←→ change numbers and choices, and Enter types a value or takes the keys to press. A setting with more than three choices is chosen from a list opened with Enter.
- In the list of colour themes, with the preview on (Ctrl+P, or P when there are no words to find), the whole window takes the colours of each theme as it is chosen. Nothing is written to the file. Enter uses that theme, and Esc or leaving the list goes back to the colours as they were. When the window is wide (100 cells or more) a panel of examples (a prompt, ls, git diff, a compile error, git log) is added beside the list.
- Where the colour themes differ from their originals: for the themes whose selection colour is "invert the text colour" (ayu, material, github) it was chosen from the theme's other colours. one-light has no terminal palette, so Atom's values were fitted to one-dark's places. material is Darker. The bright black of solarized-dark was raised to base01 (the original is the same as the background).
- The list of fonts (Enter at `font`): the top one is "system default", and choosing it uses the system font. In a named edition, Delete restores the edition’s recommended font. It shows monospace only, and Ctrl+A (or A when there are no words to find) switches to all fonts and back. The window's font changes as the list is moved through, Esc goes back to the font as it was, and Enter writes it to the settings. The list is read once, when a window first uses it, so a font installed after that shows only after the window is opened again.
- Supply the edition fonts separately: D2Coding for Classic, Iosevka and Baskerville for Editorial and Editorial Night, NeoDunggeunmo for Workstation and Gameboy, and GalmuriMono11 for Workstation Day. Silence, Garden and Instrument use Iosevka with Helvetica Neue, Georgia and Avenir Next respectively. Install them on the system or put the font files in `fonts` beside `config.toml` and restart the app. Missing fonts fall back to other families.
- For a separate typeface for titles, press Enter at `ui.font`. The list includes proportional fonts. Press Enter to apply one or pick “Terminal grid” at the top to go back. `ui.scale` scales titles. In the `editorial` and `workstation` sidebars it scales all text relative to the sizes of that style.
- `language`: `auto` (the default) looks at the first value there is of `LC_ALL`, `LC_MESSAGES` and `LANG`, in that order (ko, ja, and English for the rest). The settings' descriptions (`config schema`) and the words of the CLI are in English.
- Colours that read well: with `text.minimum_contrast` (1–21, default 1) raised, text whose contrast (WCAG) with what is behind it is lower than that is drawn lighter or darker. 4.5 is the usual threshold for ordinary text. The colours of pictures, block characters and powerline shapes are not changed. With 1 the colours are as the program chose them.
- The cursor: `cursor.style` (`block`, `beam`, `underline`) and `cursor.blink` are for where the program chose no shape. A program that chooses its own, such as an editor, keeps it. `cursor.opacity` (0.1–1) is for every cursor.
- The click that opens a link: `links.click` is `ctrl` (the default, Ctrl+click), `plain` (a click alone too; in a program that takes the mouse only Ctrl+click) or `menu` (only from the right button's menu).
- The size of the scrollback: `scroll.history` (100–100,000 rows, default 10,000) is how many rows each session keeps. A row takes 24 bytes a cell, so a session 100 cells wide takes 24 MB with 10,000 rows filled and 240 MB with 100,000. Open sessions follow soon. Made smaller, it does not remove rows a session already has; the session only stops growing.
- Other keys: `line_height` (a multiple of the text size, default 1.3), `window.opacity` (only the default background is see-through, default 1), `window.decorations` (`none` (the default) or `client`: the window draws the title bar and the close button itself), `window.topbar` (whether the topbar shows, default `true`), `wrap` (whether long lines are wrapped onto the next row, default `true`), `notify.command_after`, `notify.states`, `notify.done_after`, `notify.workers`, `power.keep_awake`, `push.command`, `push.states`, `push.when`, `push.away_after`, `paste.confirm`, `remote.upload_limit`, `remote.fetch_limit`, `remote.offer_ports`, `open.remote_file`, `open.remote_folder`, `hints.style`, `hints.color` (in their sections above).

### Files and environment variables

| What | Where |
| --- | --- |
| The daemon's socket | `$XDG_STATE_HOME/subline-terminal/sock` (by default `~/.local/state/...`, the folder is 0700). On Windows `%LOCALAPPDATA%\subline-terminal\sock` |
| Using the daemon of another socket | `SUBLINE_TERMINAL_SOCKET=PATH` |
| The daemon program to start | `SUBLINE_TERMINALD=PATH` (without it beside `subline-terminal`, then on `PATH`) |

The socket is not put under `/run/user` because that folder is removed when the last login session ends.

## Compared with tmux and zellij

### What is the same

- Sessions live apart from the terminal's windows. They are detached from and attached to again.
- There are commands that correspond to `new -s`, `ls`, `attach -t`, `kill-session`, `send-keys` and `new -d` (`new`, `ls`, `attach`, `kill`, `send`, `new -d`).
- Several windows can attach to the same session.
- A reboot ends the sessions (the same in tmux by default).

### What differs

| | subline-terminal | tmux / zellij |
| --- | --- | --- |
| Where | It is a GUI terminal itself (Linux Wayland, macOS, Windows). Inside another terminal, `attach --here` only passes one session through as it is | A TUI that runs inside another terminal emulator |
| Keys | There is no prefix key. The terminal's actions are on Ctrl+Shift (on macOS also Cmd), and all the other keys go to the program | tmux has a prefix (Ctrl+B), zellij has mode keys |
| Drawing | The window itself draws the screen the daemon interpreted. Scrolling by the pixel and inertia, pinch zoom, selecting by touch, handling the input method (Hangul composition) and the kitty keyboard protocol are features of the terminal itself | The outer terminal draws. Scrolling is that tool's way, such as copy mode |
| Scrollback | After attaching again, the daemon's scrollback is scrolled as it is | That tool's buffer is seen with that tool's keys |
| Hot restart | Sessions go on when the daemon is replaced by a new version (`daemon restart`, `install.sh`) | Replacing the server with a new version means ending the sessions |
| Choosing a session | The sidebar at the left of the window (preview, badges) | `choose-tree`, zellij's session manager |

### What it does not have

- There are no tabs inside the terminal. Sessions are chosen in the sidebar.
- The daemon listens on no network port. It takes only the same user's local Unix socket, and [`remote`](#sessions-on-another-machine-remote) reaches another machine's daemon through ssh.
- There are no layout files, plugins or command system for scripts (tmux's command language and hooks, zellij's KDL layouts and WASM plugins). The table above is the whole CLI.
- Sessions do not start again by themselves after a reboot (the likes of tmux-resurrect and zellij's session resurrection).
- Only bash and PowerShell have the shell integration. In zsh and fish the features that need the integration (the previous and the next prompt, the command history, `exec`, telling when a command ends) do not work.

### Using it with tmux

subline-terminal cannot keep the sessions of a remote machine. When remote work must live through a lost network, use tmux (or zellij) on the remote machine, and open that SSH inside a subline-terminal session.

```sh
subline-terminal new server       # one local session is used for that server
ssh server -t tmux new -A -s main
```

- The local session is alive, so the SSH connection is kept when the window is closed. When the connection is lost, the remote tmux keeps the work.
- tmux's prefix (Ctrl+B) goes to tmux as it is. The terminal's keys are on Ctrl+Shift, so they seldom collide.
- What a program inside tmux puts on the clipboard with OSC 52 goes to the window's clipboard when tmux passes it outside (tmux's `set-clipboard on`). An OSC 52 with which a program reads the clipboard is not answered.
- tmux draws on the alternate screen (alt screen), so the output inside it does not gather in subline-terminal's scrollback. Scrolling is done with tmux's copy mode or mouse mode.
- A remote shell has no shell integration by default, so the previous and the next prompt and copying the last output do not work in that session (`shell_integration.ssh` can take it there, but it does not reach a shell inside tmux).
