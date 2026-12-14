# Messages between sessions

[← Design](../design.md) · [한국어](flow.ko.md)

When a program in one session types into another session or reads another session's text, a window that shows both sessions as [panes](panes.md) shows it as a mark that moves along the borders between the panes. When an agent starts several workers beside itself and gives them work ([A program starting a session beside it](beside.md)), the screen shows which pane sends what to which pane and takes what from it.

The mark shows only what was seen. What passes by a way the terminal does not know of (a file, a socket between two programs) is not shown.

## Messages

A message has the session that sent it, the session that received it, and a kind. There are two kinds.

| Kind | What | Direction |
| --- | --- | --- |
| Typed (`Typed`) | `send NAME TEXT` (the text and the Enter of `--enter` are one), the line `exec` types, `send-keys` of [tmux compatibility](tmux.md) | The session the command was called in → NAME |
| Read (`Read`) | What `capture` and `history` print, the output `exec` prints, a `wait` that ends at a state waited for, the lines `status --of` prints, a `send --wait` that ends when the output settles | NAME → the session the command was called in |

- The session a command was called in is the `SUBLINE_TERMINAL_ID` in that command's environment.
- A command typed outside a session has no sender. It is not a message, and nothing is shown.
- What is sent to a program's own session, and a read of its own session, are not messages either.
- When a worker types into the orchestrator with `send`, that is a typed message from the worker to the orchestrator. The direction is decided by who called the command alone.
- A read is text that passed from that session to the program that called the command. After an orchestrator gives a worker its work, this is mostly how the result comes back, so without it the way back would hardly show.
- A read is a message once, when the command hands something to its program. While it waits, `exec` asks for that session's screen and its commands many times, and those hand nothing over.
- A `wait` or a `send --wait` that ends because its time ran out, and a command that ends with an error, are not reads.
- Starting, changing and ending a session (`run --beside`, `respawn-pane`, `kill`), and changing its name or status, are not messages. No text passed to a program.

### subline-terminal claude

- Of the shim's commands only `send-keys` is a message. Its sender is the `SUBLINE_TERMINAL_ID` in the shim's environment.
- Claude Code's agent teams start a teammate with `split-window` and `respawn-pane`, and talk with it through files of their own, not through tmux. So that talk is not shown. What another tool made for tmux types with `send-keys` is shown.

## The mark

- The mark comes out of the inside of the sender's pane, goes along the borders, and goes into the inside of the receiver's pane, where it ends.
- The mark is a bright head and a tail that fades toward its end. A border is 1 pixel, so the mark is thicker (`panes.flow_width`, default 3 pixels).
- The tail's length is a number of cells (`panes.flow_tail`, default 24 cells). It does not change with the length of the way or the time taken, so it looks the same length on any way. On a short way it takes at most 0.6 of the way, so that the head stands apart from the tail.
- The time it takes is `panes.flow_duration` (default 600ms) whatever the length of the way. It is slow at the start and at the end and fast between. Once the head is at the end, the tail follows it in and fades.
- The colour is one of the colour theme's 16 named colours. A typed message is `panes.flow_typed_color` (default `bright-blue`), a read `panes.flow_read_color` (default `bright-green`). They are names, not `#rrggbb`, so the mark follows the colour theme when it changes. The colour tells the kind, and the way it moves tells the direction.
- With `panes.flow = false` nothing is shown. With `panes.flow_reads = false` reads are not shown, only what is typed.
- The mark takes none of the terminal's cells and changes no pane's size.
- A system setting that asks for less motion is not read. What turns the mark off is `panes.flow`.

### Presets of the look

The six keys that set the mark's look (`panes.flow_duration`, `panes.flow_width`, `panes.flow_tail`, `panes.flow_reads`, `panes.flow_typed_color`, `panes.flow_read_color`) are chosen at once as a named preset (`panes.flow_preset`).

| Preset | Time | Width | Tail | Reads | Typed colour | Read colour |
| --- | --- | --- | --- | --- | --- | --- |
| `default` | 600ms | 3 | 24 cells | shown | `bright-blue` | `bright-green` |
| `quiet` | 400ms | 2 | 12 cells | not shown | `blue` | `green` |
| `vivid` | 900ms | 6 | 48 cells | shown | `bright-magenta` | `bright-yellow` |
| `slow` | 2400ms | 4 | 40 cells | shown | `bright-blue` | `bright-green` |

- `quiet` shows only what is typed, short and thin. It makes the marks less noticeable when many workers make them often. `vivid` is thick, with a long tail, in other colours of the theme. `slow` is for following a mark by eye or for recording the screen.
- A preset sets the defaults of the six keys. A key written in the file goes over it, whatever the order in the file. So the settings file always holds the values as they are, and `config check` does not warn of a preset and keys written together. It warns only of a preset's name it does not know.
- `panes.flow` (on and off) is not in a preset.
- Choosing a preset on the settings page writes `panes.flow_preset` and takes the six keys out of the file, so the chosen preset's values show as they are. Putting the preset back to its default (Delete) takes the six keys out too.
- In the preset's place the settings page shows the name of the preset whose values are the six values now. When they differ from every preset it is "custom". Changing one of the six keys makes it so. "custom" is not a value written to the file.
- On the settings page the defaults of the six keys (the values shown dimmed when the file does not have them) are the values of the preset the file chose.

### The way

- The way is worked out from the panes' rectangles and the borders' lines. The layout mode and the shape of the tree are not looked at.
- The lines that can be travelled are the borders and the four sides of the terminal area. In a layout whose borders do not meet (three panes in one row), the way goes round by a side of the area.
- Each side of a pane that lies on a border has its middle as a point where the pane meets the lines. A side on a side of the area has no point.
- The way is the shortest one along the lines from one of the sender's points to one of the receiver's.
- A short spur is added at each end: from the inside of the sender's pane to its point, and from the receiver's point to the inside of its pane. The spur is as long as six cells are wide, and a quarter of the pane where that is less.
- When two panes face each other over a border and their points are less than a spur apart along it, the way is the two spurs alone, straight across the border between the two points. Without this the way would have a step of a few pixels along the border.
- When the way turns on the side a pane's point is on, less than a spur from the point, the spur leaves and enters straight at the turn, not at the point. Where another border meets the side near its middle (a BSP of halves, a master with a stack of two panes below it), this keeps the way from going a few pixels along the side before it turns.
- The way is worked out for each frame from the layout of that moment. When a border is moved while a mark is on its way, the mark follows the border.

### When nothing is shown

- When the sender's session is not in a pane of this window, nothing is shown. The way is between two panes, and a mark that comes in from the window's edge would look as if it came from there.
- When no window shows the receiver's session, no window shows anything.
- A message that comes while one pane is shown alone (showing one pane alone, a narrow window) or while a page covers the window is dropped.
- When one of the two panes is closed while a mark is on its way, that mark is gone.

### Bursts

- Messages with the same sender's pane, receiver's pane and kind show as marks one after another on the same way.
- A message that comes before the mark ahead of it is a third of the way along is merged into that mark (there is no new mark).
- A message that comes after that follows as a new mark. So at most three marks of the same three are on their way at once.
- So however many come, what is drawn is bounded, and messages that come without a pause show as marks at an even distance.

### Frames

- With no message nothing is done: there is no timer and no frame is asked for.
- A message asks for one frame, and while there is a mark the window asks for the next frame the way it does for a scroll's inertia ([Drawing](drawing.md)).
- A mark's time is counted from the frame that first draws it. A window that is busy and draws late still shows it from its start.
- The mark is rectangles drawn over the panes, as the headers and the borders are. There is no code for one platform.
- The mark's lines are put where a mark of its width lies on whole pixels. The stretch that comes to a turn draws the turn's square and the one that leaves it begins past the square, so the rectangles neither miss each other nor overlap.

## Structure

### Who tells

- The daemon knows a typed message. The `from` of `Act::Send { bytes, from }` is the sender, and the daemon tells after it writes the bytes to that session's program. A send it refuses because the session has ended is not told.
- The command tells a read. The daemon cannot tell a read that a command hands to its program from what the command asks on the way. The command sends `Act::Read { by }` after it prints the text (`wait` and `send --wait`, when they end), where `by` is the session it was called in.
- When the session of `from` or `by` is not in the list, the daemon tells nothing.

### Telling the window

- The daemon sends `Notice::Message { from, kind }` to the clients that show the receiver. `from` is the sender's name.
- To the clients that asked for the events it sends `Notice::Passed`, with the two sessions' numbers ([Events for programs outside](protocol.md#events-for-programs-outside)).
- For a read the receiver is the side that read (`by`), and `from` is the session read.
- It is not sent to the client of an `attach --here`.
- The window takes the pane of the connection the notice came on as the receiver's pane, and the pane that shows the session `from` as the sender's. The message's text does not go to the window.

The messages' format is in [Between the daemon and the terminal](protocol.md#messages-between-sessions).

### probe

What the window tests and the tool that takes pictures read and write ([Testing](../testing.md#probe)):

- `flows` in the state: for each mark on its way, the sender's and the receiver's sessions (`from`, `to`), the kind (`kind`: `typed`, `read`), how far it is (`far`, 0 to 1), and the points of its way (`way`, logical pixels).
- The one line `flow FRACTION`: holds the marks' time and draws every mark that far along. `flow off` lets the time go on, each mark from its start. While the time is held no frame is asked for, and a message of the same panes and kind as a mark that is there makes no new mark. It is used to take a picture of a mark on its way with `png PATH`.

## What it does not have

- Showing a message's text or its size. The window does not get the text.
- A mark for what passes to or from a session that is not in a pane of the window.
- A record of the messages. A mark that has passed leaves nothing. `subline-terminal events` prints each as it passes, so a program that needs a record writes it from that.
- The messages Claude Code's agent teams pass by their own way ([Roadmap](../roadmap.md)).
