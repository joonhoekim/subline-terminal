# Around the terminal

[← Design](../design.md) · [한국어](window.ko.md)

This document is about what goes around the terminal's cells (above, below and at the right). The left is the [sidebar](sidebar.md).

There are three criteria.

- The terminal's cells come first. Anything always shown is expensive, even one line.
- A panel kept open for a long time pushes the PTY aside (the session's size changes), and a panel looked at for a moment covers it (the size stays).
- Only two places hold the keys for a long time, the terminal and the sidebar at the left. The others have them for a moment.

`ui.edition` groups window design, typography and colours. To compare designs without losing settings, `custom` uses the ordinary settings and each edition uses its own defaults and adjustments under `[editions.NAME]`. This includes the colour themes for the OS modes. All other settings are shared.

Previewing an edition leaves the settings and the PTY size alone until the choice is saved. The preview keeps a fixed width so the list stays still. Classic uses the current window’s cell size.

`ui.style` sets the layout and lettering of the window controls independently of the colour theme. Editorial uses fine rules and numbered entries. Workstation uses square buttons, pixel icons and status lights. Gameboy reverses the active pane title and shows progress as a four-segment battery so the marks remain distinct across colour themes. All styles except Classic size the topbar and pane headers in logical pixels so zooming the terminal leaves the controls in place.

Editorial places the folder and status after the shaped advances of the topbar and pane titles. The rule under the session name spans only the name.

Workstation reserves a meter below the panes when `window.topbar` is on and the room for panes is at least 400 × 320 logical pixels. It counts busy, waiting, done and error marks as the sessions list does and shows the focused pane’s columns and rows. Settings covers the meter without resizing the PTY.

Silence keeps the pane headers as drag targets but omits the lines between panes and the topbar. Client decorations keep a compact topbar so the window can still be moved and closed.

With `window.topbar` on and at least 380 × 360 logical pixels for panes, Instrument reserves a selector above them. The visible group of channels includes the focused pane. The selectors use the same rectangles for drawing, clicks and taps. A page covers them without resizing the PTY.

Garden grows the leaf on the focused header. Instrument extends the line under the selected channel. Only the paint changes. Both stop requesting frames when the transition ends.

## The topbar

The topbar shows the current session in place of the window's title. There is no row of tabs (it would do what the sidebar does).

What it shows:

- From the left, `[sidebar button] [remote] [slc] name · folder · running program · Ended (code N)`. The last part is there only when the session has ended.
- When the program tells its progress (OSC 9;4, [Programs](programs.md)), the progress is written beside the program's name and also drawn as a bar along the topbar's lower side.
- While the sidebar is collapsed it also shows a summary of the badges of the sessions this window does not show: the number of sessions that are waiting, done or error (`? 2`), bells and notifications (`! 2`), unseen output (`• 2`).
- While one pane is shown alone, the mark of that is here too ([Panes](panes.md)).
- How the daemon knows the folder and the program is in [Programs](programs.md).

The folder:

- When `window.topbar_folders` (0–9) is N, only the last N folders are shown, after `…/`. The default 0 is the whole path.
- When there is not enough room, the folder is cut from its front (down to 12 cells), and when that is still not enough, the folder is left out and then the program.

The buttons:

- The button at the left end collapses the sidebar and brings it back.
- The remote, right of the sidebar button, is which machine's daemon the window is attached to. On a window on another machine it is `⇄ HOST` on the accent colour (with ` · disconnected` while the connection is lost and ` · connecting again` during a try), and on this machine's a button shaped as a screen. Pressing it brings up [Opening a remote window](#opening-a-remote-window).
- A local desktop window that can run slc has an `slc` button beside the remote button. It starts `slc --window` directly in the home folder and keeps the previous pane layout. Each window tracks its own session by ID so a reused name cannot select another session. The name starts with `slc-view-` so slc can omit its own sessions.
- The workbench has its own list and panes. From launch until slc exits, it uses the whole terminal area. The terminal hides its topbar, including client window controls, its meter and its sidebar. It leaves session and pane keys to slc and refuses requests to add a pane. When slc exits, the terminal restores its controls, pane layout and focus.
- At the right are the buttons for splitting, the command history, find and the command palette (`>_`). When the window decorations are `client`, the close button comes to the right of them.
- When there are two panes or more, a button for folding panes and one for resizing them come to the left of the split button. Pressing them is the same as `fold-panes` and `resize-panes` with their keys. While the panes are [folded](panes.md#folded-panes) the folding button is lit and shows the icon that opens them. They come and go, so they are at the left end of the group, and the other buttons do not move.
- The window draws the icon buttons in a single colour.

The topbar and the window decorations:

- The topbar is shown independently of the window decorations (`window.topbar`, on by default).
- When `window.decorations` is `client`, the topbar also does the title bar's work (dragging the window, closing it). Outside the workbench the topbar then stays even when `window.topbar` is turned off.
- With `none` it has the information and the buttons only, without the close button.
- On macOS the topbar is the title bar. The system's title bar is made transparent and the topbar is drawn in its place, so the sidebar button starts at the right of the traffic light buttons. Dragging an empty part moves the window, and pressing it twice zooms the window, minimises it or does nothing, as the system's settings say. In full screen no room is left for the traffic lights. When the terminal hides its topbar, the system's title bar comes back. The rest is in [macOS](macos.md).
- On Windows the system's title bar is left as it is and painted with the theme's background and foreground. The rest is in [Windows](windows.md).

The window's title:

- The window's title is the session's name, and `name — title` when the program has set a title. The title a program sets is not in the topbar, so it goes here.
- While the settings or help page is up, the title is "Terminal sessions" (in the language of the screens), whichever page it is.

## The context lines

- Normally there is none. Whatever has the keys for a moment, and whatever is to be told for a moment, comes up here as one line.
- There are two context lines. A pane's is shown at the bottom of that pane, and the window's at the bottom of the terminal area, at its width ([Panes](panes.md)).
- There is no line of keys for touch devices.
- The line's height is 1.6 times a cell's height. While it is up it lies over the terminal's bottom two rows. The PTY's size stays, and the screen is not moved up when the cursor's row is covered.
- Going to a match and selecting text with the keyboard count the covered rows as not shown.
- While a line takes text (find, the command palette, renaming), the input method's cursor is put on that line. On a device with an on-screen keyboard the compositor can move the window above it.
- While the settings or help page is up, no line is shown.
- Pressing a pane's line gives that pane the keys.

### The pane's line

Each pane's line shows one thing: the first, in this order, of what is up in that pane.

1. The paste question
2. Selecting text with the keyboard
3. Resizing panes (shown on the focused pane only. Not shown while one pane is shown alone)
4. hints
5. The command history
6. Find
7. How far the files being copied to another machine are, with Esc to cancel ([Sessions on another machine](remote.md#pasting-and-dropping-files))

### The window's line

The window's line shows one thing: the first, in this order, of what is up in the window.

1. What ssh asks while a machine is reached ([Sessions on another machine](remote.md#what-ssh-asks))
2. The question before a file or a port of another machine is opened here ([Sessions on another machine](remote.md#files-and-folders-there))
3. The command palette
4. While the list has the keys: a refusal, a question ("Sure? Once more"), the name being typed
5. What the window tells for a moment: why something was not done ([Refused input](#refused-input)), the result of changing the panes, a hint
6. That the connection to another machine is lost, and Enter to try again ([Sessions on another machine](remote.md#when-the-connection-is-lost)). A press on it tries again
7. That the daemon does not answer ([A daemon that does not answer](#a-daemon-that-does-not-answer))
8. How far a file being fetched from another machine is, with Esc to stop it
9. A port of another machine offered. A press on it opens the port here ([Sessions on another machine](remote.md#ports-there))
10. The preview (while a session chosen in the list is looked at)
11. The key hints while the list has the keys

### A daemon that does not answer

- A daemon that has stopped takes what is typed and shows nothing, which cannot be told from a program that hangs. So the window's line says which it is.
- When nothing has come from the daemon for 5 seconds the window asks it with `Request::Alive`, and when nothing comes within 10 seconds it says so. Anything that comes is an answer. A busy daemon answers requests in turn and sends screens, so it is not caught by this.
- In a window on another machine the line names the machine and not its daemon: the network between may be what hangs.
- Only a window with the focus asks. Time during which the window or the computer stood still is not counted.

### When the window's line and a pane's line overlap

The window's line comes in the same place as the lines of the panes at the very bottom of the terminal area. Where they overlap, the one that comes earlier in the order below is shown and the later one is not drawn.

The paste question > selecting text with the keyboard > hints > the command palette > the command history > find > the list's refusal, question and name > what the window tells for a moment > resizing panes > the preview > the list's keys

- The window's line is not shown at all when any of the panes' lines it overlaps comes earlier.
- When the window's line comes earlier, only the panes' lines that overlap it are not shown. The lines of the panes that do not overlap it stay.
- What the window tells for a moment comes before resizing panes. So the reason a resizing key did nothing is shown over that line.

### The line and what takes the keys

What takes the keys is decided separately from the order of the lines ([Keys](keys.md#the-order-keys-are-taken-in)). When only one thing is up, the line shown is the line of what takes the keys. When two are up together, the line shown is sometimes not the line of what takes the keys ([Open questions](../open-questions.md)).

| What is up together | What takes the keys | The line shown |
| --- | --- | --- |
| Selecting text with the keyboard and hints | hints | Selecting text with the keyboard |
| Resizing panes and hints | hints | Resizing panes |
| Resizing panes and the command history | The command history | Resizing panes |
| An ended session and find | The ended session (only terminal actions work) | Find |
| The list that has the keys and find (when the pane's line overlaps the window's line) | The list | Find |
| A page and, in a pane under it, the paste question, hints or selecting text with the keyboard | The paste question, hints or selecting text with the keyboard | None |

## The command history

At the right is this session's command history, as a panel that covers (the PTY's size stays). `history` (Ctrl+Shift+H, on macOS also Cmd+Shift+H) and the topbar's button open it. It brings together in one place what Ctrl+Shift+Z·X·Y (`previous-command`·`next-command`·`copy-output`) and the scrollbar's ticks do.

- For each command it shows the text, the exit code and the time it took. A command still running has `…`, one that ended with 0 has `✓`, one that ended with another code `✗N`, and one that ended with an unknown code `·`.
- Pressing a command, or pressing Enter, scrolls to that command and closes the panel. Each line has a button that copies the output.
- The newest command is at the very bottom. ↑ goes to the older command.
- All styles except Classic measure the cells below in interface units rather than terminal cells. A short history covers only the displayed rows so the output above stays visible.
- The panel covers up to 60% of the pane's width, and 48 cells at most. When that is narrower than 24 cells the panel is 24 cells (the whole pane when the pane is narrower than that).
- An empty Enter is not in the history.
- There is no find inside the panel.
- There is no opening it by dragging from the right edge. That is where the scrollbar is grabbed.
- When the history is empty, the panel says why (shell integration).
- Esc, `history` and a press outside the panel close it. A press on the context line does not.
- Where a command's exit code and the time it took come from is in [Shell integration](shell-integration.md#a-commands-result).

What is done to the chosen command (the names in `[keys]`, the default keys):

| Name | Key | What it does |
| --- | --- | --- |
| `history-copy` | Ctrl+C (on macOS also Cmd+C) | Copies the output |
| `history-copy-command` | Ctrl+Y | Copies the command's text only |
| `history-copy-both` | Ctrl+B | Copies `$ command` and the output together |
| `history-insert` | Ctrl+Enter | Puts the command at the current prompt (does not run it) |
| `open-output` | Ctrl+Shift+O | Opens the output in a file ([Output to the editor](#output-to-the-editor)) |

- `history-insert` works only when the shell is at its prompt (no program is running in front, it is not a full-screen program, and the session has not ended). A command of several lines is put in only when the shell has turned bracketed paste on, because otherwise each line would be run.

## Output to the editor

- `open-output` (default Ctrl+Shift+O) writes the output of the last command in sight (the same range as `copy-output`) to a file and opens it with the program of `open.file`. When `open.file` does not take that file, the file is opened with the program the desktop opens it with. In the command history panel it is the output of the chosen command.
- `open-scrollback` does the same with the whole scrollback and the screen. It has no default key (it is run from the command palette).
- The file is `subline-terminal/output/name-time.txt` in the cache folder. The cache folder is `$XDG_CACHE_HOME` or `~/.cache` on Linux, `~/Library/Caches` on macOS and `%LOCALAPPDATA%` on Windows, and the system's temporary folder when none of these can be found.
- Files more than a day old are deleted when the next file is written.
- When the folder cannot be made or the file cannot be written, the reason is shown on the window's context line ([Refused input](#refused-input)).

## The settings and help pages

- The settings and help are pages that cover the whole window. The tabs are [Sessions]·[Settings]·[Help]. Choosing [Sessions] or pressing the `settings-sessions` shortcut closes the page and focuses the sidebar. In slc, focus returns to the workbench because it manages its own session list.
- When there is room beside the settings and their description, the current session list appears on the right as a read-only preview. This shows the style even when the sidebar is hidden. The preview takes no space from the PTY.
- The settings page is opened with `open-config` (Ctrl+Shift+,, on macOS also Cmd+,), the command palette and [⚙ Settings] at the very bottom of the sidebar.
- Help is opened with `help` (Ctrl+Shift+/, on macOS also Cmd+Shift+/), the command palette and the sidebar's [? Help].
- Help says what this terminal is in two paragraphs, and below them shows the keys used often, grouped by [the categories of keys](keys.md#the-categories-of-keys), with the keys of the current keymap. A category with no key used often and keys that are turned off are left out. When the window is wide there are two columns. At the very bottom come two sentences that say where keys are changed and tell of the command palette.
- The Keys group of the settings lists every key and changes them. It is divided into the same categories as help.
- Help is scrolled with ↑↓·PageUp·PageDown·Space·Home·End and the wheel, and closed with Esc. A finger and the trackpad scroll it too.
- While the settings or help page is up, the wheel does not scroll the session under it.
- Enter on a colour opens [choosing a colour](drawing.md#choosing-a-colour).

The settings page's groups:

- Appearance keeps the edition beside the style, colour theme and fonts so the user can compare the complete design with its parts.
- The settings are divided into groups (Appearance, Start, Programs, Colors, Text and mouse, Window, Prompt, Agents, Language, Keys), and the Keys group is divided once more into [the categories of keys](keys.md#the-categories-of-keys). There are more than 100 keys, too many to choose from in one list without find.
- When the page is wide (104 cells or more), the groups are lined up at the left and the list in the middle shows only the group of the chosen entry. In the Keys group it shows only the chosen entry's category.
- The Keys group is unfolded only while one of its entries is chosen: its categories are lined up under Keys, indented, and the `▸` beside Keys becomes `▾`. When another group is chosen it is folded again and Keys is one line. There is no key or button of its own to fold and unfold it: it follows the chosen entry.
- Each line has on its right how many entries it has. While searching, it is how many were found.
- Tab and Shift+Tab go to the next and the previous group, and in the Keys group they go through its categories one by one. After the last category comes the first group, and before the first group the last category.
- Pressing a group or a category goes to its first entry. Pressing Keys goes to the first entry of the first category.
- ↑↓ do not stop at the end of a group or a category: they go on into the entries of the next.
- Find looks through every group and category, and shows what it finds as one list without headings.
- When the page is narrow there is no list at the left, and the list in the middle has a heading for each group. The Keys group has one for each category, as `Keys › Sessions`.

How the settings page writes to the file:

- At every change it reads the settings file again and writes the file as it is now with that one value changed. What was edited in the file by hand after the page was opened stays. The file's comments and order stay too.
- Before writing, the value is checked the same way the terminal reads it. A refused value is not written to the file: it stays as typed, with the reason shown beside it (`"big" is not 6~72`).
- A file that does not read as TOML is not written to. When the page is opened and when a value is about to be changed, it shows "Line N of the file is not TOML: settings are not saved", and changes nothing until the file is fixed. Changing a colour does not make a theme of the user's own either.
- The settings the window writes by itself (the sidebar's width changed by dragging, the theme chosen in the command palette) are written the same way. When they cannot be written, the reason is shown on the window's context line ([Refused input](#refused-input)).

## The command palette

- `palette` (Ctrl+Shift+P, on macOS also Cmd+Shift+P) and the topbar's `>_` button open it.
- One fuzzy find reaches actions, the panes' layout modes, sessions, settings, themes and the machines to open a window on. It is the fuzzy find of the list of sessions.
- It takes the keys on the context line, and the results cover what is above the line. Up to 10 rows of matches are shown.
- An action is found by its words on the screens and also by its name in `[keys]`. The key bound now is shown at the right.
- Of the sessions, only the running ones that this window does not show appear. Each has two items: showing it in this window and opening it beside.
- A setting appears by its key's name. Choosing it opens the settings page with that name already looked for.
- Choosing a theme writes it to `colors.theme` ([the same way the settings page writes](#the-settings-and-help-pages)).
- Choosing a host opens a window attached to that host's daemon. Which hosts are listed is in [Sessions on another machine](remote.md#from-a-window).
- Each of the words looked for is matched separately, in any order (find in the list and in the settings does the same).
- Tab is the same as ↓ ([The lists' keys](keys.md#hardcoded-keys)). Enter does the chosen one. Pressing a row does it too.
- Esc first deletes the text typed, and then closes. Pressing `palette` again closes it too. A press anywhere that is not a row or the context line closes it.

### Opening a remote window

A dialog that opens a window attached to another machine's daemon. It is the command palette's look and keys, with the hosts alone.

- The topbar's remote, the [⇄ Remote] button at the bottom of the sidebar, and `remote` (no key by default) bring it up. Pressing the topbar's remote again puts it away.
- The context line begins with `Remote › `. While nothing is typed, how a host is written (`user@host`, `ssh://user@host:port`, a Host of `~/.ssh/config`) follows the cursor.
- On a window on another machine "Close remote connection", "Open a local window", that machine's ports and "Open the folder in the editor" come first, and before them "Reconnect to the remote machine now" while the connection is lost ([Sessions on another machine](remote.md#from-a-window)).
- What is typed comes last as a host, a single word too ("New host" at its right). Unlike the palette, it comes also when other things are found.
- When one is chosen with Enter or a press, the dialog stays and the row says "Connecting…" at its right. Once attached, the dialog goes and that machine's window comes up. When it cannot attach, the row's right says the last line ssh said in red, and the dialog stays so that the destination can be changed and chosen again. Typing clears what the row said.
- Which machines are listed and how they are attached to is in [Sessions on another machine](remote.md#from-a-window).

## Pointer feedback

- Whatever can be pressed gets a little lighter under the mouse (the topbar's buttons, the sidebar's sessions and buttons, the pages' tabs and ribbon, the palette's lines).
- The area that gets lighter is exactly the area a press hits. It feels wrong when what shows and where a press lands differ much.
- While it is pressed (by the mouse or by a finger) it is one step lighter still.
- When the pointer stays 0.5 seconds on a topbar button, the action's name and key are shown below it.
- A finger does not hover.

## The rules of shape

- For whatever can be pressed, the shape that shows is the area a press hits.
- A key written on the screen is read from the keymap and written short (`^⇧,`, on macOS `⌘,`).
- Patches on the background and dim text are made by mixing the background colour towards the text colour. So they show in a light theme too.
- The sidebar's lines reach the window's ends and each other.

## The words of the screens

- The words of the screens are in the table for each language in `lang/` (한국어, English, 日本語).
- The table is a struct, so the build fails when a language lacks even one entry.
- `language` chooses the language. The default `auto` follows the first of `LC_ALL`, `LC_MESSAGES` and `LANG` that has a value. A value that starts with `ko` is Korean, one that starts with `ja` is Japanese, and anything else, or none of the three set, is English.
- The settings' descriptions (the schema) and the words of the CLI are in English. The warnings about the settings file and the daemon's reasons for refusing are in English too.

## Refused input

- When a name the user typed is refused (the name is taken, it is empty, the daemon refused the renaming), the typed value is left as it is, to be corrected in place.
- Why it was refused is shown beside it, and goes when the user starts correcting.
- When the daemon refuses something that is not a typed value while the list has the keys, the reason is shown on the window's context line until the next key. That key only clears the reason.
- Otherwise the reason is shown on the window's context line for 4 seconds and also written to the log (stderr). What is shown this way: what the daemon refused, a program that opens links or files (`open.url`, `open.file`) that could not be started, files and settings that could not be written.
- While the settings or help page is up, no context line is shown, so these are not seen.
- When a refusal comes for a pane that has never received a screen, that pane is closed and the reason is shown on the window's context line ([Panes](panes.md)).
