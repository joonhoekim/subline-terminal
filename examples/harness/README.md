# A harness in panes

An example of a harness: an orchestrator that starts members in the panes beside it, gives each a piece of work, takes them as they finish and reads the results back. It uses the `subline-terminal` command alone, and names no agent: the member is a small script here, and any program takes its place.

| File | What it is |
| --- | --- |
| [`orchestrator.sh`](orchestrator.sh) | The orchestrator. Read it from the top: each command has a comment that says why it is there |
| [`member.sh`](member.sh) | The member it starts when it is given no other. It takes the name of a folder at its prompt, counts what is in the folder and tells how it stands |

Both are bash, and run with the bash 3.2 of macOS. They need nothing but the `subline-terminal` command.

## Running it

In a subline-terminal window, in a clone of this repository:

```sh
examples/harness/orchestrator.sh --keep
```

- It starts three members, one for each of the first three folders of the folder it is run in. To give the work yourself, name the folders: `examples/harness/orchestrator.sh --keep docs crates`.
- With `--keep` the members stay open when it ends. Without it they are ended, and their panes close.
- It ends with 0 when every member finished its work, and with 1 when one told an error or ended, or when no member finished for `HARNESS_TIMEOUT`. The summary then has where each member left stands.
- Outside a session it says so and ends with 1.

## What to watch

- **The panes.** The orchestrator stays where it was and keeps the keys. Each member opens in a pane of its own, with its session's name and its status in the pane's header.
- **The borders.** Each time the orchestrator types into a member, a mark moves along the borders from its pane to the member's. Each time it reads of a member (a `wait` that reached its state, a `capture`), a mark of another colour comes back. The orchestrator rests a little between two commands so that the marks can be told apart: `HARNESS_PACE=0` runs it without the rests.
- **The sidebar.** Every session is in the list with what it told: the orchestrator's step, each member's work and then its result. The members are under the orchestrator, and pressing the count at the orchestrator's row (`▾` and the number of members) folds them to that row with a count of what they are doing.
- **A member is a session.** Press its pane and type the name of a folder: it works as it did for the orchestrator. Drag a border to give a pane more room.
- **The other layout.** [Turn the layout the other way] in the command palette (the action `transpose-panes`) puts the members side by side below the orchestrator. `stack = "below"` in `[panes]` of the settings makes that the layout a window in master stack is first split in (`layout = "master-stack"`).

```
 stack = "right"                     stack = "below"

              | member-1                     orchestrator
 orchestrator | member-2             ----------------------------
              | member-3              member-1 | member-2 | member-3
```

## The commands it uses

| Step | Command | Why |
| --- | --- | --- |
| Is this a session | `self` | Outside a session there is no pane to start a member beside |
| Its own status | `status busy NOTE`, `status done NOTE`, `say TEXT` | The sidebar shows it, and other programs read it |
| Starting a member | `run --beside --name NAME -- PROGRAM` | A session in a pane beside the orchestrator's. It prints the name the session got |
| Is the member ready | `wait NAME --for idle,waiting` | A program that has just started does not take keys yet |
| Giving the work | `send NAME TEXT --enter --mark` | Types the text into the member, and then Enter by itself: a program with a line editor takes text and Enter sent at once as pasted text. Prints the time just before it typed |
| Taking the members as they finish | `wait NAME... --for idle,waiting,done,error,ended --since MARK` | Ends at the first member that came to a state after the work was typed, and prints its name, its state and its note. The rest the member was at before the work does not count |
| Where a member stands | `status --of NAME` | The same line without waiting, for the members left when the time ran out |
| The result | The file the member wrote, or else `capture NAME -n 20` | A file holds the result alone. The screen's lines come as the member printed them, but with whatever else it printed |
| Ending the members | `kill NAME` | An ended session stays in the list until it is removed |

What each command does is in the [Guide](../../docs/guide.md), and the skill that teaches an agent the same commands is [`skills/subline-terminal/SKILL.md`](../../skills/subline-terminal/SKILL.md).

## Another program as the member

`HARNESS_MEMBER` is the command line of the program a member runs. Each piece of work is then a line typed into that program:

```sh
HARNESS_MEMBER='my-agent' examples/harness/orchestrator.sh --keep \
    'Summarise docs/ in three lines.' \
    'List the crates and what each is for.'
```

`my-agent` stands for any program that takes its work at a prompt: an agent's command line, a REPL. What the orchestrator expects of it:

- **It takes a line and an Enter as its work.** `send --enter` types them so that a line editor takes the Enter as a key. A program that wants more keys than that (a prompt to confirm first) needs another `send` for them.
- **Its status tells when it is finished.** A program that tells its status (`subline-terminal status done`, or OSC 7501) is waited for exactly. For one that tells nothing the terminal guesses: busy while it prints, at rest once it has printed nothing for 3 seconds, and the rest counts once it printed something after the work was typed (the echo of the work is enough). A program that keeps drawing while it waits for the user is never at rest by the guess.
- **Its result is a file.** The orchestrator gives its members the folder `HARNESS_RESULTS` in their environment, and reads the file named as the member's session there (`$HARNESS_RESULTS/$SUBLINE_TERMINAL_SESSION`). Ask for it in the work: `'Summarise docs/ in three lines and write them to $HARNESS_RESULTS/$SUBLINE_TERMINAL_SESSION.'` Without a file the summary has the last lines of the member's screen, which for a program with an input box at the bottom are that box.

A shell is not such a program: the terminal takes a shell at its prompt to be at rest, whatever runs in it next. To run lines in a shell and get how each ended, use `subline-terminal exec NAME -- LINE`.

## Checking it

`cargo test -p subline-terminal --test cli the_example_harness` runs the orchestrator with its own member on a daemon of the test's, without a window ([Testing](../../docs/testing.md#the-example-harness)).
