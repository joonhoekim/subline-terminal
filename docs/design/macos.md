# macOS

[← Design](../design.md) · [한국어](macos.ko.md)

Linux (subline) is the main platform and its behaviour is not changed. The macOS window is one of the backends that share the core that does not depend on a window: it passes input to the core, does what the core returns for it to do, and draws the frame the core makes. This document says what differs on macOS only, and why.

How to install is in [Install](../install.md), how to use it in the [Guide](../guide.md).

## The window and input

- AppKit is used directly with objc2. winit is not used.
  - winit (0.30) breaks Hangul input on macOS: a space goes in twice, committed characters disappear, and the first syllable is split.
  - The `NSTextInputClient` under winit cannot be changed.
- The splitting of the first syllable is a problem on macOS's side too, so it can be avoided only by handling `insertText` and `setMarkedText` directly.
  - Right after the app starts or the input source changes, when the Hangul input source does not compose and commits a lone jamo with `insertText`, the window drops that jamo and gives the same key to the input method again 20 ms later (up to 15 times).
  - Keys typed meanwhile wait in order.
- With `SUBLINE_TERMINAL_IME_LOG=FILE`, the input method's calls are written to that file.

## Drawing

- It draws with Metal (`CAMetalLayer`). OpenGL is deprecated on macOS.
- A frame is drawn once in 8 ms at most. What changes in between shows together in the next one.
- What the daemon sent is told to the view all at once, as much as has come, and then drawn. Drawn one by one, the panes' output would come faster than it is drawn while the window waits for a buffer of the screen, and the window would fall further and further behind.

## Text

- Text is done by cosmic-text, as on the other platforms.
- SF Mono and Menlo are among the candidates for the default font, and Apple Color Emoji among the candidates for the emoji font.
- The system's SF Mono has a hidden name and is not found. It is used only when it is installed separately. On a Mac where none of the fonts earlier in the list of candidates is installed, the font is Menlo.
- The Hangul fallback is done by cosmic-text's macOS list (Apple SD Gothic Neo).
- Italic faces other than the chosen font's are taken out of the font database. This is because cosmic-text does not look at the style when it chooses a fallback font. The other platforms are the same.

The rest of the rules for fonts are in [Drawing](drawing.md).

## The input method and keys

- Even with Hangul input on, Ctrl and the shortcuts are read again with the ASCII keyboard layout (`UCKeyTranslate`).
- A key pressed with Ctrl or the left Option, and a Cmd key the terminal takes, are not given to the input method. When there is text being composed, the window commits and sends it first and then sends the key.
- Every other key is given to the input method first. A key the input method returns as it commits the composition (Esc, an arrow key, Enter) goes after the committed text.
- This order is the macOS backend's work. The core always gets keys that have passed the input method.
- The long press popup is turned off (`ApplePressAndHoldEnabled=NO`). A key held down repeats.

## Cmd keys

The terminal's keys are the same as on Linux (based on Ctrl+Shift, and so are Ctrl+Tab, Ctrl+N and the like on the list screen). The rules for choosing keys are in [Keys](keys.md). On macOS the Cmd keys below are bound by default in addition to Linux's keys.

| Name in `[keys]` | Cmd key | What it does |
| --- | --- | --- |
| `copy` | Cmd+C | Copies the selection |
| `paste` | Cmd+V | Pastes the clipboard |
| `select-all` | Cmd+A | Selects everything |
| `new-window` | Cmd+N | Opens a new window |
| `close-pane` | Cmd+W | Closes the pane. With one pane, closes the window |
| `find` | Cmd+F | Find |
| `sessions` | Cmd+L | Gives the keys to the list of sessions |
| `open-config` | Cmd+, | Settings |
| `help` | Cmd+Shift+/ | Help |
| `font-bigger` | Cmd+=, Cmd++, Cmd+Shift+= | Makes the text bigger |
| `font-smaller` | Cmd+- | Makes the text smaller |
| `font-reset` | Cmd+0 | Puts the text size back to the setting's value |
| `line-start` | Cmd+← | Sends Home to the program (the start of the line) |
| `line-end` | Cmd+→ | Sends End to the program (the end of the line) |
| `delete-to-line-start` | Cmd+Backspace | Sends Ctrl+U to the program (deletes to the start of the line) |
| `delete-to-line-end` | Cmd+Delete (the key that deletes forward. On a laptop keyboard, Cmd+Fn+Delete) | Sends Ctrl+K to the program (deletes to the end of the line) |
| `clear-history` | Cmd+K | Clears the scrollback |
| `palette` | Cmd+Shift+P | Command palette |
| `history` | Cmd+Shift+H | Command history |
| `next-waiting` | Cmd+J | Goes to a session that waits |
| `hints` | Cmd+Shift+E | Hints |
| `split-right` | Cmd+D | Splits to the right |
| `split-down` | Cmd+Shift+D | Splits downwards |
| `next-pane`, `previous-pane` | Cmd+], Cmd+[ | The next pane, the previous pane |
| `zoom-pane` | Cmd+Shift+Enter | Showing one pane alone |
| `session-1` … `session-9` | Cmd+1 … Cmd+9 | Shows the session at that position among the running sessions of the list |
| `history-copy` | Cmd+C | Copies the output of the command chosen in the command history |

What each action does is in that action's document: [Panes](panes.md), [Sidebar](sidebar.md), [Around the terminal](window.md), [Input](input.md).

- Cmd is bound as well only for what macOS has a convention for.
- `line-start` and `line-end` work at a bash prompt and in the input boxes of TUI programs.
- For deleting in a line, only the keys that work in the Mac's other programs too, not in terminals alone, are included. Cmd+↑/↓ and Cmd+Shift+[ / ] differ from app to app and are not included.
- `clear-history` clears the scrollback and the screen above the prompt. With the shell in front the prompt stays at the top, and with a program running the cursor's line does. A full-screen program's screen is left as it is.
- A Cmd combination that is not a key of the terminal does not go to the program and is returned to macOS (a key of the system such as Cmd+\`).
- The left Option is Meta (Alt). The right Option types the characters macOS makes.
- The menu's keys (Cmd+Q, Cmd+H, Cmd+Option+H, Cmd+M) come first.
- Moving a word back and forward and deleting the next word (`word-back`, `word-forward`, `delete-word-forward`: they send Alt+B, Alt+F and Alt+D to the program) have no default key. This is because no default key uses Alt ([Keys](keys.md)).
- In `[keys]` it is also written `Cmd+` or `Command+`. It is the same as `Super+`.

## Trackpad

The rules common to the platforms are in [Input](input.md). What differs on macOS:

- A movement of two fingers moves the page as one finger pushing the screen does (`pan_begin`, `pan_by`, `pan_end`). A wheel's notches are handled as the wheel.
- The inertia macOS sends after a two-finger push is dropped. After the fingers are lifted, the terminal's scroll physics makes it glide.
- The pinch only zooms in and out. macOS's pinch events carry no `NSTouch`, and movement worked out from the touch events that come separately feels wrong under the hand.
- A two-finger double tap (`smart_magnify`) puts the pinch zoom of the pane under the pointer back to its original size. It is on macOS only.

## Many windows

- One process opens many windows. With a process for each window there would be a Dock icon for each window, and Cmd+\` could not cycle through the windows.
- While the app is running, a command typed in a shell that opens a window (`subline-terminal`, `last`, `new`, `attach`, `run`) passes the command's arguments, cwd and environment to that app and ends. The app opens the window, and a new session of that window starts in the cwd and environment passed to it.
- The channel for passing them is `app.sock` beside the daemon's socket. So that only one of the processes started at the same time becomes the app, it takes the lock file beside it and checks.
- A new window opens to the lower right of the last window. The first window opens at the centre of the screen.
- The cwd of an app started from the Dock or the Finder is `/`. A session of a window whose cwd is `/` starts in the home folder.
- A session's environment is told to the daemon for each window separately. It is the shell of the settings read when the window opened and, when there is one, the environment passed to the window. The windows of one app do not use each other's ([Panes](panes.md)).
- The text a middle click pastes is remembered by the app's windows together ([Input](input.md)).
- On Linux and Windows there is a process for each window ([Open questions](../open-questions.md)).

## The app's shape

### Menu bar

- The app menu has Settings, Hide, Hide Others, Show All and Quit.
- The File, Edit and View menus have the terminal's actions.
- There are a Window menu (Minimize, Zoom) and a Help menu.
- An item for an action of the terminal shows beside it the key of the keymap that has Cmd in it. It changes when `[keys]` and the language change.
- When that key is pressed, the window handles it, not the menu. When the settings page is recording a key, the settings page records it.
- Only when an item is clicked and chosen does the menu have the front window do that action.
- The keys of AppKit's items (Quit, Hide, Minimize) are handled by the menu first.

### Tabs and the Dock

- Automatic tabs are turned off. There are no window tabs of macOS: sessions are switched by the [sidebar](sidebar.md) inside the window.
- When the app is opened from the Dock or the Finder, it opens as the `start` setting says.
- The shape of the title bar is in [Around the terminal](window.md).

### Ending

- Cmd+Q and closing the last window end the app. The sessions live on.
- The windows and panes when the app ends and when it is opened again are in [Panes](panes.md).

## Shell

- bash is not started as a login shell. A login bash ignores `--rcfile`.
- The rc the daemon gives first does what a login shell does (`/etc/profile`, then the first that exists of `~/.bash_profile`, `~/.bash_login` and `~/.profile`) and then puts the integration in.
- The environment of an app started from the Dock has no `LANG` and a short `PATH`.
  - When `LC_ALL`, `LC_CTYPE` and `LANG` are all empty, `LANG` is given the UTF-8 name of the user's locale (`ko_KR.UTF-8`). When the C library does not have that locale, it is `en_US.UTF-8`.
  - `__CFBundleIdentifier`, `XPC_SERVICE_NAME` and `XPC_FLAGS` are removed.
- When there is no `SHELL`, the shell of `getpwuid` is used. When that is missing too, it is `/bin/sh`.
- There is no zsh or fish integration. The shells that have integration are in [Shell integration](shell-integration.md).

## Hot restart

The rules of hot restart are in [Sessions](sessions.md). What differs on macOS:

- The state is handed over not in a memfd but in a file made in the socket folder and deleted at once.
- Installing writes the new app beside the old one and renames it. On Apple Silicon, overwriting a signed binary that is running gets the next exec killed.
- An app that is open does not exec. It starts the newly installed program as a new process and ends, and hands the other windows over with `SUBLINE_TERMINAL_REOPEN` ([Panes](panes.md)). When it cannot be started, the app stays as it is and attaches to the daemon again.

## Where the daemon lives

- A session lives on when its window is closed or the app ends. It ends at logging out and at a reboot (as at a reboot on Linux).
- The daemon is started by the window (the app) or the shell that first needs it. There is no LaunchAgent and no LaunchDaemon.
  - Started from a shell, from the app, or from a LaunchAgent of `gui/` or of `user/`, the daemon is killed at logging out.
  - Only in a daemon started from `user/` (Background) does the Keychain not work.
  - The only way past logging out is a LaunchDaemon installed by root, and that is far from the Keychain and the GUI.
- The daemon is started so that it is its own responsible process (`responsibility_spawnattrs_setdisclaim`).
  - Otherwise macOS asks the app that started the daemon for a privacy permission (the local network). After the app has ended there is nowhere to ask, and it is refused silently.
- In the permission window it appears as `subline-termina` (the daemon). Builds signed with the same certificate keep the permission.
- A permission refused in a session of a daemon that was already running is lifted only by starting the daemon anew. A hot restart is the same process.

The rules common to the platforms are in [Sessions](sessions.md).

## Signing and distribution

- Both moving a built app to another Mac and building on each Mac work. The steps are in [Install](../install.md).
- What is moved is the zip that `tools/package-macos.sh` makes. It holds Apple silicon and Intel in one program, and runs on macOS 13 and later.
- On the Mac that received it, `bash install-app.sh` removes the quarantine mark and installs.
- Building and installing directly is `tools/install.sh`.
- Signing is done with the identity in `SUBLINE_TERMINAL_SIGN` (a self-signed certificate), and is ad hoc without one.
- Neither is Apple's notarisation, so Gatekeeper blocks an app that was received. `install-app.sh` lifts that.
- Whichever way it is signed, the daemon's signing identifier is set to `subline-terminald`. When it is not set, the identifier of a program signed ad hoc has that build's hash added and differs with every build.
- macOS ties privacy permissions to the signature. A build signed with an identity keeps its permissions when it is built again. A build signed ad hoc may not keep them.
- The bundle's `Info.plist` states the reason for using the local network (`NSLocalNetworkUsageDescription`).
- There is no notarisation (Developer ID, paid).

## Opening scripts

- A shell script opened in the Finder runs in a `run` window: `.command` and `.tool`, executables, and sh, bash, zsh, ksh, csh and tcsh scripts.
- The bundle declares itself an app that opens those types. Making it the default app is the user's choice.
- The folder is the folder the script is in.
- Without the execute permission it is run with the shell of its extension (`bash`, `zsh`, `ksh`, `csh`, `tcsh`, and `sh` for the rest).
- When the script ends, the window switches to another session. The daemon [keeps results](sessions.md#a-session-that-ended-by-itself) as for `run`.
- An app started to open a file does not open an empty window.
- perl, python and ruby are not declared.

## Notifications

- When it runs as a bundle, it notifies with UNUserNotificationCenter. Clicking the banner brings the window that shows its session to the front ([Programs](programs.md#notifications-and-the-bell)). The notification keeps the numbers of the window and the session and the session's name, so when every window has closed, the session of that name opens in a new one.
- The notification permission is asked for when the first notification is shown. The banner is shown even when the app is in front.
- When it runs without a bundle (`cargo run`), it notifies with `osascript`.
- When the app is in a temporary folder (`/private/tmp`), macOS does not accept notifications. This has nothing to do with signing.

The rules for showing a notification are in [Programs](programs.md).

## Log

- The messages and the backtrace of a panic of an app whose stderr is not a terminal (one started from the Finder or the Dock) are written to `terminal.log` in the socket folder. When it passes 1 MB it is moved to `terminal.log.old`.

## Tests

- The unit tests and the daemon tests run on macOS too. The window tests are replaced by the core tests (they put events in and look at the state and at what is to be done).
- The macOS window is looked at with a window given `$SUBLINE_TERMINAL_PROBE`. That window opens behind the others and does not take the keyboard, and gives its state and a picture (`png PATH`) over the probe socket ([Testing](../testing.md)).
