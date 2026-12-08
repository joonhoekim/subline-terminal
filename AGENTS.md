# AGENTS.md — subline-terminal에서 일하는 에이전트를 위한 규칙

설계의 기준은 [docs/design.md](docs/design.md), 남은 일과 기기에서 확인할 것은 [docs/plan.md](docs/plan.md)다. 결정 표기는 subline과 같다: \[확정\]/\[잠정\]/\[미결\].
\[미결\]은 임의로 정하지 않는다. 가장 단순한 동작으로 두고 `TODO(미결)`을 달거나 사람에게 묻는다.

이 레포는 2026-10-17 `~/subline`에서 돌던 세션에서 시작했다. subline(주인의 Wayland 컴포지터·셸, `~/git/subline`)의 일은 그 레포의 `AGENTS.md`를 따라 그쪽에서 한다(여기서 찾은 subline 버그도).

## 구조

| 크레이트 | 바이너리 | 하는 일 |
| --- | --- | --- |
| `crates/proto` | — | 메시지(postcard, length-prefixed), 소켓 경로, 데몬에 붙기·띄우기·핫 리스타트 요청 |
| `crates/daemon` | `subline-terminald` | 세션: 자체 PTY(`pty.rs`), `alacritty_terminal::Term`, 화면 자르기(`screen.rs`), 핫 리스타트(`upgrade.rs`, `dump.rs`: 새 데몬이 세션을 넘겨받는다), 프롬프트 표시·명령 이력·세션의 마지막 줄들(`lines.rs`) |
| `crates/terminal` | `subline-terminal` | 창에 의존하지 않는 core(`view/`: 입력을 받아 상태를 바꾸고 `Effect`로 창이 할 일을 내놓는다)와 프레임 만들기(`scene.rs`), Linux의 창(`linux/`: sctk, GLES `render.rs`, 입력기 `ime.rs`, 클립보드), macOS의 창(`macos/`: AppKit을 objc2로, Metal `render.rs`, 입력기 클라이언트 `view.rs`, 한 프로세스에 창 여럿), 글꼴(`font.rs`), 키(`keys.rs`), 스크롤 물리(`scroll.rs`), 선택, 세션 목록(`picker.rs`: 사이드바와 창을 덮는 페이지), 도움말 페이지(`help.rs`), macOS의 메뉴 막대(`macos/menu.rs`), 세션의 상태·마지막 줄 알리기와 Claude Code hook(`status.rs`), 설정 |
| `crates/testkit` | — | 테스트가 함께 쓰는 것: 상태가 될 때까지 기다리기, 임시 폴더, 새 버전 설치 |

프로토콜을 바꾸면 `proto::VERSION`을 올리고, 이전 버전에서 핫 리스타트하는 테스트를 돌린다(`git worktree`로 이전 버전을 release로 빌드하고 `OLD_BUILD=그 target/release cargo test -p subline-terminal --test window older`, 데몬 쪽은 `-p subline-terminald --test sessions older`). `Request::Hello`와 `Notice::Hello`는 모든 버전에서 첫 variant이고 바꾸지 않는다(새 클라이언트가 이전 버전의 데몬을 핫 리스타트시키는 데 쓴다). 새 variant는 enum 끝에 붙인다.

## 개발 루프

- 작업은 태블릿에서 한다(`user@192.0.2.2:~/git/subline-terminal`). 빌드는 네이티브(aarch64), `cargo build`, `cargo test`.
- `cargo test`: 단위 테스트, 데몬 통합 테스트(`crates/daemon/tests`, 데몬을 테스트 전용 소켓으로 띄운다), 창 테스트(`crates/terminal/tests/window.rs`, 하네스는 `tests/rig`: 격리한 headless subline에 창을 띄우고 subline IPC로 키·포인터·터치를 넣고, 창의 상태는 `$SUBLINE_TERMINAL_PROBE` 소켓으로 읽는다. subline은 `$SUBLINE`, `~/git/subline/target/release/subline`, PATH 순으로 찾고 없으면 건너뛴다. `RIG_LOG=subline=debug`로 subline 로그를 남긴다). NixOS에서는 `nix develop -c cargo test`(devShell이 readline 있는 bash와 libGL을 준다).
- 창 테스트는 한 번에 하나씩 돈다. 상태가 기대한 값이 될 때까지 짧게 묻고(10초 넘으면 실패) 고정 시간을 자지 않는다. 픽셀은 견주지 않고 스크린샷이 비어 있지 않은지만 본다. 테스트의 subline은 `keyboard.input_method = "external"`로 띄운다(기본인 내장 한글은 영문 키를 조합한다). 터치 재생은 이벤트를 한꺼번에 보내므로 스크롤의 속도는 Wayland 이벤트의 시각으로 잰다. 하네스는 설정에 `sidebar`가 없으면 `sessions.sidebar = false`를 넣는다.
- 경고는 0으로 둔다. 플랫폼 하나에서만 쓰는 core의 항목은 그 항목에 `#[cfg_attr(…, allow(dead_code))]`를 단다(크레이트 전체에 허용하지 않는다). 커밋 전에 `cargo fmt --check`와 clippy를 본다. clippy는 rustup의 것이라 flake의 rustc와 버전이 달라 target을 따로 쓴다: `nix develop -c sh -c 'PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=target/clippy cargo clippy --all-targets'`. macOS와 Windows의 코드도 여기서 본다(링크는 못 해도 검사는 된다, `rustup target add aarch64-apple-darwin x86_64-pc-windows-msvc`): 같은 명령에 `--target aarch64-apple-darwin`, `--target x86_64-pc-windows-msvc`(이 둘은 `nix develop` 없이). 공용 코드를 고치면 세 타깃을 다 돌린다.
- 창을 보는 법: `tools/shot.sh OUT.png [글...|궤적.jsonl...]`. 격리한 headless subline(`--gpu`, `$SUBLINE` 또는 `~/git/subline/target/release/subline`)에 데몬과 창을 띄우고, 글은 세션에 보내고(`subline-terminal send`), 파일은 subline 터치 궤적으로 재생한 뒤 스크린샷을 찍는다. 예: `tools/pinch-out.jsonl`. NixOS에서는 `tools/dev-shot.sh`(빌드하고 libGL을 찾아 준 뒤 shot.sh).
- 맥에서 창을 보는 법: 격리한 소켓(`SUBLINE_TERMINAL_SOCKET`)에 데몬을 띄우고 `$SUBLINE_TERMINAL_PROBE`를 준 창을 연 뒤 probe 소켓에 `png PATH`를 보낸다. 주인의 데몬과 세션을 건드리지 않는다. 맥에서는 `tools/clippy.sh`가 세 타깃의 clippy를 돌린다(Linux 타깃의 빌드 스크립트가 pkg-config로 찾는 라이브러리는 빈 `.pc` 파일로 대신한다. `rustup target add aarch64-unknown-linux-gnu`). Linux의 창 테스트는 태블릿에 남긴다.
- 손으로 해 보는 상황: `tools/try.sh`(터미널 안에서). 큰 출력의 처리량: `tools/bench.sh [MB]`(release 빌드의 데몬을 전용 소켓에 띄워 잰다. 쓰고 있는 세션은 건드리지 않는다).
- NixOS에서 작업 트리를 띄우기: `tools/dev.sh [인자...]`(flake의 개발 환경에서 빌드하고, 전용 소켓 `$XDG_RUNTIME_DIR/subline-terminal-dev.sock`의 데몬에 붙는다. 쓰고 있는 세션은 설치된 데몬에 그대로 있다).
- 기기에 설치: `tools/install.sh`(release로 빌드해 `~/.local/bin`에 설치하고, 돌고 있는 데몬을 세션을 유지한 채 핫 리스타트한다). macOS에서는 `~/Applications/subline-terminal.app`을 만들고 명령을 `~/.local/bin`에 링크한다(`tools/macos-bundle.sh`, `tools/macos-install-app.sh`). 다른 맥으로 옮길 zip은 `tools/package-macos.sh`. 맥에서는 Nix 설정(nix-darwin)을 고칠 일이 없다: flake는 Linux만 내고, 앱은 `tools/install.sh`만으로 바뀐다. 주인의 맥에서는 늘 그 맥의 서명 신원으로 설치한다: `SUBLINE_TERMINAL_SIGN="$(id -un) local codesign" tools/install.sh`(신원은 `security find-identity -v -p codesigning`). 신원 없이 설치하면 ad hoc 서명이라 개인정보 보호 권한(로컬 네트워크, 폴더, Device Control)이 끊긴다. `codesign -d -r- ~/Applications/subline-terminal.app`이 `certificate leaf`를 내면 맞고 `cdhash`면 다시 설치한다. 설치한 앱은 `~/Applications`에 있어 재부팅 뒤에도 그대로다. 주인의 시스템 rebuild는 이 레포의 HEAD가 마지막으로 설치한 커밋(`~/.local/bin/.subline-terminal.commit`)과 다를 때 같은 스크립트로 다시 설치한다. 주인이 바뀐 것을 제 창에서 보려면 설치해야 한다(작업 트리의 빌드는 테스트와 probe 창에만 쓰인다).
- 설치한 뒤 확인: `subline-terminal ls`로 세션이 그대로인지, `subline-terminal ls --json`으로 데몬이 아는 값(`tail`, `status` 등)을, `~/.local/state/subline-terminal/terminal.log`의 `takes over`로 창이 새 버전으로 넘어갔는지 본다. 프로토콜을 올린 커밋도 같은 방법으로 설치한다(핫 리스타트가 이전 버전의 데몬을 넘겨받는다).
- Claude Code의 세션이 사이드바에 마지막 답변을 보이려면 `~/.claude/settings.json`에 `subline-terminal hook claude`가 걸려 있어야 한다([docs/guide.md](docs/guide.md)의 hook 블록). 없으면 입력 칸 둘레의 글이 보인다. 그 설정은 주인의 것이라 묻고 고친다. Windows(Git Bash)에서는 `install.sh`가 `tools/windows-install.ps1`을 부르고, 다른 PC로 옮길 zip과 setup.exe는 `tools/package-windows.sh`(Inno Setup 6), 그 setup의 테스트는 `tools/windows-setup-test.ps1`.
- macOS의 맥(`/Users/user/git/subline-terminal`)에서도 일한다: 단위·데몬·core 테스트가 돌고, 창은 `$SUBLINE_TERMINAL_PROBE`를 주면 뒤에 떠서 키보드를 가져가지 않는다(`png PATH`로 그림을 받는다). 창 테스트(headless subline)는 태블릿에서만 돈다. AppKit이 먼저 받는 키(Cmd·Option+방향키)가 프로그램에 무엇으로 가는지는 `tools/macos-keys.sh`가 본다(창이 몇 초 앞에 뜬다. 이 스크립트를 돌리는 터미널 앱, subline-terminal 안이면 subline-terminal에 개인정보 보호 및 보안의 Device Control and Data Access 권한이 있어야 한다. 서명이 바뀌면 지우고 다시 넣는다). Finder·Dock에서 뜬 앱의 stderr(panic의 backtrace도)는 `~/.local/state/subline-terminal/terminal.log`에 남는다(1MB를 넘으면 `.old`로).
- 셸의 `SUBLINE_SOCKET`은 살아 있는 세션을 가리킨다. 테스트에서 `subline msg`를 쓸 때는 늘 덮어쓴다. 테스트 프로세스는 `/proc/*/environ`의 `XDG_RUNTIME_DIR`로 찾아 끝낸다(`pkill -f`는 자기 셸까지 끝낼 수 있다).
- 주인의 테스트 세션과 데몬은 묻지 않고 끝내도 된다. 주인이 쓰는 세션(예: Claude Code가 도는 것)은 핫 리스타트로 유지한다.
- 사람을 부르는 법(notify), 기기에서 주의할 점은 전역 지침과 subline의 `AGENTS.md`를 따른다. 사람이 봐야 하는 확인은 `docs/plan.md`의 "기기에서 확인할 것"에 모아 두고 한꺼번에 부탁한다.
- subline에 의존하지 않는다: subline이 떠 있어야 도는 코드는 두지 않는다(창 테스트만 headless subline을 쓰고, 없으면 건너뛴다). 경로(`/usr/...`)나 배포판 전용 명령을 하드코딩하지 않는다.

## 작업 규칙

- 단계마다 커밋하고, 커밋 전에 staged diff를 확인한다. 원격(`origin`, GitHub 비공개)은 주인 혼자 보므로 force-push해도 된다(`--force-with-lease`).
- 코드 주석은 기본적으로 쓰지 않는다. 코드만 읽어서는 알 수 없는 제약만 한두 줄로 쓴다. 배경과 이유는 커밋 메시지에 쓴다.
- 설계와 다르게 구현해야 하면 설계 문서를 고치는 것부터 제안한다.
- 기능마다 테스트를 함께 넣는다(T6 이후: 단위, 데몬, 창 중 맞는 층).
- 커밋 작성자는 `Joonhoe Kim <26rote@gmail.com>`.

## 글 쓰는 규칙

문서, 커밋 메시지, 코드 주석, UI의 문구에 모두 적용한다.

- 용어를 억지로 번역하지 않는다. 그 분야 사람들이 실제로 쓰는 말을 쓴다: 정착된 음차(빌드, 테스트, 버전, 캐시)나 원어 그대로(build, variant, hook). "build 한다"나 "빌드한다"라고 쓰면 된다. "짓는다"는 아무도 쓰지 않는 억지 번역이다. 같은 이유로 "시험"(테스트), "판"(버전), "깐다"(설치한다), "박는다"(하드코딩한다), "갈아타기"(핫 리스타트)를 쓰지 않는다.
- 불필요한 비유를 하지 않는다. 일어나는 일을 그대로 쓴다.
- 문서에는 결과만 남긴다. 결정에 이른 과정과 대화의 인용(`사람: "…"`)은 적지 않는다.
