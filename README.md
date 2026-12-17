<p align="center"><img src="tools/io.github.joonhoekim.SublineTerminal.svg" width="112" alt=""></p>

# subline-terminal

a terminal whose sessions outlive its windows

[한국어](README.ko.md) · [Website](https://joonhoekim.github.io/subline-terminal/)

subline-terminal is a terminal emulator for Linux (Wayland), macOS and Windows. A daemon owns the sessions and a window only shows them, so a shell keeps running when its window is closed or the desktop session restarts. Scrolling is by the pixel with inertia, a pinch zooms the view while the columns and rows stay, and the input method (Hangul) is handled by the terminal itself on each platform. It is written in Rust.

## What it is like

<p align="center"><img src="docs/figures/sessions.png" width="98%" alt="A window with the list of sessions at the left: one shown, one building at 58%, one waiting for an answer, one done, one that ended. At the right, the shown session's shell after a test run that failed."></p>
<p align="center"><img src="docs/figures/panes.png" width="49%" alt="A window split into three panes: an editor at the left, a build and a shell stacked at the right, each with a header that names its session."> <img src="docs/figures/commands.png" width="49%" alt="Two panes. In the left one a shell starts a worker session beside it, sends it a line, waits for it to be done and reads what it wrote, all with subline-terminal commands; the right pane is the worker, marked done."></p>

- **Sessions outlive the window.** The daemon keeps each session's shell, screen and scrollback. Closing a window only detaches, and a window opened again shows the screen as it was. Installing a new version hands the sessions to the new daemon (a hot restart, on Linux and macOS), and on Linux they go on after logging out. A reboot ends them. [Sessions and the daemon](docs/design/sessions.md)
- **A list of sessions, and panes.** The sidebar lists the sessions, each with its last lines and what it is doing: busy, waiting for you, done, failed. One key goes to the next session that waits. A window splits into panes, a session in each, and there is no prefix key: the terminal's keys are on Ctrl+Shift, and the rest go to the program. [Sidebar](docs/design/sidebar.md) · [Panes](docs/design/panes.md)
- **Commands for scripts and agents.** Sessions are started, written to, read and waited for from the command line: `subline-terminal new`, `send`, `exec`, `capture`, `wait`. Any program says what it is doing with `subline-terminal status` or an escape sequence, and the sidebar shows it; a hook does that for Claude Code, and `subline-terminal claude` puts the teammates of its agent teams in panes. [`subline-terminal skill install`](docs/guide.md#the-skill-for-agents) teaches Claude Code, Codex and Microsoft FreeHand these commands and the short name `slt`. [Session status](docs/design/status.md) · [tmux compatibility](docs/design/tmux.md) · [What an agent is given](docs/design/agents.md)
- **A harness in panes.** A program starts others in the panes beside it, and what it types into them and reads of them moves along the borders between the panes. [`examples/harness/`](examples/harness/README.md) is an orchestrator to run and to start from, with a script in the place of an agent. [Messages between sessions](docs/design/flow.md) · [A program starting a session beside it](docs/design/beside.md)

<p align="center"><img src="docs/figures/harness.png" width="98%" alt="A window with the list of sessions at the left and four panes. The list has the three members under the orchestrator. The orchestrator lists the members it started and the work it gave each, and the three members are one above another at its right, one done and two at work. A blue mark is on its way along the border to a member."></p>

The principles behind these, and what decides when they conflict, are in [Design](docs/design.md). How it compares with tmux and zellij is in the [Guide](docs/guide.md#compared-with-tmux-and-zellij).

## Why it exists

Of tmux, three commands were needed: `new -s`, `ls` and `attach -t`, because a session must not die with its window. The main use is keeping long-running programs, agents such as Claude Code, Codex and Microsoft FreeHand, alive whatever happens to the window or the desktop session. subline-terminal is those three as a GUI terminal. Not being a terminal inside a terminal, it has no prefix key, and scrolling, pinch zoom, selecting by touch and the input method are its own. It began as a proposal in the repository of [subline](https://github.com/joonhoekim/subline), the same author's Wayland desktop, and is made with the same feel, but it does not depend on subline: it runs on any Wayland desktop, on macOS and on Windows. Panes came later, for those who use it without a tiling window manager.

## Status

A personal, experimental project. The settings format, the commands and the protocol between the daemon and the terminal change without notice. The documents are in English and in Korean. The places to start:

- [Install](docs/install.md): NixOS, Linux, macOS and Windows
- [Guide](docs/guide.md): the commands, the keys, the settings
- [Design](docs/design.md): the principles and a map of the design documents
- [Architecture](docs/architecture.md): the crates and which depends on which, the daemon's and the window's models, where to start reading for a change
- [Testing](docs/testing.md): what to check a change with
- [AGENTS.md](AGENTS.md): rules for agents working in this repository

## Install

Download your platform's package from the [releases](https://github.com/joonhoekim/subline-terminal/releases/latest). No build tools are needed.

| Platform | File | Install |
| --- | --- | --- |
| macOS 13 or later | `subline-terminal-macos-VERSION.zip` | Unpack it and run `bash install-app.sh` in its folder |
| Windows 10 1809 or later | `subline-terminal-windows-VERSION-setup.exe` | Open it |
| Linux (Wayland, glibc 2.35 or newer) | `subline-terminal-linux-ARCH-VERSION.tar.gz` | Unpack it and run `bash install.sh` in its folder |
| NixOS | None | The repository's flake |

The packages are not signed. What to do the first time one is opened, updating, and the Linux distributions supported are in [Install](docs/install.md#installing-from-a-release).

## Build

Rust 1.98 or newer. Linux is Wayland only; macOS is 13 or newer, Windows 10 1809 or newer. On Debian:

    sudo apt install build-essential pkg-config libwayland-dev libxkbcommon-dev libegl1 libgles2
    cargo build --release

On macOS the Xcode Command Line Tools are needed (`xcode-select --install`); on Windows, Rust's MSVC toolchain with the C++ tools of Visual Studio Build Tools, and Git for Windows. On NixOS the repository's `flake.nix` gives the package, and `nix develop` a shell to build in.

`tools/install.sh` builds and installs it on every platform but NixOS, and on Linux and macOS a daemon that is running becomes the new version with its sessions kept. The rest is in [Install](docs/install.md).

Tests are `cargo test`, or `tools/test.py`, which uses all the cores and picks those a change needs ([Testing](docs/testing.md#running-the-tests)). The daemon's tests start a real daemon on a socket of their own; the window's tests start a real window in a headless [subline](https://github.com/joonhoekim/subline), and are skipped where there is none.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE), and [NOTICE.md](NOTICE.md) for trademarks, the software it is built on and the sources of the bundled colour themes.
