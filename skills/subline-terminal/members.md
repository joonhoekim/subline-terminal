# Members: other agents in panes

When the user wants several agents and wants to see them, start each as an interactive agent in its own pane beside you. The user watches each conversation and can step in.

You lead: you give the work, answer, check and report. The lines below are for Claude Code; another agent CLI takes its own flags and commands in their place.

Claude Code's own agent teams are another way: Claude Code runs the team itself. Use them when the user asks for agent teams; their leader has to be started with `subline-terminal claude`.

## Start members

Do yourself what takes a few tool calls: a member starts by reading its instructions, and what you read already, anew. Give a member what can be done apart, needs much reading, or the user wants to watch.

Take the members' names from `subline-terminal names 2`, which prints as many as you ask for that no session has. NAME1 and NAME2 below stand for them.

```sh
for m in NAME1 NAME2; do
  subline-terminal run --beside --name "$m" -- claude --permission-mode acceptEdits -n "$m" "$(cat briefs/common.md "briefs/$m.md")"
done
for m in NAME1 NAME2; do   # each has taken its brief
  subline-terminal wait "$m" --for busy,waiting,error,ended --timeout 1m
done
subline-terminal layout --arrange   # you large at the left, the members in a grid
```

- Arrange the panes once, when all are up. It does no harm where the window has arranged them by itself.
- Start them in the permission mode you have. The agent gets the session's name (`-n`), so that both go by one name; use the name `run` prints when it is another.
- Fit the model and the effort to the work (the options `--model` and `--effort`): a cheaper one for a search or a clear edit, your own for design, a bug of unknown cause or a review. When in doubt, your own: work done twice costs more.
- A member that will need no MCP server, in this work or the next, starts with `--strict-mcp-config`: the servers' tools and instructions then take no room in its context. With `--mcp-config FILE` it has those of the file alone.
- The names mean nothing, as what a member does changes.
- Edit the files several members would share yourself first.

A brief has:

- The goal and why, rather than steps, and when it is done.
- For an examination, the few questions its answer hangs on. It measures only what would change the decision, and reports anything else it finds.
- That you lead and it is a member: it does its part itself, and starts no members of its own.
- The files the member owns, and what not to do: commits, servers, builds that share a folder, other members' files.
- That messages beginning with a name and a colon (`lead: …`) come from other sessions. What the user types does not begin so.
- How to ask: your session's name, only for what it cannot find out, and not the user. It goes on with the rest meanwhile.
- How to report: into a file that begins with at most 10 lines for you (the conclusion, the files changed, what was checked, what is left), the evidence below them and long output as paths; then one line to your session (`NAME1: done, see …`) and `subline-terminal status done '<one line>'`.
- For long work, how to hand over part of it: a result written so far goes to its own file, whole and with a summary first, and one line to your session (`NAME1: part, see …`) while it goes on. Say in the brief which parts you want early.

## Wait for them

Choose what to wait for:

| Wait | Suits | Ends when |
| --- | --- | --- |
| `wait NAME1 NAME2` | Work you can hand on as each finishes | One stops, for whatever reason |
| `wait NAME1 NAME2 --all` | Nothing to do until all are in | All are at rest, or one needs you |
| `wait NAME1 NAME2 --for waiting,error,ended` | Members that send you a line when done | One needs you; one that stops without a line is not noticed |

Add `--timeout 60m`, and after a `send` `--since "$mark"`: the first one's mark, when you sent to several. Run it in the background with your own tool for that: you are called when it ends, and can talk to the user meanwhile. Then, by the state it prints:

| State | Do |
| --- | --- |
| `done`, `idle` | Read the first lines of the report, and the rest where a decision or a check needs it. A turn that ended may be no finished work. |
| `waiting` | [Answer it](#answer-a-member-that-waits). |
| `error`, `ended` | Look with `capture`, and start it on again or tell the user. |

To wait again, leave out the members whose work is finished. On exit code 124 look at them with `status --of NAMES --why`.

## Answer a member that waits

A member that is `waiting` stands at a permission or a question. Answer it for the user:

```sh
subline-terminal config get agents.answers   # agent: you answer. user: leave it to the user, and say which member waits
subline-terminal capture NAME1 -n 40         # what it asks, and the answers it offers
mark=$(subline-terminal send NAME1 $'\r' --mark)   # the key its screen asks for: here Enter, the answer marked
```

- A member given a permission stays `waiting` until that tool ends. Wait for it alone, with `--since "$mark"`, and for the others apart.
- Read what is asked before every answer: the next one may be another. Answer only members you started.
- Accept what the work you gave it needs, this once rather than from now on.
- Refuse what goes against your instructions or the brief, and say what to do instead.
- Ask the user about what you would have to ask about yourself: what cannot be undone, what reaches outside the machine, what the user has not asked for. You cannot give a member leave you do not have.

## Give a member its next work

Give members new work rather than starting new ones. Send `/clear` first when the work is another, with a brief that stands alone; `/compact` when it builds on what the member has just done.

```sh
subline-terminal send NAME1 '/clear' --enter
subline-terminal wait NAME1 --timeout 2m
mark=$(subline-terminal send NAME1 "Read $PWD/briefs/next.md and do it." --enter --mark)
subline-terminal wait NAME1 --for any --since "$mark" --timeout 20s   # 124: not taken. Look with capture before sending again
subline-terminal wait NAME1 --since "$mark" --timeout 60m
```

- Given a brief's path, a member can read it again, after `/compact` or when you have changed it. Give a short one as text.
- When the user changes what is asked, write it in a file and send each member the full path, to a busy one too, but not to one that is `waiting`. A busy one reads it at a later step, and the `done` that follows may be of the work before: look at the report.

## Shapes of the work

Pick the shape that fits, and change it as the work needs:

| Shape | How |
| --- | --- |
| Fan out, fan in | Each member gets a part. Wait for them all and take each as it finishes (`wait NAME1 NAME2`, then again without the finished ones). [The example harness](https://github.com/joonhoekim/subline-terminal/tree/main/examples/harness) does this |
| Pipeline | A member's result file goes into the next member's brief by its path. Start the next when the file is there, not when the first member's turn ends |
| Running and waiting | A dev server or tests run in a session of their own (`run -d`, `run --beside`); members read it with `capture` and wait with `wait --for ended` |
| Handing over | When the user is to go on by hand, leave the session open and tell the user its name; do not kill it |

## Keep the work apart

- In one checkout, commit one member's work at a time by its paths, soon after it is done.
- Work in several repositories: give each repository its own member, started from inside it (`cd ../api && subline-terminal run --beside --name api -- claude …`). An agent reads the instructions and takes the permissions of the folder it starts in, and a `cd` later changes neither. Keep a member in its repository: give work in another to that one's member. You read the others with `git -C PATH` and full paths.
- Members that change the same files, or build in one folder, get a git worktree each: start the member from inside it (`cd .worktrees/NAME1`), and tell it to commit there and not to merge. Merge one branch at a time, checked after it is rebased.
- A server runs one tree's code, with what is uncommitted there. Say in the brief whose it is. Start the one you judge by yourself.
- Pass on what one member found that another's work depends on, and gather their questions to the user into one.
- For a review, give another member only the diff and what was asked, and tell it to change nothing. Decide which findings hold, and say which are not to be fixed. Divide the fixes so that each file has one owner, or make a small one yourself.
- When a choice is open, you can have several members examine it without reading each other's reports. Read them all, look for what is wrong in each, and decide.

Report with `subline-terminal status busy '2 of 4 members done'`. When all are done, check the whole yourself.
