# Panes inside a window

[← Design](../design.md) · [한국어](panes.ko.md)

The terminal area at the right of the sidebar (the rectangle without the topbar and the sidebar) can be split into several panes. This is because many Windows users work without a tiling window manager. Platforms that have a window manager get the same feature and the same keys: there is one code path, and the window tests can verify it.

Placing several windows side by side (layout, size, focus) is the work of each platform's window manager (tiling window managers such as subline, rift-grid and subline-windows). Panes inside a window do not replace it.

- The layout mode is auto by default, and master stack, BSP and even can be chosen. Auto places the panes by what their sessions do: one large pane, the agents in a grid, the rest in a low strip. Master stack has the stack at the master's right or below it. Even puts all the panes in one line at the same size. In any of them, dragging a border changes the sizes freely, and a pane can be dragged and dropped at another place (docking).
- A program in a session can start a session beside its own: [A program starting a session beside it](beside.md).
- `subline-terminal claude` makes the agent teams of Claude Code start their teammates in these panes in place of tmux: [tmux compatibility](tmux.md).

## Words used

- "Cell" means only the place of one character.
- Making the view larger with a pinch is "pinch zoom", and one pane alone filling the whole terminal area is "showing one pane alone".
- Front order is the order of the panes as the tree is walked from the left and the top.
- In master stack the large pane is called the master, and the panes in one line beside it the stack. The stack is one above another at the master's right, or side by side below the master ([Where the stack is](#where-the-stack-is)).
- The tree is in master stack's shape when the root is a split node, has two children, and its first child is a pane.
- When the layout mode is master stack and the tree is in this shape, that pane is the master and the second child (a pane, or a split node of the other direction than the root) the stack.
- In auto the root's first child is the master when it is a pane, with three children or more too, and the other children are the stack. This is because the columns of a grid without a strip run the same way as the root, and so become the root's children.
- BSP and even have no master, whatever the tree's shape.
- In even the root's children are called the line. The line is side by side (`row`) or one above another (`column`) ([The direction of even](#the-direction-of-even)).

## Shape

### Panes and the tree

- One pane has one session.
- A window with a single pane has no header and no border. The only things about splitting are the topbar's split button and the menu's split items and [Open beside].
- The keys that move between panes and change the layout go to the program when there is a single pane ([Keys](#keys)).
- The layout is a tree.
  - A split node has a direction (`row`: side by side, `column`: one above another) and two children or more. Each child has a ratio, and they add up to 1. A leaf is a pane.
  - The tree is always kept in this form. A split node left with one child is replaced by that child. A split node with the same direction as its parent has its children put straight into the parent (the ratios are multiplied). So panes lined up in one line are always the children of one node.
  - A border lies between two neighbouring children of one node. Dragging it changes the ratios of those two only.

### Layout modes

- Each window has one layout mode: auto (the default), master stack, BSP or even.
- The layout modes' names are terms. The screens write master stack, BSP, even and auto in every language.
- The layout mode decides two things: where a new pane goes, and the shape when the panes are laid out again (`retile-panes`). How the panes left share the length when one closes has exceptions in master stack, auto and even too ([Closing](#closing)).
- Dragging to resize, docking, splitting in a given direction and focus do not depend on the layout mode.
- A new window's layout mode is decided by the setting `panes.layout` (`auto`, `master-stack`, `bsp`, `even`). The exception is a window opened by [Marked sessions in a new window](sidebar.md#marked-sessions-in-a-new-window).
- [Layout: master stack], [Layout: BSP], [Layout: even] and [Layout: auto] in the command palette change that window's layout mode.
  - Changing to master stack lays the panes out again in that shape. The stack is where the setting `panes.stack` says.
  - Changing to even lays the panes out again in front order in one line at the same size. [The direction of even](#the-direction-of-even) decides the line's direction.
  - Changing to BSP leaves the tree as it is.
  - Changing to auto lays the panes out again in [the layout of auto](#the-layout-of-auto).

### Where the stack is

In master stack the stack is in one of two places.

```
 At the right (row)         Below (column)

         |  stack                  master
 master  |---------       -------------------------
         |  stack          stack | stack | stack
```

- At the right: the master is the large pane at the left, and the stack is one above another at its right.
- Below: the master takes the whole width at the top, and the stack is side by side below it.
- Where a window's stack is, is the direction of the root: at the right for a `row`, below for a `column`. No value is kept apart from the tree. So a layout handed over or kept comes back with the stack at the same place from the tree alone.
- A window with one pane has no direction of the root. The setting `panes.stack` (`right` by default, `below`) decides the two things of that time: where the stack is when a window is first split, and where it is when the layout mode is changed to master stack.
- A change to the setting leaves the stack of a split window where it is.
- `transpose-panes` turns that window's layout the other way. Every split node's direction changes (a `row` to a `column`, a `column` to a `row`), and the ratios and front order stay as they are.
  - In master stack's shape, the stack at the right goes below, and the stack below goes to the right. The master is still the master.
  - It does not depend on the layout mode or on the tree's shape. It is done in BSP too, and to a tree that is not in master stack's shape.
- When docking changes the direction of the root (a `row` root dropped on along the top or the bottom side of the area, a `column` root along the left or the right side), the place of the stack follows that direction.

### The direction of even

Even puts all the panes of the window in one line at the same size. The line has two directions.

```
 Side by side (row)         One above another (column)

                                  a
   a  |  b  |  c           ---------------
                                  b
                           ---------------
                                  c
```

- The setting `panes.even_direction` decides the line's direction: `auto` (the default), `row` (side by side), `column` (one above another).
- `auto` follows the longer side of the terminal area. When the width is not less than the height it is `row`, and otherwise `column`.
  - It compares pixels. A cell is taller than it is wide, so comparing cells would count a tall area as wide.
- The setting is looked at four times: when a pane is added to a window of one pane, when the layout mode is changed to even, at `retile-panes`, and, with `auto`, when the terminal area's size changes ([The line turning with the size](#the-line-turning-with-the-size)).
- The line's direction in a split window is the direction of the root. No value is kept apart from the tree (as with where the stack is). So the layouts handed on or kept gain no value for the line's direction.
- In a window set to `row` or `column`, the line of a split window stays as it is when the window's size changes. `retile-panes` fits the line to the window's new shape.
- `transpose-panes` turns the line the other way. A pane added after it goes at the end of the line as turned.
- When docking changes the direction of the root, the line's direction follows it.

#### The line turning with the size

The line of `auto` changes its direction with the terminal area's size. A tiling window manager may first draw a window wide and then move it to a tall tile. Were the line to keep its first direction, the panes side by side would grow narrow, and in the end only the focused pane would show ([Narrow windows](#narrow-windows)).

- When the terminal area's size changes and the side the line does not run along is longer by more than 10%, the line turns to the other direction.
  - A line side by side becomes one above another when the height is more than 1.1 times the width. A line one above another becomes one side by side when the width is more than 1.1 times the height. It compares pixels.
  - Between the two the line stays. The margin keeps the line from turning back and forth while a window near square is dragged to another size.
- It is decided at every size the window reports. No timer waits for the end. With the margin, the line turns at most once while the window is dragged, and at the size it ends at it follows that size's longer side.
- Turning keeps the panes' front order and their shares (as `transpose-panes` does). A border dragged by hand stays where it was in proportion.
- Only a tree that is a line turns: the root is a split whose children are all panes. With one pane there is no line to turn.
  - A tree whose shape the user changed by docking or a directed split is left alone. `retile-panes` makes it a line again.
- A line set to `row` or `column` does not turn.
- When the line turned would not fit the area (a pane would be smaller than [the minimum size](#minimum-size)), it does not turn.
- It is looked at only when the area's size changes. Besides the window's size, folding or unfolding the sidebar and the font size change the area's size.
  - A line that `transpose-panes` set against the area's longer side stays until the area's size next changes. To keep a direction always, use `row` or `column`.
  - When a [view](#a-view-for-each-tree) is restored, or a window restores its layout after a hot restart, the line follows the area's size then.

### The layout of auto

Auto places a window's panes by what their sessions do. In a window with several agents, this keeps the session the user talks to large, shows the agents at a size that can be read, and gives little room to what is only watched.

```
         |   agent    |   agent
         |------------|-----------
  main   |   agent    |   agent
         |------------------------
         |    rest    |    rest
```

| Role | The pane | Place |
| --- | --- | --- |
| Main | [The main pane](#the-main-pane) | At the left, the full height |
| Agent | Its session told a status, or runs a program known as an agent (`claude`, `codex` and the like) | The grid at the right |
| Rest | Any other (a dev server, a log, a shell) | Side by side in the strip under the grid, about 20% of the height |

- With no agent besides the main pane, the rest go in the grid and there is no strip.
- The grid is columns side by side, with the panes one above another inside each. It is not divided into rows because of [folded panes](#folded-panes). Of panes one above another a folded one leaves its header only, but of panes side by side it leaves an empty place 16 columns wide.
- The panes fill the columns from the left in front order. When they do not divide evenly, the later columns have one more.
- The settings `panes.master` and `panes.stack` do not shape this layout.
- The main pane is the first child, as in master stack's shape, so it is the master. `fold-panes` and `promote-pane` work as they do there.
- When the terminal area is taller than it is wide in pixels, the shape is turned the other way: the main pane takes the whole width at the top, and the others are below it.
- Arranging folds and opens no pane. A folded pane counts at the size of its header.
- The focus does not move. Arranging a window that is arranged already changes nothing, unless it was [narrow](#narrow-windows). With one pane there is nothing to do.

#### The sizes and the number of columns

With several panes, each is to be readable for its purpose. The main pane is read closely and typed into, an agent is glanced at and sometimes talked to, and of the strip only the last few lines are looked at. So each role has its own goal.

| Role | Goal |
| --- | --- |
| Main | 80 columns × 24 rows |
| A pane of the grid | 40 columns × 18 rows |
| A pane of the strip | [The minimum size](#minimum-size) |

The main pane's width:

- It is 1.25 to each column's 1.
- When that is less than 80 columns, it is widened towards 80 as far as leaves each column of the grid 36. The main pane is typed into, so its 80 columns come first, and in a pane that is glanced at narrow text wraps but stays on the screen.
- When the main pane is at the top, its height is decided in the same way: 1.25 to each row of the grid's 1, raised towards 24 rows as far as leaves each row of the grid 12.

The number of columns:

- The candidates are from one column to a column for each pane. Those that keep every open pane at the minimum size are left.
- For each open pane outside the strip, its columns and its rows are taken as parts of its goal, and the lesser is used (1 when over 1). The smallest pane's value is the candidate's score, and the highest score is chosen.
- Of equal scores, a grid without gaps is chosen: one with as many panes in every column, in two rows or more and two columns or more (two panes one above another, or one alone, count too). Of those, the one whose smallest open pane outside the strip is nearest to 80 columns × 24 rows, and then the one with fewer columns. Going by 80 × 24 keeps a tall window from stacking its agents low and wide.
- When no candidate with a strip is left, it is chosen from those that put the rest in the grid too.

For example, at 237 columns × 55 rows with a strip, four agents are in two columns (the main pane has 90 columns, an agent 72 × 20), and eight in four columns (the main pane has 80 columns, an agent 38 × 20).

#### The main pane

| When it arranges | The main pane |
| --- | --- |
| Asked to (`arrange-panes`, `layout --arrange`, changing the layout mode to auto) | The pane whose session is the ancestor of the most other panes' sessions. With no such session, in any layout mode, the root's first child when that is a pane (the master, where there is one), and else the focused pane |
| [By itself](#arranging-by-itself) | The master. With none, the pane whose session is the ancestor of the most other panes' sessions, and with no such session the first pane in front order |

- Arranging by itself leaves the master where it is. This is so that a pane the user put there with `promote-pane` or docking is not pushed out each time another pane opens or closes.
- A pane opened in the main pane's place (at its left in a wide window, above it in a tall one) becomes the main pane, as one docked there does.
- With no master (as when the main pane is split above in a wide window), the sessions' parents are looked at before front order. By front order alone a pane opened elsewhere than in the main pane's place would become the main one, and the main one would go into the grid or the strip.

#### Arranging by itself

With the setting `panes.auto_arrange` on (the default), a window in auto arranges its panes by itself:

- When a pane opens in the place the layout mode gives it, and when a pane closes.
- When a pane becomes an agent. Which program a session runs is known a little after it starts.
  - A pane that became an agent is one until it shows another session. It does not move when its program ends or its session is renamed.

It does not arrange them:

- When the place was chosen: a split in a given direction, `--side`, docking. It is a place that was chosen. The pane stays there until the panes are next arranged by themselves: when a pane opens in the place the layout mode gives it, a pane closes, or a pane (that one too) becomes an agent.
- When the window's size changes.

When it is off, a new pane goes [where master stack puts it](#where-a-new-pane-goes), and the panes are arranged only when asked.

### Where a new pane goes

- In master stack a new pane goes at the end of the stack (the bottom of a stack at the right, the right end of a stack below), and the children of the stack node share its length evenly.
  - When the root is a split node (whether it is in master stack's shape or docking gave it three children or more), the pane is added to its last child. If that is a pane, that pane and the new pane are joined in a split node of the other direction than the root, and if it is a split node, the pane is added at its end.
  - When there is one pane, that pane and the new pane are joined in the direction of `panes.stack` (`right` is a `row`, `below` a `column`), and the first pane gets the master's ratio.
  - The master's ratio is the setting `panes.master` (default 0.667, 0.2–0.8). It is a ratio of the width when the stack is at the right, and of the height when it is below.
- In auto a new pane goes where it does in master stack. When the window then [arranges its panes by itself](#arranging-by-itself), it goes to its place there.
- In BSP a new pane goes where the focused pane is split in half along its longer side. When the pane has more than twice as many columns as rows the new pane goes to the right, and otherwise below.
- In even a new pane goes at the end of the line (the right end of a line side by side, the bottom of a line one above another), and the root's children share its length evenly.
  - When the root is a split node (a line, or no longer a line after docking or splitting in a given direction), the pane is added at its end. A split node among the root's children takes one share, and the ratios inside it stay as they are.
  - When there is one pane, that pane and the new pane are joined in [the direction of even](#the-direction-of-even).
- Splitting in a given direction halves one pane in that direction (right, left, below, above) whatever the layout mode, and puts the new pane on that side. The new pane's share is half.
  - The keys (`split-right`, `split-left`, `split-down`, `split-up`) split the focused pane in their direction.
  - `--side` of [starting beside](beside.md#place) takes all four directions, and `--size` sets the new pane's share.

### Closing

- The leaf is taken out, and the remaining siblings share its ratio in proportion to their own.
- There are two exceptions.
  - In master stack and auto, when the master is closed, the first pane of the stack goes to the master's place and takes over the master's ratio unchanged.
  - In even the remaining siblings share the length evenly. Closing a pane of the line leaves all the other panes at the same size.

### Borders and padding

- Each pane has the same padding on all four sides (`window.padding`). It defaults to zero.
- A border is drawn as a 1 pixel line midway between the paddings of two neighbouring panes (the theme's foreground, faint).
- The ratios of a split node are added up from the front to work out where each child's end must be. Each child gets the largest size whose inside, without the padding and the header, is a whole number of cells, with its end not past that place. So moving one border leaves the other borders where they are.
- The pixels left over go to the last child.
- Inside the padding, the last column and row continue their background colours across any remaining fraction of a cell on the right and below. The bottom-right cell fills the corner. Text, the cursor, selection, search highlights and pointer targets keep their cell sizes.
- A ratio is a real number in memory and is saved in thousandths. When the thousandths do not add up to 1000 they are scaled in proportion when read.

### Headers

- In a window with two panes or more each pane has a header at its top. Classic uses the height of one terminal row. The other styles set their own header height. With one pane there is no header.
- Like a row of the [sidebar](sidebar.md) it shows the status symbol (`▸` busy, `?` waiting, `✓` done, `✕` error), the session's name, and the note or the title.
- At its right end is the close button (`close-pane`).
- The notification badge is here.
- The focused pane's header is drawn more strongly.
- A press on it gives the pane the focus (it does not go to the program).
- Dragging it is docking ([Size and place](#size-and-place)). A long press with a finger starts docking.
- Pressing it twice shows that pane alone.
- No menu opens over a header.
- Only whole rows below the header count towards the PTY's height.
- The line down the middle of the sidebar's last cell fits inside the left pane's padding. If the padding is too narrow, the sidebar takes the extra pixels the line needs. The first column of text takes pointer presses across its full width.

### Minimum size

- A pane does not get smaller than 20 cells × 5 rows, not counting the header.
- A split, an added pane, a drop, `retile-panes`, `arrange-panes`, `equalize-panes`, `transpose-panes` or a change to master stack, even or auto that would make some pane smaller than that is not done. The window's context line shows the reason instead.
- A pane already smaller than that because the window shrank does not stop what is done elsewhere, as long as it does not get smaller.
- Dragging a border and the arrow keys of `resize-panes` make a pane as small as shows its header (16 columns × 2 rows), and dragging it further [folds](#folded-panes) the pane. The size is set by hand, so it may be smaller than a pane opens at.
- When a new pane cannot be added for lack of room (as when the stack of master stack or the line of even overflows), the pane is not added and the window's context line says so.
  - If a new session was to be opened, it shows "No room: not opened" and no session is made.
  - If an existing session was to be opened beside, it shows "No room: not opened. The session is in the list".
  - Folding the stack's older panes down to their one-row headers to make room is not done ([Open questions](../open-questions.md)).

### Narrow windows

When the window gets narrow, it is reduced in this order.

- First the sidebar collapses by itself. The threshold is the list's width plus the minimum width the terminal area must have. That minimum width is 40 cells with one pane, and with two or more the tree's minimum width (the width that gives each pane its minimum size and padding). The rules of collapsing are in [Sidebar](sidebar.md).
- If that is still not enough (the terminal area is smaller than the tree's minimum width or height), only the focused pane shows its screen, under the headers of all the panes as [titles](#titles-in-a-small-window). When the setting `panes.small` is `alone`, or there is no room for the titles either, there are none: it looks the same as showing one pane alone, and the topbar marks it. The PTYs of the hidden panes stay as they are.
- When the window gets wide again this is undone. The same applies when the text size is raised. The ratios do not change.
- While only the focused pane shows because the window is narrow, the focus keys and the order keys change the pane that shows.
- During that time splitting, moving (`move-pane-*`, `promote-pane`), starting beside, dropping from the list, `zoom-pane`, `resize-panes`, `equalize-panes`, `retile-panes`, `arrange-panes`, `transpose-panes` and changing the layout mode show the reason on the window's context line and are not done.
- `retile-panes` in even is an exception. It is done when the line laid out again along the terminal area now fits the area. Showing again, in one line that fits the area, the panes of a window grown narrow is what `retile-panes` does in even ([The direction of even](#the-direction-of-even)).
  - The line of `auto` [turns with the size](#the-line-turning-with-the-size), so this exception is used for layouts that do not turn: a tree whose shape the user changed (whatever the setting), and a line that did not turn because the area is near square, inside the 10% margin.
  - It is not used for a line set to `row` or `column` itself. The line laid out again runs the same way, so it does not fit the area either.
- Arranging in [the layout of auto](#the-layout-of-auto) when asked to (`arrange-panes`, `layout --arrange`, `retile-panes` in auto, changing to auto) is an exception too. It is done when the panes as arranged fit the area, and otherwise the reason is shown and it is not done. This is because a layout with another number of columns may fit a narrow window.

#### Titles in a small window

This is so that the status of the other panes is seen, and each is one press away, in a small window too.

- A title is a pane's header. They are stacked at the top of the terminal area, a row each, in front order. The rest is all the focused pane's.
- When the titles would take more than a quarter of the area's height, they go into as many columns as keep them to it. A column is no narrower than 16 columns of text.
- Pressing a title gives its pane the focus, and it shows. The titles stay where they are as the focus moves. Pressing one twice does not show the pane alone, and dragging one does not move the pane.
- While `zoom-pane` shows one pane alone there are no titles.
- Once there is room for every pane, they show as the tree has them. [Folded panes](#folded-panes) take the room of their headers only, so folding panes can do that too.

### The mark of focus

- A pane that is not focused is dimmed (`panes.dim`, 0–1, default 0.3, 0 turns it off).
- That pane's cursor is a hollow box (the same as the terminal's cursor while the list has the keys).
- The focused pane is not dimmed even while the sidebar has the keys.
- The topbar and the window's title show the session of the focused pane.
- The sidebar marks every session shown in this window, and marks the session of the focused pane most strongly.
- The topbar's buttons (find, command history) act on the focused pane. The topbar has a split button (`split`), and with two panes or more buttons for folding (`fold-panes`) and resizing them (`resize-panes`) ([The topbar](window.md#the-topbar)).

### The hint at the first split

- The first time there are two panes, the window's context line gives a hint once, for 10 seconds: that the keys a split window takes from the program (the arrow keys of focus, `next-pane` and `previous-pane`, `promote-pane`, `resize-panes`, `zoom-pane`; by default `^⇧←→↑↓ ] [ M S ⏎`) are the panes' keys in a split window, and that `[keys]` changes them.
- The keys are shown as they are bound at that moment. If none of them is bound, there is no hint.
- Whether it has been shown is kept in the state file beside the settings file (`state.toml`).

### Showing one pane alone

`zoom-pane` turns it on and off.

- The focused pane takes the whole terminal area, without a header. The tree stays as it is and only the drawing changes.
- That pane changes its PTY to the new size, and the PTYs of the hidden panes stay as they are.
- The topbar marks that it is on.
- It is turned off when a new pane opens while one pane shows alone (a split, open beside), when the focus goes to another pane, or when a program starts a session beside.
- Closing the pane that shows turns it off too. The remaining panes are given their sizes once, and the pane being closed is not.
- When a hidden pane is closed (its session was removed elsewhere) it stays on. When one pane is left it is turned off.
- `resize-panes` turns it off when it starts.
- What changes the layout (`move-pane-*`, `promote-pane`, `equalize-panes`, `retile-panes`, `arrange-panes`, `transpose-panes`, changing the layout mode) turns it off after the change. When the change cannot be made (the minimum size, not in master stack's shape), showing one pane alone stays on and the window's context line shows the reason. No action is refused because one pane shows alone.

### Folded panes

A folded pane shows its header row only. This is for having many agents open and watching the status in their headers, and opening the one that is needed.

- A folded pane shows when it gets the focus, and folds again when the focus goes to another pane. Pressing its header, choosing it in the list and the keys that move the focus all do this.
- The session of a folded pane is not sent `Resize`. Its PTY keeps the size from before, and its program does not draw again while it is folded.
- Of panes one above another, a folded one takes its header's height; of panes side by side, 16 columns of width. The open panes share the rest by their ratios. When the whole stack is folded, the master takes the room left.
- The ratios stay. Opened again, a pane has the size it had.
- A press on the empty room below folded panes goes to no program.
- One pane at least is open. When all that are left would fold, the master (the focused pane when there is none) stays open. The same goes when every open pane is closed.
- When one pane is left, it is not folded any more.

Ways to fold and open:

- `fold-pane` folds the focused pane and gives the focus to the open pane that had it last. Used on a folded pane that shows because it has the focus, it keeps that pane open. [Fold pane] and [Keep open] in the menu do the same.
- `fold-panes` folds every pane but the main one (the master, or the focused pane when there is none). When they are folded already, it opens them all.
- With two panes or more, the `fold-panes` button is at the left end of the buttons at the topbar's right. While they are all folded it is lit and shows the icon that opens them.
- Dragging a border past the smallest size folds the pane made small, and dragging a folded pane's border back opens it. When the focused pane folds, the focus goes to another open pane.
- Opening sessions from the list with [View in a new window](sidebar.md#marked-sessions-in-a-new-window) folds their panes in this window (`panes.fold_viewed`, on by default).

### Viewing the other panes in a new window

`view-panes` folds every pane but the main one and opens the sessions of those folded in one new window. This is for working with the main session in one window and seeing the others large in another.

- The new window is in even, as for [Marked sessions in a new window](sidebar.md#marked-sessions-in-a-new-window). The panes fold whatever `panes.fold_viewed` is.
- Panes opened in this window after that fold too. Opening them all with `view-panes` or `fold-panes` stops it, and so does one pane being left.
- The new window follows the [tree](sidebar.md#the-tree) of the main session.
  - When another window comes to show a session of that tree, the new window opens it as a pane too. The focus does not move.
  - When a session leaves the tree (closing its pane in another window clears its parent, or it is taken off the list), its pane closes. With the last pane, the window closes.
  - A session whose pane was closed in the new window is not opened again.
  - It opens it though there is no room. The new window then shows [the focused pane and the titles](#titles-in-a-small-window).
  - It does this only while the view shown is of that tree. It stops when the main session is gone from the list.
- The two windows do not know of each other. The new one reads the daemon's list of sessions only, so nothing is added to the protocol.

## Size and place

### Dragging a border

- Any border can be dragged.
- A border can be grabbed within 4 logical pixels on either side with the mouse, and 12 with a finger.
- Over it, and while it is dragged, the resize pointer is shown. The same goes for the sidebar's right side.
  - The core tells the shape with `Effect::Pointer` and the window changes it.
  - The Linux window changes it with wp_cursor_shape_v1, and leaves it alone when the compositor does not have that.
- A border that lies level (one between panes one above another, and the one between the master and a stack below it) has a header right below it, so it is grabbed above the line. The border below a folded pane is grabbed on the lowest 4 logical pixels of its header.
- During the drag the panes are only drawn at their new sizes, and `Resize` is sent when the border is let go.
- Pressing it twice makes that node's ratios even. When there is a master and the border is the root's, the master's ratio becomes `panes.master`.

### Changing size and place with keys

`resize-panes` starts it.

The keys during it have names in `[keys]` ([The keys of each screen](keys.md#the-keys-of-each-screen)).

| Name | Default key | What it does |
| --- | --- | --- |
| `resize-left`, `-right`, `-up`, `-down` | ←→↑↓ | → and ← move the focused pane's right border (the left border when there is none), ↑ and ↓ its bottom border (the top border when there is none), in that direction, by 4 cells or 2 rows at a time. A border beside a folded pane moves as far as opens it |
| `resize-move-left`, `-right`, `-up`, `-down` | Ctrl+←→↑↓ | `move-pane-*` |
| `resize-promote` | M | `promote-pane` |
| `resize-equalize` | S, = | `equalize-panes` |

- S is the letter of the key that starts it (Ctrl+Shift+S), so that key and then S make the panes even, and the arrow keys then adjust them.
- One of these keys pressed with Shift added is the same as pressed without Shift, unless a key with that Shift is bound of its own. A key that moves a border then moves it four times as far. So S pressed with the Shift of Ctrl+Shift+S still held makes the panes even too.
- Esc and Enter end it. Any other key ends it and does not go to the program (nor does that key's release).
- Text the input method composes or commits ends it too and is dropped. Text being composed when it starts is first committed to that pane.
- It also ends when the keys go elsewhere: when the focus goes to another pane, when the window loses the focus, when the sidebar, the command palette or the settings page takes the keys, when dragging a border or docking starts.
- The pane's context line shows the keys.
- `Resize` is sent 100ms after the last key. A `Resize` that was waiting when it ends is sent at once.

### Making even and laying out again

- `equalize-panes`: makes the children's ratios even in every node. When there is a master, the master's ratio at the root is `panes.master`.
  - It does the same in auto: the master gets `panes.master`, and the grid and the strip become the same size. The next arrangement puts the layout of auto back.
- `retile-panes`: lays the panes out again in the layout mode's shape. In master stack the first pane in front order is the master, and the rest are the stack in that order. The stack stays where it is (it follows the direction of the root). In even all the panes go in front order in one line at the same size. The line's direction is the setting's (with `auto`, the longer side of the terminal area at that time, [The direction of even](#the-direction-of-even)). In BSP it is the same as `equalize-panes`, and in auto as `arrange-panes`.
- `arrange-panes`: arranges the panes once in [the layout of auto](#the-layout-of-auto). It works in any layout mode and leaves the mode as it is.
- `transpose-panes`: turns the layout the other way ([Where the stack is](#where-the-stack-is)).

### docking

Dragging a pane by its header moves it.

- With the mouse it starts once the pointer has moved 4 logical pixels, with a finger after a long press on the header.
- During the drag, the place of the drop is shown as a translucent rectangle.
- The place of the drop is decided by the rectangles on the screen at that moment. The result of a drop is the tree with the dragged pane taken out and put in there (in the centre, the tree with the two panes swapped). The minimum size is checked on that result, and a place that would break it is not shown.
- Over an edge of the terminal area (the inner 12 logical pixels, 24 for a finger): the pane is dropped along the whole of that side of the area and gets 1/3 of the terminal area. This band takes precedence over a pane's edge.
- Over another pane: the pane's diagonals divide it into four triangles, and the triangle the pointer is in chooses the side.
  - When the pointer is in the centre (within the middle 1/2 of the width and the height), the two panes change places.
  - Towards a side, that pane is split in half with the dragged pane on that side.
- Letting go over the dragged pane itself, or where the tree's shape would not change, does nothing.
- Letting go anywhere else (the sidebar, the topbar, outside the window) or pressing Esc gives it up.
- Moving a pane leaves its session, connection and focus as they are. Only the panes whose size changed send `Resize`.

### Dropping from the list

Dragging a session of the [sidebar](sidebar.md#dragging) into the terminal area drops it on the panes.

- Where it goes is decided by the same rules as docking and shown by the same translucent rectangle. Dropped on the band along an edge of the terminal area, it gets 1/3 of the whole of that side; over a pane, it halves that pane on the side of the triangle the pointer is in. It can be dropped when there is one pane too.
- Dropped in the centre of a pane (within the middle 1/2 of its width and height), that pane shows the session dragged. The session that pane showed stays in the list.
- A place where the result would make a pane smaller than the minimum size is not shown.
- The pane of the session dropped takes the focus, as with [Open beside](#splitting-and-opening-beside).
- When this window already shows the session, its pane is docked. Neither the session nor its parent changes.
- The [parent](sidebar.md#the-parent) of the session dropped follows the rule of Open beside, from the pane it is dropped on: that pane's session, or the topmost of its ancestors that this window shows. Dropped on the band along an edge, it goes from the focused pane. When that would make a cycle, the parent is not changed.
  - Putting a session beside a pane puts it in that pane's group. So after the drop the list shows it in that group too.
- Let go outside the terminal area, it is a drag within the list: over the sidebar it moves to that place in the list, and elsewhere (the topbar, outside the window) it is given up. Esc gives it up too.
- While the window is narrow and only the focused pane shows, it is not dropped and the window's context line shows why.

### Moving with keys

- `move-pane-left`, `-right`, `-up`, `-down`: the pane changes places with the pane in that direction (chosen by the same rule as moving the focus). When there is no pane in that direction, nothing is done.
- Dropping along a whole side of the area is done by docking only.
- `promote-pane`: when there is a master, the focused pane and the master change places. When the focused pane is the master, it changes places with the first pane of the stack.
- When the tree is not in master stack's shape, the window's context line shows "Not in master stack's shape (retile-panes)" and it is not done.

## Panes and sessions

### Splitting and opening beside

- Splitting opens a new session in the folder of the focused pane's session. The new pane gets the focus.
- When a pane is closed, the remaining pane that had the focus most recently gets the focus.
- There are three ways to open an existing session beside: [Open beside] in the sidebar's session menu (right click, long press), Ctrl+Enter while the list has the keys (`list-open-beside`), the command palette.
- These also go where a new pane goes, as `split` does, and the new pane gets the focus.
- If the session is already shown in this window, only the focus moves to that pane.
- The [parent](sidebar.md#the-parent) of a session opened in a new pane is the focused pane's session. When an ancestor of that session is shown in this window, it is the topmost ancestor this window shows.
  - The focused pane's session is the calling session, so it is the same as `run --beside`.
  - This keeps one window's panes one group. Following the focused session alone, a session opened while a child's pane has the focus would become that child's child, and chains would form by which pane had the focus.
- A new session made by a split takes its parent by this rule too: the split pane's session, or the topmost of its ancestors that this window shows. This makes one view's panes one tree ([A view for each tree](#a-view-for-each-tree)).

### In one window a session has one pane

- Inside one window a session shows in one pane only. If two panes showed the same session, the PTY size would change back and forth, following the pane used last.
- Different windows can show the same session ([Sessions](sessions.md)).
- Choosing a session shown in another pane of this window, in the sidebar, with Ctrl+1–9 or with `next-waiting`, moves the focus to that pane.
- The command palette does not list the sessions shown in this window.
- Choosing the most recent session (`start = recent`) and choosing the session to go to after an exit leave out the sessions shown in this window.
- The list's `list-end-others` (ending all but this window's) keeps every session shown in a pane of this window.

### What the focused pane takes

- A row of the sidebar is a session. Pressing it goes to that session ([A view for each tree](#a-view-for-each-tree)).
- The actions done "here" are taken by the focused pane: [Show here] in the session menu, renaming, ending the session.
- `last-session` is remembered per window: the session that had the focus before the current one.
- The preview (↑↓ in the list) is shown in the focused pane. A session shown in a pane of this window is not previewed, and when it is another pane's, an outline is drawn round that pane.

### A view for each tree

The window remembers one view for each [tree](sidebar.md#the-tree). A view is panes and their layout. One view is shown, and the others are views left.

- The sessions of one tree are one piece of work (an orchestrator and its members, a server and its tests). This keeps those sessions on one screen, and brings the layout back after going to other work.
- A view belongs to the trees of the sessions its panes show. A tree is named by its top session. Nothing else keys a view, so when a parent changes, the tree the view belongs to changes with it.

Going to a session:

- Pressing a session in the list and Enter, a session in the command palette, `next-session`·`previous-session`, `session-1`–`session-9`, `next-waiting` and `last-session` go to a session by this rule.

  | The session to go to | What is done |
  | --- | --- |
  | A pane of the view shown shows it | The focus moves to that pane |
  | It is in the same tree as the session of a pane of the view shown, and another window shows it | That window is brought to the front, and the focus moves to that session's pane there. When it cannot be brought, the session opens in a new pane of this window |
  | It is in the same tree as the session of a pane of the view shown | It opens in a new pane of the view shown. The place is [where a new pane goes](#where-a-new-pane-goes), and the new pane takes the focus. When there is not enough room it is not opened, and the window's context line shows why |
  | Another tree, which has a view left | The window switches to that view, and the focus moves to that session's pane. When that view has no pane of that session, it is done as in the two rows above |
  | Another tree, with no view left | The window switches to a new view of one pane showing that session alone. Its layout mode is the setting `panes.layout`'s |

- Whether another window shows a session is known from the list's `attached`. An outer terminal attached with `attach --here` counts as another window too.
- Another window is brought to the front only on macOS, where the windows are one process. When that window is not this process's (`attach --here`, another process's window), it could not be brought. Linux and Windows do not bring it ([Open questions](../open-questions.md#bringing-another-processs-window-to-the-front)).
- When a tree has several views left (a parent's change makes this), it goes to the one left most recently ([Open questions](../open-questions.md#several-views-left-of-one-tree)).
- `next-session`·`previous-session` count from the current session. At a session that could not be opened for want of room they do not get past it ([Open questions](../open-questions.md#next-session-stopping-at-a-session-not-opened)).
- `new-session` (Ctrl+Shift+T), the list's new session button and `list-new` switch to a new view of a new session alone.
- [Show here] in the session menu makes the focused pane show that session, without changing the view.
- Splitting, opening beside, dropping from the list and a program starting a session beside add a pane to the view shown and do not change the view.

Views left:

- When a view is left, its panes detach from their sessions (`Detach`) and only the layout is kept: the layout mode, the tree, the ratios, the sessions' names, the focus, showing one pane alone and the folded panes. The format is `SavedLayout`, as for a closed window's layout, and the names of the folded panes.
- Coming back to a view opens a connection for each pane, which attaches to its session again.
- The views left are each window's, in memory only. When the window closes it hands the daemon the view shown alone ([Restoring a closed window's layout](#restoring-a-closed-windows-layout)). A window's hot restart hands over the views left too ([The hot restart's arguments](#the-hot-restarts-arguments)).
- Closing the last pane of the view shown closes the window, and the views left go with it ([Open questions](../open-questions.md#closing-the-last-pane-of-the-view-shown)).

Views left and changes to the sessions:

- A session renamed has its new name in the views left too.
- The pane of a session taken off the list is taken out of the views left. The rule is `SavedLayout::retain`, as for a closed window's layout, and a view with no pane left is dropped.
- The pane of a session that ended but is not taken off stays.
- When a parent changes (dragging in the list, closing a pane, `--parent`, another window), the panes of the views left stay as they are. Only the tree the view belongs to changes. The rules of [The list and the layout](#the-list-and-the-layout) apply to the view shown alone.
- The pane of a session another window shows stays in a view left too, and attaches again on coming back. Both windows show the session ([Open questions](../open-questions.md#a-view-left-with-the-pane-of-a-session-another-window-shows)).

### Closing a pane

- Closing a pane detaches from its session (the session lives on). It means the same as closing a window.
- When a pane is closed with `close-pane` or the header's close button, the window's context line shows "The session stays in the list. KEY ends it" for 4 seconds (KEY is the key bound to `end-session`). When no key is bound it shows the first sentence only. This is for users used to Windows Terminal, where closing a pane ends the shell too.
- When a pane is closed by `pane-to-window`, [Move to a new window] of the marked sessions ([Marked sessions in a new window](sidebar.md#marked-sessions-in-a-new-window)) or a session ending there is no such hint.
- Closing the last pane closes the window.
- When a pane is closed by `close-pane`, the header's close button, or [Take out of window] in the sidebar's session menu, and the parent of its session is shown in this window, the parent is cleared (`Act::SetParent(None)`). The session becomes a top-level session and goes on running.
  - That pane was the group's place in this window. In another window a session is only shown, so closing it in a window that does not show the parent does not change the group.
  - Closing the window, a session ending and the panes left out when a layout is restored do not change the parent.
  - `pane-to-window` and [Move to a new window] do not change the parent either. Moving a session to another window is seeing its group elsewhere, not leaving the group.

### A pane whose session ended

- A session leaves the window as soon as it ends, even when the daemon keeps its [result](sessions.md#a-session-that-ended-by-itself) for the CLI.
- When a session ends or leaves the list, its pane follows these rules.
  - With several panes, that pane is closed.
  - With a single pane, it shows the session nearest to that session in the list: the next session below, or when there is none the session just above (among those that are running and that no window shows).
  - If every running session is shown elsewhere, the same order applies to those sessions. A new session opens only when none is running.
  - Only when the session cleared away is not in the list does the pane go to the most recently used session.
- A single pane waits for the exit notice and the updated list. The two connections may deliver them in either order.

### The list and the layout

When a drag in the list changes the parent of session X ([Dragging](sidebar.md#dragging)), this window's panes follow the group.

| X's pane in this window | New parent | Old parent | Pane |
| --- | --- | --- | --- |
| None | Shown in this window | | X opens from the new parent's pane, where the layout mode puts a new pane. The focus does not move |
| There | Not shown in this window (top level too) | Shown in this window | X's pane closes (with no hint) |
| Otherwise | | | As it is |

- A drag puts the list in order, and does not choose a session to type in, so the focus does not move.
- The old parent's pane is there, so closing X's pane does not close the window.
- When there is no room to open it, the context line says why. The parent stays changed.
- Other windows' panes stay as they are. In another window a session is only shown.

### Restoring a closed window's layout

The layout belongs to the window, and when the window is closed it is kept with the daemon. Opening a window again restores it.

Keeping:

- When a window with two panes or more is closed, its layout is kept with the daemon. A window is closed by its close button and by `close-window`. A window with one pane keeps nothing.
- The layout holds the layout mode, the tree, the ratios, the sessions' names, the focus and showing one pane alone. It does not hold the folded panes, so every pane of a restored window is open.
- The unit kept is a batch: the windows closed together. Closing one window gives one layout.
- Cmd+Q on macOS closes every window of the app, and a window with one pane goes in as a layout too. The batch is in the order the windows were opened.
- A window that is killed (ended by force) cannot keep its layout.
- The environment variable `SUBLINE_TERMINAL_REOPEN` on macOS is used for a hot restart only. Cmd+Q goes through the daemon's batches.

What the daemon keeps:

- The daemon keeps up to 8 batches, the most recent first.
- It keeps them in memory only and hands them over in a hot restart. They are gone after a reboot or when the daemon ends ([Sessions](sessions.md)).
- When a session's name changes, the name in the layouts is changed too, and the panes of a session removed from the list are taken out. The panes of sessions that are already gone when the layouts are kept are taken out too.
- The panes of a session that ended but was not removed stay (as in a hot restart).
- A layout with no pane left and an empty batch are dropped.

Taking:

- A window opened without arguments, when the setting `start` is `recent` (the default), takes the most recent batch from the daemon (the daemon no longer has it) and restores it. The values of `start` are in [Sessions](sessions.md).
- The window that took it restores the first layout of the batch, and opens a new window with the `restore` argument for each of the other layouts (the only batches with several layouts are those kept by Cmd+Q on macOS).
- When all that was kept has been taken, the window shows the most recently used session that no window shows, and opens a new session when there is none. So each time a window is opened, the windows that were closed come back one at a time, the most recent first.
- The window that takes sends `Subscribe` and then `TakeLayouts` on the window's connection, so that it gets the list of sessions first.
- Windows opened with `new`, `attach`, `run`, `last` or `restore` and windows with `start = "new"` take nothing. `last` shows the most recently used session that no window shows, and opens a new session when there is none. A window that showed no session at a hot restart comes up again with `last`.
- When the connection to the daemon is lost before the answer comes, `TakeLayouts` is sent again after attaching again.
- An accepted limit: when the window closes after `TakeLayouts` is sent and before the answer comes, that batch is lost.

Taking panes out when restoring:

- When a layout taken from the daemon is restored, the panes of sessions that are not in the list and of sessions another client is attached to (those that show in another window) are taken out.
- When one layout has two panes of the same session, the later one is taken out.
- When a pane's connection cannot be opened, that pane is closed and the window's context line shows the reason.
- Taking a pane out is the same as closing that pane with `close-pane` ([Closing](#closing)). But a restored window has no record of focus, so when the focused pane is taken out, the pane nearest in front order gets the focus. When the pane that showed alone is taken out, showing one pane alone is turned off.
- The panes of sessions that an earlier layout took are taken out of a later layout.
- A layout with no pane left is passed over and the next layout is looked at. When nothing is left in a batch, that batch is dropped and the next batch is taken.
- Taking out the panes of sessions that are gone when restoring after a hot restart follows this rule too.
- There is one rule for taking panes out, `SavedLayout::retain`, and the daemon and the window share it. The master is promoted only when the layout mode is master stack or auto.

Hot restart:

- When a hot restart makes the window the new program, the layout is passed as arguments and does not go through the daemon ([Structure](#structure)).
- Windows has no hot restart. But when a new version is installed while sessions are running the daemon lives on, so the layouts kept live on too.

## Focus and input

### Presses and taps

- Pressing a pane or tapping it with a finger gives that pane the focus.
- A press that moves the focus does not go to the program. So a program with mouse reporting on (vim's `mouse=a`, htop) does not get the tap that gives focus as a click.
- A press on the pane already focused goes to the program ([Input](input.md)).
- When a pane is pressed while the sidebar has the keys, the first press is used to take the keys back and does not go to the program ([Sidebar](sidebar.md)).
- Scrolling by dragging a finger does not move the focus.
- The wheel and scrolling go to the pane under the pointer (the focus does not move).
- A press, a drag and a pinch are tied to the pane they began in, and are that pane's until they are let go.

### Moving the focus with keys

- Moving in a direction goes to the pane that had the focus most recently, among those that share a border in that direction and overlap along it. So going left and then right comes back to the pane it started from.
- When there is no pane in that direction, nothing is done.
- The sidebar is not a pane.
  - `focus-left` from the leftmost pane goes to the sidebar when it is not collapsed.
  - While the list has the keys, `focus-right` gives the keys back to the terminal area whatever the number of panes (to the pane that had the focus most recently).
  - While the list has the keys, `focus-up` and `-down` choose a session, and `focus-left` does nothing.
- Moving in order follows front order. In master stack's shape it goes from the master through the stack: from the top of a stack at the right, from the left of a stack below.

### When the focus moves

- Text being composed is committed first (as when going to the sidebar).
- The paste question, selecting text with the keyboard and hints are given up.

### The focus told to the daemon

- `Focus` is sent to the daemon on the focused pane's connection only.
- When the focus goes to another pane, `Focus(false)` is sent on the connection of the pane it left and `Focus(true)` on the connection of the pane that got it.
- When the window loses or gets the focus, it is also sent on the focused pane's connection only.
- The focus reports (`CSI I` and `CSI O` of mode 1004) are written by the daemon.
  - A session has the focus when at least one of the clients that show it has the keys. The program is told only when that changes.
  - Losing the keys touches neither the size nor done and error.
  - `attach --here` sends the focus reports of the outer terminal as `Focus` ([passthrough attach](attach-here.md)).
- So "done and error are cleared when the window gets the focus" ([Session status](status.md)) happens only to the session of the pane that got the focus.

### PTY size

- Each pane's PTY size is fitted to its rectangle (without the header).
- When another window shows the same session too, the PTY size follows the side that typed or got the focus last ([Sessions](sessions.md)). This rule applies pane by pane.

## What each pane has and what the window has

| Per pane | One per window |
| --- | --- |
| The header | The layout mode |
| The screen, the pictures | The sidebar |
| Scrolling and the scrollbar | The topbar |
| Unwrapping lines and its bar | The command palette |
| Pinch zoom | The settings |
| Selection, find, hints, selecting text with the keyboard | The menu, the tooltip |
| The command history panel | The text size, the theme |
| The new output badge, the notification badge | The window's context line |
| The paste question | The place of the drop while docking |
| The pane's context line | |

- The command history panel covers the right of its pane. When the pane is too narrow to hold the panel (fewer than 24 cells), it covers the right of the terminal area. The panel's rules are in [Around the terminal](window.md).

### Context lines

There are two context lines.

- The pane's is put up at the bottom of that pane. When one pane has several to show, the one that comes first in this order shows: the paste question, selecting text with the keyboard, resizing panes (in the focused pane only), hints, the command history, find.
- The window's is put up at the bottom of the terminal area, at its width. When there are several, the one that comes first in this order shows: the command palette, the list's refusal, question and renaming, what the window tells for a moment, the preview, the list's key hints.
- What the window tells for a moment is the message about refused input, the hint on closing a pane, the hint at the first split, the reason a split, a drop, starting beside, opening a session in the view or a change of layout was not done, the message that it is connecting to the daemon again, and the reason a file or the settings could not be written.
- Where the window's line and a pane's line overlap, only one of the two shows. That order is in [Around the terminal](window.md).
- The order in which the context lines show is decided separately from the order keys are taken in, so when two are up together the line that shows may not be the line of what takes the keys.
- While the settings or help page is up, no line is put up.

### Menus

- The menu (right click, long press) belongs to the window and opens in the focused pane. What is chosen is done to the focused pane.
  - A right click on another pane only moves the focus and opens no menu.
  - A long press with a finger on another pane gives that pane the focus, and the menu opens when the finger is lifted.
- The menu always has [New pane], [Split right] and [Split down]. With two panes or more it has [Close pane], with a master it also has [To master], and when the window is not narrow [Pane alone] (while one pane shows alone, [Every pane]).
- With two panes or more it has [Fold pane]; [Keep open] when the focused pane is a folded one.

### Notifications

- A notification from a session shown in no pane of this window is put up even when the window has the focus ([Sidebar](sidebar.md)).
- A notification or a bell from a session that is shown is put up when the window does not have the focus (on Windows the taskbar flashes).
- When the window has the focus and that session is in a pane that is not focused, there is no banner, and a badge is put on that pane's header and on the sidebar's row. It is cleared when that pane gets the focus.
- This badge is held by the pane, not by the daemon (the daemon does not keep the bell of an attached session as a badge).
- The same goes for telling of a session's status ([Status](status.md#telling-the-user-of-a-status)).
- Telling when a command ends ([Shell integration](shell-integration.md)) is not done when that pane is focused and the window has the focus.

## Keys

The rules for choosing default keys (Alt is not used, Ctrl+Shift is the base, macOS adds ⌘ keys) are in [Keys](keys.md).

| Name | Linux and Windows | Added on macOS | What it does |
| --- | --- | --- | --- |
| `split` | Ctrl+Shift+D | | Opens a new pane: in auto and master stack at the end of the stack (auto arranges after that), in BSP by splitting the focused pane along its longer side, in even at the end of the line |
| `split-right`, `split-down` | None | ⌘D, ⌘⇧D | Splits the focused pane in half in that direction, whatever the layout mode |
| `split-left`, `split-up` | None | None (iTerm2 and Ghostty have no conventional key) | The same to the left and above |
| `focus-left`, `-right`, `-up`, `-down` | Ctrl+Shift+←→↑↓ | | Moves the focus in a direction. Left of the leftmost pane is the sidebar's list (when it shows) |
| `next-pane`, `previous-pane` | Ctrl+Shift+], Ctrl+Shift+[ | ⌘], ⌘[ | Moves the focus in order |
| `promote-pane` | Ctrl+Shift+M | | Changes places with the master |
| `move-pane-left`, `-right`, `-up`, `-down` | None (Ctrl+arrow keys inside `resize-panes`, `resize-move-…`) | | Changes places with the pane in that direction |
| `resize-panes` | Ctrl+Shift+S | | Changing size and place with keys ([Size and place](#size-and-place)) |
| `equalize-panes`, `retile-panes` | None | | Making even, laying out again in the layout mode's shape |
| `arrange-panes` | None | | Arranges the panes once in [the layout of auto](#the-layout-of-auto) |
| `transpose-panes` | None | | Turns the layout the other way. In master stack the stack goes from the right to below, and from below to the right |
| `zoom-pane` | Ctrl+Shift+Enter | ⌘⇧Enter | Shows one pane alone, or shows every pane again |
| `fold-pane` | None | | [Folds](#folded-panes) the focused pane, or keeps it open |
| `fold-panes` | Ctrl+Shift+\\ | | Folds every pane but the main one, or opens them all |
| `view-panes` | Ctrl+Shift+I | | Folds every pane but the main one and [views those in a new window](#viewing-the-other-panes-in-a-new-window). Pressed again, it opens them all |
| `close-pane` | Ctrl+Shift+W | ⌘W | Closes the pane. When there is a single pane it closes the window |
| `close-window` | None | | Closes the window |
| `pane-to-window` | None | | Shows the focused pane's session in a new window and closes the pane |

- All of them are in `[keys]` and the command palette. Changing the layout mode is in the command palette only.

### When there is one pane

- The keys that work between panes (`focus-*`, `next-pane` and `previous-pane`, `promote-pane`, `move-pane-*`, `resize-panes`, `equalize-panes`, `retile-panes`, `arrange-panes`, `transpose-panes`, `zoom-pane`, `fold-pane`, `fold-panes`, `view-panes`) are taken by the terminal only when there are two panes or more. In a window that is not split they go to the program as they are.
- The exception: with one pane the terminal still takes them when there is somewhere to go.
  - `focus-left` while the sidebar is not collapsed: from the leftmost pane it gives the keys to the list.
  - `focus-left`, `-right`, `-up`, `-down` while the list has the keys: `focus-up` and `-down` choose a session as ↑↓ do, and `focus-right` gives the keys back to the pane ([Focus and input](#focus-and-input)).
  - Otherwise, with one pane, `focus-up`, `-down` and `-right` go to the program.
  - The sidebar's buttons are not a place the focus goes to.
- On macOS a ⌘ combination that is not a key of the terminal goes back to macOS. The keys that are for panes only (⌘[ ⌘] and the like) are given back to macOS too when there is one pane.

### Closing a window and closing a pane

- Ctrl+Shift+W and ⌘W on macOS are `close-pane`. In a window with one pane it closes the window.
- `close-window` has no default key.
- `close-pane` works even while the sidebar, the settings and help pages, the command palette or the command history panel has the keys (and so does `close-window`).

### Why the default keys were chosen and the keys that collide

- The panes' default keys use Ctrl+Shift only. I, J, K and L are not given as defaults because they are bound to other actions: they can be bound in `[keys]`.
- Ctrl+Shift+←→↑↓ is used by PowerShell's PSReadLine and by micro for selection. WezTerm uses these keys for pane focus too.
- Ctrl+Shift+Enter is used by PSReadLine (Windows mode) to insert a line below, and by kitty for a new window (a split).
- Ctrl+Shift+M is mark mode in Windows Terminal.
- macOS uses Ctrl+arrow keys for Spaces and Mission Control by default. So the Ctrl+arrow keys inside `resize-panes` (`resize-move-…`) do not reach the window unless the user frees those keys in System Settings. In that case `resize-move-…` is given other keys in `[keys]`, or `move-pane-*` in the command palette is used.
- That the colliding keys are the panes' keys in a split window is told by the hint at the first split ([The hint at the first split](#the-hint-at-the-first-split)).
- Ctrl+Shift+[ ] are the key positions of the US layout. On a layout with other characters at those positions (German and the like), change them in `[keys]` or use the arrow keys.

## Structure

### The window's core

In the window's core (`crates/core`) three things deal with splitting: the layout (the `panes` module), the pane (`Pane`), the window (`View`).

The layout, the `panes` module (`crates/core/src/panes/`): the layout mode and the tree (`Layout<PaneId>`). It knows nothing of `View`. The unit tests look at this alone. What it does:

- Adding at the place of a new pane, splitting in a given direction (four directions, the new pane's share a ratio or a number of columns or rows), closing (with the master's promotion), keeping the tree's form.
- Drops (which side of which pane, the centre, which side of the area) and changing places, `promote`.
- Moving a border (dragging and keys), making even, laying out again, turning the layout the other way. The minimum size checks of these.
- Choosing the neighbour (order of recent use), going round in front order.
- Working out the rectangles: given the cell, the padding and the header, it computes each pane's rectangle and the list of borders.
- Working out the place of a drop: from one point it computes the drop and its rectangle.
- Converting to and from `SavedLayout`, writing and reading it as a list of arguments.

The pane, `Pane` of `view/pane.rs`: gathers what is needed to show one session. The actions on the attached session (input, taking notices, scrolling, find) are methods of `Pane`. What it holds:

- The connection (`Conn`), the session's name and title, the screen, the pictures, the size sent.
- Scrolling (`offset`, the scrollers, the prompts' places, the pending jump), unwrapping lines, pinch zoom (the scale, the pan, sharpness), the wheel's remainder.
- The selection, selecting text with the keyboard, hints, find, the command history.
- The new output badge, the notification badge, ended, where a command's output goes, the paste question, the link under the pointer, the cell of mouse reporting, `last` (the session this pane showed just before).

The window, `View`: holds the rest. The methods of `Pane` take `&mut Shared`. So their borrows do not overlap with the fields of `View`. What it holds:

- `Shared` (the fonts, the settings, the palette, the scale, what the window must do (`out`), whether to draw again, what the window tells for a moment).
- `PaneSet` (the `Layout`, `HashMap<PaneId, Pane>`, the focus, the order in which panes last had the focus, showing one pane alone).
- `Conns` (the window's connection, what opens connections, the deadline for connecting again).
- The window's: the views left (`views`: `SavedLayout`s and their folded panes, in the order they were left), the tree followed, the session that had the focus before the current one, the sidebar (`list`, not collapsed, covering, having the keys), the preview (`browse`: it follows the list's cursor and is drawn in the focused pane's rectangle), the settings and help pages, the command palette, the menu, the tooltip.
- Input's: the fingers and the pinch (with the pane they began in), the pointer's position and the last press, the text being composed and the input method's cursor, the cursor's blinking, the window's focus.
- The rest: the text size, the folder and the environment, the program file, whether to end.

There is one drag state (`grab: Option<Grab>`).

- Everything that is dragged while pressed is kept here: the scrollbar, the unwrap bar, the sidebar's edge, a pane's border, a press on a header and docking (the dragged pane and the place of the drop), the selection, a mouse button sent to the program, changing the order of sessions in the sidebar and dragging one into the terminal area.
- What is a pane's has its `PaneId`.

Paste:

- When the window is asked to read the clipboard, the pane that will take the text is remembered (`paste_to`). The text arrives later.

### Where place and size are decided

- Place and size are decided in one place. The `panes` module divides the terminal area, which is the window's size without the topbar and the sidebar.
- The header, the scrollbar, the unwrap bar, the command history panel, the badges, the pane's context line, the range of the pinch's pan, the input method's cursor and finding what was pressed all go by their pane's rectangle.
- Only the sidebar, the topbar, the window's context line and a command history panel wider than its pane (it covers the terminal area) look at the window's edges directly.

### Connections to the daemon

There is one connection to the daemon for the window and one for each pane.

Why one for each pane:

- In the daemon one client shows one session (the scroll position, the size, the environment, `own()` and `leave()` of `Client`). This model fits one pane as it is. So a connection for each pane adds nothing to the protocol or the daemon. The only things in the protocol because of splitting are keeping layouts, starting beside, reading the layout and changing the program (`respawn-pane`).
- Several panes are not carried on one connection. That would need the daemon's `Client` to be divided by view, and a pane attached to every request and notice about the attached session.

The window's connection:

- What it sends: `Subscribe`, `RedrawPrompts`, `KeepLayouts` and `TakeLayouts` that keep and take layouts, `List` when the list takes the keys, and what is done to a named session (`Request::Session`): `Kill`, `Rename`, the preview's `Peek`, and `Move` that changes the order of sessions.
- What it gets: `Sessions`, `Elsewhere`, `CommandEnded` of a session nobody is attached to, `Redrawn`, the preview's `Peek`, `Layouts`, the refusals of `Kill` and `Rename`.

A pane's connection:

- Each time a connection is opened it tells that window's session environment (the environment the window was given, when there is one, and the shell that window's settings decide) with `Environment`, and then sends `New` (which runs a program when one is given) or `Attach`, and `Colors` and `Unwrap`.
- After that it sends everything about the attached session: `Input`, `Resize`, `Scroll`, `Find`, `Prompts`, `History`, `CommandOutput`, `TextRows`, `Image`, `Cwd`, `ClearHistory`, `Focus`, the scrollback's `Peek` (`Request::Session`), `Shown` that answers the notice to start beside, `Layout` that answers the notice that asks for the layout or to arrange the panes, `Detach` when the pane is closed.
- It gets every notice of the attached session. The notice to start beside (`Notice::ShowBeside`), the notice that asks for the layout (`Notice::TellLayout`) and the notice to arrange the panes (`Notice::Arrange`) come on this connection too. So the window knows which pane to start it beside.
- A refusal (`Notice::Error`) comes on that connection too, so there is no guessing where it arose.
- With two panes or more, when a refusal comes for a pane that has not received its first screen, that pane is closed and the window's context line shows the reason.
- With one pane, when a refusal comes before the first screen, the window's context line shows the reason and the window is closed. A refusal that comes while the list has the keys or while a page is up is shown in that list, and the window is not closed.
- When a new pane's connection cannot be opened, no pane is made and the window's context line shows the reason.
- When the settings are read again `Colors` is sent, and when the session environment the settings decide has changed or the window was given a new environment `Environment` is sent, on every pane's connection.

`Conn`:

- A connection is wrapped by `Conn`: a `ConnId` that is not used again inside the window, the writing side, closing.
- What is read comes through `View::heard(ConnId, Option<Notice>)` (`Effect::Listen(ConnId, Stream)`): it is a notice, or the connection lost (`None`). What is of an id the window does not hold is dropped.
- When any one live connection is lost, the daemon is gone. Every connection is closed. If a new version was installed the window becomes the new program ([The hot restart's arguments](#the-hot-restarts-arguments) below; the order of choosing is in [Sessions](sessions.md)), and otherwise the window's connection and the connection of each pane are opened anew and each pane attaches to its session again (`View::reconnect`). The loss of an old connection that comes after that is dropped by its id.
- When a pane is closed, `Detach` is sent and the connection is `shutdown`. The reading thread ends, and that loss is dropped by its id.

Opening connections:

- Connections are opened by the connector (`Connector`) that `View::new` is given.
- In a window the window's connection is opened with `connect_or_start` of the protocol crate (it starts the daemon or has it hot restarted), and the panes' connections after it with `connect`. Both take the session environment (`SessionEnv`) and tell it on that connection.
- It is the same when attaching again: the window's connection is opened first and the panes' connections after it. When any one cannot be opened, those opened are dropped and it is all opened again from the start at the next tick (every 0.5 seconds). It does not wait, so the window takes input and draws during that time.
- While opening again, the window's context line shows "Connecting to the daemon again". When it still cannot open after 10 seconds, the window is closed.
- A window on another machine's daemon does not close and opens the connections on a thread, for as long as it takes. Its panes wait for the list of sessions before they attach ([Sessions on another machine](remote.md#when-the-connection-is-lost)).
- A pane that attached again sends `Attach` to its session, and the focused pane sends `Focus` too. A `Cwd` whose answer did not come before the loss is dropped.
- In the core tests it is a pair of sockets.

The list and "the sessions shown in this window":

- The daemon sends the list to the subscribed connections each time it changes. So `List` is not asked again after attaching, ending or renaming. `List` is sent only when the list takes the keys (it gets the values the daemon does not tell at every change: the time seen and the time used).
- "The sessions shown in this window" are worked out from the panes' session names. `SessionInfo.attached` is not used because the notices of two connections do not come in a matching order.
- `SessionInfo.attached` is the number of connections attached to that session. When one window shows the session in one pane it is 1. `ls` shows it as `attached (N)`.

The folder of a split:

- The pane asks for `Cwd`, and when the answer comes the new pane is opened in that folder. What the answer is for is remembered, as where a command's output goes is.

### Drawing

The frame of each pane, the order in which the three backends draw the panes, the pictures' textures, the text size under pinch zoom and the glyph atlas are in [Drawing](drawing.md).

### The format of a layout

- The format of a layout is the protocol's `SavedLayout` alone: the layout mode (`master-stack`, `bsp`, `even`, `auto`), the tree (a split node's direction and each child's ratio in thousandths, a leaf's session name), the number of the focused pane, showing one pane alone.
- Where the stack is and the direction of even's line are the direction of the root, so they are not a part of the format.
- The tree of the `panes` module converts to and from it, and the hot restart's list of arguments writes and reads it too.

### Keeping layouts

- The requests go on the window's connection.
- `Request::KeepLayouts(Vec<SavedLayout>)` keeps one batch.
- `Request::TakeLayouts` takes the most recent batch, and the answer is `Notice::Layouts(Vec<SavedLayout>)` (empty when there is none).
- Taking happens in one step in the daemon, so two windows do not get the same batch.

### The hot restart's arguments

In a hot restart `reopen_args` passes the layout as a list of arguments. The hot restart itself is in [Sessions](sessions.md).

- It is written in front order, and a session's name is always one argument. So whatever the name holds, there is no escaping.
- For example: `restore master-stack row 2 667 pane NAME 333 column 2 500 pane NAME 500 pane NAME focus 2 zoom`.
  - A split node is its direction, the number of children, and for each child its ratio in thousandths and the child.
  - `focus N` is the pane's number in front order, from 0. When it is 0 it is not written.
  - A window with the stack below is `restore master-stack column 2 667 pane NAME 333 row 2 500 pane NAME 500 pane NAME`.
  - Even's line side by side is `restore even row 2 500 pane NAME 500 pane NAME`.
- `SUBLINE_TERMINAL_REOPEN` on macOS holds each window's list of arguments as a JSON array. It does not break when a session's name has a tab or a newline.
- When restoring, the panes of sessions that are gone are taken out, and when none is left the window opens as `last` does.
- With one pane that shows no session it is `last`.
- With one pane and the layout mode the same as the settings' it is `attach NAME`.
- When the name starts with `--` or the layout mode differs from the settings', it is written with the layout mode, as `restore bsp pane NAME`.
- The [views left](#a-view-for-each-tree) are written after the view shown's arguments, the one left most recently first, each as `view` and its layout: `restore master-stack pane a view bsp row 2 500 pane b 500 pane c focus 1`. When there are views left it is written as `restore` even with one pane.
- `retile` at the end of the arguments makes the window restored lay the panes out again in its own terminal area as `retile-panes` does, once the list of sessions has come and the panes have opened: `restore even row 2 500 pane a 500 pane b retile`.
  - [Marked sessions in a new window](sidebar.md#marked-sessions-in-a-new-window) uses it. The window that opens the new window does not know its size, so the new window decides the direction of `auto` by its own size.
  - When there is no room to lay them out again, the tree of the arguments stays.
  - A hot restart does not use it. It restores the layout as the user left it.
- Folded panes are written after their view's layout as `fold COUNT NAME…`, and a window that folds its new panes adds `fold-new`: `restore master-stack row 2 667 pane a 333 pane b fold 1 b fold-new`.
- The panes of agents are written after the words of the folded panes as `agents COUNT NAME…`: `restore auto row 2 385 pane a 615 column 2 500 pane b 500 pane c agents 2 b c`. An agent whose program ended [is one](#arranging-by-itself) in the window restored too.
- `follow NAME` at the very end makes the window [follow](#viewing-the-other-panes-in-a-new-window) that session's tree. Names after it are the sessions not to open again: `restore even row 2 500 pane b 500 pane c retile follow a`.
- Arguments without `view`, `fold`, `agents` or `follow` are read as they are. In a hot restart the window that reads the arguments is of the new version, and the window that wrote them may be of an earlier one.
- The views left are kept once the list of sessions comes, without the panes of the sessions that are gone.

### The state a hot restart hands over

- The batches kept, each session's parent and folding, and the number of the last `ticket` given are in the state the daemon hands over to the next daemon. Its format is in [Sessions and the daemon](sessions.md#the-format-of-the-state-handed-over).
- Of the layouts of the batches kept, those in even are written in the batches' field with the layout mode `bsp`, and those in auto with `master-stack`. Two fields added at the state's end (even's, and after it auto's) say where in the batches they are.
  - A field of the format does not change what it is written as. A new layout mode written in the batches' field would leave a daemon of an earlier build, which does not know it, reading nothing of the state.
  - A daemon of an earlier build reads those layouts as BSP or master stack. The tree is the same.

### probe

The values the window tests read ([Testing](../testing.md)):

- `panes`: for each pane the session, the rectangle, the rows and columns, the scrolling, whether it is folded (`folded`).
- `focus`: the number of the focused pane. The window's focus is `focused`.
- `layout`: the layout mode and the tree, the borders.
- The flat fields about a session are the values of the focused pane.
- `alone` is whether only the focused pane shows (one pane shows alone, or the window is narrow). During that time the other panes in `panes` have their rectangles in the tree.

## What it does not have

The following are not there. When one is needed it is decided separately.

- Tabs inside a pane.
- Floating panes.
- Layout files, and preset layouts beyond the four modes.
- Typing into several panes at once.
- Dragging out of the window to make a new window.
- Moving a pane between windows.
- tmux compatibility on Windows.
