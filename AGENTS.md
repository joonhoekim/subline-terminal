# AGENTS.md — rules for agents working in subline-terminal

[한국어](AGENTS.ko.md)

When the user says `slt`, they mean `subline-terminal`. Use `subline-terminal` in the shell.

## Read first

- [Design](docs/design.md): the principles and a map of the design documents by topic. What the design documents say is the current behaviour.
- [Architecture](docs/architecture.md): the crates and which depends on which, the daemon's and the window's models, where to start reading for each kind of change.
- [Testing](docs/testing.md): what to run for which change, how to use the tools.
- [Open questions](docs/open-questions.md): what is not decided yet. Do not decide what is here on your own. Leave the simplest behaviour with a `TODO(미결)`, or ask the developer.
- [Roadmap](docs/roadmap.md): what is not done yet, and ideas.
- [Guide](docs/guide.md), [Install](docs/install.md): the documents the user reads. Change them together with the behaviour.
- [Releasing](docs/releasing.md): the rules for numbering versions, the order in which a release is made, the release workflow.
- `local/` (ignored by git): when it is there, `local/dev.md` holds what is particular to that machine (access, procedures for each device, the commit author and pushing, how to call the developer, what to check on a device).

## Structure

| Crate | Binary | What it does |
| --- | --- | --- |
| `crates/proto` | — | What the daemon and a client must agree on. The protocol (the messages and `VERSION`, the messages that two different versions share, postcard frames with their length in front, the format of a layout handed over, the mark of a picture's cell), the socket path, a client's connection (attaching to the daemon, starting it, asking for a hot restart), attaching to another machine's daemon through ssh (the relay, `proxy`), the environment given to a session, the rules for reading a command line into words and finding a program on PATH, finding the links, addresses and file paths on a screen (`links.rs`), removing the place from a picture (`photo.rs`), session name choices, the shell integration scripts |
| `crates/daemon` | `subline-terminald` | Owns the sessions. The table below |
| `crates/surface` | — (package `subline-terminal-surface`) | Interaction with a terminal screen independent of the window and renderer. Keys and paste (`keys.rs`), mouse reports and wheel routing (`mouse.rs`), taking characters that show nothing out of a paste (`hidden.rs`), selection and copy (`selection.rs`), scroll motion, history and vertical scrollbar geometry (`scroll.rs`), picture cell coordinates (`picture.rs`), glyph clusters and shaping (`glyphs.rs`, `font.rs`), palette (`palette.rs`), cell shapes and decorations (`boxes.rs`, `decoration.rs`) |
| `crates/core` | — (package `subline-terminal-core`) | The core that does not depend on a window. A library that uses no crate of a window system or of the OS. The table below |
| `crates/terminal` | `subline-terminal`, on Windows `subline-terminalw` | The binary. `main.rs` only reads the command line and passes it on. The commands that open no window are in `cli/`, each platform's window in `platform/`. The table below |
| `crates/gateway` | `subline-terminal-gateway` | The page in a phone's browser (`serve`, [the design](docs/design/web.md)). It reaches the sessions by running `subline-terminal`'s commands, and does not use the daemon's protocol. The server (`server.rs`), the checks of a request (`access.rs`), the devices and links (`store.rs`), running the commands (`terminal.rs`), files from a device (`files.rs`), new work through `slc` (`work.rs`), the page (`page/`) |
| `crates/testkit` | — | What the tests share: waiting until a state is reached, temporary folders, installing a new version, a daemon for each test and its client (`daemon::{Daemon, Client}`), a stub daemon that passes for a daemon of another protocol (`stub_daemon`, the example `stub-daemon`) |

`crates/daemon`:

| What it does | Where |
| --- | --- |
| A session (what stays when the program changes) and its program (the PTY's process, the terminal its output is read into, the text typed and not sent, the processes of the agent whose hook told of it), starting a shell, where new output begins when the user is back, recognising an end for lack of memory, the locks on what the threads share | `session.rs`, `program.rs`, `draft.rs`, `agent.rs`, `shell.rs`, `returning.rs`, `memory.rs`, `ids.rs`, `sync.rs` |
| The PTY, the loop that reads the PTY into `alacritty_terminal::Term` | `pty.rs`, on Windows `pty_windows.rs`, `event_loop.rs` |
| Recognising in the output what the parser drops (notifications, status, prompts), the answers to queries, pictures | `output.rs`, `scan.rs`, `answers.rs`, `pictures/` |
| Cutting the screen, reading lines as text (prompts, the command history, the last lines), finding in the history, a client attached by bytes | `screen.rs`, `text.rs`, `find.rs`, `tap.rs` |
| Clients and sessions, what requests and events do to them, starting beside and asking a window for its layout, the layouts of closed windows, the locks and the permission requests clients hold | `daemon/`, `server.rs`, `layouts.rs`, `locks.rs`, `permissions.rs` |
| Hot restart: the format of the state handed over and the exec, the bytes that draw a terminal again | `hot_restart/`, `daemon/hot_restart.rs`, `dump.rs` |
| The daemon tests (one file for each topic, what they share in `helpers.rs`) | `tests/sessions/` |

`crates/core`: takes input, changes state, and produces what the window must do as `Effect`s and what is to be drawn as a frame.

| What it does | Where |
| --- | --- |
| The state of one window (`View`): the panes, the views kept for each tree, the connections to the daemon, the sidebar, keys, pointer and fingers, scrolling, the panels that cover, the context lines, the marks of what passes between panes, the values the probe reads. The core tests are in `view/tests/`, one file for each topic | `view/` |
| The layout of the panes: the layout mode and the tree, working out the rectangles, the way from one pane to another along the borders, docking, the format of a layout handed over and kept. Knows nothing of `view/` | `panes/`, `rect.rs` |
| Making a frame into vertices, the glyph atlas | `scene/` |
| Text and drawing: fonts, topbar icons, pictures, colours and colour themes (`crates/core/colors/`), drawing the terminal's own screens in cells | `style.rs`, `font.rs`, `boxes.rs`, `picture.rs`, `palette.rs`, `color_themes.rs`, `tui.rs` |
| Input: the terminal's actions and default keys, scrollbar layout, hints, the programs that open links, find | `bindings.rs`, `scrollbar.rs`, `hints.rs`, `opener.rs`, `find.rs` |
| The terminal's own screens: the list of sessions and the pages that cover the window, the settings page, help, the command palette and the machines it offers, menus, the words of the screens | `picker/`, `settings/`, `help.rs`, `command_palette.rs`, `machines.rs`, `context_menu.rs`, `lang/` |
| The settings file and its schema, the enums of a setting's named values | `config.rs`, `edition.rs`, `choice.rs` |
| The rules the window and the CLI share: guessing a session's status, the order of the sessions as a tree, what a window opens with and its command line, the git work tree, the built-in prompt and its themes (`crates/core/themes/`), reading a command line's options | `activity.rs`, `tree.rs`, `start.rs`, `options.rs`, `worktree.rs`, `prompt.rs` |
| What the platforms' windows do alike: the thread that reads the daemon's notices, starting a program that runs apart from the window, the probe server, a window's default and minimum sizes | `window.rs`, `window/` |

`crates/terminal`:

| What it does | Where |
| --- | --- |
| The commands that open no window: making, reading and ending sessions, status (`ls --json`, `status`, `say`, `peers`, `wait`), answering agents' permission requests (`permissions`, `answer`), agent handover notes (`msg`), `hook`, `skill`, `config`, `prompt`, tmux compatibility, `attach --here`, starting beside, `layout`, the open windows (`windows`), `remote` (another machine's daemon through ssh) | `cli/` |
| The Wayland window (smithay-client-toolkit), GLES, text-input-v3, the clipboard, pointer shapes, the touchpad's pinch, fractional scale, notifications and the desktop's light or dark mode (D-Bus, `zbus`), opening a link in the desktop's app | `platform/linux/` |
| The AppKit window (objc2, many windows in one process), Metal, the input method client, the menu bar, notifications | `platform/macos/` |
| A terminal view in another macOS host and its local daemon connection | `lib.rs`, `platform/macos/{embedded,local}.rs` |
| The Win32 window, Direct3D 11, IMM32, the clipboard, the precision touchpad | `platform/windows/` |
| The CLI tests and the window tests (one file for each topic), the window tests' harness (`rig.rs`) | `tests/cli/`, `tests/window/` |
| [Design Lab](docs/testing.md#design-lab), comparing the same sample sessions with the macOS window's renderer | `examples/design-lab/`, `tools/design-lab.py` |

`site/` is not a crate. It renders the repository's Markdown as a website ([`site/README.md`](site/README.md)).

`skills/` is not a crate. It holds the skill that teaches an agent the commands (`skills/subline-terminal/SKILL.md`), which the binary embeds and `subline-terminal skill` prints and installs ([What an agent is given](docs/design/agents.md)).

`.agents/skills/slt-goal/` is the project skill for pursuing a goal in the current conversation. Its Python helper asks for fresh advice in a subline-terminal session and counts the worker's decisions ([Guide](docs/guide.md#continuing-towards-a-goal)). Test it with `python3 tools/goal-test.py`.

`examples/` is not a crate. It holds programs that use the commands, to run and to start from. `examples/harness/` is an orchestrator that starts members in the panes beside it ([`examples/harness/README.md`](examples/harness/README.md)), and a CLI test runs it. `examples/orca/` is a session that shows Orca's agents and Orca's archive script that ends a workspace's sessions ([`examples/orca/README.md`](examples/orca/README.md)), and CLI tests run them.

The tables are written by what each part does. Change them when the structure changes.

When changing the protocol (the messages of `crates/proto`):

- Raise `proto::VERSION`. Raise it at every step that changes the protocol, so that two builds whose enums differ do not attach with the same version.
- A new variant goes at the end of its enum.
- A client and a daemon of different versions share four messages only: `Request::Hello`, `Request::HotRestart`, `Notice::Hello`, `Notice::Error`. A new client uses them to hot restart a daemon of an earlier version, so these four are at the front of their enums and have the same place and fields in every version since the first protocol published (`compat::BASELINE`). The tests of `crates/proto` fix those bytes ([Between the daemon and the terminal](docs/design/protocol.md)).
- Run [the test of a hot restart from an earlier version](docs/testing.md#hot-restart-from-an-earlier-version).

When changing the state a hot restart hands over (`hot_restart/` of `crates/daemon`), follow [the rules of the format](docs/design/sessions.md#the-format-of-the-state-handed-over) and run the same test.

## Build and test

- The build is `cargo build`, the tests are `tools/test.py`. It runs only the tests that what was changed can break, and `quick`, `sessions`, `window` and `full` pick a level ([Running the tests](docs/testing.md#running-the-tests)). Rust's version is `rust-version` in `Cargo.toml`.
- For pushes to `main` and for pull requests, CI (`.github/workflows/ci.yml`) runs the format check, clippy and the tests on Linux, macOS and Windows ([Testing](docs/testing.md#ci)).
- Warnings stay at 0. Code that is not used is removed, not kept with `allow(dead_code)`. There are two exceptions: the window tests' harness (`#![allow(dead_code)]` in `crates/terminal/tests/window/rig.rs`: each test uses a different part of it), and `#[cfg_attr(not(test), allow(dead_code))]` on a single item that only tests call. It is not put on a whole crate or module.
- The `pub` of `crates/core` is only what the binary uses. `python3 tools/core-surface.py` fails when it finds a `pub` item that `crates/terminal` does not use. What is used only inside the core is `pub(crate)` or narrower.
- The core does not depend on a crate of a window system or of the OS. Work that needs one is given to the window as an `Effect`.
- Tests wait for a state, not for a time. They ask again at short intervals until the value expected is there (failing after 10 seconds) and do not sleep a fixed time. A test skipped because its environment is missing prints that it is skipped.
- Writing a test ([What the tests keep to](docs/testing.md#what-the-tests-keep-to)):
  - One test checks one behaviour, in the lowest layer it shows in: a window test only for what a real window alone shows.
  - It runs beside others, as a process (nextest) and as a thread (`cargo test`). Its folder and socket come from `testkit` (`Scratch`, `Daemon`), which gives another at each call. A static, an environment variable and the current folder are shared under `cargo test`.
  - Every wait has an end, one on a thread or a socket of the test's own too (a read timeout, `recv_timeout`). Without it a failure is a run that hangs.
  - A state read once may be the one before the last input. Wait for the state the input leads to, and only then compare.
  - With all cores in use the longest test sets the time. Look into one that takes over 3 seconds: most often it draws a whole page for each cell, copies a debug build, or waits out a time that could be set shorter.
  - A test that fails now and then is not run again until it passes. Find whether the test or the program is wrong: the cause is often a real race in the program.
- Do not touch the daemon and the sessions that are in use. Tests and tools use a daemon on a socket of their own (`SUBLINE_TERMINAL_SOCKET`).
- What to run for what was changed (the details are in [Testing](docs/testing.md)):

  | What was changed | What to run |
  | --- | --- |
  | Anything | `tools/test.py` while working, `tools/test.py full` before a commit, `cargo fmt --check`, [clippy](docs/testing.md#clippy) |
  | The `pub` of `crates/core` | `python3 tools/core-surface.py` |
  | Code the platforms share (`crates/core`, `surface`, `proto`, `daemon`, `cli/` of `crates/terminal`) | All three targets with [`tools/clippy.sh`](docs/testing.md#clippy) |
  | The Linux window (`platform/linux/`), behaviour seen in a window | [The window tests](docs/testing.md#window-tests) (`tools/test.py window`; they need a headless subline and print that they are skipped without one) |
  | The macOS and Windows windows | Take a picture with `png PATH` in [a probe window](docs/testing.md#probe) and look at it; on macOS also the window tests, of which those that need only the probe run there |
  | The protocol, the state a hot restart hands over | [The test of a hot restart from an earlier version](docs/testing.md#hot-restart-from-an-earlier-version) |
  | Drawing (text, prompt themes, layout) | A screenshot with [`tools/shot.sh`](docs/testing.md#screenshots) |
  | The path large output takes (reading the PTY, interpreting, sending the screen) | [`tools/bench.sh`](docs/testing.md#throughput) |
  | Keys that AppKit takes first on macOS | [`tools/macos-keys.sh`](docs/testing.md#keys-on-macos) |
  | The install scripts, the packages | `tools/install-test.sh` and [Checking an installation](docs/testing.md#checking-an-installation); for the Windows setup, `tools/windows-setup-test.ps1` |
  | The version, the release scripts (`tools/release*.sh`), the Linux package, the release workflow | [`tools/release-test.sh`, `tools/package-linux-test.sh`, a dry run](docs/testing.md#releases) |
  | What shows in the README's figures (`docs/figures/`) | Take them again with [`tools/figures.sh`](docs/testing.md#the-readmes-figures) (macOS) |
  | The commands the example harness uses, `examples/harness/` | `tools/test.py sessions -- the_example_harness` ([The example harness](docs/testing.md#the-example-harness)) |
  | The commands the Orca examples use, `examples/orca/` | `tools/test.py sessions -- the_example_orca` ([The examples for Orca](docs/testing.md#the-examples-for-orca)) |
  | The documents (adding, moving, links), `site/` | The build and check of the [Website](docs/testing.md#website) |

- Do not depend on subline. There is no code that needs subline to be running (only the window tests use a headless subline, and they are skipped without one).
- Do not hardcode paths (`/usr/...`) or commands of one distribution.

## Working rules

- Commit at each step, and look at the staged diff before committing.
- Commit messages are written in English. The subject is `Area: what is now true` (for example `Panes: the pointer over a border shows which way it drags`), and the body gives the background and the reason.
- Formatting is `cargo fmt` (`rustfmt.toml`). A change that is formatting only is committed separately.
- Comments are doc comments (`//!`, `///`). They say briefly, in English, what the file or item does and the constraints that cannot be known from reading the code alone. Do not write comments that retell what the code does, how it was before, or anything that points at the way a decision was reached or at a conversation. The background and the reason go in the commit message.
- A doc comment moves with its item and is removed with it.
- An `unsafe` has one line `// Safety:` that says why it is sound.
- When the implementation has to differ from the design, do not work round it in the code: propose the change to the design document first.
- Every feature comes with its tests. Put them in the [layer](docs/testing.md#layers) that fits: unit, daemon, core or window.
- When the work is finished, say briefly what can only be known by using it (how it feels under the hand, how it looks). Do not ask about what can be checked automatically.

## Writing rules

They apply to the documents, commit messages, code comments and the words of the UI alike.

- Terms are not translated into Korean by force. Use the words that developers of the field use: a settled transliteration (빌드, 테스트, 버전, 캐시) or the original word (build, variant, hook, pane). "build 한다" or "빌드한다" is what to write. "짓는다" is a forced translation that nobody uses. For the same reason "시험" (테스트), "판" (버전), "깐다" (설치한다), "박는다" (하드코딩한다) and "갈아타기" (핫 리스타트) are not used. Nor are "낸다" and "내놓는다": write what is done, 만든다, 출력한다, 돌려준다, 제공한다 or 띄운다. "잰다" is written 측정한다.
- No needless metaphors. Say what happens as it is.
- Whoever uses the program is the user (사용자), and whoever works in this repository is the developer (개발자). The client that sets a session's PTY size is `owner`, as the code names it. "사람" and "주인" are not used.
- What is written in English (the English documents, commit messages, code comments) is written in short statements in the present tense. The spelling is British (colour, behaviour, normalise). Words that are in the program, such as setting keys and the words of the UI, keep their own spelling (`colors.theme`). The terms follow the names in the code and the UI's English words (`crates/core/src/lang/en.rs`).

## Writing documents

- A document holds the current behaviour and its reason only. Who decided it and when, how it was before, what was measured, and the record of work done go in commit messages. Do not write dates or step numbers, and do not quote what someone said.
- A document exists side by side as `X.ko.md` in Korean and `X.md` in English. `NOTICE.md`, `site/README.md`, `examples/harness/README.md`, `examples/orca/README.md` and what is in `skills/` are in English only.
- A change to one is made to the other in the same commit. Where the two differ, the Korean is the source.
- The headings of the two languages' documents correspond one to one, in the same order. This is so that a reader can switch language at the place being read. The line right under a document's title has the link to the document in the other language.
- Links in a Korean document point at `.ko.md`, links in an English document at `.md`.
- One rule to a paragraph. Use subheadings, lists and tables in place of long paragraphs.
- One thing is written in one document only, and linked from elsewhere.
- What is not decided is kept in [Open questions](docs/open-questions.md) with the behaviour "Now" and what is "Known", and the text links to that document. No other labels (settled, provisional) are used: what is written is the current behaviour, and a number is a setting.
- What is to be done and ideas are kept in the [Roadmap](docs/roadmap.md) only. What is learnt by using the program goes there when the program should change, and into `skills/subline-terminal/` when it is how an agent should work and holds for any user. No document only collects experiences.
- The design is one document for each topic in `docs/design/`. A new document goes into the map in [Design](docs/design.md).
- Of the setting keys, write only those the decision hangs on. The source for every key's description, kind and default is `subline-terminal config schema`.
- How to use it is in the [Guide](docs/guide.md), installing in [Install](docs/install.md), the ways and tools of verification in [Testing](docs/testing.md). A design document says what is done and why.
- One developer's machines, accounts and procedures are not written in the repository. They are kept in `local/dev.md`.
- After changing a link or an anchor, check that what it points at is there.
