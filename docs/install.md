# Install

[← Design](design.md) · [Guide](guide.md) · [한국어](install.ko.md)

subline-terminal is installed from [a release's package](#installing-from-a-release), or built from source and installed. From source, installing and updating are `tools/install.sh` on every platform, and only NixOS installs with the flake.

```sh
git clone https://github.com/joonhoekim/subline-terminal.git
cd subline-terminal
tools/install.sh
```

- Rust must be `rust-version` in `Cargo.toml` or later (edition 2024).
- Linux is Wayland only (there is no X11 window). macOS is 13 or later, Windows 10 1809 or later.
- Updating is `git pull` and then running `tools/install.sh` again. On Linux and macOS the running daemon becomes the new version with its sessions kept (hot restart, [Sessions](design/sessions.md)). For Windows see [below](#windows).
- Before it changes anything, the installation asks what the running daemon is, and when it is a daemon that cannot hand its sessions over it ends without changing anything ([The running daemon](#the-running-daemon)).
- The daemon starts by itself when the terminal first needs it. It is not started separately or registered as a service.

| | What installs it | Where |
| --- | --- | --- |
| [NixOS](#nixos) | The flake's package | The Nix store |
| [Linux](#linux) | `tools/install.sh` | `~/.local/bin`, the desktop entry and the icon in `~/.local/share` |
| [macOS](#macos) | `tools/install.sh` | `~/Applications/subline-terminal.app`, the commands linked in `~/.local/bin` |
| [Windows](#windows) | `tools/install.sh` (Git Bash) | `%LOCALAPPDATA%\Programs\subline-terminal` |

## Installing from a release

Every [release](https://github.com/joonhoekim/subline-terminal/releases) has a package for each platform. No build tools are needed.

| Platform | File | Installing |
| --- | --- | --- |
| macOS 13 or later (Apple silicon, Intel) | `subline-terminal-macos-VERSION.zip` | Unpack it and run `bash install-app.sh` in that folder |
| Windows 10 1809 or later (x64) | `subline-terminal-windows-VERSION-setup.exe` | Open it. The zip (`subline-terminal-windows-VERSION.zip`) is unpacked and its `install.ps1` run |
| Linux (x86_64, aarch64) | `subline-terminal-linux-ARCH-VERSION.tar.gz` | Unpack it and run `bash install.sh` in that folder |
| NixOS | None | [The flake](#nixos) |

- A package's install script installs to the same places as `tools/install.sh`, and treats [the running daemon](#the-running-daemon) and [the short name](#the-short-name) in the same way.
- Updating is installing the package of a new release in the same way.
- The packages are not signed. What to do the first time one is opened is in [Moving to another Mac](#moving-to-another-mac) for macOS and in [Moving to another PC](#moving-to-another-pc) for Windows.
- The release's `SHA256SUMS` holds the checksums of the packages. Check them with `sha256sum --check --ignore-missing SHA256SUMS` in the folder they were downloaded to. How to check that a package was made by this repository is in [Releasing](releasing.md#attestations).
- `subline-terminal --version` prints the version installed and its release date.

### Linux distributions supported

| Distribution | Installing |
| --- | --- |
| Ubuntu 22.04 or later, Debian 12 or later, Arch Linux | The release's tar.gz |
| NixOS | [The flake](#nixos) |
| Others | [Build from source](#linux) |

- A program does not start on a glibc older than the one it was built for. The packages are built for glibc 2.35 (Ubuntu 22.04's), so they do not run on a distribution whose glibc is older than that.
- The distributions checked for every release are the three above ([Releasing](releasing.md#the-linux-packages)).
- NixOS has no loader and no libraries in the places other distributions keep them, so the package's programs do not start.
- The package holds no libraries. What is needed to run is installed from the distribution's packages. A machine with a Wayland desktop has them already.

  | Distribution | Packages |
  | --- | --- |
  | Debian, Ubuntu | `libwayland-client0`, `libwayland-egl1`, `libxkbcommon0`, `libegl1`, `libgles2` |
  | Arch Linux | `wayland`, `libxkbcommon`, `libglvnd` |

- The graphics driver (Mesa) and what is [good to have](#linux) are as when installing from source.

## Web viewers

[Web pages](guide.md#web-pages) open on demand. macOS uses system WebKit. Windows uses the Microsoft Edge WebView2 Runtime with InPrivate support. On Linux put Chromium or Google Chrome on PATH as `chromium`, `chromium-browser`, `google-chrome` or `google-chrome-stable`.

When the viewer cannot start on Windows or Linux, the desktop opens the address or HTML file with its usual application. That application's profile and permissions apply.

## The running daemon

`tools/install.sh` and the install scripts in the packages (`install.sh`, `install-app.sh`, `install.ps1`) treat the running daemon in the same way.

- Before changing anything, they ask with the `subline-terminal` to be installed what the running daemon is (`subline-terminal daemon status`, [Guide](guide.md#windows-and-sessions)). What is asked is the daemon on the socket the command uses, and asking does not change that daemon.
- After the programs are replaced, they change that daemon to the new version with the installed `subline-terminal`.

| The running daemon | What the installation does | Exit code |
| --- | --- | --- |
| There is none | Installs. Does not start a daemon | 0 |
| It can hand its sessions over | Installs and hot restarts the daemon. The sessions and the windows go on ([Sessions](design/sessions.md)). For Windows see [below](#windows) | 0 |
| It cannot hand its sessions over (a build earlier than the first protocol published) | Changes nothing, and tells of that daemon and of the command with `--end-sessions` in text that begins with `nothing was installed`. That daemon and the windows attached to it run as they were | 3 |
| It cannot hand its sessions over and `--end-sessions` (`-EndSessions` for `install.ps1`) was given | Installs, ends that daemon and then starts the new version's daemon. That daemon's sessions end with it | 0 |
| It could not be asked what it is | Changes nothing | 1 |

- When it installed but the running daemon did not become the new version, it writes the reason in a line that begins with `installed, but` and ends with 4. This happens when a daemon with a newer protocol is running. The programs are installed, and the daemon runs as it was.
- When `tools/install.sh` gets an argument it does not know, it prints the usage and ends with 2. The arguments it takes are `--end-sessions`, and `--short` and `--no-short` of [the short name](#the-short-name).

### Going back to an earlier version

- The earlier version's `subline-terminal` does not take a newer daemon back. When the earlier version is installed, the newer daemon and its sessions go on as they are, and the earlier version's commands say that the daemon is newer and end. No session ends.
- To go back with the sessions kept, give the earlier daemon to the newer version's command before the newer version is removed: `SUBLINE_TERMINALD=EARLIER/subline-terminald NEWER/subline-terminal daemon restart`.
- What the earlier version does not know (that a session is muted, a text being typed and the like) does not go over.

## The short name

An install makes the `subline-terminal` command usable under the short name `slt` too. `slt ls` is the same as `subline-terminal ls`.

| Platform | The short name |
| --- | --- |
| Linux, macOS | A symlink in the folder the commands are in (`~/.local/bin`) |
| Windows | `slt.exe`, a copy of `subline-terminal.exe` |
| NixOS | The package's `bin/slt` (a symlink) |

- `--short NAMES` installs those names in place of `slt`, with commas between them (`tools/install.sh --short slt,st`). `--no-short` installs none. The packages' `install.sh` and `install-app.sh` take the same, and `install.ps1` takes `-Short NAMES` and `-NoShort`.
- On Linux and macOS, when that folder has another program under the same name, it is left as it is and the install says so. The install goes on.
- For a name that cannot be a file's name, or one of the programs' own names, nothing is installed and it ends with 2.
- An install does not remove a short name installed before. Remove from that folder the names that are not wanted.
- Names can be added after installing too. Run the install script again with the names, or link by hand: `ln -s subline-terminal ~/.local/bin/NAME`. The program does not look at the name it is called by (`tmux` alone is the exception, [tmux compatibility](design/tmux.md)).
- A link goes in the folder the commands are in. On macOS a link put in another folder does not find the daemon in that folder and starts the `subline-terminald` on `PATH`.
- `setup.exe` asks whether to install `slt.exe` (by default it does). For another name, copy `subline-terminal.exe` to that name.
- `st` and `sbt` are other programs' names and so are not the default (suckless's terminal, Scala's build tool).

## Building only

To build without installing:

```sh
cargo build --release    # target/release
nix build                # result (Linux)
```

- `cargo build --release` builds the whole workspace. `subline-terminal` (the window and the commands) and `subline-terminald` (the daemon) appear in `target/release`, and both are needed. `subline-terminal-gateway` serves the phone's page ([`serve`](guide.md#seeing-the-sessions-from-a-phone-serve)), and without it only that command does not work. `subline-terminalw`, which appears with them, is the program that Windows' Start menu opens (on the other platforms it says so and ends).
- `subline-terminal` looks for the daemon to start in this order: the program `SUBLINE_TERMINALD` points at, `subline-terminald` in the same folder as its own file, `subline-terminald` on `PATH`. So it is enough to put the two programs in the same folder. `subline-terminal-gateway` is looked for in that folder and on `PATH` too.
- A built `subline-terminal` started as it is uses the same socket as the installed one. When a daemon of another build is running on that socket, it hot restarts that daemon into the daemon beside itself (when the daemon's protocol is newer it does not change it and says so. For Windows see [below](#windows)). To leave the installed daemon as it is, give another socket with `SUBLINE_TERMINAL_SOCKET` ([Guide](guide.md#files-and-environment-variables)).
- `nix build` builds the flake's package ([NixOS](#nixos)). The programs appear in `result/bin`, the desktop entry and the icon in `result/share`. It does not run the tests.
- `nix develop` gives a shell that adds a bash with readline and the path of libGL (`LD_LIBRARY_PATH`) to that package's build inputs. Run `cargo build` and `cargo test` inside it.
- The release profile is thin LTO. On Windows (MSVC) the C runtime is linked into the programs (`.cargo/config.toml`).
- The packages needed to build on Linux are [below](#linux). The macOS app bundle and its signature are made by `tools/install.sh`.

## NixOS

The flake provides `packages.<system>.default` (= `subline-terminal`), `overlays.default`, `devShells.<system>.default` and `checks.<system>.subline-terminal` (the build of that package). The systems supported are `x86_64-linux` and `aarch64-linux`. The package holds the two binaries, the desktop entry and the icon. EGL is opened at run time, so libGL is in the rpath of `subline-terminal`.

Outside the development environment (`nix develop`), `tools/install.sh` does not build on NixOS: it points to this section and ends with 1. The libraries the build needs are only in the development environment.

Add it as an input of the system flake and use it as an overlay.

```nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    subline-terminal = {
      url = "github:joonhoekim/subline-terminal";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { nixpkgs, subline-terminal, ... }: {
    nixosConfigurations.HOST = nixpkgs.lib.nixosSystem {
      modules = [
        ({ pkgs, ... }: {
          nixpkgs.overlays = [ subline-terminal.overlays.default ];
          environment.systemPackages = [ pkgs.subline-terminal ];
        })
      ];
    };
  };
}
```

- Use `inputs.nixpkgs.follows` only when that nixpkgs' rustc is [the Rust version above](#install) or later. Otherwise leave that line out, so that it builds with the flake's own nixos-unstable.
- Without the overlay, `subline-terminal.packages.${pkgs.stdenv.hostPlatform.system}.default` can be put in directly. With home-manager it goes in `home.packages`.
- For a version that is not the default branch, add `/BRANCH` to the URL (`github:joonhoekim/subline-terminal/BRANCH`).

Starting it without installing, or adding it to a profile:

```sh
nix run github:joonhoekim/subline-terminal
nix profile add github:joonhoekim/subline-terminal   # nix profile install on an old Nix
```

**Updating and hot restart**

- After `nixos-rebuild switch`, when a window is opened with the new version or `subline-terminal daemon restart` is typed, the client sees that the `subline-terminald` beside it differs from the running daemon and changes the daemon to the new version. The sessions go on. The rules by which the windows that were open go over to the new version are in [Sessions](design/sessions.md).
- The values that tell versions apart are the program file's size and modification time. The modification times of the Nix store are all the same, so two builds whose sizes are the same too are not noticed as different versions ([Open questions](open-questions.md)).

The flake provides Linux only. macOS is installed as [below](#macos).

## Linux

What is needed to install without Nix (Debian and others):

| Use | Debian packages | nixpkgs |
| --- | --- | --- |
| Build tools | `build-essential`, `pkg-config` | `pkg-config` |
| Wayland | `libwayland-dev` | `wayland` |
| Keyboard | `libxkbcommon-dev` | `libxkbcommon` |
| EGL and GLES (opened at run time) | `libegl1`, `libgles2` and a graphics driver (Mesa) | `libGL` |

Good to have:

- Notifications: the desktop's notification service. `notify-send` (`libnotify-bin`) only where that cannot be used.
- Opening links: `xdg-open` and `xdg-mime` (`xdg-utils`).
- Fonts: the default font is the system's monospace (fontconfig's `monospace`, when `fc-match` is there). Without it, it is the first that is there of JetBrains Mono, DejaVu Sans Mono, Noto Sans Mono and Liberation Mono (`fonts-dejavu-core` and others). To see Hangul there must be a Hangul font (`fonts-noto-cjk` and others).

When the distribution's rustc is older than [the Rust version above](#install), install it with rustup.

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
cd subline-terminal
tools/install.sh
```

`tools/install.sh` builds release and installs the following (it calls `tools/linux-install.sh`).

- `~/.local/bin/subline-terminal`, `~/.local/bin/subline-terminald` and `~/.local/bin/subline-terminal-gateway` (`PREFIX` takes the place of `~/.local`). `~/.local/bin` must be on `PATH`.
- `$XDG_DATA_HOME/applications/io.github.joonhoekim.SublineTerminal.desktop` and the icon (`$XDG_DATA_HOME/icons/hicolor/scalable/apps`). Without `XDG_DATA_HOME` it is `~/.local/share`.
- The running daemon becomes the new version as [above](#the-running-daemon).

Things to know:

- For sessions to live on after logging out, logind's `KillUserProcesses` must be `no` (the default of most distributions). On a machine where it is `yes`, the daemon does nothing about it ([Sessions](design/sessions.md), [Open questions](open-questions.md)). A reboot ends the sessions.
- Hangul input is taken through Wayland's text-input-v3. The compositor (or the input method on it) must support it.

### Moving to another machine

```sh
pip install cargo-zigbuild                  # brings zig too
cargo install cargo-about --features cli    # makes the license notices that go in the package
tools/package-linux.sh                      # target/subline-terminal-linux-ARCH-VERSION.tar.gz
```

- The package is for the architecture of the machine that built it (x86_64, aarch64). It holds the three programs, `install.sh` (`tools/linux-install.sh`) and the `install-daemon.sh` and `install-names.sh` it reads, the desktop entry and the icon, `읽어보기.txt`, `LICENSE.txt` and `THIRD-PARTY-NOTICES.txt`.
- The programs are built for glibc 2.35 whatever glibc the building machine has (`cargo zigbuild`). The distributions they run on are as [above](#linux-distributions-supported).
- On the machine that received it, unpack it and run `bash install.sh` in that folder. What it installs and where are as for `tools/install.sh` above. It treats the running daemon as [above](#the-running-daemon), and `--end-sessions` is given as `bash install.sh --end-sessions`.
- `tools/package-linux-test.sh PACKAGE` checks a package ([Testing](testing.md#releases)).

## macOS

```sh
xcode-select --install          # the linker, codesign, lipo
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
cd subline-terminal
tools/install.sh
```

What `tools/install.sh` does:

- It builds release, makes `subline-terminal.app` and puts it in `~/Applications` (`APPS` changes it). It places the new app beside the old one and renames it into place, so it does not overwrite the running app.
- It links `~/.local/bin/subline-terminal`, `~/.local/bin/subline-terminald` and `~/.local/bin/subline-terminal-gateway` to the ones inside the app (`PREFIX` takes the place of `~/.local`). When this folder is not on `PATH` it says so.
- The running daemon becomes the new version as [above](#the-running-daemon). When it is a daemon that cannot hand its sessions over, neither the app nor the links are changed.
- `codesign`, `lipo`, `sips`, `iconutil`, `qlmanage` and the linker are those of macOS and the Xcode Command Line Tools.

### Signing

macOS ties the privacy permissions (local network, folders, Device Control) to the app's signature. So the app is signed with an identity that does not change when it is built again.

```sh
SUBLINE_TERMINAL_SIGN="the name of my certificate" tools/install.sh
```

- `SUBLINE_TERMINAL_SIGN` is the name of a code signing certificate in the keychain. Without it the signature is ad hoc.
- An ad hoc signature differs with every build, so the permissions given to the app are lost every time it is built again. The daemon's signing identifier is `subline-terminald` either way, so the local network permission goes on (the first connection of a new build is blocked once and is let through soon after).
- Making a certificate: Keychain Access → Certificate Assistant → Create a Certificate, with the identity type "Self Signed Root" and the certificate type "Code Signing". Check the name with `security find-identity -v -p codesigning`.
- `codesign -d -r- ~/Applications/subline-terminal.app` shows which way the installed app is signed. `certificate leaf` means an identity and `cdhash` means ad hoc.
- It is not notarised by Apple. The reason is in [macOS](design/macos.md).

### nix-darwin

The flake provides Linux only, on purpose. This is because the permissions go on only when the app is built and signed on each Mac with `tools/install.sh`. So on nix-darwin the app is not installed with Nix.

- Nix is used only to supply the tools. For example: put `pkgs.rustup` in `environment.systemPackages` and get the toolchain with rustup.
- Installing is as above. When changing to a new version too, leave the nix-darwin configuration as it is and only run `tools/install.sh` again.

### Moving to another Mac

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo install cargo-about --features cli    # makes the license notices that go in the package
tools/package-macos.sh                      # target/subline-terminal-macos-VERSION.zip
```

- The zip holds the app (Apple silicon and Intel in one program), `install-app.sh` and the `install-daemon.sh` and `install-names.sh` it reads, `읽어보기.txt`, `LICENSE.txt` and `THIRD-PARTY-NOTICES.txt`. `LICENSE.txt` and `THIRD-PARTY-NOTICES.txt` are inside the app too.
- `THIRD-PARTY-NOTICES.txt` is made by `tools/notices.sh` with `cargo-about`. Installing on that Mac with `tools/install.sh` does not need `cargo-about`.
- On the Mac that received it, unpack it and run `bash install-app.sh` in that folder. The app is not notarised by Apple, so this script removes the quarantine mark and installs into `~/Applications` and `~/.local/bin`. It treats the running daemon as [above](#the-running-daemon), and `--end-sessions` is given as `bash install-app.sh --end-sessions`.
- When the app was moved by hand and opened: System Settings → Privacy & Security → "Open Anyway".

## Windows

Install [Rust](https://rustup.rs) (the MSVC toolchain, the C++ tools of Visual Studio Build Tools) and [Git for Windows](https://gitforwindows.org), and in Git Bash:

```sh
cd subline-terminal
tools/install.sh
```

What `tools/install.sh` does (it calls `tools/windows-install.ps1`):

- It builds release and puts `subline-terminal.exe`, `subline-terminalw.exe`, `subline-terminald.exe` and `subline-terminal-gateway.exe` in `%LOCALAPPDATA%\Programs\subline-terminal` (`PREFIX` changes it). A program already in that place is renamed to `.old` (a running program cannot be overwritten), and the next installation deletes it.
- It adds that folder to the user's `PATH` (seen from the next shell opened. Entries such as `%USERPROFILE%` are left as they are), and makes `subline-terminal` in the Start menu.
- It asks what the running daemon is, as [above](#the-running-daemon). Windows has no hot restart ([Windows](design/windows.md#hot-restart)), so even a daemon that can hand its sessions over changes to the new version only when no session is running. When sessions are running and the protocol is the same, the old daemon is used as it is and the new daemon starts after those sessions end. When the protocol differs, it tells which sessions to end in a line that begins with `installed, but` and ends with 4.

### Moving to another PC

`tools/package-windows.sh` makes them, in Git Bash. [Inno Setup 6](https://jrsoftware.org) and `cargo-about` (`cargo install cargo-about --features cli`) must be there. It looks for `ISCC.exe` in this order: what `ISCC` points at, the one on `PATH`, the one in the default place Inno Setup is installed to.

- `target/subline-terminal-windows-VERSION-setup.exe`: installs to the same place as above without an administrator (x64), and is removed in Settings › Apps. When it is running at removal, it asks, saying that the windows and sessions will close, ends the programs and then removes the entry of the user's `PATH` too. The settings stay. When a daemon that cannot hand its sessions over is running, it asks whether to install and end that daemon, and does not install when the daemon is not to be ended ([Windows](design/windows.md#distribution)).
- `target/subline-terminal-windows-VERSION.zip`: holds the three programs, `install.ps1`, `읽어보기.txt`, `LICENSE.txt` and `THIRD-PARTY-NOTICES.txt`. Unpack it and run `powershell -ExecutionPolicy Bypass -File install.ps1` (which does the same as `tools/install.sh`), or open `subline-terminalw.exe` in that folder directly.
- Neither is signed. For one downloaded with a browser, SmartScreen asks the first time it is opened ("More info" → "Run anyway"). The Visual C++ Redistributable is not needed.

## After installing

- The places of the settings file and the daemon's socket, and the environment variables, are in the [Guide](guide.md#files-and-environment-variables).
- How to check that the installation worked is in [Testing](testing.md#checking-an-installation).
- The install scripts bring the skill that agents already have to the new version. Install it the first time with `subline-terminal skill install` ([Guide](guide.md#the-skill-for-agents)).
