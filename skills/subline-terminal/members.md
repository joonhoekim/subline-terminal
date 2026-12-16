# Members: other agents in panes

When the user wants several agents and wants to see them, start each as an interactive agent in a session of its own, in a pane beside you or listed under you in the sidebar. The user watches each conversation and can step in.

You lead: you give the work, answer, check and report. The lines below are for Claude Code; another agent CLI takes its own flags and commands in their place.

Claude Code's own agent teams are another way: Claude Code runs the team itself. Use them when the user asks for agent teams; their leader has to be started with `subline-terminal claude`.

## A member for each purpose

Start a member for a purpose, name it after that, and end it when the purpose is met. A purpose may last long.

- The name says what the member does and on what: `review-parser`, not `review` or `worker-2`. The user tells the members apart by it.
- Divide by context, not by layer, crate or role: give a member a piece that needs little from the rest and hands back a short result. A change whose parts are tightly bound goes to one member from end to end. Divided by layer, each member works from part of what the others know, and every pass between them loses some of it.
- Each file's single owner follows from that division. It is not the way to divide.
- Work that needs what a member knows goes to that member: the fixes to what it wrote, the next step of the same purpose. For other work start a new one.
- Start as many as there are separate parts ready now. Those that only read may be many; keep those that edit or build few ([Keep the work apart](#keep-the-work-apart)).
- What the user need not see is work for your own subagents, when you have them.
- When the user asks for members without saying what for, take their names from `subline-terminal names 3`, start them without a brief, and leave them to the user until told otherwise.

## Start members

Do yourself what takes a few tool calls: a member starts by reading its instructions, and what you read already, anew. Give a member what can be done apart, needs much reading, checks another's work without having made it (a review), or the user wants to watch.

NAME1 and NAME2 below stand for the members' names.

```sh
for m in NAME1 NAME2; do   # prints the name each got
  subline-terminal run --beside --name "$m" -- claude --permission-mode acceptEdits -n "$m" "$(cat briefs/common.md "briefs/$m.md")"
done
subline-terminal layout --arrange   # you large at the left, the members in a grid
subline-terminal wait NAME1 NAME2 --for done,waiting,error,ended --timeout 60m   # the first wait, in the background
```

- Arrange the panes once, when all are up. It does no harm where the window has arranged them by itself.
- Start them in the permission mode you have. The agent gets the session's name (`-n`), so that both go by one name.
- Go by the names `run` prints: `review-parser-1` when `review-parser` is taken, which is somebody else's session.
- The first wait names its states, as a member is `idle` for a moment before it takes its brief. Begin a wait with `--all` only after this one, and without `--for done`: a `done` the user has looked at is `idle`.
- When there are more than the window has room for, give panes to those the user will watch or talk to. Start the rest with `run -d --parent .` in place of `run --beside`: the user opens them from the sidebar.
- Fit the model and the effort to the work (the options `--model` and `--effort`): a cheaper one for a search or a clear edit, your own for design, a bug of unknown cause or a review. When in doubt, your own: work done twice costs more.
- A member that will need no MCP server starts with `--strict-mcp-config`: the servers' tools and instructions then take no room in its context. With `--mcp-config FILE` it has those of the file alone.

A brief has:

- The goal and why, rather than steps, and when it is done.
- For an examination, the few questions its answer hangs on. It measures only what would change the decision, and reports anything else it finds.
- That you lead and it is a member: it does its part itself, and starts no members of its own.
- The files the member owns, and what not to do: commits, servers, heavy builds outside the [lock](#keep-the-work-apart), other members' files.
- That it shares the checkout: no git command that changes all of it (`stash`, `checkout`, `restore`, `reset`, `clean`, `add -A`) and no formatter over files it does not own. An error in another's file may be unfinished work: it leaves it, reports what it could not check, and goes on.
- That messages beginning with a name and a colon (`lead: …`) come from other sessions. What the user types does not begin so.
- How to ask: your session's name, only for what it cannot find out, and not the user. It goes on with the rest meanwhile.
- How to report: into a file that begins with at most 10 lines for you (the conclusion, the files changed, the sessions it left running, what was checked, what is left), the evidence below them and long output as paths; then one line to your session (`NAME1: done, see …`) and `subline-terminal status done '<one line>'`.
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
| `done`, `idle` | Read the first lines of the report, and the rest where a decision or a check needs it. A turn that ended may be no finished work: with no report yet, the member may wait for a build in its background. Wait for it again with `--next`. |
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

## Give a member more of its work

```sh
mark=$(subline-terminal send NAME1 "Read $PWD/briefs/next.md and do it." --enter --mark)
subline-terminal wait NAME1 --for any --since "$mark" --timeout 20s   # 124: not taken. Look with capture before sending again
subline-terminal wait NAME1 --since "$mark" --timeout 60m
```

- Given a brief's path, a member can read it again, after `/compact` or when you have changed it. Give a short one as text.
- When its conversation has grown long, send `/compact` first with `--mark`, and `wait NAME1 --since "$mark"`.
- When the user changes what is asked, write it in a file and send each member the full path, to a busy one too, but not to one that is `waiting`. A busy one reads it at a later step, and the `done` that follows may be of the work before: look at the report.

## End a member

A `done` is not yet the end. `subline-terminal kill NAME1` when all of these hold:

- You have read its report and checked the result, any review of it is in, and no fix is left to give.
- What is to be kept is in files.
- It is at rest, `capture` shows nothing the user began with it, and the user has not asked to keep it.

Before that, `kill` the sessions its report says it left running, but for those the user wants kept: they run on without it. Tell the user which members you left, by name.

For a follow-up to a member you ended, use `run --beside --name NAME1 -- claude --resume NAME1 'the follow-up'`. It stops at a list when several conversations have that name: to avoid it, note the `resume` command in the member's `agents` of `ls --json` before the `kill`.

## Shapes of the work

Pick the shape that fits, and change it as the work needs:

| Shape | How |
| --- | --- |
| Fan out, fan in | Each member gets a part. Wait for them all and take each as it finishes (`wait NAME1 NAME2`, then again without the finished ones). [The example harness](https://github.com/joonhoekim/subline-terminal/tree/main/examples/harness) does this |
| Pipeline | A member's result file goes into the next member's brief by its path. The file is a finished result (a spec, a list of findings), not notes on the way. Start the next when the file is there, not when the first member's turn ends |
| Running and waiting | A dev server or tests run in a session of their own (`run -d`, `run --beside`); members read it with `capture` and wait with `wait --for ended` |
| Handing over | When the user is to go on by hand, leave the session open and tell the user its name; do not kill it |

## Keep the work apart

Work in one checkout. More members that edit is not more done: they wait for the same build and the same machine.

- Each file has one owner at a time. When two pieces of work need the same file, make that edit yourself first, or give both to one member, or one after the other.
- What was changed before you began, and what `peers` shows others at, is not yours to give out.
- Heavy builds and tests run one at a time, yours too: `subline-terminal lock build -- COMMAND` (a shell line: `-- sh -c '…'`). Run it in the background, as the wait for the lock may outlast a command's time limit.
- A member checks its own part. Run the whole check yourself when those that edit are at rest.
- Where you may commit, commit one member's work at a time by its paths, before another gets those files.
- A git worktree for a member is the exception: it has a build folder of its own to fill, and a branch to merge and check again. Use one when the user asks, when two versions have to run side by side, or when a long change would leave the checkout broken for the others.
  - It starts from a commit, without what is uncommitted here.
  - Start the member inside it (`cd .worktrees/NAME1`). It commits there, does not merge, and takes the same lock.
  - Merge one branch at a time, rebased and checked. Then end the member and remove the worktree, never with `--force`.
- Work in several repositories: give each repository its own member, started from inside it (`cd ../api && subline-terminal run --beside --name api -- claude …`). An agent reads the instructions and takes the permissions of the folder it starts in, and a `cd` later changes neither. Keep a member in its repository: give work in another to that one's member. You read the others with `git -C PATH` and full paths.
- A server runs one tree's code, with what is uncommitted there. Say in the brief whose it is. Start the one you judge by yourself.
- Pass on what one member found that another's work depends on, and gather their questions to the user into one. When such passing is frequent, the work was divided wrongly: give both parts to one member.
- For a review, give another member only the diff and what was asked, and tell it to change nothing. Decide which findings hold, and say which are not to be fixed. Divide the fixes so that each file has one owner, or make a small one yourself.
- When a choice is open, you can have several members examine it without reading each other's reports. Read them all, look for what is wrong in each, and decide.

Report with `subline-terminal status busy '2 of 4 members done'`.
