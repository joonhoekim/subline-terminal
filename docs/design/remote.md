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
- **The sessions stay on that machine**: when the connection is lost, they stay in that machine's daemon. The window stays and attaches again ([When the connection is lost](#when-the-connection-is-lost)).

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
- **What ssh asks**: a password, a passphrase, a one-time code and a host key never seen are asked [in the window](#what-ssh-asks). An ssh connection to that machine already up (ControlMaster) is used, and then nothing is asked.
- **Which machine**: a window on another machine shows `⇄ HOST` on the accent colour beside the topbar's sidebar button, and the sidebar's title is `⇄ HOST · N`. The window's title begins with `HOST: `. While it is disconnected, the topbar and the context line say so ([When the connection is lost](#when-the-connection-is-lost)).
- **Close remote connection**: it comes first in the remote dialog and the command palette of a window on another machine. It closes this window, starts a window on this machine in its place, and lets the connection to that host go (a `let-go` file in the relay's folder). When no other window uses that host, the relay and the ssh connection end at once; otherwise they end as those windows close. The sessions stay on that machine.
- **Open a local window**: it leaves the remote window as it is and starts one more window without the remote variable.

### What ssh asks

A window has no terminal for ssh to ask in. While a window reaches a machine because the user asked for it, ssh asks through `SSH_ASKPASS`: it starts this program, which passes the question to the window over a local socket and gives ssh the answer on its standard output.

- **What shows**: what ssh said is above the window's context line, with the host's name, and the answer is typed on that line. A password, a passphrase or a code shows as dots only. Enter sends it and Esc gives up reaching the machine. All keys, pasted text and an input method's go to the question until it is answered.
- **One at a time**: a second question waits until the first is answered. A password that was not taken is asked again, saying so. When ssh stops waiting for the answer (the connection was cut, five minutes passed), the line says so and what was typed is dropped. The keys go back to the session after Enter or Esc. Otherwise the rest of a password would be typed into the session.
- **Between two questions**: after an answer, ssh takes a moment to let the user in or to ask again. What is typed then shows as dots on the line and goes to no session. The next password or code ssh asks for has it as its beginning. A question whose answer shows, one about a host key, does not get it, and what is typed on there shows as dots until Enter, Ctrl+U or Backspace clears it. What another machine's ssh asks meanwhile waits. When ssh is through without asking again, it is dropped and the line says so until Enter or Esc.
- **Whose words they are**: a machine can put any text in its question, one that looks like the question for this machine's key too. ssh puts `(user@host)` before it. That first row and the end of a long text are always shown, and what is between them is left out. No control character of it is.
- **A host key never seen**: ssh's words with the fingerprint are shown. In a small window, where they do not all fit, the fingerprint stays. Typing `yes`, or the fingerprint itself, accepts it. Enter alone does not, so that no key is accepted by habit.
- **A host key that changed**: it cannot be accepted in the window. ssh refuses it and the reason shows, with `StrictHostKeyChecking accept-new` as well. ssh in a terminal says which key it is and how to let the old one go. Only a user who set `StrictHostKeyChecking no` has told ssh to go on with a changed key, and the window changes nothing in that.
- **Where the answer goes**: only to that ssh. It is in no log, argument, environment variable or setting, and the memory that held it is cleared. The socket is in the relays' folder, which only the user can open, and is there only while the machine is reached.
- **A program of the user's**: with `SSH_ASKPASS` set and `SSH_ASKPASS_REQUIRE` `force` or `prefer`, that program asks and not the window.
- **What is not asked**: a try the window makes by itself, a copy of files and the relay's own ssh ask nothing.

### The list of machines

`remote --list` prints the machines the remote dialog lists, one on a line, or those named after it. `--json` prints one JSON array for programs.

- **Without the network**: when each was reached last, whether an ssh connection of the relay's to it is up, and the version that was there the last time. The version is kept in the relay's folder each time a machine is reached. Whether the connection is up is asked of the local ssh, as its socket can outlive it.
- **`--check`**: reaches each machine through ssh, up to 16 at a time, and says which answered, with the version there. ssh asks nothing here: a machine that wants a password is one that was not reached. Each has 15 seconds. The exit code is 1 when one was not reached.
- **The JSON**: `host`, `connected`, `reached` (seconds since 1970, or null), `version`, `protocol`, `compatible` (whether a window here can attach there), and with `--check` `reachable` and `error`.

### When the connection is lost

A window on another machine stays open while the network is away or this machine sleeps. The panes keep their places and the last rows, and the sessions go on over there. (A window on this machine's daemon closes when the daemon does not come back within 10 seconds: [Panes](panes.md#connections-to-the-daemon).)

- **What shows**: the window's context line says that the connection to HOST is lost and in how many seconds it is tried again, and the topbar's `⇄ HOST` says "disconnected". Enter, a press on the line, or "Reconnect to the remote machine now" (first in the remote dialog and in the command palette) tries at once. Closing the window and "Close remote connection" work as before.
- **When it is tried**: for the first 10 seconds one try after another, then after 2, 5, 10, 20, 30, 60, 120 and 300 seconds, and every 300 seconds from then on. A connection that goes again within 60 seconds is not tried at once but goes on from the interval it was at. It is tried at once when the clock shows that this machine slept, when the address this machine would send from changes or comes back, and when another window or a command in a terminal has an ssh connection to that machine up. To know the last two, only the routing table and a file are read. Nothing is sent. An ssh connection that a try of the window itself left up does not count. The line counts the last 10 seconds one by one, and before that by tens and by minutes, so that a window left disconnected is hardly drawn.
- **After a sleep**: ssh takes up to 30 seconds to notice a dead connection. The window asks the daemon for the list of sessions as it wakes, and takes the connection as lost when no answer comes within 10 seconds.
- **A try**: on a thread, `ssh HOST subline-terminal proxy --check` attaches to the machine and asks how long it has been up. The relay's ssh then share that connection. A try that takes more than 40 seconds is ended with everything its ssh started. When a shared connection that was up already does not answer within 8 seconds, it is ended and a new one is made.
- **Passwords and host keys**: the tries the window makes by itself use `BatchMode=yes`, so ssh asks nothing. When ssh would have to ask, the line says so and nothing is tried until the user asks for it. What ssh asks in that try is asked [in the window](#what-ssh-asks). Attaching with `remote HOST` in a terminal does as well: the window sees that connection and uses it.
- **A host key that changed**: the line says that it changed, which may be an attack, and that `ssh HOST` in a terminal says which key. In a narrow window the line takes the rows it needs, up to 12, so that the command can be read whole. So does any other error shown there, and in the remote dialog the reason a machine was not reached. Nothing is tried until the user asks for it.
- **What was typed just before**: what is typed is sent once and never again. When nothing was heard from the session after what was typed last, the line says that it may not have arrived. The screen shows what did once the window is back.
- **What is typed**: keys and pastes are not sent, now or later, and the line says so. A command sent minutes later could run on something else. What needs the daemon (a new session, finding, the command history and the like) says the same and changes nothing. Selecting and copying what is on the screen, moving between panes and closing them work. Scrolling stays on the rows there are.
- **Once it is back**: the window waits for the list of sessions and then attaches each pane to its session, by the name it has now. Sessions that ended meanwhile are named on the line, and their panes close as when a session is cleared away. When the machine has been up for less time than the window was attached to it, the line says that it was restarted. When none of the sessions are there but the machine did not restart, it says that the daemon was started anew. A daemon numbers its sessions from 1 each time, and names may come again too, so a session is the same one when its number and its process are. One with the same number and name and another process (its program was replaced) counts only while another session shows that the daemon is the one there was. The words go when something is typed, or after 60 seconds.
- **Another version**: when that machine's daemon speaks another protocol, the line says so and nothing more is tried until the user asks. When this machine's program was installed anew, the window becomes the new one once the machine is reached.

### Pasting and dropping files

A program on another machine cannot read this machine's files. So files pasted into or dropped on a window on another machine are copied there first, and then their paths there are typed, quoted, as one paste.

- **What is taken**: files of any kind, several at once, and a clipboard picture (as a PNG). When a program puts both files and text on the clipboard, a window on another machine takes the files, as the paths in the text are this machine's. A picture shows as a thumbnail once it is there.
- **The way**: each file goes through an `ssh HOST subline-terminal proxy --receive` of its own, which shares the machine's one ssh connection. The relay carries the panes, and a large file in it would hold up the screen. The protocol does not change either. The name goes in the data, before the contents, so no shell of that machine reads it.
- **Where it is kept**: each file is in a new folder of its own (`slt-upload-…`, only its owner can look in) in that machine's temporary folder. The name keeps no folder, control character or anything a file system refuses, and at most 200 bytes. A file that does not come whole is removed. Those older than 7 days are removed when the next file comes, by the same rule as the PNGs of clipboard pictures on this machine.
- **Order**: files are copied one after another and their paths typed in the order they were pasted. Keys and pastes for that pane wait and go after the paths. Files pasted during a copy take their place in that order. Up to 1 MiB waits. Beyond that the input is refused, with the reason on the line.
- **What shows**: the pane's line shows the percentage, which file it is and its name. Esc or a press at the line's right cancels.
- **When it fails**: all the files are looked at before the first is sent. A folder, a file larger than `remote.upload_limit` (100 MB by default) or one that cannot be read stops them all, and the reason is shown. When a copy fails or is cancelled, what was typed meanwhile goes to the session, but no further than the first Enter: otherwise a message would be sent without its file. The line says so. This holds as well when files pasted later do arrive.
- **When it ends early**: showing another session in the pane, closing the pane, the session ending and a lost connection cancel the copy. When the connection is lost, what waited for the copy is not sent, and the line says so.

### Files and folders there

- **Opening a path**: Ctrl+click, hints and [Open link] on a path of the machine's text open that machine's file. Which of the words is a path cannot be looked up here, so what looks like one is underlined: it has a folder in it, or a name with a kind (`main.rs`). With `links.click = "plain"` a path there still takes Ctrl+click, as much that looks like one is none. A press asks the machine for the first that is there, in the order this machine's paths are looked for ([Input](input.md#file-path-links)), from the session's folder and the top of its git work tree.
- **The way**: each question is an `ssh HOST subline-terminal proxy --files` of its own over the machine's one connection. The paths go in the data, so no shell of that machine reads them. Only a regular file is read. An answer with another file name than the one asked for is not taken.
- **The copy**: the file is copied into a new folder of its own (`slt-fetched-…`, only its owner can look in) in this machine's temporary folder, to be read only. It opens with `open.file`, else with the desktop's program. Changes to it do not go back. A file larger than `remote.fetch_limit` (20 MB by default) is refused. Copies older than 7 days are removed when the next file comes. The line shows how far it is, and Esc stops it.
- **Asked first**: without an `open.file`, the desktop picks the program by the file's kind, and for some kinds (`.desktop`, `.jar`, `.exe`, `.html`) that program runs what is in them. Only kinds known to be shown and not run open at once. For the others the line asks, before the file is fetched: Enter opens it and any other key does not. A desktop may also go by what is in the file, so one that is a program, a page or a `.desktop` inside under another name is asked about once it is here. The machine decides when that is, and the user may be typing: only a press on the line opens it, and typing lets it go.
- **The editor's own remote mode**: with `open.remote_file` set (`code --remote ssh-remote+{host} --goto {}:{line}:{col}`), that program is given the machine and the path there and nothing is copied. `open.remote_folder` opens the top of the session's git work tree the same way: "Open the folder in the editor" in the remote dialog and the command palette. Without it the entry opens the setting. The programs are run without a shell, and a path is given only when it is absolute and has no control character.
- **A session in a folder**: `new-session-in` ("New session in a folder", no key by default) lists the folders of the window's machine, from the session's folder on. Typing finds among them or writes a path, Enter goes in, and the first row starts a session in the folder shown. It works on a window of this machine too. In a terminal it is `new -d --cwd FOLDER`.

### Ports there

A server that a session's program starts on that machine listens on that machine. Its port can be opened on this one.

- **Forwarding a port**: the remote dialog and the command palette list the ports the sessions' programs listen on ("Forward port N"). A number typed in the remote dialog forwards that port. `remote HOST --forward PORT` does so from a terminal until Ctrl+C.
- **What is open here**: 127.0.0.1 only, whatever `GatewayPorts` in the ssh settings says. The port has the same number when it is free on this machine's loopback, else another. The dialog lists each with "Open localhost:N" and "Stop forwarding". `remote HOST --ports` and `--stop PORT` do the same in a terminal.
- **Offered**: when a program of a session shown in the window starts to listen on a port, the window's line offers to open it for 20 seconds. Only a press on the line takes it, as the keys are the session's. A line that is up is not changed for another port, and after three offers in a row that nobody took no more come until a port is opened. A port the system picked is only listed, as most of those are nobody's to open. `remote.offer_ports = false` turns the line off.
- **Nothing opens by itself**: the machine only says what listens there. A port opens here when the user presses, chooses or types it. A link of a program to a `localhost` port not open yet is asked about when its words may be others than its address (OSC 8). An address written out is what the user pressed, so the press opens the port and then the browser.
- **What a page there can reach**: a page opened through a forward runs in this machine's browser as `localhost`. A browser gives the cookies of `localhost` to every port of it, so that machine's server is sent those of this machine's own servers. Forward the ports of machines you trust.
- **Links**: `http://localhost:PORT` and the other names of the loopback (`*.localhost`, `127.0.0.1`, `[::1]`, `0.0.0.0`) in a session's text mean that machine. They open at the port here.
- **Who holds them**: the relay, which has the machine's ssh connection. It has that connection forward the port (`ssh -O forward`), so nothing else is started for one. The ports last as long as a window or a command uses the machine. After a lost connection the relay opens them again, and when it has ended the window has a new one do so, on the same number here when it is free.
- **Finding them**: the relay runs one `ssh HOST subline-terminal proxy --ports`, which looks at the machine's listening sockets every 2 seconds and says each change. A socket counts when a process below a session's holds it and it listens on the loopback or on every address. This works on Linux. On another system a port is forwarded by its number.
- **Limits**: it takes one of the sessions sshd allows on a connection (`MaxSessions`, 10 by default). An sshd that forbids forwarding (`AllowTcpForwarding no`) refuses a port when something connects to it, not when it is opened.

### The client in remote mode

A client in remote mode does nothing that does not suit that machine's daemon.

- **It starts no daemon**: when the relay does not answer, it starts the relay. A daemon of this machine started after the connection was lost would show its empty list of sessions as that machine's.
- **It asks for no hot restart**: a program installed on another machine is of another build (the program file's size and modification time) even at the same version, and this machine's program path is not on that machine. The window does not become a new install by the daemon's build either.
- **It tells no environment**: the sessions start with the environment of that machine's daemon. This machine's `PATH`, `WAYLAND_DISPLAY`, `SSH_AUTH_SOCK` and the like do not suit that machine.
- **It gives no folder of this machine**: new sessions start in that machine's home folder, unless a folder there is chosen ([Sessions and the daemon](sessions.md#environment-and-shell)). A split passes the session's folder on without checking it on this machine. A new window opens in a folder of this machine.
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
