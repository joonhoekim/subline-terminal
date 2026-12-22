# Sessions on another machine

[← Design](../design.md) · [한국어](remote.ko.md)

This document is about using sessions that run on another machine from this one: what works now, and how `remote` attaches to another machine's daemon and why.

## What works now

- **Another machine's sessions in a window**: `remote HOST`, or "Open a window on HOST" in the command palette, opens a window attached to that machine's daemon through ssh. The sidebar, status and panes work on that machine's sessions. `remote HOST COMMAND` runs the command on that machine's sessions ([Attaching with `remote`](#attaching-with-remote)).
- **The remote shell's integration**: with `shell_integration.ssh` on, `ssh HOST` typed in a session starts a bash with the integration on the remote machine ([Shell integration](shell-integration.md#the-remote-shells-integration)).
- **Keeping remote work**: what is done through an `ssh` typed in a session hangs on that ssh connection. Remote work that must live through a lost connection is kept by that machine's daemon (`remote`) or by tmux on the remote machine ([Guide](../guide.md#using-it-with-tmux)).
- **Seeing it in another terminal**: with `ssh -t HOST subline-terminal attach --here NAME` another terminal (a phone's ssh app and the like) draws that machine's session ([passthrough attach](attach-here.md)). While attached that client is the `owner`, so the session takes the size of its screen, and a window that shows the same session draws it at that size. When it leaves, the session goes back to the window's size.
- **In a phone's browser**: `serve` runs on that machine, and the page is opened through an ssh tunnel or a private network. It does not attach, so the session's size does not change ([The page in a phone's browser](web.md)).
- **Reading another machine's status**: `ssh HOST subline-terminal events` or `ls --json` gives the remote daemon's sessions and status as JSON. Unlike the protocol, this JSON keeps a promise between versions ([The JSON programs outside read](protocol.md#the-json-programs-outside-read)).

## Attaching with `remote`

The windows and commands of this machine attach to another machine's daemon through ssh.

- **The daemon opens no network**: ssh does the authentication and the encryption. The daemon takes only the same user's local socket, as now.
- **The screen is drawn on this machine**: the daemon sends the cells' contents, so less passes than with a remote desktop such as VNC, which sends pixels, and the fonts, zoom and input method are this machine's.
- **The sessions stay on that machine**: when the connection is lost, they stay in that machine's daemon. The window attaches again.

### The way a connection takes

The client attaches to this machine's relay socket, and the relay joins each connection to that machine's daemon socket through an `ssh HOST subline-terminal proxy` of its own.

- **Remote mode**: with `SUBLINE_TERMINAL_REMOTE=HOST`, a client attaches to `remote/HOST/sock` under the folder of this machine's daemon socket instead of that socket. `remote HOST [COMMAND...]` runs COMMAND (a window when none) with this variable. The new windows and commands a window of this machine starts inherit it.
- **The relay**: when nothing answers on that socket, the client starts the relay (`remote HOST --relay`) apart. It ends when 60 seconds pass with no connection, or at once when it was let go (`Close remote connection`) and no connection is left. On Linux each window may be a process of its own, so the relay is outside the windows.
- **ssh**: the ssh the relay starts share one connection to each machine with ControlMaster. The master socket is in the relay's folder and ends with the relay. `ServerAliveInterval` notices a connection that dropped silently within 30 seconds. What ssh says goes to `relay.log` in the relay's folder.
- **The first connection**: `remote HOST` first runs that machine's `subline-terminal --version` through ssh in the terminal the command was typed in. A password or a host key is asked then, and the relay's ssh share that connection. When ssh does not reach the machine or there is no subline-terminal there, it says so and ends.
- **That machine's end**: `proxy` starts the daemon or hot restarts it into the program installed on that machine, as a window does, and then joins its standard input and output to the daemon socket.

Why this way and not socket forwarding (`ssh -L`):

- That machine's program finds that machine's socket path.
- Starting the daemon and hot restarting it is done with that machine's program too. A client attached to a forwarded socket asks for a hot restart with this machine's program path.
- It works when sshd forbids socket forwarding (`AllowStreamLocalForwarding`).

### From a window

A window attaches to another machine without typing a command too.

- **Where**: the topbar's remote button, [⇄ Remote] at the bottom of the sidebar (that host's name on a window on another machine) and `remote` bring up the [Opening a remote window](window.md#opening-a-remote-window) dialog. The command palette has an entry for each host too.
- **The machines listed**: each machine has "Open a window on HOST". The machines attached to before (the last first) and the `Host` names of `~/.ssh/config` (and the files it `Include`s) are listed. Names that are patterns (`*`, `?`, `!`) and this window's machine are left out. A machine attached to is kept as a `host` file in the relay's folder.
- **A destination typed**: when what is typed is an ssh destination not listed, "Open a window on" it comes last. So that it does not come with any word, it comes only when the text has `@`, `.` or `:`, or nothing else is found.
- **Reached first**: when one is chosen, the window reaches that machine with ssh on a thread and says it is connecting meanwhile (on the row, in the dialog; on the context line, from the command palette). Once reached, it starts that machine's window (`remote HOST`) apart. When it cannot be reached, the last line ssh said is shown in the same place and no window is started, as a window started with no terminal has nowhere to show a failure.
- **Passwords**: a window has no terminal, so ssh attaches with a key or an agent, or asks for a password only when it has an askpass program to ask with. An ssh connection to that machine already up (ControlMaster) is used.
- **Which machine**: a window on another machine shows `⇄ HOST` on the accent colour beside the topbar's sidebar button, and the sidebar's title is `⇄ HOST · N`. The window's title begins with `HOST: `. While ssh dropped and it attaches again, the topbar says so.
- **Close remote connection**: it comes first in the remote dialog and the command palette of a window on another machine. It closes this window, starts a window on this machine in its place, and lets the connection to that host go (a `let-go` file in the relay's folder). When no other window uses that host, the relay and the ssh connection end at once; otherwise they end as those windows close. The sessions stay on that machine.
- **Open a local window**: it leaves the remote window as it is and starts one more window without the remote variable.

### The client in remote mode

A client in remote mode does nothing that does not suit that machine's daemon.

- **It starts no daemon**: when the relay does not answer, it starts the relay. A daemon of this machine started after the connection was lost would show its empty list of sessions as that machine's.
- **It asks for no hot restart**: a program installed on another machine is of another build (the program file's size and modification time) even at the same version, and this machine's program path is not on that machine. The window does not become a new install by the daemon's build either.
- **It tells no environment**: the sessions start with the environment of that machine's daemon. This machine's `PATH`, `WAYLAND_DISPLAY`, `SSH_AUTH_SOCK` and the like do not suit that machine.
- **It gives no folder**: new sessions start in that machine's home folder ([Sessions and the daemon](sessions.md#environment-and-shell)). A split passes the session's folder on without checking it on this machine. A new window opens in a folder of this machine.
- **It ends when the versions differ**: a client and a daemon of different versions share four messages only. It says so and ends, and both machines need the same version installed.
- **The daemon is managed on that machine**: `daemon status` and `daemon restart` say to run them there.

Some things look at this machine.

- A file link is opened on this machine, and the pointer looks for a git worktree by that machine's path on this machine.
- On macOS one process opens many windows. The folder of that process's socket differs for each machine, so each machine gets an app process of its own.

The daemon sends nothing while there is no output. The screen is sent as cells without compression, so on a slow line ssh's compression (`Compression yes`) makes it much smaller.

### Several daemons in one sidebar

One window's sidebar shows the sessions of several machines together. What is in [Open questions](../open-questions.md#attaching-to-another-machines-daemon) is decided first.

- By which machine's clock the times of `send --mark` and `wait --since` are taken.
- How a message between panes of different machines shows.

Whether it is needed is decided after `remote` has been used.
