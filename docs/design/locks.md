# Locks on shared resources

[← Design](../design.md) · [한국어](locks.ko.md)

Several sessions share what only one may use at a time (benchmarks, a device, a port). A lock with a name keeps them taking turns, and shows who holds it.

## The command

- `lock NAME [--timeout DUR] -- COMMAND...` waits until nobody holds NAME, takes the lock, runs COMMAND, and lets go of the lock when COMMAND ends.
- It ends with COMMAND's exit code: 128 and the signal's number when a signal ended it, 127 when COMMAND could not be started. When `--timeout` passes before it takes the lock, it ends with 124.
- When it begins to wait, it prints once on stderr who holds the lock.
- COMMAND is run directly, not through a shell.
- Ctrl+C reaches COMMAND too (the same process group). `lock` waits for COMMAND to end before it lets go, so that nobody else takes the lock while COMMAND cleans up.
- A SIGTERM that `lock` gets while COMMAND runs is passed on to COMMAND, and for the same reason `lock` waits for COMMAND to end. A tool that runs commands with a time limit may signal the `lock` process alone.
- SIGKILL cannot be passed on. When it ends `lock`, the lock is let go and COMMAND runs on.
- A name is any text. There is no list of names set beforehand.

## Who holds and who waits

- The daemon keeps the locks in memory. A lock is there only while someone holds it.
- Those waiting take it in the order they asked.
- A lock is bound to the connection of the `lock` command and to the session the command runs in (`SUBLINE_TERMINAL_ID`). It is let go when COMMAND ends, when the connection closes (the command was killed), and when the session ends or its program is replaced by another (respawn). So nothing that dies leaves a lock behind.
- A `lock` command whose lock was let go because its session ended is told so. One that waited ends with 1; one that held it writes it on stderr and goes on waiting for COMMAND.
- Outside a session `lock` works the same. Its holder has no session and is shown by its pid.
- Why the daemon and not a file lock: a file lock (`lockf`) does not tell who holds it, so those waiting learn nothing until they time out. The daemon knows the holder with its session and its time, and shows them.
- There is no `wait --for unlocked`. `lock` waits itself, and when the lock is free, waiting and taking are one step, so nobody comes in between.

## Where they are seen

- The sidebar: on the second row of a session's item, after the progress, a lock held shows as `holds bench 12min` (in the accent colour), and a lock waited for as `waits for bench (lead)` (yellow). In the brackets is the holder's session name, or `pid N` outside a session ([Sidebar](sidebar.md#a-sessions-item)).
- `ls --json`: every session has `locks`. For each lock held or waited for: `name`, `held`, `since_ms`, and while it waits, the holder (`holder`: `session`, `pid`, `command`, `since_ms`).
- `locks [--json]`: each lock with its holder and those waiting, in order: the session's name and number, the pid, for how long, and the command.

## Through a hot restart

- The locks are in the state a hot restart hands over (the field after where the layouts in auto are, [The format of the state handed over](sessions.md#the-format-of-the-state-handed-over)). With each holder and each waiter goes the number its command asked with (a token).
- The hot restart closes the `lock` commands' connections. Each connects again (it tries for 5 seconds) and asks again with the same token, and goes on where it was: holding the lock when it held it, waiting in its place when it waited.
- One that does not ask again within 10 seconds is let go, and the lock passes on.
- Why they are handed over: a hot restart comes with every install, and a benchmark that holds a lock runs long. Without handing them over, another would take the lock while the holder's COMMAND still runs.
- When the daemon ended instead of a hot restart, the locks are gone with it. A holder's command that cannot take its lock back writes so on stderr and goes on waiting for COMMAND.
