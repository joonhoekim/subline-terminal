# Input

[← Design](../design.md) · [한국어](input.ko.md)

The design of what the mouse, fingers and the trackpad do in the terminal, and of the features that handle input (paste protection, links, hints, selecting text with the keyboard).

The rules of keys are in [Keys](keys.md), how scrolling and pinch zoom look on the screen in [Drawing](drawing.md), and focus and input between panes in [Panes](panes.md).

## The order a press is taken in

A press of the pointer and a tap of a finger are taken by the first of the following that is at that place. The pointer and a finger follow the same order. A press at the same place is taken by the same thing, whatever presses.

1. The menu: an item is done, and a press elsewhere closes the menu.
2. The topbar
3. The command palette: a row is done, its line keeps it, and a press elsewhere closes it.
4. The command history: as the command palette.
5. The thumbs of a pane's scrollbar and of its bar along the bottom, except under the new output badge.
6. The sidebar's right edge
7. The sidebar's sessions and buttons
8. Anywhere else while the list has the keys: the keys are given back, and that is all.
9. A border between panes
10. A pane's header
11. A context line
12. The new output badge: its pane takes the keys and goes to its bottom.
13. A pane without the keys: only the keys go to it. Its program does not hear the press.
14. The settings or help page
15. The pane with the keys: to the program when it wants the mouse, else the terminal's selection.

- While a page is up, 5 to 13 are not there. The page covers the window.
- A pointer button other than the left passes over the topbar, the thumbs, the edge, the borders and the context lines. On the command palette, the command history, the badge and a page it does nothing. The right button puts up a session's menu over a session, and the menu over the pane with the keys.
- A finger takes 1 to 6, 9 and a [colour bar](drawing.md#choosing-a-colour) of the settings page as it touches. An item of the menu is done when the finger lifts. A thumb, the edge, a border and a colour bar are held to drag.
- The rest is decided at the place it touched, when the finger lifts without moving or holding (a tap). A long press is not a tap ([Fingers](#fingers)).
- A finger takes from further than the pointer: the edge from a cell beside it, a border from 12px (the pointer's 4px).
- A tap on the pane with the keys clears what is selected in it. When the program wants the mouse it is a click.

## Mouse reporting

- A press, a drag, letting go and the wheel are sent to a program that wants the mouse (modes 1000, 1002 and 1003, SGR 1006 and the old format). Movement without a button is sent only to a program that turned 1003 on. Alt and Ctrl are sent along.
- The position is sent in cells. When the program turned SGR pixels (1016) on, it is sent in pixels.
- Shift+left click on the first row of slc goes to the workbench so it can select a range of tabs. On the other rows Shift still selects terminal text.
- For mouse input and Ctrl+Shift+G, the window also recognises a workbench by its reserved `slc-view-` session prefix. A launcher such as `env` may still be the reported program. Shift+wheel and sideways trackpad gestures over the workbench send Shift with wheel buttons 4 and 5 at the pointer.
- The old format cannot send a position past 223 cells. An event at such a position is not sent.
- When the program does not want the mouse and is full screen (alt screen), the wheel goes as the up and down arrow keys. When the program neither wants the mouse nor is full screen, the wheel scrolls the scrollback.
- The wheel goes to the pane under the pointer. One step is `scroll.lines` rows in the scrollback, and is sent to a program `scroll.program_lines` times (both 3 by default). They are apart because programs differ in how far one report moves them. A touchpad moves as far as the fingers do.

## Selecting with the mouse

- Dragging with the left button selects by the character. Pressing the same cell again within 400ms selects by the word, and once more by the row.
- When the button is let go, the selected text becomes the primary selection. A middle click pastes it.
- With `selection.copy` on, it is copied to the clipboard too at that moment. Only what the mouse selected is. A click that selects nothing, a selection of blank cells alone, and a drag while the program takes the mouse leave the clipboard as it is, so that what was in it is not lost unnoticed.
- When the system has no primary selection, the window remembers the selected text. On macOS the app's windows remember it together, and on Windows each window remembers its own.
- A right click puts a menu up at that place.

## Fingers

- When the program wants the mouse, a tap is a click and a drag is the wheel. In a full-screen program that does not want the mouse, a drag is the up and down arrow keys.
- A long press is always the terminal's selection, even when the program wants the mouse. It selects the word at the place pressed, and the menu comes up when the finger is lifted.
- A long press is 450ms. Moving more than 12px (logical pixels) before that is a drag.
- Two fingers are pinch zoom. They move the page and scale it together. It is not done over the list of sessions or on a page that covers the window.
- A finger and a pinch are bound to the pane they started in.

### While zoomed

- One finger moves the screen. Horizontal and vertical each have their own inertia and their own spring at the end.
- Dragging past the top or bottom end scrolls the scrollback by as much as went over. When the program is full screen or wants the mouse, what went over is not passed on.
- While lines are unwrapped, it also moves sideways by as much as went past the side end.
- Tapping the pane twice within 350ms returns to the original size.

## Trackpad

- A two-finger scroll moves the page as one finger on the screen does. On letting go it glides by the terminal's scroll physics.
- While zoomed, a two-finger scroll moves the page in every direction.
- Over the list of sessions or a page that covers the window, a two-finger scroll scrolls that.
- A pinch only zooms in and out. Only the scale changes, centred on the point where the pinch started, and the page does not move even when the fingers move together. Moving is done by the two-finger scroll. One gesture, one action.
- A two-finger scroll during a pinch is dropped. After the pinch ends it is still dropped until a scroll starts anew.
- The window passes a two-finger scroll as `pan_begin`, `pan_by` and `pan_end`, and a pinch as `magnify_begin`, `magnify` and `magnify_end`.
- Two fingers on a touch screen move the page and scale it together.
- The way to undo the zoom is to pinch it smaller. A two-finger double tap is on macOS only.
- Linux:
  - Of the pinch of `zwp_pointer_gestures_v1`, only the scale is used. The number of fingers is not looked at. Gestures of three fingers or more are taken to be the compositor's.
  - A two-finger scroll is the events whose axis source is finger. It has ended when the axis stop comes or the pointer leaves the window.
- The rules on macOS are in [macOS](macos.md), and the rules on Windows in [Windows](windows.md).

## The input method's cursor

- The cursor rectangle told to the input method is sent only when the cursor shows and the scrollback is not scrolled up.
- This is because, when it is sent while the scrollback is scrolled up, the compositor lifts the window to show the cursor above the on-screen keyboard.
- When there is a context line that takes text (find, the command palette, a session's new name), that line's input place is sent; otherwise, when the list of sessions has the keys, the place of the list's cursor.
- It is sent only when the rectangle has changed.
- Text the input method commits comes as text, not as keys. That text is sent to the session even while the paste question is up, while hints are up, or in a pane whose session has ended ([Open questions](../open-questions.md)).

## Paste protection

- When the text to paste has a newline and the program has not turned bracketed paste on, the terminal asks before pasting. This is because without bracketed paste each line is run at once.
- It asks only when pasting into a session. It does not ask while find, the command history, the command palette, the list of sessions or a page that covers the window takes the text.
- The [context line](window.md) at the bottom shows `Paste N lines · the first line that is not empty` and the keys (⏎ Paste, Esc cancel).
- Enter pastes. Every key that is not Enter gives it up. No key goes to the program. Pressing a modifier alone is not an answer.
- The text goes to the pane where the paste was done.
- `paste.confirm` sets when it asks.

  | Value | When it asks |
  | --- | --- |
  | `unbracketed` (default) | When there are several lines and the program has not turned bracketed paste on |
  | `multiline` | Whenever there are several lines, even with bracketed paste |
  | `never` | It does not ask |

- Control characters other than newline and tab (ESC included) are always taken out. This is because an ESC ends bracketed paste early or becomes a key that was not in the text.
- A newline is sent as CR.
- Characters that show nothing are taken out (`paste.strip_hidden`): spaces without a width, characters that turn the writing direction, tag characters. This is so that a command copied from a web page does not run as something other than what it looks like. The window's line says how many were taken out, and the question about several lines says it when that is up. A ZWJ that joins emoji, and a ZWJ or ZWNJ between letters of a script that uses joiners (Arabic, Indic), are part of the text and stay.
- The `send` command and a middle click do not ask. A middle click takes out the control characters and those that show nothing. The text of the `send` command does not pass through a window and goes as it is. The text of `send --enter` goes as a paste when the program has turned bracketed paste on: the control characters are taken out, a newline becomes CR, and it is put inside the brackets ([Starting a worker and waiting for it](beside.md#starting-a-worker-and-waiting-for-it)).

## Links

- There are three kinds of link: one the program marked (OSC 8), an address written in the text (a URL), and a [file path](#file-path-links) written in the text. When two overlap on one cell, it is the one that comes first in this order.
- An address written in the text is one that starts with `https://`, `http://`, `file://`, `ftp://` or `mailto:`. Punctuation at the end is left out of the address. A closing parenthesis belongs to the address only when there is an opening parenthesis inside the address.
- Ctrl+click opens a link. With `links.click` set to `plain` a click alone opens it too while the program does not want the mouse, and with `menu` only the menu does. A finger opens it with [Open link] in the menu that a long press puts up. The right click's menu has [Open link] too, and [Copy link] under it ([Copy path] for a file) copies it without opening it.
- With the mouse over it, a link is underlined. It is looked for again when the pointer goes to another cell, and the underline is removed when the screen changes. It is not drawn while selecting with the mouse.
- While the program wants the mouse, the underline is drawn only when the pointer moves with Ctrl held.
- Ctrl+click on a link opens the link even when the program wants the mouse. Ctrl+click where there is no link goes to the program.
- In a pane that shows slc, Ctrl+click on a file path in the text goes to slc, which opens the file in a tab, while slc says that it takes paths: it writes the hyperlink `slt-paths:` on a cell of its own while a terminal in it has the focus. Without that mark, as with an earlier slc, the window opens the path as anywhere else. The path belongs to the session shown inside slc, and only slc knows that session's folder. Addresses, OSC 8 links and the full path of a picture are opened by the window there too, as slc shows no pictures.
- A URL and a path are read on across wrapped rows (the row's wrap mark is used). Up to 16 rows are joined upward and downward. An address that goes on below the last row, or past those 16, is no link: without its end it would open something else. So is one cut short with `…`. A line of a table or a border ends an address.
- The rows that a program such as slc or tmux draws of a terminal inside it have no wrap marks. An address wrapped there would open with the part on one row only, and with the border beside it. slc therefore writes such an address on each of its cells as an OSC 8 link, whole.

### Web buttons

- The [web command](../guide.md#web-pages) writes an OSC 8 link with a random local cache key. The daemon keeps it as a link. A plain click on that button takes precedence over mouse reporting. An ordinary path or URL keeps its own behaviour.
- A new local HTML offer with `--inline` can open automatically when `web.auto_open` is on. A separate, single-use file in the private cache must match the visible link and be less than ten seconds old. A link alone cannot start a page. Live addresses always need a click. A relay validates links with `subline_terminal_proto::web_key`.
- The private cache beside the local daemon socket holds the HTML bytes or the live address. Keys expire after seven days. Writing another entry prunes expired entries and makes room within 128 entries and 64 MiB. Closing a page leaves its offer available. The cache can contain private text, including URL query parameters.
- One OSC 8 line anchors the document. Its fragment is `#inline` for half the pane or `#inline/N` for a requested height in rows. The window moves the displayed cells around the document and maps pointer coordinates back to the original grid. A drag changes the space in the window without writing to the PTY. Folding removes that space and keeps the browser while its anchor remains visible. Older row markers still work.
- Web buttons bypass `open.url` and `open.file`. The [viewer](../install.md#web-viewers) uses a fresh store or profile. Snapshots load from memory without a local directory as their base. On Linux the browser and terminal exchange viewport frames and input over inherited descriptors. JPEG frames have at most 2048 pixels on the longer side. The desktop fallback receives the address or the cached HTML file.

- A waiting command holds a lock on its short-lived link. Cache pressure cannot evict it. A captured request also publishes the key under the session ID while it holds a second lock. The window checks just the local session in focus. A dead process cannot keep a button active.
- Only a question has a reply channel. The embedded document runs in a sandboxed frame and can propose JSON by message. The surrounding page freezes a copy for review. The viewer gives this page a fresh key on each opening. It accepts the first answer and writes it in the private cache for the command to collect. This uses no listening port. A process with write access to the cache can also provide a reply. It cannot prove a person's identity. No reply becomes terminal input.
- One thing from a page does become terminal input: the description of an element that the user [picked](../guide.md#picking-an-element) with the terminal's own control, in a mode the user turned on. It is pasted as a bracketed paste and never submitted. A question's page has no such control.
- A page cannot turn picking on, click in it or see it. The control, outline, note and review panel belong to the terminal window. While the mode is on, the window keeps the pointer and the keys and the page gets only the scroll wheel. The script that finds and describes the element runs in an isolated world, which shares the document with the page and none of its script objects.
- The page still decides what its elements say, so the description is treated as the page's words. Control, invisible and direction-changing characters are removed and each value and the whole have a length limit. The user's note comes first, then a line that says the rest is from the page. Joiners and variation selectors count as invisible in the page's words, because a row of them can spell a message. The panel shows all of it before it is pasted, and an inline page with no room for the panel is enlarged first. Password values are left out, as are the values of address parameters and attributes whose names suggest a secret.
- The paste goes to the pane the page was opened from. When its session is gone, its program does not take bracketed paste or something else has its keys, nothing is sent. The window says why and copies the text instead. When the pane shows, at the time of pasting, a program that hands input on to another one, such as tmux or the workbench, the text is one line, because the inner program may take a line break as Enter. The separator between its parts is changed where the page's own words contain it.

### The program that opens it

- The program that opens a link is set by the command line of `open.url`, the program that opens a file by that of `open.file`. When it is empty, the platform's desktop opens it.
- The command takes the target at the place of `{}`. Without a `{}` it takes it at the end.
- When that program cannot be run, the window's context line shows the setting's name, the program and the reason.
- A file is a full path or a `file:` link. The rest are links.
- `{line}` and `{col}` of `open.file` are the position written after the path. Without a position they are 1. For example: `code --goto {}:{line}:{col}`.
- A folder is always opened by the desktop (Explorer and so on).
- Windows' "a link does not run a program" is the rule for when it is empty ([Windows](windows.md#opening-links)). A command the user set is run as it is.
- At start the window removes from its own environment the `XDG_ACTIVATION_TOKEN` and `DESKTOP_STARTUP_ID` given by what opened it. A token belongs to the window started with it. Passed on to a program the window opens, it lets the app raise its existing window, which may be on another screen.

### A new window on Linux

When `open.url` or `open.file` is empty, a link or a file opens in a new window of the desktop's app when that app is a browser or an editor known to take `--new-window`.

- Why: a single-instance app (a browser, VS Code) given only the target opens it in a window it already has. That window may be on another screen. A tiling compositor places a new window where the user looks.
- The app is the one `xdg-mime` names: for a link, that of `x-scheme-handler/<scheme>`; for a file, that of the file's type. The `Exec` line of its desktop file is run with `--new-window` before the target.
- The known apps: Chromium-based browsers (Chrome, Chromium, Brave, Edge, Vivaldi), Firefox and LibreWolf, VS Code and its builds (VSCodium, Cursor), Sublime Text, GNOME Text Editor. They are known by the desktop file's name or by the program `Exec` runs, so their Flatpaks are known too.
- Any other app (a folder's app too), no app found, or an app whose command cannot be started: `xdg-open` opens it.
- A file's line and column are not passed: the editor opens the file at its start. To open it at the line, set `open.file` (`code --new-window --goto {}:{line}:{col}`).
- Each click opens a window. To open in the existing window, write the app without the flag in `open.url` or `open.file` (`google-chrome-stable {}`).
- On macOS and Windows the system (Launch Services, the shell's file associations) hands the target to the app, and the app chooses the window. There is no desktop file there whose command line a flag could be added to.

## File path links

Ctrl+click (for a finger, a long press and [Open link]) opens a file path in the text with `open.file`.

- The candidate is the piece, cut at spaces, that contains the cell pressed.
- A piece without `/`, `\` or `.` is not looked at. Neither is a piece with no letter or digit at all, nor a piece that has `://` in it.
- It is a link only when it is a file or folder that is really there. So code such as `df.info()` is not a link.

### Trimming

It is done in this order.

1. The pair that encloses it is stripped: `` ` ``, `"`, `'`, `()`, `[]`, `<>`, `{}`. When the cell pressed is inside pairs, the innermost is looked at first, and when no file is found there, the outer one (`app/[id]/page.tsx`).
2. The position is taken off: `:12`, `:12:5`, `(12,5)`, `#L12`, and the form `File "app.py", line 12`.
3. The path is resolved: `~/` from the home folder, an absolute path as it is, and the rest looked for in the session's folder and at the top of that folder's git work tree, in that order.
4. When that file is not there, the characters at the end are taken off one at a time and it is looked at again.
   - Only characters that are not ASCII and punctuation are taken off: `apps/page.tsx에서는` → `apps/page.tsx`.
   - ASCII letters and digits are not taken off. `main.r` is not looked for just because `main.rs` is not there.

### Relative paths

- When the session's folder is not known, relative paths are not looked at.
- When the program in front is `ssh` (or `mosh`, `mosh-client`), relative paths are not looked at. This is because the session's folder is this machine's and the text is another machine's.
- Whether a path is absolute is judged by the platform's rules. On Windows the form `C:\…` is an absolute path.

### Paths on another machine

On a window on another machine the text is that machine's. What looks like a path is a link, and a press asks that machine for the file ([Sessions on another machine](remote.md#files-and-folders-there)).

## hints

`hints` (default Ctrl+Shift+E, on macOS also Cmd+Shift+E) finds the spots that can be chosen on the screen that shows, puts labels on them and takes the keys.

- The spots: URLs and OSC 8 links, the paths of files that are really there (found as in [File path links](#file-path-links)), git hashes.
- A git hash is 7–40 hexadecimal characters with no letter or digit before or after. One that is digits only or letters only is not taken for a hash.
- It works on a screen that is scrolled up too.
- When there is no spot, nothing happens. They are not put up while another session is looked at in the sidebar either.
- When the screen changes, the labels are taken away.
- The [context line](window.md) at the bottom shows the guidance. When they are put up while selecting text with the keyboard or resizing a pane, hints take the keys and the context line shows the guidance of what was there first.

### Labels

- A label is drawn over the cells just before its spot. It does not hide the spot.
- The spot is underlined, and a box goes round the label and the spot together.
- When a spot is near the start of its row and there are too few cells before it, every row is pushed right by that much while the labels are up.
- The letters are `asdfghjkl`. When there are more than nine spots, every label is two letters.
- When the first letter of a two-letter label is typed, the labels that do not start with that letter go away.
- When there are more than 81, only the 81 lowest on the screen get labels.
- The shape is changed with `hints.style`: `box` (default, a box and an underline), `underline` (the underline alone), `label` (the label alone).
- The colour is changed with `hints.color`. It is one of the colour theme's six named colours (`yellow`, `red`, `green`, `blue`, `magenta`, `cyan`), and the default is `yellow`.

### Keys

- Typing a label opens a URL or a path and copies a hash.
- Typing it with Shift copies whatever it is.
- Esc or another key gives it up. That key does not go to the program. Pressing a modifier alone does not count as a key.

## Selecting text with the keyboard

`select-mode` (default Ctrl+Shift+Space) selects text of the screen and the scrollback with keys alone.

- A selection cursor appears at the place of the terminal's cursor. When the screen is scrolled up or the cursor does not show, it appears at the first column of the middle row.
- It takes the keys. Nothing goes to the program. Of the terminal's keys only `select-mode` (which ends the mode) and the keys of the text size work.
- When the input method sends text, the mode ends and that text is dropped.
- When new output pushes the screen up, the selection cursor and the selection follow their text.
- The [context line](window.md) at the bottom shows the keys.

### Movement

| Key | What it does |
| --- | --- |
| `h` `j` `k` `l`, the arrow keys | One cell, one row |
| `w` `b` `e` | A word |
| `0` `^` `$`, Home and End | The row's start, its first character, its end |
| `g` `G` | The very top and the very bottom of the scrollback |
| `H` `M` `L` | The top, the middle and the bottom of the screen that shows |
| Ctrl+U and Ctrl+D | Half a screen |
| PageUp and PageDown | One screen |

- When the cursor goes off the screen, it scrolls only as far as needed.

### Selection and copying

- `v` starts selecting by the character, `V` by the row. While selecting, the same key ends the selection and the other key changes the unit. `o` goes to the other end of the selection.
- `y` or Enter copies and leaves. `Y` copies without the indentation the lines share, and `s` [sends to a session](#sending-to-a-session). When nothing is selected, it copies the character at the cursor.
- Esc ends the selection. Pressed once more, it ends the mode.
- A place is remembered as a row counted upward from the bottom row of the screen, and a column. So a selection can be longer than the screen.
- On copying, the daemon is asked for the text of those rows (`Request::TextRows`). The window cuts it at the columns, and the lines the terminal wrapped are joined again.

### Copying without the shared indentation

Code and answers of agents are often shown indented as a whole, and pasted elsewhere they carry that indentation. The right-click menu's [Copy without indentation], the action `copy-without-indent` and `Y` while selecting with the keyboard drop it.

- It is an action of its own, not a setting: the same selection is wanted one way or the other each time, and `copy` always copies what is selected. The menu shows it only when the selected lines share some indentation. It has no default key, and one can be given in `[keys]`.
- What a line is indented by beyond the shared part is kept. Blank lines do not count.
- When the selection begins inside the first line's indentation, that line counts from its own first column. When it begins after words, or in a row that carries on a wrapped line, the first line stays as it is and does not count.
- Indentation is counted in columns, a tab as the columns it takes. When the lines move by whole tab stops (8 columns), the tabs left over stay tabs. Otherwise they become spaces.
- The primary selection is what was selected, indentation included.

### Sending to a session

The right-click menu's [Send to session…], the action `send-selection` and `s` while selecting with the keyboard paste the selection into another session. An agent is often asked about what another session shows, and copying by hand loses which session that was.

- The session is chosen in the sidebar's list, which already searches, shows what each session does and shows the one chosen beside it. While a selection waits, the list makes no new session and opens no window. Giving the keys back to the terminal gives the selection up.
- The text goes as one bracketed paste: a row with the name of the session it is from, then the lines with `> ` before them. Enter is not typed, since what to do with it is still to be written. The window shows the session afterwards.
- The daemon holds the session meanwhile, so nothing typed by others gets in between. Nothing is pasted into a session that waits for an answer, that another program types into, that has not turned bracketed paste on (each line would be run), that runs slc or that ended after it was chosen (a daemon that starts anew gives numbers again, so the process is compared too). The line says why.
- At most 128 KiB is sent. An agent reads a longer text itself with `capture`.
- It has no default key, and one can be given in `[keys]`. In a window on slc it is off, as slc sends its own selections.

### What it does not have

- Rectangular selection.
- Find inside the mode. Find is done outside the mode.
- The selection mode while lines are unwrapped (`toggle-wrap`, [Drawing](drawing.md)).
- The selection mode while another session is looked at in the sidebar and while a page that covers the window is up.
- The keys inside it are not changed with `[keys]`.


## Pasting a picture

Pasting a clipboard picture or dropping a picture file into a local session inserts its path without pressing Enter. The pane keeps up to four recent pictures within 64 MiB of pixels. Right-click hides a thumbnail. Enter or Esc clears them. Paths in program output never trigger a file read. A PNG written for a clipboard picture is removed after 7 days, when the next one is written.

On a window on another machine files of any kind are copied there first ([Sessions on another machine](remote.md#pasting-and-dropping-files)).

A plain left click on a thumbnail or a picture cell in the focused pane opens the viewer before mouse reporting. The viewer shares the pixels as they were when clicked. Later output cannot replace them. It takes the keys, pointer and pinch until dismissed.
