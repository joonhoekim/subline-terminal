# AGENTS.md — subline-terminal에서 일하는 에이전트를 위한 규칙

[English](AGENTS.md)

사용자가 `slt`라고 하면 `subline-terminal`을 뜻한다. 셸에서는 `subline-terminal`을 쓴다.

## 먼저 읽을 것

- [설계](docs/design.ko.md): 원칙과 주제별 설계 문서의 지도. 설계 문서에 적힌 것이 지금의 동작이다.
- [코드 구조](docs/architecture.ko.md): 크레이트와 의존 방향, 데몬과 창의 모델, 바꾸려는 것마다 어디서 읽기 시작하는지.
- [테스트](docs/testing.ko.md): 무엇을 바꾸면 무엇을 돌리는지, 도구의 사용법.
- [미결 질문](docs/open-questions.ko.md): 아직 정하지 않은 것. 여기 있는 것은 임의로 정하지 않는다. 가장 단순한 동작으로 두고 `TODO(미결)`을 달거나 개발자에게 묻는다.
- [로드맵](docs/roadmap.ko.md): 아직 하지 않은 일과 아이디어.
- [사용 안내](docs/guide.ko.md), [설치](docs/install.ko.md): 사용자가 읽는 문서. 동작을 바꾸면 함께 고친다.
- [릴리스](docs/releasing.ko.md): 버전을 매기는 규칙, 릴리스를 만드는 순서, 릴리스 workflow.
- `local/`(git이 무시한다): 있으면 그 기계의 사정(접속, 기기마다의 절차, 커밋 작성자와 푸시, 개발자를 부르는 법, 기기에서 확인할 것)이 `local/dev.md`에 있다.

## 구조

| 크레이트 | 바이너리 | 맡는 일 |
| --- | --- | --- |
| `crates/proto` | — | 데몬과 클라이언트가 맞춰야 하는 것. 프로토콜(메시지와 `VERSION`, 버전이 다른 둘이 함께 쓰는 메시지, 길이를 앞에 붙인 postcard 프레임, 넘기는 배치의 형식, 그림 칸의 표시), 소켓 경로, 클라이언트의 연결(데몬에 붙기·띄우기·핫 리스타트 요청), 다른 기계의 데몬에 ssh로 붙기(중계, `proxy`), 세션에 주는 환경, 명령 줄을 낱말로 읽고 프로그램을 PATH에서 찾는 규칙, 화면의 링크·주소·파일 경로 찾기(`links.rs`), 사진에서 위치 지우기(`photo.rs`), 세션 이름 후보, 셸 연동 스크립트 |
| `crates/daemon` | `subline-terminald` | 세션을 소유한다. 아래 표 |
| `crates/surface` | — (패키지 `subline-terminal-surface`) | 창과 렌더러에 독립적인 화면 조작. 키와 붙여넣기(`keys.rs`), 마우스 보고와 휠(`mouse.rs`), 붙여넣는 글에서 보이지 않는 문자 빼기(`hidden.rs`), 선택과 복사(`selection.rs`), 스크롤 물리와 기록 위치, 세로 스크롤바 계산(`scroll.rs`), 그림 셀 좌표(`picture.rs`), 결합 글자와 조판(`glyphs.rs`, `font.rs`), 팔레트(`palette.rs`), 셀 도형과 장식(`boxes.rs`, `decoration.rs`) |
| `crates/core` | — (패키지 `subline-terminal-core`) | 창에 의존하지 않는 core. 창 시스템과 OS의 크레이트를 쓰지 않는 라이브러리다. 아래 표 |
| `crates/terminal` | `subline-terminal`, Windows의 `subline-terminalw` | 바이너리. `main.rs`는 명령 줄을 읽어 넘기기만 한다. 창을 열지 않는 명령은 `cli/`, 플랫폼마다의 창은 `platform/`. 아래 표 |
| `crates/gateway` | `subline-terminal-gateway` | 휴대폰 브라우저의 페이지(`serve`, [설계](docs/design/web.ko.md)). `subline-terminal`의 명령을 불러 세션에 닿고, 데몬의 프로토콜은 쓰지 않는다. 서버(`server.rs`), 요청의 검사(`access.rs`), 기기와 링크(`store.rs`), 명령 실행(`terminal.rs`), 기기에서 온 파일(`files.rs`), `slc`로 하는 새 작업(`work.rs`), 페이지(`page/`) |
| `crates/testkit` | — | 테스트가 함께 쓰는 것: 상태가 될 때까지 기다리기, 임시 폴더, 새 버전 설치, 테스트마다의 데몬과 그 클라이언트(`daemon::{Daemon, Client}`), 다른 프로토콜의 데몬인 척하는 stub 데몬(`stub_daemon`, example `stub-daemon`) |

`crates/daemon`:

| 맡는 일 | 자리 |
| --- | --- |
| 세션(프로그램이 바뀌어도 그대로인 것)과 그 프로그램(PTY의 프로세스, 출력을 읽어 넣는 터미널, 입력하고 보내지 않은 글, hook으로 알린 에이전트의 프로세스들), 셸 띄우기, 사용자가 돌아왔을 때 새 출력이 시작하는 자리, 메모리가 모자라 끝난 것 알아보기, 스레드가 함께 쓰는 것의 잠금 | `session.rs`, `program.rs`, `draft.rs`, `agent.rs`, `shell.rs`, `returning.rs`, `memory.rs`, `ids.rs`, `sync.rs` |
| PTY, PTY를 읽어 `alacritty_terminal::Term`에 넣는 루프 | `pty.rs`, Windows는 `pty_windows.rs`, `event_loop.rs` |
| 해석기가 버리는 것을 출력에서 알아보기(알림, 상태, 프롬프트), 질의의 답, 그림 | `output.rs`, `scan.rs`, `answers.rs`, `pictures/` |
| 화면 자르기, 줄을 글로 읽기(프롬프트, 명령 이력, 마지막 줄들), 히스토리에서 찾기, 바이트로 붙은 클라이언트 | `screen.rs`, `text.rs`, `find.rs`, `tap.rs` |
| 클라이언트와 세션, 요청과 이벤트가 그것들에 하는 일, 옆에 띄우기와 창에 배치 묻기, 닫힌 창의 배치, 클라이언트가 쥔 잠금과 권한 요청 | `daemon/`, `server.rs`, `layouts.rs`, `locks.rs`, `permissions.rs` |
| 핫 리스타트: 넘기는 상태의 형식과 exec, 터미널을 다시 그리는 바이트 | `hot_restart/`, `daemon/hot_restart.rs`, `dump.rs` |
| 데몬 테스트(주제마다 파일 하나, 함께 쓰는 것은 `helpers.rs`) | `tests/sessions/` |

`crates/core`: 입력을 받아 상태를 바꾸고, 창이 할 일을 `Effect`로, 그릴 것을 프레임으로 만든다.

| 맡는 일 | 자리 |
| --- | --- |
| 창 하나의 상태(`View`): pane, 트리마다 기억하는 뷰, 데몬과의 연결, 사이드바, 키·포인터·손가락, 스크롤, 덮는 패널, 문맥 줄, pane 사이를 오가는 것의 표시, probe가 읽는 값. core 테스트는 주제마다 파일 하나로 `view/tests/`에 있다 | `view/` |
| pane의 배치: 배치 방식과 트리, 사각형 셈, 한 pane에서 다른 pane까지 경계를 따라가는 길, docking, 넘기고 보관하는 배치의 형식. `view/`를 모른다 | `panes/`, `rect.rs` |
| 프레임을 정점으로 만들기, 글자 아틀라스 | `scene/` |
| 글자와 그리기: 글꼴, 상단 바 아이콘, 그림, 색과 색 테마(`crates/core/colors/`), 터미널의 화면을 칸에 그리기 | `style.rs`, `font.rs`, `boxes.rs`, `picture.rs`, `palette.rs`, `color_themes.rs`, `tui.rs` |
| 입력: 터미널의 동작과 기본 키, 스크롤바 배치, hints, 링크를 여는 프로그램, 찾기 | `bindings.rs`, `scrollbar.rs`, `hints.rs`, `opener.rs`, `find.rs` |
| 터미널의 화면: 세션 목록과 창을 덮는 페이지, 설정 페이지, 도움말, command palette와 그것이 보이는 기계, 메뉴, 화면의 말 | `picker/`, `settings/`, `help.rs`, `command_palette.rs`, `machines.rs`, `context_menu.rs`, `lang/` |
| 설정 파일과 스키마, 설정의 이름 붙은 값의 enum | `config.rs`, `edition.rs`, `choice.rs` |
| 창과 CLI가 함께 쓰는 규칙: 세션의 상태를 짐작하기, 세션을 트리로 늘어놓는 순서, 창이 무엇으로 열리는지와 그 명령 줄, git 작업 트리, 내장 프롬프트와 그 테마(`crates/core/themes/`), 명령 줄의 옵션 읽기 | `activity.rs`, `tree.rs`, `start.rs`, `options.rs`, `worktree.rs`, `prompt.rs` |
| 플랫폼의 창들이 똑같이 하는 일: 데몬의 알림을 읽는 스레드, 창과 따로 도는 프로그램 띄우기, probe 서버, 창의 기본 크기와 최소 크기 | `window.rs`, `window/` |

`crates/terminal`:

| 맡는 일 | 자리 |
| --- | --- |
| 창을 열지 않는 명령: 세션을 만들고 읽고 끝내기, 상태(`ls --json`, `status`, `say`, `peers`, `wait`), 에이전트의 권한 요청에 답하기(`permissions`, `answer`), 에이전트 인계 메모(`msg`), `hook`, `skill`, `config`, `prompt`, tmux 호환, `attach --here`, 옆에 띄우기, `layout`, 열린 창(`windows`), `remote`(다른 기계의 데몬에 ssh로) | `cli/` |
| Wayland의 창(smithay-client-toolkit), GLES, text-input-v3, 클립보드, 포인터 모양, 터치패드 핀치, 분수 배율, 알림과 데스크톱의 밝기 모드(D-Bus, `zbus`), 데스크톱의 앱으로 링크 열기 | `platform/linux/` |
| AppKit의 창(objc2, 한 프로세스에 창 여럿), Metal, 입력기 클라이언트, 메뉴 막대, 알림 | `platform/macos/` |
| macOS 호스트에 내장하는 터미널 뷰와 로컬 데몬 연결 | `lib.rs`, `platform/macos/{embedded,local}.rs` |
| Win32의 창, Direct3D 11, IMM32, 클립보드, 정밀 터치패드 | `platform/windows/` |
| CLI 테스트와 창 테스트(주제마다 파일 하나), 창 테스트의 하네스(`rig.rs`) | `tests/cli/`, `tests/window/` |
| 같은 예시 세션을 macOS 창의 렌더러로 그려 비교하는 [Design Lab](docs/testing.ko.md#design-lab) | `examples/design-lab/`, `tools/design-lab.py` |

`site/`는 크레이트가 아니다. 레포의 Markdown을 웹사이트로 그린다([`site/README.md`](site/README.md)).

`skills/`는 크레이트가 아니다. 에이전트에게 명령을 가르치는 skill(`skills/subline-terminal/SKILL.md`)이 있고, 바이너리가 그것을 품어 `subline-terminal skill`이 출력하고 설치한다([에이전트에게 제공하는 것](docs/design/agents.ko.md)).

`.agents/skills/slt-goal/`은 현재 대화에서 목표를 정하고 작업을 이어가는 프로젝트 skill이다. Python 실행 도구가 subline-terminal 세션에 새 자문을 구하고 작업 에이전트의 결정을 센다([사용 안내](docs/guide.ko.md#목표를-정하고-작업-이어가기)). `python3 tools/goal-test.py`로 테스트한다.

`examples/`는 크레이트가 아니다. 명령을 쓰는 프로그램으로, 그대로 실행해 보고 고쳐 쓰는 예제가 있다. `examples/harness/`는 멤버들을 옆 pane에 띄우는 오케스트레이터이고([`examples/harness/README.md`](examples/harness/README.md)), CLI 테스트가 실행한다. `examples/orca/`는 Orca의 에이전트를 보이는 세션과 워크스페이스의 세션을 끝내는 Orca archive script이고([`examples/orca/README.md`](examples/orca/README.md)), CLI 테스트가 실행한다.

표는 맡는 일을 기준으로 적는다. 구조를 바꾸면 이 표도 고친다.

프로토콜(`crates/proto`의 메시지)을 바꿀 때:

- `proto::VERSION`을 올린다. 프로토콜을 바꾸는 단계마다 올려, enum이 다른 두 빌드가 같은 버전으로 붙지 않게 한다.
- 새 variant는 enum의 끝에 붙인다.
- 버전이 다른 클라이언트와 데몬은 네 메시지만 함께 쓴다: `Request::Hello`, `Request::HotRestart`, `Notice::Hello`, `Notice::Error`. 새 클라이언트가 이전 버전의 데몬을 핫 리스타트시키는 데 쓰므로, 이 넷은 제 enum의 맨 앞에 있고 처음 공개한 프로토콜(`compat::BASELINE`)부터 모든 버전에서 자리와 필드가 같다. `crates/proto`의 테스트가 그 바이트를 고정한다([데몬과 터미널 사이](docs/design/protocol.ko.md)).
- [이전 버전에서 핫 리스타트하는 테스트](docs/testing.ko.md#이전-버전에서-핫-리스타트)를 돌린다.

핫 리스타트로 넘기는 상태(`crates/daemon`의 `hot_restart/`)를 바꿀 때는 [형식의 규칙](docs/design/sessions.ko.md#넘기는-상태의-형식)을 따르고 같은 테스트를 돌린다.

## 빌드와 테스트

- 빌드는 `cargo build`, 테스트는 `tools/test.py`다. 바꾼 것이 깨뜨릴 수 있는 테스트만 돌리고, `quick`, `sessions`, `window`, `full`로 단계를 고른다([테스트 돌리기](docs/testing.ko.md#테스트-돌리기)). Rust의 버전은 `Cargo.toml`의 `rust-version`이다.
- `main`으로 가는 푸시와 풀 리퀘스트는 CI(`.github/workflows/ci.yml`)가 Linux, macOS, Windows에서 서식, clippy, 테스트를 돌린다([테스트](docs/testing.ko.md#ci)).
- 경고는 0으로 둔다. 쓰지 않는 코드는 `allow(dead_code)`로 남기지 않고 지운다. 예외는 둘이다: 창 테스트의 하네스(`crates/terminal/tests/window/rig.rs`의 `#![allow(dead_code)]`: 테스트마다 쓰는 것이 달라서다)와, 테스트만 부르는 항목 하나에 단 `#[cfg_attr(not(test), allow(dead_code))]`다. 크레이트나 모듈 전체에는 달지 않는다.
- `crates/core`의 `pub`은 바이너리가 쓰는 것만이다. `python3 tools/core-surface.py`가 `crates/terminal`이 쓰지 않는 `pub` 항목을 찾아 실패한다. core 안에서만 쓰는 것은 `pub(crate)`나 그보다 좁게 둔다.
- core는 창 시스템과 OS의 크레이트에 의존하지 않는다. 그런 것이 필요한 일은 `Effect`로 창에 시킨다.
- 테스트는 시간이 아니라 상태를 기다린다. 기대한 값이 될 때까지 짧게 되풀이해 묻고(10초를 넘으면 실패) 고정 시간을 자지 않는다. 환경이 없어 건너뛰는 테스트는 건너뛴다고 찍는다.
- 테스트를 쓸 때([테스트가 지키는 것](docs/testing.ko.md#테스트가-지키는-것)):
  - 테스트 하나는 동작 하나를, 그 동작이 보이는 가장 낮은 층에서 본다. 창 테스트는 진짜 창에서만 보이는 것에만 쓴다.
  - 테스트는 다른 테스트와 함께 돈다. nextest에서는 프로세스로, `cargo test`에서는 스레드로 돈다. 폴더와 소켓은 부를 때마다 다른 것을 주는 `testkit`의 것(`Scratch`, `Daemon`)을 쓴다. static, 환경 변수, 현재 폴더는 `cargo test`에서 함께 쓰인다.
  - 모든 기다림에는 끝이 있다. 테스트가 띄운 스레드나 소켓을 기다릴 때도 그렇다(read timeout, `recv_timeout`). 끝이 없으면 실패가 멈춘 실행으로 나타난다.
  - 한 번 읽은 상태는 마지막 입력 전의 것일 수 있다. 입력이 만드는 상태를 기다린 뒤에 비교한다.
  - 코어를 모두 쓰면 가장 긴 테스트가 전체 시간을 정한다. 3초를 넘는 테스트는 이유를 찾는다. 대개 셀마다 페이지 전체를 그리거나, debug 빌드를 복사하거나, 더 짧게 정할 수 있는 시간을 다 기다린다.
  - 가끔 실패하는 테스트를 통과할 때까지 다시 돌리지 않는다. 테스트와 프로그램 가운데 무엇이 틀렸는지 찾는다. 원인이 프로그램의 진짜 race일 때가 많다.
- 쓰고 있는 데몬과 세션을 건드리지 않는다. 테스트와 도구는 전용 소켓(`SUBLINE_TERMINAL_SOCKET`)의 데몬을 쓴다.
- 바꾼 것에 따라 돌리는 것(자세한 것은 [테스트](docs/testing.ko.md)):

  | 바꾼 것 | 돌릴 것 |
  | --- | --- |
  | 무엇이든 | 고치는 동안 `tools/test.py`, 커밋하기 전에 `tools/test.py full`, `cargo fmt --check`, [clippy](docs/testing.ko.md#clippy) |
  | `crates/core`의 `pub` | `python3 tools/core-surface.py` |
  | 플랫폼이 함께 쓰는 코드(`crates/core`, `surface`, `proto`, `daemon`, `crates/terminal`의 `cli/`) | [`tools/clippy.sh`](docs/testing.ko.md#clippy)로 세 타깃 모두 |
  | Linux의 창(`platform/linux/`), 창에서 보이는 동작 | [창 테스트](docs/testing.ko.md#창-테스트)(`tools/test.py window`, headless subline이 있어야 돌고 없으면 건너뛴다고 찍는다) |
  | macOS·Windows의 창 | [probe 창](docs/testing.ko.md#probe)에서 `png PATH`로 그림을 받아 본다. macOS에서는 창 테스트도 돌린다. probe만 쓰는 테스트가 거기서 돈다 |
  | 프로토콜, 핫 리스타트로 넘기는 상태 | [이전 버전에서 핫 리스타트하는 테스트](docs/testing.ko.md#이전-버전에서-핫-리스타트) |
  | 그리기(글자, 프롬프트 테마, 배치) | [`tools/shot.sh`](docs/testing.ko.md#스크린샷)로 스크린샷 |
  | 큰 출력이 지나는 경로(PTY 읽기, 해석, 화면 보내기) | [`tools/bench.sh`](docs/testing.ko.md#처리량) |
  | macOS에서 AppKit이 먼저 받는 키 | [`tools/macos-keys.sh`](docs/testing.ko.md#macos의-키) |
  | 설치 스크립트, 패키지 | `tools/install-test.sh`와 [설치한 뒤 확인](docs/testing.ko.md#설치한-뒤-확인), Windows의 setup은 `tools/windows-setup-test.ps1` |
  | 버전, 릴리스 스크립트(`tools/release*.sh`), Linux 패키지, 릴리스 workflow | [`tools/release-test.sh`, `tools/package-linux-test.sh`, dry run](docs/testing.ko.md#릴리스) |
  | README의 그림(`docs/figures/`)에 보이는 것 | [`tools/figures.sh`](docs/testing.ko.md#readme의-그림)로 다시 찍는다(macOS) |
  | 예제 하네스가 쓰는 명령, `examples/harness/` | `tools/test.py sessions -- the_example_harness`([예제 하네스](docs/testing.ko.md#예제-하네스)) |
  | Orca 예제가 쓰는 명령, `examples/orca/` | `tools/test.py sessions -- the_example_orca`([Orca 예제](docs/testing.ko.md#orca-예제)) |
  | 문서(더하기, 옮기기, 링크), `site/` | [웹사이트](docs/testing.ko.md#웹사이트)의 build와 check |

- subline에 의존하지 않는다. subline이 떠 있어야 도는 코드는 두지 않는다(창 테스트만 headless subline을 쓰고, 없으면 건너뛴다).
- 경로(`/usr/...`)나 배포판 전용 명령을 하드코딩하지 않는다.

## 작업 규칙

- 단계마다 커밋하고, 커밋 전에 staged diff를 확인한다.
- 커밋 메시지는 영어로 쓴다. 제목은 `영역: 지금 참인 것`이고(예: `Panes: the pointer over a border shows which way it drags`), 본문에 배경과 이유를 쓴다.
- 서식은 `cargo fmt`다(`rustfmt.toml`). 서식만 바꾼 것은 따로 커밋한다.
- 주석은 doc 주석(`//!`, `///`)으로 쓴다. 그 파일이나 항목이 무엇을 하는지와, 코드만 읽어서는 알 수 없는 제약을 영어로 짧게 쓴다. 코드가 하는 일을 따라 읽는 주석, 전에는 어땠는지, 결정에 이른 과정이나 대화를 가리키는 말은 쓰지 않는다. 배경과 이유는 커밋 메시지에 쓴다.
- doc 주석은 그 항목과 함께 옮기고 함께 지운다.
- `unsafe`에는 왜 괜찮은지를 `// Safety:` 한 줄로 단다.
- 설계와 다르게 구현해야 하면 코드에서 우회하지 말고 설계 문서를 고치는 것부터 제안한다.
- 기능마다 테스트를 함께 넣는다. 단위, 데몬, core, 창 가운데 맞는 [층](docs/testing.ko.md#층)에 넣는다.
- 직접 써 봐야 아는 것(손에 닿는 느낌, 보이는 모습)은 작업을 끝낼 때 짧게 알린다. 자동으로 확인할 수 있는 것은 묻지 않는다.

## 글 쓰는 규칙

문서, 커밋 메시지, 코드 주석, UI의 문구에 모두 적용한다.

- 용어를 억지로 번역하지 않는다. 그 분야 개발자들이 실제로 쓰는 말을 쓴다: 정착된 음차(빌드, 테스트, 버전, 캐시)나 원어 그대로(build, variant, hook, pane). "build 한다"나 "빌드한다"라고 쓰면 된다. "짓는다"는 아무도 쓰지 않는 억지 번역이다. 같은 이유로 "시험"(테스트), "판"(버전), "깐다"(설치한다), "박는다"(하드코딩한다), "갈아타기"(핫 리스타트)를 쓰지 않는다. "낸다", "내놓는다"도 쓰지 않는다: 하는 일에 맞게 만든다, 출력한다, 돌려준다, 제공한다, 띄운다라고 쓴다. "잰다"는 측정한다라고 쓴다.
- 불필요한 비유를 하지 않는다. 일어나는 일을 그대로 쓴다.
- 프로그램을 쓰는 이는 사용자, 이 레포에서 일하는 이는 개발자다. 세션의 PTY 크기를 정하는 클라이언트는 코드의 이름대로 `owner`다. "사람", "주인"이라 쓰지 않는다.
- 영어로 쓰는 글(영어 문서, 커밋 메시지, 코드 주석)은 현재형 평서문으로 짧게 쓴다. 철자는 영국식이다(colour, behaviour, normalise). 설정 키와 UI의 문구처럼 프로그램에 있는 말은 그 철자 그대로 쓴다(`colors.theme`). 용어는 코드의 이름과 UI의 영어 문구(`crates/core/src/lang/en.rs`)를 따른다.

## 문서를 쓸 때

- 문서에는 지금의 동작과 그 이유만 쓴다. 누가 언제 정했는지, 전에는 어땠는지, 무엇을 측정해 봤는지, 끝낸 일의 기록은 커밋 메시지에 쓴다. 날짜와 단계 번호를 적지 않고, 누군가의 말을 옮겨 적지 않는다.
- 문서는 한국어 `X.ko.md`와 영어 `X.md`로 나란히 둔다. `NOTICE.md`, `site/README.md`, `examples/harness/README.md`, `examples/orca/README.md`와 `skills/`의 것은 영어만 있다.
- 한쪽을 고치면 같은 커밋에서 다른 쪽도 고친다. 둘이 다르면 한국어가 원본이다.
- 두 언어의 문서는 제목이 같은 순서로 하나씩 대응한다. 읽던 곳에서 언어를 바꿀 수 있게 하기 위해서다. 문서의 제목 바로 아래 줄에 다른 언어의 문서로 가는 링크를 둔다.
- 한국어 문서의 링크는 `.ko.md`를, 영어 문서의 링크는 `.md`를 가리킨다.
- 한 문단에 한 규칙. 긴 문단 대신 소제목, 목록, 표를 쓴다.
- 한 가지는 한 문서에만 쓰고, 다른 곳에서는 링크한다.
- 정하지 않은 것은 [미결 질문](docs/open-questions.ko.md)에 "지금"의 동작, "아는 것"과 함께 두고, 본문에서는 그 문서로 링크한다. 그 밖의 표기(확정, 잠정)는 쓰지 않는다: 적힌 것이 지금의 동작이고 숫자는 설정이다.
- 앞으로 할 일과 아이디어는 [로드맵](docs/roadmap.ko.md)에만 둔다. 써 보고 알게 된 것은 프로그램이 바뀌어야 하면 로드맵에, 에이전트가 일하는 법이고 어느 사용자에게나 맞으면 `skills/subline-terminal/`에 적는다. 후기만 모으는 문서는 만들지 않는다.
- 설계는 주제마다 `docs/design/`의 문서 하나다. 새 문서는 [설계](docs/design.ko.md)의 지도에 넣는다.
- 설정 키는 그 결정에 걸린 것만 적는다. 모든 키의 설명, 종류, 기본값의 출처는 `subline-terminal config schema`다.
- 쓰는 법은 [사용 안내](docs/guide.ko.md)에, 설치는 [설치](docs/install.ko.md)에, 검증 방법과 도구는 [테스트](docs/testing.ko.md)에 둔다. 설계 문서는 무엇을 하고 왜 그런지를 적는다.
- 개발자 한 사람의 기계, 계정, 절차는 레포에 적지 않는다. `local/dev.md`에 둔다.
- 링크와 앵커는 고친 뒤에 실제로 가리키는 곳이 있는지 확인한다.
