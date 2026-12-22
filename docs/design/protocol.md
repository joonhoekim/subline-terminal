# Between the daemon and the terminal

[← Design](../design.md) · [한국어](protocol.ko.md)

The daemon hands interpreted state over to the terminal, not bytes. The daemon interprets what the PTY writes (`alacritty_terminal`), and the terminal gets only the cells that show and draws them. So attaching again costs nothing: a window needs only the screen as it is at the moment it attaches, and does not get past output again to interpret it.

The daemon and the terminal of its own are made together and change together. Another terminal attaches by bytes in a separate way ([passthrough attach](attach-here.md)).

## Channel and serialisation

- The channel is a Unix socket of the same user. Where the socket is is in [Sessions and the daemon](sessions.md).
- A message is a Rust type (`Request`, `Notice`) serialised with postcard, with a little-endian u32 length in front. A message whose length is over 64MiB is not read and is taken as an error.
- What a client sends is a `Request`, and what the daemon sends is a `Notice`.

## Versions

- The daemon and the terminal change together in the same repository, so the protocol has one version (`proto::VERSION`). It is raised when the messages change.
- The client first tells its version with `Request::Hello`, and the daemon tells its version and the stamp of its program file with `Notice::Hello`.
- The side that compares the versions is the client. The daemon answers without looking at the client's version.
- When the versions do not match, the terminal says so. When the daemon is an earlier version, the client of a command that starts the daemon requests a [hot restart](sessions.md), and when the daemon is a newer version it does not.
- A client and a daemon of different versions share only four messages: what it takes to exchange hellos, to request a hot restart and to refuse it. This is because a new client uses them to speak to a daemon of an earlier version and have it hot restarted. These four are the first variants of their enums, and their place in the enum and their fields are the same in every version from the first protocol published. Tests fix those bytes.

  | Message | Place in the enum | Fields |
  | --- | --- | --- |
  | `Request::Hello` | First | `version: u32` |
  | `Request::HotRestart` | Second | `program: PathBuf` |
  | `Notice::Hello` | First | `version: u32`, `build: String` |
  | `Notice::Error` | Second | `String` |

- A daemon earlier than the first protocol published has other messages in those places, so a hot restart cannot be requested of it. The client recognises it by the answer to its hello (a lower version, not a hello, or an answer that cannot be read), makes no request and ends with an error ([Sessions and the daemon](sessions.md)).

- The other variants can change with the version. A new variant goes at the end of the enum.
- The version is raised at every step that changes the protocol. This is so that two builds with different enums do not attach with the same version, even when one is installed between steps.
- After the versions are matched, the client tells on each connection the environment of the sessions that connection makes (`Request::Environment`). [Sessions and the daemon](sessions.md).

## Sending the screen

- The terminal gets only the cells that show. As much of the scrollback as is needed is fetched when the user scrolls up (`Request::Scroll`: how many lines above the bottom it looks at, and how many more lines above that it gets).
- The daemon compares with the screen it last sent to each client. When the size, the number of extra lines above, the table of links and the pictures are the same, it sends only the lines that changed (`Notice::Rows`). Otherwise it sends the whole screen (`Notice::Screen`).
- When a client attaches to another session or the session's program changes (`Notice::Attached`), the next screen is sent whole.
- Screens that have piled up are dropped and only the last is sent.
- Output that comes close together is sent in one go: soon after the output settles, and once a frame while it goes on.
- So that a window that is scrolled up keeps the place it was showing, a screen carries the number of lines that new output pushed up (`scrolled`). They are counted after the scrollback is full too. For a window looking at the bottom it is 0.
- The number of lines that the dropped screens pushed up is added to that of the screen sent.

## What the daemon knows of a session

Besides the screen, the daemon holds semantic information about a session and sends it in the list of sessions (`SessionInfo` of `Notice::Sessions`). It is used for the list and for the "waiting for input" mark.

| What | Where from |
| --- | --- |
| The name, the number, the number of windows that show it, the time it was last used | [Sessions and the daemon](sessions.md) |
| The current folder, the program in front | [What programs expect](programs.md) |
| The title, the time of the last output, the exit code, the program's process (another after a respawn) | The parser and the PTY |
| The told status and note, the bell, the times of the bell and of the notification, progress | [Session status](status.md) |
| The last lines, the order of the list, unseen output | [Sidebar](sidebar.md) |
| Whether it is muted, whether it was ended for lack of memory | [Sessions and the daemon](sessions.md#muted-sessions) |
| The parent and the folding | [The sidebar's tree](sidebar.md#the-tree) |

- The daemon also holds the boundaries between prompts and command output (OSC 133. [Shell integration](shell-integration.md)), but does not put them in the list. An attached client asks with `Request::Prompts`, `Request::History` and `Request::CommandOutput`.
- When a client subscribes (`Request::Subscribe`), the daemon sends the list at once, and sends it again whenever it changes.
- While only output goes on, it sends less. When output comes, the list is sent when that output newly becomes "unseen output", when the program in front has changed, and when 5 seconds have passed since the list was sent. A change of the last lines alone is sent up to once a second.

## Reading without attaching

A command that reads without attaching to the session changes neither the number of windows that show it nor the session's size.

- What is done without attaching to a session is sent as one request, `Request::Session(Target, Act)`. `Target` is the session's name or number, and `Act` is what to do. When there is no such session, the daemon refuses with `Notice::Error` (when `Act::Peek` was asked by name, it answers with a `Notice::Peek` without a screen).
- `capture NAME [-n LINES] [--rows]` reads with `Act::Peek`. Without `-n` it prints everything, the scrollback included, and does not print the blank lines at the end.
- `capture` prints line by line: a long line the terminal wrapped into several rows is printed as one line. What reads it is a script, and a script looks for a line the program printed, while the rows depend on the session's width, which changes with the window and the pane. The output `exec` prints is line by line too.
- With `--rows` it prints the screen's rows as they are. This is for reading the layout of a screen, as of a full-screen program.
- `-n` counts what is printed: lines, or rows with `--rows`.
- The command joins the lines. Whether a row goes on in the next is in the screen of `Act::Peek` (`flags::WRAPPED` on the row's last cell). A line that ends where it fills its row has no such mark, so it is not joined to the next line.
- `history NAME` reads with `Act::History` and prints the commands typed, one to a line, oldest first: the exit code (`…` when it still runs, `-` when it is not known), the time it took (`123ms`, `-` when it is not known) and the command, separated by tabs.
- `exec NAME -- COMMAND...` types one command line with `Act::Send`, waits with `Act::History` for that command to end, and then reads its output with `Act::CommandOutput` and prints it. It ends with the command's exit code (0 when it is not known).
- `exec` recognises the command it typed by the prompt's number (`n=` of the prompt mark). When the scrollback is full old prompts leave it, so they cannot be told by counting.
- `exec` works only with the prompt marks of shell integration ([Shell integration](shell-integration.md)). When the text typed does not show as a new prompt's command within 5 seconds, it ends with an error.
- It does not type when the session has ended, when a full-screen program is up, or when the previous command is still running.
- `send --enter` holds the session with `Act::Hold`, types the text and the Enter with `Act::Send` and lets go with `Act::Release`. What another connection types into the session meanwhile goes to the program in order when it is let go. A connection that ends lets go, and a hold not let go ends at the first input after 3 seconds. The daemon answers with `Notice::Held` whether the session is held and whether there is a draft in it ([What an agent is given](agents.md#text-the-user-is-typing)). `Act::Paste` is `Act::Send` for text that is left in the input for the user to send.
- When the command's output is longer than the scrollback and its prompt leaves the scrollback, how it ended cannot be known, and it ends with an error.

## Messages between sessions

What passes between two sessions is told to the windows, which show it ([Messages between sessions](flow.md)).

- `Act::Send { bytes, from }` has the session its command was called in as `from` (the `SUBLINE_TERMINAL_ID` of the command's environment; none outside a session). The daemon writes the bytes whoever sent them.
- `Act::Read { by }` says that the command handed text of the session named to its program, which runs in session `by`. The daemon answers nothing to it. A command sends it once, after the text is printed, and then asks for the list, so that the daemon has told the windows before the command ends.
- For each of the two the daemon sends `Notice::Message { from, kind }` to the clients that show the receiver: for a send the session typed into, with `kind` `Typed`, and for a read the session `by`, with `kind` `Read`. `from` is the name of the other session.
- It sends nothing when the two are the same session, when one of them is not in the list, or when the send was refused.
- The text itself is not in the notice.
- To the clients that asked for the events (`Request::Events`) it also sends `Notice::Passed { from, to, kind, ms }`. It names the two sessions by number, and `ms` is when it passed (milliseconds since the Unix epoch). It is sent whether they show the session or not.

## Events for programs outside

`subline-terminal events` prints what happens to the sessions and what passes between them, one JSON object to a line, until it is stopped. When debugging a harness it tells who sent what when, and an orchestrator written in another language reacts without asking again and again.

- The command sends `Request::Events`. The daemon sends the list at once and again whenever it changes, as for `Request::Subscribe`, and what passes between sessions as `Notice::Passed`.
- The command makes what happens to the sessions by comparing each list with the one before: `made`, `renamed`, `respawned`, `ended`, `gone`, `status`. The first list is what there was, so nothing is printed for it.
- `status` is printed when the [status](status.md) changes: the new state (`state`), whether the program told it (`told`) and the note it told (`note`). A guess changes with time too, so the command looks again every second.
- What passes is a `message` line: `from` and `to` (names), `from_id` and `to_id`, `kind` (`typed`, `read`) and `ms`. The text is not in it.
- The daemon keeps no record of the messages ([Messages between sessions](flow.md#what-it-does-not-have)). When a record is needed, a small program that reads `events` writes it to a file.
- It connects again across a hot restart (trying for up to 5 seconds, as `ls --watch` does). The list it gets then is compared with the one before, so sessions that ended or were made meanwhile are printed too. Without a daemon it ends with an error.

### A subscriber that falls behind

- When a client that asked for the events does not read and more than 4096 notices wait to be sent to it, the daemon drops them, sends `Notice::Error` and sends nothing more. It does not go on quietly when something was missed.
- `events` prints that error and ends with 1. Start `events` again and read the sessions as they are with `ls --json` to catch up.
- Windows and the clients of `Request::Subscribe` have no such limit.

## The JSON programs outside read

The protocol between the daemon and the terminal changes with every version. The JSON programs outside read keeps to the following, apart from it. It is what `ls --json`, `ls --watch`, `self`, `peers --json`, `layout --json`, `capture --json`, `config colors` and `events` print.

- A reader ignores the fields it does not know, and the lines of an `event` it does not know.
- Within a version fields are only added. A field there is is not renamed, changed in meaning or form, or removed.
- What is promised between versions is the rule of [Releasing](../releasing.md#versions) as it is.
