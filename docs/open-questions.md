# 미결 질문

[← 설계](design.md)

아직 정하지 않은 것을 모은다. 정하기 전까지는 적힌 "지금"이 동작이고, 에이전트는 이것을 임의로 정하지 않는다. 항목마다 지금의 동작과, 알려진 것이 있으면 "아는 것"을 적는다. 정하면 그 주제의 문서에 옮기고 여기서 지운다. 할 일과 아이디어는 [로드맵](roadmap.md)에 있다.

## 세션과 데몬

### logind가 사용자 프로세스를 끝내는 기계

- **지금**: 데몬은 로그인 세션의 cgroup에 남는다. logind의 `KillUserProcesses`가 `no`(대부분 배포판의 기본)면 로그아웃 뒤에도 살고, `yes`면 로그아웃에서 끝난다. 데몬이 따로 하는 일은 없다.
- **아는 것**: `systemd-run --user --scope`로 띄워도 살지 못한다. linger를 켜거나 사용자 서비스로 두면 산다. 사용자 서비스는 linger가 꺼져 있으면 마지막 로그인 세션과 함께 내려간다.
- **문서**: [세션과 데몬](design/sessions.md)

### Linux에서 한 프로세스가 창 여럿을 띄울지

- **지금**: Linux와 Windows는 창마다 프로세스다. macOS만 한 프로세스가 창 여럿을 띄운다.
- **아는 것**: macOS에서 그렇게 한 이유는 창마다 프로세스면 Dock 아이콘이 창마다 생기고 Cmd+\` 창 돌기가 되지 않아서다.
- **문서**: [macOS](design/macos.md)

### 크기와 수정 시각이 같은 두 빌드

- **지금**: 클라이언트는 디스크의 `subline-terminald`가 도는 데몬과 다른 빌드인지를 프로그램 파일의 크기와 수정 시각으로 본다. Nix 스토어의 수정 시각은 모두 같아서, 크기까지 같은 두 빌드는 다른 빌드로 알아채지 못하고 핫 리스타트하지 않는다.
- **문서**: [세션과 데몬](design/sessions.md), [설치](install.md#nixos)

## 다른 터미널 안에서 붙기

### `attach --here`의 명령 이름

- **지금**: `attach --here NAME`이다. `attach NAME`은 창을 연다.
- **아는 것**: 따로 된 이름(`here`, `tty`)이 후보다.
- **문서**: [passthrough attach](design/attach-here.md)

### `attach --here`에서 떨어지는 키

- **지금**: 없다. 바깥 터미널을 닫으면 떨어진다.
- **아는 것**: tmux의 Ctrl+B d 같은 키가 필요한지가 질문이다.
- **문서**: [passthrough attach](design/attach-here.md)

### VS Code 확장

- **지금**: 없다. VS Code의 터미널 프로필에 `attach --here`를 건다([사용 안내](guide.md#다른-터미널-안에서-붙기-vs-code-등)).
- **아는 것**: 확장이라면 `Pseudoterminal` API로 붙고 Quick Pick으로 세션을 고른다.

## 창

### 접힌 사이드바에 남길 것

- **지금**: 접힌 사이드바는 완전히 숨는다. 다른 세션의 배지는 상단바에 요약된다.
- **아는 것**: 얇은 줄에 배지만 남기는 것이 후보다.
- **문서**: [세션 목록: 사이드바](design/sidebar.md)

### stack이 넘칠 때 오래된 pane 접기

- **지금**: master stack에서 stack에 자리가 모자라면 새 pane을 더하지 않고 창의 문맥 줄에 알린다. 세션은 목록에 남는다.
- **아는 것**: 오래된 pane을 헤더 한 행으로 접는 것이 후보다.
- **문서**: [창 안의 분할](design/panes.md)

### tmux 호환에서 리더의 그림

- **지금**: `subline-terminal claude`의 리더는 그림을 그리지 않는다. shim이 tmux passthrough가 없다고 답하기 때문이다.
- **아는 것**: passthrough를 받아 주면 그림을 그릴 수 있다.
- **문서**: [tmux 호환](design/tmux.md)

### 설정 페이지와 세션 목록이 한 타입에 있는 것

- **지금**: 창을 덮는 페이지(세션, 설정, 도움말의 탭)와 사이드바의 세션 목록이 코드에서 한 타입(`Picker`)이다. 리팩터링에서 나누지 않고 남겼다.
- **문서**: [터미널 둘레](design/window.md)

## 그리기

### subline의 스크롤 물리를 함께 쓸지

- **지금**: 스크롤의 관성과 스프링은 터미널이 직접 계산한다.
- **아는 것**: subline의 `subline-motion`, `subline-gesture` 크레이트를 쓰는 것이 후보였다.
- **문서**: [그리기](design/drawing.md)

## 옛 값과 옛 형식

### 아직 받는 옛 이름을 지울지

- **지금**: 설정의 옛 이름 셋을 경고 없이 받는다.
  - `start = "pick"`은 `recent`로 읽는다.
  - `sessions.split`은 무시한다.
  - `keys.pick-session`은 `sessions`와 같은 동작이고 기본 키가 없다.
- **지금**: macOS의 앱이 핫 리스타트로 새 프로그램이 될 때 창들의 인자 목록을 JSON으로 넘긴다. JSON이 아니면 이전 빌드가 쓰던 탭·줄바꿈 형식으로 읽는다.
- **아는 것**: 핫 리스타트가 이전 버전의 데몬이 넘긴 상태를 읽는 것은 옛 형식을 읽는 것이지만 기능이다([세션과 데몬](design/sessions.md)). 여기서 묻는 것은 그 밖의 옛 이름이다.
