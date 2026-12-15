---
name: subline-terminal
description: Use the subline-terminal CLI from inside one of its sessions, or from outside them to run programs in sessions the user can open. Tell the user what you are doing (status, say), notice the other agents that work in the same git work tree (peers), run programs in other sessions (run --beside, run -d, wait, capture, exec, send), and run other agents as members in panes the user watches. Use it when the environment has SUBLINE_TERMINAL_ID, when the user speaks of subline-terminal, its sessions, its panes or its sidebar, or when the user asks for several agents, members, workers, bots or an orchestration the user can see.
license: GPL-3.0-or-later
compatibility: Needs the subline-terminal command, and for most of it a program that runs inside a subline-terminal session.
---

# subline-terminal

subline-terminal is a terminal whose sessions outlive its windows. A session is a program and its terminal, kept by a daemon. The user sees sessions in windows and panes, and in a sidebar that shows each one's status and last lines.

- `subline-terminal help` lists every command, `subline-terminal help wait` one command's lines.
- **Before you start or lead other agents as members, read `subline-terminal skill members`.**
- `subline-terminal skill tools` has programs, none of them needed, for worktrees, a diff the user reviews, earlier conversations and checking a page.

## Is this a session

`subline-terminal self` prints the session as JSON and ends with 0. Outside a session it ends with 1: see [Outside a session](#outside-a-session).

The environment of a session's programs has `SUBLINE_TERMINAL_ID` (its number), `SUBLINE_TERMINAL_SESSION` (its name when the program started) and `SUBLINE_TERMINAL_BIN` (the command's path, for when it is not on PATH).

Where a command takes a NAME, `.` is your own session and `#N` the session numbered N. Use them for your own session and for sessions that may be renamed: `SUBLINE_TERMINAL_SESSION` is the first name and goes stale after a rename.

## Rules

- Do not type into (`send`, `exec`) or end (`kill`) a session you did not start, unless the user asks.
- Read another session (`capture`, `history`) only when the work needs it.
- Name the sessions you start, and `kill` them when you are finished, but for those the user wants kept.
- Prefer an exit code, or a file the program writes, to reading a screen.
- Leave the daemon and the settings file alone unless the user asks.

## Tell the user what you are doing

The sidebar shows what you tell. Tell it when it changes, not at every step. When your own hooks tell the status already, leave it to them: `self` has `hook_ms`, the last time a hook told it, which is `null` when none did (`subline-terminal hook claude --check` says which Claude Code hooks are missing).

```sh
subline-terminal status busy 'migrating the db'
subline-terminal say 'Done: 3 files changed, the tests pass'
```

| Status | When |
| --- | --- |
| `busy` | You started a piece of work; the note says which. |
| `waiting` | You cannot go on without an answer. |
| `done` | The work is finished and the user has not seen it yet. |
| `error` | You stopped at an error you cannot get past. |
| `idle` | You are at rest. It does not replace `done` or `error`. |

- Without a note, the note that was there stays. `status clear` takes back what you told.
- `say TEXT` sets this session's last lines in the sidebar (up to 4). `say` alone shows the end of the screen again. Lines said before the status last changed are drawn faint: `say` again when they should be current.
- When you work in another folder than the session's (a worktree), tell it: `status busy --dir "$PWD"`. `peers`, the sidebar's branch and `kill --tree` then go by it. The Claude Code hook does it by itself.
- `status busy --transcript PATH --resume CMD` tells the conversation you run and the command that opens it again; `ls --json` keeps the last five in `agents`. The Claude Code hook does it by itself.

## The other sessions in the same work tree

`subline-terminal peers` prints the other sessions at work in this git repository, with what each told. Read it before you start to edit, and `peers --changed` before each new piece of work: it prints only what differs from last time. When a peer edits the files you are about to edit, tell the user first. You show there once you told a status.

`ls --json` has every session: `name`, `state` (`attached`, `detached`, `ended`), `exit_code`, `cwd`, `dir` (the folder told), `branch`, `activity`, `status`, `tail`, `title`, `parent`, `agents`, `locks` and more. `subline-terminal events` prints a JSON line for each change of the sessions and each message between them, without polling; when it ends saying it fell behind, start it again and read `ls --json`. Ignore fields and events you do not know.

## Run things in other sessions

Every command that starts a session prints its name. Use the name printed: a name that is taken gets a number.

```sh
# For the user to see: a pane beside this session. The keys stay with you.
name=$(subline-terminal run --beside --name server -- npm run dev)
# At a side of this session's pane, with a share of it (30%, 80c, 12r).
name=$(subline-terminal run --beside --side below --size 12r --name log -- tail -f dev.log)

# In the background: wait for its end, read it, remove it. --parent NAME lists it under a session.
name=$(subline-terminal run -d --name tests -- cargo test)
subline-terminal wait "$name" --for ended --exit-code --timeout 20m   # ends as the tests did
subline-terminal capture "$name" -n 50
subline-terminal kill "$name"

# A shell: one line after another, each with its output and its exit code (bash, PowerShell).
subline-terminal new -d build
subline-terminal exec build -- 'make && make test'
```

- When `run --beside` cannot show the pane it says why on stderr and ends with 0: the session runs, and the user can open it from the sidebar.
- After starting several panes, `layout --arrange` once has the window arrange them: agents in a grid, servers and logs in a low strip.
- `capture NAME -n LINES` prints a session's last lines, a wrapped line as one. `history NAME` prints the commands typed in a shell. `layout --json` prints the window's panes.
- A session whose program ended stays in the list until `kill NAME`, unless a window showed it and it was a shell or ended with 0: then it is gone at once. For a result you read later use `run -d`, or begin the `wait` before it ends.

### Wait

`wait NAME...` waits until the first of the sessions is no longer `busy`, prints its name, state and note with tabs between them (a line for each, when several are), and ends with 0.

- `--for STATE[,STATE...]` waits for those states instead: `busy`, `idle`, `waiting`, `done`, `error`, `ended`, or `any`.
- `--all` waits until all are `done` or `idle` (or at the states of `--for`), or until any is `waiting`, `error` or `ended`, and prints a line for each session.
- `--timeout 20m` ends it with 124. Without it a wait may never end.
- For an ended session the note is the exit code; `--exit-code` ends `wait` with it.
- A session whose program was replaced counts as `ended` for a wait begun before.
- `status --of NAME...` prints the same lines without waiting. When a wait does not end, `status --of NAME --why --since "$mark"` says how the state is judged and whether it counts after the mark.
- A program that tells no status is `idle` once it has written nothing for 3 seconds.

### Type into a program

`send` types into a program that is not at a shell's prompt (a REPL, another agent), as it is, with no newline.

```sh
subline-terminal send py $'print(6 * 7)\n' --wait                    # until the output goes quiet
mark=$(subline-terminal send worker 'Summarise src/ into /tmp/worker.md.' --enter --mark)
subline-terminal wait worker --since "$mark" --timeout 20m
```

- Give an agent its text with `--enter`, which types Enter by itself after it. A `\r` in the text would be pasted.
- With `--enter`, stderr has one line `NAME<TAB>typed`, `typed-busy` (it was busy: the text waits in its input) or `waited-draft`. Do not send again because a send may not have gone. A line saying the text showed in its input already means an earlier send is still there.
- A long text, or one with quotes: `send NAME --file brief.md --enter`, or `--file -` for stdin.
- Text the user is typing there stays as it is: `send --enter` has Claude Code put it aside and bring it back after, and with any other program waits for it up to a minute and then ends with 1. Do not use `--now` unless the user asks.
- `--mark` prints the time before the text is typed, and `wait --since` counts only states come to after it: not the rest the session was at before.
- Wait until the session is at rest before you send work whose end you wait for: an agent at work takes text too, and reads it at a later step, and at a busy one `wait --since` may take the end of the earlier work for the end of yours. At one that is `waiting`, your Enter would answer what it asks: read it first with `capture`.
- Claude Code queues a slash command that comes while it is busy, and runs it when its turn ends. So, when the user asks, you can send one to your own session: `subline-terminal send . '/restart' --enter`.

### Share what only one may use

For what only one session may use at a time (benchmarks, a device, a port), wrap the command in a lock rather than a lock file:

```sh
subline-terminal lock bench --timeout 20m -- cargo bench   # waits its turn, runs, lets go; 124 when not taken in time
subline-terminal locks                                     # who holds each lock, for how long, and who waits
```

- The lock is let go when the command ends, when `lock` is killed or when its session ends: nothing to clean up. It survives a hot restart of the daemon.
- The sidebar shows who holds and who waits. Look at `locks` before you suspect a hang.

## Outside a session

An agent that runs in another terminal or app uses sessions for what should outlive it or what the user should be able to open: a dev server, a long build, a shell handed over. `peers` goes by the folder it is called in. All of the above works except `self`, `status` and `say` (which end with 1), and `run --beside` without `--of NAME`.

Put the name of your unit of work in front of each session's name, and gather them in one window and under one session of the sidebar:

```sh
subline-terminal new -d fix-login                                                # a shell in the work tree
nohup subline-terminal attach fix-login >/dev/null 2>&1 &                        # a window, when none shows it; it lasts as long as the window
subline-terminal run --beside --of fix-login --name fix-login-dev -- npm run dev # for the user to see
subline-terminal run -d --parent fix-login --name fix-login-test -- cargo test   # in the background
```

- Open one window for a unit of work. When the user has closed it, do not open it again unless asked.
- When you are finished, `kill` what you started but what the user is to keep, and tell the user which you left, by name.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Done. |
| 1 | It failed, with one line on stderr: no such session, not in a session, no daemon. |
| 2 | The words are written wrong: the usage is on stderr. |
| 124 | The time of `--timeout` ran out. |
| any | `exec`, `lock` and `wait --exit-code` end as the program did. |
