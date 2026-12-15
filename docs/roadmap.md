# Roadmap

[← Design](design.md) · [한국어](roadmap.ko.md)

This document collects what is not done yet, and ideas. Choices that are not decided are in [Open questions](open-questions.md), and what was decided against is in [Design](design.md#what-it-does-not-do) and in each topic's document. Proposals not yet decided on are in [Proposals](proposals.md).

## To do

| What | Now |
| --- | --- |
| The pointer shape a program sets (OSC 22) | The window changes only to the shape the core tells (`Effect::Pointer`). A shape sent by a program is not taken ([What programs expect and ask](design/programs.md)) |
| `attach --here` on Windows | It ends with "not here on Windows yet" ([passthrough attach](design/attach-here.md)) |
| Tests of what the Windows setup does with the running daemon | `tools/windows-setup-test.ps1` checks only the update over a daemon of the same build. It does not check a daemon that cannot hand its sessions over, nor a daemon that could not be replaced by the new one ([Windows](design/windows.md#distribution)) |
| Two things without a test | The file path button of the settings page opening the editor, and `language` taking effect when the settings file is read again |
| `attach --here` over ssh | Check that it works and write it in the [Guide](guide.md) |
| Flags (🇰🇷) in bash's input row | In output a flag is drawn as one glyph ([Drawing](design/drawing.md)), but in the row being typed at the prompt it shows as two characters (KR). How that row's cells are laid out needs looking at |
| Shift+arrows in the select mode | In `select-mode` Shift+arrows move the cursor only, as the arrows do. They are to start a selection by characters when there is none, and extend it when there is ([Selecting with the keyboard](design/input.md#selecting-text-with-the-keyboard)) |
| Opening the scrollback in a TUI editor | `open-scrollback` and `open-output` open the file with the program of `open.file` (most often a GUI app) ([Around the terminal](design/window.md)). The user's editor (nvim and others) is to start as a session that covers the pane and open the file at the row being looked at. The editor is not started ahead: handing a file to an editor already running is done differently by each editor (nvim's `--listen` and others), so it would depend on particular programs. If starting is slow, it is measured first |
| `tools/install.sh` on NixOS | Run outside the development environment, the build of `wayland-sys` fails with a pkg-config error. NixOS installs with the flake ([Install](install.md#nixos)). It is to recognise NixOS before building and end pointing at that section |
| CLI tests that run on an old daemon | `cargo test -p subline-terminal` does not build `subline-terminald` again. After the protocol changes, the CLI tests attach to the old daemon and nearly all fail, with messages that do not say why. The testkit is to end saying so when the daemon binary is of another version than the client |
| Measuring the delay from a key to the screen | There is no tool that measures it. `tools/bench.sh` measures only the throughput of large output ([Testing](testing.md#throughput)) |

## Later

- subline integration: a list of sessions in the subline shell. It uses the daemon's list request as it is.
- Pictures: sixel and iTerm2's picture protocol, animated pictures, cropping a picture and `z` ([Pictures](design/pictures.md)).
- Working with Orca ([Working with Orca](design/orca.md)):
  - An Orca plugin, in a repository of its own, not this one. It shows a workspace's sessions (those whose `tree` in `ls --json` is that worktree) in Orca's sidebar, and opens one with `orca terminal create --command "subline-terminal attach --here NAME"`. When the plugin gets the event of a workspace removed, it ends the sessions there in place of the archive script.
- Attaching to another machine's daemon: the daemon opens no network. A window attaches to another machine's daemon socket forwarded by ssh, and the sidebar shows the sessions of several daemons together. What is to be decided first is in [Open questions](open-questions.md#attaching-to-another-machines-daemon).
- To do when there is a use for them: the events' `seq`, the daemon's incarnation id, checking the socket's peer, "not now" for `next-waiting`.

## Ideas

They are not decided, and are not implemented before they are.

Showing a session as busy as soon as another agent has answered its permission request. It stays `waiting` until that tool ends, as [the Claude Code hook](design/status.md#claude-code-hook) tells busy only after it.

Starting another program (a browser and so on) inside subline-terminal and giving its inside (the DOM and so on) to an agent. The directions looked at:

- The terminal holding a window: the terminal's cells cannot hold a GUI window. Drawing a picture in the cells only shows the screen: there is no input and no DOM.
- A browser's inside: the Chrome DevTools Protocol gives the DOM and the page, and Playwright and the MCP servers already give it to an agent. What the terminal would add is little more than tying together which session started which browser.
- Another program's inside: it differs with each program (the accessibility tree AT-SPI, a program's own API). There is no general way.
- subline doing it: subline, being the compositor, is the nearer place from which to give a window's picture, input and accessibility tree to an agent. subline-terminal is the side that joins a session and its window.

Showing what Claude Code's agent teams pass between the leader and a teammate as [messages between sessions](design/flow.md). They pass it through files of Claude Code's own, not through tmux, so the terminal sees none of it. The format of those files is Claude Code's and can change with its version.
