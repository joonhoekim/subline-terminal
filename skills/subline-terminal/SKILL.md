---
name: subline-terminal
description: Use this skill when the user says subline-terminal (slt) or just slt. Use the subline-terminal CLI from inside one of its sessions, or from outside them to run programs in sessions the user can open. Tell the user what you are doing (status, say), notice the other agents that work in the same git work tree (peers), run programs in other sessions (run --beside, run -d, wait, capture, exec, send), and run other agents as members in panes the user watches. Use it when the environment has SUBLINE_TERMINAL_ID, when the user speaks of subline-terminal, its sessions, its panes or its sidebar, or when the user asks for several agents, members, workers, bots or an orchestration the user can see.
license: GPL-3.0-or-later
compatibility: Needs the subline-terminal command, and for most of it a program that runs inside a subline-terminal session.
---

# subline-terminal

When the user says `slt`, they mean `subline-terminal`. Use the full command name in the shell.

subline-terminal is a terminal whose sessions outlive its windows. A session is a program and its terminal, kept by a daemon. The user sees sessions in windows and panes, and in a sidebar that shows each one's status and last lines.

- `subline-terminal help` lists every command, `subline-terminal help wait` one command's options. This page has what the help does not: when and how to use them.
- **Before you start or lead other agents as members, read `subline-terminal skill members`.**
- `subline-terminal skill tools` has programs, none of them needed, for worktrees, a diff the user reviews, earlier conversations and checking a page.

`subline-terminal self` prints your session as JSON, and ends with 1 outside a session ([Outside a session](#outside-a-session)). Where a command takes a NAME, `.` is your own session and `#N` the session numbered N. Prefer them to `SUBLINE_TERMINAL_SESSION`, which goes stale after a rename. `SUBLINE_TERMINAL_BIN` is the command's path, for when it is not on PATH.

## Rules

- Do not type into (`send`, `exec`) or end (`kill`) a session you did not start, unless the user asks.
- Read another session (`capture`, `history`) only when the work needs it.
- Name the sessions you start, and `kill` them when you are finished, but for those the user wants kept.
- Prefer an exit code, or a file the program writes, to reading a screen.
- Leave the daemon and the settings file alone unless the user asks.

## Tell the user what you are doing

In Codex and Microsoft FreeHand, use the same status commands below. The sidebar shows what you tell. Tell it when it changes, not at every step. When your hooks tell it already (`self` has a `hook_ms` that is not `null`), leave it to them; `subline-terminal hook claude --check` says which Claude Code hooks are missing.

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

- `say TEXT` sets this session's last lines in the sidebar (up to 4). Lines said before the status last changed are drawn faint: `say` again when they should be current.
- When you work in another folder than the session's (a worktree), tell it: `status busy --dir "$PWD"`. `peers`, the sidebar's branch and `kill --tree` then go by it.
- Without a Claude Code hook, `status busy --transcript PATH --resume CMD` tells the conversation you run and the command that opens it again.

## A handover that survives the session

For a live prompt use `send`, for current progress `status` or `say`. For short notes that another agent may need after you leave, use `subline-terminal help msg`. Share one fresh private board path per job, not individual report paths. No daemon or waiting reader is needed. Do not copy transcripts, secrets or private goal data into it.

## The other sessions in the same work tree

`subline-terminal peers` prints the other sessions at work in this git repository, with what each told. Read it before you start to edit, and `peers --changed` before each new piece of work. When a peer edits the files you are about to edit, tell the user first.

Use `subline-terminal ls --reports .` to check your session and its descendants across worktrees. The JSON array has status and explicit `say` lines, not the screen. Outside a session use a name or quoted `'#N'` instead of `.`.

`ls --json` has every session and its fields; `events` prints each change as a JSON line, without polling. Ignore fields and events you do not know.

## Run things in other sessions

Every command that starts a session prints its name. Use the name printed: a name that is taken gets a number.

```sh
# For the user to see: a pane beside this session. The keys stay with you.
name=$(subline-terminal run --beside --name server -- npm run dev)

# In the background: wait for its end, read it, remove it. --parent NAME lists it under a session.
name=$(subline-terminal run -d --name tests -- cargo test)
subline-terminal wait "$name" --for ended --exit-code --timeout 20m   # ends as the tests did
subline-terminal capture "$name" -n 50
subline-terminal kill "$name"

# A shell: one line after another, each with its output and its exit code.
subline-terminal new -d build
subline-terminal exec build -- 'make && make test'
```

- When `run --beside` cannot show the pane, it says why on stderr and ends with 0: the session runs, and the user opens it from the sidebar.
- After starting several panes, run `layout --arrange` once.
- A session whose program ended may leave the list at once (a shell, or an exit code of 0, in a window). For a result you read later use `run -d`, or begin the `wait` before it ends.

### Wait

`wait NAME...` waits until the first of them is no longer `busy` and prints its name, state and note. `help wait` has the options.

- Always give `--timeout`: without it a wait may never end. It ends with 124.
- A program that tells no status is `idle` once it has written nothing for 3 seconds.
- When a wait does not end, `status --of NAME --why --since "$mark"` says how the state is judged.

### Type into a program

`send` types into a program that is not at a shell's prompt (a REPL, another agent), as it is, with no newline.

```sh
mark=$(subline-terminal send worker 'Summarise src/ into /tmp/worker.md.' --enter --mark)
subline-terminal wait worker --since "$mark" --timeout 20m
```

- Give an agent its text with `--enter`, which types Enter after it. A `\r` in the text would be pasted. A long text, or one with quotes: `--file brief.md`.
- Do not send again because a send may not have gone. stderr says whether it was typed, or waits in the input of a busy program.
- `--mark` prints the time before the text is typed, and `wait --since` counts only states after it.
- Send work whose end you wait for only to a session at rest. A busy agent reads it at a later step, and `wait --since` may take the end of the earlier work for yours. At one that is `waiting`, your Enter would answer what it asks: read it first with `capture`.
- Text the user is typing there is kept. Do not use `--now` unless the user asks.

### Share what only one may use

For what only one session may use at a time (builds, benchmarks, a device, a port), wrap the command in a lock:

```sh
subline-terminal lock bench --timeout 20m -- cargo bench   # waits its turn, runs, lets go
subline-terminal locks                                     # who holds each lock and who waits
```

The lock is let go when the command or its session ends. Look at `locks` before you suspect a hang.

## Outside a session

An agent that runs in another terminal or app uses sessions for what should outlive it or what the user should be able to open: a dev server, a long build, a shell handed over. All of the above works except `self`, `status` and `say`, and `run --beside` without `--of NAME`.

Put the name of your unit of work in front of each session's name, and gather them in one window and under one session of the sidebar:

```sh
subline-terminal new -d fix-login                                                # a shell in the work tree
nohup subline-terminal attach fix-login >/dev/null 2>&1 &                        # a window, when none shows it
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
