# 로드맵

[← 설계](design.ko.md) · [English](roadmap.md)

아직 하지 않은 일과 아이디어를 모은다. 정하지 않은 선택은 [미결 질문](open-questions.ko.md)에 있고, 하지 않기로 한 것은 [설계](design.ko.md#하지-않는-것)와 주제마다의 문서에 있다.

## 할 일

| 무엇 | 지금 |
| --- | --- |
| 프로그램이 정하는 포인터 모양(OSC 22) | 창은 core가 알리는 모양(`Effect::Pointer`)만 바꾼다. 프로그램이 보낸 모양은 받지 않는다([프로그램이 기대하는 것과 묻는 것](design/programs.ko.md)) |
| Windows의 `attach --here` | "not here on Windows yet"으로 끝난다([passthrough attach](design/attach-here.ko.md)) |
| Windows의 setup이 돌고 있는 데몬을 다루는 것의 테스트 | `tools/windows-setup-test.ps1`은 같은 빌드의 데몬 위의 업데이트만 본다. 세션을 넘기지 못하는 데몬과 새 데몬으로 바뀌지 못한 데몬은 보지 않는다([Windows](design/windows.ko.md#배포)) |
| 테스트가 없는 두 가지 | 설정 페이지의 파일 경로 단추가 편집기를 여는 것, 설정 파일을 다시 읽을 때 `language`가 반영되는 것 |
| ssh 너머의 `attach --here` | 되는지 확인해 [사용 안내](guide.ko.md)에 적는다 |
| bash 입력 행의 국기(🇰🇷) | 출력에서는 한 글리프로 그리는데([그리기](design/drawing.ko.md)), 프롬프트에서 치는 중인 행에서는 글자 둘(KR)로 보인다. 그 행의 칸이 어떻게 놓이는지 봐야 한다 |
| 키에서 화면까지의 지연 측정 | 측정하는 도구가 없다. `tools/bench.sh`는 큰 출력의 처리량만 측정한다([테스트](testing.ko.md#처리량)) |

## 나중

- subline 연동: subline 셸에 세션 목록을 둔다. 데몬의 목록 요청을 그대로 쓴다.
- 그림: sixel과 iTerm2의 그림 프로토콜, 움직이는 그림, 그림 자르기와 `z`([그림](design/pictures.ko.md)).
- Orca 연동([Orca와 함께 쓰기](design/orca.ko.md)):
  - Orca 플러그인. 이 레포가 아니라 따로 된 레포에 둔다. Orca 사이드바에 워크스페이스의 세션(`ls --json`의 `tree`가 그 worktree인 것)을 보이고, 누르면 `orca terminal create --command "subline-terminal attach --here NAME"`으로 연다. 플러그인이 워크스페이스를 지우는 이벤트를 받으면 archive script 대신 거기서 세션을 끝낸다.
  - 세션 밖에서 부모 두기(`run -d --parent NAME`, `new -d --parent NAME`): 이름으로 묶은 세션이 사이드바에서 흩어져 불편하면. `Act::SetParent`가 있어 프로토콜을 바꾸지 않는다.
  - 세션 밖에서 옆에 띄우기(`run --beside --of NAME`, `attach --beside --of NAME`): Orca 에이전트가 사용자가 보는 세션 옆에 띄운다. `Act::ShowBeside { of }`가 있다.
  - 트리의 세션 정리(`kill --tree PATH` 또는 `ls --tree PATH`): archive script가 `ls --json`을 `jq`로 거르지 않게 한다.
- 쓸 곳이 생기면 할 것: 이벤트의 `seq`, 데몬의 incarnation id, 소켓의 상대 확인, `next-waiting`의 "지금은 말고".

## 아이디어

정하지 않았고, 정하기 전에는 구현하지 않는다.

subline-terminal 안에서 다른 프로그램(브라우저 등)을 띄우고 그 속(DOM 등)을 에이전트에게 주기. 검토한 갈래:

- 터미널이 창을 품기: 터미널의 칸은 GUI 창을 담지 못한다. 그림을 칸에 그리는 방법은 화면을 보여 줄 뿐 입력과 DOM은 없다.
- 브라우저의 속: Chrome DevTools Protocol이 DOM과 페이지를 주고, Playwright와 MCP 서버들이 이미 그것을 에이전트에게 준다. 터미널이 더할 것은 어느 세션이 어느 브라우저를 띄웠는지 묶어 주는 정도다.
- 다른 프로그램의 속: 앱마다 다르다(접근성 트리 AT-SPI, 앱의 자체 API). 일반적인 방법은 없다.
- subline이 맡기: 창의 그림·입력·접근성 트리를 에이전트에게 주는 자리로는 컴포지터인 subline이 더 가깝다. subline-terminal은 세션과 그 창을 잇는 쪽이다.

Claude Code의 agent teams가 leader와 teammate 사이에 주고받는 것을 [세션 사이의 메시지](design/flow.ko.md)로 보이기. agent teams는 tmux가 아니라 Claude Code의 제 파일로 주고받으므로 터미널에는 보이지 않는다. 그 파일의 형식은 Claude Code의 것이고 버전에 따라 바뀔 수 있다.
