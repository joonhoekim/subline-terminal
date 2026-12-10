# Scripts for Orca

Two scripts for using subline-terminal beside [Orca](https://github.com/stablyai/orca), the app that keeps a workspace for each git worktree and supervises agents in it. They use the `subline-terminal` and `orca` commands alone, and change nothing in either program. Why they are there is in [Working with Orca](../../docs/design/orca.md).

| File | What it is |
| --- | --- |
| [`summary.sh`](summary.sh) | A loop that shows Orca's agents as one session in the sidebar |
| [`archive.sh`](archive.sh) | Orca's archive script: when Orca removes a workspace, it ends the sessions that work in its worktree |
| [`orca.yaml`](orca.yaml) | The part of a repository's `orca.yaml` that runs `archive.sh` |

Both are bash, and run with the bash 3.2 of macOS. `summary.sh` reads JSON with `jq`.

## The summary in the sidebar

Start it once, in a session of its own:

```sh
subline-terminal run -d --name orca -- examples/orca/summary.sh
```

- Every 5 seconds (`ORCA_SUMMARY_INTERVAL`) it reads `orca agent list --json` and tells the session's status from it:

  | Orca's agents | The session's status |
  | --- | --- |
  | Any of them `blocked` or `waiting` | `waiting`, with how many wait |
  | Else any `working` | `busy`, with how many work |
  | Only `done` | `done` |
  | None, or Orca does not answer | `idle` |

- The session's last lines in the sidebar name the agents that wait and those at work (up to 4), one line each: `slt-orca-design: claude waits`.
- Opening the session shows every agent, the ones that wait first, with its state and workspace.
- The badge and the notification come as for any other session: an Orca agent that waits for the user is seen in subline-terminal without opening Orca.
- It finds the command by `ORCA_CLI_COMMAND`, which Orca gives to the programs in its terminals, else as `orca` on PATH.
- It runs until the session is ended (`subline-terminal kill orca`). Outside a session it says so and ends with 1.

## Ending a workspace's sessions when Orca removes it

An agent ends the sessions it started, and leaves those the user keeps. When Orca removes a workspace, the sessions left in its worktree go on in a folder that is gone. `archive.sh` ends them.

1. Put the script where Orca can run it:

   ```sh
   install -m 755 examples/orca/archive.sh ~/.local/bin/subline-terminal-orca-archive
   ```

2. Give it to Orca as the repository's archive script. Either add [`orca.yaml`](orca.yaml)'s `scripts.archive` to the `orca.yaml` at the top of the repository, or put the same line in the repository's settings in Orca (the setup and archive scripts). Orca asks before it runs a repository's archive script the first time, and again when it changes.

- Orca runs it in the worktree before it removes it, with the worktree in `ORCA_WORKTREE_PATH`. It ends every session whose git work tree (`tree` in `subline-terminal ls --json`) is that worktree, a session started in a folder under it too, and prints the name of each.
- It ends the sessions the user kept as well: a shell handed over, a dev server in use. Which sessions to keep is not decided ([Open questions](../../docs/open-questions.md#which-sessions-the-orca-archive-script-keeps)).
- It always ends with 0. Orca does not remove a workspace whose archive script failed, and a missing `subline-terminal` or daemon is no reason to keep one. It does not start a daemon.
