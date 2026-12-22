# 설치

[← 설계](design.ko.md) · [사용 안내](guide.ko.md) · [English](install.md)

[릴리스의 패키지](#릴리스에서-설치)로 설치하거나, 소스에서 빌드해 설치한다. 소스에서는 설치와 업데이트가 어느 플랫폼에서나 `tools/install.sh`이고, NixOS만 flake로 설치한다.

```sh
git clone https://github.com/joonhoekim/subline-terminal.git
cd subline-terminal
tools/install.sh
```

- Rust는 `Cargo.toml`의 `rust-version` 이상이 필요하다(edition 2024).
- Linux는 Wayland 전용이다(X11 창은 없다). macOS는 13 이상, Windows는 10 1809 이상이다.
- 업데이트는 `git pull` 뒤 `tools/install.sh`를 다시 돌리는 것이다. Linux와 macOS에서는 돌고 있는 데몬이 세션을 유지한 채 새 버전이 된다(핫 리스타트, [세션](design/sessions.ko.md)). Windows는 [아래](#windows)와 같다.
- 설치는 무엇이든 바꾸기 전에 돌고 있는 데몬이 무엇인지 묻고, 세션을 넘기지 못하는 데몬이면 아무것도 바꾸지 않고 끝난다([돌고 있는 데몬](#돌고-있는-데몬)).
- 데몬은 터미널이 처음 필요할 때 스스로 뜬다. 따로 띄우거나 서비스로 등록하지 않는다.

| | 설치하는 것 | 자리 |
| --- | --- | --- |
| [NixOS](#nixos) | flake의 패키지 | Nix 스토어 |
| [Linux](#linux) | `tools/install.sh` | `~/.local/bin`, 데스크톱 항목과 아이콘은 `~/.local/share` |
| [macOS](#macos) | `tools/install.sh` | `~/Applications/subline-terminal.app`, 명령은 `~/.local/bin`에 링크 |
| [Windows](#windows) | `tools/install.sh`(Git Bash) | `%LOCALAPPDATA%\Programs\subline-terminal` |

## 릴리스에서 설치

[릴리스](https://github.com/joonhoekim/subline-terminal/releases)마다 플랫폼별 패키지가 있다. 빌드 도구는 필요 없다.

| 플랫폼 | 파일 | 설치 |
| --- | --- | --- |
| macOS 13 이상(Apple silicon, Intel) | `subline-terminal-macos-VERSION.zip` | 압축을 풀고 그 폴더에서 `bash install-app.sh` |
| Windows 10 1809 이상(x64) | `subline-terminal-windows-VERSION-setup.exe` | 연다. zip(`subline-terminal-windows-VERSION.zip`)은 풀어서 `install.ps1`을 돌린다 |
| Linux(x86_64, aarch64) | `subline-terminal-linux-ARCH-VERSION.tar.gz` | 압축을 풀고 그 폴더에서 `bash install.sh` |
| NixOS | 없다 | [flake](#nixos) |

- 패키지의 설치 스크립트는 `tools/install.sh`와 같은 자리에 설치하고, [돌고 있는 데몬](#돌고-있는-데몬)과 [짧은 이름](#짧은-이름)도 똑같이 다룬다.
- 업데이트는 새 릴리스의 패키지를 같은 방법으로 설치하는 것이다.
- 패키지는 서명하지 않았다. 처음 열 때 할 일은 macOS는 [다른 맥으로 옮기기](#다른-맥으로-옮기기)에, Windows는 [다른 PC로 옮기기](#다른-pc로-옮기기)에 있다.
- 릴리스의 `SHA256SUMS`에 패키지의 체크섬이 있다. 받은 폴더에서 `sha256sum --check --ignore-missing SHA256SUMS`로 확인한다. 패키지가 이 저장소에서 만들어졌는지 확인하는 법은 [릴리스](releasing.ko.md#attestation)에 있다.
- 설치한 버전과 릴리스 날짜는 `subline-terminal --version`이 찍는다.

### 지원하는 Linux 배포판

| 배포판 | 설치 |
| --- | --- |
| Ubuntu 22.04 이상, Debian 12 이상, Arch Linux | 릴리스의 tar.gz |
| NixOS | [flake](#nixos) |
| 그 밖 | [소스에서 빌드](#linux) |

- 프로그램은 빌드할 때 맞춘 glibc보다 옛 glibc에서는 뜨지 않는다. 패키지는 glibc 2.35(Ubuntu 22.04의 것)에 맞춰 빌드하므로, glibc가 그보다 옛것인 배포판에서는 돌지 않는다.
- 릴리스마다 확인하는 배포판은 위의 셋이다([릴리스](releasing.ko.md#linux-패키지)).
- NixOS에는 다른 배포판이 두는 자리에 로더와 라이브러리가 없어서 패키지의 프로그램이 뜨지 않는다.
- 패키지에는 라이브러리가 들어 있지 않다. 실행에 필요한 것은 배포판의 패키지로 설치한다. Wayland 데스크톱을 쓰는 기계에는 이미 있다.

  | 배포판 | 패키지 |
  | --- | --- |
  | Debian, Ubuntu | `libwayland-client0`, `libwayland-egl1`, `libxkbcommon0`, `libegl1`, `libgles2` |
  | Arch Linux | `wayland`, `libxkbcommon`, `libglvnd` |

- 그래픽 드라이버(Mesa)와 [있으면 좋은 것](#linux)은 소스에서 설치할 때와 같다.

## 웹 뷰어

[웹 페이지](guide.ko.md#웹-페이지)를 열 때 웹 엔진이 실행된다. macOS는 시스템 WebKit, Windows는 InPrivate를 지원하는 Microsoft Edge WebView2 런타임을 쓴다. Linux에서는 Chromium이나 Google Chrome의 실행 파일이 PATH에 `chromium`, `chromium-browser`, `google-chrome`, `google-chrome-stable` 중 한 이름으로 있어야 한다.

Windows나 Linux에서 뷰어를 시작할 수 없으면 데스크톱의 기본 앱으로 주소나 HTML 파일을 연다. 해당 앱의 프로필과 권한이 적용된다.

## 돌고 있는 데몬

`tools/install.sh`와 패키지에 든 설치 스크립트(`install.sh`, `install-app.sh`, `install.ps1`)는 돌고 있는 데몬을 똑같이 다룬다.

- 무엇이든 바꾸기 전에, 설치할 `subline-terminal`로 돌고 있는 데몬이 무엇인지 묻는다(`subline-terminal daemon status`, [사용 안내](guide.ko.md#창과-세션)). 묻는 것은 명령이 쓰는 소켓의 데몬이고, 물어도 그 데몬은 바뀌지 않는다.
- 프로그램을 바꾼 뒤에 설치한 `subline-terminal`로 그 데몬을 새 버전으로 바꾼다.

| 돌고 있는 데몬 | 설치가 하는 일 | 종료 코드 |
| --- | --- | --- |
| 없다 | 설치한다. 데몬을 띄우지 않는다 | 0 |
| 세션을 넘길 수 있다 | 설치하고 데몬을 핫 리스타트한다. 세션과 창은 이어진다([세션](design/sessions.ko.md)). Windows는 [아래](#windows)와 같다 | 0 |
| 세션을 넘기지 못한다(처음 공개한 프로토콜보다 앞선 빌드) | 아무것도 바꾸지 않고, `nothing was installed`로 시작하는 글로 그 데몬과 `--end-sessions`를 준 명령을 알린다. 그 데몬과 거기에 붙은 창은 그대로 돈다 | 3 |
| 세션을 넘기지 못하는데 `--end-sessions`(`install.ps1`은 `-EndSessions`)를 주었다 | 설치하고, 그 데몬을 끝낸 뒤 새 버전의 데몬을 띄운다. 그 데몬의 세션은 함께 끝난다 | 0 |
| 무엇인지 묻지 못했다 | 아무것도 바꾸지 않는다 | 1 |

- 설치는 했지만 돌고 있는 데몬이 새 버전이 되지 못하면 `installed, but`으로 시작하는 행에 이유를 쓰고 4로 끝난다. 프로토콜이 더 새 데몬이 돌고 있을 때가 그렇다. 프로그램은 설치되어 있고, 데몬은 돌던 그대로다.
- `tools/install.sh`는 모르는 인자를 받으면 쓰는 법을 찍고 2로 끝난다. 받는 인자는 `--end-sessions`와 [짧은 이름](#짧은-이름)의 `--short`, `--no-short`다.

### 이전 버전으로 돌아가기

- 새 버전의 데몬은 이전 버전의 `subline-terminal`이 되돌리지 않는다. 이전 버전을 설치하면 새 데몬과 그 세션은 그대로 돌고, 이전 버전의 명령은 데몬이 더 새 것이라고 알리고 끝난다. 끝나는 세션은 없다.
- 세션을 유지한 채 돌아가려면 새 버전을 지우기 전에 새 버전의 명령에 이전 데몬을 준다: `SUBLINE_TERMINALD=이전/subline-terminald 새/subline-terminal daemon restart`.
- 이전 버전이 모르는 것(세션을 조용히 한 것, 입력하던 글 등)은 넘어가지 않는다.

## 짧은 이름

설치는 `subline-terminal` 명령을 짧은 이름 `slt`로도 쓸 수 있게 한다. `slt ls`는 `subline-terminal ls`와 같다.

| 플랫폼 | 짧은 이름 |
| --- | --- |
| Linux, macOS | 명령이 있는 폴더(`~/.local/bin`)의 symlink |
| Windows | `subline-terminal.exe`를 복사한 `slt.exe` |
| NixOS | 패키지의 `bin/slt`(symlink) |

- `--short NAMES`는 `slt` 대신 그 이름들을 설치한다. 이름 사이에 쉼표를 둔다(`tools/install.sh --short slt,st`). `--no-short`는 설치하지 않는다. 패키지의 `install.sh`와 `install-app.sh`도 같고, `install.ps1`은 `-Short NAMES`, `-NoShort`다.
- Linux와 macOS에서 그 폴더에 같은 이름의 다른 프로그램이 있으면 그대로 두고 그렇다고 알린다. 설치는 계속한다.
- 파일 이름이 될 수 없는 이름이나 프로그램 자신의 이름을 주면 아무것도 설치하지 않고 2로 끝난다.
- 설치는 전에 설치한 짧은 이름을 지우지 않는다. 쓰지 않을 이름은 그 폴더에서 지운다.
- 설치한 뒤에도 이름을 더할 수 있다. 설치 스크립트를 이름과 함께 다시 돌리거나, 손으로 링크한다: `ln -s subline-terminal ~/.local/bin/NAME`. 프로그램은 불린 이름을 보지 않는다(`tmux`만 예외다, [tmux 호환](design/tmux.ko.md)).
- 링크는 명령이 있는 폴더에 둔다. macOS에서 다른 폴더에 둔 링크는 데몬을 그 폴더에서 찾지 못해 `PATH`의 `subline-terminald`를 띄운다.
- `setup.exe`는 `slt.exe`를 설치할지 묻는다(기본은 설치). 다른 이름은 `subline-terminal.exe`를 그 이름으로 복사한다.
- `st`와 `sbt`는 다른 프로그램의 이름이라 기본으로 쓰지 않는다(suckless의 터미널, Scala의 빌드 도구).

## 빌드만 하기

설치하지 않고 빌드만 할 때:

```sh
cargo build --release    # target/release
nix build                # result (Linux)
```

- `cargo build --release`는 workspace 전체를 빌드한다. `target/release`에 `subline-terminal`(창과 명령)과 `subline-terminald`(데몬)가 생기고, 둘 다 있어야 한다. `subline-terminal-gateway`는 휴대폰의 페이지([`serve`](guide.ko.md#휴대폰에서-보기-serve))를 제공하는 프로그램이고, 없으면 그 명령만 되지 않는다. 함께 생기는 `subline-terminalw`는 Windows의 시작 메뉴가 여는 프로그램이다(다른 플랫폼에서는 그렇다고 알리고 끝난다).
- `subline-terminal`은 띄울 데몬을 `SUBLINE_TERMINALD`가 가리키는 프로그램, 제 파일과 같은 폴더의 `subline-terminald`, `PATH`의 `subline-terminald` 순으로 찾는다. 그래서 두 프로그램을 같은 폴더에 두면 된다. `subline-terminal-gateway`도 같은 폴더나 `PATH`에서 찾는다.
- 빌드한 `subline-terminal`을 그대로 띄우면 설치한 것과 같은 소켓을 쓴다. 그 소켓에 다른 빌드의 데몬이 돌고 있으면 그 데몬을 제 옆의 데몬으로 핫 리스타트한다(프로토콜이 더 새 데몬이면 바꾸지 않고 그렇다고 알린다. Windows는 [아래](#windows)와 같다). 설치한 데몬을 그대로 두려면 `SUBLINE_TERMINAL_SOCKET`으로 다른 소켓을 준다([사용 안내](guide.ko.md#파일과-환경-변수)).
- `nix build`는 flake의 패키지를 빌드한다([NixOS](#nixos)). `result/bin`에 프로그램들이, `result/share`에 데스크톱 항목과 아이콘이 생긴다. 테스트는 돌리지 않는다.
- `nix develop`은 그 패키지의 빌드 입력에 readline이 있는 bash와 libGL의 경로(`LD_LIBRARY_PATH`)를 더한 셸을 준다. 그 안에서 `cargo build`, `cargo test`를 돌린다.
- release 프로필은 thin LTO다. Windows(MSVC)에서는 C 런타임을 프로그램 안에 링크한다(`.cargo/config.toml`).
- Linux에서 빌드에 필요한 패키지는 [아래](#linux)에 있다. macOS의 앱 번들과 서명은 `tools/install.sh`가 만든다.

## NixOS

flake가 `packages.<system>.default`(= `subline-terminal`), `overlays.default`, `devShells.<system>.default`, `checks.<system>.subline-terminal`(그 패키지의 빌드)을 제공한다. 지원하는 system은 `x86_64-linux`, `aarch64-linux`다. 패키지에는 두 바이너리, 데스크톱 항목, 아이콘이 들어 있다. EGL은 실행할 때 열기 때문에 `subline-terminal`의 rpath에 libGL을 넣어 두었다.

개발 환경(`nix develop`) 밖의 `tools/install.sh`는 NixOS에서 빌드하지 않고 이 절을 가리키며 1로 끝난다. 빌드에 필요한 라이브러리가 개발 환경에만 있기 때문이다.

시스템 flake에 입력으로 넣고 overlay로 쓴다.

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

- `inputs.nixpkgs.follows`는 그 nixpkgs의 rustc가 [위의 Rust 버전](#설치) 이상일 때만 쓴다. 아니면 그 줄을 빼서 flake 자신의 nixos-unstable로 빌드하게 둔다.
- overlay 없이 `subline-terminal.packages.${pkgs.stdenv.hostPlatform.system}.default`를 직접 넣어도 된다. home-manager라면 `home.packages`에 넣는다.
- 기본 브랜치가 아닌 버전은 URL에 `/브랜치`를 붙인다(`github:joonhoekim/subline-terminal/브랜치`).

설치하지 않고 띄우거나 프로필에 넣기:

```sh
nix run github:joonhoekim/subline-terminal
nix profile add github:joonhoekim/subline-terminal   # 옛 Nix는 nix profile install
```

**업데이트와 핫 리스타트**

- `nixos-rebuild switch` 뒤 새 버전으로 창을 열거나 `subline-terminal daemon restart`를 치면, 클라이언트가 제 옆의 `subline-terminald`가 도는 데몬과 다른 것을 보고 데몬을 새 버전으로 바꾼다. 세션은 이어진다. 열려 있던 창이 새 버전으로 넘어가는 규칙은 [세션](design/sessions.ko.md)에 있다.
- 버전을 가리는 값은 프로그램 파일의 크기와 수정 시각이다. Nix 스토어의 수정 시각은 모두 같아서, 크기까지 같은 두 빌드는 다른 버전으로 알아채지 못한다([미결 질문](open-questions.ko.md)).

flake는 Linux만 제공한다. macOS는 [아래](#macos)와 같이 설치한다.

## Linux

Nix 없이 설치할 때(Debian 등) 필요한 것:

| 쓰임 | Debian 패키지 | nixpkgs |
| --- | --- | --- |
| 빌드 도구 | `build-essential`, `pkg-config` | `pkg-config` |
| Wayland | `libwayland-dev` | `wayland` |
| 키보드 | `libxkbcommon-dev` | `libxkbcommon` |
| EGL·GLES (실행할 때 연다) | `libegl1`, `libgles2`와 그래픽 드라이버(Mesa) | `libGL` |

있으면 좋은 것:

- 알림: 데스크톱의 알림 서비스. 그것을 쓸 수 없을 때만 `notify-send`(`libnotify-bin`).
- 링크 열기: `xdg-open`과 `xdg-mime`(`xdg-utils`).
- 글꼴: 기본 글꼴은 시스템의 고정폭이다(fontconfig의 `monospace`, `fc-match`가 있을 때). 그것이 없으면 JetBrains Mono, DejaVu Sans Mono, Noto Sans Mono, Liberation Mono 중 먼저 있는 것이다(`fonts-dejavu-core` 등). 한글을 보려면 한글 글꼴이 있어야 한다(`fonts-noto-cjk` 등).

배포판의 rustc가 [위의 Rust 버전](#설치)보다 낮으면 rustup으로 설치한다.

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
cd subline-terminal
tools/install.sh
```

`tools/install.sh`는 release로 빌드하고 다음을 설치한다(`tools/linux-install.sh`를 부른다).

- `~/.local/bin/subline-terminal`, `~/.local/bin/subline-terminald`, `~/.local/bin/subline-terminal-gateway`(`PREFIX`가 `~/.local`을 대신한다). `~/.local/bin`이 `PATH`에 있어야 한다.
- `$XDG_DATA_HOME/applications/io.github.joonhoekim.SublineTerminal.desktop`과 아이콘(`$XDG_DATA_HOME/icons/hicolor/scalable/apps`). `XDG_DATA_HOME`이 없으면 `~/.local/share`다.
- 돌고 있는 데몬은 [위](#돌고-있는-데몬)와 같이 새 버전이 된다.

알아 둘 것:

- 로그아웃 뒤에도 세션이 살려면 logind의 `KillUserProcesses`가 `no`여야 한다(대부분 배포판의 기본). `yes`인 기계에서는 데몬이 따로 하는 일이 없다([세션](design/sessions.ko.md), [미결 질문](open-questions.ko.md)). 재부팅하면 세션은 끝난다.
- 한글 입력은 Wayland의 text-input-v3로 받는다. 컴포지터(또는 그 위의 입력기)가 이를 지원해야 한다.

### 다른 기계로 옮기기

```sh
pip install cargo-zigbuild                  # zig도 함께 설치된다
cargo install cargo-about --features cli    # 패키지에 넣는 라이선스 고지를 만든다
tools/package-linux.sh                      # target/subline-terminal-linux-ARCH-VERSION.tar.gz
```

- 빌드한 기계의 아키텍처(x86_64, aarch64)용 패키지다. 세 프로그램, `install.sh`(`tools/linux-install.sh`)와 그것이 읽는 `install-daemon.sh`, `install-names.sh`, 데스크톱 항목과 아이콘, `읽어보기.txt`, `LICENSE.txt`, `THIRD-PARTY-NOTICES.txt`가 들어 있다.
- 프로그램은 빌드한 기계의 glibc가 무엇이든 glibc 2.35에 맞춰 빌드된다(`cargo zigbuild`). 도는 배포판은 [위](#지원하는-linux-배포판)와 같다.
- 받은 기계에서 압축을 풀고 그 폴더에서 `bash install.sh`를 돌린다. 설치하는 것과 자리는 위의 `tools/install.sh`와 같다. 돌고 있는 데몬은 [위](#돌고-있는-데몬)와 같이 다루고, `--end-sessions`는 `bash install.sh --end-sessions`로 준다.
- `tools/package-linux-test.sh PACKAGE`가 패키지를 확인한다([테스트](testing.ko.md#릴리스)).

## macOS

```sh
xcode-select --install          # 링커, codesign, lipo
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
cd subline-terminal
tools/install.sh
```

`tools/install.sh`가 하는 일:

- release로 빌드하고 `subline-terminal.app`을 만들어 `~/Applications`에 넣는다(`APPS`로 바꾼다). 새 앱을 옆에 놓고 이름을 바꿔 넣으므로, 돌고 있는 앱을 덮어쓰지 않는다.
- `~/.local/bin/subline-terminal`, `~/.local/bin/subline-terminald`, `~/.local/bin/subline-terminal-gateway`를 앱 안의 것에 링크한다(`PREFIX`가 `~/.local`을 대신한다). 이 폴더가 `PATH`에 없으면 그렇다고 알린다.
- 돌고 있는 데몬은 [위](#돌고-있는-데몬)와 같이 새 버전이 된다. 세션을 넘기지 못하는 데몬이면 앱도 링크도 바꾸지 않는다.
- `codesign`, `lipo`, `sips`, `iconutil`, `qlmanage`과 링커는 macOS와 Xcode Command Line Tools의 것을 쓴다.

### 서명

macOS는 개인정보 보호 권한(로컬 네트워크, 폴더, Device Control)을 앱의 서명에 묶는다. 그래서 다시 빌드해도 바뀌지 않는 신원으로 서명한다.

```sh
SUBLINE_TERMINAL_SIGN="내 인증서 이름" tools/install.sh
```

- `SUBLINE_TERMINAL_SIGN`은 키체인의 코드 서명 인증서 이름이다. 없으면 ad hoc으로 서명한다.
- ad hoc 서명은 빌드마다 달라서, 앱에 준 권한이 다시 빌드할 때마다 끊긴다. 데몬은 어느 쪽이든 서명 식별자를 `subline-terminald`로 두므로 로컬 네트워크 권한은 이어진다(새 빌드의 첫 접속 한 번은 막히고 곧 풀린다).
- 인증서 만들기: 키체인 접근 → 인증서 지원 → 인증서 생성에서 신원 유형 "자체 서명 루트", 인증서 유형 "코드 서명". 이름은 `security find-identity -v -p codesigning`으로 확인한다.
- 설치한 앱이 어느 쪽으로 서명되었는지는 `codesign -d -r- ~/Applications/subline-terminal.app`으로 본다. `certificate leaf`가 나오면 신원이고 `cdhash`면 ad hoc이다.
- Apple의 공증은 받지 않는다. 왜 그런지는 [macOS](design/macos.ko.md)에 있다.

### nix-darwin

flake는 일부러 Linux만 제공한다. 앱을 각 맥에서 `tools/install.sh`로 빌드하고 서명해야 권한이 이어지기 때문이다. 그래서 nix-darwin에서는 앱을 Nix로 설치하지 않는다.

- Nix는 도구를 대는 데만 쓴다. 예: `environment.systemPackages`에 `pkgs.rustup`을 넣고 rustup으로 툴체인을 받는다.
- 설치는 위와 같다. 새 버전으로 바꿀 때도 nix-darwin 설정은 그대로 두고 `tools/install.sh`만 다시 돌린다.

### 다른 맥으로 옮기기

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo install cargo-about --features cli    # 패키지에 넣는 라이선스 고지를 만든다
tools/package-macos.sh                      # target/subline-terminal-macos-VERSION.zip
```

- zip에는 앱(Apple silicon과 Intel을 한 프로그램에), `install-app.sh`와 그것이 읽는 `install-daemon.sh`, `install-names.sh`, `읽어보기.txt`, `LICENSE.txt`, `THIRD-PARTY-NOTICES.txt`가 들어 있다. 앱 안에도 `LICENSE.txt`와 `THIRD-PARTY-NOTICES.txt`가 있다.
- `THIRD-PARTY-NOTICES.txt`는 `tools/notices.sh`가 `cargo-about`으로 만든다. `tools/install.sh`로 그 맥에 설치할 때는 `cargo-about`이 없어도 된다.
- 받은 맥에서 압축을 풀고 그 폴더에서 `bash install-app.sh`를 돌린다. Apple의 공증을 받지 않은 앱이라, 이 스크립트가 격리 표시(quarantine)를 지우고 `~/Applications`와 `~/.local/bin`에 설치한다. 돌고 있는 데몬은 [위](#돌고-있는-데몬)와 같이 다루고, `--end-sessions`는 `bash install-app.sh --end-sessions`로 준다.
- 앱을 손으로 옮겨 열었다면 시스템 설정 → 개인정보 보호 및 보안 → "그래도 열기".

## Windows

[Rust](https://rustup.rs)(MSVC 툴체인, Visual Studio Build Tools의 C++ 도구)와 [Git for Windows](https://gitforwindows.org)를 설치하고, Git Bash에서:

```sh
cd subline-terminal
tools/install.sh
```

`tools/install.sh`가 하는 일(`tools/windows-install.ps1`을 부른다):

- release로 빌드하고 `subline-terminal.exe`, `subline-terminalw.exe`, `subline-terminald.exe`, `subline-terminal-gateway.exe`를 `%LOCALAPPDATA%\Programs\subline-terminal`에 넣는다(`PREFIX`로 바꾼다). 그 자리에 이미 있는 프로그램은 `.old`로 이름을 바꿔 두고(돌고 있는 프로그램은 덮어쓸 수 없다), 다음 설치가 지운다.
- 그 폴더를 사용자 `PATH`에 더하고(새로 연 셸부터 보인다. `%USERPROFILE%` 같은 항목은 그대로 둔다), 시작 메뉴에 `subline-terminal`을 만든다.
- 돌고 있는 데몬은 [위](#돌고-있는-데몬)와 같이 묻는다. Windows에는 핫 리스타트가 없어서([Windows](design/windows.ko.md#핫-리스타트)), 세션을 넘길 수 있는 데몬도 도는 세션이 없을 때만 새 버전으로 바뀐다. 세션이 돌면 프로토콜이 같을 때는 옛 데몬을 그대로 쓰고 새 데몬은 그 세션들이 끝난 뒤에 뜬다. 프로토콜이 다를 때는 `installed, but`으로 시작하는 행에 끝낼 세션을 알리고 4로 끝난다.

### 다른 PC로 옮기기

Git Bash에서 `tools/package-windows.sh`가 만든다. [Inno Setup 6](https://jrsoftware.org)과 `cargo-about`(`cargo install cargo-about --features cli`)이 있어야 한다. `ISCC.exe`는 `ISCC`가 가리키는 것, `PATH`의 것, Inno Setup이 설치되는 기본 자리의 것 순으로 찾는다.

- `target/subline-terminal-windows-VERSION-setup.exe`: 관리자 없이 위와 같은 자리에 설치하고(x64), 설정 › 앱에서 지운다. 지울 때 돌고 있으면 창과 세션이 닫힌다고 묻고, 프로그램을 끝낸 뒤 사용자 `PATH`의 항목도 지운다. 설정은 남는다. 세션을 넘기지 못하는 데몬이 돌면 설치하고 그 데몬을 끝낼지 묻고, 끝내지 않으면 설치하지 않는다([Windows](design/windows.ko.md#배포)).
- `target/subline-terminal-windows-VERSION.zip`: 세 프로그램, `install.ps1`, `읽어보기.txt`, `LICENSE.txt`, `THIRD-PARTY-NOTICES.txt`가 들어 있다. 풀어서 `powershell -ExecutionPolicy Bypass -File install.ps1`(`tools/install.sh`와 같은 일), 또는 그 폴더의 `subline-terminalw.exe`를 바로 연다.
- 둘 다 서명하지 않았다. 브라우저로 받은 것은 처음 열 때 SmartScreen이 묻는다("추가 정보" → "실행"). Visual C++ 재배포 패키지는 필요 없다.

## 설치한 뒤

- 설정 파일과 데몬 소켓의 자리, 환경 변수는 [사용 안내](guide.ko.md#파일과-환경-변수)에 있다.
- 설치가 제대로 되었는지 보는 법은 [테스트](testing.ko.md#설치한-뒤-확인)에 있다.
- 설치 스크립트는 에이전트에게 이미 설치한 skill을 새 버전으로 바꾼다. 처음에는 `subline-terminal skill install`로 설치한다([사용 안내](guide.ko.md#에이전트용-skill)).
