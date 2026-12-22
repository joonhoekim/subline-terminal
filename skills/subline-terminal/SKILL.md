---
name: subline-terminal
description: Use subline-terminal (slt) for terminal sessions, panes, the sidebar and visible teams of agents. Use it inside a session with SUBLINE_TERMINAL_ID for status, peers and session control, or from outside to run programs in sessions the user can open. Keep assignments from a workbench in its own task system.
license: GPL-3.0-or-later
compatibility: Needs the subline-terminal command, and for most of it a program that runs inside a subline-terminal session.
---

# subline-terminal

Use the full command name for `slt`. A session outlives its window. Start with `subline-terminal self` for the session's JSON. Exit 1 outside a session means there is no current session. Use `.` for your session or `'#N'` for a numbered session. Names in the environment can go stale after a rename. If the command is off PATH, use `SUBLINE_TERMINAL_BIN` when set.

| Task | Read or run |
| --- | --- |
| Check syntax for the installed version | `subline-terminal help` or e.g. `subline-terminal help wait` |
| Lead members in terminal sessions | Read `subline-terminal skill members` before starting them |
| Find optional tools for worktrees, review, earlier conversations and web pages | `subline-terminal skill tools` |
| Leave a note for a later session | `subline-terminal help msg`. Share a fresh private board path with the intended readers. Keep prompts, transcripts and secrets out. |
| Start from a different app | [Outside a session](#outside-a-session) |

Keep existing assignments with their coordinator. For an slc task, use the brief's commands to ask, delegate and report. A terminal ID alone does not identify the workbench. Use members for independent changes, reviews or work the user wants to follow. Short searches can use built-in subagents. For desktop windows across applications, use the `subline` skill when available.

## Ownership and progress

- Before editing, check `subline-terminal peers` in the checkout. Use `peers --changed` before the next piece of work. Tell the user first if a peer is editing the same files.
- Unless asked, never `send`, `exec` or `kill` in a session you did not start. Read another session's `capture` or `history` only when needed. Leave the daemon and settings alone.
- Prefer exit codes, reports and output files. Use `subline-terminal ls --reports .` for the team across worktrees, `ls --json` for all sessions and `events` for changes. Ignore unknown fields and events.
- `subline-terminal windows` lists the open windows and what they show. Use `windows front NUMBER`, `mute NAME` and `unmute NAME` only when the user asks: they take the user's focus or silence a session and those under it.
- When `self` shows a non-null `hook_ms`, let the hooks report status. Otherwise update the sidebar on changes, using `subline-terminal status busy 'Checking tab focus'` and `subline-terminal say 'Tests passed'` for up to four lines of detail.

| Status | When |
| --- | --- |
| `busy` | Starting work. Add `--dir "$PWD"` if the checkout changed. |
| `waiting` | Blocked on an answer |
| `done` | Finished, awaiting the user's attention |
| `error` | Stopped at an error you cannot resolve |
| `idle` | At rest. Preserve an outstanding `done` or `error`. |

When a turn ends while work you started goes on, use `status done --background 'cargo build'` so that nobody takes the pause for the end.

Use `status busy --transcript PATH --resume CMD` to report a conversation and how to reopen it when a hook does not. Update `say` after a status change to keep lines from appearing faded.

When the user asks to be told away from the machine, send them `subline-terminal push --title TITLE TEXT`. It uses the user's `push.command` and leaves the machine: put no secrets, code or output in it. States are sent by themselves when the user set that up, so do not repeat them.

## Run a program

Use the returned name even if you suggested one. A collision adds a number. Keep only sessions the user wants, and report their names.

```sh
# A visible pane, keeping keyboard focus here
server=$(subline-terminal run --beside --name server -- npm run dev)

# A detached child under this session
name=$(subline-terminal run -d --parent . --name tests -- cargo test)
subline-terminal wait "$name" --for ended --exit-code --timeout 20m
subline-terminal capture "$name" -n 50
subline-terminal kill "$name"

# Reuse a shell. Each exec returns the command's exit code.
shell=$(subline-terminal new -d build)
subline-terminal exec "$shell" -- 'make && make test'
```

- A pane that cannot be shown still starts the session. Check stderr before retrying. Use `layout --arrange` once after opening several panes when arranging the team.
- Use `run -d` for results needed later. A finished session in a window can disappear before you wait. Always set a timeout. Exit 124 means the wait expired. Check `status --of NAME --why` before acting.
- For a shared build, benchmark, device or port, use e.g. `subline-terminal lock bench --timeout 20m -- cargo bench`. Check `subline-terminal locks` for holders and waiters.

## Send a follow-up

Use `send` for an interactive program. Check a `waiting` prompt with `capture` first. Enter could answer its question. Wait for a busy agent to finish before sending another assignment.

```sh
mark=$(subline-terminal send worker 'Summarise the changes.' --enter --mark)
subline-terminal wait worker --since "$mark" --timeout 20m
```

Use `--file brief.md` for long text and `--enter` for the Enter key. Check stderr for queued input before retrying. Preserve the user's draft. Use `--now` only on request.

`wait --since` excludes states before the mark. A default wait returns on any state other than busy. A silent program can be inferred idle after three seconds. Verify the result before declaring success.

## Outside a session

Use this for work the user can open or that should outlive your conversation. There is no `.`, `self`, `status` or `say`. Use an explicit parent. For a visible team, open one window and do not reopen it if the user closes it.

```sh
lead=$(subline-terminal new -d fix-login)
nohup subline-terminal attach "$lead" >/dev/null 2>&1 &
subline-terminal run --beside --of "$lead" --name fix-login-dev -- npm run dev
subline-terminal run -d --parent "$lead" --name fix-login-test -- cargo test
```

Usage errors exit 2, other CLI errors exit 1. `exec`, `lock` and `wait --exit-code` can return the program's exit code.
