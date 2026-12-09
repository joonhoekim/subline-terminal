---
name: subline-terminal
description: Use the subline-terminal CLI from inside one of its sessions, or from outside them to run programs in sessions the user can open. Tell the user what you are doing (status, say), notice the other agents that work in the same git work tree (peers), and run programs in other sessions (run --beside, run -d, wait, capture, exec, send). Use it when the environment has SUBLINE_TERMINAL_ID, or when the user speaks of subline-terminal, its sessions, its panes or its sidebar.
license: GPL-3.0-or-later
compatibility: Needs the subline-terminal command, and for most of it a program that runs inside a subline-terminal session.
---

# subline-terminal

subline-terminal is a terminal whose sessions outlive its windows. A session is a program and its terminal, kept by a daemon. The user sees sessions in windows and panes, and in a sidebar that shows each session's status and last lines. The `subline-terminal` command lists, starts and drives the sessions.

`subline-terminal help` lists every command, `subline-terminal help wait` one command's lines.

## Is this a session

```sh
subline-terminal self
```

- In a session it prints the session as one line of JSON (`id`, `name`, `cwd`, `tree`, `branch`, `activity`, `status`) and ends with 0.
- Outside a session it ends with 1. What works there is in [Outside a session](#outside-a-session).
- A session's programs have `SUBLINE_TERMINAL_ID` (the session's number), `SUBLINE_TERMINAL_SESSION` (its name when it was made) and `SUBLINE_TERMINAL_BIN` (the path of the command, for when it is not on PATH) in their environment.
- The commands that take a NAME work from anywhere.

## Outside a session

An agent that runs outside the sessions (in another terminal or app) uses them to run what should outlive it or what the user should be able to open: a dev server, a long build, a shell handed to the user.

| Works | Does not |
| --- | --- |
| `run -d`, `new -d`, `ls --json`, `status --of`, `wait`, `capture`, `history`, `send`, `exec`, `kill`, `peers`, `run --beside --of NAME`, `attach --beside --of NAME`, `--parent NAME` | `self`, `status`, `say` end with 1. `run --beside` without `--of` starts its session without showing it: there is no session to be beside |

- A session started with `run -d` or `new -d` works in the folder the command is called in. `peers` finds the sessions of the git work tree of that folder.
- Put the name of your unit of work (the work tree's folder, the task) in front of a session's name: `fix-login-dev`. Names are shared by every session, and the user reads in the sidebar what each is for.
- Gather the sessions of one unit of work in one window, and under one session in the sidebar:

```sh
# Its first session: a shell in the work tree. Use it when it is there already.
subline-terminal new -d fix-login
# A window on it when none shows it (state is not attached in ls --json). The command lasts as long as the window, so start it apart.
nohup subline-terminal attach fix-login >/dev/null 2>&1 &
# What the user should see: a pane beside it.
subline-terminal run --beside --of fix-login --name fix-login-dev -- npm run dev
# What the user need not see: under it in the sidebar.
subline-terminal run -d --parent fix-login --name fix-login-test -- cargo test
```

- Open one window for a unit of work, and only where a window can be opened. When the user has closed it, do not open it again unless the user asks.
- `--of NAME` and `--parent NAME` end with 1 when there is no such session, and make nothing. When `--beside --of` cannot show the pane it says why on stderr: tell the user the name, and the user opens it from the sidebar.
- `kill` the sessions you started when you are finished, except those the user is to keep (a shell handed over, a server in use). Tell the user which you left, by name.

## Tell the user what you are doing

The sidebar shows what you tell, and other programs read it. Tell it when it changes, not at every step.

```sh
subline-terminal status busy 'migrating the db'
subline-terminal status waiting 'which branch should this go on?'
subline-terminal status done 'the migration is written'
subline-terminal status error 'the build fails'
subline-terminal status idle
subline-terminal status clear
subline-terminal say 'Done: 3 files changed, the tests pass'
```

| Status | When |
| --- | --- |
| `busy` | You started a piece of work. The note says which, in a few words. |
| `waiting` | You cannot go on without the user: a question, a permission, a decision. |
| `done` | The work asked for is finished and the user has not seen it yet. |
| `error` | You stopped at an error you cannot get past. |
| `idle` | You are at rest and have nothing to show. It does not replace `done` or `error`. |

- Without a note, the note that was there stays. `status busy --edited FILE` makes the note the files edited last.
- `status clear` takes back what you told, and the terminal guesses the status again.
- `say TEXT` gives the sidebar this session's last lines (up to 4): the result, or the question you wait on. `say` without text shows the end of the screen again.
- What you tell stays while your program is in front in the session, and is cleared when it ends.
- When your own hooks or your program already tell the status, leave it to them.

## The other sessions in the same work tree

```sh
subline-terminal peers
subline-terminal peers --changed
subline-terminal ls --json
```

- `peers` prints the other sessions that work in this git work tree, and in other work trees of the same repository, with what each told. It prints nothing when there are none. Read it before you start to edit.
- `peers --changed` prints only the sessions that are not at rest, and only when they differ from what `peers` gave this session last. Call it before each new piece of work.
- A session shows in `peers` when it told a status. Telling yours is how the others notice you.
- When a peer edits the files you are about to edit, tell the user before you go on.
- `ls --json` has every session: `id`, `name`, `state` (`attached`, `detached`, `ended`), `exit_code`, `cwd`, `program`, `tree`, `branch`, `activity`, `status`, `tail`, `parent` (the id of the session the sidebar shows it under: the one it was started beside, or given with `--parent`).

## Run things in other sessions

Every command that starts a session prints the session's name. Use the name printed: a name that is taken gets `-1` added.

```sh
# Something the user should see: in a pane beside this session.
name=$(subline-terminal run --beside --name server -- npm run dev)

# Work in the background: no window.
name=$(subline-terminal run -d --name tests -- cargo test)
subline-terminal wait "$name" --for ended --timeout 20m
subline-terminal capture "$name" -n 50
subline-terminal kill "$name"
```

- `run --beside` leaves the keys with you. When the pane cannot be shown it says why on stderr, still prints the name and ends with 0: the session runs, and the user can open it from the sidebar.
- `wait NAME... --for STATE[,STATE...]` waits for the first of the sessions named to come to a state, prints its line and ends with 0. The line is the name, the state and the note, with tabs between them. The states are `busy`, `idle`, `waiting`, `done`, `error` and `ended`.
- `status --of NAME...` prints the same line for each session named, without waiting.
- A program that tells no status is `idle` for `wait` once it has written nothing for 3 seconds, and `busy` until then.
- A session whose program ended stays in the list (`state` is `ended`, `exit_code` in `ls --json`) until `kill NAME` removes it.
- `capture NAME -n LINES` prints the last lines of a session's text. A long line the terminal wrapped is one line, however narrow the session's pane is (`--rows` prints the screen's rows instead). It reads only as far as the scrollback, so have a worker write a long result to a file.

A shell session runs one line after another and tells how each ended:

```sh
subline-terminal new -d build
subline-terminal exec build -- 'make && make test'
subline-terminal history build
```

- `exec` types the line at the prompt, waits for the next prompt, prints that command's output only and ends with its exit code. It needs a shell with the integration (bash, PowerShell).
- `exec` does not type while a command or a full-screen program runs in the session: it ends with 1.
- `history NAME` prints each command typed: its exit code, how long it ran, the line.

`send` types into a program that is not at a shell's prompt (a REPL, another agent). It adds no newline.

```sh
subline-terminal send py $'print(6 * 7)\n' --wait
subline-terminal capture py -n 5
```

- `--wait` ends when the session's output has gone quiet. A program that draws without rest (a spinner) never goes quiet: use `wait` for it.

Give another agent its work with `--enter --mark`, and wait from the mark:

```sh
subline-terminal wait worker --for idle,waiting --timeout 1m
mark=$(subline-terminal send worker 'Summarise src/ into /tmp/worker.md, then stop.' --enter --mark)
subline-terminal wait worker --for idle,waiting,done,error,ended --since "$mark" --timeout 20m
```

- Send only to a session that is at rest: wait for `idle` or `waiting` first.
- `--enter` types the text and then Enter by itself. Text and `\r` sent at once reach an agent's input box as pasted text, and the line is not submitted.
- `--mark` prints the time just before the text is typed. `wait --since MARK` counts only a state the session came to after it, so it does not end on the `idle` or the `done` the session was at before the work, and does not miss work that finished before the wait began.
- With several workers, send to each, then wait for the first to finish and take it out of the names: `wait a b c --for done,error,ended --since "$mark"`, with the mark of the first `send`.
- `wait --next` counts from when the wait began. Use it for a session someone else gives work to.
- Read the line with `IFS=$'\t' read -r name state note`.

## Rules

- Do not type into (`send`, `exec`) or end (`kill`) a session you did not start, unless the user asks. The user and you typing into one session mixes the text.
- Read another session (`capture`, `history`) only when the work needs it.
- Give the sessions you start a name that says what they are for, and `kill` them when you are finished.
- Prefer `exec` and its exit code, or a file the program writes, to reading a screen with `capture`.
- Leave the daemon and the settings alone (`daemon restart`, the settings file) unless the user asks.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Done. |
| 1 | It failed, with one line on stderr: no such session, not in a session, no daemon. |
| 2 | The words are no command (the usage is on stderr), or the time of `wait --timeout` or `send --wait --timeout` ran out. |
| any | `exec` ends as the command it ran did. When `exec` itself fails it ends with 1 and prints nothing on stdout. |
