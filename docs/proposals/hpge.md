# Proposals: what the hpge work ran into

[← Roadmap](../roadmap.md) · [한국어](hpge.ko.md)

In another repository (hpge), one manager agent led five member agents in panes for several days (2026-12-11 to 14). This lists what got in the way, for deciding what to do. What is taken up moves to the [roadmap](../roadmap.md) or a topic's document and leaves this list.

- Version met: `0.2.0-dev` (protocol 38), repository around `849c07e`.
- Checked again against `origin/main` (`8bd4398`) on 2026-12-14; the "Now" lines say what was found.

| # | Proposal | Seen | Gain | Size (guess) | Now |
|---|---|---|---|---|---|
| 1 | An agent names its own session without its name | met | large | small | as was |
| 2 | An agent tells the folder and branch it works in | met | large | medium | as was |
| 3 | Knowing that a `send` was taken | met | large | medium | partly (`--mark`, `wait --since`) |
| 4 | `wait` tells the exit code | reproduced | medium | small | as was |
| 5 | Old status and notes shown as old | met | medium | small | as was |
| 6 | Telling that the Claude Code hook is missing | met | medium | medium | as was |
| 7 | One exit code for usage errors | reproduced | small | small | not checked |
| 8 | `send` takes its text from a file or stdin | reproduced | small | small | as was |
| 9 | Locks on shared resources made visible | met | medium | medium | as was |
| 10 | Finding the agent conversations a session ran | met | large | medium | as was |

**First: 1, 2, 10.** 1 is a small change; 2 and 10 need a decision on what a session keeps.

## 1. An agent names its own session without its name

- **Met**: the session was named `manager`, but `SUBLINE_TERMINAL_SESSION` held its first name, `5`. `capture 5` gave `no session 5`. The number that never changes, `SUBLINE_TERMINAL_ID=52`, is not taken either (`no session 52`). The name had to be read out of `self`'s JSON.
- **Risk**: names may be digits (sessions named `1` and `2` existed). If another session takes the old name, **an agent types into or kills someone else's session.**
- **Proposal**: in a NAME, `.` is the session the command runs in and `#52` a number. A bare `52` stays a name. Inside, sessions can already be named by number (`Target::Id`).
- **Done when**: after a rename, `capture .` and `capture "#$SUBLINE_TERMINAL_ID"` work, and the skill uses them.
- **Now**: the CLI only makes `Target::Name` (`cli/mod.rs`).

## 2. An agent tells the folder and branch it works in

- **Met**: the manager worked in `.claude/worktrees/datasets` on branches `e4` and `e5`, while `self` and `ls` kept saying the first folder on `e0`: Claude Code keeps its process's folder when it moves into a worktree. The manager went on to report "merged into e0" when it had merged into `e5`.
- **Problem**: the sidebar shows the wrong branch. `peers` judges by that folder, so **two sessions editing one worktree do not see each other.** If `kill --tree` uses the same value it misses this session (not checked).
- **Proposal**: tell the working folder with the status (`status busy --dir PATH`). `hook claude` already reads `cwd` from the hook's input; the session only has to keep it.
- **To decide**: whether the told folder replaces the first one or both are shown. The destructive `kill --tree` may be safer on the first folder only.

## 3. Knowing that a `send` was taken

- **Met**: `send manager '/goal clear' --enter` ended with 0, which only says the text was typed: whether it waited in a busy input box or ran as a command was not known. Members met it too: one wrote that a successful send says nothing, so it cannot tell whether the other side got it; another sent the same report twice because "the first may not have gone" (both had).
- **Proposal**: first, say what `--enter` did in one line: `typed` (it was at rest), `typed-busy` (it was busy; the text may be waiting), `waited-draft` (it waited for text the user was typing). slt knows all of these already. Also say when the same text is already in the input box.
- **Then**: confirm "taken" by the time `hook claude`'s `UserPromptSubmit` came (`wait --taken --since MARK`). **Slash commands may not fire that hook**; check first.
- **Now**: `send --mark` with `wait --since MARK` waits for a change of state after the send. There is no confirmation of taking and no result line.

## 4. `wait` tells the exit code

- **Reproduce**: start `sh -c 'exit 3'`; `wait NAME --for ended` prints `NAME  ended` and ends with 0. A failed test reads as passed. The code is in `ls` (`ended (3)`) and `ls --json`.
- **Proposal**: put the code in the empty note column (`NAME  ended  3`). End with the program's exit code only with `--exit-code`.

## 5. Old status and notes shown as old

- **Met**: the sidebar showed "E0 passed … next: start E1" until E4 was over. It was `say`'d when E0 ended and nobody changed it, and `say` keeps covering the screen's last lines.
- **Proposal**: keep the time of `say`; when the status has changed since, or it is old, dim it or add "1 hour ago". Add `said_ms` to `ls --json`. Do not clear it by itself.

## 6. Telling that the Claude Code hook is missing

- **Met**: that machine's `~/.claude/settings.json` had no `hook claude`. The skill says "when your hooks tell the status, leave it to them", so **an agent that does not know whether the hook is there tells nothing.** It is part of why old notes stayed (5).
- **Proposal**: put the time the hook last told this session in `self` (`"hook_ms": null` when never). The skill says "tell it yourself when `hook_ms` is null". `hook claude --check` to check the install would help too.
- **To check**: if it was left out on purpose, this is not needed.

## 7. One exit code for usage errors

- **Reproduce** (`849c07e`): an unknown command gives 2; a wrong option of a known command (`wait NAME --json`, `send NAME --file F`, `capture NAME --bogus`) gives 1. The skill says "2: the words are no command (usage on stderr)", so 1 reads as "no such session".
- **Proposal**: every usage error gives 2. `--timeout` also gives 2, so decide whether a timeout moves to 124 (`timeout`'s convention). **Moving it breaks scripts that look for 2.**

## 8. `send` takes its text from a file or stdin

- **Reproduce**: `send NAME -` types a `-`. There is no `--file`.
- **Met**: long texts with quotes, such as briefs, needed care with the shell's quoting. It was avoided by sending one line: "read this file and go on".
- **Proposal**: `--file PATH` (`-` for stdin). Typing a literal `-` stays as it is.

## 9. Locks on shared resources made visible

- **Met**: five agents shared the benchmarks through one `lockf` file. One member's test hung holding the lock for over an hour; the others learned of it only when they timed out. Who held it was found with `pgrep`. Over one weekend everyone stood still twice (44 minutes, 1 hour 20 minutes).
- **Proposal**: `lock NAME -- command`. The sidebar shows the holder and for how long; `wait --for unlocked` waits for it; it is released when the holder ends.

## 10. Finding the agent conversations a session ran

- **Met** (2026-12-14): the user wanted to see "the last manager session that worked on hpge". Session `manager` (52) was there, but the Claude Code conversation in it had changed several times: forked from the first, `/clear`'d, and at last moved to a background job (`~/.claude/jobs/<id>`) that wrote its transcript under another folder (a worktree). A new agent found the last one only by reading the first lines of `~/.claude/projects/*/*.jsonl`, `derived-from` records and the jobs' `state.json`.
- **Problem**: a session lives long; the agent conversations in it change often. Going on from another machine, or opening an ended session again, needs "the last conversation this session ran".
- **Proposal**: keep the `session_id` and `transcript_path` that `hook claude` receives, appending a few as they change. Show them in `self` and `ls --json` as `agent: { kind, session_id, transcript, cwd, at_ms }`, and list them in the sidebar or with `history NAME --agent`.
- **Together**: with the members' `parent` (already there), "the manager's conversation → the members' conversations of that time" can be found at once.

## To look at (not proposals yet)

- **Claude Code's frame gets into the sidebar's last lines**: `⏵⏵ bypass permissions on`, `─── turing ─`, unsent text (`❯ …`). It may go away once the hook of 6 is on; look again then.
- **Working from afar**: sessions show `attached` while the user is away from the computer. An agent could not tell whether to open a pane beside or send a file.
- **Ended sessions stay long**: ended sessions like `1` and `2` from other folders stay in `ls`, which adds to the name clash of 1.

## What went well (better left as it is)

- `send --enter` could set a `/goal` in an agent's own session. Long Korean text arrived intact.
- Sending `/clear` and then one line pointing at a brief file gave five members new work smoothly; `send --mark` with `wait --since` confirmed they took it.
- A `wait NAME... --timeout` left running in the background took the members one by one as each finished.
- `send` to an ended session gives 1 with the reason. `run -d` prints the name, which makes cleaning up easy.
