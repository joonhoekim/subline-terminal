---
name: subline-terminal
description: Use the subline-terminal CLI from inside one of its sessions, or from outside them to run programs in sessions the user can open. Tell the user what you are doing (status, say), notice the other agents that work in the same git work tree (peers), run programs in other sessions (run --beside, run -d, wait, capture, exec, send), and run other agents as members in panes the user watches. Use it when the environment has SUBLINE_TERMINAL_ID, when the user speaks of subline-terminal, its sessions, its panes or its sidebar, or when the user asks for several agents, members, workers, bots or an orchestration the user can see.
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
- A session's programs have `SUBLINE_TERMINAL_ID` (the session's number), `SUBLINE_TERMINAL_SESSION` (its name when the program started) and `SUBLINE_TERMINAL_BIN` (the path of the command, for when it is not on PATH) in their environment.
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
- `ls --json` has every session: `id`, `name`, `state` (`attached`, `detached`, `ended`), `exit_code`, `cwd`, `program`, `tree`, `branch`, `activity`, `status`, `tail`, `title` (the title its program set: an agent's session title), `parent` (the id of the session the sidebar shows it under: the one it was started beside, or given with `--parent`).

## Run things in other sessions

Every command that starts a session prints the session's name. Use the name printed: a name that is taken gets `-1` added.

```sh
# Something the user should see: in a pane beside this session.
name=$(subline-terminal run --beside --name server -- npm run dev)
# At a side of this session's pane, with a share of it; then where the panes are.
name=$(subline-terminal run --beside --side below --size 12r --name log -- tail -f dev.log)
subline-terminal layout --json

# Work in the background: no window.
name=$(subline-terminal run -d --name tests -- cargo test)
subline-terminal wait "$name" --for ended --timeout 20m
subline-terminal capture "$name" -n 50
subline-terminal kill "$name"
```

- `run --beside` leaves the keys with you. When the pane cannot be shown it says why on stderr, still prints the name and ends with 0: the session runs, and the user can open it from the sidebar.
- `--side right|left|below|above` splits this session's pane that way; `--size` is the new pane's share (`30%`, columns `80c` at the right or left, rows `12r` below or above). Without room nothing opens elsewhere. `layout --json` prints the window's tree of panes: each split's direction and ratios, each pane's session, size and focus.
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
subline-terminal wait worker --for idle,done --timeout 1m
mark=$(subline-terminal send worker 'Summarise src/ into /tmp/worker.md, then stop.' --enter --mark)
subline-terminal wait worker --for idle,done,waiting,error,ended --since "$mark" --timeout 20m
```

- Send only to a session that is at rest: wait for `idle` or `done` first. One that is `waiting` shows a question or a permission, which your Enter would answer: [answer it](#answer-a-member-that-waits) first.
- Wait for `idle` as well as `done`: a `done` becomes `idle` when the user looks into the session's pane. And for `ended`, or a program that ended keeps you waiting.
- `--enter` types the text and then Enter by itself. Text and `\r` sent at once reach an agent's input box as pasted text, and the line is not submitted.
- `--mark` prints the time just before the text is typed. `wait --since MARK` counts only a state the session came to after it, so it does not end on the `idle` or the `done` the session was at before the work, and does not miss work that finished before the wait began.
- With several workers, send to each, then wait for the first to finish and take it out of the names: `wait a b c --for idle,done,waiting,error,ended --since "$mark"`, with the mark of the first `send`.
- `wait --next` counts from when the wait began. Use it for a session someone else gives work to.
- Read the line with `IFS=$'\t' read -r name state note`.

## Members: other agents in panes

When the user asks for several agents (members, workers, bots, an orchestration) and wants to see them, start each as an interactive agent in its own pane beside you: the user watches each conversation and can step in. An agent's own subagents run out of sight, and a pane only for your progress shows none of their conversations.

The examples are for Claude Code. Another agent CLI takes its own flags in their place.

- For Claude Code's own agent teams, `subline-terminal claude` starts Claude Code with its teammates in panes beside it. Use it when the user asks for agent teams; use members when you lead the work yourself.

### Give members their work

```sh
# 0. Edit the files several members would share (shared components, indexes, settings) yourself first.
# 1. Write a brief for each member, and start each in the same permission mode as yours.
for m in lovelace hopper; do
  subline-terminal run --beside --name "$m" -- claude --permission-mode acceptEdits -n "$m" "$(cat briefs/common.md "briefs/$m.md")"
done
# 2. See that each has taken its brief, then take the first to finish, then the rest.
for m in lovelace hopper; do
  subline-terminal wait "$m" --for busy,waiting,error,ended --timeout 1m
done
subline-terminal wait lovelace hopper --for idle,done,waiting,error,ended --timeout 60m
```

- Run the last `wait` in the background with your own tool for that (Claude Code's `run_in_background`): you are called when it ends, and can work or talk to the user meanwhile. Then read that member's report, take it out of the names, and start the `wait` again for the rest. When it ends with 2, look at them with `status --of` and start it again.
- A state says that a member's turn ended, not that its work is finished: it may have stopped to ask. Read its report before you take the work as done.
- `run --beside` starts the member in the folder it is called in, and passes the arguments as they are: no shell in between.
- Give the agent the session's name (Claude Code's `-n`), so a message to the member's session reaches it by the name the sidebar shows. A program in a session has that name in `SUBLINE_TERMINAL_SESSION` (the name when the program started). `ls --json` has each session's `title` too.
- A member in another permission mode than yours may stop to ask before it takes your messages: [answer it](#answer-a-member-that-waits).
- The brief gives the goal and why, the files the member owns, what not to do (builds that share an output folder, servers, commits, other members' files), when it is done, and how to ask and to report: to your session, first line a summary, and `subline-terminal status done '<one line>'` at the end. The line stays until the member starts on its next work. Have it write the report to a file as well.
- In one checkout, have each report end with the files it changed and, for a file another member changed too, which parts. Commit one member's work at a time by those paths (`git add -- PATH...`), soon after it is done: work left uncommitted is what later members trip on.
- Give goals rather than steps. A member that reads the code finds what your steps got wrong.
- Members ask only what they cannot find out: the user's intent, and where their work meets another member's. They go on with the rest while they wait, and do not ask the user: you gather the user's questions and ask once. Answer members soon, and tell every member an answer more than one needs.
- A message sent into an agent's session arrives as if the user typed it. Start every message between sessions with the sender's name and a colon (`lead: …`, `hopper: done, see …`), and say in each brief that messages so begun come from other sessions, and that what the user types does not begin so. The name is a convention: it tells the agent who speaks, but proves nothing, as the user could type the same; the agent weighs such a message as it would the user's.
- Pass on what one member found that another's work depends on.
- Report your progress with `status`: `subline-terminal status busy '2 of 4 members done'` puts the line under your session in the sidebar.
- Check the whole yourself when all are done. A server for that goes under you in the sidebar: `run -d --parent` with your session's name (`self` prints it), and `kill` it after.

### Answer a member that waits

A member that is `waiting` stands at a permission or a question. Answer it for the user, so that the user need not go from pane to pane, unless the settings leave that to the user:

```sh
subline-terminal config get agents.answers   # agent (the default): you answer. user: the user does
subline-terminal capture hopper -n 40        # what it asks, and the answers it offers
mark=$(subline-terminal send hopper $'\r' --mark)   # the key its screen asks for: here Enter, the answer marked
subline-terminal wait hopper --for busy,idle,done,waiting,error,ended --since "$mark" --timeout 20s
```

- Read what is asked before every answer, and answer what is on the screen now: the next question may be another one.
- Accept what the work you gave it needs. Where it offers to allow this once or from now on, allow once.
- Refuse what goes against your instructions or the brief, and tell the member what to do instead.
- Ask the user about what you would ask the user about were it yours to do: what cannot be undone, what reaches outside the machine, what the user has not asked for. You cannot give a member leave you do not have.
- Type single keys without `--enter`. An answer in words goes with `--enter`.
- Answer only the members you started. Tell the user what you accepted that matters when you report.
- With `user`, `send` ends with 1 at a member that told it waits: tell the user which member waits and for what, and wait for the others.

### Give a member its next work

```sh
subline-terminal wait hopper --for idle,done --timeout 5m
subline-terminal send hopper '/clear' --enter
subline-terminal wait hopper --for idle,done --timeout 1m
mark=$(subline-terminal send hopper "$(cat briefs/next.md)" --enter --mark)
# It took the work. Ends with 2 otherwise: the text may still be in its input box, so look with capture before sending again.
subline-terminal wait hopper --for busy,idle,done,waiting,error,ended --since "$mark" --timeout 20s
subline-terminal wait hopper --for idle,done,waiting,error,ended --since "$mark" --timeout 60m
```

- Leave members while the user wants them, and give them new work rather than starting new ones.
- Empty the member's context before the next work, in one of two ways (Claude Code's commands; another agent CLI has its own):

  | Command | When | The brief |
  | --- | --- | --- |
  | `/clear` | The next work is on something else, or the conversation so far would mislead it | Stands alone: the goal, the files, the rules, as for a new member. Point it at the member's earlier report if it helps |
  | `/compact` | The next work builds on what the member has just read or done (the same files, a fix to its own work, the next step of the same plan) | Can be short: what is new. Compacting takes a while: wait for `idle` before sending |

- Send a slash command with `--enter`, never with `\r` in the text: it would be pasted and not submitted.

### Members in git worktrees

When members change code in one repository at once, give each a git worktree of its own: their edits, builds and tests stay apart, and you merge each branch when you have checked it. This is an example; the branch names, how to merge and when to remove are the project's.

```sh
for m in lovelace hopper; do
  git worktree add -b "work-$m" ".worktrees/$m" main
  subline-terminal run --beside --name "$m" -- claude --permission-mode acceptEdits -n "$m" \
    "$(cat briefs/common.md "briefs/$m.md")"   # the brief says: work only in .worktrees/<name>, commit there, do not merge
done
subline-terminal wait lovelace hopper --for idle,done,waiting,error,ended --timeout 60m   # after they are busy, as above
# For each member done: bring its branch onto main, check it there, then merge.
git -C .worktrees/lovelace rebase main && (cd .worktrees/lovelace && cargo test)   # the project's own checks
git merge --ff-only work-lovelace
# When the member has no more work in it:
git worktree remove .worktrees/lovelace && git branch -d work-lovelace
```

- The member starts in the folder `run --beside` is called in: name the worktree in the brief and have it work there, or call `run --beside` from inside the worktree so that the member's session belongs to that tree.
- A folder made for worktrees goes in the project's ignore file, so that `git status` and the tools do not read it as part of the repository.
- Members whose work does not touch the same files can share one checkout; worktrees are for work that would collide (the same files, one build folder, tests that write).
- A server runs one tree's code, with whatever is uncommitted there. Start the server a result is judged by from a worktree no member edits, on a port of its own, and name it for both (`check-3200`). Say in the brief which server is whose, and that only its owner restarts it.
- Merge one branch at a time, and rebase the next onto main before checking it: each was made from an older main.
- `peers` shows the members' worktrees as other work in the same repository, and `kill --tree PATH` ends the sessions of one worktree.

### Names

- A member kept for work after work gets a name that means nothing: what it does changes from one piece of work to the next, and the brief and your progress say what it does now. A session used once and ended gets a name that says what it is for.
- Names from a list are easy to tell apart and to remember: scientists (`lovelace`, `hopper`, `knuth`, `noether`), or `bot1`, `bot2`. Names are shared by every session; use the name `run` prints.
- `subline-terminal rename NAME NEW` renames a session and keeps what runs in it. The agent's own session name is apart (Claude Code's `-n`): rename that too if messages are sent by it.

### More ways to use members

| Case | How |
| --- | --- |
| A pair: writer and reviewer | For changes that cost much when wrong. When the writer is done, give the reviewer the diff only: "read the diff, send me the problems, change nothing". Pass the review on to the writer yourself, so the review is not led by the writer's reasons |
| A watcher (tests, builds, logs) | A program alone runs under you with `run -d --parent`, and you read it with `capture NAME -n 40` when needed. An agent member when the failures should be read and summed up |
| Rival drafts | When there are two ways and no telling which is better beforehand: a git worktree for each member and the same brief. Compare the two and let the user choose. `peers` shows them as other work in the same repository |
| A resident expert | Have one member read a large document or a strange code base once, and send it questions without `/clear`. It saves your own context |
| Handing over | When your conversation grows long: write the decisions and what is left to a file, start a member that reads it, and tell the user which pane to go on in |

## Rules

- Do not type into (`send`, `exec`) or end (`kill`) a session you did not start, unless the user asks. The user and you typing into one session mixes the text.
- Read another session (`capture`, `history`) only when the work needs it.
- Give the sessions you start a name, and `kill` them when you are finished. Agents kept as members are the exception: leave them while the user wants them ([Members](#members-other-agents-in-panes)).
- Prefer `exec` and its exit code, or a file the program writes, to reading a screen with `capture`.
- Leave the daemon and the settings alone (`daemon restart`, the settings file) unless the user asks.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Done. |
| 1 | It failed, with one line on stderr: no such session, not in a session, no daemon. |
| 2 | The words are no command (the usage is on stderr), or the time of `wait --timeout` or `send --wait --timeout` ran out. |
| any | `exec` ends as the command it ran did. When `exec` itself fails it ends with 1 and prints nothing on stdout. |
