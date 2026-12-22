# Roadmap

[← Design](design.md) · [한국어](roadmap.ko.md)

This document collects what is not done yet, and ideas. Choices that are not decided are in [Open questions](open-questions.md), and what was decided against is in [Design](design.md#what-it-does-not-do) and in each topic's document. Proposals not yet decided on are in [Proposals](proposals.md).

## To do

| What | Now |
| --- | --- |
| Waiting for input in the Find window test | In `finding_goes_to_each_match_and_esc_stops`, the search returned four matches for `needle` before the final character of `needle-` arrived. Wait for both the query and the match count. |
| Cancelling a queued command | After SIGTERM was sent to a `lock` process last seen waiting, it exited with status 143 but two test servers kept their ports open. Check cancellation just before and after acquisition with a runner that starts child processes. Make it clear whether the command started and which processes can outlive the lock. |
| More image formats | Check SVG rendering with external resources disabled and bounded memory. Evaluate AVIF and HEIC decoders on each supported platform. Leave unsupported links available to the program. |
| Image links in narrow panes | When there is no free space next to a link or below it, the link stays visible on its own. Explore a temporary preview on hover or long press without changing the program's grid. A label alone needs the program to supply the destination through OSC 8. |
| Image previews behind a multiplexer | Some programs check the graphics protocol in `TERM_PROGRAM` without querying the terminal. Direct sessions and slc can display the preview. Check whether the program can place, move and remove pictures inside one pane before advertising the same capability through a multiplexer. |
| Shift+Enter through remote shells and multiplexers | The foreground program name helps distinguish chat prompts from editors on the alternate screen. Check which keyboard modes survive ssh and tmux, especially when the local session only sees the wrapper. Verify that a line break stays in the draft and that Enter still submits. |
| Serialise daemon startup across clients | When two clients start a daemon at once, both can find the socket unused before one removes the other's newly bound socket. Protect the check, removal and bind together in the daemon. A lock in one client cannot cover other clients such as slc. |
| Attach a byte stream by session ID | Loom selects a session by ID, but `AttachBytes` takes a name. If the name is reassigned between listing and attaching, checking the ID after attachment prevents input reaching the wrong session but comes too late to prevent a resize. Check the ID in the daemon before transferring ownership. |
| The pointer shape a program sets (OSC 22) | The window changes only to the shape the core tells (`Effect::Pointer`). A shape sent by a program is not taken ([What programs expect and ask](design/programs.md)) |
| `attach --here` on Windows | It ends with "not here on Windows yet" ([passthrough attach](design/attach-here.md)) |
| Tests of what the Windows setup does with the running daemon | `tools/windows-setup-test.ps1` checks only the update over a daemon of the same build. It does not check a daemon that cannot hand its sessions over, nor a daemon that could not be replaced by the new one ([Windows](design/windows.md#distribution)) |
| Two things without a test | The file path button of the settings page opening the editor, and `language` taking effect when the settings file is read again |
| `attach --here` over ssh | Check that it works and write it in the [Guide](guide.md) |
| Flags (🇰🇷) in bash's input row | In output a flag is drawn as one glyph ([Drawing](design/drawing.md)), but in the row being typed at the prompt it shows as two characters (KR). How that row's cells are laid out needs looking at |
| Shift+arrows in the select mode | In `select-mode` Shift+arrows move the cursor only, as the arrows do. They are to start a selection by characters when there is none, and extend it when there is ([Selecting with the keyboard](design/input.md#selecting-text-with-the-keyboard)) |
| Opening the scrollback in a TUI editor | `open-scrollback` and `open-output` open the file with the program of `open.file` (most often a GUI app) ([Around the terminal](design/window.md)). The user's editor (nvim and others) is to start as a session that covers the pane and open the file at the row being looked at. The editor is not started ahead: handing a file to an editor already running is done differently by each editor (nvim's `--listen` and others), so it would depend on particular programs. If starting is slow, it is measured first |
| Measuring the delay from a key to the screen | There is no tool that measures it. `tools/bench.sh` measures only the throughput of large output ([Testing](testing.md#throughput)) |

## Visual design experiments

In a full-screen program such as slc, the last row can be a coloured status bar. The window padding and the pixels left below the last whole row form a strip under it. Try extending the bar's background to the window edge without changing the text grid or the pointer targets.

The aim is a terminal that stays comfortable over long sessions and is a pleasure to open every day. Keep the current window as a reference. Vary not only colour but also type, spacing and how the window shows the status of sessions and panes.

Compare designs side by side in [Design Lab](testing.md#design-lab). One session list might use a pixel font and small indicator lights like a workstation. Another might set session names in a serif face and arrange them like the contents page of a book.

Change drawing and layout as each design needs. Choose the next experiment from feedback after using the design and from what the changes make possible. Share code once several designs show what they need in common.

## Later

- subline integration: a list of sessions in the subline shell. It uses the daemon's list request as it is.
- Pictures: animated pictures, cropping a picture and `z` ([Pictures](design/pictures.md)).
- Verify [picture previews](design/pictures.md) from captured commands in native macOS and Windows sessions, including a session connected through slc.
- [Web pages](guide.md#web-pages) in remote sessions and resuming work after scrolling away. Keep web tools independent of the terminal and the harness. Compare buffer sharing on Linux with the cost of decoding browser frames.
  - Check half-height inline pages, resizing, folding and restoring edits on native macOS and Windows. Check click positions after expanding a static page with `Reply`.
  - Verify keyboard focus on those platforms after `Send` and `Cancel`, including the return to the terminal with Esc.
- Working with Orca ([Working with Orca](design/orca.md)):
  - An Orca plugin, in a repository of its own, not this one. It shows a workspace's sessions (those whose `tree` in `ls --json` is that worktree) in Orca's sidebar, and opens one with `orca terminal create --command "subline-terminal attach --here NAME"`. When the plugin gets the event of a workspace removed, it ends the sessions there in place of the archive script.
- Several machines' daemons in one sidebar: with `remote` one window attaches to one machine. One window's sidebar shows the sessions of several daemons together. The way of now is in [Sessions on another machine](design/remote.md), and what is to be decided first in [Open questions](open-questions.md#attaching-to-another-machines-daemon).
- To do when there is a use for them: the events' `seq`, the daemon's incarnation id, checking the socket's peer, "not now" for `next-waiting`.

## Ideas

They are not decided, and are not implemented before they are.

A program can report several tasks in one session. The daemon drops [OSC 7501](design/status.md#osc-7501) reports with an `id`, so a client can only list agents with separate sessions. It could expose these tasks under their session and keep the session’s own status and input unchanged.

A user may prefer to delegate through `slc task` in slc and open a neighbouring pane in a terminal window. Both can show the same session. Consider how a program in that session could read the user's preference and keep using the same method for work in progress as windows open and close.

An optional workspace window could reuse the terminal's themes, input and panes. Each worktree would keep its own tabs for terminal layouts, files and diffs. A session tree can span worktrees, so switching worktrees would restore the selected tab and focus independently of the session hierarchy. The ordinary terminal window would keep its sidebar and have no tabs.

Showing a session as busy as soon as another agent has answered its permission request. It stays `waiting` until that tool ends, as [the Claude Code hook](design/status.md#claude-code-hook) tells busy only after it.

Seeing another machine's sessions from a phone. So that the app is not tied to the protocol's version, it gets the sessions and their status from the JSON that keeps a promise between versions (`ls --json`, `events`) and the screen from the bytes of `attach --here`. It is told of a session that waits for input and answers it there. What works now and the ways to attach are in [Sessions on another machine](design/remote.md).

Starting another program (a browser and so on) inside subline-terminal and giving its inside (the DOM and so on) to an agent. The directions looked at:

- The terminal holding a window: the terminal's cells cannot hold a GUI window. Drawing a picture in the cells only shows the screen: there is no input and no DOM.
- A browser's inside: the Chrome DevTools Protocol gives the DOM and the page, and Playwright and the MCP servers already give it to an agent. What the terminal would add is little more than tying together which session started which browser.
- Another program's inside: it differs with each program (the accessibility tree AT-SPI, a program's own API). There is no general way.
- subline doing it: subline, being the compositor, is the nearer place from which to give a window's picture, input and accessibility tree to an agent. subline-terminal is the side that joins a session and its window.

Showing what Claude Code's agent teams pass between the leader and a teammate as [messages between sessions](design/flow.md). They pass it through files of Claude Code's own, not through tmux, so the terminal sees none of it. The format of those files is Claude Code's and can change with its version.

`wait --since now`, or a mark that `wait` itself can print. A lead that has just read a member's report and sent it nothing new wants to wait only for states after this moment, but `--since` takes only what `send --mark` printed, and `--since now` is refused as "not a mark". `--next` comes close, but it is not the same when a member changes state between the read and the wait.
