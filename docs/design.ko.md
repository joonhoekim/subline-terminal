# subline-terminal 설계

[English](design.md)

subline-terminal은 세션이 창보다 오래 사는 터미널이다. 데몬 `subline-terminald`가 세션을 소유하고, 터미널 `subline-terminal`이 창을 띄워 세션을 그린다. 창을 닫거나 데스크톱 세션이 다시 시작돼도 세션은 데몬에서 계속 돈다. Linux(Wayland), macOS, Windows에서 돈다.

tmux에서 필요했던 것은 `new -s`, `ls`, `attach -t` 셋이다: 세션이 창과 따로 살고, 목록에서 골라 다시 붙는 것. 이 셋을 GUI로 만든 것이 중심이다. 주된 쓰임은 오래 도는 프로그램(Claude Code 같은 에이전트)을 창과 상관없이 살려 두는 것이다.

설계 문서에 적힌 것이 지금의 동작이다. 숫자는 시작값이고, 설정으로 바꿀 수 있는 것은 `subline-terminal config schema`가 설명, 종류, 기본값을 보인다. 아직 정하지 않은 것은 [미결 질문](open-questions.ko.md)에, 아직 하지 않은 일은 [로드맵](roadmap.ko.md)에 있다. 쓰는 법은 [사용 안내](guide.ko.md)에 있다.

## 층

| 층 | 맡는 일 |
| --- | --- |
| 데몬 `subline-terminald` | 세션을 소유한다: PTY의 master, 해석한 화면과 스크롤백, 이름과 상태. 창이 없어도 출력을 계속 읽고 해석한다 |
| 터미널 `subline-terminal` | 창마다 왼쪽에 세션 목록(사이드바), 오른쪽에 붙은 세션들(pane마다 하나). 데몬이 넘긴 상태를 그리고 입력을 보낸다. 새 세션, 다른 세션으로 바꾸기, 끝내기를 창에서 한다 |
| 창 관리자 | 창을 놓는다. 터미널의 내용은 모른다 |

## 원칙

결정이 충돌할 때 판단 기준이 된다.

1. **세션은 창과 따로 산다.** 창을 닫는 것은 세션에서 떨어지는 것이고, 끝내기는 따로 한다. 세션은 로그아웃 뒤에도 살고, 데몬을 새 버전으로 바꿔도 이어진다([세션과 데몬](design/sessions.ko.md)). 재부팅하면 프로그램이 끝나고, 저절로 다시 시작되는 것은 없다.
2. **바이트가 아니라 해석한 상태를 넘긴다.** 데몬이 PTY의 출력을 해석하고, 터미널은 보이는 칸만 받아 그린다. 그래서 다시 붙는 데 비용이 없고, 창이 없는 동안에도 데몬이 세션의 화면·제목·상태를 안다([데몬과 터미널 사이](design/protocol.ko.md)).
3. **창을 놓는 일은 창 관리자의 일이다.** 창 여럿을 나란히 놓는 일(배치, 크기, 포커스)은 플랫폼의 창 관리자가 한다. 창 안의 [pane](design/panes.ko.md)은 타일링 창 관리자 없이 쓰는 사용자를 위한 것이고, 창 관리자가 있는 플랫폼에서도 같은 기능과 같은 키다.
4. **터미널의 칸이 먼저다.** 늘 보이는 것은 한 줄도 비싸다. 오래 펴 두는 패널은 세션의 크기를 바꾸고, 잠깐 보는 패널은 크기를 그대로 둔 채 덮는다. 키를 오래 가지는 자리는 터미널과 사이드바 둘뿐이다([터미널 둘레](design/window.ko.md)).
5. **프로그램의 키는 프로그램에 간다.** prefix 키가 없다. 터미널의 동작은 Ctrl+Shift(macOS는 관례가 있는 것에 Cmd도)에 두고, 기본 키에 Alt를 쓰지 않는다([키](design/keys.ko.md)).
6. **특정 프로그램에 의존하지 않는다.** 세션의 상태는 어느 프로그램이나 부를 수 있는 명령과 escape sequence로 알린다. 에이전트마다의 것은 그 hook을 범용 명령으로 옮기는 변환기뿐이다([세션의 상태](design/status.ko.md)).
7. **창에 의존하지 않는 core 하나.** 입력을 받아 상태를 바꾸고 창이 할 일을 돌려주는 core가 하나이고(크레이트 `crates/core`), 플랫폼마다의 창은 그것을 그리고 입력을 넘긴다([플랫폼마다의 창](#플랫폼마다의-창)).
8. **Linux가 주 플랫폼이다.** macOS와 Windows를 지원하느라 Linux의 동작을 바꾸지 않는다. 다른 플랫폼은 같은 모양을 지키되, 비싼 것은 두지 않는다([macOS](design/macos.ko.md), [Windows](design/windows.ko.md)).
9. **subline에 의존하지 않는다.** [subline](https://github.com/joonhoekim/subline)이 떠 있어야 도는 코드는 두지 않는다.

## 플랫폼마다의 창

- core는 따로 된 크레이트(`crates/core`)이고 창 시스템과 OS의 크레이트에 의존하지 않는다. 입력을 받아 상태를 바꾸고, 창이 할 일을 `Effect`로 돌려준다: 다시 그리기, 제목, 클립보드와 primary selection, 붙여넣기 요청, 링크와 파일 열기, 알림, 입력기 커서, 창 옮기기와 닫기, 창의 틀이 쓸 색, 상단바가 있는지, 새 창, 새로 설치된 프로그램으로 바뀌기, 데몬 연결의 알림 읽기, 포인터 모양, 타이머 따위다.
- 창은 키와 포인터 이벤트마다 그때 눌린 modifier를 함께 넘긴다.
- 창이 가진 시각은 창이 넣는다: 저절로 움직이는 것(관성 스크롤 따위)을 옮기는 시각과 손가락·트랙패드 이벤트의 시각이다.
- 데몬과의 연결은 core가 연다. 창은 연결을 여는 것(`Connector`) 하나를 넘기고, 연결에서 오는 알림을 읽어 core에 넘긴다.
- 플랫폼의 창들이 똑같이 하는 일(알림을 읽는 스레드, 프로그램 띄우기, [probe](testing.ko.md#probe) 서버, 창의 기본 크기)도 core에 있다.
- 그릴 것은 core가 프레임의 정점으로 만든다. 창은 글자 아틀라스(`Texture` trait)에 올리고 그리기만 한다([그리기](design/drawing.ko.md)).
- 창 백엔드와 화면에 trait를 두지 않고, 범용 목록 위젯도 두지 않는다.
- Linux의 창은 smithay-client-toolkit으로 Wayland를 직접 쓴다. winit으로 합치면 Wayland 이벤트의 시각, 핀치, primary selection, text-input-v3를 잃는다.
- macOS와 Windows의 창도 winit을 쓰지 않는다. 입력기를 직접 다뤄야 하기 때문이다([macOS](design/macos.ko.md), [Windows](design/windows.ko.md)).

| 무엇 | 쓰는 것 |
| --- | --- |
| 창과 입력 | Linux: smithay-client-toolkit, 입력기는 text-input-v3. macOS: AppKit(objc2). Windows: Win32, 입력기는 IMM32 |
| 그리기 | Linux: GLES(glow + EGL). macOS: Metal. Windows: Direct3D 11 |
| 글꼴 | cosmic-text(모양 잡기, 대체 글꼴, swash 래스터), 글자 아틀라스 |
| 해석 | `alacritty_terminal` |
| 직렬화 | postcard, 길이를 앞에 붙인 프레임 |

함께 든 소프트웨어와 참고한 프로젝트는 [NOTICE.md](../NOTICE.md)에 있다.

## 하지 않는 것

- 터미널 안의 탭. 세션은 사이드바에서 바꾼다.
- zsh·fish 셸 연동([셸 연동](design/shell-integration.ko.md)).
- 재부팅 뒤 시키지 않은 프로그램을 다시 시작하기. 세션을 다시 여는 것은 사용자가 고른다.
- git worktree 묶기, 사이드바의 포트와 PR 표시. 프로젝트와 worktree는 [slc 워크벤치](guide.ko.md)가 보인다.

주제마다 두지 않는 것은 그 문서에 있다.

## 설계 문서

**세션과 데몬**

- [세션과 데몬](design/sessions.ko.md): 세션의 이름과 상태, 여는 명령, 명령의 옵션, 데몬이 사는 자리, 핫 리스타트
- [데몬과 터미널 사이](design/protocol.ko.md): 해석한 상태를 넘기는 통로, 버전, 화면 보내기, 붙지 않고 읽기
- [passthrough attach](design/attach-here.ko.md): 다른 터미널 안에서 붙기(`attach --here`)
- [공유 자원의 잠금](design/locks.ko.md): `lock`과 `locks`, 쥔 쪽과 기다리는 쪽, 잠금이 놓이는 때, 핫 리스타트를 지나며
- [에이전트의 권한 요청에 밖에서 답하기](design/permissions.ko.md): `permissions`와 `answer`, 요청을 맡기는 에이전트, 요청이 닫힐 때, 누가 답할 수 있나

**창**

- [세션 목록: 사이드바](design/sidebar.ko.md): 목록의 모양, 미리보기, 마지막 줄들, 순서 바꾸기, 여럿 고르기
- [터미널 둘레](design/window.ko.md): 상단바, 문맥 줄, 명령 기록, 설정과 도움말 페이지, command palette
- [창 안의 분할](design/panes.ko.md): pane, 배치 방식, docking, 창과 데몬의 연결
- [프로그램이 옆에 띄우기](design/beside.ko.md): 세션 안의 프로그램이 제 옆 pane에 세션을 띄우기, 창의 배치 읽기
- [tmux 호환](design/tmux.ko.md): Claude Code의 agent teams를 pane에(`subline-terminal claude`)
- [세션 사이의 메시지](design/flow.ko.md): 한 pane의 세션이 다른 pane의 세션에 치거나 거기서 읽은 것을 경계를 따라 움직이는 표시로 보이기

**입력**

- [키](design/keys.ko.md): 기본 키를 고르는 규칙, 화면마다의 키, 키의 분류
- [입력](design/input.ko.md): 누름을 받는 순서, 마우스 보고, 손가락, 트랙패드, 붙여넣기 보호, 링크와 파일 경로, hints, 키보드로 글 고르기

**그리기**

- [그리기](design/drawing.ko.md): 픽셀 스크롤과 관성, 핀치 확대, 스크롤바, 줄 펴기, 글꼴, 색 테마와 OS의 밝기 모드, 프레임
- [그림](design/pictures.ko.md): Kitty 그래픽, Sixel, iTerm2 인라인 파일

**프로그램과 주고받기**

- [프로그램이 기대하는 것과 묻는 것](design/programs.ko.md): kitty 키보드, 색, 클립보드, 알림, 질의, 진행률
- [셸 연동](design/shell-integration.ko.md): 프롬프트 표시, 명령의 결과, 내장 프롬프트, 끝난 명령 알림, 원격 셸
- [세션의 상태](design/status.ko.md): 알린 상태와 짐작한 상태, OSC 7501, `status`·`peers`·`wait`·`say`, Claude Code·Codex·Gemini CLI·OpenCode의 hook
- [에이전트에게 제공하는 것](design/agents.ko.md): 에이전트에게 명령을 가르치는 skill, 설치하는 방법, 한 에이전트만을 위한 것
- [Orca와 함께 쓰기](design/orca.ko.md): Orca와의 역할 분담, Orca 에이전트가 띄우는 세션, Orca를 보는 방법, 하네스와 오케스트레이션, 제안과 열린 질문
- [휴대폰 브라우저의 페이지](design/web.ko.md): `serve`의 페이지, 세션에 닿는 방법, 기기 들이기와 권한, 요청의 검사와 한도, 위협 모델
- [다른 기계의 세션](design/remote.ko.md): 지금 되는 것, `remote`가 ssh로 다른 기계의 데몬에 붙는 길(중계와 `proxy`), 원격 모드의 클라이언트가 하지 않는 것

**플랫폼**

- [macOS](design/macos.ko.md): AppKit의 창과 입력기, Cmd 키, 한 프로세스의 창 여럿, 데몬이 사는 자리, 서명, 스크립트 열기, 알림
- [Windows](design/windows.ko.md): Win32의 창과 입력기, ConPTY, 핫 리스타트가 없는 것, 셸, 터치와 터치패드, 배포, 두지 않는 것

**그 밖**

- [미결 질문](open-questions.ko.md): 아직 정하지 않은 것
- [로드맵](roadmap.ko.md): 아직 하지 않은 일과 아이디어
- [코드 구조](architecture.ko.md): 크레이트와 의존 방향, 데몬과 창의 모델, 어디서 읽기 시작하는지
- [테스트](testing.ko.md): 무엇을 바꾸면 무엇을 돌리는지, 도구의 사용법
- [릴리스](releasing.ko.md): 버전을 매기는 규칙, 릴리스를 만드는 순서, 릴리스 workflow
- [설치](install.ko.md), [사용 안내](guide.ko.md), [프롬프트 테마](prompt-themes.ko.md)
