# Proposals

[← Roadmap](roadmap.md) · [한국어](proposals.ko.md)

This collects the proposals not yet decided on, from use in other repositories and from comparing other tools (Orca, herdr). What is taken up moves to the [roadmap](roadmap.md) or a topic's document and leaves this list. Each item's "Now" line is the current behaviour.

| # | Proposal | From | Gain | Size (guess) |
|---|---|---|---|---|
| 1 | Confirming that the program took what `send` typed | met | medium | medium |
| 2 | Lock names that do not meet between repositories | met | medium | small |

## What a change keeps

These are where this terminal differs from other tools. A new feature that weakens one is looked at again.

- `--since MARK` compares times instead of subscribing to changes of state. A member that finished fast is not missed, and an earlier task's `done` is not read as this one's. The command carries MARK, so the daemon keeps nothing for it.
- A told status goes when the process group that told it leaves the front. A teller that dies leaves no status behind.
- `wait` by default ends at every state but busy, and `--all` ends at once when one waits or fails. Waiting for a member stopped at a permission question does not hang.
- `send --enter` sends the text and Enter apart, keeps the text the user was typing, and holds what comes while they type. The user and agents share one PTY.
- `run --beside` does not take the focus, and zooming does not change columns and rows. The view changes freely; the session's real state is not touched.
- The skill adds no behaviour. The skill is in the binary, and a test checks that its commands match the real ones.
- What went well in use: `send --enter` set a `/goal` in an agent's own session, and long Korean text arrived intact. One line pointing at a brief file gave five members their work, and `send --mark` with `wait --since` confirmed they took it. A `wait NAME... --timeout` left in the background took the members one by one as each finished. `send` to an ended session gives 1 with the reason, and `run -d` prints the name, which makes cleaning up easy.

## 1. Confirming that the program took what `send` typed

- **Met**: `send manager '/goal clear' --enter` ended with 0, which only says the text was typed. A member sent the same report twice because "the first may not have gone" (both had).
- **Proposal**: confirm "taken" by the time `hook claude`'s `UserPromptSubmit` came (`wait --taken --since MARK`). **Slash commands may not fire that hook**; check first.
- **Now**: `send --enter` says on stderr how it found the session when it typed (`typed`, `typed-busy`, `waited-draft`), and whether the same text was already in its input. There is no confirmation that the program took it.

## 2. Lock names that do not meet between repositories

- **Met**: members of two repositories both ran `lock build -- …`, as the skill's example does. The builds of one waited more than 10 minutes behind the checks of the other, though nothing was shared but the processor. The members only saw "waiting".
- **Proposal**: the skill names the lock after the repository (`myrepo-build`) and says that a name is shared by the whole machine, so that only what is really shared (a device, a timing run) gets a common name. While waiting, `lock` could also say the holder's folder when it is another repository.
- **Now**: a name is one lock for every session. `locks` shows who holds it and who waits.

## To look at (not proposals yet)

- **Claude Code's frame gets into the sidebar's last lines**: `⏵⏵ bypass permissions on`, `─── turing ─`, unsent text (`❯ …`). It may go away now that the Claude Code hook is on; look again.
- **Working from afar**: sessions show `attached` while the user is away from the computer. An agent could not tell whether to open a pane beside or send a file.
- **Program names that mark a working session**: when reading other sessions, a program that works by itself is known by its name (`claude`, `codex`, `gemini`, `aider`, `opencode`) ([Session status](design/status.md#reading-other-sessions)). How far this fits the principle of depending on no particular program is to be looked at.
