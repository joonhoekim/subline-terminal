# A program starting a session beside it

[← Design](../design.md) · [한국어](beside.ko.md)

A program in a session can have another session shown as a [pane](panes.md) in the window that shows the session it runs in. An agent uses it to start a worker beside itself and give it work. By default the focus does not move, so that what was being typed on the side that starts it is not interrupted.

Where the pane started went is checked with [Reading the layout](#reading-the-layout).

The request that changes only the program in the same session (`Respawn`) is described here too. `respawn-pane` of [tmux compatibility](tmux.md) uses it.

## Commands

- `subline-terminal run --beside [--focus] [--of NAME] [--side SIDE [--size SIZE]] [--name NAME] [--] PROGRAM [ARGS...]` opens a new session. Then it shows that session as a pane in the window that shows the session the calling program runs in (`SUBLINE_TERMINAL_ID`, "the calling session" below).
- `attach --beside [--focus] [--of NAME] [--side SIDE [--size SIZE]] NAME` shows an existing session in the same way. When there is no daemon, it does not start one and ends with an error.
- With `--of NAME`, the session of that name is the calling session. Called inside a session too, the session of `--of` wins: there is one rule for which session it goes beside.
- `--of` is for a program outside the sessions (an agent of another app, a script) to show a session beside one the user has in a window. Outside a session there is no `SUBLINE_TERMINAL_ID`.
- When there is no session of `--of`, nothing is made and it ends with 1. `run --beside` looks before it makes the session.
- The session of `run --beside` starts in the folder the command was run in, and its name is decided as `run`'s is ([Sessions and the daemon](sessions.md)).
- Both print the session's name and end after they get the answer whether the window opened the pane (they wait up to 5 seconds).
- When there is no answer or the daemon is hot restarted meanwhile, they write the reason to stderr, print the name and end with 0.
- `--beside` is not used with `-d`, `--focus`, `--of` and `--side` are used with `--beside` only, and `--size` with `--side` only.

## Which window

- It is the pane of a window that sets the calling session's PTY size (the daemon's `owner`).
- When there is no such pane (the owner is an `attach --here`, or there is none), it is, of the windows' panes that show the calling session, the one that most recently gave input or took the focus.
- The daemon tells that pane's connection. That pane is the reference pane of [Place](#place) below.

## Place

- Without `--side` the window adds a pane where a new pane goes. In BSP it splits the reference pane. Where a new pane goes is in [Panes inside a window](panes.md#where-a-new-pane-goes).
- With `--side right|left|below|above` the window splits the reference pane in that direction and puts the new pane on that side. The result is the same whatever the layout mode (master stack, BSP, even): it is [splitting in a given direction](panes.md#where-a-new-pane-goes).
  - When the reference pane is the master, that pane is split too. No new column comes between the master and the stack.
- `--size` is the share the new pane gets of the split. Without it, it is half.

  | Value | Meaning | Sides |
  | --- | --- | --- |
  | `N%` | N percent of the reference pane's length (1–99) | All |
  | `Nc` | N columns | `right`, `left` |
  | `Nr` | N rows | `below`, `above` |

  - The columns and rows are the new pane's terminal size. The header and the margins are added to them.
  - A unit that does not match the side (`--side below --size 12c`) or a value that cannot be read makes nothing and ends with 1.
- When the split would make a pane smaller than the [minimum size](panes.md#minimum-size), it is not opened. It is not moved to another place: the calling side could not know that the place opened differs from the one asked for.

## Focus

- Without `--focus` the focus does not move. This is so that what was being typed on the calling side is not interrupted when an agent starts a worker.
- A user who types the command gives `--focus`.
- When one pane alone was being shown, that is undone and the pane is shown.

## When it cannot be shown

When it cannot be shown, the session stays detached, and the command writes the reason to stderr and ends with 0.

- No window shows the calling session: the session is detached, the command was run outside a session, or only an `attach --here` shows the calling session. It is the same when the calling session is not in the list.
- The window has no room (the place of `--side` too): the window's context line shows it too.
- The window could not open the new pane's connection: the window's context line shows it too.
- When the session is already shown in that window, no pane is added and the answer is that it was shown (with `--focus` the focus moves to that pane).
- When the session of `attach --beside` is not there (also when the daemon refuses because there is no session of that name), it ends with 1.

## The parent

- The [parent](sidebar.md#the-parent) of a session started beside becomes the calling session (`SessionInfo.parent`, `parent` in `ls --json`). Another parent it had is replaced. The sidebar draws the session under the calling session.
- It is kept when the session could not be shown too: that session is still the calling side's, and it can be opened in the sidebar. When the command was run outside a session without `--of` or the calling session is not in the list, there is nothing to keep.
- The parent is not changed for a request to show a session beside itself (the session to show beside is the calling session itself), when the calling session is a descendant of the session to show (it would make a cycle), or when the calling session has ended.
- `list-panes` of [tmux compatibility](tmux.md) uses it.
- It is cleared when the calling session ends or is removed from the list ([When a parent ends](sidebar.md#when-a-parent-ends)).

## Reading the layout

`subline-terminal layout [--of NAME] [--json]` prints the tree of panes of the window that shows the calling session. An agent uses it to check where the pane it started went, without asking the user.

- The window is chosen as for showing beside ([Which window](#which-window)). `--of` is the same too.
- What it prints is the window's layout mode (`master-stack`, `bsp`, `even`) and the tree.
  - A split node: its direction (`row` lays out side by side, `column` stacks one above another) and each child's ratio.
  - A pane: the session's name, the size (columns × rows), and whether it has the focus.
  - The size is that pane's terminal (PTY) size.
- The output for people is an indented tree. One node to a line; children are indented two spaces and begin with their ratio (a percentage).

  ```
  master-stack
  row
    66.7% lead 120x40 focused
    33.3% column
      50.0% w1 59x19
      50.0% w2 59x19
  ```

- `--json` is a JSON object on one line: `{"mode":"master-stack","root":NODE}`. A split node is `{"split":"row","ratios":[0.667,0.333],"children":[NODE,...]}`, a pane `{"session":"lead","cols":120,"rows":40,"focused":true}`.
- When it was called outside a session without `--of`, no window shows that session (it is detached, or only `attach --here` shows it), the session of `--of` is not there, or the window does not answer within 5 seconds, it writes the reason to stderr and ends with 1.

## Starting a worker and waiting for it

- The flow of starting a worker and waiting for it is done with the commands for sessions.

  | Step | Command |
  | --- | --- |
  | Starting it | `run --beside --name w1 -- claude` |
  | Is it ready for work | `wait w1 --for idle,waiting` |
  | Giving the work | `send w1 TEXT --enter --mark` (prints MARK) |
  | Waiting for it | `wait w1 --for idle,waiting,done --since MARK` |

- With several workers, `wait` is given all the names, and the one that finishes first is taken first ([The command that waits for a status](status.md#the-command-that-waits-for-a-status)).
- `send --enter` types TEXT, and types Enter (CR) apart from it.
  - When TEXT and CR are written at once (`send w1 $'TEXT\r'`), the program gets both in one read. A line editor that reads in raw mode (Claude Code and others) takes several characters that come at once as pasted text, and the CR in them is a newline of the text, not the Enter key.
  - So `--enter` types TEXT, waits for the session to write (the line editor draws the text it got), and then types CR. When nothing is written, it types CR after 1 second.
  - When the program has turned bracketed paste on, TEXT is sent as a paste. The rules are those of a paste in a window ([Input](input.md)). Text of several lines is one input too.
  - It writes twice, and it is one [message](flow.md).
- `send --mark` prints the time just before it types the text, and `wait --since` counts only the statuses after it ([Counting only the statuses after a point](status.md#counting-only-the-statuses-after-a-point)).
- Have the worker write its result to a file (`capture` reads only as far as the scrollback).
- An example is in the [Guide](../guide.md). `wait` and the status are in [Session status](status.md).

## A progress board

- `board FILE` draws FILE's text from the top of the terminal, and draws it again when the file or the terminal's size changes. A program that gives work to several workers writes its progress to the file and shows it in a pane beside it (`run --beside --side below --size 20% -- subline-terminal board progress.md`).
- It looks at the file's size and modification time and the terminal's size every 250 ms, and reads the file only when they changed.
- It draws in one write: to the top, each row written and the rest of it and what is under it cleared, inside a synchronized update (`?2026`) so that no half-drawn screen shows. A loop that clears the screen first and then writes (`clear; cat`) flickers.
- Rows are cut at the width and not wrapped. Wrapped, the number of rows could not be known before, and the board could not be drawn from the top again. When there are more lines than rows, the last row tells how many are left out.
- Control characters are dropped, so that the file's text cannot change the terminal's modes. A tab is spaces to the next multiple of 4.
- When the file is not there it shows "(not written yet: FILE)" and waits. The reason comes first so that it shows when a long path is cut in a narrow pane.
- It is not drawn in the sidebar. The sidebar's last lines are 4 at most, too few for a board. `status` and `say` give the one-line summary.

## Structure

### The CLI's connection

- The CLI's connection does not attach to a session.
- `run --beside` makes the session with `Request::New` (the program is given in `command`) and then `Detach`es at once. If it stayed attached, that connection would become the owner and change the size to 80 × 24.
- The connection of `run --beside` tells its environment and the settings' shell when it opens ([Sessions and the daemon](sessions.md)). The calling program starts it, so it runs in that program's environment and folder.
- `attach --beside` does not use `Attach`.
- Then it names the session to show beside by its name and sends `Request::Session(Target::Name(name), Act::ShowBeside { of, focus, place })` (`of` is the calling session's id).
- `place` is `--side` and `--size` (`Place { side, size }`, none without `--side`). `size` is a percentage (`Share::Percent`) or a number of columns or rows along the split (`Share::Cells`). The CLI checks that the unit matches the side before it sends it.
- With `--of NAME`, the CLI finds the session of that name in the list (`Request::List`) and sends its id as `of`. The daemon does not look at where `of` came from.
- When there is neither `--of` nor `SUBLINE_TERMINAL_ID` (outside a session), the CLI does not send `Act::ShowBeside`, and the session counts as not shown for that reason. Whether the session is there is then seen from the list (`Request::List`).

### The daemon choosing the client that gets it

- The daemon does not use `tell_owner`. That one tells every attached client when there is no owner.
- One client gets it: the owner that is a window's pane (not an `attach --here`) and shows `of`.
- When the owner is not that, it is the most recent of such clients to give input or take the focus. To choose it, `Client` has the time it last gave input or took the focus (`used_ms`).
- When there is nothing to choose or the session `of` is not there, the daemon answers the CLI that it could not be shown (the `result` of `Notice::Shown` is the reason).
- When the session to show beside is not there, it refuses with `Notice::Error`.

### The notice and the answer

- The daemon sets the parent of the session to show beside to `of` ([The parent](#the-parent)), and sends `Notice::ShowBeside { name, focus, ticket, place }` to the client that gets it (`name` is that session's name, `place` as it was given).
- The daemon remembers the `ticket` and the CLI's connection until the answer comes.
- The window opens a new pane from the pane that got the notice, `Attach`es, and then sends `Request::Shown { ticket, result }` on the connection that got the notice (the reason, when it could not open it).
- The daemon passes that to the CLI (`Notice::Shown { id, result }`, where `id` is the id of the session to show beside).

### When no answer comes

- When the connection that got the notice is dropped before it answers, the daemon answers with a refusal at once.
- When the CLI was dropped first or the `ticket` is unknown (one from before a hot restart), the answer is dropped.
- A `ticket` sent by a connection that did not get the notice is dropped too.
- The number of the `ticket` is carried in the state handed over and goes on after a hot restart, so a `ticket` from before a hot restart does not collide with one after it.
- The CLI counts the 5 seconds. The daemon has nothing that wakes by time.

### Asking for the layout and the answer

- The CLI of `layout` does not attach to a session and sends `Request::Session(Target, Act::Layout)`. `Target` is the name of `--of` (`Target::Name`), and without it the calling session's id (`Target::Id`). When there is no such session, the daemon refuses with `Notice::Error`.
- The daemon chooses one pane of a window that shows that session as for showing beside ([The daemon choosing the client that gets it](#the-daemon-choosing-the-client-that-gets-it)), and sends `Notice::TellLayout { ticket }` on its connection. When there is nothing to choose, it answers the CLI at once with `Notice::Layout(Err(reason))`.
- The window sends `Request::Layout { ticket, result }` on that connection. `result` is `WindowLayout { mode, root }`, and the tree's nodes are `PaneNode` (a split node with its direction and each child's ratio in permille, a pane with the session's name, columns, rows and focus).
- The daemon passes that to the CLI (`Notice::Layout(result)`).
- The rules for when no answer comes and the number of the `ticket` are those of showing beside ([When no answer comes](#when-no-answer-comes)): the two go on with the same numbers. When the window is dropped before it answers, the daemon answers with a refusal at once.

## Changing the program

The request is `Request::Session(Target, Act::Respawn { command, cwd })`. [tmux compatibility](tmux.md) names the session by its number (`Target::Id`): it is the same session when its name has changed meanwhile. The daemon starts `command` in the same session (the id, the name, the parent, the folding, the screen's size) and ends that session's old program (its ending is not told). The screen is cleared.

- When `command` is empty, it is the shell.
- The folder is `cwd`, and without it the session's folder, and the environment is what the requesting connection told (the daemon's when there is none).
- An ended session can be changed too.
- Success is not answered, and only failure is answered with `Notice::Error`: the session named is not there, or `command` could not be started.
- When `command` cannot be started, the old program runs on as it was.
- When the PTY of the program started cannot be read, the session becomes an ended session, and the clients that show it are told that it ended.

The new program gets a new terminal.

- The scrollback, the title, the status, the told last lines, progress, the pictures and the modes the program turned on are gone.
- The clients that show the session are sent `Attached` and an empty `Title` again. A window clears the ended mark and gets the whole screen. A window that was scrolled up shows the bottom again too.
- What is the session's stays: the `owner`, the colours the window told, the times, the folder the shell told.
- An `attach --here` gets the new screen from the start.

What the old program left is not taken as the new program's.

- Each program has a number that goes with its events (`Source`), and a new number is given at the change. The events left by the old program's terminal and its reading thread come with the old number and are dropped.
- The new program also gets a new terminal, new pictures and a new place that sends to `attach --here` (the clients move over). So what the old reading thread finishes reading goes nowhere.
- The old reading thread is waited for and closed on another thread, as with `kill` (closing a PTY can block).
