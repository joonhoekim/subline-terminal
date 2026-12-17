# The list of sessions: the sidebar

[← Design](../design.md) · [한국어](sidebar.ko.md)

The list of sessions is the sidebar at the left of the window. A window uses this list to switch the session it shows (as a tab manager does). The window remembers a layout of panes for each [tree](#the-tree), and going to a session of another tree switches to that tree's layout ([A view for each tree](panes.md#a-view-for-each-tree)). The right shows one session in each [pane](panes.md). There is no row of tabs. The sidebar does the same work.

The sidebar deals with sessions only. The settings and help are pages that cover the whole window ([Around the terminal](window.md)), and the sidebar has only the buttons that open those pages.

## Shape

- The list of sessions is at the left and the attached session at the right. Pressing a session in the list goes to that session on the right ([A view for each tree](panes.md#a-view-for-each-tree)), and the list stays up.
- The top row is the title and the number of sessions (`Sessions · N`, ended sessions count too), with the `Simple` button (`간단히` on the Korean screens) at the right end. Below it come the new session button, the find line, the sessions, and at the very bottom the help and settings buttons ([Buttons and menus](#buttons-and-menus)).
- The width is `sessions.sidebar_width` (16–60 cells, default 28). Dragging the list's right side changes it, and the width is written to the settings when the side is let go. During the drag the session keeps its size, and when the side is let go the session takes the room that is left.

## Where the keys are

- Two places hold the keys for a long time: the terminal (the default) and the list.
- Pressing the list or `sessions` (Ctrl+Shift+L, on macOS also Cmd+L) gives the list the keys. Pressing Esc or pressing the terminal gives the terminal the keys.
- Pressing a running session in the list without a modifier and letting go without dragging shows that session, and the keys go back to the terminal. The new session button acts on the press.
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
- Enter or a press goes to that session ([A view for each tree](panes.md#a-view-for-each-tree)), and Esc goes back to the session that was there.
- No input goes to the previewed screen.
- A session that a pane of this window shows is not previewed. When it is the session of a pane other than the focused one, an outline is drawn round that pane.

## Moving between sessions

The keys below follow the list's order and count running sessions only. The order is in [The tree](#the-tree) and [Changing the order](#changing-the-order).

| Name | Default key | What it does |
| --- | --- | --- |
| `next-session`·`previous-session` | Ctrl+Tab·Ctrl+Shift+Tab | Goes to the list's next or previous session |
| `session-1`–`session-9` | Ctrl+1–9 (on macOS also Cmd+1–9) | Goes to the nth of the running sessions among the rows drawn |
| `new-session` | Ctrl+Shift+T, Ctrl+Shift+\` | Switches to a new view of a new session alone |
| `next-waiting` | Ctrl+Shift+J (on macOS also Cmd+J) | Goes to a session that waits |
| `last-session` | None (by the command palette and `[keys]`) | Goes to the session that had the focus before the current one |

- Going to a session follows the rule of [A view for each tree](panes.md#a-view-for-each-tree): when a pane of the view shown shows it, the focus moves to that pane; in the same tree, it opens in a new pane of the view shown (or, when another window shows it, goes to that window); in another tree, the window switches to that tree's view.

- `new-session`'s Ctrl+Shift+\` is VS Code's key for a new terminal. Cmd+\` on macOS is the system's key for moving between windows, so it is not used.
- `next-session`·`previous-session` and the keys for the nth session count the rows drawn: the descendants in a folded group are not counted. The nth the eye counts is the nth.
- `next-waiting` searches once round the list in its order, starting after the current session. It looks at the descendants in folded groups too: it is the key that goes to the sessions a folded row's summary tells of. It looks for waiting, then, when there is none, for done or error, then for a bell (`!`), then for unseen output. When there is none of these it does nothing.
- Pressing `last-session` again comes back (it switches between two sessions). The window remembers one session that had the focus before. It changes as the focus moves between panes and as the view changes. When that session has ended, the key does nothing.
- When another pane of this window already shows the session to go to (also for a press in the list), the session is not switched: the focus moves to that pane.
- A window attached to a session gets that session's title at once.

## Starting and ended sessions

- A window opens with the most recent session or a new session attached at the right, as `start` says. The right is never empty. `start` is in [Sessions](sessions.md).
- The most recent session is the one last used (`used_ms`) among the running sessions that no window shows. When there is none, a new session is made.
- When the session being shown ends and is removed from the list (the user ended it, or it [ended by itself and does not stay](sessions.md#a-session-that-ended-by-itself)), another session is shown at once. When it stays as ended, its screen is left as it is and the context line shows "Ended (code N)" and [Clear away]. It stays until the user clears it away or chooses another session. An ended session takes no keys (the terminal's keys run), and Enter clears it away. Which session is shown after it is removed or after it is cleared away is in [Panes](panes.md).

## Badges and notifications

- Unseen output (`•`) and `!` are shown before the time in the list. `!` takes precedence over unseen output.
- `!` is put on a session whose bell rang while no window showed it, and on a session shown in another pane of this window that got a bell or a notification (OSC 9 and the like) while the focus was in a different pane.
- `•` is not put on a session that this window shows.
- A notification from a session that no window shows is put up even when a window has the focus.
- Looking at that session clears the mark.
- The daemon sends the list to the subscribed windows when the list changes, and knows for each session the time of the last output (`active_ms`), the time it was last used (`used_ms`), the unseen output and the bell.

## A session's item

- The first row is the status dot, the name and the time.
- The second row is the status symbol, the progress, the [locks](locks.md#where-they-are-seen) its programs hold or wait for, and the note. Without a note it shows the title, and without a title, the folder. The folder is [the folder it works in](status.md#the-folder-it-works-in) when its program told one.
- Below it the session's [last lines](#last-lines) are shown in `sessions.preview_lines` rows (0–4, default 2, none with 0).
- At the very bottom comes the divider from the next session. The divider belongs to no session (pressing it does nothing).
- An item's height is the same for every session (3 + `sessions.preview_lines`).
- The status dot is a red `✕` for an ended session, a green `●` for a session this window shows, a yellow `●` for a session another window shows, and `○` for a session no window shows. A session this window shows also has a vertical bar drawn at the left end (in the accent colour for the focused pane's session, in a dim colour for another pane's session).
- When two neighbouring items both have a bar, the bar goes on through the divider's row between them. The bar shows the range of the sessions this window shows, so it is not broken at each item. On the divider's row the bar is dim: the accent colour is used only on the rows of the focused pane's session, so an accent bar and a dim bar join too, and the colour tells the focus. When the next item has no bar, the bar ends at the item's last row.
- The time is the time since the last output, written short as a badge: `now`, `10min`, `3h`, `2d` (in Korean `방금`, `10분`, `3시간`, `2일`). It is drawn in one row of cells, so it is not outlined: it is a filled shape with round ends.
- A numeric name given by the daemon (`1`, `2`, …) is not shown in the first row when there is a title: the title takes its place (and the second row is the folder). Find, `attach` and the keys for the nth session still use the name and the order.
- In the list, the spinner character at the front of a title (Braille, ◐◑, ✳ and the like) is left out. So a turning spinner alone does not make the daemon send the list again.
- When the chosen session ends or leaves the list while the list has the keys, the session that moves up into its place (the next session, or the one just before when it was the last) becomes the chosen one. The choice does not follow the session down to the ended sessions.
- A child session's item is indented as [The tree](#the-tree) says. Its height is the same.

## Status marks

What a session's status is and how it is told is in [Status](status.md). This section is how the list draws it.

- The status mark is drawn at the front of the second row: busy `▸`, waiting `?` (yellow), done `✓` (green), error `✕` (red). idle is not drawn.
- After the mark comes the note when there is one, and the title when there is not. The progress goes between the mark and the note. The note is shown only when there is a status mark.
- Every told status is drawn, and of the guessed statuses only waiting. A guessed busy changes as time passes, so drawing it would need a timer.

## Last lines

- The daemon sends each session's last lines with the list (`SessionInfo::tail`, up to 4 lines). A line taken from the screen is at most 200 characters.
- A line is a line the program printed: a long line the terminal wrapped into several rows is read as one line. In a narrow session a row is only the end piece of its line, so reading rows would show the end of a line and not its start. The list cuts a line wider than itself with `…`.
- When the shell has marked its prompts (OSC 133, [Shell integration](shell-integration.md)), they are the end of the output of the newest command that has output. The prompt waiting below is left out. Without prompt marks they are the end of the screen.
- Lines with no letter or digit (empty lines, rules) are left out, and runs of spaces between words are reduced to one space.
- The prompt is looked for in the bottom 400 rows only.
- The list is sent again when the output settles, and at most once a second while it goes on.
- A program whose screen ends with its own input line tells its last lines itself (`say`, the Claude Code hook). The rules are in [Status](status.md).
- Lines a program told before its told status last changed are drawn faint ([Telling the last lines](status.md#telling-the-last-lines)), so that the lines of the work before do not look like those of the work now.

## The tree

A session has at most one parent session. The list draws this relation as a tree: a child comes once, under its parent.

```
s1
  s2      (shown as a pane in s1's window)
  s3
s4
s5
```

### The parent

- The daemon records each session's parent (`SessionInfo::parent`, `parent` in `ls --json`). It survives a hot restart.
- The relation is between sessions, not the layout of a window. A session shown in two windows still comes once in the list, under its parent. In the other window it is only shown (the yellow dot).
- The parent changes only by an explicit act. Being shown in a window does not change it.

  | Act | Parent |
  | --- | --- |
  | `run --beside`, `attach --beside` | The calling session, or the session of `--of` ([A program starting a session beside it](beside.md)) |
  | `new -d --parent NAME`, `run -d --parent NAME` | The session NAME ([Sessions and the daemon](sessions.md#making-one-without-a-window)) |
  | [Open beside] in the session menu, `list-open-beside`, [Open beside] in the command palette, splitting (`split`, `split-…`, splitting in the menu) | The focused pane's session, or the topmost of its ancestors that this window shows ([Panes](panes.md#splitting-and-opening-beside)) |
  | Dragging in the list | Where it is dropped ([Dragging](#dragging)) |
  | Dragging from the list into the terminal area | As [Open beside], but from the pane it is dropped on ([Dropping from the list](panes.md#dropping-from-the-list)) |
  | Closing a pane, [Take out of window] in the session menu | None (top level). Only when the parent is shown in this window ([Closing a pane](panes.md#closing-a-pane)) |
  | `pane-to-window`, [Move to a new window] in the menu of marked sessions | Not changed ([Closing a pane](panes.md#closing-a-pane)) |

- A new session made by a split has a parent too. The window keeps a view for each tree ([A view for each tree](panes.md#a-view-for-each-tree)), and this makes one view's panes one tree in the list as well. Without a parent, the session split would come apart at the top level of the list and not show as that view's.
- The window tells the parent of a session split with `Act::SetParent` once the daemon has made it (once the window has its name).
- Cycles are refused: a session cannot be made a child of itself or of its own descendant. The daemon refuses it (`Notice::Error`), and the window shows no place to drop there. When `--beside` would make a cycle, the session is only shown and the parent is not changed.
- An ended session cannot be a parent.

### When a parent ends

- When a parent ends or is removed from the list, its children become top-level sessions. The children go on running.
- An ended parent that stays in the list keeps no children. Ended sessions gather at the bottom of the list, and running children are not to follow it down there.
- An ended child keeps its parent and comes after its running siblings in the group. When a harness's member ends, its result is still seen under the orchestrator.

### The tree's order

- The top-level sessions are in the order of the daemon's list, running sessions before ended ones.
- Children come right under their parent in the order of the daemon's list, running children first. Children's children likewise.
- There is one order, the daemon's list. Siblings come in the order they have in the daemon's list.

### A child's row

- A child is indented 2 cells for each level. Indentation goes to the second level, and a deeper session is drawn at the second level's place. This leaves room for names in a narrow sidebar.
- A guide line runs in the parent's status dot column, from under the dot to the last child's first row, without a break. It is `│` from the parent's second row, `├─` on a child's first row (`└─` for the last child), and `│` on that child's other rows when more siblings follow.
- A deeper session drawn at the second level's place counts as a sibling of the second level for the guide line. The guide line of the rows drawn in one column does not break between them.
- A divider branches from the guide line of the next item (`├`). The guide lines of the levels before it go through the divider's row as `│`. The divider under the last item of a group starts at the left end.
- The pane mark (the vertical bar at the left end) is not indented.

### Folding a group

- A session with children has a mark of its number of descendants before the time on its first row: `▾N` unfolded, `▸N` folded. Pressing it folds and unfolds.
- A folded session shows its own row only, and its descendants are not drawn.
- At the right of a folded row's second row a summary counts the descendants' statuses: waiting `?N`, error `✕N`, done `✓N`, busy `▸N`. The symbols and colours are those of [Status marks](#status-marks). In Simple it is drawn after the name.
- A folded row shows the marks of its hidden descendants too: the bar at the left when a pane of this window shows a hidden descendant (in the accent colour for the focused pane, a dim colour otherwise), and the mark before the time for a hidden descendant's bell or unseen output.
- While the list has the keys, ← folds the chosen session (when there is nothing to fold, it chooses the parent). → unfolds (when it is unfolded, it chooses the first child).
- The session menu has [Fold]·[Unfold].
- A group is not unfolded when a session in it comes to be shown.
- The daemon records folding for each session (`SessionInfo::folded`, `Act::Fold`). A group is the relation between sessions that the daemon records, and folding is about that group. So, like the list's order, every window shows the same, and it survives the daemon's and the window's hot restarts. Collapsing the sidebar and Simple are each window's own and do not survive a hot restart.
- The daemon clears the folding of a session whose children have all gone. A new child later is not hidden.

### While finding

- While there are words looked for the list is not a tree: the matching sessions show without indentation, best match first. Sessions in folded groups are found too.
- The order of the best match and the order of the tree cannot go together. Tab fills in the best match too.
- While finding, ←→ do nothing.

## Changing the order

- The list's order is the daemon's. A window changes it by sending `Act::Move { before }` with session numbers: the session goes before `before`, or to the very end when there is none.
- At first it is the order the sessions were made in, and a new session goes at the very end.
- A window moves running sessions only. The ended sessions stay together at the bottom of the top level and of each group.
- Moving a parent takes its descendants along. Their place is under the parent.
- Nothing is moved while there are words looked for.
- A window changes its own list first, without waiting for the daemon's answer.

### Dragging

- Pressing a session and letting go without dragging shows that session. Dragging it more than 4px with the button held starts a drag, and the session is not shown. Were it shown on the press, every drag would switch the window to the session dragged.
- The dragged session shows as chosen, and the list stays still and marks where it would go.
- Dragged into the terminal area, it is dropped on the panes. Where it goes and what it does are in [Dropping from the list](panes.md#dropping-from-the-list). The rules below are for dropping in the list.
- Where it goes is decided by the part of the item the pointer is over.

  | Pointer | Where it goes |
  | --- | --- |
  | The top quarter of an item | Before that session. The parent is that session's parent |
  | The bottom quarter of an item | After that session. When its own children are drawn under it, as its first child; otherwise the parent is that session's parent |
  | Between them | That session's last child |
  | Below the last item | The end of the top level |

- In Simple an item is one row, so the row's height is divided into quarters.
- Before or after, a line in the accent colour is drawn in that gap (the row above underlined when items are one row). The line starts at the indentation of the level it goes to. As a child, the background of the session to be its parent is lit.
- It does not go as a child of the dragged session itself, of its descendants or of an ended session. No mark shows, and when let go it stays where it was.
- When it is let go, the window sends `Act::SetParent` when the parent changed and `Act::Move` when the place changed. `before` is the sibling right after the place it goes to (that session when it goes before it, the present first child when it goes as the first child), and none when no sibling follows (the end of the daemon's list). Only the order among siblings follows the daemon's list, so this is enough.
- When a drag changes the parent, this window's panes follow the group too ([The list and the layout](panes.md#the-list-and-the-layout)).
- Esc, another press and the window losing the focus call the drag off.
- When it is dragged beyond the sessions that show, the list moves on by one item for every row the pointer moves.
- With a finger, a long press puts up the menu, and dragging without lifting the finger closes the menu and drags the session. Dragging without a long press scrolls. A session dragged with a finger can be dropped in the terminal area too.

### Moving with keys

- `move-session-up`·`move-session-down` (Ctrl+Shift+PageUp·PageDown) move a session one place at a time.
- They move the chosen session while the list has the keys, and otherwise the focused pane's session.
- They move only among running siblings with the same parent. At a group's end they do nothing: keys do not change the parent.

## Marking several

- A marked session shows with `✓` in the status dot's place and a dark background (`PRESSED`). Pressing a session with Shift or Ctrl does not switch to it.
- Shift+press is a range: it marks from the anchor session to the pressed session in the order of the rows drawn and unmarks the rest. The anchor is the session last pressed without a modifier, or the session being shown when there is none. Marking another range leaves the anchor as it is.
- Ctrl+press is one at a time: it marks the pressed session or unmarks it. When none is marked, the anchor session is marked along with it. The pressed session becomes the anchor of the next range.
- On macOS Cmd+press marks one at a time. Ctrl+press there counts as the right button in the sidebar.
- While the list has the keys, Shift+↑↓ (PageUp·PageDown too, and Home·End when there are no words looked for) marks from the session it started on to the session moved to. Shift+↑↓ stop at the ends of the list instead of going round to the other end, which would mark every session between. Pressing them without Shift unmarks.
- Marking a folded row marks the one session of that row.
- The menu of marked sessions has [End all marked], [View in a new window] and [Move to a new window]. The two that open a new window are in [Marked sessions in a new window](#marked-sessions-in-a-new-window).
- [End all marked] removes from the list the marked sessions that have already ended. Ending a marked parent does not end its children: they become top-level sessions.
- Ending from the list (`list-end`, `end-session`) asks once and then ends all the marked sessions.
- A press without a modifier, Esc, the keys going back to the terminal and a change of the words looked for all unmark.
- A session is opened in a new window from its menu and with the list's `list-open-window` (Shift+Enter). When sessions are marked, `list-open-window` opens all of them in one new window, as [View in a new window] does. This is so that the menu and the key do the same.
- A session is opened in a new pane of this window with the menu's [Open beside] and `list-open-beside` (Ctrl+Enter).

### Marked sessions in a new window

- [View in a new window] opens the marked sessions in one new window. Their panes in this window [fold](panes.md#folded-panes) (the setting `panes.fold_viewed`, on by default; off, they stay as they are). This is for seeing sessions that work together, such as an orchestrator and its members, large in another window.
- [Move to a new window] opens them the same way and closes their panes in this window's view shown. There is no hint that they closed. When none of the marked sessions is shown in this window, it is the same as [View in a new window].
- The new window has the marked sessions in [even](panes.md#the-direction-of-even) in the list's order: they are in one line at the same size, and the first session is at the line's start (the left end or the top) and takes the focus. The list's order is the order of the rows drawn, or the order found while there are words looked for.
- The new window is in even whatever the setting `panes.layout` is. This is so that sessions that work together are seen side by side at the same size, and the order marked shows in the layout. The new window's layout mode stays even after that.
- The line's direction is the setting `panes.even_direction`'s. With `auto` it is the longer side of the new window's terminal area.
- The new window opens with the `restore` arguments a hot restart hands a layout on with, and `retile` at their end. This window does not know the new window's size, so the new window lays the line out again at its own size once its panes have opened ([The hot restart's arguments](panes.md#the-hot-restarts-arguments)).
- When one session is left, it is the same as [View in a new window] in a session's menu: a window of one pane, in the layout mode of the setting `panes.layout`.
- Ended sessions are left out. When all marked sessions have ended, the two items are not in the menu.
- A session another window shows is opened too. Both windows then show it ([Sessions](sessions.md)).
- Moving does not change the sessions' parents. The list's tree stays as it is ([Closing a pane](panes.md#closing-a-pane)).
- When every pane of this window shows a marked session, moving closes this window. It is the same as closing the last pane, so the views left go with it ([Open questions](../open-questions.md#closing-the-last-pane-of-the-view-shown)).
- Moving does not close the panes of the views left ([Open questions](../open-questions.md#a-view-left-with-the-pane-of-a-session-another-window-shows)).
- Both items unmark.

## Scrolling

- When there are more sessions than fit, a scrollbar on the list's right side (the side that changes the width) shows the range now in sight. It shows the position only and cannot be dragged (dragging that side changes the width).
- The wheel, two fingers on the trackpad and dragging with a finger move the list one item at a time.
- While the list has the keys, PageUp·PageDown move one screen at a time.
- Pressing a session leaves the list where it is. The session pressed is in sight already.
- When a session chosen with the keys (the list's keys, the keys between sessions such as `next-session`) is out of sight, the list moves just far enough to show it.

## Simple

- The `Simple` button at the top right of the sidebar reduces each session to one row (the status dot, the name, the badges and the time), per window. The dividers go too. The indentation, the guide lines and the mark of the number of descendants stay. It is for many sessions in a small window.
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
- Beside help is [⇄ Remote]. Pressing it brings up [Opening a remote window](window.md#opening-a-remote-window). On a window on another machine it has that host's name in place of `Remote`, so it also shows whose list it is. When it does not fit on the line, it goes on a line above the bottom ones.
- When they do not fit on one line, the clear button goes on a line above help.
- Pressing the clear button removes every ended session from the list without asking.

The session menu:

- A right click opens it. A finger opens it with a long press on the session (a touch device has no right click).
- It has [Rename]; for a running session also [End]·[View in a new window] and (when it is not the focused pane's session) [Open beside]; for an ended session [Remove from list].
- A running session that no pane of this window shows has [Show here]. The focused pane shows that session, and the view does not change ([A view for each tree](panes.md#a-view-for-each-tree)).
- For a session a pane of this window shows, when there are two panes or more, it has [Take out of window]. It closes that pane as `close-pane` does ([Closing a pane](panes.md#closing-a-pane)).
- A session with children has [Fold] or [Unfold].
- [End] chosen from the menu does not ask again, unlike `list-end` (Ctrl+X, Delete). Opening the menu counts as the first press.

## Find

- Find is fuzzy and looks at the name and the title: it matches characters that are apart, ranks first the matches whose characters are together or at the start of a word, and ranks the name before the title.
- Each of the words looked for is matched separately, in any order.
- When there are no words looked for, the list is [the tree](#the-tree). When there are, it is not a tree ([While finding](#while-finding)).
- Tab fills the words looked for with the name of the session that matches best. Esc first deletes the words looked for, then unmarks the marked sessions, and after that gives the keys back to the terminal.
- Making a new session or renaming one with a name that is already taken is not done: the typed name is left and the user is told ([Refused input](window.md)).
