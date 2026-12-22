# What programs expect and ask

[← Design](../design.md) · [한국어](programs.ko.md)

A program in a session expects of the terminal such things as a keyboard protocol, colours, the clipboard and notifications, and asks it many things. What the parser (`alacritty_terminal`) knows, the parser answers, and what the parser does not know or drops, the daemon recognises in the PTY's output itself.

The daemon only recognises it and leaves the stream as it is. This is because an outer terminal attached by bytes ([passthrough attach](attach-here.md)) gets the same stream. While the outer terminal is the session's `owner`, that terminal answers, so the daemon does not.

## The folder and the program in front

- The daemon knows the session's folder and the program in front.
- The folder is what the shell told with OSC 7. When the shell has never told one, it is the current folder of the session's process (`/proc/PID/cwd` on Linux, `proc_pidinfo` on macOS).
- A folder that another host told is not used ([Shell integration](shell-integration.md)).
- The program is the name of the process that leads the PTY's foreground process group.
- When that group is that of the session's own process, it depends on what the session was started with.

  | What the session was started with | The program |
  | --- | --- |
  | A shell (a session opened without a command; a shell chosen with the setting `shell` is the same) | None. The shell is at its prompt |
  | A program (`run`, `new -- PROGRAM`, `run --beside`, the `command` of [Changing the program](beside.md#changing-the-program)) | The file name of the command it was started with (without the extension on Windows; the same as the session's default name) |

- The name of the process of a session started with a program is not read. The process of a program that is a script has the interpreter's name (`node`, `python3`, `bash`), and the daemon knows already what was started. So the program of `run -- env A=1 PROGRAM` is `env`.
- The name is there from when the program is started. A program that has printed nothing shows too.
- A shell started in a session started with a program (`run -- bash`) is a program. The daemon does not tell shells by their names.
- Once the program has ended, there is no program.
- The daemon looks at the group in front when output comes (also when it receives a status, progress or last lines), and reads the name again each time it looks. So:
  - A program that started from a shell without printing anything shows when it prints something.
  - One that did an exec inside the same group gets its new name at the first look after that. The name seen before the shell's child became the program (the shell's name) also changes at the next look.
- Windows does not know the group in front. A session started with a shell has no program, and the program of a session started with a program is the file name of the command it was started with, while it runs. The folder is known by OSC 7 only ([Windows](windows.md)).
- How the topbar shows the folder and the program is in [Around the terminal](window.md).

## Keyboard

- The kitty keyboard protocol: when the program turns it on, the window writes keys according to flags 1 (disambiguate), 2 (event types) and 8 (all keys as escapes).
- Flags 4 (the keys of another layout) and 16 (the text to send along) are not sent.
- With `input.shift_enter_newline` on (the default), Shift+Enter sends one bracketed CR when the program accepts bracketed paste and has not requested the kitty keyboard protocol. On the alternate screen the window checks the foreground program and does this only for recognised chat programs, preserving editors' shortcuts. The window sends slc the distinct key (`CSI 13;2u`) so that slc can apply the same rule to the focused session.

## Colours

- Colour queries (OSC 10/11/12/4): the window hands its colours to the daemon when it attaches and when the settings change (`Request::Colors`), and the daemon answers with those colours.
- A colour the program changed (OSC 4, 10, 11, 12) is answered with that colour.

## Clipboard

- OSC 52: only what the program puts in the clipboard is taken.
- Requests to read it are not answered.
- The text put in goes to the window that is the session's `owner` ([Sessions and the daemon](sessions.md)).

## Notifications and the bell

- Notifications are OSC 9 (iTerm2), 777 (`notify`), 99 (kitty) and the bell.
- The parser drops these OSCs, so the daemon recognises them in the PTY's output itself.
- For OSC 9, the text after `9;` is the notification. When what comes before the first `;` is digits only, it is not a notification (it is a numbered command of ConEmu, and `9;4` is progress).
- Of OSC 777, only `777;notify;title;text` is read.
- Of OSC 99, the title (`p=title`, and a title also without `p`) and the text (`p=body`) are read. A title with `d=0` becomes one notification with the text that follows.
- Notifications and the bell go to the window that is the session's `owner`. [Sidebar](sidebar.md) says where those of a session that no window shows appear.
- [Panes](panes.md) says when the window puts up the notifications and bells it received. The title of a notification without a title, and of a bell, is the session's name.
- Linux puts them up through the notification service on the session bus (`org.freedesktop.Notifications`). Without a bus or a service, it uses `notify-send`. The window connects in a thread of its own at the first notification, and the service has 5 seconds to answer.
- A click on a notification brings the window that shows its session to the front and gives that pane the focus. When the session was in a view this window left, the window goes back to that view. When another window shows it, the daemon passes it on to that window (`Request::Raise`, `Notice::Raise`). For a session that `slc` shows, it goes to the pane `slc` runs in. When no window shows it, a new window opens the session. The session is found by its name, because a daemon started anew gives out the same numbers again. When the session is gone or has another name now, the window that put the notification up comes to the front.
- On Linux the activation token that the service gives with the click is passed to the window that is to come to the front (xdg-activation). A new window gets it as `XDG_ACTIVATION_TOKEN` in its environment and uses it once it has first drawn. With a service that gives no token, only the pane's focus changes and the window does not come to the front.
- On Linux, a click does nothing once the window that put the notification up has closed, because that window is what listens for the click.
- The other platforms: [macOS](macos.md), [Windows](windows.md).

## The cursor and underlines

- The cursor's blink changes every 530ms. It blinks only when the window has the focus and the cursor is of a blinking shape. Typing makes the cursor show (the period does not start again).
- The underline's colour (SGR 58) and the underline's shapes (double 21, dotted 4:4, dashed 4:5, curly 4:3) are drawn.
- The dump hands over the kitty keyboard mode and the underline's colour and shape ([Sessions and the daemon](sessions.md)).

## After the program ends

- When the session's program ends, the daemon turns off the mouse reporting, the focus reports and the bracketed paste that the program left on. This is so that pressing and dragging on the screen that remains select text.
- The prompt of the bash and PowerShell integration also undoes what a killed program left on: mouse reporting (the pixel mouse 1016 too), focus reports, size reports (2048), colour scheme reports (2031), the kitty keys, a hidden cursor. Bracketed paste is not undone (in bash, readline has just turned it on).

## Queries

What the parser answers is the device attributes, the cursor, colours, modes, the kitty keyboard and the size of the text area. For the colours and the size of the text area, when the parser asks, the daemon gives the window's colours and the session's size. What the parser does not know, the daemon recognises in the output and answers.

| Query | Answer |
| --- | --- |
| The colour scheme (`CSI ? 996 n`) and its changes (mode 2031) | Dark `CSI ? 997 ; 1 n`, light `CSI ? 997 ; 2 n` |
| XTVERSION (`CSI > q`, `CSI > 0 q`) | `DCS > \| subline-terminal version ST` |
| The cell's size in pixels (`CSI 16 t`) | `CSI 6 ; height ; width t` |
| XTGETTCAP | TN (`name`), Co (`colors`), RGB, Tc, Su, setrgbf, setrgbb, Smulx, Setulc, Ss, Se, Ms, Sync. Each name is answered separately (`DCS 1 + r name=value ST`, and an unknown name `DCS 0 + r name ST`) |
| DECRQSS | Only SGR (`m`) and the cursor's shape (` q`) are answered. The rest get `DCS 0 $ r ST` |
| Size reports in the stream (mode 2048) | When it is turned on and when the size changes, `CSI 48 ; rows ; columns ; pixel height ; pixel width t` |
| The pixel mouse (mode 1016) | The window sends the mouse's position in pixels |

- The colour scheme: when the lightness of the background the window sent (0.299R + 0.587G + 0.114B) is below half, it is dark.
- A change is told only when it crosses between dark and light.
- The daemon keeps modes 2031, 2048 and 1016 for each session.
  - DECRQM is answered with on or off.
  - They are turned off at RIS and DECSTR.
  - They go at the end of the dump and are handed over to a hot restart and to passthrough attach.

## Progress

- A program's progress (OSC `9;4;state;percent`) is the session's, and shows in the list and in the topbar. The state is 1 normal, 2 error, 3 unknown, 4 paused, and the percent is 0–100, and 0 when it is missing.
- It goes away when the program clears it (`9;4;0`, no state, or a value not among those above) or ends. It also goes away when the PTY's foreground process group changes (who told it is not looked at).
- The topbar draws a bar at its bottom edge: unknown is a dim bar to the end, error is red, paused is yellow. Beside the program's name it is also written as text (`40%`, `✕ 40%`, `‖ 40%`, `…`).
- The `progress` of [OSC 7501](status.md) uses the same place.

## What it does not have

- Pointer shapes (OSC 22).
- Grapheme clusters (mode 2027) and left and right margins (DECLRMM): `alacritty_terminal` does not do them.
