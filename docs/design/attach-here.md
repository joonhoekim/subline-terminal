# Passthrough attach

[← Design](../design.md) · [한국어](attach-here.ko.md)

`subline-terminal attach --here NAME` attaches to a session in the very terminal the command was run in. When it attaches, the daemon writes its state out as VT bytes and sends them (the hot restart's dump), and from then on passes the PTY's output through as it is. The outer terminal does the drawing.

It is used to attach to a session where the terminal's own window cannot be used, as in VS Code's built-in terminal. For a session on another machine, [`remote`](remote.md) opens a window on its daemon. Without a window of its own, ssh into that machine and attach there.

## Attaching

- The client attaches with `Request::AttachBytes`, and the daemon sends the session as `Notice::Bytes`.
- On attaching, the daemon sends the bytes that put the outer terminal's modes back (`proto::RESET`), the bytes that clear the screen and the scrollback, and the dump, in that order, and then goes on with the stream. What the dump carries is in [Sessions and the daemon](sessions.md).
- So that the dump and the stream neither overlap nor leave a gap, the stream is taken off right after what the parser has consumed, with the Term locked. This is why the loop that reads the PTY (`event_loop.rs`) is in the daemon.
- The bytes the parser holds in its buffer during a synchronized update are not in the dump, so they are sent separately after the dump.
- When the program ends, the client is told that it ended after the rest of the output has all been read.
- `attach --here --create NAME` makes the session, when there is none of that name, in the current folder with the command's environment. Without `--create` it ends with an error for a session that is not there.
- When there is no daemon, it starts one.
- When standard input is not a terminal, it does not attach.
- The outer terminal is in raw mode while attached.

## What the stream carries and what is left out

- A client attached by bytes is not sent `Screen`, `Title`, `Bell`, `Notify` and `Clipboard`. Their bytes are in the stream. Of the notices about the session, the ones sent are `Attached` (also when the name changes) and `Exited`.
- While a client attached by bytes is the owner, that session's bell, notifications and clipboard are not sent to the windows that show the same session either.
- The mark links the daemon puts in where the prompts are ([Shell integration](shell-integration.md)) are left out of the stream and the dump.
- The shell's OSC 133 is left as it is.
- The outer terminal did not get the pictures, so in the dump the cells of pictures are sent as blank cells.

## Size and queries

- When the outer terminal's size changes, the client tells the new size.
- When the session's size changes, the daemon sends the same bytes as on attaching (putting back, clearing, the dump) again (output drawn at the old size clutters the outer terminal's screen).
- The session's `owner` answers a program's queries: while a client attached by bytes is the owner, the outer terminal answers and the daemon does not ([What programs expect](programs.md)). Telling the program that the size and the colour scheme changed (2048, 2031) is not done by the daemon in that time either.
- Focus reports that the outer terminal sends are not sent as input: they are sent as `Request::Focus`.

## When it ends

- `attach --here` puts the outer terminal back when it ends (`proto::RESET` and termios): the alternate screen, the mouse, bracketed paste and focus reports, the kitty keyboard, the cursor, SGR, the character sets, the colours the program set.
- When the session's program ends, it ends with that exit code. When the exit code is not known or the session was ended elsewhere, it is 0.
- When the daemon tells an error, it writes that to stderr and ends with 1.
- There is no key that detaches. Closing the outer terminal (standard input ends, or standard output cannot be written) detaches, ending with 0, and the session lives. Whether to have a key is in [Open questions](../open-questions.md).

## Hot restart

- When the daemon is hot restarted, it attaches again to the session of the same name (the changed name, when it changed while attached) and gets the dump first.
- When it cannot attach within 10 seconds, it writes the reason to stderr and ends with 1. It does not start a new daemon in that time.
- Keys typed in between can be lost.

## Platforms

- On macOS too it is not handed to the app (unlike `new`, `attach` and `run`, which have the running app open a window. [macOS](macos.md)).
- Windows does not have it.
