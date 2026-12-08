# The list of sessions: the sidebar

[← Design](../design.md) · [한국어](sidebar.ko.md)

The list of sessions is the sidebar at the left of the window. A window uses this list to switch the session it shows (as a tab manager does). The right shows one session in each [pane](panes.md). There is no row of tabs. The sidebar does the same work.

The sidebar deals with sessions only. The settings and help are pages that cover the whole window ([Around the terminal](window.md)), and the sidebar has only the buttons that open those pages.

## Shape

- The list of sessions is at the left and the attached session at the right. Pressing a session in the list switches the right to that session, and the list stays up.
- The top row is the title and the number of sessions (`Sessions · N`, ended sessions count too), with the `Simple` button (`간단히` on the Korean screens) at the right end. Below it come the new session button, the find line, the sessions, and at the very bottom the help and settings buttons ([Buttons and menus](#buttons-and-menus)).
- The width is `sessions.sidebar_width` (16–60 cells, default 28). Dragging the list's right side changes it, and the width is written to the settings when the side is let go. During the drag the session keeps its size, and when the side is let go the session takes the room that is left.

## Where the keys are

- Two places hold the keys for a long time: the terminal (the default) and the list.
- Pressing the list or `sessions` (Ctrl+Shift+L, on macOS also Cmd+L) gives the list the keys. Pressing Esc or pressing the terminal gives the terminal the keys.
- Pressing a running session in the list without a modifier shows that session, and the keys go back to the terminal. The new session button does the same.
- While the list has the keys, the terminal's block cursor is a hollow box, the list shows a highlight, and the [context line](window.md) shows the list's key hints (while another session is previewed, that place shows the previewed session's name). The input method's place is then the list's find line.
- When the terminal is pressed while the list has the keys, that first press only takes the keys and does not go to the program. In a program that uses the mouse, one press is lost.
- The terminal's keys that run while the list has the keys are in [Keys](keys.md).

## Collapsing

- `sidebar` (Ctrl+Shift+B) and the button at the topbar's left end collapse the sidebar and bring it back. When it is collapsed only the session shows.
- Collapsing is per window. The setting `sessions.sidebar` (default true) decides only whether a new window opens with the sidebar shown.
- In a narrow window it collapses by itself: with one pane, when fewer than 40 cells are left beside the list, and in a split window, when less than the panes' minimum width is left beside the list. Dragging the list's side stops where the same width is left.
- Pressing `sessions` while it is collapsed puts the list over the terminal for a moment. The session keeps its size.
- A collapsed sidebar is hidden completely. While it is collapsed the other sessions' badges are summarised in the topbar ([Around the terminal](window.md)).

## The preview

- While the list has the keys, choosing with ↑↓ shows that session in the place of the focused pane.
- The window only looks at the session and does not attach (`Act::Peek`). It does not change the session's size: it cuts the screen to the pane's size.
- Enter or a press switches to that session, and Esc goes back to the session that was there.
- No input goes to the previewed screen.
- A session that a pane of this window shows is not previewed. When it is the session of a pane other than the focused one, an outline is drawn round that pane.

## Moving between sessions

The keys below follow the list's order and count running sessions only. The order is in [Changing the order](#changing-the-order).

| Name | Default key | What it does |
| --- | --- | --- |
| `next-session`·`previous-session` | Ctrl+Tab·Ctrl+Shift+Tab | Shows the list's next or previous session in this window. Sessions that another pane of this window shows are skipped |
| `session-1`–`session-9` | Ctrl+1–9 (on macOS also Cmd+1–9) | Shows the nth of the running sessions in the list |
| `new-session` | Ctrl+Shift+T, Ctrl+Shift+\` | Makes a new session in this window |
| `next-waiting` | Ctrl+Shift+J (on macOS also Cmd+J) | Shows a session that waits |
| `last-session` | None (by the command palette and `[keys]`) | Shows the session shown before the current one |

- `new-session`'s Ctrl+Shift+\` is VS Code's key for a new terminal. Cmd+\` on macOS is the system's key for moving between windows, so it is not used.
- `next-waiting` searches once round the list in its order, starting after the current session. It looks for waiting, then, when there is none, for done or error, then for a bell (`!`), then for unseen output. When there is none of these it does nothing.
- Pressing `last-session` again comes back (it switches between two sessions). Each pane remembers its own session shown before. When that session has ended or is shown in another pane of this window, the key does nothing.
- When another pane of this window already shows the session to go to (also for a press in the list), the session is not switched: the focus moves to that pane.
- A window attached to a session gets that session's title at once.

## Starting and ended sessions

- A window opens with the most recent session or a new session attached at the right, as `start` says. The right is never empty. `start` is in [Sessions](sessions.md).
- The most recent session is the one last used (`used_ms`) among the running sessions that no window shows. When there is none, a new session is made.
- When the session being shown ends, its screen is left as it is and the context line shows "Ended (code N)" and [Clear away]. It stays until the user clears it away or chooses another session. An ended session takes no keys (the terminal's keys run), and Enter clears it away. Which session is shown after it is cleared away is in [Panes](panes.md).

## Badges and notifications

- Unseen output (`•`) and `!` are shown before the time in the list. `!` takes precedence over unseen output.
- `!` is put on a session whose bell rang while no window showed it, and on a session shown in another pane of this window that got a bell or a notification (OSC 9 and the like) while the focus was in a different pane.
- `•` is not put on a session that this window shows.
- A notification from a session that no window shows is put up even when a window has the focus.
- Looking at that session clears the mark.
- The daemon sends the list to the subscribed windows when the list changes, and knows for each session the time of the last output (`active_ms`), the time it was last used (`used_ms`), the unseen output and the bell.

## A session's item

- The first row is the status dot, the name and the time.
- The second row is the status symbol, the progress and the note. Without a note it shows the title, and without a title, the folder.
- Below it the session's [last lines](#last-lines) are shown in `sessions.preview_lines` rows (0–4, default 2, none with 0).
- At the very bottom comes the divider from the next session. The divider belongs to no session (pressing it does nothing).
- An item's height is the same for every session (3 + `sessions.preview_lines`).
- The status dot is a red `✕` for an ended session, a green `●` for a session this window shows, a yellow `●` for a session another window shows, and `○` for a session no window shows. A session this window shows also has a vertical bar drawn at the left end (in the accent colour for the focused pane's session, in a dim colour for another pane's session).
- The time is the time since the last output, written short as a badge: `now`, `10min`, `3h`, `2d` (in Korean `방금`, `10분`, `3시간`, `2일`). It is drawn in one row of cells, so it is not outlined: it is a filled shape with round ends.
- A numeric name given by the daemon (`1`, `2`, …) is not shown in the first row when there is a title: the title takes its place (and the second row is the folder). Find, `attach` and the keys for the nth session still use the name and the order.
- In the list, the spinner character at the front of a title (Braille, ◐◑, ✳ and the like) is left out. So a turning spinner alone does not make the daemon send the list again.
- When the chosen session ends or leaves the list while the list has the keys, the session that moves up into its place (the next session, or the one just before when it was the last) becomes the chosen one. The choice does not follow the session down to the ended sessions.

## Status marks

What a session's status is and how it is told is in [Status](status.md). This section is how the list draws it.

- The status mark is drawn at the front of the second row: busy `▸`, waiting `?` (yellow), done `✓` (green), error `✕` (red). idle is not drawn.
- After the mark comes the note when there is one, and the title when there is not. The progress goes between the mark and the note. The note is shown only when there is a status mark.
- Every told status is drawn, and of the guessed statuses only waiting. A guessed busy changes as time passes, so drawing it would need a timer.

## Last lines

- The daemon sends each session's last lines with the list (`SessionInfo::tail`, up to 4 lines). A line taken from the screen is at most 200 characters.
- When the shell has marked its prompts (OSC 133, [Shell integration](shell-integration.md)), they are the end of the output of the newest command that has output. The prompt waiting below is left out. Without prompt marks they are the end of the screen.
- Lines with no letter or digit (empty lines, rules) are left out, and runs of spaces between words are reduced to one space.
- The prompt is looked for in the bottom 400 rows only.
- The list is sent again when the output settles, and at most once a second while it goes on.
- A program whose screen ends with its own input line tells its last lines itself (`say`, the Claude Code hook). The rules are in [Status](status.md).

## Changing the order

- The list's order is the daemon's. A window changes it by sending `Act::Move { before }` with session numbers: the session goes before `before`, or to the very end when there is none.
- At first it is the order the sessions were made in, and a new session goes at the very end.
- A window moves running sessions among themselves only. The ended sessions stay together below them.
- Nothing is moved while there are words looked for.
- A window changes its own list first, without waiting for the daemon's answer.

Dragging:

- Pressing a session shows that session at once, and dragging it more than 4px with the button held draws the session at the place under the pointer (the other sessions move aside).
- When it is let go it stays there. Esc, another press and the window losing the focus put it back where it was.
- When it is dragged beyond the sessions that show, the list moves on by one item for every row the pointer moves.
- With a finger, a long press puts up the menu, and dragging without lifting the finger closes the menu and drags the session. Dragging without a long press scrolls. Dragging with a finger does not switch the session shown.

Keys:

- `move-session-up`·`move-session-down` (Ctrl+Shift+PageUp·PageDown) move a session one place at a time.
- They move the chosen session while the list has the keys, and otherwise the focused pane's session.

## Marking several

- A marked session shows with `✓` in the status dot's place and a dark background (`PRESSED`). Pressing a session with Shift or Ctrl does not switch to it.
- Shift+press is a range: it marks from the anchor session to the pressed session and unmarks the rest. The anchor is the session last pressed without a modifier, or the session being shown when there is none. Marking another range leaves the anchor as it is.
- Ctrl+press is one at a time: it marks the pressed session or unmarks it. When none is marked, the anchor session is marked along with it. The pressed session becomes the anchor of the next range.
- On macOS Cmd+press marks one at a time. Ctrl+press there counts as the right button in the sidebar.
- While the list has the keys, Shift+↑↓ (PageUp·PageDown too, and Home·End when there are no words looked for) marks from the session it started on to the session moved to. Pressing them without Shift unmarks.
- The menu of marked sessions has [End all marked] only. Marked sessions that have already ended are removed from the list.
- Ending from the list (`list-end`, `end-session`) asks once and then ends all the marked sessions.
- A press without a modifier, Esc, the keys going back to the terminal and a change of the words looked for all unmark.
- A session is opened in a new window from its menu and with the list's `list-open-window` (Shift+Enter). It is opened in a new pane of this window with the menu's [Open beside] and `list-open-beside` (Ctrl+Enter).

## Scrolling

- When there are more sessions than fit, a scrollbar on the list's right side (the side that changes the width) shows the range now in sight. It shows the position only and cannot be dragged (dragging that side changes the width).
- The wheel, two fingers on the trackpad and dragging with a finger move the list one item at a time.
- While the list has the keys, PageUp·PageDown move one screen at a time.

## Simple

- The `Simple` button at the top right of the sidebar reduces each session to one row (the status dot, the name, the badges and the time), per window. The dividers go too. It is for many sessions in a small window.
- A new window starts with `sessions.simple` (default false), and when that value is changed in the settings the open windows follow.

## Buttons and menus

At the very top:

- Below the title is the [+ New session KEY] pill, and below that the [Find KEY] pill, a line each.
- When there are words looked for, the new session button shows them as the name (`+ New session "name"`), and pressing it makes a session with that name.
- The key beside the new session button is `new-session` while the list does not have the keys, `list-new` while it has them, and `⏎` when no session is found (Enter makes a new session with that name).
- The find line is the line where the words looked for are written while the list has the keys.
- When the sidebar is narrow the pills leave out their keys.

At the very bottom:

- [? Help KEY], below it [⚙ Settings KEY], and beside settings [✕ Clear ended N] (only when there are ended sessions). The settings button is the one button kept always in sight.
- When they do not fit on one line, the clear button goes on a line above help.
- Pressing the clear button removes every ended session from the list without asking.

The session menu:

- A right click opens it. A finger opens it with a long press on the session (a touch device has no right click).
- It has [Rename]; for a running session also [End]·[Open in a new window] and (when it is not the focused pane's session) [Open beside]; for an ended session [Remove from list].
- [End] chosen from the menu does not ask again, unlike `list-end` (Ctrl+X, Delete). Opening the menu counts as the first press.

## Find

- Find is fuzzy and looks at the name and the title: it matches characters that are apart, ranks first the matches whose characters are together or at the start of a word, and ranks the name before the title.
- Each of the words looked for is matched separately, in any order.
- When there are no words looked for, running sessions come before ended sessions, and within each it is the list's order.
- Tab fills the words looked for with the name of the session that matches best. Esc first deletes the words looked for, then unmarks the marked sessions, and after that gives the keys back to the terminal.
- Making a new session or renaming one with a name that is already taken is not done: the typed name is left and the user is told ([Refused input](window.md)).
