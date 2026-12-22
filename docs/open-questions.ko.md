# 미결 질문

[← 설계](design.ko.md) · [English](open-questions.md)

아직 정하지 않은 것을 모은다. 정하기 전까지는 적힌 "지금"이 동작이고, 에이전트는 이것을 임의로 정하지 않는다. 항목마다 지금의 동작과, 알려진 것이 있으면 "아는 것"을 적는다. 정하면 그 주제의 문서에 옮기고 여기서 지운다. 할 일과 아이디어는 [로드맵](roadmap.ko.md)에 있다.

## 세션과 데몬

### logind가 사용자 프로세스를 끝내는 기계

- **지금**: 데몬은 로그인 세션의 cgroup에 남는다. logind의 `KillUserProcesses`가 `no`(대부분 배포판의 기본)면 로그아웃 뒤에도 살고, `yes`면 로그아웃에서 끝난다. 데몬이 따로 하는 일은 없다.
- **아는 것**: `systemd-run --user --scope`로 띄워도 살지 못한다. linger를 켜거나 사용자 서비스로 두면 산다. 사용자 서비스는 linger가 꺼져 있으면 마지막 로그인 세션과 함께 내려간다.
- **문서**: [세션과 데몬](design/sessions.ko.md)

### Linux에서 한 프로세스가 창 여럿을 띄울지

- **지금**: Linux와 Windows는 창마다 프로세스다. macOS만 한 프로세스가 창 여럿을 띄운다.
- **아는 것**: macOS에서 그렇게 한 이유는 창마다 프로세스면 Dock 아이콘이 창마다 생기고 Cmd+\` 창 돌기가 되지 않아서다.
- **문서**: [macOS](design/macos.ko.md)

### 크기와 수정 시각이 같은 두 빌드

- **지금**: 클라이언트는 디스크의 `subline-terminald`가 도는 데몬과 다른 빌드인지를 프로그램 파일의 크기와 수정 시각으로 본다. Nix 스토어의 수정 시각은 모두 같아서, 크기까지 같은 두 빌드는 다른 빌드로 알아채지 못하고 핫 리스타트하지 않는다.
- **문서**: [세션과 데몬](design/sessions.ko.md), [설치](install.ko.md#nixos)

### 다른 기계의 데몬에 붙기

- **지금**: `remote HOST`의 창 하나가 기계 하나의 데몬에 ssh로 붙는다. 여러 기계의 세션을 한 사이드바에 보이는 것은 [로드맵](roadmap.ko.md#나중)에 있다.
- **아는 것**: `send --mark`의 MARK는 CLI가 제 시계로 찍고, `wait --since`는 그것을 데몬이 제 시계로 적은 상태의 시각과 견준다. 기계가 다르면 두 시계가 어긋난 만큼 빨리 끝난 상태를 놓치거나 지난 상태를 센다. MARK를 대상 데몬의 시계로 받아야 하고, 여러 기계의 세션을 함께 기다리면 MARK가 기계마다 다르다.
- **아는 것**: 세션 사이의 메시지 표시는 한 창의 pane 사이에만 그린다. 기계가 다른 pane 사이의 메시지를 어떻게 보일지 정해야 한다.
- **아는 것**: 그 기계에서는 ssh 명령이 받는 PATH의 `subline-terminal`을 실행한다. 대화형이 아닌 ssh의 PATH에는 `~/.local/bin`이나 `~/.cargo/bin`이 없는 경우가 많다. 다른 경로를 주는 설정이나 옵션, 로그인 셸로 실행하기가 후보다.
- **문서**: [다른 기계의 세션](design/remote.ko.md), [상태를 기다리는 명령](design/status.ko.md#상태를-기다리는-명령), [세션 사이의 메시지](design/flow.ko.md), [passthrough attach](design/attach-here.ko.md)

## 다른 터미널 안에서 붙기

### `attach --here`의 명령 이름

- **지금**: `attach --here NAME`이다. `attach NAME`은 창을 연다.
- **아는 것**: 따로 된 이름(`here`, `tty`)이 후보다.
- **문서**: [passthrough attach](design/attach-here.ko.md)

### `attach --here`에서 떨어지는 키

- **지금**: 없다. 바깥 터미널을 닫으면 떨어진다.
- **아는 것**: tmux의 Ctrl+B d 같은 키가 필요한지가 질문이다.
- **문서**: [passthrough attach](design/attach-here.ko.md)

### VS Code 확장

- **지금**: 없다. VS Code의 터미널 프로필에 `attach --here`를 건다([사용 안내](guide.ko.md#다른-터미널-안에서-붙기-vs-code-등)).
- **아는 것**: 확장이라면 `Pseudoterminal` API로 붙고 Quick Pick으로 세션을 고른다.

## 창

### 접힌 사이드바에 남길 것

- **지금**: 접힌 사이드바는 완전히 숨는다. 다른 세션의 배지는 상단바에 요약된다.
- **아는 것**: 얇은 줄에 배지만 남기는 것이 후보다.
- **문서**: [세션 목록: 사이드바](design/sidebar.ko.md)

### stack이 넘칠 때 오래된 pane 접기

- **지금**: master stack에서 stack에 자리가 모자라면 새 pane을 더하지 않고 창의 문맥 줄에 알린다. 세션은 목록에 남는다.
- **아는 것**: 오래된 pane을 헤더 한 행으로 접는 것이 후보다.
- **문서**: [창 안의 분할](design/panes.ko.md)

### tmux 호환에서 리더의 그림

- **지금**: `subline-terminal claude`의 리더는 그림을 그리지 않는다. shim이 tmux passthrough가 없다고 답하기 때문이다.
- **아는 것**: passthrough를 받아 주면 그림을 그릴 수 있다.
- **문서**: [tmux 호환](design/tmux.ko.md)

### tmux 호환에서 select-layout

- **지금**: `select-layout`은 아무것도 하지 않는다. Claude Code는 teammate를 띄울 때마다 `select-layout main-vertical`을 부르지만, 셋째 teammate부터는 앞 teammate의 pane을 반으로 나눈 그대로다(오른쪽 열이 1/2, 1/4, 1/4). 배치 방식이 auto면 teammate가 에이전트로 알려질 때 창이 pane들을 [저절로 배치](design/panes.ko.md#저절로-배치하기)하므로 그대로 남지 않는다.
- **아는 것**: tmux는 `main-vertical`로 오른쪽 열의 pane들을 고르게 한다. 리더의 창에서 그 열을 고르게(`equalize-panes`처럼) 하는 것이 후보다. 사용자가 바꾼 배치를 shim이 바꾸게 된다는 것이 걸린다.
- **문서**: [tmux 호환](design/tmux.ko.md)

### 설정 페이지와 세션 목록이 한 타입에 있는 것

- **지금**: 창을 덮는 페이지(세션, 설정, 도움말의 탭)와 사이드바의 세션 목록이 코드에서 한 타입(`Picker`)이다.
- **문서**: [터미널 둘레](design/window.ko.md)

### 데몬이 사라질 때 세션을 기다리던 pane

- **지금**: pane이 세션을 요청하고(새 세션, 이름으로 붙기, 프로그램을 도는 세션) 데몬의 답을 받기 전에 데몬이 사라지면, 다시 연결한 뒤 그 요청을 다시 보내지 않는다. pane은 세션의 이름을 받은 적이 없어 비어 있고, 사이드바에서 세션을 고르면 채워진다. 세션을 보이던 pane은 다시 연결한 뒤 제 세션에 다시 붙는다.
- **문서**: [창 안의 분할](design/panes.ko.md)

### 문맥 줄이 키를 받는 것과 다를 때

- **지금**: 키를 받는 순서와 문맥 줄을 고르는 순서가 따로다. 둘이 함께 떠 있으면 문맥 줄이 키를 받지 않는 쪽의 것일 때가 있다.
  - 키보드로 글을 고르는 중에 hints를 띄우면 키는 hints가 받고, 줄은 글 고르기의 것이다.
  - pane의 크기를 키로 바꾸는 중에 hints나 명령 기록을 띄우면 키는 hints나 명령 기록이 받고, 줄은 크기 바꾸기의 것이다.
  - 끝난 세션에서 찾기를 열면 찾기 줄이 보이지만 친 글자는 찾기에 들어가지 않는다. 끝난 세션이 키를 받는다.
  - pane의 줄은 크기 바꾸기를 hints, 명령 기록, 찾기보다 앞에 두는데, 키는 hints와 명령 기록이 크기 바꾸기보다 먼저 받는다.
- **문서**: [터미널 둘레](design/window.ko.md), [키](design/keys.ko.md)

### 다른 것이 키를 받는 동안 프로그램에 가는 키 떼기

- **지금**: 키 떼기를 알려 달라고 한 프로그램(kitty 키보드 프로토콜)은, 설정·도움말 페이지가 떠 있거나 pane의 크기를 키로 바꾸는 중이 아니면 키를 뗀 것을 듣는다. 찾기, command palette, 명령 기록, 사이드바, 키보드로 글 고르기, hints, 붙여넣기 물음이 키를 받는 동안에도 듣는다. 누른 것은 듣지 못하고 뗀 것만 듣는다.
- **문서**: [키](design/keys.ko.md)

### 붙여넣기 물음, hints, 끝난 세션에서 입력기가 확정한 글

- **지금**: 입력기가 확정한 글은 키와 다른 길로 간다. 페이지, command palette, 키를 가진 사이드바, 찾기는 그 글을 받고, 명령 기록은 버린다. 키보드로 글 고르기와 pane의 크기 바꾸기는 그 글에 끝난다. 붙여넣기를 묻는 중이거나 hints가 떠 있거나 세션이 끝난 pane에서는 키는 그것들이 받지만, 입력기가 확정한 글은 세션에 간다.
- **문서**: [입력](design/input.ko.md), [키](design/keys.ko.md)

### 다른 프로세스의 창을 앞으로 가져오기

- **지금**: 같은 트리의 세션을 다른 창이 보일 때, macOS는 같은 프로세스의 그 창을 앞으로 가져온다. Linux와 Windows, 그리고 macOS에서 그 창이 다른 프로세스의 것일 때는 이 창의 새 pane에 그 세션을 연다.
- **아는 것**: 다른 프로세스의 창에는 데몬을 거쳐 알릴 수 있다(`Request::Raise`, 알림을 눌렀을 때 쓴다). 남은 것은 앞으로 올 권한이다. Wayland는 누른 창의 activation token을 넘겨야 하고(xdg-activation), Windows는 누른 프로세스가 `AllowSetForegroundWindow`로 허락해야 한다.
- **문서**: [창 안의 분할](design/panes.ko.md#트리마다-뷰)

### 한 트리의 떠난 뷰가 여럿일 때

- **지금**: 부모가 바뀌어 떠난 뷰 둘이 한 트리에 속하면, 그 트리의 세션으로 갈 때 가장 최근에 떠난 뷰로 간다. 다른 뷰는 그대로 남는다.
- **아는 것**: 두 뷰를 합치거나, 부모가 바뀔 때 떠난 뷰의 pane을 트리를 따라 옮기는 것이 후보다.
- **문서**: [창 안의 분할](design/panes.ko.md#트리마다-뷰)

### 열지 못한 세션에서 멈추는 `next-session`

- **지금**: `next-session`·`previous-session`은 지금 세션에서 센다. 같은 트리의 다음 세션이 자리가 모자라 열리지 않으면 포커스가 그대로이므로, 다시 눌러도 같은 세션에서 멈춘다.
- **아는 것**: 열지 못한 세션을 건너뛰거나, 센 자리를 창이 따로 기억하는 것이 후보다.
- **문서**: [창 안의 분할](design/panes.ko.md#트리마다-뷰)

### 보이는 뷰의 마지막 pane을 닫을 때

- **지금**: 창이 닫히고 떠난 뷰도 사라진다. 데몬에 맡기는 것은 보이는 뷰뿐이고, pane이 하나면 맡기지 않는다. 고른 세션의 [새 창으로 옮기기]가 보이는 뷰의 pane을 모두 닫을 때도 같다.
- **아는 것**: 떠난 뷰가 있으면 가장 최근의 것으로 가는 것이 후보다.
- **문서**: [창 안의 분할](design/panes.ko.md#트리마다-뷰)

### 다른 창이 보이는 세션의 pane이 있는 떠난 뷰

- **지금**: 떠난 뷰로 돌아오면 다른 창이 보이는 세션의 pane도 다시 붙는다. 두 창이 같은 세션을 보이고, PTY 크기는 마지막으로 입력했거나 포커스를 받은 쪽을 따른다. `pane-to-window`와 [새 창으로 옮기기]는 보이는 뷰의 pane만 닫으므로, 옮긴 세션의 pane도 떠난 뷰에 남는다.
- **아는 것**: 닫은 창의 배치를 되살릴 때는 다른 창이 보이는 세션의 pane을 뺀다. 같이 빼거나, 그 창으로 가는 것이 후보다.
- **문서**: [창 안의 분할](design/panes.ko.md#트리마다-뷰), [세션 목록](design/sidebar.ko.md#고른-세션을-새-창에)

## Orca

### Orca의 archive script가 남길 세션

- **지금**: [`examples/orca/archive.sh`](../examples/orca/README.md)는 Orca가 지우는 worktree의 세션을 모두 끝낸다. 에이전트가 사용자에게 남긴 세션(넘겨받은 셸, 쓰는 중인 dev 서버)도 끝난다.
- **아는 것**: 남길 세션을 가리는 표시가 필요하다. 이름 규칙(접미사 따위), 창이 보이고 있는 세션(`state`가 `attached`)은 두기 같은 것이 후보다. 폴더가 지워진 뒤의 셸과 dev 서버는 대개 쓸 수 없다.
- **문서**: [Orca와 함께 쓰기](design/orca.ko.md#정리)

## 그리기

### subline의 스크롤 물리를 함께 쓸지

- **지금**: 스크롤의 관성과 스프링은 터미널이 직접 계산한다.
- **아는 것**: subline의 `subline-motion`, `subline-gesture` 크레이트를 쓰는 것이 후보였다.
- **문서**: [그리기](design/drawing.ko.md)

### Linux의 밝기 모드

- **지금**: Linux의 창은 OS의 밝기 모드를 읽지 않는다. `colors.theme_light`·`colors.theme_dark`를 적어도 `colors.theme`의 테마를 쓴다.
- **아는 것**: 데스크톱은 XDG desktop portal(`org.freedesktop.portal.Settings`)의 `org.freedesktop.appearance` `color-scheme`(0 정하지 않음, 1 어두움, 2 밝음)으로 모드를 알리고, 바뀌면 `SettingChanged` 신호를 보낸다. Linux의 창에는 D-Bus 클라이언트(`zbus`)가 있고, 첫 알림 때에만 연결한다. core와 데몬, 프로토콜은 의존하지 않는다. 테마를 미리 보는 중에 모드가 바뀌면 어떻게 할지가 남았다. `gdbus`·`busctl` 같은 명령은 배포판마다 있는 것이 달라 쓰지 않는다.
- **문서**: [그리기](design/drawing.ko.md#색-테마와-os의-밝기-모드)
