# 테스트

[← 설계](design.md)

무엇을 바꾸면 무엇으로 확인하는지, 그 도구를 어떻게 쓰는지를 적는다. 테스트와 도구는 모두 제 소켓의 데몬을 쓴다. 쓰고 있는 데몬과 세션에는 닿지 않는다.

## 층

| 층 | 무엇으로 | 어디서 | 확인하는 것 |
| --- | --- | --- | --- |
| 단위 | `cargo test`, 모듈의 `#[cfg(test)]`. core의 것만 돌리려면 `cargo test -p subline-terminal-core` | Linux, macOS, Windows | 창과 데몬 없이 되는 계산: 키의 바이트, 배치의 트리, 설정 읽기, 링크 찾기, tmux 명령 읽기 |
| 데몬 | `cargo test -p subline-terminald`(`crates/daemon/tests`) | Linux, macOS, Windows | 진짜 데몬을 테스트의 소켓에 띄워 세션을 만들고, 보고, 떨어지고, 다시 붙는다. 핫 리스타트도 여기서 본다 |
| CLI | `cargo test -p subline-terminal --test cli` | Linux, macOS, Windows | 창 없이 명령 줄로 세션을 만들고 읽고 끝낸다. tmux 호환도 여기서 본다 |
| core | `cargo test -p subline-terminal-core`(`crates/core`의 `view/tests.rs`) | Linux, macOS, Windows | 창 없는 `View`에 입력을 넣고, 창에 시키는 일(`Effect`)과 데몬에 보내는 요청을 본다. 데몬 자리에는 소켓 쌍이 있다 |
| 창 | `cargo test -p subline-terminal --test window` | Linux, [subline](https://github.com/joonhoekim/subline)이 있는 곳 | 진짜 창을 headless subline에 띄우고 진짜 입력으로 조작한다([창 테스트](#창-테스트)) |
| probe 창 | `$SUBLINE_TERMINAL_PROBE`를 준 창 | macOS, Windows | 창을 뒤에 띄워 상태를 읽고 그림을 받는다([probe](#probe)) |

`cargo test`는 단위, 데몬, CLI, core, 창 테스트를 모두 돈다. 창 테스트는 subline이 없으면 건너뛴다.

NixOS에서는 `nix develop -c cargo test`로 돌린다. 개발 환경이 readline이 있는 bash와 libGL을 준다. stdenv의 bash는 readline이 없어 셸 연동이 프롬프트를 알리지 못한다.

## 무엇을 바꾸면 무엇을 돌리나

| 바꾼 것 | 돌릴 것 |
| --- | --- |
| 무엇이든 | `cargo test`, `cargo fmt --check`, [clippy](#clippy) |
| `crates/core`의 `pub` | `python3 tools/core-surface.py`: `crates/terminal`이 쓰지 않는 `pub` 항목이 있으면 실패한다 |
| 플랫폼이 함께 쓰는 코드 | [`tools/clippy.sh`](#clippy)로 세 타깃 모두 |
| Linux의 창, 창에서 보이는 동작 | [창 테스트](#창-테스트) |
| macOS·Windows의 창 | [probe](#probe) 창의 상태와 그림 |
| 프로토콜, 핫 리스타트로 넘기는 상태 | [이전 버전에서 핫 리스타트](#이전-버전에서-핫-리스타트) |
| 그리기 | [스크린샷](#스크린샷) |
| 큰 출력이 지나는 경로 | [처리량](#처리량) |
| macOS에서 AppKit이 먼저 받는 키 | [macOS의 키](#macos의-키) |
| 설치 스크립트 | [설치한 뒤 확인](#설치한-뒤-확인) |
| Windows의 setup | `tools/windows-setup-test.ps1` |

## 테스트가 지키는 것

- 상태가 기대한 값이 될 때까지 짧게 되풀이해 묻는다. 10초를 넘으면 실패한다. 고정 시간을 자지 않는다.
- 픽셀은 비교하지 않는다. 스크린샷은 비어 있지 않은지만 본다.
- 테스트의 프로세스를 끝낼 때는 그 프로세스의 환경(`XDG_RUNTIME_DIR`, `SUBLINE_TERMINAL_SOCKET`)으로 찾는다. 이름으로 찾아 끝내면(`pkill -f`) 부른 셸이나 쓰고 있는 데몬까지 끝낼 수 있다.
- 테스트가 함께 쓰는 것(기다리기, 임시 폴더, 새 버전 설치)은 `crates/testkit`에 한 번만 둔다.

## 창 테스트

`crates/terminal/tests/window.rs`가 테스트이고 하네스는 `tests/rig`다.

- 창 테스트는 [subline](https://github.com/joonhoekim/subline)이 있어야 돈다. 하네스는 subline을 `$SUBLINE`, `~/git/subline/target/release/subline`, PATH의 `subline` 순으로 찾는다. 없으면 `skipped: no subline`을 찍고 건너뛴다.
- 테스트마다 격리한 headless subline(`--gpu`)을 띄우고, 거기에 데몬과 창을 띄운다. 홈, 설정, 런타임 폴더, 데몬 소켓이 모두 테스트의 것이다.
- 키, 포인터, 터치는 subline의 IPC로 넣는다. 창의 상태는 `$SUBLINE_TERMINAL_PROBE` 소켓으로 읽는다.
- 한 번에 하나씩 돈다. GPU 컴포지터 여럿이 함께 돌면 시간이 뜻을 잃는다.
- 테스트의 subline은 `keyboard.input_method = "external"`로 띄운다. 기본인 내장 한글 입력은 영문 키를 조합한다.
- 터치 재생은 이벤트를 한꺼번에 보낸다. 그래서 스크롤의 속도는 Wayland 이벤트의 시각으로 잰다.
- 하네스는 테스트의 설정에 `sidebar`가 없으면 `sessions.sidebar = false`를 넣는다. 대부분의 테스트가 세션만 보이는 창의 칸 수를 센다.
- `RIG_LOG=subline=debug`로 subline의 로그를 남긴다.
- 셸의 `SUBLINE_SOCKET`은 쓰고 있는 subline 세션을 가리킨다. 테스트와 도구에서 `subline msg`를 부를 때는 늘 덮어쓴다.

## probe

`$SUBLINE_TERMINAL_PROBE`에 소켓 경로를 주고 창을 열면 창이 그 소켓에서 듣는다. 연결마다 창의 상태를 JSON 한 줄로 답하고 닫는다. 상태에는 pane마다의 세션·사각형·행과 열·스크롤, 포커스, 배치의 트리, 사이드바의 상태가 들어 있다.

macOS와 Windows에서는:

- probe를 준 창은 다른 창 뒤에 뜨고 키보드를 가져가지 않는다.
- 연결에 `png PATH`를 먼저 쓰면 프레임을 화면 밖에서 그려 그 파일에 쓰고 `ok`로 답한다. 화면 기록 권한이 필요 없다.
- macOS와 Windows의 창은 창 테스트 대신 이 방법으로 본다. 창의 동작은 core 테스트가 덮는다.

격리한 데몬에 probe 창을 여는 법:

```sh
dir=$(mktemp -d)
export SUBLINE_TERMINAL_SOCKET=$dir/sock XDG_CONFIG_HOME=$dir/config
SUBLINE_TERMINAL_PROBE=$dir/probe target/debug/subline-terminal new look &
echo "png $dir/look.png" | nc -U $dir/probe
```

## 스크린샷

`tools/shot.sh OUT.png [글...|궤적.jsonl...]`은 Linux에서 창의 스크린샷을 찍는다.

- 격리한 headless subline(`--gpu`)에 작업 트리의 debug 빌드로 데몬과 창을 띄운다. subline은 `$SUBLINE`, `~/git/subline/target/release/subline`, PATH 순으로 찾는다.
- 인자가 글이면 세션에 보낸다(`subline-terminal send`). 파일이면 subline의 터치 궤적으로 재생한다. 예: `tools/pinch-out.jsonl`.
- `SIZE=1200x800`은 창의 크기, `CONFIG`는 처음에 쓸 설정 파일, `THEMES`는 프롬프트 테마(`NAME.toml`) 폴더다.
- 세션 안의 `subline-terminal`은 PATH의 것이다. 작업 트리의 것을 쓰려면 글에 `target/debug/subline-terminal`의 경로를 적는다.
- NixOS에서는 `tools/dev-shot.sh`를 쓴다. flake의 개발 환경에서 빌드하고 libGL을 찾아 준 뒤 `shot.sh`를 부른다.

## 작업 트리를 띄워 보기

- `tools/dev.sh [인자...]`(NixOS): flake의 개발 환경에서 debug로 빌드하고, 전용 소켓 `$XDG_RUNTIME_DIR/subline-terminal-dev.sock`의 데몬에 붙는 창을 연다. 쓰고 있는 세션은 설치된 데몬에 그대로 있다.
- 다른 곳에서는 `SUBLINE_TERMINAL_SOCKET`을 따로 주고 `target/debug/subline-terminal`을 띄운다.
- `tools/try.sh`: 터미널 안에서 돌려 손으로 해 보는 상황들이다(긴 출력, 빠른 출력, 색과 속성, 넓은 글자와 이모지, 긴 줄, 커서 옮기기, 전체 화면 프로그램 따위). `tools/try.sh N`은 하나를, `tools/try.sh all`은 빠른 것들을 차례로 돌린다. 다른 터미널에서 돌려 비교할 수 있다.

## 처리량

`tools/bench.sh [MB]`는 큰 출력이 얼마나 빨리 지나가는지 잰다.

- release 빌드의 데몬을 전용 소켓에 띄우고, 세션에 평범한 줄과 색이 든 줄을 흘려 MB/s를 찍는다.
- 창 없이 재고, macOS와 Windows에서는 probe 창을 붙인 채로도 잰다.
- 키에서 화면까지의 지연은 재지 않는다([로드맵](roadmap.md)).

## clippy

- 커밋 전에 `cargo fmt --check`와 clippy를 본다. 경고는 0이다.
- `tools/clippy.sh [cargo clippy의 인자...]`는 세 플랫폼의 코드를 어느 플랫폼에서나 검사한다: Linux, `aarch64-apple-darwin`, `x86_64-pc-windows-msvc`. 링크는 하지 않으므로 다른 플랫폼의 코드도 검사된다.
- 먼저 `rustup target add aarch64-unknown-linux-gnu aarch64-apple-darwin x86_64-pc-windows-msvc`.
- Linux가 아닌 곳에서는 Linux 타깃의 빌드 스크립트가 pkg-config로 찾는 라이브러리를 빈 `.pc` 파일로 대신한다.
- target 폴더는 `target/clippy`를 따로 쓴다(`CARGO_TARGET_DIR`로 바꾼다).
- NixOS에서 Linux 타깃은 개발 환경 안에서, rustup의 clippy로 돌린다. flake의 rustc와 버전이 달라 target을 따로 쓴다.

  ```sh
  nix develop -c sh -c 'PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=target/clippy cargo clippy --all-targets'
  ```

## macOS의 키

`tools/macos-keys.sh`는 AppKit이 먼저 받는 키(Cmd·Option과 방향키, Backspace, Delete)가 프로그램에 무엇으로 가는지 본다.

- 격리한 홈, 설정, 데몬 소켓에 창을 띄우고, 그 프로세스에 키를 직접 넣어(`CGEventPostToPid`) 세션이 받은 바이트를 기대한 것과 비교한다.
- 창이 몇 초 동안 앞에 떠서 키보드를 갖는다.
- `swiftc`(Xcode Command Line Tools)가 있어야 한다.
- 이 스크립트를 돌리는 터미널 앱에 시스템 설정 → 개인정보 보호 및 보안의 Device Control and Data Access 권한이 있어야 한다. subline-terminal의 세션에서 돌리면 subline-terminal에 그 권한을 준다. 권한은 서명에 묶인다. 서명이 바뀐 빌드에서는 목록에서 지우고 다시 넣는다.

## 이전 버전에서 핫 리스타트

프로토콜이나 핫 리스타트로 넘기는 상태([형식](design/sessions.md#넘기는-상태의-형식))를 바꾸면, 바꾸기 전 빌드의 데몬이 세션을 지금 빌드에 넘기는지 본다. 공개한 버전보다 앞선 빌드는 대상이 아니다.

```sh
git worktree add ../old <바꾸기 전의 커밋이나 공개한 버전의 태그>
(cd ../old && cargo build --release)
OLD_BUILD=$PWD/../old/target/release cargo test -p subline-terminal --test window older
OLD_BUILD=$PWD/../old/target/release cargo test -p subline-terminald --test sessions older
```

- `OLD_BUILD`는 바꾸기 전 빌드의 `subline-terminal`과 `subline-terminald`가 있는 폴더다. 없으면 `skipped: no $OLD_BUILD`를 찍고 건너뛴다.
- 데몬 쪽 테스트는 이전 데몬이 세션을 넘기는 것을, 창 쪽 테스트는 이전 버전의 창이 지금 버전의 창이 되는 것까지 본다. 창 쪽은 subline이 있어야 돈다.

## 설치한 뒤 확인

`tools/install.sh`는 release로 빌드해 설치하고, 돌고 있는 데몬을 세션을 유지한 채 핫 리스타트한다([설치](install.md)). 설치한 뒤:

| 볼 것 | 방법 |
| --- | --- |
| 세션이 그대로인지 | `subline-terminal ls` |
| 데몬이 아는 값(`tail`, `status`, `beside` 따위) | `subline-terminal ls --json` |
| macOS에서 열려 있던 앱이 새 버전으로 넘어갔는지 | 터미널 로그(`~/.local/state/subline-terminal/terminal.log`)의 `takes over` |
| macOS의 서명이 신원으로 되었는지 | `codesign -d -r- ~/Applications/subline-terminal.app`이 `certificate leaf`를 낸다(`cdhash`면 ad hoc이다) |

- 프로토콜을 올린 커밋도 같은 방법으로 설치한다. 핫 리스타트가 이전 버전의 데몬을 넘겨받는다.
- 작업 트리의 빌드는 테스트와 probe 창에만 쓰인다. 쓰고 있는 창에서 바뀐 것을 보려면 설치한다.
- Finder·Dock·시작 메뉴에서 뜬 창의 stderr(panic의 backtrace 포함)는 터미널 로그(데몬 소켓 옆의 `terminal.log`)에 남는다. 1MB를 넘으면 `terminal.log.old`로 넘긴다.
- Windows의 setup.exe는 `tools/windows-setup-test.ps1`이 설치, 세션이 도는 데몬 위의 업데이트, 지우기를 제 이름의 제품으로 따로 돌려 본다. 사용자의 설치와 PATH는 그대로다.
