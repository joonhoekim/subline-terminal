# Working with Orca

[← Design](../design.md) · [한국어](orca.ko.md)

[Orca](https://github.com/stablyai/orca) is a desktop app that keeps a workspace for each git worktree and starts and supervises agents in it. This document says which of subline-terminal and Orca does what when both are used on one machine, what works now and what does not, and what could change.

"Now" in this document is the behaviour checked with subline-terminal 0.2.0-dev and Orca 1.4.300. The [proposals](#proposals) and the [open questions](#open-questions) are not decided.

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

## An Orca agent starts sessions (now)

An Orca agent runs outside a session: its environment has no `SUBLINE_TERMINAL_ID`. It starts and drives sessions with the commands that work outside a session.

### The commands outside a session

| Work | Do not work |
| --- | --- |
| `run -d`, `new -d`, `ls --json`, `status --of`, `wait`, `capture`, `history`, `send`, `exec`, `kill`, `peers` (finds by the tree of the folder it is called in), `attach NAME` (where a window can be opened) | `self`, `status`, `say` (end with 1). `run --beside` makes the session but does not show it. No [message](flow.md) marks (there is no sending session) |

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
- Parent: a session started outside a session has no parent (it is at the top of the sidebar). No command sets a parent from outside a session ([Proposals](#proposals)).

#### Names

- A name is unique across all the daemon's sessions. When two workspaces start `dev`, the second becomes `dev-1`.
- So an Orca agent puts the workspace's name in front: `slt-orca-design-dev`. The sidebar then reads which workspace it belongs to.
- Use the name the command printed (`-1` is added when it is taken).

### Cleaning up

- The agent that started a session ends it (the skill's rule). A session stays when the agent ends or when Orca's worker closes. That is also why a session is used.
- When Orca removes a workspace (`worktree rm`, the cleanup rules), that worktree's sessions run on in a folder that is gone. Orca does not know the sessions.
- A session the user is to keep (a shell handed over, a dev server in use) is not ended by the agent. The agent tells the user what it started and what it left.

### Opening a window

- An agent does not open a window. The session is in the sidebar, and the user opens it. A window that opens covers what the user was looking at.
- `attach NAME` works only where a window can be opened (`WAYLAND_DISPLAY` on Wayland, the login session on macOS). An agent the Orca app started inherits that environment; an agent of an `orca serve` started over ssh does not.
- `run --beside` and `attach --beside` show beside the session they are called in. Outside a session there is no beside, so nothing shows.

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

- A session starts with the environment of the connection that made it ([Sessions and the daemon](sessions.md#environment-and-shell)). A session an Orca agent starts gets that agent's Orca variables as they are: `ORCA_TERMINAL_HANDLE`, `ORCA_AGENT_SESSION_ID`, `ORCA_AGENT_SESSION_SPAWN_TOKEN`, `ORCA_STRUCTURED_SESSION` and others (checked).
- These variables say which Orca agent a process belongs to. Another agent or an `orca` command started in the session may take itself for the agent that started the session. What Orca does with these variables is not checked.
- The variables Claude Code sets for its children are already left out for the same reason (`proto::env::RUN_VARS`, [tmux compatibility](tmux.md#what-a-new-session-is-not-given)). Orca's are not ([Open questions](#whether-to-leave-out-orcas-variables)).

## Seeing Orca from subline-terminal

- There is nothing now. The sidebar shows sessions only.
- subline-terminal depends on no particular program ([Principle](../design.md#principles) 6). No code has the sidebar read Orca directly.
- Within that principle, a session can read Orca and tell it as its own status. This changes no code.

  ```sh
  # A loop in the session "orca". It tells Orca's state as this session's status and last lines.
  while :; do
    # orca agent list --json → count the agents that wait for the user (blocked, waiting)
    # if any: subline-terminal status waiting '2 agents wait'
    #         subline-terminal say $'slt-orca-design: claude waits\nrift-grid: codex waits'
    # else if any works: status busy, else: status idle
    sleep 5
  done
  ```

  | Orca agent states | Session status |
  | --- | --- |
  | Any `blocked` or `waiting` | `waiting` |
  | Any `working` | `busy` |
  | Only `done` | `done` |
  | None | `idle` |

- The one `orca` row in the sidebar sums up all of Orca, and its badges and notifications come as any session's do. Opening the row shows the loop's output (one line for each workspace).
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

- The skill (`skills/subline-terminal/SKILL.md`) is written for an agent inside a session. Outside a session is one item of "Is this a session".
- What to change for an agent that calls from outside a session:
  - The description gets the use outside a session: starting programs, from outside a session, in sessions the user can open.
  - A section "Outside a session": the commands that work and those that do not ([the table above](#the-commands-outside-a-session)), where the user sees the sessions (the sidebar), that it opens no window, that names start with the name of the unit of work, that it tells which sessions it left.
  - A wrong line: "Outside a session … `peers` prints nothing" differs from the behaviour now. `peers` finds by the tree of the folder it is called in.
- The skill names no agent and no app ([What an agent is given](agents.md#the-skill)). Orca's name and Orca's rules (the workspace's name, `orca` commands) do not go in the skill. They go in the instructions the user gives Orca's agents (a global `CLAUDE.md` and the like) or in an Orca plugin.

## Proposals

### On subline-terminal's side

| What | Size | Priority | Content |
| --- | --- | --- | --- |
| The skill's section outside a session | Small | 1 | That of [The skill](#the-skill). The skill's test checks the command lines |
| Not passing Orca's agent variables to sessions | Small | 1 | Add Orca's agent identity variables to `RUN_VARS`, or take them from a setting ([Open questions](#whether-to-leave-out-orcas-variables)) |
| A parent from outside a session: `run -d --parent NAME`, `new -d --parent NAME` | Small | 2 | `Act::SetParent` exists, so the protocol does not change. Used to keep one top session for each workspace and gather the rest under it |
| Beside from outside a session: `run --beside --of NAME`, `attach --beside --of NAME` | Small | 3 | `Act::ShowBeside { of }` exists, so the CLI only turns the name into a number. An Orca agent shows a dev server beside the user's session |
| Cleaning up a tree's sessions: `kill --tree PATH` or `ls --tree PATH` | Small | 3 | Ends a worktree's sessions when the workspace is removed. Now `ls --json` must be filtered with a JSON parser |
| An example of an Orca summary session: `examples/orca/` | Small | 2 | [The loop above](#seeing-orca-from-subline-terminal) in bash. No code of subline-terminal changes |

### On Orca's side

| What | How | Priority |
| --- | --- | --- |
| A workspace's sessions in Orca's sidebar | An Orca plugin (trusted worker) reads `subline-terminal ls --json`, shows the sessions whose `tree` is the workspace's path, and opens one with `orca terminal create --command "subline-terminal attach --here NAME"` | 2 |
| Ending a workspace's sessions when it is removed | A hook of the same plugin, or the repo's archive hook (`orca.yaml`), ends the tree's sessions. Whether a plugin receives an event when a workspace is removed is not checked | 3 |

What Orca does not have:

- A way for a program outside Orca to attach to an Orca terminal's stream. `terminal read` reads a given range.
- A way for another program to own an Orca terminal's PTY (subline-terminal as what Orca terminals run on). Running `attach --here` in an Orca terminal stands in for it now.
- A way to send Orca mail to an agent outside Orca.

## Open questions

What is decided moves to this document and to [Open questions](../open-questions.md) and the [Roadmap](../roadmap.md).

### Whether to leave out Orca's variables

- **Now**: a session gets the Orca variables of the connection that made it.
- **Options**: (a) leave out Orca's agent identity variables (`ORCA_TERMINAL_HANDLE`, `ORCA_AGENT_SESSION_ID`, `ORCA_AGENT_SESSION_SPAWN_TOKEN`, `ORCA_STRUCTURED_SESSION`) in the code, as `RUN_VARS` does. (b) take the variables to leave out from a setting. (c) keep them.
- **Recommended**: (a). The reason is that of `RUN_VARS` (variables a program sets for its children about its own run), and Orca's setting variables (`ORCA_CLI_COMMAND` and the like) stay. Check first what Orca does with these variables.

### Whether to group a workspace's sessions in the sidebar

- **Now**: sessions started outside a session are scattered at the top. Grouping by git worktree is in [What it does not do](../design.md#what-it-does-not-do).
- **Options**: (a) only the workspace's name in front of the name. (b) add `--parent`, and the agent keeps a top session for each workspace (a shell in that worktree) and starts the rest under it. (c) the sidebar groups by `tree`.
- **Recommended**: start with (a), and (b) if the scattering gets in the way. (c) changes what is not done.

### Whether an Orca agent opens windows

- **Now**: the skill has no rule. `attach NAME` opens a window where the environment allows.
- **Options**: (a) it does not: the session stays in the sidebar and its name is told. (b) `attach NAME` only when the user asks to see it. (c) beside the session the user looks at, with `run --beside --of NAME` (proposed).
- **Recommended**: (a) as the rule, and (b) when the user asks.

### Who cleans up

- **Now**: the agent that started a session `kill`s it. Sessions stay when the workspace is removed.
- **Options**: (a) the agent's rule only. (b) Orca's side (a plugin or an archive hook) ends the tree's sessions when it removes a workspace. (c) the daemon tells of sessions whose folder is gone.
- **Recommended**: (a) and (b). (b) also ends shells handed to the user, so decide together a mark for the sessions to keep (a naming rule or the like).

### Whether to keep an Orca summary in subline-terminal

- **Now**: none.
- **Options**: (a) the user runs the loop of `examples/orca/` in a session. (b) none: Orca's state is seen in Orca.
- **Recommended**: (a). No code, and the sidebar shows the agents waiting for the user without opening Orca.

### Where an Orca plugin goes

- **Now**: none.
- **Options**: (a) in this repository's `examples/` or `integrations/`. (b) in a repository of its own.
- **Recommended**: (b). It follows Orca's plugin API and has nothing to do with this repository's tests (Rust, CI).
