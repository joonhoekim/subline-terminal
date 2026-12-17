<p align="center"><img src="tools/io.github.joonhoekim.SublineTerminal.svg" width="112" alt=""></p>

# subline-terminal

a terminal whose sessions outlive its windows

[English](README.md) · [웹사이트](https://joonhoekim.github.io/subline-terminal/)

subline-terminal은 Linux(Wayland), macOS, Windows에서 도는 터미널 에뮬레이터다. 데몬이 세션을 소유하고 창은 세션을 보이기만 하므로, 창을 닫거나 데스크톱 세션이 다시 시작돼도 셸은 계속 돈다. 스크롤은 픽셀 단위이고 관성이 있으며, 핀치는 열과 행을 그대로 둔 채 보기만 확대하고, 입력기(한글)는 플랫폼마다 터미널이 직접 다룬다. Rust로 만든다.

## 써 보면

<p align="center"><img src="docs/figures/sessions.png" width="98%" alt="왼쪽에 세션 목록이 있는 창. 보고 있는 세션, 58%까지 빌드 중인 세션, 답을 기다리는 세션, 끝낸 세션, 끝난 세션이 있다. 오른쪽은 보고 있는 세션의 셸이고 테스트가 실패한 뒤다."></p>
<p align="center"><img src="docs/figures/panes.png" width="49%" alt="pane 셋으로 나눈 창. 왼쪽에 편집기, 오른쪽에 빌드와 셸이 위아래로 쌓여 있고, pane마다 세션 이름이 든 헤더가 있다."> <img src="docs/figures/commands.png" width="49%" alt="pane 둘. 왼쪽 셸이 subline-terminal 명령으로 옆에 워커 세션을 띄우고, 한 줄을 보내고, 끝나기를 기다리고, 워커가 쓴 것을 읽는다. 오른쪽 pane은 그 워커이고 done으로 표시되어 있다."></p>

- **세션은 창보다 오래 산다.** 데몬이 세션마다 셸, 화면, 스크롤백을 갖는다. 창을 닫으면 세션에서 떨어질 뿐이고, 창을 다시 열면 화면이 그대로다. 새 버전을 설치하면 새 데몬이 세션을 넘겨받고(핫 리스타트, Linux와 macOS), Linux에서는 로그아웃 뒤에도 세션이 산다. 재부팅하면 끝난다. [세션과 데몬](docs/design/sessions.ko.md)
- **세션 목록과 pane.** 사이드바가 세션을 늘어놓고, 세션마다 마지막 줄들과 지금 하는 일을 보인다: busy, 사용자를 기다림, 끝냄, 실패. 키 하나로 기다리는 다음 세션에 간다. 창은 pane으로 나뉘고 pane마다 세션 하나를 보인다. prefix 키는 없다: 터미널의 키는 Ctrl+Shift에 있고 나머지는 프로그램에 간다. [사이드바](docs/design/sidebar.ko.md) · [pane](docs/design/panes.ko.md)
- **스크립트와 에이전트가 쓰는 명령.** 세션을 만들고, 글을 보내고, 읽고, 기다리는 일을 명령 줄에서 한다: `subline-terminal new`, `send`, `exec`, `capture`, `wait`. 어느 프로그램이나 `subline-terminal status`나 escape sequence로 제 상태를 알리고, 사이드바가 그것을 보인다. Claude Code는 hook이 그 일을 하고, `subline-terminal claude`는 agent teams의 teammate를 pane에 띄운다. [`subline-terminal skill install`](docs/guide.ko.md#에이전트용-skill)로 Claude Code, Codex, Microsoft FreeHand에 이 명령들과 `slt`라는 약칭을 알려 준다. [세션의 상태](docs/design/status.ko.md) · [tmux 호환](docs/design/tmux.ko.md) · [에이전트에게 제공하는 것](docs/design/agents.ko.md)
- **pane에서 도는 하네스.** 프로그램이 다른 프로그램들을 옆 pane에 띄우고, 거기에 치는 것과 거기서 읽는 것이 pane 사이의 경계를 따라 움직인다. [`examples/harness/`](examples/harness/README.md)는 에이전트 자리에 스크립트를 둔 오케스트레이터로, 그대로 실행해 보고 고쳐 쓸 수 있다. [세션 사이의 메시지](docs/design/flow.ko.md) · [프로그램이 옆에 띄우기](docs/design/beside.ko.md)

<p align="center"><img src="docs/figures/harness.png" width="98%" alt="왼쪽에 세션 목록이 있고 pane이 넷인 창. 목록에는 멤버 셋이 오케스트레이터 아래에 묶여 있다. 오케스트레이터의 pane에는 띄운 멤버와 멤버마다 맡긴 일이 적혀 있고, 그 오른쪽에 멤버 셋이 위아래로 있다. 하나는 끝냈고 둘은 일하고 있다. 파란 표시가 경계를 따라 멤버에게 가고 있다."></p>

이것들 뒤의 원칙과, 원칙이 부딪칠 때 무엇이 이기는지는 [설계](docs/design.ko.md)에 있다. tmux, zellij와 무엇이 같고 다른지는 [사용 안내](docs/guide.ko.md#tmux-zellij와-견주기)에 있다.

## 왜 만들었나

tmux에서 필요했던 것은 `new -s`, `ls`, `attach -t` 셋이다. 세션이 창과 함께 죽으면 안 되기 때문이다. 주된 쓰임은 오래 도는 프로그램(Claude Code, Codex, Microsoft FreeHand 같은 에이전트)을 창이나 데스크톱 세션이 어떻게 되든 살려 두는 것이다. subline-terminal은 그 셋을 GUI 터미널로 만든 것이다. 터미널 안의 터미널이 아니어서 prefix 키가 없고, 스크롤, 핀치 확대, 터치 선택, 입력기를 터미널이 직접 다룬다. 같은 사람이 만드는 Wayland 데스크톱 [subline](https://github.com/joonhoekim/subline)의 레포에서 제안으로 시작했고 같은 감각으로 만들지만, subline에 의존하지 않는다: 어느 Wayland 데스크톱에서나, macOS와 Windows에서도 돈다. pane은 나중에 넣었다. 타일링 창 관리자 없이 쓰는 사용자를 위한 것이다.

## 지금 상태

개인 프로젝트이고 실험적이다. 설정 형식, 명령, 데몬과 터미널 사이의 프로토콜은 예고 없이 바뀐다. 문서는 한국어와 영어로 있다. 시작할 곳:

- [설치](docs/install.ko.md): NixOS, Linux, macOS, Windows
- [사용 안내](docs/guide.ko.md): 명령, 키, 설정
- [설계](docs/design.ko.md): 원칙과 설계 문서의 지도
- [코드 구조](docs/architecture.ko.md): 크레이트와 의존 방향, 데몬과 창의 모델, 바꾸려는 것마다 어디서 읽기 시작하는지
- [테스트](docs/testing.ko.md): 바꾼 것을 무엇으로 확인하는지
- [AGENTS.md](AGENTS.ko.md): 이 레포에서 일하는 에이전트를 위한 규칙

## 설치

[릴리스](https://github.com/joonhoekim/subline-terminal/releases/latest)에서 플랫폼의 패키지를 받는다. 빌드 도구는 필요 없다.

| 플랫폼 | 받을 파일 | 설치 |
| --- | --- | --- |
| macOS 13 이상 | `subline-terminal-macos-VERSION.zip` | 압축을 풀고 그 폴더에서 `bash install-app.sh` |
| Windows 10 1809 이상 | `subline-terminal-windows-VERSION-setup.exe` | 연다 |
| Linux(Wayland, glibc 2.35 이상) | `subline-terminal-linux-ARCH-VERSION.tar.gz` | 압축을 풀고 그 폴더에서 `bash install.sh` |
| NixOS | 없다 | 레포의 flake |

패키지는 서명하지 않았다. 처음 열 때 할 일, 업데이트, 지원하는 Linux 배포판은 [설치](docs/install.ko.md#릴리스에서-설치)에 있다.

## 빌드

Rust 1.98 이상이 필요하다. Linux는 Wayland 전용이고, macOS는 13 이상, Windows는 10 1809 이상이다. Debian에서는:

    sudo apt install build-essential pkg-config libwayland-dev libxkbcommon-dev libegl1 libgles2
    cargo build --release

macOS에서는 Xcode Command Line Tools가 필요하다(`xcode-select --install`). Windows에서는 Rust의 MSVC 툴체인과 Visual Studio Build Tools의 C++ 도구, Git for Windows가 필요하다. NixOS에서는 레포의 `flake.nix`가 패키지를 제공하고, `nix develop`의 셸에서 빌드한다.

`tools/install.sh`는 NixOS를 뺀 모든 플랫폼에서 빌드해 설치하고, Linux와 macOS에서는 돌고 있는 데몬이 세션을 유지한 채 새 버전이 된다. 나머지는 [설치](docs/install.ko.md)에 있다.

테스트는 `cargo test`나, 코어를 모두 쓰고 바꾼 것만 고르는 `tools/test.py`다([테스트](docs/testing.ko.md#테스트-돌리기)). 데몬 테스트는 진짜 데몬을 테스트 전용 소켓에 띄우고, 창 테스트는 진짜 창을 headless [subline](https://github.com/joonhoekim/subline)에 띄운다. subline이 없으면 창 테스트는 건너뛴다.

## 라이선스

GPL-3.0-or-later. [LICENSE](LICENSE)를 보고, 상표, 바탕이 된 소프트웨어, 실어 둔 색 테마의 출처는 [NOTICE.md](NOTICE.md)를 본다.
