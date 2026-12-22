# Testing

[← Design](design.md) · [한국어](testing.ko.md)

This document says what to check each change with, and how to use the tools. The tests and the tools all use a daemon on a socket of their own. They do not touch the daemon and the sessions that are in use.

## Layers

| Layer | Level and place | Where | What it checks |
| --- | --- | --- | --- |
| Unit | `quick`. The modules' `#[cfg(test)]` | Linux, macOS, Windows | Computation that needs no window and no daemon: a key's bytes, the layout's tree, reading the settings, finding links, reading tmux commands |
| Daemon | `sessions`. `crates/daemon/tests/sessions/`, one file for each topic | Linux, macOS, Windows | Starts a real daemon on the test's socket, makes sessions, looks at them, detaches and attaches again. Hot restart is checked here too (`hot_restart::`, Linux and macOS) |
| CLI | `sessions`. `crates/terminal/tests/cli/`, a file for each command or group of commands | Linux, macOS, Windows | Makes, reads and ends sessions from the command line, with no window. tmux compatibility is checked here too |
| core | `quick`. `crates/core/src/view/tests/`, one file for each topic | Linux, macOS, Windows | Puts input into a `View` with no window, and looks at what the window is given to do (`Effect`) and at the requests sent to the daemon. A pair of sockets is in the daemon's place |
| Window | `window`. `crates/terminal/tests/window/`, one file for each topic | Linux, where [subline](https://github.com/joonhoekim/subline) is; on macOS those that need only the probe | Opens a real window in a headless subline and operates it with real input. On macOS it opens the AppKit window and puts the input in through the probe ([Window tests](#window-tests)) |
| probe window | A window given `$SUBLINE_TERMINAL_PROBE` | macOS, Windows | Opens the window behind the others, reads its state and takes a picture ([probe](#probe)) |

A new test goes in the lowest layer its behaviour shows in. Computation is checked by a unit test, and what the window does by a core test. A window test is only for what shows in a real window alone: the compositor's input, focus, drawing, the size a program is told.

## Running the tests

The tests run with [cargo-nextest](https://nexte.st). Each test is a process, and the tests of all the test binaries share the cores. `tools/test.py` picks what to run and calls nextest.

| Command | What runs |
| --- | --- |
| `tools/test.py` | The tests that what is uncommitted can break |
| `tools/test.py --since main` | The tests that the changes since the branch left `main`, and what is uncommitted, can break |
| `tools/test.py quick` | Unit and core. They start no daemon and no window |
| `tools/test.py sessions` | The daemon and the CLI, and the server of the phone's page |
| `tools/test.py window` | Window |
| `tools/test.py full` | All of them |

- While working, run `tools/test.py`. Before a commit, run `tools/test.py full`.
- The tests a change can break are picked by the files' paths. The rules are `RULES` in `tools/test.py`, and a file that no rule matches runs all the tests. When only one topic's file of an integration test changed, only that topic runs. `python3 tools/test-check.py` checks the rules, and that the tests the documents name are there.
- What follows `--` goes to nextest. For example, `tools/test.py sessions -- hot_restart::` runs those with `hot_restart::` in their names. `--print` only prints the command that calls nextest.
- A level is a profile in `.config/nextest.toml`. The profile of the same name can be run directly: `cargo nextest run --workspace --profile quick`.
- The packages are always `--workspace`, and the tests are picked with a filter. The daemon that the CLI and window tests start is then built again too.
- nextest is in the flake's development environment, which `tools/test.py` enters by itself on NixOS. Elsewhere, [install it](https://nexte.st/docs/installation/pre-built-binaries/).
- `cargo test` runs all the tests too. It runs the test binaries one after another, so it takes longer.
- The window tests are skipped when subline is not there, except on macOS those that need only the probe. nextest does not show what a passing test prints, so `tools/test.py` says beforehand that the window tests are skipped.

## The tests' environment

The environment the tests expect:

- Rust is `rust-version` in `Cargo.toml`.
- On Linux the tests that draw text (the core's font and frame tests) use the installed fonts. There must be one monospace font and, for the tests of drawing a character that font lacks with another font, one font that has Hangul, Han characters and kana (on Debian and Ubuntu, `fonts-dejavu-core` and `fonts-noto-cjk`).
- In the core's tests a cell's width is not measured: it is 0.6 times the font's size (DejaVu Sans Mono's width). The tests give window sizes in pixels and the core lays out panes by how many cells fit in them, so the tests count the same cells whether the machine's monospace font is narrow or wide. Glyphs are still shaped in that font.
- The sessions the tests start run `/bin/sh` (cmd on Windows). It may be dash.
- The tests that need bash (shell integration, the built-in prompt and the like) use the first `bash` on PATH. When there is none they print `tests that run bash SKIPPED: …` to stderr once, and those tests pass without doing anything.
- The tests of a command's start and of the time it took run only when that bash is 5 or later ([Shell integration](design/shell-integration.md#which-shells-have-it)). With an older one (macOS's `/bin/bash` 3.2) they print `tests of a command's start and time SKIPPED: …` once and pass.
- On Windows the daemon test that looks at pictures runs only when the console passes graphics commands to the terminal. The system's conhost does not ([Windows](design/windows.md#pty)). Then it prints `the test of pictures SKIPPED: …` to stderr and passes.

Without nextest they are run on NixOS with `nix develop -c cargo test`. The development environment gives a bash with readline, and libGL. The stdenv's bash has no readline, so the shell integration cannot tell the prompt. The flake's package build does not run the tests.

## What to run for a change

| What was changed | What to run |
| --- | --- |
| Anything | [`tools/test.py full`](#running-the-tests), `cargo fmt --check`, [clippy](#clippy) |
| Where the tests or the source files are, `tools/test.py` | `python3 tools/test-check.py` |
| The `pub` of `crates/core` | `python3 tools/core-surface.py`: it fails when there is a `pub` item that `crates/terminal` does not use |
| Code the platforms share | All three targets with [`tools/clippy.sh`](#clippy) |
| The Linux window, behaviour seen in a window | [Window tests](#window-tests) |
| The macOS and Windows windows | The state and the picture of a [probe](#probe) window; on macOS, the [window tests](#window-tests) that run there too |
| The protocol, the state a hot restart hands over | [Hot restart from an earlier version](#hot-restart-from-an-earlier-version) |
| Drawing | [Screenshots](#screenshots) |
| The path large output takes | [Throughput](#throughput) |
| Keys that AppKit takes first on macOS | [Keys on macOS](#keys-on-macos) |
| The phone's page (`crates/gateway/src/page/`) and its server | [The phone's page](#the-phones-page) |
| The install scripts | `tools/install-test.sh`, [Checking an installation](#checking-an-installation) |
| The Windows setup | `tools/windows-setup-test.ps1` |
| The release scripts, the Linux package, the release workflow | [Releases](#releases) |
| What shows in the README's figures | [The README's figures](#the-readmes-figures) |
| The commands or options the skill names, the skill | [The skill](#the-skill) |
| The commands the example harness uses, `examples/harness/` | [The example harness](#the-example-harness) |
| The commands the Orca examples use, `examples/orca/` | [The examples for Orca](#the-examples-for-orca) |
| The documents (adding, moving, links), `site/` | [Website](#website) |

## What the tests keep to

- They ask again at short intervals until the state has the value expected. After 10 seconds they fail. They do not sleep a fixed time.
- One test checks one behaviour. Several scenarios are several tests, and the setup they share is a function in the topic's file. One scenario whose later steps need the earlier ones is not cut.
- A test runs beside others. Folders, sockets and names are each process's own, and no test depends on being quick.
- Pixels are not compared. A screenshot is only checked for not being empty.
- To end a test's process, find it by that process's environment (`XDG_RUNTIME_DIR`, `SUBLINE_TERMINAL_SOCKET`). Finding it by name and ending it (`pkill -f`) can end the calling shell or the daemon in use as well.
- A daemon that a window or a command starts is in a session of its own and outlives them. A test that has one started puts a `Fence` around it (`crates/testkit`; the window tests' rig has one): what has the test's environment ends with the test, also when it panics or is killed. On Linux only.
- A time limit on what the program does is compared with what the same machine takes at that moment for the same work without the load tested, or is far above it.
- A test skipped because its environment is missing prints to stderr why it is skipped (`skipped: no $OLD_BUILD` and the like). A skipped test counts as passed.
- What the tests share (waiting, temporary folders, installing a new version, a daemon for each test and its client, a stub daemon that passes for a daemon of another protocol) is in `crates/testkit`, once only.

## The skill

The skill for agents (`SKILL.md`, `members.md` and `tools.md` in `skills/subline-terminal/`, [What an agent is given](design/agents.md)) is text about the commands, and the unit tests of `crates/terminal` read it.

- `every_command_line_in_the_skill_is_one_the_usage_has` (`main.rs`) takes the command lines out of the skill: in its code blocks what follows `subline-terminal`, and in its text the code that begins with a command. It fails when one names a command the usage does not have, an option that command does not have, or a second word the command does not take (`status working`).
- `the_skill_keeps_the_rules_of_its_format` (`cli/skill.rs`) fails when the frontmatter breaks the format's rules: the `name` is not the folder's name, the `description` is missing or longer than 1024 characters, or there is a field the format does not have. A separate test checks that the description includes the short name `slt`.
- The CLI tests `skill::` run `skill`, `skill members`, `skill tools` and `skill install`, and look at finding the agents to install for and at `skill check` and `skill update`, each in a home folder of its own.
- The tests do not run the skill's command lines. After changing what a line in the skill does, run that line against a daemon on a socket of its own (`SUBLINE_TERMINAL_SOCKET`).

## The example harness

The example harness (`examples/harness/`, [its README](../examples/harness/README.md)) is two bash scripts that use the commands, and a CLI test runs them.

- `the_example_harness_gives_its_members_work_reads_their_results_and_ends_them` (`crates/terminal/tests/cli/examples.rs`) starts the orchestrator as a session on the test's daemon, with no window. The members it starts beside it run without a pane.
- It checks the summary and the exit code when every member finishes and when one tells an error, that the members and the folder of their results are gone when the orchestrator ends, and that the orchestrator starts nothing outside a session.
- It runs on Linux and macOS, with the first `bash` on PATH. The bash 3.2 of macOS is enough. Windows does not have the test.
- The test does not look at a window. After changing what the example shows in a window (the panes, the marks along the borders), run it in a [probe](#probe) window and take a picture, or take the README's figure of it again ([The README's figures](#the-readmes-figures)).
- Where shellcheck is installed, `shellcheck examples/harness/*.sh` checks the scripts.

## Work map

This example records one session and its descendants as a timeline and a graph in a single HTML file. In the repository the first command makes a demo without a daemon. The second watches a running session named `lead` for 60 seconds. Open the file in a browser when the command finishes.

```sh
cargo run --example work-map -- --demo > demo.html
cargo run --example work-map -- lead 60 > report.html
```

- Select a session to isolate its links. Click a lane or a record below to move in time. The left links show parentage at the cursor. The right links show inputs and reads up to that point and current lock waits from waiter to holder. Inputs and reads do not establish task assignments.
- Overlap counts time with at least two sessions other than the root reporting `busy`. This can include lock waits. `waiting` alone identifies no blocker. [Inferred states](design/status.md) have hatching and do not count towards totals. Times are relative to receipt. There is no earlier history.
- The daemon sends session lists including last lines and notes. The example extracts the fields it needs on receipt. Reports include the last observed session names but not output, commands, message text, status notes or lock names.

`cargo test --example work-map` checks the totals. In the demo, select the lock wait for `tests` to see the link to `renderer`. Move to 26 seconds and the link disappears.

## The autonomous runner

`python3 tools/goal-test.py` checks [slt-goal](guide.md#continuing-towards-a-goal) with scripted replies and a stand-in for the terminal. A live check on a test socket uses a short writing goal: check that consecutive refusals have different Freehand session IDs and leave no consultant running.

`python3 tools/worklog-test.py` checks critical paths, slack, retries, concurrent claims and file verification from a shared export without the private run. In a [goal run](guide.md#continuing-towards-a-goal), select a task in `report RUN --html` to see dependencies and the owner of each attempt. Unlike the session traffic in Work map, dependencies are explicit.

`python3 tools/autonomy-test.py` exercises [the runner](guide.md#finding-the-next-task-with-freehand) with scripted replies in temporary Git repositories. It needs no account, daemon or network. For a live check run `tools/autonomy.py --tasks 2` in a trusted clone and compare `report` and `diff` with the check logs.

## The examples for Orca

The examples for Orca (`examples/orca/`, [their README](../examples/orca/README.md)) are two bash scripts that use `subline-terminal`, `orca` and `jq`, and CLI tests run them. Orca need not be there.

- `the_example_orca_summary_tells_whether_an_orca_agent_waits_or_works` gives a stub that prints a file in the place of `orca agent list --json` as `ORCA_CLI_COMMAND`, and starts the summary loop as a session of the test's daemon. It checks that the session's status and last lines change each time the file does, and what it does when Orca does not answer and outside a session.
- `the_example_orca_archive_script_ends_the_sessions_of_the_worktree_removed` starts sessions in two trees, and checks that the archive script ends only those of the tree in `ORCA_WORKTREE_PATH` and always ends with 0.
- They run with the first `bash` on PATH, on Linux and macOS. Without `jq` on PATH they say so and are skipped. Windows has no such tests.
- The tests do not see the real Orca's JSON, nor Orca running the archive script. After updating Orca, start the summary session and remove a workspace.
- Where shellcheck is installed, `shellcheck examples/orca/*.sh` checks the scripts.

## Window tests

The tests are in `crates/terminal/tests/window/`, one file for each topic, and the harness is `rig.rs` in that folder.

- The window tests need [subline](https://github.com/joonhoekim/subline) to run. The harness looks for subline in `$SUBLINE`, then as `subline` on PATH. When there is none it prints to stderr, once, a paragraph that begins `window tests SKIPPED: …` (why they are skipped, and that they run when `$SUBLINE` is given), and each test passes without doing anything.
- Each test starts an isolated headless subline (`--gpu`), and starts a daemon and opens a window in it. The home, the settings, the runtime folder and the daemon's socket are all the test's own.
- Keys, the pointer and touch are put in through subline's IPC. The window's state is read through the `$SUBLINE_TERMINAL_PROBE` socket.
- The right button (`Rig::right_click`) is put in through the probe ([probe](#probe)), with subline too.
- Under nextest up to eight run at once (the group `gpu` in `.config/nextest.toml`). Under `cargo test` they run one at a time.
- The rig's programs are links to the files built. A test that installs another version over them takes copies with `Rig::with_programs_installed`.
- The test's subline is started with `keyboard.input_method = "external"`. The built-in Hangul input, which is the default, composes the Latin keys.
- Replaying touch sends the events all at once. So the speed of a scroll is measured by the times of the Wayland events.
- The harness puts `sessions.sidebar = false` into the test's settings when they have no `sidebar`, and `window.topbar = false` when they have no `window`. Most tests count the cells of a window that shows the session alone.
- The programs the window opens (`xdg-open`, `notify-send`) are fakes placed on the harness's PATH, which write down what they get. The fake `xdg-mime` names no app, so what is opened goes to `xdg-open`, unless a test writes another.
- With `RIG_SHOTS=FOLDER`, screenshots of the points a test has named are left in that folder.
- `RIG_LOG=subline=debug` keeps subline's log.
- The shell's `SUBLINE_SOCKET` points at the subline session in use. Tests and tools always override it when they call `subline msg`.

On macOS, where there is no subline:

- The tests that start their rig with `Rig::anywhere` (`helpers::shell_anywhere`) run. They need only keys, typed text and the pointer's left and right buttons. Which tests these are is in the code.
- The harness opens the AppKit window with a probe and puts the input in through it ([probe](#probe)). The window stays behind the others and is not in the Dock. The input goes to the view past AppKit, so no Accessibility or screen recording permission is asked and the user's windows keep the keyboard.
- What AppKit does with an event before the view (the input method, the keys AppKit takes first, the menu bar) is not checked this way. That is [Keys on macOS](#keys-on-macos).
- The other tests need what only subline gives: touch, the wheel, the compositor's windows and their focus, screenshots, the clipboard. They print once to stderr a paragraph that begins `window tests that need subline SKIPPED: …` and pass without doing anything.
- A test that presses the platform's modifier for a shortcut presses `key::LOGO` (Cmd) on macOS, where the core's keys use Cmd, and `key::CTRL` elsewhere.
- `RIG_SHOTS=FOLDER` leaves the pictures the probe's `png` draws.
- The processes a test started are found by `ps -E` (there is no `/proc`) by the rig's `XDG_RUNTIME_DIR`, and ended.

## Web viewers

Run `printf '<button onclick="this.textContent=Date()">Time</button>' | subline-terminal web --inline -` in the terminal and in an attached SLC session. Open the page, click the button and check that the time survives expanding and restoring the view. Click back into the terminal, print enough lines to clip the top and check that the surrounding output remains readable. Close the page and check that scrolling back does not execute it.

Use the [response example](guide.md#sending-a-response). Verify that changing the selection and returning from review preserves the document. Capture stdout and stderr separately. Click **Reply**, choose four columns and check that stdout contains only the JSON. Repeat with **Cancel** and a short timeout. Neither returns an answer. Check that the button disappears after the command ends.

On Linux, `cargo test -p subline-terminal --bin subline-terminal chromium::tests::browser_click -- --ignored` checks that an installed browser changes pixels in response to a click. It uses a temporary profile and an in-memory page. Use compositor input to test routing through the whole window. The probe sends input straight to the terminal core.

`browser_pick`, run the same way, picks elements on pages from a local server: under a strict Content-Security-Policy, in shadow roots and frames, and in pages that mimic a development build. The window tests in `web.rs` pick with the compositor's pointer and keys and check what the session receives. They are skipped when no Chromium or Chrome is on PATH. A browser for one run comes from `nix shell nixpkgs#chromium`. They share a font list in `target/tmp/web-fonts`, because a browser that builds one in an empty home can start too late for the viewer.

macOS has no automatic test for picking. Pick in a separate page and in an inline one, scroll while the mode is on, and check Esc, **Copy** and pasting into a program with and without bracketed paste.

## The phone's page

```sh
cargo build
nix shell nixpkgs#chromium nixpkgs#nodejs -c node tools/web-check.mjs
```

`tools/web-check.mjs` checks [the phone's page](design/web.md) with a daemon, sessions, a `serve` and a headless Chromium of its own. In the real browser it lets a device in, reads the list and a screen, measures wide characters, composes Korean and presses the keys, reads earlier rows while new ones arrive, hides the page, connects again and revokes the device. It sends files, one of them stopped and one too large, and starts work through a stand-in for `slc`. It also answers permission requests that a hook holds, with ones that hide their command, a double tap, an answer that comes second and a card drawn by a program. It fails when something is not as it should be. The pictures are left in `target/web-check/` (or in the folder given as an argument) at a phone's and a tablet's size, in light and dark: open them. `$CHROMIUM` names another browser. CI does not run it.

`crates/gateway/tests/serve.rs` checks what is refused, the permissions and the limits, with requests it writes itself. The on-screen keyboard and a phone's input method are looked at on a real device.

## probe

When a window is opened with a socket path in `$SUBLINE_TERMINAL_PROBE`, the window listens on that socket. It answers each connection with one line and closes it. When the one line `state` is written to a connection, it answers at once with the window's state as one line of JSON. A connection that nothing is written to gets the state after a wait of 0.1 seconds. The state holds each pane's session, rectangle, rows and columns and scroll, the focus, the layout's tree and the sidebar's state. On Linux `page` is what the web viewer's bar says over a loaded page, empty when it says nothing, and `null` without one.

Input is put in with a line, on every platform. It goes to the view past the window system and is answered `ok`, or with what was wrong with the line:

| Line | What it puts in |
| --- | --- |
| `key COMBO` | A key pressed and let go, written as `[keys]` writes it: `ctrl+shift+d`, `cmd+,`, `enter`, `shift+pageup` |
| `type TEXT` | TEXT, a JSON string, each character typed as a key. `\n` is Enter |
| `pointer move X Y [MODIFIERS]` | The pointer moved to a point of the window, logical pixels from its top left |
| `pointer press X Y [BUTTON] [MODIFIERS]`, `pointer release …` | A button pressed or let go there. BUTTON is `left` (when not given), `middle` or `right`. MODIFIERS are held, as `cmd` or `ctrl+shift` |

On macOS and Windows:

- A window given a probe opens behind the other windows and does not take the keyboard.
- On macOS, `SUBLINE_TERMINAL_PROBE_FIXED_SIZE=1` makes a probe window non-resizable. Use it to check an exact cell count before the desktop can change the size of the split.
- When `png PATH` is written to a connection first, it draws the frame off screen, writes it to that file and answers `ok`. This needs no screen recording permission. When it cannot draw, it answers with the reason. The Linux window does not draw a PNG ([Screenshots](#screenshots)).
- When `flow FRACTION` (0 to 1) is written, it holds the time of the marks that pass between panes ([Messages between sessions](design/flow.md)), draws each that far along its way and answers `ok`: a picture of a mark on its way is taken with `png PATH` after it. `flow off` lets the time go on. The marks are `flows` in the state. The Linux window takes this line too.
- The macOS and Windows windows are checked this way in place of window tests. The window's behaviour is covered by the core tests. On macOS the window tests that need only the probe run too ([Window tests](#window-tests)).

On macOS, where the windows are one process:

- The probe of the process that opened the first window answers for the newest window. A window opened later (another `subline-terminal`, a new window) hands itself to that process and does not listen on its own probe.
- An app given a probe is not in the Dock nor the app switcher, and does not bring a window to the front when it goes to a session another window shows.

Opening a probe window on an isolated daemon:

```sh
dir=$(mktemp -d)
export SUBLINE_TERMINAL_SOCKET=$dir/sock XDG_CONFIG_HOME=$dir/config
SUBLINE_TERMINAL_PROBE=$dir/probe target/debug/subline-terminal new look &
echo "png $dir/look.png" | nc -U $dir/probe
```

## Design Lab

On macOS run `tools/design-lab.py` and open `target/design-lab/index.html` to compare the defaults with Golden Tree Light. Give one settings file to compare it with the defaults, or several to choose between them in A and B.

```sh
tools/design-lab.py tools/designs/editorial.toml tools/designs/workstation.toml --width 1240 --height 740
```

Choose the logical window size and scale (1 or 2). The default uses `colors.theme`. Use `--appearance light` or `--appearance dark` for the theme of that mode. Put custom themes in `colors/` beside the settings file.

`--out` sets the folder for the gallery and PNGs. Select panes, sessions, commands, settings, command history or the list of editions with `1`–`6`. Press `7` (Focus) and choose a time to compare frames after moving to the next pane. The renderer uses the selected time, not a delay between screenshots. Settings opens on `ui.edition` at the top of Appearance. To compare just the interface, give files that differ only in `ui.style`. Show one variant with `A` or `B` and both with Space. `Actual pixels` maps each PNG pixel to one display pixel and `2×` doubles it. Scroll either image to move both together. Open an image to see the original.

Each variant runs in a separate process and draws the same sample sessions with the window's Metal renderer. It neither connects to a daemon nor runs the commands in the pictures. `--fonts DIR` adds fonts from a folder for that run only. Compare on the same machine as the renderer also uses installed fonts.

## Screenshots

`tools/shot.sh OUT.png [TEXT...|TRACE.jsonl...]` takes a screenshot of the window on Linux.

- It starts a daemon and opens a window, of the work tree's debug build, in an isolated headless subline (`--gpu`). It looks for subline in `$SUBLINE`, then on PATH, and when there is none it says so and ends.
- An argument that is text is sent to the session (`subline-terminal send`). One that is a file is replayed as a subline touch trace. For example: `tools/pinch-out.jsonl`.
- `SIZE=1200x800` is the window's size, `CONFIG` a settings file to start with, `THEMES` a folder of prompt themes (`NAME.toml`).
- The `subline-terminal` inside the session is the one on PATH. To use the work tree's, write the path of `target/debug/subline-terminal` in the text.
- On NixOS use `tools/dev-shot.sh`. It builds in the flake's default devShell (`nix develop`), finds libGL and then calls `shot.sh`.

## Running the work tree

- `tools/dev.sh [ARGUMENTS...]` (NixOS): builds debug in the flake's default devShell (`nix develop`), and opens a window attached to the daemon on a socket of its own, `$XDG_RUNTIME_DIR/subline-terminal-dev.sock`. The sessions in use stay on the installed daemon.
- Elsewhere, give another `SUBLINE_TERMINAL_SOCKET` and start `target/debug/subline-terminal`.
- `tools/try.sh`: situations to run inside the terminal and try by hand (long output, fast output, colours and attributes, wide characters and emoji, long lines, moving the cursor, full-screen programs and the like). `tools/try.sh N` runs one, and `tools/try.sh all` runs the quick ones in a row. It can be run in another terminal to compare.

## Throughput

`tools/bench.sh [MB]` measures how fast large output goes through.

- It starts a daemon of the release build on a socket of its own, sends plain lines and coloured lines through a session and prints the MB/s.
- It measures with no window, and on macOS and Windows also with a probe window attached.
- The delay from a key to the screen is not measured ([Roadmap](roadmap.md)).

## The README's figures

`tools/figures.sh [NAME...]` takes the README's figures (`sessions`, `panes`, `commands` and `harness` in `docs/figures/`) again in a macOS window.

- First `cargo build --release`. The script uses the programs in `target/release` (`BIN` changes it). The figures are written to `OUT` (default `docs/figures`).
- It makes the sessions on an isolated home, settings and daemon socket, opens a [probe](#probe) window and takes the picture with `png PATH`. A figure is the window's content alone.
- bash 5 or later, git, vim and nc must be on PATH.
- `harness` runs the [example harness](#the-example-harness) and takes the picture while it hands out the work. A mark takes longer there than by default, so that what is typed into a member and what is read of it are on their way at once, and the marks' time is held with the probe's `flow FRACTION`.
- The font is the one the terminal finds on that machine. A tiling window manager changes the window's size to its own. When the window manager has a rule that sets a window apart by its title, give that title in `TITLE`.

## Website

`site/` renders the repository's Markdown as a static site. The site's structure and its development server are in [`site/README.md`](../site/README.md).

```sh
cd site
pnpm install
PAGES_BASE_PATH=/subline-terminal pnpm run build
PAGES_BASE_PATH=/subline-terminal pnpm run check
```

- `check` checks that every document has a page, that what the links, anchors and figures point at is there, and that each document is there in both Korean and English with the same number of headings.
- For each language the site reads the groups and the order of the design documents from the map in that language's [Design](design.md#design-documents). A new design document goes into both maps.
- The text of the first page (`site/app/(en)/page.tsx`) follows the README and the principles of [Design](design.md). Change it together with those two.
- `.github/workflows/pages.yml` runs the same on pull requests and on `main`, and publishes `main`'s to GitHub Pages.

## clippy

- Before committing, run `cargo fmt --check` and clippy. Warnings are at 0. CI treats clippy's warnings as errors (`-D warnings`).
- `tools/clippy.sh [cargo clippy's arguments...]` checks the three platforms' code from any platform: Linux, `aarch64-apple-darwin`, `x86_64-pc-windows-msvc`. Nothing is linked, so the other platforms' code is checked too.
- When rustup has the toolchain of `rust-version` in `Cargo.toml`, it checks with that. It is the one CI uses. When it does not, it checks with the default toolchain, and prints to stderr that the lints may differ and the command that installs it.
- First `rustup target add aarch64-unknown-linux-gnu aarch64-apple-darwin x86_64-pc-windows-msvc` (with `--toolchain VERSION` for the toolchain of `rust-version`).
- On a platform that is not Linux, the libraries that the Linux target's build scripts look for with pkg-config are replaced by empty `.pc` files.
- It uses a target folder of its own, `target/clippy` (`CARGO_TARGET_DIR` changes it).
- On NixOS the Linux target is run inside the development environment, with rustup's clippy. The flake's development environment has no clippy. rustup's rustc is another compiler than the development environment's, so it uses a target of its own.

  ```sh
  nix develop -c sh -c 'PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=target/clippy cargo clippy --all-targets'
  ```

## CI

On every push to `main` and every pull request to `main`, `.github/workflows/ci.yml` runs on Linux, macOS and Windows.

- Rust is `rust-version` in `Cargo.toml`, for clippy and for the tests alike. It does not fail on a lint that came with a newer Rust.
- clippy: `cargo clippy --locked --all-targets -- -D warnings`. On Linux `cargo fmt --check` and `python3 tools/test-check.py` are run too.
- Tests: `cargo nextest run --locked --workspace --profile ci`. The tests after one that failed run too, so everything that failed shows in one run.
- For the tests on Linux the two fonts above are installed. The shells are the runner's `/bin/sh` and bash as they are.
- Nix: `nix flake check` builds the flake's package. The package builds from a list of files of its own (the fileset in `nix/package.nix`), so a file the build reads that is missing from the list fails here.
- The window tests are skipped, because CI has no subline.
- macOS's bash is `/bin/bash` 3.2, so the tests of a command's start and of the time it took are skipped.
- The console on Windows is the system's conhost, so the daemon test that looks at pictures is skipped.

## Keys on macOS

`tools/macos-keys.sh` checks what the keys that AppKit takes first (Cmd and Option with the arrow keys, Backspace, Delete) reach the program as.

- It opens a window on an isolated home, settings and daemon socket, puts keys into that process directly (`CGEventPostToPid`) and compares the bytes the session got with those expected.
- The window is in front for a few seconds and has the keyboard.
- `swiftc` (Xcode Command Line Tools) must be there.
- The terminal app that runs this script must have the Device Control and Data Access permission in System Settings → Privacy & Security. When it is run in a session of subline-terminal, give subline-terminal that permission. The permission is tied to the signature. For a build whose signature changed, remove it from the list and add it again.

## Hot restart from an earlier version

When the protocol or the state a hot restart hands over ([the format](design/sessions.md#the-format-of-the-state-handed-over)) is changed, check that the daemon of the build before the change hands its sessions over to the current build. Builds earlier than the published version are not covered.

```sh
git worktree add ../old <the commit before the change, or the tag of the published version>
(cd ../old && cargo build --release)
OLD_BUILD=$PWD/../old/target/release cargo test -p subline-terminal --test window older
OLD_BUILD=$PWD/../old/target/release cargo test -p subline-terminald --test sessions older
```

- Only the tests with `older` in their names run. `OLD_BUILD` is the folder that holds the `subline-terminal` and `subline-terminald` of the build before the change. Without it they print `skipped: no $OLD_BUILD` and are skipped.
- The daemon test checks that the earlier daemon hands its sessions over, and the window test goes as far as the earlier version's window becoming the current version's window. The window test needs subline to run.

## Checking an installation

`tools/install-test.sh` runs, on Linux and macOS, what `tools/install.sh` does with the running daemon ([Install](install.md#the-running-daemon)) and its installing of [the short name](install.md#the-short-name).

- The home, the folder installed into and the daemon's socket are all in a temporary folder. The user's installation and the daemon in use stay as they are.
- On NixOS it first checks that `tools/install.sh` outside the development environment ends before it builds and points to the flake.
- It checks in turn: no daemon, a daemon that is hot restarted (with one session), a daemon that cannot hand its sessions over (without `--end-sessions`, and with it), a daemon that cannot be hot restarted (its protocol is newer).
- The daemon that cannot hand its sessions over and the daemon with the newer protocol are the stub daemon of `crates/testkit` (`stub-daemon SOCKET [PROTOCOL]`). It answers every hello with that protocol and does nothing else.
- The debug build is installed as it is. `tools/install.sh` installs the programs in the folder that `SUBLINE_TERMINAL_BUILT` points at without building.

`tools/install.sh` builds release, installs it, and hot restarts the running daemon with its sessions kept ([Install](install.md)). Before and after installing:

| What to check | How |
| --- | --- |
| Before installing, what the installation will do with the running daemon | `target/release/subline-terminal daemon status` ([Guide](guide.md#windows-and-sessions)) |
| That the daemon is the installed build | `subline-terminal daemon status` prints a line that begins with `same` |
| That the sessions are as they were | `subline-terminal ls` |
| The values the daemon knows (`tail`, `status`, `parent` and the like) | `subline-terminal ls --json` |
| On macOS, that the app that was open went over to the new version | `takes over` in the terminal's log (`terminal.log` beside the daemon's socket) |
| That the macOS signature was made with an identity | `codesign -d -r- ~/Applications/subline-terminal.app` prints `certificate leaf` (`cdhash` means ad hoc) |

- A commit that raised the protocol is installed the same way. The hot restart takes over the daemon of the earlier version. The daemon of a build earlier than the first protocol published cannot be taken over, so the installation changes nothing and ends with 3. `tools/install.sh --end-sessions` ends that daemon and its sessions and installs.
- The work tree's build is used only by the tests and by probe windows. To see a change in the windows in use, install.
- The stderr of a window opened from Finder, the Dock or the Start menu (a panic's backtrace included) is kept in the terminal's log (`terminal.log` beside the daemon's socket). When it passes 1MB it is moved to `terminal.log.old`.
- For the Windows setup.exe, `tools/windows-setup-test.ps1` runs the installation, the update over a daemon with a session running, and the removal separately, as a product with a name of its own. The user's installation and PATH stay as they are.

## Releases

The rules for numbering versions and the order of a release are in [Releasing](releasing.md). Its scripts and packages are checked with the following.

| What to check | How |
| --- | --- |
| `tools/release.sh`, `tools/release-check.sh`, `tools/release-notes.sh` | `tools/release-test.sh` |
| The Linux package (`tools/package-linux.sh`, `tools/linux-install.sh`) | `tools/package-linux-test.sh PACKAGE` |
| The release workflow and the packages of the three platforms | A [dry run](releasing.md#dry-run) |

### The release scripts

`tools/release-test.sh` runs the three scripts in a clone of this repository.

- The clone is in a temporary folder and has no remote. This repository's commits, tags and work tree stay as they are.
- The clone is of the last commit, and only the three scripts are those of the work tree.
- It checks what `release.sh` refuses (a wrong version, a version older than that of `main`, a branch that is not `main`, a work tree that is not clean, a tag already there) and that nothing is changed then.
- It makes a release and checks the two commits and the tag, the version and the release date of both commits, and `Cargo.lock`.
- It checks that the `--version` of the program built at the tag prints the release date, and that of the commit after it prints none. The programs are built in `target/release-test`.
- It checks that `release-check.sh` takes that tag, and refuses another tag, a release without its date and a `-dev` version.
- It checks the notes of the first release, and those of the next release made some commits later.

### The Linux package

`tools/package-linux-test.sh PACKAGE` checks a package on the Linux it is run on. It is the script the release workflow runs in a container of each distribution.

- The home, the folder installed into and the daemon's socket are all in a temporary folder. The user's installation and the daemon in use stay as they are.
- It needs `ldd`, `objdump` and `readelf` (binutils).

| What it checks | How |
| --- | --- |
| The files in the package | The list of the unpacked folder |
| That the libraries and symbols the two programs need are on that machine | `ldd -r` |
| That they need no symbol newer than the glibc `tools/package-linux.sh` builds for | The `GLIBC_` versions of `objdump -T` |
| That the loader is the one in the place distributions keep it | `readelf -l` |
| That the package's `install.sh` installs | The programs, the short name, the desktop entry and the icon |
| That the installed command has the package's version | `subline-terminal --version` |
| That the daemon starts and a session is made without a window | `new -d`, `ls` |
