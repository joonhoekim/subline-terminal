# What an agent is given

[← Design](../design.md) · [한국어](agents.ko.md)

An agent that runs in a session uses the commands every program uses ([Session status](status.md), [A program starting a session beside it](beside.md)). This document says how the agent learns them, and what is made for one agent alone.

## Answering a session that waits

When an agent that another agent started (a member) stops at a permission or a question (`waiting`), the agent that started it reads the screen and answers for the user. The work goes on without the user going from pane to pane to accept.

- The setting `agents.answers` says who answers.

  | Value | Who answers | `send` |
  | --- | --- | --- |
  | `agent` (the default) | The agent that started it | Types into a session that waits too |
  | `user` | The user | Called from another session, types nothing into a session that told `waiting`, and ends with 1 |

- What to accept is the agent's judgement, by what the skill says: it accepts what the work it gave needs, and asks about what it would itself have to ask the user (what cannot be undone, what reaches outside the machine, what the user has not asked for).
- The agent reads the value with `config get agents.answers`. It need not know the form of the settings file or the defaults.
- With `user`, `send` looks only at a status the program told. A waiting guessed from a bell may be no question, and does not stop it.
- A `send` called outside a session, or to its own session, is not stopped. `user` keeps an agent from a mistake; it is no security boundary that holds in a program of the same user.
- With the setting `agents.hold_permissions` on, a request can be answered by its number instead of reading the screen and typing keys ([Answering an agent's permission requests from elsewhere](permissions.md)). `answer` follows `agents.answers` too.
- The value is one, in the settings file. It is not overridden for each session or each session that started others (a parent): no harness needs it to differ enough to keep rules of what comes first and what is inherited.

## Text the user is typing

`send --enter` leaves alone the text the user has typed into the session and not sent (the draft). Text typed after a draft would be submitted with it as one message.

- Text pasted into the session is a draft as typed text is, also when a program pasted it (a note from the workbench, a selection sent to a session): what comes in the brackets of a paste, and what is put in the input with `Act::Paste`. Text a program types without them (`send` without `--enter`) is none, as it may type a line in pieces.
- The daemon guesses from the keys whether there is a draft. It counts the characters, starts from 0 at Enter, Ctrl+C and Ctrl+U, and takes one off at Backspace. A newline within a paste is no Enter. It forgets them when another program comes in front.
- Characters typed while the session is `waiting`, and those typed into a full-screen program, are not counted (Claude Code's are, on a full screen too). They answer a question or move the screen, and are no text to send.
- It does not know of a draft the keys do not show, such as one recalled from the history. A hot restart hands over what it knows, but not a key sequence cut in two. In a program answered by one key without Enter it may take that key for a draft.
- When there is a draft:

  | Program | What is done |
  | --- | --- |
  | Claude Code (`claude`) | Ctrl+S is typed first, which puts the draft aside. Claude Code brings it back once the next text is submitted |
  | Any other | `send` waits until the draft is gone. After 60 seconds it types nothing and ends with 3 |

- Ctrl+S is typed only when there seems to be a draft. In an empty input box it may bring out a text put aside before.
- From when the text begins to be typed until the Enter, what comes to the session from elsewhere (the user's keys, another `send`) is kept by the daemon and goes in after ([Between the daemon and the terminal](protocol.md#reading-without-attaching)).
- Into a session that told `waiting` it types without heeding the draft. What the session waits for is an answer, and the question is over the input box. When the session comes to `waiting` while `send` waits for the draft, it types nothing and ends with 1: its Enter would answer a question nobody read.
- `agents.drafts = "ignore"` and `send --enter --now` do not heed the draft.

## What send found

`send --enter` prints one line on stderr once it has typed, `NAME<tab>WORD`. A `send` that succeeds and says nothing leaves the agent that sent not knowing whether it was taken, and it sends the same text again.

| WORD | Meaning |
| --- | --- |
| `typed` | The session was at rest |
| `typed-busy` | The session was busy (its status guessed busy). The text may wait in its input and be read later |
| `waited-draft` | It typed after waiting for the text the user was typing to be gone |

- All three come from what the daemon knows already (the status, the guess of a draft). They do not say that the program took the text and acted on it.
- When the screen just before the text is typed shows the last line of the same text on the cursor's row (and the rows above it the text may have wrapped from), blanks left out, it prints one line more: a text sent before is still in the input. When the program draws something else in the text's place (a long paste folded into one line) it is not known.
- stdout has only the time of `--mark`. `mark=$(send … --mark)` works as it did.
- Without `--enter` nothing is printed. That use types text in pieces.

## Notes across sessions

A session number can belong to another program after a daemon restart. A `msg` board belongs to a job instead. Only an explicit post persists. Unlike [messages between live sessions](flow.md), notes do not pass through the daemon, produce events or type into a PTY. Reading changes nothing, so another agent can review the same evidence later.

Writers lock the board, assign increasing IDs and publish one complete JSON file per note by rename. An interrupted write is invisible. The next writer can discard the unpublished file. A key identifies one post on that board even if a different session retries it. It does not guarantee that a reader acts only once. Readers take the last published ID under a shared lock and release it before printing. The board is for small local handovers, not a transcript or a queue of commands.

## The skill

- `skills/subline-terminal/SKILL.md` in the repository is a skill in the Agent Skills format: a folder named as the skill, with a `SKILL.md` that begins with a frontmatter (`name`, `description`) and goes on in Markdown.
- An agent that reads the format keeps the `description` in its context and reads the rest when the work calls for it. The description therefore says when the skill applies: the environment has `SUBLINE_TERMINAL_ID`, the user mentions subline-terminal, its short name `slt`, sessions, panes or the sidebar, an agent outside the sessions starts programs in sessions the user can open, or the user asks for several agents (members, workers, an orchestration) the user can see.
- The skill has what the agent cannot know from the usage:
  - how it tells that it runs in a session, and what the commands do outside one;
  - the rules for an agent that calls from outside the sessions: the name of its unit of work in front of a session's name, the sessions of a unit of work gathered in one window with `--beside --of` and under one session with `--parent`, the sessions it started ended and those it left told ([Working with Orca](orca.md#the-skill));
  - which status to tell when (`waiting` when it cannot go on without the user);
  - that `peers` shows the other sessions working in the same tree, and that telling a status is what makes a session show there;
  - which command fits which work: `run --beside` for what the user should see, `run -d` for the background, `exec` for a shell's line, `send` and `wait` for a program that is not at a prompt;
  - how to keep other agents as members in panes beside it: the brief, the session's name matched to the agent's own, giving it more of its work, the convention that a message between sessions begins with its sender's name;
    - A member is started for a purpose, named after it, and ended when the purpose is met and the result checked. The name in the sidebar then says what the member does, and a member whose conversation is cleared knows no more than a new one. Work that needs what a member knows goes to that member. When the user wants members with no purpose of their own, their names are taken from [`names`](sessions.md).
    - The members work in one checkout, where each file has one owner. Heavy builds and tests run one at a time under [`lock`](locks.md). A git worktree for a member is the exception: each has a build folder of its own, so they compete for the disk, the processor and the memory, and there are branches to merge and check again.
  - how to keep the tokens members use down: the lead does small work itself, the model and the effort fit the work, a member starts without the MCP servers it will not use, and a report begins with a few lines for the lead. An agent reads its whole conversation again at every call, so what went into the lead's or a member's conversation is part of every call after it;
  - how to answer a member that waits, what to accept and what to ask the user;
  - the rules: it does not type into or end a session it did not start, and it prefers an exit code to reading a screen;
  - the exit codes.
- The skill adds no behaviour. Everything in it is a command, so an agent without the skill that reads `subline-terminal help` can do the same.
- Any agent that runs commands in a shell uses the skill. Writing it for one agent or app alone is not recommended.
  - An example written with one agent may be given. It then says which agent it is for, and that another agent takes its own in place. The cases of several agents as members are such: the flag that gives a session name, the command that compacts the conversation and the permission mode differ from agent to agent, and the lines have to be concrete to be used.
- The skill is one file as installed. How to keep other agents as members is apart, in `skills/subline-terminal/members.md`, and the skill tells the agent to read it with `subline-terminal skill members` before that work. An agent that only starts a session does not get text it will not use into its context, and the text is that of this version even where the copy installed is an earlier one.
- Other programs that go well with sessions are in `skills/subline-terminal/tools.md`, read with `subline-terminal skill tools`. They are suggestions: the agent uses one that is installed already, does not install one, and does not suggest one unless the user asks about tools.
  - It has only what ties in with the work this repository deals with (members, worktrees, other sessions, a server in a session). What changes the way an agent works is left out, and so is what runs by itself without being told of.
  - Each comes with the way to do without it.
- The skill is in English only. It is text an agent reads, as a program's text is, and not a document.

## Delivering it

- The file is embedded in the binary. The skill printed is that of the version installed, so the commands it names are the commands that binary has.
- `subline-terminal skill` prints it, `subline-terminal skill members` the text on members, and `subline-terminal skill tools` the text on programs that go well with sessions.
- `subline-terminal skill install DIR` writes `DIR/subline-terminal/SKILL.md` and prints that path. The folder has the skill's name, as the format asks.
- `skill install` without DIR writes it for each agent found on this machine, into the folder that agent reads. An agent is found by its program on PATH or by its settings folder in the home folder.

  | Agent | Folder written to |
  | --- | --- |
  | Claude Code | `~/.claude/skills` (with `CLAUDE_CONFIG_DIR`, the `skills` under it) |
  | Microsoft FreeHand | `~/.freehand/skills` |
  | Codex, Gemini CLI, GitHub Copilot, opencode | `~/.agents/skills` |

  - `~/.agents/skills` is the folder several agents share. Claude Code and FreeHand do not read it, so no one folder reaches all of them.
  - When no agent is found it says to give DIR and ends with 1. DIR is given for an agent not in the table and for a folder in a repository ([Guide](../guide.md#the-skill-for-agents)).
- `skill check` shows the copies `skill update` would replace, before it does. It says for each whether it is as in this version, prints the lines that differ and ends with 1 when any does. What the user changed in a copy shows there. For a copy behind a link it names where the link leads.
- `skill update` replaces only the copies of this skill that are already in the folders above and in those of one agent (`~/.gemini/skills`, `~/.copilot/skills`, `~/.config/opencode/skills`). It prints the paths of those it replaced, and ends with 0 when there are none to replace. A copy the user edited is first kept beside the new one as `SKILL.md.before-subline-terminal`, then `-2` and so on, and the path is printed on standard error. Whether it was edited is told by `.installed`, the text as it was installed, in the same folder. Without that file, as in copies of earlier versions, it counts as edited. A copy that is a link, or in a folder that is one, is named and left: what it leads to is kept by another tool or is a checkout. `skill install` follows the same rules, and a link in the place of the copy is an error.
- What is in `DIR/subline-terminal` decides whether it is written:

  | There is | Then |
  | --- | --- |
  | Nothing, or an empty folder | The skill is written |
  | A `SKILL.md` whose `name` is `subline-terminal` | It is replaced: it is an earlier copy of this skill |
  | A `SKILL.md` with another name, a folder without a `SKILL.md` that holds something, a file | It is left as it is, and the command ends with an error |

- The install scripts run `skill update`, so that a copy installed does not differ from the commands of the new version. They put none where there is none and name `skill install`: no file is added to the settings of an agent the user did not choose. An install does not fail for a copy it cannot write. The setup on Windows does not run it.

## In step with the commands

The skill is text about the commands, so a test reads it ([Testing](../testing.md#the-skill)).

- Every command line in it names a command the usage has, with options that command has.
- Its frontmatter keeps the format's rules: the `name` is the folder's name, in lowercase letters, digits and hyphens, the `description` is there and within 1024 characters, and there is no field the format does not have.

## What is for one agent

- `subline-terminal hook claude` tells the status from Claude Code's hook events ([Session status](status.md#claude-code-hook)). A hook runs at every event; a skill is read when the agent chooses to. So the hook tells the status more reliably than the skill, and the skill covers what no hook does.
- `subline-terminal claude` starts the teammates of Claude Code's agent teams in panes ([tmux compatibility](tmux.md)).
