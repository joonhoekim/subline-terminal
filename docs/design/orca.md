# Working with Orca

[← Design](../design.md) · [한국어](orca.ko.md)

[Orca](https://github.com/stablyai/orca) is a desktop app that keeps a workspace for each git worktree and starts and supervises agents in it. This document says which of subline-terminal and Orca does what when both are used on one machine, the rules an Orca agent follows with sessions, and how Orca is seen from subline-terminal.

Orca's behaviour is as checked with Orca 1.4.300.

## Orca's concepts

Only what touches subline-terminal.

| Orca's word | What | Nearest in subline-terminal |
| --- | --- | --- |
| Project, repo | A git repository or folder registered in Orca | None |
| Workspace (worktree) | One git worktree of a repo and its metadata (name, comment, status, PR, issue, parent workspace). The unit of one piece of work | A session's `tree` (the git work tree found from the session's folder) |
| Terminal | An xterm tab or pane in Orca's window. Orca owns the PTY and names it with a `terminal_…` handle | A session |
| Agent | Claude Code, Codex and the like, running in a workspace. Either a chat (a conversation Orca draws) or a terminal (a CLI in a terminal). Named by an `orca_session_id` | The session an agent runs in |
| Agent state | `working`, `blocked`, `waiting`, `done`, which Orca knows from the hooks it sets in the agent | Told status (`busy`, `waiting`, `done` …) |
| Orchestration | A coordinator agent dispatches tasks to worker agents and exchanges Orca mail with them (`orchestration send`, `ask`, `worker_done`). A worker runs in its own workspace or a new worktree | The harness (`run --beside`, `send --mark`, `wait --since`) |
| `orca serve` | An Orca runtime without a window. The Orca app on another machine pairs with it (`environment add`) and works with that machine's workspaces and agents | None (the daemon takes only the same user's local socket) |
| Plugins | Panels in Orca's sidebar, commands, hooks. A trusted worker receives workspace and agent events in Node code | None |

- `orca terminal read` reads a given range of output, or the screen now, once. It is not attached to the PTY's stream. So there is no way to keep showing an Orca terminal outside Orca.
- Orca teaches agents to exchange mail, not to type into each other's terminals (`orca skills get orca-cli`).

## Roles

| | Orca | subline-terminal |
| --- | --- | --- |
| When it is used | To start, split, supervise and clean up work. Not an app kept open all the time | Whenever a shell or a program is used. A window that opens at once |
| What it takes care of | Workspaces (making and removing worktrees, PRs, issues), starting agents and their state, supervising workers and their mail, workspaces on remote machines | Sessions (PTYs that outlive windows), status in the sidebar, panes, hot restart, sessions other tools start |
| What it does not do | A light terminal. Sessions that live on when the window closes | Grouping by worktree, showing PRs ([Design](../design.md#what-it-does-not-do)). Attaching from another machine |

- Neither replaces the other. Orca does not replace subline-terminal any more than it replaces ghostty or alacritty.
- subline-terminal is used three ways: as the window the user works in, as the terminal in which other tools (Orca among them) start sessions, and as a harness of its own. The harness (`examples/harness/`, [A program starting a session beside it](beside.md), [Messages between sessions](flow.md), [`subline-terminal claude`](tmux.md)) is not cut back because Orca is there.

### What overlaps and which side decides

| Overlap | Decides | Why |
| --- | --- | --- |
| The unit of work (which worktree, what work) | Orca | Orca makes and removes the worktrees. subline-terminal only reads `tree` from a session's folder |
| Where a session lives | subline-terminal | What must live on when the window and Orca are closed (a dev server, a shell handed to the user) is kept by the daemon |
| An agent's status | The side the agent runs in | An agent in an Orca terminal is told by Orca's hooks, an agent in a session by `hook claude` and `status`. One agent is not told by both |
| How an agent is given work | The side that started it | An agent Orca started gets Orca mail, an agent started in a session gets `send` and `wait` |
| Claude Code's agent teams | The side the leader runs in | `orca claude-teams` in an Orca terminal, `subline-terminal claude` in a session |

## An Orca agent starts sessions

An Orca agent runs outside a session: its environment has no `SUBLINE_TERMINAL_ID`. It starts and drives sessions with the commands that work outside a session.

### The commands outside a session

| Work | Do not work |
| --- | --- |
| `run -d`, `new -d`, `ls --json`, `status --of`, `wait`, `capture`, `history`, `send`, `exec`, `kill`, `peers` (finds by the tree of the folder it is called in), `attach NAME` (where a window can be opened), `--parent NAME`, `--beside --of NAME` | `self`, `status`, `say` (end with 1). `run --beside` without `--of` makes the session but does not show it. No [message](flow.md) marks (there is no sending session) |

For each use:

| Use | Command |
| --- | --- |
| A dev server | `run -d --name WS-dev -- npm run dev`. It runs on when the agent ends and when Orca is closed |
| A build, tests | `run -d --name WS-test -- cargo test`, then `wait --for ended` and `capture`. This can run in an Orca terminal too; in a session the user opens it from the sidebar |
| Handing over an interactive shell | `new -d WS-shell`, prepared with `exec WS-shell -- '…'`, and its name told to the user. The user opens it from the sidebar |
| A line in a shell and its exit code | `exec` |

`WS` is the Orca workspace's name ([Names](#names)).

### Tying sessions to an Orca workspace

- The tie is the session's folder. A session of `run -d` and `new -d` starts in the folder the command was typed in, and an Orca agent's folder is its workspace's worktree. So `tree` in `ls --json` is Orca's `worktree.path`. Which workspace a session belongs to is known without a naming rule.
- `peers` finds by the tree of the folder it is called in, outside a session too. An Orca agent sees with `peers` the agents in sessions that work in the same worktree (a Claude Code the user started in subline-terminal, say).
- The other way, an agent in a session does not see agents in Orca terminals with `peers`. They are not sessions.
- In the sidebar a workspace's sessions are grouped by their names and their parent. The workspace's name goes in front of theirs ([Names](#names)), and the rest are put under the workspace's first session (`run -d --parent WS`, `run --beside --of WS`). A session started outside a session without a parent is at the top of the sidebar. The sidebar does not group by `tree`: grouping git worktrees is among [what it does not do](../design.md#what-it-does-not-do).

#### Names

- A name is unique across all the daemon's sessions. When two workspaces start `dev`, the second becomes `dev-1`.
- So an Orca agent puts the workspace's name in front: `slt-orca-design-dev`. The sidebar then reads which workspace it belongs to.
- Use the name the command printed (`-1` is added when it is taken).

### Cleaning up

- The agent that started a session ends it (the skill's rule). A session stays when the agent ends or when Orca's worker closes. That is also why a session is used.
- A session the user is to keep (a shell handed over, a dev server in use) is not ended by the agent. The agent tells the user the names of the sessions it left.
- Orca does not know the sessions. When Orca removes a workspace (`worktree rm`, the cleanup rules), the sessions left run on in a folder that is gone.
- Orca's archive script ends them. An archive script is a shell command in the repository's `orca.yaml` (`scripts.archive`) or in Orca's settings for the repository, which Orca runs in the worktree before it removes the workspace. [`examples/orca/archive.sh`](../../examples/orca/README.md) is that script: with `kill --tree` it ends every session whose `tree` in `ls --json` is that worktree.
- The sessions the user kept are ended too. How to tell the sessions to keep is not decided ([Open questions](../open-questions.md#which-sessions-the-orca-archive-script-keeps)).
- The archive script always ends with 0. Orca does not remove a workspace whose archive script failed.

### Opening a window

- The sessions the user is to see (a dev server, tests, a shell to hand over) are gathered as panes in one window for each workspace. A window for each session would cover what the user was looking at, and scatter.

  | Step | Command |
  | --- | --- |
  | The workspace's first session | `new -d WS` (a shell in that worktree). When it is there, it is used |
  | A window when there is none | When `state` of `WS` in `ls --json` is not `attached`, `attach WS`. The command does not end until the window closes, so it is started in the background (`nohup subline-terminal attach WS >/dev/null 2>&1 &`) |
  | A session to see | `run --beside --of WS --name WS-dev -- npm run dev`: as a pane in the window that shows `WS` |
  | A session not to see | `run -d --parent WS --name WS-test -- cargo test`: under `WS` in the sidebar |

- One window is opened for each workspace. When the user closed it, it is not opened again until the user asks to see it.
- When `--beside --of` cannot show the session (no window, no room), the session stays in the sidebar. The agent tells its name.
- `attach NAME` works only where a window can be opened (`WAYLAND_DISPLAY` on Wayland, the login session on macOS). An agent the Orca app started inherits that environment; an agent of an `orca serve` started over ssh does not.
- On macOS, when the app runs, `attach NAME` hands the window to the app and ends at once. On Linux the process is the window.

### Remote: `orca serve` on Linux

- When the Orca app on macOS pairs with `orca serve` on the Linux desktop, the workspaces and agents run on Linux. The `subline-terminal` an agent calls reaches the Linux daemon. Sessions live on the same machine as the agent.
- At the Linux desktop the sessions are in subline-terminal's sidebar.
- On macOS there are two ways to see such a session. Both run `attach --here` on Linux and leave the link between the machines to something else.

  | Way | Command |
  | --- | --- |
  | Orca's remote terminal | `orca terminal create --environment LINUX --command "subline-terminal attach --here NAME"` |
  | ssh | `ssh -t LINUX subline-terminal attach --here NAME` |

- The decision that subline-terminal has no attaching from another machine ([Design](../design.md#what-it-does-not-do)) stands. Orca or ssh links the machines.
- When `orca serve` was started outside the graphical session (ssh, a systemd user service), its agents cannot open a window on Linux. Not checked.

### Orca's environment in a session

- A session starts with the environment of the connection that made it ([Sessions and the daemon](sessions.md#environment-and-shell)). The connection an Orca agent starts a session on has the variables Orca set for that agent.
- Of those, the variables that say which Orca agent, pane and workspace a process belongs to, and that agent's tokens, are not given to the session. Given, they would do this:
  - An `orca` command in the session sends and takes Orca mail as that agent (`ORCA_AGENT_SESSION_ID`, `ORCA_TERMINAL_HANDLE`). It can empty that agent's mailbox.
  - A Claude Code in the session tells its status as that Orca pane's. The hooks Orca installs for every Claude Code tell it when `ORCA_AGENT_HOOK_PORT`, `ORCA_AGENT_HOOK_TOKEN` and `ORCA_PANE_KEY` are there. Two sides would tell one agent's status.
- The variables left out come from the "inherited identity" list Orca 1.4.300 removes from its own environment when it starts. They are in `proto::env::RUN_VARS` and `RUN_VAR_PREFIXES` by name (`ORCA_AGENT_SESSION_ID` and the like) and by prefix (`ORCA_AGENT_HOOK_`, `ORCA_AGENT_TEAMS_`, `ORCA_ORCHESTRATION_COMPATIBILITY_`), beside the variables Claude Code sets for its children ([tmux compatibility](tmux.md#what-a-new-session-is-not-given)). The list may change with Orca's version.
- Orca's settings are given: `ORCA_CLI_COMMAND`, `ORCA_USER_DATA_PATH`, `ORCA_CLI_BIN_DIR`, the Orca a command reaches (`ORCA_ENVIRONMENT`, `ORCA_PAIRING_CODE`).
- `ORCA_STRUCTURED_SESSION` is given too. It is a mark that names no agent, and when there are no identity variables it stops an `orca` command from guessing an Orca pane of the worktree from the folder and sending and taking mail as that pane. A program in a session that an Orca worker started cannot pass for an Orca pane of the same worktree.

## Seeing Orca from subline-terminal

- There is nothing now. The sidebar shows sessions only.
- subline-terminal depends on no particular program ([Principle](../design.md#principles) 6). No code has the sidebar read Orca directly.
- Within that principle, a session can read Orca and tell it as its own status. This changes no code. [`examples/orca/summary.sh`](../../examples/orca/README.md) is that loop. The user starts it in a session.
- Every 5 seconds the loop reads `orca agent list --json`, and when it changed tells this session's status and last lines (a line for each agent that waits or works).

  | Orca agent states | Session status |
  | --- | --- |
  | Any `blocked` or `waiting` | `waiting` |
  | Any `working` | `busy` |
  | Only `done` | `done` |
  | None, or Orca does not answer | `idle` |

- The one `orca` row in the sidebar sums up all of Orca, and its badges and notifications come as any session's do. An agent that waits for the user is known without opening Orca. Opening the row shows every agent, one line each.
- A session for each agent, showing its screen with `orca terminal read --screen`, would also work. But the read is not a stream, so the screen lags, and there are as many sessions as Orca agents. Not done.

## When the harness and orchestration are both there

- One piece of work has one orchestrator and one way. A worker an Orca coordinator dispatched is driven with Orca mail, a member a session's orchestrator started with `send` and `wait`. One agent is not driven both ways.
- Nesting works.

  | Outer | Inner | Works |
  | --- | --- | --- |
  | Orca coordinator | Orca worker | Orca's own |
  | Orca worker | Sessions (`run -d`, `wait`, `send`, `capture`) | Yes. A harness outside a session, so no panes and no message marks. The user sees the members in the sidebar |
  | A session's orchestrator | The session's members | The harness. Panes, message marks, the sidebar's tree |
  | An agent in a session | An agent in an Orca workspace (`orca worktree create --agent --prompt`) | Handing over only. Orca mail goes only to Orca terminals and chats, so the agent in the session does not get the result by mail. The result is seen in the PR or in Orca |

- When an Orca terminal shows a session with `subline-terminal attach --here NAME`, what Orca's `terminal send` types into that terminal goes to the session. A session is driven with `subline-terminal`'s commands: then the message marks and the rules of `send --enter` hold.

## The skill

- The skill (`skills/subline-terminal/SKILL.md`) has a section for an agent that calls from outside a session ("Outside a session"): the commands that work and those that do not ([the table above](#the-commands-outside-a-session)), that `peers` finds by the tree of the folder it is called in, that names start with the name of the unit of work, that it gathers a unit of work in one window with `--beside --of` and under one session with `--parent`, that it ends the sessions it started and tells which it left.
- The description tells the use outside a session too: starting programs, from outside a session, in sessions the user can open.
- The skill names no agent and no app ([What an agent is given](agents.md#the-skill)). So it says "unit of work", and Orca's name and Orca's rules (the workspace's name, `orca` commands) do not go in it. They go in the instructions the user gives Orca's agents (a global `CLAUDE.md` and the like) or in an Orca plugin.

## On Orca's side

- Showing a workspace's sessions in Orca's sidebar is an Orca plugin's work. The plugin goes in a repository of its own, not this one: it changes with Orca's plugin API, and has nothing to do with this repository's tests (Rust, CI). What is to be done is in the [Roadmap](../roadmap.md).
- What Orca does not have:
  - A way for a program outside Orca to follow an Orca terminal's stream. `terminal read` reads a range.
  - A way for another program to own an Orca terminal's PTY (subline-terminal as what is under an Orca terminal). Running `attach --here` in an Orca terminal takes its place now.
  - A way to send Orca mail to an agent outside Orca.
