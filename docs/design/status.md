# Session status

[← Design](../design.md) · [한국어](status.ko.md)

What a session is doing now is known in two ways. One is what the program in the session itself told (a status and a note), and when it does not tell, the other is what is guessed from what the terminal saw (output, the bell, notifications). The sidebar shows it ([Sidebar](sidebar.md)), and other programs read it with `ls --json` and `peers`.

No particular agent is depended on. The ways to tell are the general commands (`status`, `say`) and OSC 7501, and what is specific to an agent is only a converter from that agent's hooks to the general commands.

## Told status

- The status is `busy`, `idle`, `waiting`, `done` or `error` (`Activity`).
  - `waiting` is waiting for the user (a permission, a question).
  - `done` is finished and not yet seen by the user, `error` is stopped by an error and not yet seen.
- A status has a note with it.
- There are two ways to tell, the `status` command and OSC 7501, and they write to the same place. The one that came later wins. But idle does not overwrite done and error ([done and error](#done-and-error)), and the note of the `status` command [stays longer](#the-commands-note) than that of OSC 7501.
- The told status is cleared [when the program that told it leaves the front](#when-the-told-status-is-cleared).
- The told status and the note (with the process group that was written down), what told it and when the state became what it is, [the folder it works in](#the-folder-it-works-in), the time a hook last told, [the agent conversations](#the-agent-conversations), and the times of the bell and notifications (those used for guessing), are handed over to a hot restart. Progress is not handed over ([Sessions and the daemon](sessions.md)).

### The status command

- `subline-terminal status busy|idle|waiting|done|error [NOTE | --edited FILE] [--dir PATH] [--transcript PATH] [--resume CMD] [--background TEXT]` tells the status of the session this command runs in. The options may come before or after the note.
- When no note is given, the note that was there stays.
- `--edited FILE` makes the note a list of the files edited (`edited file, file, file`, the last three with the newest first). When the note that was there is not of this form, it is dropped. When the file is inside the git work tree of the folder the command was run in, it is written as its path inside that. The path is written as that platform writes it (`src\db.rs` on Windows).
- `--dir PATH` tells [the folder it works in](#the-folder-it-works-in) with it, and `--transcript PATH` and `--resume CMD` [the agent conversation](#the-agent-conversations). Paths are made absolute from the folder the command was run in.
- `--background TEXT` tells with done or idle [the work it left running](#work-left-running).
- `status clear` clears the told status and the folder it works in.
- The session is known by `SUBLINE_TERMINAL_ID` (the session's number) in the environment. Without it, it is found by the name in `SUBLINE_TERMINAL_SESSION`.
- When it is run outside a session or that session's program has ended, it prints an error and ends with 1.
- `subline-terminal status --of NAME...` reads the status of other sessions. It is in a form a shell script reads without a JSON parser.
  - It prints one line for each name. A line is the name, the status and the note with tabs between them (as the lines of `ls` are when piped).
  - The status is the one `wait` counts: the told status, without one the guessed status, and `ended` when the program has ended.
  - When there is no note, the third field is empty. A tab or a newline in the note is printed as a space.
  - It can be run outside a session too. When there is no session of that name, it prints an error and ends with 1.

### The command's note

A note told with the `status` command is not overwritten by the program's OSC 7501 reports, and stays until the program starts on its next work. This keeps the line an agent leaves (`status done 'fixed three files'`) from being wiped at once by what the same agent reports by itself.

- The next work is when the program, after the note was told, reports idle, done or error and then busy again. A busy until the end of the turn the note was told in is the same work.
- The status changes as reported. Only the note stays.
- When a waiting report has a note, that shows while it waits, as it is for the user to answer.
- When the `status` command writes back a note that was in a report (`status busy` given no note), it does not count as the command's.
- Telling an empty note (`status busy ''`) shows the reports' notes again. So does clearing the status.
- After a hot restart the note that showed stays, but the next report overwrites it.

### When the told status is cleared

- When the daemon receives a status, it writes down with it the foreground process group of that session's PTY. Who sent it is not looked at: whether it is the `status` command or OSC 7501, the group in front when it was received is written down.
- The daemon looks at the group in front again when output comes to the session and when it receives a status, progress or last lines. When the group differs from the one written down, it clears the told status.
  - For `subline-terminal status …` typed at the prompt, that command itself is the group in front. It is cleared when the command ends and the shell prints the prompt again.
  - What is told while a program runs (that program's OSC 7501, the `status` of a hook that program ran) is written down with that program's group. It stays while the program is in front, and is cleared when the program ends or is stopped and the shell or another program comes to the front.
  - The group is looked at when output comes, so the status stays while nothing is printed after the front has changed.
- What an agent's hook told is also cleared when that agent has ended, though the group in front is the same: a wrapper that starts the agent and goes on as a shell keeps its group, and an agent in the background has the group of its shell.
  - The daemon takes the process that sent the status and walks up from its parent to the session's program. The programs on the way that are no shells are the agent. The hook's own process is left out, since it ends at once.
  - The status is cleared once none of them runs. The daemon looks at it when output comes to the session and when a list of the sessions is asked for, so also after an agent that ended without printing anything.
  - An agent stopped with Ctrl+Z still runs. Its status is cleared because the shell comes to the front.
  - An agent in the background keeps its status while it runs, with the shell in front. Who types text for an agent has to look at what is in front.
  - When the hook does not come from below the session's program, or only shells are on the way, just the group counts. A wrapper that is no shell and outlives its agent counts as the agent.
- It is also cleared when the session's program ends and when the session's program is changed ([Changing the program](beside.md#changing-the-program)).
- After a hot restart it is compared with the group taken over: when the same group is in front, it stays. The processes of the agent are handed over as well.
- Windows has no foreground group to ask about, so it does not clear when the front changes. The processes above a hook are not looked at there either. It clears only at `clear`, when the program ends and when the program is changed.

### done and error

- done and error become idle when that session is used again: on input in an attached window, when a window that shows that session gets the focus, or when a window attaches to that session. Text sent with `send` does not count as use.
- A window that only shows it does not count as use.
- A report of idle does not overwrite done and error. A program's report and the `status` command (a hook) write to the same place and come in no set order, so this keeps the idle at the end of a turn from clearing done.

### The folder it works in

An agent may leave the session's folder to work in another worktree (Claude Code keeps its process's folder when it moves into a worktree). So the session's folder alone does not say which tree the session works in.

- A program tells the folder it works in with its status (`status STATE --dir PATH`; the [Claude Code hook](#claude-code-hook) the `cwd` of the hook's input).
- The session keeps its own folder (`cwd`, the folder the shell told with OSC 7 or its program's) and the folder told (`dir`) apart. `self` and `ls --json` show both.
- The folder told is cleared by the same rule as the told status ([When the told status is cleared](#when-the-told-status-is-cleared)). `status clear` clears it too. A status told without a folder leaves the folder that was there.
- When there is a folder told, `tree`, `repo` and `branch` of `ls --json`, `peers` and the sidebar's folder use it.
- `kill --tree PATH` ends a session when either folder is in that work tree. Cleaning up a worktree also ends the sessions that moved into it.

### The agent conversations

A session lives long, and the agent conversations in it change often (a new conversation, `/clear`, a fork). Going on elsewhere, or opening an ended session again, needs the last conversation the session ran and the command that opens it again.

- A program tells the conversation with its status: `--transcript PATH` (the file the conversation is written to) and `--resume CMD` (the command that opens it again), either or both. No particular agent is depended on.
- The session keeps the last 5 distinct conversations, each with the folder it was told in (the folder told, else the session's) and the time. A conversation told again comes to the front with its folder and time changed.
- `agents` in `self` and `ls --json` shows them, the newest first: `[{ transcript, resume, cwd, at_ms }]`.
- They are the session's, so they stay when the program is changed ([Changing the program](beside.md#changing-the-program)) and through a hot restart. They are not brought back after a reboot ([Reboot](sessions.md#reboot)).

### Work left running

An agent can end its turn while a build it started goes on, and it works again by itself when that ends. Done alone would look like an agent that waits for its next task.

- A program tells it with `status done --background TEXT` (or idle): TEXT says in a line what it waits for. An empty TEXT takes it back.
- The status stays done or idle, so `wait` ends as before. `background` in `self` and `ls --json` has the text (`null` for none), and `status --of NAME --why` prints it.
- The lists show the session as monitoring, not as done, and do not count it among the finished ones.
- It goes with the next busy, waiting or error, with `status clear`, and with the program. An idle told without it leaves it, as a reminder that the agent rests says nothing of its work.
- It is handed over to a hot restart.

## Guessed status

When the program does not tell, the status is guessed from what the terminal saw. The order is as follows.

1. When the shell is in front, idle.
2. When the bell or a notification is later than the last output or within 1.5 seconds before it, waiting. A program draws its question and then rings the bell.
3. When there was output within 3 seconds, busy.
4. Otherwise idle.

- The guess is made by the reading side (the window and the CLI) from the times in the list.
- An ended session has neither a told status nor a guessed status.
- A session started with a program (`run`) has no shell that could be in front. While it runs, that program is the program in front ([What programs expect](programs.md#the-folder-and-the-program-in-front)), so the first rule does not apply to it, and it is guessed by the other rules.
- Windows does not know the program in front of a session started with a shell ([What programs expect](programs.md)), so the guess for that session is always idle. A session started with a program is guessed as on the other platforms.

## Lists with child sessions

A lead can finish its answer while a member is still working or asking a question. The list computes the displayed state from live children up to their parents before folding or filtering. The session's report and the decisions of `status` and `wait` stay the same.

- Waiting takes precedence over error, then working and monitoring. Ties favour the session itself, then the lowest source session number. A child's done or idle never transfers to its parent.
- A direct report takes precedence for its own session. Without one, a foreground program's bell or notification can indicate waiting. A detached session with a live parent and a foreground command other than a recognised agent indicates monitoring. A shell prompt or silence alone never implies monitoring or done.
- The window uses only marks that can stay until the next list arrives. At each snapshot `ls --json` and `ls --watch` also consider output from a recognised agent in the last three seconds. `display_state` gives the displayed state, `display_source` the session number it comes from and `display_inferred` whether it was guessed. `activity` and `status` still describe the session itself.

## OSC 7501

- When a program tells its status with `OSC 7501 ; state=…:msg=…:progress=… ST`, the daemon puts it in as the session's told status.
- The query `OSC 7501 ; ? ST` is answered with the same text. It means that the terminal reads this report, and the program starts sending after it gets the answer.

  | `state` of 7501 | The session's status |
  | --- | --- |
  | `working` | busy |
  | `blocked` | waiting. `kind` (`permission`, `question`, `auth`) is used as the note when the note is empty |
  | `done` | done |
  | `error` | error |
  | `idle` | idle |
  | `clear` | Clears the told status |

- `msg` is the note (base64 is decoded. The `=` at the end may be missing).
- A report replaces the whole note. Without `msg` it is emptied. While [the `status` command's note](#the-commands-note) stays, that shows.
- `progress` is the session's progress (the same place as OSC 9;4, [What programs expect](programs.md)). Only 0–100 in a `working` or `blocked` report is read. A report without `progress` leaves the progress that was there as it is.
- When the same key comes several times, the last is read.
- `app` and `title` are not read.
- A report with an `id` is a subtask of the program and is dropped: a session has one status.
- The following reports are dropped.
  - The whole is over 4096 bytes.
  - The decoded note is over 2048 bytes.
  - `state` is missing or is a value not in the table above.
  - `msg` is not base64, or what it decodes to is not UTF-8 or has a control character in it.
- Characters that change the reading direction of text or have no width are taken out of the note.

## Telling the last lines

The sidebar shows the last lines of each session ([Sidebar](sidebar.md)). For a program whose screen ends with its own input box (an agent), the end of the screen is of no use, so it tells the last lines itself.

- `subline-terminal say TEXT` tells them (`Act::Say`, sent with the session's number). It is up to the last 4 lines of the text, without its empty lines.
- Telling empty text leaves the last lines to the screen again.
- They are cleared by the same rule as the told status ([When the told status is cleared](#when-the-told-status-is-cleared)): they are cleared when the process group that was in front when they were told leaves the front, and also when the session's program is changed. The session's program ending does not by itself clear them.
- They are handed over to a hot restart.
- The time they were told is kept (`said_ms` in `ls --json` and `self`, `null` for lines from the screen). When the told status has changed to another state since, they are of the work before. The sidebar draws them faint. They are not cleared by themselves.
- They are separate from the note: the text `peers` prints has the note and not the last lines. JSON (`ls --json`, `peers --json`) has both (`status.note`, `tail`).

## Reading other sessions

- Other programs read the sessions with `ls --json` and `peers`.
- `ls --reports NAME` follows a team by who called whom. The CLI prints only that session (`parent` is `null`) and its descendants, even when folded. It includes identity, state, activity, `status` and `say`. Without `say`, `tail` is empty. Observers need neither screen text nor conversation paths. This filters output, not access.
- `peers` tells the other sessions that work in the same git work tree, and the sessions that work in another work tree of the same repository.
- A session that works is a session that told a status or has in front a program that works by itself (`claude`, `codex`, `gemini`, `aider`, `opencode`).
- The git work tree (tree), the repository's git folder (repo) and the branch are found by the CLI, going up from the session's folder (from [the folder it works in](#the-folder-it-works-in) when the program told one). The daemon knows nothing of git.
- Ended sessions and the session this command runs in are left out. When the folder the command was run in is not inside a git work tree, nothing is printed.
- `peers --changed` tells only the sessions that are not at rest (not idle), and only when they differ from what was told last time. What is compared is the session's number, status and note. What was told last time is kept in `told-ID` in the socket folder (written every time `peers` is run).
- `peers --json` prints `tree`, `same_tree` and `other_trees` as JSON. The form of one session is the same as in `ls --json`.

## The command that waits for a status

```
subline-terminal wait NAME... [--all] [--for STATE[,STATE…]] [--next | --since MARK] [--timeout 20m] [--exit-code]
```

- STATE is `busy`, `idle`, `waiting`, `done`, `error` or `ended`. `--for any` is all of them.
- Without `--for` it is every status but busy. The commonest wait is one that has to end however the work given stops, and leaving out one status would make it wait for ever.
- When one of the sessions named reaches that status, it prints that session's line and ends with 0. The line is the one `status --of` prints (the name, the status and the note).
- The line of a session that ended has its program's exit code in the note's place (`worker<TAB>ended<TAB>3`), empty when there is none (it was killed or replaced). A failed test does not read as passed.
- With `--exit-code` it ends with the exit code of the first session in its lines that ended: 1 when that has no code, 0 when none ended.
- It prints the same line when there is one name. A loop that takes out the sessions that finished does not get another form for the last one.
- When several sessions are at such a status then, it prints a line for each, in the order named. A session that is done does not hide one that waits.
- It ends with 124 when the time runs out (the convention of `timeout`), and with 1 when there is no daemon or one of the sessions named is not there.
- When the session waited for disappears from the list, it counts as `ended`.
- When a session's program is replaced by another (`respawn-pane` of the tmux compatibility, `Act::Respawn`), that session counts as `ended` too. `wait` keeps the program it first saw by its process (`SessionInfo::pid`) and does not end at a status the new program tells. The session keeps its number, so the number alone does not tell the replacement.
- The sessions first found are followed by their ids. One renamed meanwhile is still waited for, and its line has the new name.
- `--timeout` takes `20m`, `90s`, `2h`, `500ms`, several units from the largest down (`9m30s`), or seconds as a number alone. Without it, it waits without end.
- It uses the daemon's subscription to the list. It does not attach to the session. When the connection breaks it connects again (it passes through a hot restart).
- A guessed status counts too. A guess that changes with time is looked at again by the command every second.
- `wait` does not use the first rule of the [guess](#guessed-status) (idle when the shell is in front). Whatever is in front, it guesses by the other rules: busy when there was output within 3 seconds, and idle otherwise.
  - The daemon looks at the program in front when output comes. A command typed into a shell starts after the shell has written that text again (echo), so what was in front at that look is still the shell. By the first rule a `wait --since` after a `send` ends with idle before the command has started.
  - A shell that has just started is in front before it has written its prompt too. By the first rule it is idle before it is ready for text.
  - So for a session with the shell in front, `wait --for idle` can wait until there was no output for 3 seconds, though `status --of` and `ls --json` have it as idle.
  - The first rule does not apply to a session started with a program, so `wait`, `status --of`, `ls --json` and the sidebar guess the same for it.

### Waiting for all

`--all` waits until all the sessions named are finished. It is for when the next work needs the results of all of them.

- It ends when all are at `done` or `idle` at once (with `--for`, at its statuses).
- It ends without waiting for the rest when any is at `waiting`, `error` or `ended`, so that a session that needs something done is not left until the others are finished. When `--for` names that status, the session is waited for like the others: `--all --for ended` ends when all have ended.
- It ends with 0 in both cases, and prints a line for every session named with its status now. It prints them also when the time runs out and it ends with 124.
- `--since` and `--next` are asked of each session. A `waiting` or an `error` from before that time does not end the wait, and an `ended` always does.

### Counting only the statuses after a point

- `--since MARK` counts only a status reached after MARK. MARK is what `send --mark` printed: the time just before it typed the text (milliseconds since the Unix epoch).

  | Status | When it counts |
  | --- | --- |
  | A told status | When it was told at MARK or later |
  | A guessed status | When there was output, a bell or a notification at MARK or later |
  | `ended` | Always |

- Without it, a `wait` run after a `send` can end at once on a status the session had before it got the work (the idle it rested at, the done of the work before).
- Watching the status change does not prevent this. A session that finished its work quickly has passed busy and is at done again before `wait` first looks. Comparing times gives the same result whenever `wait` is run, and when it is run again after its time ran out.
- The command carries MARK, not the daemon. The daemon does not remember a `send`, and `wait` only reads the list.
- The session has to be at rest when MARK is taken. When text is typed into a session at work, the done of that work comes after MARK.
- To send to several sessions in turn, check that all are at rest, then send, and use the MARK of the first `send` alone.
- A guessed status counts once the program has written the text it got again (the echo). A program that writes nothing is not counted. A guessed idle is when there was no output for 3 seconds after that.
- `--next` takes the time `wait` was run as MARK. It is used to wait for the next done of a session that someone else gives work to.

## Why a status is so

`subline-terminal status --of NAME... --why [--since MARK]` prints under each session's line how its status was judged. An agent uses it to find out by itself why a `wait` does not end.

- For a told status it prints what told it (the `status` command, OSC 7501, the hook), when, when the state became what it is (telling the same state again leaves that), and the process group it is bound to.
- For a guessed status it prints the [rule](#guessed-status) that applied.
- `wait` guesses from the output also while the shell is in front ([The command that waits for a status](#the-command-that-waits-for-a-status)). So when the rule differs, it prints one more line with the status and the rule `wait` sees.
- With `--since MARK` it prints whether the status counts as after MARK for `wait --since MARK`.
- When an agent that has a hook (`claude`, `codex`, `gemini`, `opencode`) is in front, no status is told and no hook has ever told one, it says to try that agent's `hook NAME --check`.
- What told it, the group and the time the state became what it is come from the daemon with the list of sessions (`SessionInfo::told`). The time the state changed also decides whether [the last lines](#telling-the-last-lines) are drawn faint.

## Whether the program took what was sent

That `send` ended with 0 says the text was typed, not that the program took it. `wait NAME --taken --since MARK [--timeout 1m]` waits until the program takes a prompt after MARK.

- It goes by the agent's hook. The session keeps the time of the event for a prompt taken (UserPromptSubmit of Claude Code and Codex, BeforeAgent of Gemini CLI, `session.inbox.enqueued` of OpenCode) or for a conversation started anew (SessionStart with `clear`). It is `taken_ms` in `ls --json`.
- Once taken, it prints `NAME<tab>taken<tab>` and ends with 0; with 124 when the time runs out. When the session ends before that, it ends with 1.
- **When no hook has told of the program in front, it says `cannot be confirmed` and ends with 1.** It does not guess from the status or the output. `taken_ms` is `null` then, and 0 when a hook has told but nothing was taken yet. It is `null` again once another program is in front.
- Some agents' hooks first tell at the first prompt, so it waits 5 seconds (or `--timeout`, when that is shorter) before it ends because nothing has told.
- It cannot know that what was taken is the text sent. A prompt the user typed meanwhile counts too.
- **Slash commands mostly cannot be confirmed.** What Claude Code 2.1.355 did when run:

  | Command | UserPromptSubmit |
  | --- | --- |
  | A command of the user's own (`/hello`), `/goal TEXT` | Comes |
  | `/clear` | Does not come. SessionStart (`clear`) confirms it |
  | `/compact`, `/cost`, `/goal clear` | Does not come. A compaction also happens by itself, so its event is not taken as proof |

  In Codex 0.179.0 it comes for `/init` and not for `/compact` and `/new`. In Gemini CLI 0.47.0 it does not come for `/stats`, `/clear` and `/compress` (SessionStart confirms `/clear`). So `send --enter --mark` says this on stderr when the text begins with `/`.
- Text sent to a busy Claude Code counts as taken when it goes into the queue. A `wait --since MARK` after it may first end at the done of the turn that was running. When `send` said `typed-busy`, check that the done is of the work sent.

## Telling the user of a status

- When a session comes to waiting, done or error and stays so for 1.5 seconds, the daemon tells one window (`Notice::State`). When it is busy again before that, nothing is told. This keeps a question answered at once, and work that goes on right after a turn ends, from being told.
- Only a told status is told, and a waiting guessed from the bell or notification of a program known as an agent. Output that stopped is no evidence that the work finished, so done is not guessed.
- A turn's length is from the first busy after a rest to done or error. A waiting in between does not break the turn. A turn whose start was not told is sent with its length unknown, and the window takes it as not short.
- Nothing is told when:
  - a client that shows the session has the focus. The workbench `slc` does not tell its focus, so while the session that `slc` runs in has the focus, every session `slc` shows is taken as looked at.
  - a window received a notification or bell that the program sent itself, from 1.5 seconds before the session came to the status until it is told.
- One window is told. A window says on each of its connections that it is a client that puts notifications up (`Request::Notifies`). When panes show the session, the owner is told, else the pane used last; when none does, the window opened last.
- A session that another session started (a worker) is sent marked as one, and the window puts it up only when `notify.workers` is on. It is a worker when a client other than the user's window set its parent. The session of a pane the user split has a parent too, but is not a worker. A session moved to the top in a window is no longer a worker.
- The window decides by its own settings which statuses to put up (`notify.states`, `notify.done_after`). An error is on together with done, whatever the turn's length.
- A status told before a hot restart is not told again by the new daemon.

## Sending to a phone

- The daemon sends the user messages with `push.command`. It is the one way the terminal and the workbench reach the user when no window is open. No service is chosen for the user: their command decides it.
- Two things are sent: the statuses of sessions, at the same moments as in [Telling the user of a status](#telling-the-user-of-a-status), and messages that programs send with `push` (`Request::Push`).
- Of the statuses, only those `push.states` picks are sent. `notify.done_after` and `notify.workers` hold here too. A status is sent even when the program put up a notification of its own, because that one does not reach the phone.
- With `push.when` at `away`, a status is sent only while nobody is at a window. Somebody is at a window that has the focus and got a key, the pointer or a touch within `push.away_after` minutes. The window measures that with the tick it has anyway and tells the daemon only when it changes (`Request::Present`), not for each key. Of a terminal with `attach --here`, the daemon goes by its focus and what is typed.
- A status that came while somebody was there is kept, and sent once when nobody is any more. One that changed before that is let go of. Three seconds without anybody have to pass first, because the focus is nowhere for a moment as it goes from one window to another and as windows connect again after a hot restart.
- A status's message has the session's name, the status and the note the program gave, and nothing else. The text on the screen and what was said with `say` are not in it.
- The command is run as the list of its arguments, without a shell. The message is given as JSON on standard input, in environment variables, and in placeholders in the arguments. Placeholders are replaced once: one inside the text put in is not replaced again.
- A title is one line of up to 200 bytes, and a text up to 4000 bytes. Control characters other than line breaks and tabs are left out.
- The command has 20 seconds. Past that it is ended, with the processes it started (on Windows, that process alone).
- Up to three run at once and up to ten in a minute. The rest wait and are sent merged into one message, each with an equal share of the room. A session's new status takes the place of its old one that still waits. Up to 100 wait, and of those past that only the number is said.
- `push` says the result once the command ended. A message that has to wait is answered so at once. When a status or a merged message could not be sent, a window's line says why (`Notice::Trouble`), or the next window opened when there is none. It is not sent again.
- A hot restart waits 1 second for commands that run, then stops them. The messages stopped and those that waited are sent by the new daemon. When a command had sent its message just before it was stopped, the same message may come twice.

## Staying awake while work goes on

- With `power.keep_awake` on (off by default), the daemon keeps the computer from going to sleep by itself while there is a session an agent works in. It needs no window, and the screen may turn off. The daemon reads the settings file of its own computer itself.
- How each platform is kept awake:

  | Platform | How |
  | --- | --- |
  | Linux | `systemd-inhibit --what=idle --mode=block`. Only going to sleep by itself is held: closing the lid, the sleep key and choosing sleep work as ever. `sleep` is not used, because logind then refuses a sleep the user asks for as well. It holds logind's `IdleAction` and the desktops that heed logind's `idle` lock, some of which keep the screen on too. A desktop that does not heed it still goes to sleep by its own setting |
  | macOS | `caffeinate -i` |
  | Windows | `SetThreadExecutionState(ES_CONTINUOUS \| ES_SYSTEM_REQUIRED)` in a thread of its own |

- A session at work is one whose program told busy, and one whose agent told nothing and printed within 3 seconds.
- So that a stuck session does not hold it for ever, a session does not count as at work when:
  - for 10 minutes there was no output, no status told and no input from the user.
  - for 12 hours there was only output, with no status told and no input from the user.
- While a session is at work the daemon looks again every 10 seconds, and lets go 30 seconds after the last one finished.
- On Linux and macOS the program runs a `cat` that ends when a pipe the daemon holds closes. So it ends with the daemon, however the daemon ends. A hot restart waits for that program to end first, and the new daemon starts it again.
- When the computer cannot be kept awake, a window's line says why (`Notice::Trouble`), and it is tried again after 10 minutes. With no window, the next one opened says it.

## Claude Code hook

`subline-terminal hook claude` takes a hook event of Claude Code on standard input and turns it into what `status`, `say` and `peers` do. How to set it up is in the [Guide](../guide.md).

- Status:

  | Event | Status |
  | --- | --- |
  | SessionStart | idle, and the note is emptied |
  | UserPromptSubmit | busy, the note emptied |
  | PostToolUse | busy. The files that Edit, MultiEdit, Write and NotebookEdit were given are put in the note (the last three) |
  | PreToolUse (AskUserQuestion, ExitPlanMode) | waiting |
  | PermissionRequest | waiting, with the tool and what it is to do, or the question, as the last lines |
  | Notification (`permission_prompt`, `elicitation_dialog`, `elicitation_url_dialog`, `worker_permission_prompt`, no kind) | waiting |
  | Notification (`idle_prompt`) | idle |
  | Any other Notification | Not changed |
  | PostToolUseFailure | busy. idle when the user stopped it |
  | Stop | done. If the hook, the command or OSC 7501 has already reported error, a late Stop leaves that error in place |
  | StopFailure | error |
  | Interrupt | idle. The user or a program stopped the turn, and no Stop comes |
  | SessionEnd | Clears the told status |

- Last lines:
  - When a prompt is sent, the last lines of the prompt with `› ` put before them.
  - When a turn ends, the end of the last answer (`last_assistant_message`).
  - When it waits for a permission or a question, the text of that notification.
  - When the session starts or ends, they are cleared.
- At Stop it tells `background_tasks` and `session_crons` of the hook's input as [the work left running](#work-left-running): the description of the first and how many more there are.
- At SessionStart it prints `peers`, at UserPromptSubmit `peers --changed`.
- An event that changes the status also tells the `cwd` of the hook's input as [the folder it works in](#the-folder-it-works-in), and `transcript_path` and `claude --resume <session_id>` as [the agent conversation](#the-agent-conversations).
- The session keeps the last time a hook told its status (`hook_ms` in `self` and `ls --json`, `null` when never). When it is `null`, an agent takes it that there is no hook and tells its status itself.
- `hook claude --check` reads Claude Code's user settings (`$CLAUDE_CONFIG_DIR/settings.json`, else `~/.claude/settings.json`) and prints the events of the [Guide](../guide.md) that do not call `subline-terminal hook claude`. It ends with 0 when all do, else with 1. A project's settings files are not read. PermissionRequest is looked for only with the setting `agents.hold_permissions` on, as only [holding a request](permissions.md) needs it.
- Only a Claude Code that is in the session's terminal tells anything (`CLAUDE_CODE_ENTRYPOINT` in the environment is missing or is `cli`). A `claude -p` run inside it, or a Claude Code started by an editor, tells nothing.
- The status and the last lines that the hook told are also written down with [the process group in front](#when-the-told-status-is-cleared). When Claude Code ends and the shell comes to the front, they are cleared even when no SessionEnd came.
- Outside a session or without a daemon it does nothing. It does not fail (a failure would stop the agent).

## The hooks of Codex, Gemini CLI and OpenCode

`subline-terminal hook codex|gemini|opencode` does what the [Claude Code hook](#claude-code-hook) does from the events of each agent. The names and the inputs of the events were read in these versions, and checked by running the real programs without a network.

| Agent | What was read | Version run |
| --- | --- | --- |
| Codex | The source `codex-rs/hooks`, 0.179.0 | 0.179.0 |
| Gemini CLI | `docs/hooks/reference.md` and the source, 0.74.1 | 0.47.0 |
| OpenCode | The types of `@opencode/plugin` 2.6.6 | 2.5.1 |

| Status | Codex | Gemini CLI | OpenCode |
| --- | --- | --- | --- |
| idle, the note emptied | SessionStart | SessionStart | The window starts |
| busy, the note emptied and the prompt shown | UserPromptSubmit | BeforeAgent | `session.inbox.enqueued` |
| waiting, with what it asks | PermissionRequest | Notification (`ToolPermission`) | `permission.asked`, `form.created` |
| busy, the files written in the note | PostToolUse (the files of `apply_patch`) | AfterTool (`write_file`, `replace`) | `session.tool.success` (`edit`, `write`, `patch`) |
| busy | | | `session.execution.started`, a permission or a question answered |
| done, the last answer shown | Stop | AfterAgent | `session.execution.succeeded` |
| idle | Interrupt | | `session.execution.interrupted` |
| error | | | `session.execution.failed` |
| Clears the told status | SessionEnd | SessionEnd | The window ends |

- The commands that open a conversation again are `codex resume ID`, `gemini --resume ID` and `opencode --session ID`.
- An agent that another agent's tool runs does not tell the session's status. The agents mark the environment of the commands their tools run (`CLAUDECODE`, `CODEX_THREAD_ID`, `GEMINI_CLI`, `OPENCODE_TERMINAL`). A new session does not take these variables over, so an agent that an agent started in a session of its own does tell.
- **Codex**'s windows share one background server. The server runs the hooks, so the session number in their environment is that of the window that first started the server, not of the window the event is of. A hook the server runs (a parent process whose command is `codex app-server`) therefore tells nothing. With `[features] daemon_auto_start = false` in `config.toml` each window has a server of its own, and tells. On Windows the parent's command is not read, so there this setting is required.
- Codex's compaction (SessionStart with `source` `compact`) comes in the middle of the work, so it leaves the status and only prints `peers` again. Of a subagent's events only its permission request is told.
- **Gemini CLI** takes a hook's output as JSON only, so `peers` is printed in `additionalContext`. No event comes when a permission is dismissed with Esc: the session stays `waiting` until the next prompt. Nor does one tell a turn that ended on an API error.
- **OpenCode** has no command hooks but plugins. A plugin of the server runs in the server the windows share and does not know which session an event is of, so the plugin of the window (`./tui`) is used. It tells the events of the conversation the window shows and of its subagents. OpenCode 1 has no such plugin, and tells no status. What a plugin prints does not go into the context, so it prints no `peers`.
- Codex and OpenCode also tell their status themselves with OSC 7501. The hooks add the conversation, the prompt and the answer, and the files edited.
- `hook NAME --config` prints what to add to the settings on standard output, and where it goes and how to take it back on standard error. `hook NAME --check` says whether it is there and ends with 0 or 1. Neither changes a file.

### Putting it into the settings and taking it out

`hook NAME --install` and `hook NAME --remove` change the agent's settings file. The settings are the user's and have other hooks in them, so they are changed only when the user calls the command, and in this way:

- The lines that would change are printed first on standard output, for each file, and the command asks. `--yes` does not ask, and `--dry-run` only prints. When standard input is no terminal, nothing is changed without `--yes` and it ends with 1.
- Only the text of what is added or taken is written. Comments, indentation and other hooks stay, and a file with the hook put in and taken out is the file it was.
- The file as it was is kept beside it, with `.before-subline-terminal` after its name. An earlier copy is never replaced: one of another text gets a number after that name, so the file from before the first change stays. The new file replaces the old one once it is written in full, so no agent reads half of one. A file that changed after it was shown, a read-only one and JSON that cannot be read are left as they are. A link stays a link, and the file it leads to is changed.
- The command is written without a path, `subline-terminal hook NAME`, which stays right after an update that installs elsewhere. One written with a path is recognised too. When nothing is at that path, `--check` counts it as missing and `--install` corrects it. It does so too when the program at that path is of another version, which `--check` learns from its `--version`: one with another protocol cannot tell this daemon anything. When no event calls the hook, `--check` says that it is not set, without the events, so that a hook that was never set can be told from a damaged one.
- Only a command that is this hook and nothing else is taken out. A script of the user's that calls it is the user's.
- For Codex, `daemon_auto_start = false` goes into `config.toml` too. A comment above marks it, and it is taken out again only with that mark.
- OpenCode's plugin folder is written by this program alone, so no copy of it is kept.
