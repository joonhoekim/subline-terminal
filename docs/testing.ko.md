# 테스트

[← 설계](design.ko.md) · [English](testing.md)

무엇을 바꾸면 무엇으로 확인하는지, 그 도구를 어떻게 쓰는지를 적는다. 테스트와 도구는 모두 제 소켓의 데몬을 쓴다. 쓰고 있는 데몬과 세션에는 닿지 않는다.

## 층

| 층 | 단계와 위치 | 어디서 | 확인하는 것 |
| --- | --- | --- | --- |
| 단위 | `quick`. 모듈의 `#[cfg(test)]` | Linux, macOS, Windows | 창과 데몬 없이 되는 계산: 키의 바이트, 배치의 트리, 설정 읽기, 링크 찾기, tmux 명령 읽기 |
| 데몬 | `sessions`. `crates/daemon/tests/sessions/`, 주제마다 파일 하나 | Linux, macOS, Windows | 진짜 데몬을 테스트의 소켓에 띄워 세션을 만들고, 보고, 떨어지고, 다시 붙는다. 핫 리스타트도 여기서 본다(`hot_restart::`, Linux와 macOS) |
| CLI | `sessions`. `crates/terminal/tests/cli/`, 명령이나 명령 묶음마다 파일 하나 | Linux, macOS, Windows | 창 없이 명령 줄로 세션을 만들고 읽고 끝낸다. tmux 호환도 여기서 본다 |
| core | `quick`. `crates/core/src/view/tests/`, 주제마다 파일 하나 | Linux, macOS, Windows | 창 없는 `View`에 입력을 넣고, 창에 시키는 일(`Effect`)과 데몬에 보내는 요청을 본다. 데몬 자리에는 소켓 쌍이 있다 |
| 창 | `window`. `crates/terminal/tests/window/`, 주제마다 파일 하나 | Linux, [subline](https://github.com/joonhoekim/subline)이 있는 곳. macOS에서는 probe만 쓰는 것 | 진짜 창을 headless subline에 띄우고 진짜 입력으로 조작한다. macOS에서는 AppKit 창을 띄우고 입력을 probe로 넣는다([창 테스트](#창-테스트)) |
| probe 창 | `$SUBLINE_TERMINAL_PROBE`를 준 창 | macOS, Windows | 창을 뒤에 띄워 상태를 읽고 그림을 받는다([probe](#probe)) |

새 테스트는 그 동작이 보이는 가장 낮은 층에 둔다. 계산은 단위 테스트로, 창이 하는 일은 core 테스트로 본다. 창 테스트에는 진짜 창에서만 보이는 것(컴포지터의 입력, 포커스, 그리기, 프로그램에 알리는 크기)만 둔다.

## 테스트 돌리기

테스트는 [cargo-nextest](https://nexte.st)로 돈다. 테스트마다 프로세스 하나이고, 모든 테스트 바이너리의 테스트가 코어를 나눠 쓴다. `tools/test.py`가 무엇을 돌릴지 골라 nextest를 부른다.

| 명령 | 도는 것 |
| --- | --- |
| `tools/test.py` | 커밋하지 않은 변경이 깨뜨릴 수 있는 테스트 |
| `tools/test.py --since main` | 브랜치가 `main`에서 갈라진 뒤의 변경과 커밋하지 않은 변경이 깨뜨릴 수 있는 테스트 |
| `tools/test.py quick` | 단위와 core. 데몬도 창도 띄우지 않는다 |
| `tools/test.py sessions` | 데몬과 CLI, 휴대폰의 페이지를 제공하는 서버 |
| `tools/test.py window` | 창 |
| `tools/test.py full` | 모두 |

- 고치는 동안에는 `tools/test.py`를, 커밋하기 전에는 `tools/test.py full`을 돌린다.
- 변경이 깨뜨릴 수 있는 테스트는 파일의 경로로 고른다. 규칙은 `tools/test.py`의 `RULES`에 있고, 어느 규칙에도 맞지 않는 파일은 모든 테스트를 돌린다. 통합 테스트의 주제 파일 하나만 바꾸면 그 주제만 돈다. `python3 tools/test-check.py`가 규칙과, 문서가 부르는 테스트가 있는지를 검사한다.
- `--` 뒤의 것은 nextest에 넘긴다. 예: `tools/test.py sessions -- hot_restart::`는 이름에 `hot_restart::`가 든 것만 돌린다. `--print`는 nextest를 부르는 명령만 찍는다.
- 단계는 `.config/nextest.toml`의 profile이다. 이름이 같은 profile을 바로 불러도 된다: `cargo nextest run --workspace --profile quick`.
- 패키지는 늘 `--workspace`로 두고 테스트를 필터로 고른다. 그러면 CLI 테스트와 창 테스트가 띄우는 데몬도 함께 다시 빌드된다.
- nextest는 flake의 개발 환경에 있고, NixOS에서는 `tools/test.py`가 그 환경으로 들어간다. 다른 곳에서는 [설치](https://nexte.st/docs/installation/pre-built-binaries/)한다.
- `cargo test`로도 모든 테스트가 돈다. 테스트 바이너리를 하나씩 차례로 돌려서 더 오래 걸린다.
- 창 테스트는 subline이 없으면 건너뛴다. 단 macOS에서 probe만 쓰는 것은 돈다. nextest는 통과한 테스트가 찍은 것을 보이지 않으므로 `tools/test.py`가 창 테스트를 건너뛴다고 미리 찍는다.

## 테스트 환경

테스트가 기대하는 환경:

- Rust는 `Cargo.toml`의 `rust-version`이다.
- Linux에서 글자를 그리는 테스트(core의 글꼴과 프레임 테스트)는 설치된 글꼴을 쓴다. 고정폭 글꼴 하나와, 그 글꼴에 없는 글자를 대신 그리는 것을 보는 테스트를 위해 한글·한자·가나가 든 글꼴 하나가 있어야 한다(Debian과 Ubuntu에서는 `fonts-dejavu-core`, `fonts-noto-cjk`).
- core의 테스트에서 셀의 폭은 측정하지 않고 글꼴 크기의 0.6배(DejaVu Sans Mono의 폭)다. 테스트는 창 크기를 픽셀로 주고 core는 그 안에 셀이 몇 개 드는지로 pane을 배치하므로, 기계의 고정폭 글꼴이 좁거나 넓어도 같은 셀을 센다. 글자는 그 글꼴로 shaping한다.
- 테스트가 띄우는 세션은 `/bin/sh`(Windows는 cmd)를 돈다. dash여도 된다.
- bash가 있어야 하는 테스트(셸 연동, 내장 프롬프트 따위)는 PATH의 첫 `bash`를 쓴다. 없으면 한 번 `tests that run bash SKIPPED: …`를 stderr에 찍고 그 테스트들은 아무것도 하지 않고 통과한다.
- 명령의 시작과 걸린 시간을 보는 테스트는 그 bash가 5 이상이어야 돈다([셸 연동](design/shell-integration.ko.md#어떤-셸에-있는지)). 그보다 옛것이면(macOS의 `/bin/bash` 3.2) 한 번 `tests of a command's start and time SKIPPED: …`를 찍고 통과한다.
- Windows에서 그림을 보는 데몬 테스트는 콘솔이 그래픽 명령을 터미널에 넘겨야 돈다. 시스템의 conhost는 넘기지 않는다([Windows](design/windows.ko.md#pty)). 그러면 `the test of pictures SKIPPED: …`를 stderr에 찍고 통과한다.

nextest 없이 NixOS에서 돌릴 때는 `nix develop -c cargo test`다. 개발 환경이 readline이 있는 bash와 libGL을 준다. stdenv의 bash는 readline이 없어 셸 연동이 프롬프트를 알리지 못한다. flake의 패키지 빌드는 테스트를 돌리지 않는다.

## 무엇을 바꾸면 무엇을 돌리나

| 바꾼 것 | 돌릴 것 |
| --- | --- |
| 무엇이든 | [`tools/test.py full`](#테스트-돌리기), `cargo fmt --check`, [clippy](#clippy) |
| 테스트나 소스 파일의 위치, `tools/test.py` | `python3 tools/test-check.py` |
| `crates/core`의 `pub` | `python3 tools/core-surface.py`: `crates/terminal`이 쓰지 않는 `pub` 항목이 있으면 실패한다 |
| 플랫폼이 함께 쓰는 코드 | [`tools/clippy.sh`](#clippy)로 세 타깃 모두 |
| Linux의 창, 창에서 보이는 동작 | [창 테스트](#창-테스트) |
| macOS·Windows의 창 | [probe](#probe) 창의 상태와 그림. macOS에서는 거기서도 도는 [창 테스트](#창-테스트)도 |
| 프로토콜, 핫 리스타트로 넘기는 상태 | [이전 버전에서 핫 리스타트](#이전-버전에서-핫-리스타트) |
| 그리기 | [스크린샷](#스크린샷) |
| 큰 출력이 지나는 경로 | [처리량](#처리량) |
| macOS에서 AppKit이 먼저 받는 키 | [macOS의 키](#macos의-키) |
| 휴대폰의 페이지(`crates/gateway/src/page/`)와 그 서버 | [휴대폰의 페이지](#휴대폰의-페이지) |
| 설치 스크립트 | `tools/install-test.sh`, [설치한 뒤 확인](#설치한-뒤-확인) |
| Windows의 setup | `tools/windows-setup-test.ps1` |
| 릴리스 스크립트, Linux 패키지, 릴리스 workflow | [릴리스](#릴리스) |
| README의 그림에 보이는 것 | [README의 그림](#readme의-그림) |
| skill이 부르는 명령이나 옵션, skill | [skill](#skill) |
| 예제 하네스가 쓰는 명령, `examples/harness/` | [예제 하네스](#예제-하네스) |
| Orca 예제가 쓰는 명령, `examples/orca/` | [Orca 예제](#orca-예제) |
| 문서(더하기, 옮기기, 링크), `site/` | [웹사이트](#웹사이트) |

## 테스트가 지키는 것

- 상태가 기대한 값이 될 때까지 짧게 되풀이해 묻는다. 10초를 넘으면 실패한다. 고정 시간을 자지 않는다.
- 테스트 하나는 동작 하나를 본다. 시나리오가 여럿이면 테스트도 여럿이고, 함께 쓰는 준비는 그 주제 파일의 함수로 둔다. 앞 단계가 있어야 다음 단계를 볼 수 있는 시나리오 하나는 나누지 않는다.
- 테스트는 다른 테스트와 함께 돈다. 폴더, 소켓, 이름은 프로세스마다 제 것이고, 빠르게 끝나는 데 기대지 않는다.
- 픽셀은 비교하지 않는다. 스크린샷은 비어 있지 않은지만 본다.
- 테스트의 프로세스를 끝낼 때는 그 프로세스의 환경(`XDG_RUNTIME_DIR`, `SUBLINE_TERMINAL_SOCKET`)으로 찾는다. 이름으로 찾아 끝내면(`pkill -f`) 부른 셸이나 쓰고 있는 데몬까지 끝낼 수 있다.
- 창이나 명령이 띄운 데몬은 제 세션에 있어서 띄운 쪽이 끝나도 남는다. 그런 데몬을 띄우게 하는 테스트는 `Fence`로 감싼다(`crates/testkit`. 창 테스트의 rig에는 이미 있다). 테스트의 환경을 가진 프로세스는 테스트와 함께 끝난다. 테스트가 패닉하거나 죽어도 그렇다. 리눅스에서만 된다.
- 프로그램이 하는 일의 시간 제한은 시험하는 부하 없이 같은 일을 그 순간 그 컴퓨터가 하는 데 걸리는 시간과 비교하거나, 그보다 훨씬 길게 둔다.
- 환경이 없어 건너뛰는 테스트는 왜 건너뛰는지를 stderr에 찍는다(`skipped: no $OLD_BUILD` 따위). 건너뛴 테스트는 통과로 센다.
- 테스트가 함께 쓰는 것(기다리기, 임시 폴더, 새 버전 설치, 테스트마다의 데몬과 그 클라이언트, 다른 프로토콜의 데몬인 척하는 stub 데몬)은 `crates/testkit`에 한 번만 둔다.

## skill

에이전트용 skill(`skills/subline-terminal/`의 `SKILL.md`, `members.md`, `tools.md`, [에이전트에게 제공하는 것](design/agents.ko.md))은 명령에 대한 글이고, `crates/terminal`의 단위 테스트가 읽는다.

- `every_command_line_in_the_skill_is_one_the_usage_has`(`main.rs`)는 skill에서 명령 줄을 꺼낸다: 코드 블록에서는 `subline-terminal` 뒤에 오는 것, 본문에서는 명령으로 시작하는 코드. usage에 없는 명령, 그 명령에 없는 옵션, 그 명령이 받지 않는 둘째 단어(`status working`)가 있으면 실패한다.
- `the_skill_keeps_the_rules_of_its_format`(`cli/skill.rs`)은 frontmatter가 형식의 규칙을 어기면 실패한다: `name`이 폴더의 이름이 아니거나, `description`이 없거나 1024자보다 길거나, 형식에 없는 필드가 있을 때. 별도 테스트가 `description`에 약칭 `slt`가 있는지 확인한다.
- CLI 테스트 `skill::`은 `skill`, `skill members`, `skill tools`, `skill install`을 실행하고, 테스트마다 임시 홈 폴더에서 에이전트를 찾아 설치하는 것과 `skill check`, `skill update`를 본다.
- 테스트는 skill의 명령 줄을 실행하지 않는다. skill의 한 줄이 하는 일을 바꾼 뒤에는 그 줄을 자기 소켓(`SUBLINE_TERMINAL_SOCKET`)의 데몬에 실행해 본다.

## 예제 하네스

예제 하네스(`examples/harness/`, [그 README](../examples/harness/README.md))는 명령을 쓰는 bash 스크립트 둘이고, CLI 테스트가 실행한다.

- `the_example_harness_gives_its_members_work_reads_their_results_and_ends_them`(`crates/terminal/tests/cli/examples.rs`)은 오케스트레이터를 테스트의 데몬에 창 없이 세션으로 띄운다. 오케스트레이터가 옆에 띄우는 멤버들은 pane 없이 돈다.
- 모든 멤버가 끝낼 때와 하나가 error를 알릴 때의 요약과 종료 코드, 오케스트레이터가 끝나면 멤버와 결과 폴더가 남지 않는 것, 세션 밖에서는 아무것도 띄우지 않는 것을 본다.
- Linux와 macOS에서 PATH의 첫 `bash`로 돈다. macOS의 bash 3.2로 충분하다. Windows에는 이 테스트가 없다.
- 테스트는 창을 보지 않는다. 예제가 창에서 보이는 것(pane, 경계를 따라 움직이는 표시)을 바꾼 뒤에는 [probe](#probe) 창에서 실행해 그림을 받거나, README의 그 그림을 다시 찍는다([README의 그림](#readme의-그림)).
- shellcheck가 설치된 곳에서는 `shellcheck examples/harness/*.sh`로 스크립트를 확인한다.

## Work map

한 세션과 그 아래 세션들을 관찰해 시간표와 관계를 HTML 하나로 저장하는 예제다. 저장소에서 첫 명령은 데몬 없이 시연을 만들고, 둘째는 실행 중인 `lead`를 60초 동안 관찰한다. 끝나면 만든 파일을 브라우저로 연다.

```sh
cargo run --example work-map -- --demo > demo.html
cargo run --example work-map -- lead 60 > report.html
```

- 세션을 눌러 그 세션의 연결만 보고, 시간 막대나 아래의 기록을 눌러 시점을 옮긴다. 왼쪽 선은 그때의 부모와 자식, 오른쪽 선은 그때까지의 입력·읽기와 그때의 잠금 대기자에서 보유자로 가는 관계다. 입력이나 읽기만으로 업무 배정을 알 수는 없다.
- 동시 작업은 루트를 제외한 두 세션 이상이 `busy`를 보고한 시간이다. 잠금 대기와 겹칠 수 있다. `waiting`만으로 대기 상대를 알 수는 없다. [추정한 상태](design/status.ko.md)는 빗금으로 표시하고 합계에서 뺀다. 시간은 수신 기준이고 관찰 전 기록은 없다.
- 데몬은 마지막 출력과 메모를 포함한 세션 목록을 보낸다. 예제는 수신 직후 필요한 필드만 추린다. 보고서에는 마지막으로 관찰한 세션 이름이 남지만 출력, 명령, 메시지 내용, 상태 메모, 잠금 이름은 남지 않는다.

`cargo test --example work-map`으로 집계를 검사한다. 시연에서 `tests`의 잠금 대기 기록을 누르면 `renderer`로 가는 선이 나타난다. 26초로 옮기면 사라진다.

## 자율 작업 실행 도구

`python3 tools/goal-test.py`는 미리 정한 답변과 터미널 대역으로 [slt-goal](guide.ko.md#목표를-정하고-작업-이어가기)을 검사한다. 실제 동작은 테스트 소켓에서 짧은 글쓰기 목표로 실행해 연속 거절마다 Freehand 세션 ID가 다르고 자문 세션이 남지 않는지 확인한다.

`python3 tools/worklog-test.py`는 임계 경로와 여유 시간, 재시도, 두 프로세스의 동시 작업 요청, 비공개 실행 폴더 없이 공유 목록으로 파일을 검증하는 동작을 검사한다. [목표 실행](guide.ko.md#목표를-정하고-작업-이어가기)에서 `report RUN --html`의 작업을 누르면 선행·후속 작업과 시도별 담당자를 볼 수 있다. Work map의 세션 간 통신과 달리 의존 관계는 에이전트가 명시한다.

`python3 tools/autonomy-test.py`는 임시 Git 레포에서 미리 정한 답변으로 [실행 도구](guide.ko.md#freehand가-다음-작업-찾기)를 테스트한다. 계정, 데몬, 네트워크는 필요 없다. 실제 동작은 신뢰하는 clone에서 `tools/autonomy.py --tasks 2`를 실행하고 `report`와 `diff`를 검사 로그와 비교한다.

## Orca 예제

Orca 예제(`examples/orca/`, [그 README](../examples/orca/README.md))는 `subline-terminal`, `orca`, `jq`를 쓰는 bash 스크립트 둘이고, CLI 테스트가 실행한다. Orca는 없어도 된다.

- `the_example_orca_summary_tells_whether_an_orca_agent_waits_or_works`는 `orca agent list --json` 자리에 파일을 출력하는 stub을 `ORCA_CLI_COMMAND`로 주고, 요약 루프를 테스트의 데몬에 세션으로 띄운다. 파일을 바꿀 때마다 세션의 상태와 마지막 줄들이 바뀌는 것, Orca가 답하지 않을 때와 세션 밖에서의 동작을 본다.
- `the_example_orca_archive_script_ends_the_sessions_of_the_worktree_removed`는 두 트리에 세션을 띄우고, archive script가 `ORCA_WORKTREE_PATH`의 트리의 세션만 끝내고 언제나 0으로 끝나는 것을 본다.
- Linux와 macOS에서 PATH의 첫 `bash`로 돈다. PATH에 `jq`가 없으면 그렇다고 찍고 건너뛴다. Windows에는 이 테스트가 없다.
- 진짜 Orca의 JSON과 archive script의 실행은 테스트가 보지 않는다. Orca를 올린 뒤에는 요약 세션을 띄워 보고, 워크스페이스 하나를 지워 본다.
- shellcheck가 설치된 곳에서는 `shellcheck examples/orca/*.sh`로 스크립트를 확인한다.

## 창 테스트

테스트는 `crates/terminal/tests/window/`에 주제마다 파일 하나로 있고, 하네스는 그 폴더의 `rig.rs`다.

- 창 테스트는 [subline](https://github.com/joonhoekim/subline)이 있어야 돈다. 하네스는 subline을 `$SUBLINE`, PATH의 `subline` 순으로 찾는다. 없으면 한 번 `window tests SKIPPED: …`로 시작하는 문단을 stderr에 찍고(왜 건너뛰는지와 `$SUBLINE`을 주면 돈다는 것), 테스트마다 아무것도 하지 않고 통과한다.
- 테스트마다 격리한 headless subline(`--gpu`)을 띄우고, 거기에 데몬과 창을 띄운다. 홈, 설정, 런타임 폴더, 데몬 소켓이 모두 테스트의 것이다.
- 키, 포인터, 터치는 subline의 IPC로 넣는다. 창의 상태는 `$SUBLINE_TERMINAL_PROBE` 소켓으로 읽는다.
- 오른쪽 버튼(`Rig::right_click`)은 subline이 있어도 probe로 넣는다([probe](#probe)).
- nextest에서는 여덟까지 함께 돈다(`.config/nextest.toml`의 그룹 `gpu`). `cargo test`에서는 하나씩 돈다.
- rig의 프로그램은 빌드한 파일의 링크다. 그 위에 다른 버전을 설치하는 테스트는 `Rig::with_programs_installed`로 복사본을 쓴다.
- 테스트의 subline은 `keyboard.input_method = "external"`로 띄운다. 기본인 내장 한글 입력은 영문 키를 조합한다.
- 터치 재생은 이벤트를 한꺼번에 보낸다. 그래서 스크롤의 속도는 Wayland 이벤트의 시각으로 측정한다.
- 하네스는 테스트의 설정에 `sidebar`가 없으면 `sessions.sidebar = false`를, `window`가 없으면 `window.topbar = false`를 넣는다. 대부분의 테스트가 세션만 보이는 창의 칸 수를 센다.
- 창이 여는 프로그램(`xdg-open`, `notify-send`)은 하네스의 PATH에 둔 가짜가 받아 적는다. 가짜 `xdg-mime`은 앱을 알려 주지 않아서 여는 것은 `xdg-open`으로 간다. 테스트가 다른 것을 써 두면 그것을 쓴다.
- `RIG_SHOTS=폴더`를 주면 테스트가 이름 붙인 지점의 스크린샷을 그 폴더에 남긴다.
- `RIG_LOG=subline=debug`로 subline의 로그를 남긴다.
- 셸의 `SUBLINE_SOCKET`은 쓰고 있는 subline 세션을 가리킨다. 테스트와 도구에서 `subline msg`를 부를 때는 늘 덮어쓴다.

subline이 없는 macOS에서는:

- rig를 `Rig::anywhere`(`helpers::shell_anywhere`)로 시작하는 테스트가 돈다. 키, 입력한 글자, 포인터의 왼쪽과 오른쪽 버튼만 쓰는 테스트다. 어느 테스트인지는 코드에 있다.
- 하네스는 AppKit 창을 probe와 함께 띄우고 입력을 probe로 넣는다([probe](#probe)). 창은 다른 창 뒤에 있고 Dock에 없다. 입력은 AppKit을 거치지 않고 view로 가므로 손쉬운 사용·화면 기록 권한을 묻지 않고, 사용자의 창이 키보드를 그대로 가진다.
- AppKit이 view보다 먼저 이벤트에 하는 일(입력기, AppKit이 먼저 받는 키, 메뉴 막대)은 이 방법으로 보지 않는다. 그것은 [macOS의 키](#macos의-키)다.
- 나머지 테스트는 subline만 주는 것을 쓴다: 터치, 휠, 컴포지터의 창과 그 포커스, 스크린샷, 클립보드. 이 테스트들은 `window tests that need subline SKIPPED: …`로 시작하는 문단을 stderr에 한 번 찍고 아무것도 하지 않고 통과한다.
- 단축키에 플랫폼의 modifier를 누르는 테스트는 core의 키가 Cmd를 쓰는 macOS에서 `key::LOGO`(Cmd)를, 다른 곳에서 `key::CTRL`을 누른다.
- `RIG_SHOTS=폴더`를 주면 probe의 `png`가 그린 그림을 남긴다.
- 테스트가 띄운 프로세스는 rig의 `XDG_RUNTIME_DIR`로 `ps -E`에서 찾아(`/proc`이 없다) 끝낸다.

## 웹 뷰어

터미널과 SLC에서 연결한 세션에서 `printf '<button onclick="this.textContent=Date()">Time</button>' | subline-terminal web --inline -`을 실행한다. 페이지를 열고 버튼을 클릭해 표시한 시각이 확대했다가 돌아와도 그대로인지 확인한다. 터미널을 클릭하고 페이지 위쪽이 가려질 만큼 줄을 출력한다. 주변 출력이 가리지 않는지 확인한다. 페이지를 닫고 다시 스크롤해도 실행되지 않는지 확인한다.

[응답 예제](guide.ko.md#응답-보내기)를 쓴다. 검토 화면에서 돌아와 선택을 바꿔도 문서가 유지되는지 본다. 표준 출력과 표준 오류를 따로 캡처한다. **Reply**를 클릭하고 네 열을 고른 뒤 표준 출력에 JSON만 남는지 본다. **Cancel**과 짧은 시간 제한에서도 확인한다. 둘 다 답을 반환하지 않는다. 명령이 끝나면 버튼이 사라지는지 확인한다.

Linux에서는 `cargo test -p subline-terminal --bin subline-terminal chromium::tests::browser_click -- --ignored`로 설치된 브라우저가 클릭에 따라 픽셀을 바꾸는지 확인한다. 임시 프로필과 메모리의 페이지를 쓴다. 창의 입력 경로 전체를 테스트하려면 컴포지터에서 입력한다. probe는 터미널 코어에 직접 입력한다.

같은 방법으로 실행하는 `browser_pick`은 로컬 서버의 페이지에서 요소를 고른다. 엄격한 Content-Security-Policy, shadow root와 프레임, 개발 빌드를 흉내 낸 페이지를 확인한다. 창 테스트의 `web.rs`는 컴포지터의 포인터와 키로 요소를 고르고 세션이 받은 내용을 확인한다. PATH에 Chromium이나 Chrome이 없으면 건너뛴다. 한 번 쓸 브라우저는 `nix shell nixpkgs#chromium`으로 얻는다. 이 테스트들은 `target/tmp/web-fonts`의 글꼴 목록을 함께 쓴다. 빈 홈에서 목록을 새로 만드는 브라우저는 뷰어가 기다리는 시간보다 늦게 시작할 수 있기 때문이다.

macOS에는 요소 고르기의 자동 테스트가 없다. 별도 페이지와 인라인 페이지에서 요소를 고르고, 모드가 켜진 동안 스크롤한다. Esc와 **복사**를 확인하고, bracketed paste를 받는 프로그램과 받지 않는 프로그램에 붙여넣어 본다.

## 휴대폰의 페이지

```sh
cargo build
nix shell nixpkgs#chromium nixpkgs#nodejs -c node tools/web-check.mjs
```

`tools/web-check.mjs`는 따로 띄운 데몬과 세션, `serve`, 창 없는 Chromium으로 [휴대폰의 페이지](design/web.ko.md)를 확인한다. 기기 들이기, 목록과 화면, 두 칸 글자의 너비, 한글 조합과 키, 위를 읽는 동안의 자리, 가려진 페이지와 다시 연결하기, 내보내기, 파일 보내기(중지와 너무 큰 파일 포함), `slc`를 대신하는 프로그램으로 작업 시작하기와, hook이 연 권한 요청에 답하기(명령을 숨긴 요청, 두 번 누르기, 늦은 답, 프로그램이 그린 카드)를 실제 브라우저에서 해 보고 어긋나면 실패로 끝난다. 그림은 `target/web-check/`(인자로 폴더를 주면 거기)에 휴대폰과 태블릿 크기, 라이트와 다크로 남으므로 열어 본다. `$CHROMIUM`으로 다른 브라우저를 준다. CI는 돌리지 않는다.

요청의 거절, 권한, 한도는 `crates/gateway/tests/serve.rs`가 요청을 직접 써서 확인한다. 화면 키보드와 휴대폰의 입력기는 실제 기기에서 본다.

## probe

`$SUBLINE_TERMINAL_PROBE`에 소켓 경로를 주고 창을 열면 창이 그 소켓에서 듣는다. 연결마다 한 줄로 답하고 닫는다. 연결에 `state` 한 줄을 쓰면 창의 상태를 JSON 한 줄로 바로 답한다. 아무것도 쓰지 않은 연결에는 0.1초를 기다린 뒤 상태를 답한다. 상태에는 pane마다의 세션·사각형·행과 열·스크롤, 포커스, 배치의 트리, 사이드바의 상태가 들어 있다. Linux에서 `page`는 불러온 페이지 위에서 웹 뷰어의 막대가 보이는 말이다. 말이 없으면 비어 있고 페이지가 없으면 `null`이다.

입력은 모든 플랫폼에서 한 줄로 넣는다. 입력은 창 시스템을 거치지 않고 view로 가고, `ok`로 답한다. 줄이 틀렸으면 무엇이 틀렸는지 답한다:

| 줄 | 넣는 것 |
| --- | --- |
| `key COMBO` | 키 하나를 눌렀다 뗀다. `[keys]`가 쓰는 대로 쓴다: `ctrl+shift+d`, `cmd+,`, `enter`, `shift+pageup` |
| `type TEXT` | JSON 문자열인 TEXT의 글자마다 키로 친다. `\n`은 Enter다 |
| `pointer move X Y [MODIFIERS]` | 포인터를 창의 한 점으로 옮긴다. 창의 왼쪽 위를 기준으로 한 논리 픽셀이다 |
| `pointer press X Y [BUTTON] [MODIFIERS]`, `pointer release …` | 그 자리에서 버튼을 누르거나 뗀다. BUTTON은 `left`(주지 않으면), `middle`, `right`다. MODIFIERS는 `cmd`, `ctrl+shift`처럼 누른 채다 |

macOS와 Windows에서는:

- probe를 준 창은 다른 창 뒤에 뜨고 키보드를 가져가지 않는다.
- macOS에서 `SUBLINE_TERMINAL_PROBE_FIXED_SIZE=1`을 주면 probe 창의 크기가 고정된다. 분할한 pane의 정확한 셀 수를 확인할 때 데스크톱이 창 크기를 바꾸지 않도록 쓴다.
- 연결에 `png PATH`를 먼저 쓰면 프레임을 화면 밖에서 그려 그 파일에 쓰고 `ok`로 답한다. 화면 기록 권한이 필요 없다. 그리지 못하면 이유를 답한다. Linux의 창은 PNG를 그리지 않는다([스크린샷](#스크린샷)).
- `flow FRACTION`(0~1)을 쓰면 pane 사이를 가는 표시([세션 사이의 메시지](design/flow.ko.md))의 시간을 멈추고, 표시마다 그만큼 간 자리에 그리고 `ok`로 답한다. 그 뒤 `png PATH`로 도중의 그림을 찍는다. `flow off`는 시간을 다시 가게 한다. 표시는 상태의 `flows`에 있다. Linux의 창도 이 한 줄을 받는다.
- macOS와 Windows의 창은 창 테스트 대신 이 방법으로 본다. 창의 동작은 core 테스트가 덮는다. macOS에서는 probe만 쓰는 창 테스트도 돈다([창 테스트](#창-테스트)).

창이 모두 한 프로세스인 macOS에서는:

- 첫 창을 연 프로세스의 probe가 가장 새 창의 것으로 답한다. 나중에 여는 창(다른 `subline-terminal`, 새 창)은 그 프로세스에 넘어가고 자기 probe에서 듣지 않는다.
- probe를 준 앱은 Dock과 앱 전환기에 없고, 다른 창이 보이는 세션으로 갈 때 그 창을 앞으로 가져오지 않는다.

격리한 데몬에 probe 창을 여는 법:

```sh
dir=$(mktemp -d)
export SUBLINE_TERMINAL_SOCKET=$dir/sock XDG_CONFIG_HOME=$dir/config
SUBLINE_TERMINAL_PROBE=$dir/probe target/debug/subline-terminal new look &
echo "png $dir/look.png" | nc -U $dir/probe
```

## Design Lab

macOS에서 `tools/design-lab.py`를 실행하고 `target/design-lab/index.html`을 연다. 기본 설정과 Golden Tree Light를 비교한다. 설정 파일을 하나 주면 기본 설정과, 여러 개 주면 A와 B에서 각각 고른다.

```sh
tools/design-lab.py tools/designs/editorial.toml tools/designs/workstation.toml --width 1240 --height 740
```

창의 논리 크기와 배율(1, 2)을 정할 수 있다. 기본은 `colors.theme`을 쓰며 `--appearance light`나 `--appearance dark`로 모드별 테마도 볼 수 있다. 사용자 테마는 설정 파일 옆 `colors/`에서 읽는다.

`--out`은 갤러리와 PNG를 쓸 폴더다. `1`–`6`으로 pane, 세션, 명령, 설정, 명령 기록, 에디션 목록 장면을 고른다. `7`(Focus)에서 시간을 고르면 다음 pane으로 포커스를 옮긴 뒤의 프레임을 비교한다. 실제로 기다리지 않고 렌더러에 그 시각을 전달한다. 설정은 모양의 첫 항목인 `ui.edition`에서 열린다. `ui.style`만 다른 설정 파일을 주면 인터페이스만 비교할 수 있다. `A`, `B`로 한쪽만 보거나 Space로 나란히 본다. `Actual pixels`는 PNG의 한 픽셀을 화면 한 픽셀에 맞추고 `2×`는 두 배로 확대한다. 한쪽을 스크롤하면 다른 쪽도 같은 곳을 보여 준다. 그림을 누르면 원본을 연다.

각 설정을 별도 프로세스에서 읽고 같은 예시 세션을 창의 Metal 렌더러로 그린다. 실제 데몬에 연결하지 않으며 화면에 보이는 명령을 실행하지 않는다. `--fonts DIR`로 그 실행에서만 폴더의 글꼴을 추가한다. 시스템의 글꼴도 쓰므로 같은 기기에서 비교한다.

## 스크린샷

`tools/shot.sh OUT.png [글...|궤적.jsonl...]`은 Linux에서 창의 스크린샷을 찍는다.

- 격리한 headless subline(`--gpu`)에 작업 트리의 debug 빌드로 데몬과 창을 띄운다. subline은 `$SUBLINE`, PATH 순으로 찾고, 없으면 그렇다고 알리고 끝난다.
- 인자가 글이면 세션에 보낸다(`subline-terminal send`). 파일이면 subline의 터치 궤적으로 재생한다. 예: `tools/pinch-out.jsonl`.
- `SIZE=1200x800`은 창의 크기, `CONFIG`는 처음에 쓸 설정 파일, `THEMES`는 프롬프트 테마(`NAME.toml`) 폴더다.
- 세션 안의 `subline-terminal`은 PATH의 것이다. 작업 트리의 것을 쓰려면 글에 `target/debug/subline-terminal`의 경로를 적는다.
- NixOS에서는 `tools/dev-shot.sh`를 쓴다. flake의 기본 devShell(`nix develop`)에서 빌드하고 libGL을 찾아 준 뒤 `shot.sh`를 부른다.

## 작업 트리를 띄워 보기

- `tools/dev.sh [인자...]`(NixOS): flake의 기본 devShell(`nix develop`)에서 debug로 빌드하고, 전용 소켓 `$XDG_RUNTIME_DIR/subline-terminal-dev.sock`의 데몬에 붙는 창을 연다. 쓰고 있는 세션은 설치된 데몬에 그대로 있다.
- 다른 곳에서는 `SUBLINE_TERMINAL_SOCKET`을 따로 주고 `target/debug/subline-terminal`을 띄운다.
- `tools/try.sh`: 터미널 안에서 돌려 손으로 해 보는 상황들이다(긴 출력, 빠른 출력, 색과 속성, 넓은 글자와 이모지, 긴 줄, 커서 옮기기, 전체 화면 프로그램 따위). `tools/try.sh N`은 하나를, `tools/try.sh all`은 빠른 것들을 차례로 돌린다. 다른 터미널에서 돌려 비교할 수 있다.

## 처리량

`tools/bench.sh [MB]`는 큰 출력이 얼마나 빨리 지나가는지 측정한다.

- release 빌드의 데몬을 전용 소켓에 띄우고, 세션에 평범한 줄과 색이 든 줄을 흘려 MB/s를 찍는다.
- 창 없이 측정하고, macOS와 Windows에서는 probe 창을 붙인 채로도 측정한다.
- 키에서 화면까지의 지연은 측정하지 않는다([로드맵](roadmap.ko.md)).

## README의 그림

`tools/figures.sh [NAME...]`은 README의 그림(`docs/figures/`의 `sessions`, `panes`, `commands`, `harness`)을 macOS의 창에서 다시 찍는다.

- 먼저 `cargo build --release`. 스크립트는 `target/release`의 프로그램을 쓴다(`BIN`으로 바꾼다). 그림은 `OUT`(기본 `docs/figures`)에 쓴다.
- 격리한 홈, 설정, 데몬 소켓에 세션들을 만들고 [probe](#probe) 창을 열어 `png PATH`로 받는다. 그림은 창의 내용만이다.
- PATH에 bash 5 이상, git, vim, nc가 있어야 한다.
- `harness`는 [예제 하네스](#예제-하네스)를 실행하고, 일을 나눠 주는 동안 그림을 받는다. 멤버에 친 것과 멤버에게서 읽은 것이 함께 가는 중이도록 표시 하나에 걸리는 시간을 기본보다 길게 하고, probe의 `flow FRACTION`으로 표시의 시간을 붙잡는다.
- 글꼴은 그 기계에서 터미널이 찾는 것이다. 타일링 창 관리자는 창의 크기를 제 것으로 바꾼다. 창 관리자가 제목으로 창을 따로 두는 규칙이 있으면 `TITLE`에 그 제목을 준다.

## 웹사이트

`site/`는 레포의 Markdown을 정적 사이트로 그린다. 사이트의 구조와 개발 서버는 [`site/README.md`](../site/README.md)에 있다.

```sh
cd site
pnpm install
PAGES_BASE_PATH=/subline-terminal pnpm run build
PAGES_BASE_PATH=/subline-terminal pnpm run check
```

- `check`는 모든 문서에 페이지가 있는지, 링크와 앵커와 그림이 가리키는 곳이 있는지, 문서마다 한국어와 영어가 둘 다 있고 제목의 수가 같은지 본다.
- 사이트는 설계 문서의 묶음과 순서를 언어마다 그 언어의 [설계](design.ko.md#설계-문서)의 지도에서 읽는다. 새 설계 문서는 두 지도에 넣는다.
- 첫 페이지(`site/app/(en)/page.tsx`)의 글은 README와 [설계](design.ko.md)의 원칙을 따른다. 그 둘을 바꾸면 함께 고친다.
- `.github/workflows/pages.yml`이 풀 리퀘스트와 `main`에서 같은 것을 돌리고, `main`의 것을 GitHub Pages에 올린다.

## clippy

- 커밋 전에 `cargo fmt --check`와 clippy를 본다. 경고는 0이다. CI는 clippy의 경고를 오류로 본다(`-D warnings`).
- `tools/clippy.sh [cargo clippy의 인자...]`는 세 플랫폼의 코드를 어느 플랫폼에서나 검사한다: Linux, `aarch64-apple-darwin`, `x86_64-pc-windows-msvc`. 링크는 하지 않으므로 다른 플랫폼의 코드도 검사된다.
- rustup에 `Cargo.toml`의 `rust-version`의 toolchain이 있으면 그것으로 검사한다. CI가 쓰는 것과 같다. 없으면 기본 toolchain으로 검사하고, lint가 다를 수 있다는 것과 설치하는 명령을 stderr에 찍는다.
- 먼저 `rustup target add aarch64-unknown-linux-gnu aarch64-apple-darwin x86_64-pc-windows-msvc`(`rust-version`의 toolchain에는 `--toolchain 버전`을 붙여서).
- Linux가 아닌 곳에서는 Linux 타깃의 빌드 스크립트가 pkg-config로 찾는 라이브러리를 빈 `.pc` 파일로 대신한다.
- target 폴더는 `target/clippy`를 따로 쓴다(`CARGO_TARGET_DIR`로 바꾼다).
- NixOS에서 Linux 타깃은 개발 환경 안에서, rustup의 clippy로 돌린다. flake의 개발 환경에는 clippy가 없다. rustup의 rustc는 개발 환경의 것과 다른 컴파일러여서 target을 따로 쓴다.

  ```sh
  nix develop -c sh -c 'PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=target/clippy cargo clippy --all-targets'
  ```

## CI

`main`으로 가는 푸시와 `main`을 향한 풀 리퀘스트마다 `.github/workflows/ci.yml`이 Linux, macOS, Windows에서 돈다.

- Rust는 clippy와 테스트 모두 `Cargo.toml`의 `rust-version`이다. 더 새 Rust에서 생긴 lint로 실패하지 않는다.
- clippy: `cargo clippy --locked --all-targets -- -D warnings`. Linux에서는 `cargo fmt --check`와 `python3 tools/test-check.py`도 본다.
- 테스트: `cargo nextest run --locked --workspace --profile ci`. 실패한 테스트 뒤의 것도 모두 돌아서, 한 번에 실패한 것이 다 보인다.
- Linux의 테스트에는 위의 글꼴 둘을 설치한다. 셸은 러너의 `/bin/sh`와 bash 그대로다.
- Nix: `nix flake check`가 flake의 패키지를 빌드한다. 패키지는 제 파일 목록(`nix/package.nix`의 fileset)으로 빌드해서, 빌드가 읽는 파일이 그 목록에 빠지면 여기서 실패한다.
- 창 테스트는 CI에 subline이 없어 건너뛴다.
- macOS의 bash는 `/bin/bash` 3.2여서 명령의 시작과 걸린 시간을 보는 테스트를 건너뛴다.
- Windows의 콘솔은 시스템의 conhost여서 그림을 보는 데몬 테스트를 건너뛴다.

## macOS의 키

`tools/macos-keys.sh`는 AppKit이 먼저 받는 키(Cmd·Option과 방향키, Backspace, Delete)가 프로그램에 무엇으로 가는지 본다.

- 격리한 홈, 설정, 데몬 소켓에 창을 띄우고, 그 프로세스에 키를 직접 넣어(`CGEventPostToPid`) 세션이 받은 바이트를 기대한 것과 비교한다.
- 창이 몇 초 동안 앞에 떠서 키보드를 갖는다.
- `swiftc`(Xcode Command Line Tools)가 있어야 한다.
- 이 스크립트를 돌리는 터미널 앱에 시스템 설정 → 개인정보 보호 및 보안의 Device Control and Data Access 권한이 있어야 한다. subline-terminal의 세션에서 돌리면 subline-terminal에 그 권한을 준다. 권한은 서명에 묶인다. 서명이 바뀐 빌드에서는 목록에서 지우고 다시 넣는다.

## 이전 버전에서 핫 리스타트

프로토콜이나 핫 리스타트로 넘기는 상태([형식](design/sessions.ko.md#넘기는-상태의-형식))를 바꾸면, 바꾸기 전 빌드의 데몬이 세션을 지금 빌드에 넘기는지 본다. 공개한 버전보다 앞선 빌드는 대상이 아니다.

```sh
git worktree add ../old <바꾸기 전의 커밋이나 공개한 버전의 태그>
(cd ../old && cargo build --release)
OLD_BUILD=$PWD/../old/target/release cargo test -p subline-terminal --test window older
OLD_BUILD=$PWD/../old/target/release cargo test -p subline-terminald --test sessions older
```

- 이름에 `older`가 든 테스트만 돈다. `OLD_BUILD`는 바꾸기 전 빌드의 `subline-terminal`과 `subline-terminald`가 있는 폴더다. 없으면 `skipped: no $OLD_BUILD`를 찍고 건너뛴다.
- 데몬 쪽 테스트는 이전 데몬이 세션을 넘기는 것을, 창 쪽 테스트는 이전 버전의 창이 지금 버전의 창이 되는 것까지 본다. 창 쪽은 subline이 있어야 돈다.

## 설치한 뒤 확인

`tools/install-test.sh`는 `tools/install.sh`가 돌고 있는 데몬을 다루는 것([설치](install.ko.md#돌고-있는-데몬))과 [짧은 이름](install.ko.md#짧은-이름)을 설치하는 것을 Linux와 macOS에서 돌려 본다.

- 홈, 설치하는 폴더, 데몬의 소켓이 모두 임시 폴더의 것이다. 사용자의 설치와 쓰고 있는 데몬은 그대로다.
- NixOS에서는 먼저 개발 환경 밖의 `tools/install.sh`가 빌드하지 않고 flake를 가리키며 끝나는지 본다.
- 데몬이 없을 때, 핫 리스타트하는 데몬(세션 하나와 함께), 세션을 넘기지 못하는 데몬(`--end-sessions` 없이, 그리고 주고), 핫 리스타트하지 못하는 데몬(프로토콜이 더 새 것)을 차례로 본다.
- 세션을 넘기지 못하는 데몬과 프로토콜이 더 새 데몬은 `crates/testkit`의 stub 데몬이다(`stub-daemon SOCKET [PROTOCOL]`). hello마다 그 프로토콜로 답하고 다른 일은 하지 않는다.
- debug 빌드를 그대로 설치한다. `tools/install.sh`는 `SUBLINE_TERMINAL_BUILT`가 가리키는 폴더의 프로그램을 빌드하지 않고 설치한다.

`tools/install.sh`는 release로 빌드해 설치하고, 돌고 있는 데몬을 세션을 유지한 채 핫 리스타트한다([설치](install.ko.md)). 설치하기 전과 뒤:

| 볼 것 | 방법 |
| --- | --- |
| 설치하기 전에, 돌고 있는 데몬을 설치가 어떻게 다룰지 | `target/release/subline-terminal daemon status`([사용 안내](guide.ko.md#창과-세션)) |
| 데몬이 설치한 빌드인지 | `subline-terminal daemon status`가 `same`으로 시작하는 행을 찍는다 |
| 세션이 그대로인지 | `subline-terminal ls` |
| 데몬이 아는 값(`tail`, `status`, `parent` 따위) | `subline-terminal ls --json` |
| macOS에서 열려 있던 앱이 새 버전으로 넘어갔는지 | 터미널 로그(데몬 소켓 옆의 `terminal.log`)의 `takes over` |
| macOS의 서명이 신원으로 되었는지 | `codesign -d -r- ~/Applications/subline-terminal.app`이 `certificate leaf`를 출력한다(`cdhash`면 ad hoc이다) |

- 프로토콜을 올린 커밋도 같은 방법으로 설치한다. 핫 리스타트가 이전 버전의 데몬을 넘겨받는다. 처음 공개한 프로토콜보다 앞선 빌드의 데몬은 넘겨받지 못해서, 설치는 아무것도 바꾸지 않고 3으로 끝난다. `tools/install.sh --end-sessions`가 그 데몬과 세션을 끝내고 설치한다.
- 작업 트리의 빌드는 테스트와 probe 창에만 쓰인다. 쓰고 있는 창에서 바뀐 것을 보려면 설치한다.
- Finder·Dock·시작 메뉴에서 뜬 창의 stderr(panic의 backtrace 포함)는 터미널 로그(데몬 소켓 옆의 `terminal.log`)에 남는다. 1MB를 넘으면 `terminal.log.old`로 넘긴다.
- Windows의 setup.exe는 `tools/windows-setup-test.ps1`이 설치, 세션이 도는 데몬 위의 업데이트, 지우기를 제 이름의 제품으로 따로 돌려 본다. 사용자의 설치와 PATH는 그대로다.

## 릴리스

버전을 매기는 규칙과 릴리스의 순서는 [릴리스](releasing.ko.md)에 있다. 그 스크립트와 패키지는 다음으로 확인한다.

| 볼 것 | 방법 |
| --- | --- |
| `tools/release.sh`, `tools/release-check.sh`, `tools/release-notes.sh` | `tools/release-test.sh` |
| Linux 패키지(`tools/package-linux.sh`, `tools/linux-install.sh`) | `tools/package-linux-test.sh PACKAGE` |
| 릴리스 workflow와 세 플랫폼의 패키지 | [dry run](releasing.ko.md#dry-run) |

### 릴리스 스크립트

`tools/release-test.sh`는 세 스크립트를 이 저장소의 clone에서 돌려 본다.

- clone은 임시 폴더에 있고 remote가 없다. 이 저장소의 커밋, 태그, 작업 트리는 그대로다.
- clone은 마지막 커밋의 것이고, 세 스크립트만 작업 트리의 것을 쓴다.
- `release.sh`가 거절하는 것(잘못된 버전, `main`의 것보다 옛 버전, `main`이 아닌 브랜치, 깨끗하지 않은 작업 트리, 이미 있는 태그)과 그때 아무것도 바뀌지 않는 것을 본다.
- 릴리스 하나를 만들어 커밋 둘과 태그, 두 커밋의 버전과 릴리스 날짜, `Cargo.lock`을 본다.
- 태그에서 빌드한 프로그램의 `--version`이 릴리스 날짜를 찍고, 그 뒤 커밋의 것은 찍지 않는 것을 본다. 프로그램은 `target/release-test`에 빌드한다.
- `release-check.sh`가 그 태그를 받고, 다른 태그, 릴리스 날짜가 없는 것, `-dev` 버전을 거절하는 것을 본다.
- 첫 릴리스의 글과, 커밋 몇 개 뒤에 만든 다음 릴리스의 글을 본다.

### Linux 패키지

`tools/package-linux-test.sh PACKAGE`는 그것을 돌린 Linux에서 패키지를 확인한다. 릴리스 workflow가 배포판마다의 컨테이너에서 돌리는 것이 이 스크립트다.

- 홈, 설치하는 폴더, 데몬의 소켓이 모두 임시 폴더의 것이다. 사용자의 설치와 쓰고 있는 데몬은 그대로다.
- `ldd`, `objdump`, `readelf`(binutils)가 있어야 한다.

| 보는 것 | 방법 |
| --- | --- |
| 패키지에 든 파일 | 압축을 푼 폴더의 목록 |
| 두 프로그램이 필요로 하는 라이브러리와 심볼이 그 기계에 있는지 | `ldd -r` |
| `tools/package-linux.sh`가 맞춘 glibc보다 새 심볼을 요구하지 않는지 | `objdump -T`의 `GLIBC_` 버전 |
| 로더가 배포판이 두는 자리의 것인지 | `readelf -l` |
| 패키지의 `install.sh`가 설치하는지 | 프로그램, 짧은 이름, 데스크톱 항목과 아이콘 |
| 설치한 명령이 패키지의 버전인지 | `subline-terminal --version` |
| 창 없이 데몬이 뜨고 세션이 생기는지 | `new -d`, `ls` |
