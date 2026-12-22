# 코드 구조

[← 설계](design.ko.md) · [English](architecture.md)

설계 문서가 무엇을 하는지를 적는다면, 이 문서는 코드가 어떻게 나뉘어 있고 어디를 열어야 하는지를 적는다. 크레이트와 폴더마다 맡는 일의 표는 [AGENTS.md](../AGENTS.ko.md#구조)에 있다. 구조를 바꾸면 이 문서도 고친다.

## 크레이트

```mermaid
graph LR
  terminal["subline-terminal (crates/terminal)"]
  surface["subline-terminal-surface (crates/surface)"]
  core["subline-terminal-core (crates/core)"]
  daemon["subline-terminald (crates/daemon)"]
  gateway["subline-terminal-gateway (crates/gateway)"]
  proto["subline-terminal-proto (crates/proto)"]
  terminal --> core --> proto
  core --> surface --> proto
  terminal --> proto
  daemon --> proto
  gateway --> proto
```

- `crates/proto`는 데몬과 클라이언트가 맞춰야 하는 것만 가진다. 데몬과 창은 서로를 모르고 이 크레이트만 함께 쓴다.
- `crates/daemon`은 세션을 소유하는 프로그램이다. core에 의존하지 않는다: 창이 없어도 돌고, 창의 코드가 바뀌어도 다시 빌드되지 않는다.
- `crates/gateway`는 휴대폰 브라우저의 페이지를 제공하는 프로그램이다. `crates/proto`에서는 소켓 경로와 환경 변수의 이름, 받은 파일의 저장만 쓰고, 세션에는 `subline-terminal`의 명령으로 닿는다([휴대폰 브라우저의 페이지](design/web.ko.md)).
- `crates/surface`는 한 터미널 화면에서 프로그램에 보내는 입력과 선택·복사, 스크롤과 새 출력에 따른 뷰의 위치, 그림 셀의 위치를 정한다. 텍스트를 조판하고 여러 셀에 걸친 컬러 이모지의 픽셀을 제공한다. 셀 색상과 선택 영역의 대비를 계산하고 상자 그리기 문자와 블록 문자, Powerline, 텍스트 장식의 도형도 제공한다. 호스트는 창 이벤트를 키와 셀 좌표로 바꾸고 포커스, 소켓, 클립보드와 그리기를 맡는다. 다른 호스트도 창 전체를 만들지 않고 같은 규칙을 쓴다.
- `crates/core`는 창 하나의 상태와 그 프레임이다. 창 시스템과 OS의 크레이트를 쓰지 않아서, 창 없이 테스트하고 세 플랫폼이 같은 동작을 가진다. 창을 열지 않는 명령도 설정, 내장 프롬프트, 세션의 상태를 짐작하는 규칙, 창이 무엇으로 열리는지의 규칙을 여기서 가져다 쓴다.
- `crates/terminal`은 바이너리다. 명령 줄을 읽어 창을 열지 않는 명령(`cli/`)이나 그 플랫폼의 창(`platform/`)으로 넘긴다.
- `crates/testkit`은 테스트만 쓴다(`dev-dependencies`).
- core의 `pub`은 바이너리가 쓰는 것만이다. 그래서 `pub`의 목록이 창과 core 사이의 계약이고, `tools/core-surface.py`가 쓰이지 않는 `pub`을 찾는다([테스트](testing.ko.md#무엇을-바꾸면-무엇을-돌리나)).

## 데몬

세션의 설계는 [세션과 데몬](design/sessions.ko.md)에 있다.

### 세션과 프로그램

- 세션(`Session`)은 프로그램이 바뀌어도 그대로인 것을 가진다: 번호와 이름, 크기, `owner`, 창이 알린 색, 셸이 알린 폴더, 쓰인 시각들, 부모 세션과 접힘.
- 프로그램(`Program`)은 세션이 지금 도는 것 하나다: 출력을 읽어 넣는 터미널(`alacritty_terminal::Term`), 바이트로 붙은 클라이언트(`Tap`), 그림, 제목, 알린 상태와 마지막 줄들. 세션에 다른 프로그램을 주면([프로그램이 옆에 띄우기](design/beside.ko.md)) `Program`이 새것으로 바뀐다.
- 프로그램이 도는지는 `Life`다: 돌고 있고 스레드가 PTY를 읽는 것(`Running`), 돌고 있지만 핫 리스타트를 위해 읽기를 멈춘 것(`Stopped`), 끝난 것(`Ended`). PTY는 읽는 스레드가 소유하고, 데몬은 그 스레드에 입력을 보내는 통로와 PTY의 번호를 가진다.
- `Daemon`이 세션들, 클라이언트들, 닫힌 창의 배치를 가진다. 클라이언트의 요청은 범위마다 나뉘어 있다(`daemon/requests/`): 데몬과 모든 세션에 관한 것, 그 클라이언트가 보는 세션에 관한 것, 이름이나 번호로 가리킨 세션에 관한 것.

### 스레드와 잠금

- 클라이언트마다 스레드 둘: 요청을 읽어 `Daemon`에 넘기는 것과, 알림을 순서대로 쓰는 것. 쓰는 스레드가 화면 여럿이 밀려 있으면 마지막 것만, 바뀐 줄만 보낸다([데몬과 터미널 사이](design/protocol.ko.md)).
- 도는 프로그램마다 스레드 하나가 PTY를 읽어 터미널에 넣고, 일어난 일을 채널로 알린다.
- 스레드 하나가 그 채널을 읽어 `Daemon`에 넘기고, 바뀐 세션의 화면을 프레임마다 한 번 클라이언트에 보낸다.
- `Daemon`은 뮤텍스 하나 안에 있다. 프로그램마다 PTY를 읽는 스레드와 함께 쓰는 잠금이 셋(터미널, tap, 그림) 있다.
- 잠그는 순서는 `Daemon`, 터미널, 그 다음 tap이나 그림이다. tap과 그림은 함께 잡지 않고, 두 프로그램의 잠금도 함께 잡지 않는다. PTY를 읽는 스레드는 `Daemon`의 잠금을 잡지 않고 채널로만 알린다. 이 순서의 이유는 `crates/daemon/src/program.rs`의 `Program`에 적혀 있다.
- 잠금은 스레드가 잡은 채 panic해도 다시 잡는다. 한 클라이언트의 요청에서 난 panic이 다른 세션을 멈추지 않는다.

### 핫 리스타트

데몬은 PTY를 읽는 스레드를 멈추고, 세션의 상태를 이름 없는 파일에 써서, 그 파일과 듣는 소켓과 PTY를 연 채 새 프로그램으로 exec한다. 새 데몬은 그 상태를 읽어 세션을 다시 만든다. 넘기는 상태의 형식과 그 형식이 커지는 규칙은 [세션과 데몬](design/sessions.ko.md#핫-리스타트)에 있고, 코드는 `crates/daemon/src/hot_restart/`와 `daemon/hot_restart.rs`다. Windows에는 없다([Windows](design/windows.ko.md)).

## 창

### View

- `View`(`crates/core/src/view/`)가 창 하나의 상태다. 창은 일어난 일을 메서드로 넘긴다: 키, 포인터, 손가락, 입력기의 글, 붙여넣을 글, 크기, 데몬의 알림, 타이머.
- `View`는 창이 할 일을 `Effect`로 쌓아 두고(`View::effects`), 그릴 것을 프레임으로 만든다(`View::frame`). 창 시스템을 직접 부르지 않는다.
- 데몬과의 연결은 `View`가 연다. 창의 것 하나(목록, 보이지 않는 세션에 하는 일)와 pane마다 하나다. 연결을 여는 방법은 창이 `Connector`로 넘기고, 테스트는 소켓 쌍을 넘긴다.
- `View`의 필드는 맡는 것마다 묶여 있고(pane들, 사이드바, 포인터, 손가락, 입력기 따위), 파일도 그 묶음을 따른다.

알아 둘 상태 기계는 둘이다.

- `Opening`(`view/opening.rs`): 창이 무엇으로 열렸는지에 따라 첫 크기를 받은 뒤 데몬에 무엇을 묻고 무엇을 기다리는지다([창 안의 분할](design/panes.ko.md)).
- `KeysTo`(`view/input.rs`): 키 하나가 어디로 가는지다. 떠 있는 것 가운데 순서가 앞선 것이 키를 받는다. 문맥 줄은 따로 된 순서를 가진다([터미널 둘레](design/window.ko.md)).

### 플랫폼의 창

플랫폼의 창(`crates/terminal/src/platform/`의 `linux/`, `macos/`, `windows/`)이 하는 일은 셋이다.

- 그 시스템의 이벤트를 `View`의 메서드 호출로 바꾼다. 키와 포인터 이벤트에는 그때 눌린 modifier를 함께 넘긴다.
- `Effect`를 실행한다: 제목, 클립보드, 알림, 새 창, 타이머 따위.
- 프레임을 그린다. 프레임은 draw call의 순서(`Frame::passes`)다: pane마다 그 사각형으로 잘라 칸의 배경, 그림, 글자를 그리고, 마지막에 pane 위의 것(헤더, 경계, 사이드바, 문맥 줄 따위)을 그린다. 글자는 아틀라스 텍스처 하나에서, 그림은 그림마다의 텍스처에서 온다.

창들이 똑같이 하는 일(알림을 읽는 스레드, 프로그램 띄우기, probe 서버, 터미널 로그)은 core의 `window` 모듈에 있다. 플랫폼마다 다른 것은 [macOS](design/macos.ko.md)와 [Windows](design/windows.ko.md)에, 그리기는 [그리기](design/drawing.ko.md)에 있다.

macOS의 `crates/terminal`은 같은 `TermView`와 Metal 렌더러를 `Embedded`로도 제공한다. 호스트가 AppKit의 창과 이벤트 루프를 소유한다. 명시적으로 연결할 때 실행 중인 로컬 데몬에서 세션 ID를 확인한다. 내장 뷰는 데몬을 시작하거나 교체하지 않는다. 창 장식은 호스트가 맡고 사이드바는 접힌 상태로 시작한다. 세션과 pane은 독립 창과 같은 `View`가 관리한다. 호스트는 포커스된 세션과 교체를 미뤄야 하는 상태를 읽는다. 뷰를 제거해도 세션은 유지된다.

## 프로토콜

메시지는 길이를 앞에 붙인 postcard이고, 요청(`Request`)과 알림(`Notice`) 두 enum이다. 버전이 다른 클라이언트와 데몬은 맨 앞의 네 메시지만 함께 쓰고, 그것으로 클라이언트가 데몬에 핫 리스타트를 청한다. 메시지를 바꾸는 규칙은 [AGENTS.md](../AGENTS.ko.md#구조)에, 통로와 화면을 보내는 방법은 [데몬과 터미널 사이](design/protocol.ko.md)에 있다.

## 어디서 시작하나

| 하려는 일 | 여는 곳 |
| --- | --- |
| 설정 키를 더한다 | `crates/core/src/config.rs`: `Config`의 필드와 `Config::default()`의 기본값, `KNOBS` 표의 한 행(이름, 종류, 설명, 읽고 쓰는 법). 파일 읽기, `config schema`, 설정 페이지가 그 표를 따른다 |
| 터미널의 동작과 키를 더한다 | `crates/core/src/bindings.rs`: `Action`과 `ACTIONS` 표의 한 행(`[keys]`의 이름, 설명, 기본 키. macOS의 표는 따로다). 하는 일은 `view/actions.rs`의 `View::perform`. command palette와 도움말은 표에서 나온다 |
| 창이 할 일을 더한다 | `crates/core/src/view/effect.rs`의 `Effect`, 그리고 세 플랫폼의 창이 `Effect`를 받는 자리 |
| 세션이 끝나도 남는 인계 메모 | `crates/terminal/src/cli/msg.rs`. 데몬을 거치지 않고 작업별 로컬 디렉터리를 쓴다 |
| 요청이나 알림을 더한다 | `crates/proto`의 메시지(enum의 끝에 붙이고 `VERSION`을 올린다), 데몬의 `daemon/requests/`, 보내는 쪽(`crates/core/src/view/`나 `crates/terminal/src/cli/`) |
| 휴대폰의 페이지를 바꾼다 | `crates/gateway/src/page/`의 HTML, CSS, JavaScript. 페이지에 보내는 것은 `changes.rs`(바뀐 것만 고른다)와 `server.rs`, 명령이 찍는 것은 `crates/terminal/src/cli/`(`screen.rs`, `list.rs`) |
| 프로그램의 출력에서 무언가를 알아본다 | `crates/daemon/src/scan.rs`(해석기가 버리는 것)와 `answers.rs`(질의의 답), 그것이 `Daemon`에 하는 일은 `daemon/events.rs` |
| 화면에 무언가를 그린다 | `crates/core/src/view/draw.rs`(프레임의 단계)와 `crates/core/src/scene/` |
| 창의 동작을 테스트한다 | `crates/core/src/view/tests/`([테스트](testing.ko.md#층)) |
