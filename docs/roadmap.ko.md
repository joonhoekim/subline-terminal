# 로드맵

[← 설계](design.ko.md) · [English](roadmap.md)

아직 하지 않은 일과 아이디어를 모은다. 정하지 않은 선택은 [미결 질문](open-questions.ko.md)에 있고, 하지 않기로 한 것은 [설계](design.ko.md#하지-않는-것)와 주제마다의 문서에 있다. 아직 하기로 정하지 않은 제안은 [제안](proposals.ko.md)에 있다.

## 할 일

| 무엇 | 지금 |
| --- | --- |
| 프로그램이 정하는 포인터 모양(OSC 22) | 창은 core가 알리는 모양(`Effect::Pointer`)만 바꾼다. 프로그램이 보낸 모양은 받지 않는다([프로그램이 기대하는 것과 묻는 것](design/programs.ko.md)) |
| Windows의 `attach --here` | "not here on Windows yet"으로 끝난다([passthrough attach](design/attach-here.ko.md)) |
| Windows의 setup이 돌고 있는 데몬을 다루는 것의 테스트 | `tools/windows-setup-test.ps1`은 같은 빌드의 데몬 위의 업데이트만 본다. 세션을 넘기지 못하는 데몬과 새 데몬으로 바뀌지 못한 데몬은 보지 않는다([Windows](design/windows.ko.md#배포)) |
| 테스트가 없는 두 가지 | 설정 페이지의 파일 경로 단추가 편집기를 여는 것, 설정 파일을 다시 읽을 때 `language`가 반영되는 것 |
| ssh 너머의 `attach --here` | 되는지 확인해 [사용 안내](guide.ko.md)에 적는다 |
| bash 입력 행의 국기(🇰🇷) | 출력에서는 한 글리프로 그리는데([그리기](design/drawing.ko.md)), 프롬프트에서 치는 중인 행에서는 글자 둘(KR)로 보인다. 그 행의 칸이 어떻게 놓이는지 봐야 한다 |
| 선택 모드의 Shift+방향키 | `select-mode`에서 Shift+방향키는 방향키와 같이 커서만 옮긴다. 선택이 없으면 글자 단위 선택을 시작하고, 있으면 넓힌다([키보드로 글 고르기](design/input.ko.md#키보드로-글-고르기)) |
| 스크롤백을 TUI 에디터로 열기 | `open-scrollback`과 `open-output`은 파일을 `open.file`의 프로그램(대개 GUI 앱)으로 연다([터미널 둘레](design/window.ko.md)). 사용자의 에디터(nvim 등)를 pane을 덮는 세션으로 띄워 그 파일을 보던 행에서 연다. 에디터를 미리 띄워 두지는 않는다: 띄워 둔 에디터에 파일을 넘기는 방법이 에디터마다 달라(nvim의 `--listen` 등) 특정 프로그램에 의존하게 된다. 시작이 느리면 먼저 측정한다 |
| 키에서 화면까지의 지연 측정 | 측정하는 도구가 없다. `tools/bench.sh`는 큰 출력의 처리량만 측정한다([테스트](testing.ko.md#처리량)) |

## 화면 디자인 실험

오래 써도 편하고, 매일 열어 보고 싶은 터미널을 목표로 한다. 지금 화면을 비교 기준으로 두고, 색뿐 아니라 글꼴과 여백, 세션과 pane의 상태를 보여 주는 방식까지 바꿔 본다.

같은 세션과 출력을 실제 렌더러로 그려 여러 시안을 나란히 비교할 수 있는 환경(Design Lab)부터 마련한다. 예를 들어 같은 세션 목록을 픽셀 글꼴과 작은 표시등으로 워크스테이션처럼 꾸며 보거나, 세션 이름에 세리프 글꼴을 써서 책의 목차처럼 구성해 본다.

시안에 필요한 만큼 그리기와 배치 구조를 바꾼다. 실제로 써 보고 얻은 피드백과 새로 표현할 수 있게 된 것에서 다음 실험을 고른다. 여러 시안에서 공통으로 필요한 것이 보일 때 묶는다.

## 나중

- subline 연동: subline 셸에 세션 목록을 둔다. 데몬의 목록 요청을 그대로 쓴다.
- 그림: sixel과 iTerm2의 그림 프로토콜, 움직이는 그림, 그림 자르기와 `z`([그림](design/pictures.ko.md)).
- Orca 연동([Orca와 함께 쓰기](design/orca.ko.md)):
  - Orca 플러그인. 이 레포가 아니라 따로 된 레포에 둔다. Orca 사이드바에 워크스페이스의 세션(`ls --json`의 `tree`가 그 worktree인 것)을 보이고, 누르면 `orca terminal create --command "subline-terminal attach --here NAME"`으로 연다. 플러그인이 워크스페이스를 지우는 이벤트를 받으면 archive script 대신 거기서 세션을 끝낸다.
- 여러 기계의 데몬을 한 사이드바에: `remote`는 창 하나가 기계 하나에 붙는다. 한 창의 사이드바가 여러 데몬의 세션을 함께 보인다. 지금의 방법은 [다른 기계의 세션](design/remote.ko.md)에, 먼저 정할 것은 [미결 질문](open-questions.ko.md#다른-기계의-데몬에-붙기)에 있다.
- 쓸 곳이 생기면 할 것: 이벤트의 `seq`, 데몬의 incarnation id, 소켓의 상대 확인, `next-waiting`의 "지금은 말고".

## 아이디어

정하지 않았고, 정하기 전에는 구현하지 않는다.

다른 에이전트가 권한 요청에 대신 답한 세션을 곧 busy로 보이기. 답한 뒤에도 그 도구가 끝날 때까지 `waiting`으로 남는다. [Claude Code hook](design/status.ko.md#claude-code-hook)이 도구가 끝난 뒤에야 busy를 알리기 때문이다.

휴대폰에서 다른 기계의 세션 보기. 앱이 프로토콜 버전에 묶이지 않도록, 버전 사이에 약속이 있는 JSON(`ls --json`, `events`)으로 세션과 상태를 받고 `attach --here`의 바이트로 화면을 받는다. 입력을 기다리는 세션을 알림으로 받고 거기서 답한다. 지금 되는 것과 붙는 길은 [다른 기계의 세션](design/remote.ko.md)에 있다.

subline-terminal 안에서 다른 프로그램(브라우저 등)을 띄우고 그 속(DOM 등)을 에이전트에게 주기. 검토한 갈래:

- 터미널이 창을 품기: 터미널의 칸은 GUI 창을 담지 못한다. 그림을 칸에 그리는 방법은 화면을 보여 줄 뿐 입력과 DOM은 없다.
- 브라우저의 속: Chrome DevTools Protocol이 DOM과 페이지를 주고, Playwright와 MCP 서버들이 이미 그것을 에이전트에게 준다. 터미널이 더할 것은 어느 세션이 어느 브라우저를 띄웠는지 묶어 주는 정도다.
- 다른 프로그램의 속: 앱마다 다르다(접근성 트리 AT-SPI, 앱의 자체 API). 일반적인 방법은 없다.
- subline이 맡기: 창의 그림·입력·접근성 트리를 에이전트에게 주는 자리로는 컴포지터인 subline이 더 가깝다. subline-terminal은 세션과 그 창을 잇는 쪽이다.

Claude Code의 agent teams가 leader와 teammate 사이에 주고받는 것을 [세션 사이의 메시지](design/flow.ko.md)로 보이기. agent teams는 tmux가 아니라 Claude Code의 제 파일로 주고받으므로 터미널에는 보이지 않는다. 그 파일의 형식은 Claude Code의 것이고 버전에 따라 바뀔 수 있다.
