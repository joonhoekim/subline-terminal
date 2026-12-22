# Windows

[← Design](../design.md) · [한국어](windows.ko.md)

Supporting Windows must not add too much complexity: it keeps the same shape as the other platforms, without what would be expensive. The behaviour of Linux and macOS is not changed. It runs on Windows 10 1809 and later (ConPTY and AF_UNIX sockets are there from then).

The Windows window is one of the backends that share the core that does not depend on a window. This document says what differs on Windows only, and why. How to install is in [Install](../install.md).

## The window and input

- Win32 is used directly with `windows-sys`. winit is not used. The reason is the same as on [macOS](macos.md): the input method has to be controlled directly.
- The input method is handled with IMM32 (`WM_IME_COMPOSITION`). There is no TSF.
- The terminal draws the text being composed at the cursor's place. The input method's composition window is kept from showing, and the candidate window is put below the cursor.

## Drawing

- It draws with Direct3D 11. It is in the system, so there is no DLL to distribute with the program. When there is no GPU to draw with (a virtual machine, a remote session), it draws with WARP.
- It draws the vertices of the frame the core makes as they are.
- D3D11 and DXGI are COM, so they are called through the `windows` crate. `windows-sys` has no COM interfaces.
- The shaders are compiled at startup with `d3dcompiler_47.dll` (it is in Windows).
- There is no window transparency (`window.opacity`). It needs DirectComposition.
- The frame is drawn in `WM_PAINT`. When many notices come together it draws one frame, and while gliding it draws at every refresh of the display.
- When the GPU device is lost (`DXGI_ERROR_DEVICE_REMOVED`, `DXGI_ERROR_DEVICE_RESET`), the renderer is made anew with the same window and size and it draws again.

## Many windows

- As on Linux, there is a process for each window.
- The taskbar groups the windows of the same executable.

## Executables

| Executable | What it does |
| --- | --- |
| `subline-terminal.exe` | The console program: the commands and the window |
| `subline-terminalw.exe` | The window program: from the Start menu and Explorer it starts the `subline-terminal.exe` beside it with the same arguments, without a console, and ends. The stderr of the program it starts is written to `terminal.log` in the socket folder |
| `subline-terminald.exe` | The daemon |

## Channel

- The daemon and the terminal talk over an AF_UNIX socket (`uds_windows`).
- The socket is `%LOCALAPPDATA%\subline-terminal\sock`. When `SUBLINE_TERMINAL_SOCKET` is set, it is that path.
- The folder's permissions follow those of the user profile.

The rest of the channel is in [Protocol](protocol.md).

## PTY

- ConPTY is used. `tty::windows` of `alacritty_terminal` is wrapped.
- `alacritty_terminal` uses `conpty.dll` and `OpenConsole.exe` when they are beside the executable or on PATH. The system's conhost may filter OSC out (that of 26100 passes them).
- The conhost of 26100 does not pass APC and DCS. With that conhost the pictures a program prints ([Pictures](pictures.md)) do not show, and the XTGETTCAP and DECRQSS queries do not reach the daemon.
- conhost tells the title when it sends the screen, as the console title of that moment. cmd puts the title back to its own when a command ends. So a title that a program which ends soon sets with OSC 0 or 2 under cmd does not come.
- When a session is ended, the shell process is ended at once (`TerminateProcess`) and the ConPTY is closed.
- After the program has ended, conhost sends out the last output. So before telling that it has ended, the output is taken until it goes quiet (for up to 0.5 seconds).
- Queries (DA, DSR, OSC 11) are answered by conhost itself.
- When the daemon is gone, conhost and the shell remain. They are not tied into a job object that ends its processes when it is closed: tied so, even the window programs started from the shell would end.
- Whether the shell is in front is told by whether the shell process has no children.
- Of OSC 7's paths, only those of a drive are read (`/C:/x`, MSYS's `/c/x`).

## Hot restart

- There is no hot restart. Windows has no exec, and there is no way to hand a ConPTY (`HPCON`) over to another process.
- When the installed daemon program differs from the running daemon, the client that attaches asks the daemon to change to the new program.
- When no session is running (ended sessions are not counted), the old daemon ends and the client starts the new daemon.
- When a session is running and the protocol is the same, the old daemon is used as it is. When the protocol differs, the client names the running sessions and says to end them.

The hot restart of the other platforms is in [Sessions](sessions.md).

## Where the daemon lives

- The daemon is started without a console (`DETACHED_PROCESS`) by the window or the shell that first needs it. When the job object of the one that starts it allows, it breaks away from that job object (`CREATE_BREAKAWAY_FROM_JOB`). This is because a terminal may end the processes of its job object as it closes.
- It ends at logging off and at a reboot (as on macOS).
- The daemon starts in `%USERPROFILE%`. If it used the folder of the window that started it as its cwd, that folder could not be deleted.
- It inherits none of the handles of the one that starts it. If it did, whoever reads the output of `new -d` through a pipe would wait until the daemon ends.

## Shell

- The shell is chosen in this order.
  1. `shell` in the settings.
  2. `$SHELL`, when it is a file at an absolute path (Git Bash).
  3. `pwsh.exe`, when it is on PATH.
  4. `powershell.exe`.
- The PowerShell integration gives only OSC 7 (the folder) and OSC 133 (the prompt).
- The PowerShell integration is given after the profile with `-EncodedCommand`. The execution policy does not block it.
- The rc given to bash first reads what a login bash reads, as on [macOS](macos.md). This is because Git Bash's window starts a login shell.
- There is a built-in prompt in bash only.
- A session's environment is that of the client that opened the session. So is the PATH on which `conpty.dll` is looked for.
- The client's `PWD` is not passed.

The rest of shell integration is in [Shell integration](shell-integration.md).

## Touch and the trackpad

The rules common to the platforms are in [Input](input.md).

### Touch screen and pen

- The pointer messages of touch and of the pen (`WM_POINTERDOWN`, `WM_POINTERUPDATE`, `WM_POINTERUP`) are given to the core's `touch_*` as they are. They are not passed to DefWindowProc, so no mouse messages are made.
- A pen that does not touch the screen comes as a mouse.
- The window's press-and-hold feedback and tap feedback are turned off (`SetWindowFeedbackSetting`).
- The window cannot turn off Windows' gesture of swiping in from an edge of the screen.

### Precision touchpad

- DirectManipulation is used. The window has a viewport, and the touchpad contacts of `DM_POINTERHITTEST` are left to that viewport.
- The viewport's transform is turned, as on macOS, into the movement of two fingers (`pan_begin`, `pan_by`, `pan_end`) and the pinch (`magnify_*`). When the scale changes during a movement, it is a pinch from then on.
- When the fingers are lifted, the terminal's scroll physics makes it glide. DirectManipulation's inertia is not turned on.
- The transform is put back every time a gesture ends.
- The viewport is `MANUALUPDATE`, so `Update` is called at every draw while an interaction goes on.
- Time is measured with the performance counter. Message times are in steps of 15 ms, so the speed jumps.
- When DirectManipulation cannot be used, the touchpad comes as wheel deltas.

## Keys

- They are the same as on Linux (based on Ctrl+Shift). The rules for choosing keys are in [Keys](keys.md).
- Win key combinations and Alt+F4 are returned to Windows.
- The right Alt is neither Meta nor Ctrl+Alt (AltGr), and types the characters Windows makes (like the right Option of macOS).
- A key pressed with Ctrl or the left Alt is read as the character the keyboard layout gives with Shift alone kept. When that is not ASCII (Hangul, Cyrillic), it is read as the character of the US keyboard layout.
- On a Hangul keyboard layout, when a key that types no character (an arrow key, Enter, Esc, Tab and the like) or a key pressed with Ctrl or the left Alt comes during composition, the window has the input method commit the composition (`CPS_COMPLETE`), sends that text and then sends the key. Backspace is used by the input method to delete the composition.
- Other input methods (Japanese and the like) use such keys to choose a candidate during composition. A key the input method took is left to the input method, and only a key it did not take is sent, after the composition is committed.

## Distribution

- It is moved to another PC as a zip (with `install.ps1` in it) and as a setup.exe of Inno Setup (`tools/package-windows.sh`). They are for x64, and are not signed. The steps are in [Install](../install.md).
- SmartScreen asks once, the first time.
- `install.ps1` removes from the installed programs the mark that they came from the internet.
- The C runtime is put in the executables.
- A running daemon is not ended when the programs are overwritten.
  - setup.exe does not use the Restart Manager. Using it would end the daemon and the sessions.
  - A running program is renamed to `.old` and so moved out of the way.
  - After the programs are changed, `subline-terminal daemon restart` is called. A daemon without sessions is replaced by the new daemon, and a daemon with running sessions stays as it is ([Hot restart](#hot-restart)).
- Before it changes the programs, the installation asks what the running daemon is ([Install](../install.md#the-running-daemon)). setup.exe differs from `install.ps1` in the following.
  - When a daemon that cannot hand its sessions over is running, it asks whether to end that daemon and its sessions. When the answer is not to end them (an installation that shows no message box does the same), it installs nothing and ends.
  - When the daemon cannot be replaced by the new daemon after installing, it says so with a message box and in the installation log. It does not say so with the exit code.
  - When it cannot ask what the daemon is, it writes that in the installation log and installs.
- When what setup.exe installed is removed, the programs running from that folder (windows and the daemon) are ended together with their children (shells), and that folder is taken out of the user's PATH. When they are running, it asks first. The settings and the logs are left.

## Opening links

These are the rules when `open.url` and `open.file` are empty ([Input](input.md)). A link does not run a program.

- Only `http`, `https` and `mailto` addresses are opened by Windows (the browser, the mail program). Other addresses are not opened.
- A file is opened with Notepad. It is not run even when it is an executable.
- A folder is opened with Explorer.
- A command the user set in `open.url` or `open.file` is run as it is.

## Other things

- Cascadia Mono and Consolas are among the candidates for the default font, in this order. When a font earlier in the list of candidates is installed, that one comes first ([Drawing](drawing.md)).
- The line ends of text put on the clipboard are CR LF. They are changed to LF when it is read.
- A window given the probe opens behind the others with `WS_EX_NOACTIVATE`. It does not take the keyboard.
- The system's title bar is left as it is, and the topbar is drawn below it.
- The title bar is given the theme's background and text colours. Windows 11 uses those colours as they are. Windows 10 follows only dark or light, and the border's colour stays as it is.
- The executables and the window class are given an icon. A button pinned to the taskbar changes only when it is pinned again.

## What it does not have

- Reading a program's folder. There is nothing like `/proc`, so only OSC 7 is used.
- Hot restart ([Hot restart](#hot-restart)).
- The trackpad's two-finger double tap (`smart_magnify`).
- Notification banners. In their place the taskbar button flashes when the window is not in front. Putting up banners and hearing their clicks needs a Start menu shortcut with an AppUserModelID and a registered COM server to be installed.
- The primary selection. A middle click pastes the text last selected in that window ([Input](input.md)).
- Window transparency.
- `attach --here` ([passthrough attach](attach-here.md)).
- tmux compatibility and `subline-terminal claude` ([tmux compatibility](tmux.md)).
- The name of a program started from a shell. Only the program of a session started with a program is known ([Programs](programs.md)).

## Tests

- The unit, daemon and core tests run on Windows. The window is checked by hand, with a picture taken through `$SUBLINE_TERMINAL_PROBE` ([Testing](../testing.md)).
