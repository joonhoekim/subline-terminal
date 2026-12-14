# Proposals

[← Roadmap](roadmap.md) · [한국어](proposals.ko.md)

This collects the proposals not yet decided on, from use in other repositories and from comparing other tools (Orca, herdr). What is taken up moves to the [roadmap](roadmap.md) or a topic's document and leaves this list. Each item's "Now" line is the current behaviour.

| # | Proposal | From | Gain | Size (guess) |
|---|---|---|---|---|
| 1 | An agent names its own session without its name | met | large | small |
| 2 | An agent tells the folder and branch it works in | met | large | medium |
| 3 | Knowing that a `send` was taken | met | large | medium |
| 4 | `wait` tells the exit code | reproduced | medium | small |
| 5 | Old status and notes shown as old | met | medium | small |
| 6 | Why a status is judged so, and telling that the hook is missing | met, comparison | medium | medium |
| 7 | One exit code for usage errors | reproduced | small | small |
| 8 | `send` takes its text from a file or stdin | reproduced | small | small |
| 9 | Locks on shared resources made visible | met | medium | medium |
| 10 | The agent conversations a session ran, and the command that opens them again | met, comparison | large | medium |
| 11 | Events for programs outside | comparison | large | medium |
| 12 | Rules and a schema for the JSON programs outside rely on | comparison | medium | medium |
| 13 | `agents.answers` for each session | comparison | medium | medium |
| 14 | Kinds of harness examples | comparison | small | small |
| 15 | How a member returns partial results | comparison | small | small |

**First: 1, 2, 10, 11.** 1 is a small change. 2 and 10 need a decision on what a session keeps. 11 is of use at once when debugging a harness.

## What a change keeps

These are where this terminal differs from other tools. A new feature that weakens one is looked at again.

- `--since MARK` compares times instead of subscribing to changes of state. A member that finished fast is not missed, and an earlier task's `done` is not read as this one's. The command carries MARK, so the daemon keeps nothing for it.
- A told status goes when the process group that told it leaves the front. A teller that dies leaves no status behind.
- `wait` by default ends at every state but busy, and `--all` ends at once when one waits or fails. Waiting for a member stopped at a permission question does not hang.
- `send --enter` sends the text and Enter apart, keeps the text the user was typing, and holds what comes while they type. The user and agents share one PTY.
- `run --beside` does not take the focus, and zooming does not change columns and rows. The view changes freely; the session's real state is not touched.
- The skill adds no behaviour. The skill is in the binary, and a test checks that its commands match the real ones.
- What went well in use: `send --enter` set a `/goal` in an agent's own session, and long Korean text arrived intact. Sending `/clear` and then one line pointing at a brief file gave five members new work, and `send --mark` with `wait --since` confirmed they took it. A `wait NAME... --timeout` left in the background took the members one by one as each finished. `send` to an ended session gives 1 with the reason, and `run -d` prints the name, which makes cleaning up easy.

## 1. An agent names its own session without its name

- **Met**: the session was named `manager`, but `SUBLINE_TERMINAL_SESSION` held its first name, `5`. `capture 5` gave `no session 5`. The number that never changes, `SUBLINE_TERMINAL_ID=52`, is not taken either (`no session 52`). The name had to be read out of `self`'s JSON.
- **Risk**: names may be digits (sessions named `1` and `2` existed). If another session takes the old name, **an agent types into or kills someone else's session.** Ended sessions like `1` and `2` from other folders stay long in `ls`, which adds to the risk.
- **Proposal**: in a NAME, `.` is the session the command runs in and `#52` a number. A bare `52` stays a name. Inside, sessions can already be named by number (`Target::Id`).
- **Done when**: after a rename, `capture .` and `capture "#$SUBLINE_TERMINAL_ID"` work, and the skill uses them.
- **Now**: the CLI only makes `Target::Name` (`cli/mod.rs`).

## 2. An agent tells the folder and branch it works in

- **Met**: the manager worked in `.claude/worktrees/datasets` on branches `e4` and `e5`, while `self` and `ls` kept saying the first folder on `e0`: Claude Code keeps its process's folder when it moves into a worktree. The manager went on to report "merged into e0" when it had merged into `e5`.
- **Problem**: the sidebar shows the wrong branch. `peers` judges by that folder, so **two sessions editing one worktree do not see each other.** `kill --tree` works out `tree` from the session's first folder, so it misses a session that moved into a worktree.
- **Proposal**: tell the working folder with the status (`status busy --dir PATH`). `hook claude` already reads `cwd` from the hook's input; the session only has to keep it.
- **Together**: a skill ties together making worktrees, giving each member one, and cleaning up with `kill --tree`. Today this is spread over [Orca's archive script](../examples/orca/README.md) and the skill's `members.md` and `tools.md`. The decision that the core does not group by worktree ([Design](design.md#what-it-does-not-do)) stands.
- **To decide**: whether the told folder replaces the first one or both are shown. The destructive `kill --tree` may be safer on the first folder only.
- **Now**: `self`, `ls`, `peers` and `kill --tree` all use the session's first folder.

## 3. Knowing that a `send` was taken

- **Met**: `send manager '/goal clear' --enter` ended with 0, which only says the text was typed: whether it waited in a busy input box or ran as a command was not known. Members met it too: one wrote that a successful send says nothing, so it cannot tell whether the other side got it; another sent the same report twice because "the first may not have gone" (both had).
- **Proposal**: first, say what `--enter` did in one line: `typed` (it was at rest), `typed-busy` (it was busy; the text may be waiting), `waited-draft` (it waited for text the user was typing). The terminal knows all of these already. Also say when the same text is already in the input box.
- **Then**: confirm "taken" by the time `hook claude`'s `UserPromptSubmit` came (`wait --taken --since MARK`). **Slash commands may not fire that hook**; check first.
- **Now**: `send --mark` with `wait --since MARK` waits for a change of state after the send. There is no confirmation of taking and no result line.

## 4. `wait` tells the exit code

- **Reproduce**: start `sh -c 'exit 3'`; `wait NAME --for ended` prints `NAME  ended` and ends with 0. A failed test reads as passed. The code is in `ls` (`ended (3)`) and `ls --json`.
- **Proposal**: put the code in the empty note column (`NAME  ended  3`). End with the program's exit code only with `--exit-code`.

## 5. Old status and notes shown as old

- **Met**: the sidebar showed "E0 passed … next: start E1" until E4 was over. It was `say`'d when E0 ended and nobody changed it, and `say` keeps covering the screen's last lines.
- **Proposal**: keep the time of `say`; when the status has changed since, or it is old, dim it or add "1 hour ago". Add `said_ms` to `ls --json`. Do not clear it by itself.

## 6. Why a status is judged so, and telling that the hook is missing

- **Met**: that machine's `~/.claude/settings.json` had no `hook claude`. The skill says "when your hooks tell the status, leave it to them", so **an agent that does not know whether the hook is there tells nothing.** It is part of why old notes stayed (5). Nor can an agent find out by itself why a `wait` does not end.
- **Proposal**: a command that shows why a session's status is what it is (such as `status --of NAME --why`): whether it was told or guessed; when told, by which path (the `status` command, OSC 7501, the hook), when, and to which process group it is bound; when guessed, by which rule (a shell in front, a bell, output within 3 seconds); and whether it counts as after a given MARK.
- **Proposal**: put the time the hook last told this session in `self` (`"hook_ms": null` when never). The skill says "tell it yourself when `hook_ms` is null". `hook claude --check` to check the install would help too.
- **To check**: if the hook was left out on purpose, the hook's part is not needed.
- **Now**: `activity_told` in `ls --json` shows only whether the status was told. Neither the path nor the guessing rule is shown, and `wait` guesses by different rules ([Session status](design/status.md)).

## 7. One exit code for usage errors

- **Reproduce**: an unknown command gives 2; a wrong option of a known command (`wait NAME --json`, `send NAME --file F`, `capture NAME --bogus`) gives 1. The skill says "2: the words are no command (usage on stderr)", so 1 reads as "no such session".
- **Proposal**: every usage error gives 2. `--timeout` also gives 2, so decide whether a timeout moves to 124 (`timeout`'s convention). **Moving it breaks scripts that look for 2.**

## 8. `send` takes its text from a file or stdin

- **Reproduce**: `send NAME -` types a `-`. There is no `--file`.
- **Met**: long texts with quotes, such as briefs, needed care with the shell's quoting. It was avoided by sending one line: "read this file and go on".
- **Proposal**: `--file PATH` (`-` for stdin). Typing a literal `-` stays as it is.

## 9. Locks on shared resources made visible

- **Met**: five agents shared the benchmarks through one `lockf` file. One member's test hung holding the lock for over an hour; the others learned of it only when they timed out. Who held it was found with `pgrep`. Over one weekend everyone stood still twice (44 minutes, 1 hour 20 minutes).
- **Proposal**: `lock NAME -- command`. The sidebar shows the holder and for how long; `wait --for unlocked` waits for it; it is released when the holder ends.

## 10. The agent conversations a session ran, and the command that opens them again

- **Met**: the user wanted to see "the last manager session that worked on hpge". Session `manager` (52) was there, but the Claude Code conversation in it had changed several times: forked from the first, `/clear`'d, and at last moved to a background job (`~/.claude/jobs/<id>`) that wrote its transcript under another folder (a worktree). A new agent found the last one only by reading the first lines of `~/.claude/projects/*/*.jsonl`, `derived-from` records and the jobs' `state.json`.
- **Problem**: a session lives long; the agent conversations in it change often. Going on from another machine, or opening an ended session again, needs "the last conversation this session ran" and the command that opens it again.
- **Proposal**: keep the `session_id` and `transcript_path` that `hook claude` receives, appending a few as they change. Show them in `self` and `ls --json` as `agent: { kind, session_id, transcript, cwd, at_ms }`, and list them in the sidebar or with `history NAME --agent`.
- **Proposal**: a program can tell the command that opens it again (such as an optional argument of `status`). `hook claude` fills it in from Claude Code's session id. It is only shown in `ls --json`; bringing sessions back after a reboot is left to a script outside. The decision not to bring sessions back after a reboot ([Design](design.md#what-it-does-not-do)) stands.
- **Together**: with the members' `parent` (already there), "the manager's conversation → the members' conversations of that time" can be found at once.

## 11. Events for programs outside

- **Why**: the marks of messages between sessions leave no record ([Messages between sessions](design/flow.md)), so when debugging a harness there is no telling who sent what when. An orchestrator written in another language wants to react without asking again and again.
- **Proposal**: open the daemon's subscription as a command (such as `events --json`). It sends a line for each change of status, each session made or ended, and each message (without the text: from, to, kind, time). A subscriber that falls behind and misses events is not kept going quietly: it gets an error and the connection closes. It subscribes again and catches up with `ls --json`.
- **Gain**: the daemon keeps no record, as decided, and a small program that subscribes can write the record to a file.
- **Now**: `ls --watch` prints a JSON line each time the list changes. Messages go only to clients that show the receiving session (`Notice::Message`), and there is no rule for a subscriber that falls behind.

## 12. Rules and a schema for the JSON programs outside rely on

- **Why**: the protocol between the daemon and the terminal changes with every version ([Between the daemon and the terminal](design/protocol.md)). Building the window needs that, but programs outside need something to rely on.
- **Proposal**: keep changing the inner protocol freely, and give rules to the JSON shown outside (`ls --json`, `self`, `layout --json`, the events of 11). A reader ignores fields it does not know, and a request not known ends with a plain error. The schema is in the binary and printed by a command (as `config schema` and the skill are).
- **To decide**: whether the `--json` outputs are one layer or kept apart.
- **Now**: the version rules promise only the format of `ls --json`, and before 1.0 it may change in a MINOR too ([Releasing](releasing.md)). `config schema` prints a Markdown table.

## 13. `agents.answers` for each session

- **Why**: which side answers permission questions can differ by harness. A refactoring harness has the agent answer; a deployment harness has the user answer.
- **Proposal**: override it for each session or each orchestrator (parent session): `run --beside --answers user`, or set on the parent and inherited by its children. `config get agents.answers` returns the value that applies to the calling session, so the skill barely changes.
- **To decide**: what comes first (the command's argument, the parent, the settings file).
- **Now**: one value of the settings file, read by `send` in the CLI. It is no security boundary ([What an agent is given](design/agents.md)).

## 14. Kinds of harness examples

- **Proposal**: starting from [the example harness](../examples/harness/README.md), keep the common shapes for an agent to pick and adapt: fan-out and fan-in (taking each as it finishes), a pipeline (the previous result file goes into the next brief), running in the background and waiting for the end (a dev server, tests), and handing a shell to the user.
- **Now**: fan-out and fan-in are in the example harness, running in the background and waiting in the skill. Handing a shell to the user is in the skill briefly; there is no pipeline.

## 15. How a member returns partial results

- **Proposal**: keep the judgement that result files, `say` and `status` notes are enough, and write in the skill's `members.md` how a member returns partial results.
- **Now**: `members.md` has how to ask (`lead: …`) and how to report (a result file, one line, `status done`). Partial results are not covered.

## To look at (not proposals yet)

- **Claude Code's frame gets into the sidebar's last lines**: `⏵⏵ bypass permissions on`, `─── turing ─`, unsent text (`❯ …`). It may go away once the hook of 6 is on; look again then.
- **Working from afar**: sessions show `attached` while the user is away from the computer. An agent could not tell whether to open a pane beside or send a file.
- **Program names that mark a working session**: when reading other sessions, a program that works by itself is known by its name (`claude`, `codex`, `gemini`, `aider`, `opencode`) ([Session status](design/status.md#reading-other-sessions)). How far this fits the principle of depending on no particular program is to be looked at.
