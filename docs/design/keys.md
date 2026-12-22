# Keys

[← Design](../design.md) · [한국어](keys.ko.md)

Every key the terminal uses itself, except the [hardcoded keys](#hardcoded-keys), has a name in `[keys]`, and the user can change it or turn it off. This document gives the rules for choosing default keys, the keys of each screen, the categories of keys, the keys hardcoded without a name, what takes a key, and how the terminal's keys run while another screen has the keys.

The default of each key is in the document of its feature: sessions in [Sidebar](sidebar.md), splitting in [Panes](panes.md), the ⌘ keys of macOS in [macOS](macos.md), the rest in [Around the terminal](window.md) and [Input](input.md). The Keys item of the settings page lists every key and changes them ([Guide](../guide.md)).

## The rules for choosing default keys

- No default key uses Alt (Option on macOS), because window managers such as rift-grid put all their keys on Alt. So `toggle-wrap` is Ctrl+Shift+G, and moving and deleting by a word (`word-back`·`word-forward`·`delete-word-forward`) have no default key, not even on macOS.
- A test checks that no default key has Alt.
- On Linux and Windows the default keys are built on Ctrl+Shift.
- macOS adds to those keys the ⌘ keys that iTerm2 and Ghostty use by convention. It also adds them to actions that have no default key on Linux and Windows (Cmd+D for `split-right` and the like).
- The same combination may do different things on different screens (Ctrl+X: ending in the list, turning a key off in the settings).

## Default keys and their reasons

- `session-1`–`session-9` are Ctrl+1–9. Alt+digit is used by shells and TUIs. macOS binds Cmd+1–9 too.
- `next-session`·`previous-session` are Ctrl+Tab·Ctrl+Shift+Tab. Ctrl+PageDown·PageUp are not bound: they are the keys that switch tabs in neovim and the like. `settings-sessions`, which leaves the settings page for the list of sessions, has Ctrl+PageUp·PageDown bound along with Ctrl+Tab.
- `clear-history` is Ctrl+Shift+K. It is the same letter as macOS's Cmd+K, and macOS binds Cmd+K too.
- `history-copy` is Ctrl+C, and macOS binds Cmd+C too.
- `end-session` is Ctrl+Shift+Q ([Ending a session](#ending-a-session)).

## The keys of each screen

The keys that run only while one of the terminal's own screens (the list of sessions, the settings, the command history, find, resizing panes) has the keys also have names in `[keys]`.

| Screen | Name | Default key | What it does |
| --- | --- | --- | --- |
| The list of sessions | `list-new` | Ctrl+N | Makes a new session with the words looked for as its name |
| | `list-rename` | Ctrl+R | Renames the chosen session |
| | `list-end` | Ctrl+X, Delete | Ends the chosen session (pressed twice). When there are marked sessions it ends those |
| | `list-end-others` | Ctrl+D | Ends all sessions but the ones this window shows (pressed twice) |
| | `list-open-window` | Shift+Enter | Shows the chosen session in a new window. When there are marked sessions it shows those in one new window |
| | `list-open-beside` | Ctrl+Enter | Shows the chosen session in a new pane of this window |
| Settings | `settings-default` | Delete | Restores the default. In the list of colour themes it deletes a theme the user made (pressed twice) |
| | `settings-off` | Ctrl+X | Turns the chosen key off. In the list of colour themes it deletes a theme the user made (pressed twice) |
| | `settings-preview` | Ctrl+P | In the list of colour themes, whether the window changes with the chosen theme |
| | `settings-all-fonts` | Ctrl+A | In the list of fonts, switches between all fonts and monospace fonts |
| | `settings-sessions` | Ctrl+Tab, Ctrl+PageUp, Ctrl+PageDown | Leaves the settings or help page for the list of sessions |
| | `settings-theme-copy` | Ctrl+D | Makes a theme of the user's own from the chosen theme |
| | `settings-theme-rename` | Ctrl+R | Renames a theme the user made |
| | `settings-conflicts` | Ctrl+K | Shows only the actions that share a key with another, and pressed again shows all |
| | `settings-color-up`, `-down`, `settings-color-less`, `-more` | ↑↓, ←→ | In [choosing a colour](drawing.md#choosing-a-colour), choose a bar and move its value (with Shift a big step) |
| The command history | `history-copy` | Ctrl+C (on macOS also Cmd+C) | Copies the output of the chosen command |
| | `history-copy-command` | Ctrl+Y | Copies the command's text only |
| | `history-copy-both` | Ctrl+B | Copies `$ command` and the output together |
| | `history-insert` | Ctrl+Enter | Puts the command at the prompt (does not run it) |
| Find | `find-older` | Enter | Goes to the match before (the older one) |
| | `find-newer` | Shift+Enter | Goes to the match after (the newer one) |
| | `find-regex` | Ctrl+R | Reads the words to find as a regular expression, or as they are |
| | `find-case` | Ctrl+S | Always heeds case, or only when the words have a capital |
| Resizing panes | `resize-left`, `-right`, `-up`, `-down`, `resize-move-…`, `resize-promote`, `resize-equalize` | ←→↑↓, Ctrl+←→↑↓, M, S and = | [Changing size and place with keys](panes.md#changing-size-and-place-with-keys) |

- The hints on the screens (the list's line of keys, the settings' buttons, the lines of find, the command history and resizing panes) show the keys bound now, and leave out the keys turned off.
- The translations hold only the words of these hints: the keys are taken from the keymap and joined to them.
- What the command history's keys do is in [Around the terminal](window.md).

## The categories of keys

The help page and the Keys group of the settings page show the keys divided into the same categories ([Around the terminal](window.md#the-settings-and-help-pages)).

| Category | Keys |
| --- | --- |
| Sessions | `new-session`, `new-session-in`, `sessions`, `next-session`, `previous-session`, `session-1`\~`session-9`, `last-session`, `next-waiting`, `rename-session`, `mute-session`, `end-session`, `move-session-up`, `move-session-down`, `sidebar` |
| Session list | The keys of the list of sessions (`list-…`) |
| Panes | `split`, `split-right`, `split-left`, `split-down`, `split-up`, `focus-…`, `next-pane`, `previous-pane`, `promote-pane`, `move-pane-…`, `resize-panes` and the keys inside it (`resize-…`), `equalize-panes`, `retile-panes`, `arrange-panes`, `transpose-panes`, `zoom-pane`, `close-pane`, `pane-to-window` |
| Screen and scrolling | `scroll-…`, `toggle-wrap`, `clear-history`, `find` and the keys of find (`find-older`, `find-newer`, `find-regex`, `find-case`), `new-output`, `reset-terminal`, `hints`, `open-scrollback` |
| Selection and copy | `copy`, `copy-without-indent`, `copy-context`, `copy-session-name`, `copy-session-id`, `send-selection`, `paste`, `select-all`, `select-mode` |
| Command history | `history`, `previous-command`, `next-command`, `copy-output`, `open-output`, the keys of the command history (`history-…`) |
| Line editing | Those that send the shell a key that edits the line (`line-start`, `line-end`, `word-back`, `word-forward`, `delete-…`) |
| Window | `new-window`, `close-window`, `font-bigger`, `font-smaller`, `font-reset`, `palette`, `remote`, `open-config`, `help` |
| Settings page | The keys of the settings (`settings-…`) |

- Every action and every key of a screen is in one category only. An action added does not build until its category is given, and a test checks that each name of `[keys]` has one category.
- A screen's keys are in the category of the action that opens that screen. The keys of find are in Screen and scrolling, with `find`.
- The categories and their names are in one place (`bindings.rs` and `lang/`), and help and the settings share them. Help shows only the keys used often of them.

## Hardcoded keys

- The keys that move through a list and edit a line have no name in `[keys]`: ↑↓, ←→ (changing a value in the settings, folding a group in the list of sessions; the arrows of choosing a colour are changed by the names above), PageUp·PageDown, Home·End, Enter, Esc, Backspace, Tab, Space on the help page. They are the same keys on every screen, so they were given no name.
- In a list (the list of sessions, the settings page, the lists of themes and fonts, the command palette, the command history) ↑↓ go round from one end to the other. PageUp·PageDown and Home·End stop at the ends.
- The keys that work while one action has the keys have no name either: Enter at the paste question, the label characters of hints, the keys of selecting text with the keyboard ([Input](input.md)), Esc that gives up dragging a pane or a session in the sidebar, Esc that cancels copying files to another machine, Enter that connects again to a machine whose connection is lost ([Sessions on another machine](remote.md)).
- P (the preview) when no words are looked for in the list of themes, and A (all fonts) when no words are looked for in the list of fonts, are hardcoded too. They are characters, so they follow the keyboard layout and the input method. The characters at the same places on the two-set Hangul keyboard layout (ㅔ, ㅁ) are taken too.

## The order keys are taken in

A key pressed is taken by the first of those below that is up. The paste question, hints, selecting text with the keyboard, the command history, find and an ended session count only when they are the focused pane's.

1. The paste question: Enter pastes and any other key gives it up. A press of a modifier alone does not count.
2. hints: a label character narrows or chooses and any other key gives it up. A press of a modifier alone does not count.
3. Selecting text with the keyboard: only `select-mode` and the text size keys run as the terminal's keys, and the rest are the keys that select.
4. The settings or help page
5. The command palette
6. The command history
7. The sidebar (while the list has the keys and shows)
8. Resizing panes (`resize-panes`)
9. While the pane waits for the next session after an exit, only terminal actions work.
10. Find: the terminal's keys run first, and the rest go to the words looked for.
11. The session: the terminal's keys run first, and the rest go to the program.

- What the context line shows is decided separately from this order, so when two are up together the line shown and what takes the keys can differ ([Around the terminal](window.md#the-line-and-what-takes-the-keys)).
- When a menu is up, any key closes the menu, and that key then goes by the order above.
- A key that repeats because it is held counts as a press when it is a key of the terminal, and otherwise goes to the program as a repeat.

Releasing a key:

- A release is sent to the program only when the program asked to be told of releases too (the kitty keyboard protocol).
- It is not sent while a page or resizing panes has the keys. The release of the key that ended resizing panes is not sent either.
- While one of the others (the paste question, hints, selecting text with the keyboard, the command palette, the command history, the sidebar, an ended session, find) has the keys, the release is sent even though the press did not go to the program ([Open questions](../open-questions.md)).

Text the input method commits and pasted text:

- They go in a different order from keys: the settings page > the command palette > the sidebar (while it has the keys and shows) > the command history (it does not take the text: the text is dropped) > find > the session. The question about a paste of several rows is asked only when the paste goes to the session ([Input](input.md)).
- The paste question, hints and an ended session do not take text. Text the input method commits while one of them is up leaves it as it is and goes by the order above, so it goes to the session when nothing else is up ([Open questions](../open-questions.md)).
- When text from the input method (text being composed too) arrives while resizing panes or selecting text with the keyboard has the keys, that ends and the text is dropped.

## While another screen has the keys

The terminal's keys come first even while the list or find has the keys. Only those that mean something on that screen run, and the other keys are that screen's.

- What runs while the sidebar has the keys: the settings and help pages, a new window, closing the window and closing the pane, the text size, paste (it goes into the words looked for), a new session, the next and previous session, the nth session, `next-waiting`, `last-session`, moving a session, ending a session, collapsing the sidebar. The keys that move between panes choose the session above or below in the list, and the one that moves right gives the keys back to the pane. `sessions` and `focus-left` do nothing.
- What runs while the settings or help page is up: switching between the settings and help pages, going to the list of sessions, a new window, closing the window and closing the pane, the text size, paste.
- During find, all of the terminal's keys run. `find` closes find. The actions that edit a line (`line-start`, `word-back` and the like) do not go to the program. Paste goes into the words looked for.
- What runs while the command history has the keys: the text size, closing the window and closing the pane, the command palette, `open-output`, and `history`, which closes the panel.
- What runs while the command palette is up: the text size, closing the window and closing the pane, and `palette`, which closes the palette.
- What runs while selecting text with the keyboard: the text size, and `select-mode`, which ends the selecting.
- While the paste question, hints or resizing panes has the keys, the terminal's keys do not run.
- Only while the settings page is recording a key do all keys go to it as they are.

## Ending a session

- The default key of `end-session` is Ctrl+Shift+Q. It is next to `close-pane`'s Ctrl+Shift+W and no other action uses it. Ctrl+Shift+X is `next-command` (to the next prompt) and pairs with Ctrl+Shift+Z.
- macOS is given no Cmd combination. Cmd+Q ends the app and the sessions live on.
- One press gives the list the keys and asks "Sure? Once more" on the current session (the same question as the list's `list-end`). One more press ends it. Any other key gives it up.
- Pressing or releasing a modifier alone during the question does not give the question up.
- Once it has ended, the pane does the same as when a session is [cleared away](panes.md#a-pane-whose-session-ended). Pressed in a session that stayed as ended, it clears the session away as Enter does.
- It is in the command palette too.
