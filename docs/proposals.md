# Proposals

[← Roadmap](roadmap.md) · [한국어](proposals.ko.md)

This collects the proposals not yet decided on, from use in other repositories and from comparing other tools (Orca, herdr). What is taken up moves to the [roadmap](roadmap.md) or a topic's document and leaves this list. Each item's "Now" line is the current behaviour.

| # | Proposal | From | Gain | Size (guess) |
|---|---|---|---|---|
| 1 | Confirming that the program took what `send` typed | met | medium | medium |
| 2 | Lock names that do not meet between repositories | met | medium | small |
| 3 | Seeing the same images as the agent in a FreeHand fork | met | medium | medium |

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

## 3. Seeing the same images as the agent in a FreeHand fork

- **Example**: an agent zooms in on clipped Korean text in [Design Lab](testing.md#design-lab). By the time the user opens the file, the next render may have overwritten it. The same file name can refer to two different views.
- **Now**: when the agent adds images to the conversation, the [FreeHand](https://github.com/microsoft/FreeHand) terminal UI shows `Viewed` with their count and sizes. subline-terminal draws pictures a program sends using [kitty graphics](design/pictures.md), but the text alone does not identify the crop.
- **Proposal**: fork FreeHand so the user in the same session can see an image as the agent inspects it. The user need not ask the agent to save or show each image separately.

### Looking together

When the user enables sharing for the session, a small preview and a number appear beside `Viewed`. If the agent looks at a full screenshot and then a crop, the user sees both in order. FreeHand numbers images within the session and gives the agent the same numbers. Overwriting the file does not change which image an earlier number identifies.

The user pins the first crop and carries on working. A new render does not replace the pinned image. With both images side by side at the same scale, the user and agent can discuss how the space below the letters changes between `#12` and `#15`. Selecting a number alone sends no input to the agent.

### What belongs in the fork

- **FreeHand**: make the preview from the bytes added to the conversation. Do not reopen a path or watch the conversation log. This is where the harness knows which image it prepares for the model, information an external tool cannot recover from terminal output alone. It does not prove the model understood the image.
- **subline-terminal**: try small previews with the existing picture support first. If pinning and comparison need a separate view, consider a picture viewer any program can use. The terminal need not know FreeHand's log format or model.
- **Maintenance**: keep the fork to the image event and an optional way of displaying it. Offer reusable parts upstream. Retire the fork if an upstream extension point suffices.

### Sharing and checks

Sharing is off by default. Before enabling it, tell the user that other clients attached to the session may see the pictures and that pictures printed to the terminal can stay in scrollback. Turning it off stops future previews. Do not forward images to other member sessions or consultants, or upload extra copies to an external service.

Render two different images to the same path. The previews must remain distinct. The input focus and PTY size must stay the same as a preview arrives. With sharing off or graphics unavailable, work continues with the existing text. Graphics control sequences must not enter `--json` output.

A member's [task record](guide.md#continuing-towards-a-goal) could refer to an image by session and image number alone. Reviewing the division of work does not require the image or conversation text.

## To look at (not proposals yet)

- **Claude Code's frame gets into the sidebar's last lines**: `⏵⏵ bypass permissions on`, `─── turing ─`, unsent text (`❯ …`). It may go away now that the Claude Code hook is on; look again.
- **Working from afar**: sessions show `attached` while the user is away from the computer. An agent could not tell whether to open a pane beside or send a file.
- **Program names that mark a working session**: when reading other sessions, a program that works by itself is known by its name (`claude`, `codex`, `gemini`, `aider`, `opencode`) ([Session status](design/status.md#reading-other-sessions)). How far this fits the principle of depending on no particular program is to be looked at.
