# Shell integration

[← Design](../design.md) · [한국어](shell-integration.ko.md)

Shell integration is a script that makes the shell tell the terminal the boundaries of prompts and commands (OSC 133) and the current folder (OSC 7). The daemon adds it after the user's shell startup file when it starts a session's shell. Going to the previous and next prompt, copying a command's output, the command history, `exec` and telling when a command ends work only with it.

The daemon does not remember a command's result separately. It puts the place of a prompt and a command's result into the terminal's cells as marks, so they pass through the scrollback, the reflow of lines and a hot restart with the cells.

## Which shells have it

| Shell | Integration |
| --- | --- |
| bash | Prompt marks, the folder, a command's start and end (exit code, time taken), the built-in prompt, drawing the prompt again, taking it along over ssh |
| PowerShell | On Windows, prompt marks, the folder, a command's end (exit code), and a command's start when PSReadLine is there. [Windows](windows.md) |
| zsh, fish | Not there |

- The integration is added only when the session's shell is bash (its file name is `bash`) and is started without arguments. On Windows it is also added to PowerShell (`pwsh`, `powershell`). When the settings' `shell` gives arguments, it is not added.
- It is not added to a session given a program (`run`, changing the program) ([Sessions and the daemon](sessions.md)).
- bash is given, with `--rcfile`, a file the daemon wrote in the socket folder. That file reads the user's `~/.bashrc` first and the integration after it. On macOS and Windows it first reads the files a login bash reads, in place of `~/.bashrc` ([macOS](macos.md)).
- The script accepts `TERM_PROGRAM=subline-terminal+kitty` and the earlier `subline-terminal` value, which the ssh wrapper still uses.
- A command's start (`133;C`), the time taken and drawing the prompt again work only in bash 5 or later. An older bash (macOS's `/bin/bash` 3.2) tells the prompt marks, the folder and a command's exit code.
- An old bash has no PS0, so the time a command started is not known. Whether a command ran is known by whether the prompt's command number (`\#`) differs from the previous prompt's, and only when it differs is `133;D;code` written before the prompt. It is not written after an empty line or a line discarded with Ctrl-C.
- `subline-terminal shell-integration bash|powershell` prints the integration script.
- In a shell without the integration, the folder is known as the shell process's current folder ([What programs expect](programs.md)), and the features that rely on prompts and commands do not work.

## Prompt marks

- A prompt mark is a link of its own (OSC 8, `subline-terminal:prompt`) that the daemon opens after `133;A` in the PTY's output and so puts into the prompt's cells. The `133` itself is left in the stream as it is.
- So it stays with the cells through the scrollback, the reflow of lines and a hot restart.
- It does not show as a link in the window.
- The mark is opened at the first character after `133;A` (this keeps a prompt that starts with a newline from leaving its mark in no cell).
- The mark is closed when the next `133` comes or when that line ends with a newline (LF). Of a prompt of several lines, only the first line that has characters is marked.
- It is not closed at a CR. readline writes a CR where a prompt wider than the terminal goes on to the next row.
- A prompt wider than the terminal, over several rows, is still one prompt. Only the row where the mark starts counts as a prompt.
- When the prompt is of several lines, the text typed after `133;B` is marked separately (`typed`). This mark is closed at a newline (LF).
- The typed text is read not from the marked cells but from the column where B came (`at=`) in the first marked row: readline sometimes prints the prompt's last line again while the mark is open.
- The mark has the prompt's number (`n=`). It is used to recognise the command that `exec` typed ([Between the daemon and the terminal](protocol.md)).
- A prompt at which nothing was typed has no output.

## A command's result

- The daemon measures the time from the shell integration's `133;C` to `133;D`. A D that came without a C has no time taken.
- The exit code (`133;D;code`) and the time taken go in the mark link of the next prompt (`status=`, `ms=`).
- A command that has no next prompt yet is running.
- How the command history panel shows this is in [Around the terminal](window.md).

## The built-in prompt

- At every prompt the bash integration runs `subline-terminal prompt --status N --duration MS` and writes PS1. When the answer is empty, bash's prompt is used.
- The time taken that is passed to the prompt is measured by bash with an arithmetic expansion in PS0. The DEBUG trap is not used.
- The daemon does not replace the prompt in the output: readline counts the prompt's width itself, and the cursor would be in the wrong place.
- What makes the prompt is not detected; a setting sets it: `prompt.theme`, default `shell` (the shell's prompt as it is).
- The built-in prompt works in bash only.

### When the theme changes

- When the theme changes, the window sends `Request::RedrawPrompts`.
- Of the sessions that have not ended, the daemon sends the key that draws again (`REDRAW`, `CSI 57400 ~`) only to a session that meets both of the following.
  - The shell is in front (`tcgetpgrp`. On Windows, when the shell has no child process).
  - The last prompt carried the `133;A;redo` mark.
- That key is a readline macro and does not stay in the history. The line being typed is put away and put back at the new prompt.
- While a command is being continued on a further line (PS2), the key does nothing. No empty line goes into the command being typed, and the session changes from its next prompt. Whether a line is being continued is known from a variable that is set when bash expands PS2. The daemon cannot tell this state, so it answers that session as one drawn again at once.
- A session that is still drawing its prompt again when the theme changes once more is sent the key again after that prompt, and is answered as one drawn again at once. The prompt being drawn may be of the theme before.
- The other sessions change from their next prompt.
- The daemon answers with the names of the sessions drawn again at once, of the sessions that will change from their next prompt, and of the sessions without prompt marks (`Notice::Redrawn`), and the settings page shows them.

## Telling when a command ends

- When a command of the shell (C to D of OSC 133) ends after taking 1 second or more, the daemon tells the session's name, the command's text, the exit code and the time taken (`Notice::CommandEnded`).
- It goes to the window that is the session's `owner`, and when no window shows the session, to the windows subscribed to the list.
- The window puts up as a notification only one that took `notify.command_after` seconds (default 30, 0 turns it off) or more.
- When the window that has the focus shows that session in its focused pane, it is not put up.
- The notification's title is the session's name, and its text is `command · ✓ or ✕ code · time taken`. When the exit code is 0 or missing, it is `✓`.
- It does not work for what happens inside a full-screen program, nor in a shell without the integration.

## The remote shell's integration

- When the setting `shell_integration.ssh` (default off) is on, `SUBLINE_TERMINAL_SSH=1` goes into the environment of a new session, and the bash integration defines a function `ssh`.
- Only for `ssh [options] HOST` typed at the terminal (with no remote command) does it call `ssh -t … 'COMMAND'` in its place.
- COMMAND is printed by `subline-terminal shell-integration ssh`.
  - When the remote has bash and base64, it starts an interactive bash given `TERM_PROGRAM=subline-terminal` and the integration script as its rcfile.
  - Otherwise it starts the login shell (`$SHELL`, or `sh` without one) as it is.
- The script goes in the command line as base64, and nothing is written on the remote.
- The remote bash first reads the files a login bash reads.
- The cases in which the real `ssh` is called as it is:
  - When there is a remote command.
  - When there is `-N`, `-T`, `-f`, `-W`, `-G`, `-V`, `-Q`, `-O` or `-s`.
  - When standard input or output is not a terminal.
  - When `ssh -G` shows a `RemoteCommand`.
  - When no host is found in the arguments.
  - When `subline-terminal shell-integration ssh` printed nothing.
- What works on the remote: the previous and next prompt, copying output, the command history, `exec`, telling when a command ends.
- The built-in prompt themes do not work when the remote has no `subline-terminal` (the remote's prompt as it is).
- A folder that another host told (OSC 7) is not taken as the session's folder: the daemon compares the host name with this machine's. When the host is empty or `localhost`, or the name up to the first dot is the same as this machine's, it is this machine's.
