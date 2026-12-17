# Sessions on another machine

[← Design](../design.md) · [한국어](remote.ko.md)

This document is about using sessions that run on another machine from a window on this machine: what works now, and the way to attach to another machine's daemon and its order.

## What works now

- **The remote shell's integration**: with `shell_integration.ssh` on, `ssh HOST` typed in a session starts a bash with the integration on the remote machine ([Shell integration](shell-integration.md#the-remote-shells-integration)).
- **Keeping remote work**: the daemon does not keep another machine's sessions. Remote work that must live through a lost connection is kept by tmux on the remote machine ([Guide](../guide.md#using-it-with-tmux)).
- **Seeing another machine's sessions**: ssh into that machine and `attach --here` there ([passthrough attach](attach-here.md)). It can be done in one step, as `ssh -t HOST subline-terminal attach --here NAME`, so a phone's ssh app does it too. While attached that client is the `owner`, so the session takes the size of its screen, and a window that shows the same session draws it at that size. When it leaves, the session goes back to the window's size.
- **Reading another machine's status**: `ssh HOST subline-terminal events` or `ls --json` gives the remote daemon's sessions and status as JSON. Unlike the protocol, this JSON keeps a promise between versions ([The JSON programs outside read](protocol.md#the-json-programs-outside-read)).

When many sessions run on another machine, one ssh shell does not show them together. Each needs its own `attach --here`, and the window's features (the sidebar, status, panes) are not there.

## The way: the daemon's socket is forwarded by ssh

A window on this machine attaches to another machine's daemon socket forwarded by ssh.

- **The daemon opens no network**: ssh does the authentication and the encryption. The daemon takes only the same user's local socket, as now.
- **The screen is drawn on this machine**: the daemon sends the cells' contents, so less passes than with a remote desktop such as VNC, which sends pixels, and the fonts, zoom and input method are this machine's.
- **The sessions stay on the remote machine**: when the connection is lost, they stay in that machine's daemon. Attaching again goes on from there.

The three below are done in order. Each is used before the next is decided.

### Attaching to a forwarded socket as it is

The client attaches to the socket `SUBLINE_TERMINAL_SOCKET` points at. So the code of now attaches like this, and the list of sessions, the sidebar, the screen and the input pass.

```sh
ssh -N -L /tmp/remote.sock:REMOTE_SOCKET HOST
SUBLINE_TERMINAL_SOCKET=/tmp/remote.sock subline-terminal
```

`REMOTE_SOCKET` is the remote machine's daemon socket (`$XDG_STATE_HOME/subline-terminal/sock`). The code of now does things that do not suit another machine's daemon.

- **It asks for a hot restart**: when the daemon that answers is of another build (the program file's size and modification time) than this machine's `subline-terminald`, it sends `HotRestart` with this machine's program path. A program installed on another machine is of another build even at the same version, so the commands that start a daemon (the window, `new -d` and so on) send it every time they attach. The remote daemon execs that path on the remote machine, and when the path is not there the connection fails.
- **It starts a daemon**: `connect_or_start` starts a daemon when nothing answers on the socket. After the forwarding is lost, this machine's daemon starts on the socket file left behind, and new sessions are made in it. `ls` prints nothing and ends with 0, which looks the same as having no sessions.
- **It gives this machine's environment and folder**: the client sends its whole environment with `Request::Environment` on every connection, and the daemon starts the sessions that connection makes with that environment, in the client's current folder. So remote sessions get this machine's `PATH`, `WAYLAND_DISPLAY`, `SSH_AUTH_SOCK` and the like.
- **It looks at this machine's files**: a file link is opened on this machine, and the pointer looks for a git worktree by the remote path on this machine.
- **On macOS a later window attaches to the first process's socket**: on macOS one process opens many windows. What a later window hands over is the sessions' environment, and the process reads the socket path from its own environment.
- **The versions must be the same**: a client and a daemon of different versions share four messages only. On this machine a hot restart matches them, but another machine's daemon cannot be replaced with this machine's program.

With a path that is not there in `SUBLINE_TERMINALD`, the client neither starts a daemon nor hot restarts. It is used to try this without the first two.

The daemon sends nothing while there is no output. So a connection that dropped silently is noticed by ssh's keepalive (`ServerAliveInterval`). The screen is sent as cells without compression, and compressing it makes it much smaller (`ssh -C`).

### A command that attaches to one machine

One command such as `attach --remote HOST` does the forwarding and the attaching together.

- It forwards the remote daemon's socket to a socket on this machine by ssh. `StreamLocalBindUnlink` clears a socket file left behind, and `ServerAliveInterval` notices a connection that dropped silently.
- It neither starts nor hot restarts the remote daemon. When there is no daemon on the remote machine or its protocol differs, it says so and ends.
- It gives the remote sessions neither this machine's environment nor its folder.
- There are two ways to attach. One is the socket forwarding above. The other runs the remote program with `ssh HOST` for each connection and joins its standard input and output to the remote daemon's socket. The second works with the protocol of now as it is. In it the remote program finds the remote socket, and can start the daemon or hot restart it into the remote machine's own program. It works when sshd forbids socket forwarding (`AllowStreamLocalForwarding`).
- One window serves one machine. That window's sidebar shows that machine's sessions.

The command's name and form are not decided yet.

### Several daemons in one sidebar

One window's sidebar shows the sessions of several machines together. What is in [Open questions](../open-questions.md#attaching-to-another-machines-daemon) is decided first.

- By which machine's clock the times of `send --mark` and `wait --since` are taken.
- How a message between panes of different machines shows.

Whether it is needed is decided after the command that attaches to one machine has been used.
