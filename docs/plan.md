# 계획

남은 일과 기기에서 확인할 것을 적는다. 어떻게 동작하는지는 [설계](design.md)와 [사용 안내](guide.md)에 있고, 끝난 일은 맨 아래 [한 일](#한-일)에 한 줄씩 남긴다. 주인이 정해야 하는 것은 설계의 [정할 것](design.md#정할-것)에 있다.

## 할 일

| 무엇 | 지금 |
| --- | --- |
| macOS의 상단바를 제목줄에 합치기 | 시스템 제목줄 아래에 상단바가 한 줄 더 있다 |
| Linux의 창에서 크기 바꾸기 포인터 | core가 알리는 모양(`Effect::Pointer`)을 Linux의 창이 쓰지 않는다(wp_cursor_shape_v1). macOS와 Windows는 바꾼다. 프로그램이 정하는 포인터 모양(OSC 22)은 어디에도 없다 |
| Windows의 `attach --here` | "not here on Windows yet"으로 끝난다 |
| 꺼 둔 창 테스트 7개(`tests/window.rs`의 `#[ignore]`) | 창 위를 덮던 목록에 맞춘 테스트다. probe의 `sidebar`·`side_focus`·`browse`·`ended`·`side_origin`으로 사이드바에 맞게 다시 쓴다(태블릿) |
| 비밀번호 입력 감지 | 없다 |
| ssh 너머의 `attach --here` | 되는지 확인해 사용 안내에 적는다 |
| 국기(🇰🇷)와 ZWJ 이모지(👨‍👩‍👧) | 칸마다 갈라져 그려진다 |
| 성능 재기(`tools/bench.sh`) | 없다: 큰 출력의 처리량, 키에서 화면까지의 지연 |
| 목록마다 다른 PageUp·PageDown | 세션 목록과 테마 목록은 5칸, 설정 목록은 10칸 |

리팩터링에서 남긴 것:

- 설정 페이지와 세션 목록이 한 `Picker`에 있다(`Tab`이 Sessions·Settings·Help) \[미결\].
- Windows의 링크 풀기(`windows/mod.rs`의 `opening`·`percent_decoded`)가 `opener.rs`와 겹친다.
- 세 창의 시작 코드(`linux`·`macos`·`windows`의 `mod.rs`)가 세 벌이다.
- `main.rs`의 `cfg_attr(not(target_os = "linux"), allow(dead_code))`.
- Metal이 그릴 때마다 buffer를 새로 만든다(`macos/render.rs`).
- `scene::Label.rect`가 `panes::Rect`가 아니라 튜플이다.

## 나중

- VS Code 확장(`Pseudoterminal` API, Quick Pick으로 세션 고르기) \[미결\]. 지금은 터미널 프로필에 `attach --here`를 건다.
- subline 연동: subline 셸의 세션 목록(데몬의 목록 요청을 그대로 쓴다).
- sixel·iTerm2 그림, 움직이는 그림, 그림 자르기와 `z`.
- stack이 넘칠 때 접기, tmux passthrough로 그림 살리기(설계의 `TODO(미결)`).
- Linux에서도 한 프로세스가 창 여럿을 띄울지 \[미결\].

## 아이디어

\[미결\]이고, 정하기 전에는 구현하지 않는다.

subline-terminal 안에서 다른 프로그램(브라우저 등)을 띄우고 그 속(DOM 등)을 에이전트에게 주기. 검토한 갈래:

- 터미널이 창을 품기: 터미널의 칸은 GUI 창을 담지 못한다. 그림을 칸에 그리는 방법은 화면을 보여 줄 뿐 입력과 DOM은 없다.
- 브라우저의 속: Chrome DevTools Protocol이 DOM과 페이지를 주고, Playwright와 MCP 서버들이 이미 그것을 에이전트에게 준다. 터미널이 더할 것은 어느 세션이 어느 브라우저를 띄웠는지 묶어 주는 정도다.
- 다른 프로그램의 속: 앱마다 다르다(접근성 트리 AT-SPI, 앱의 자체 API). 일반적인 방법은 없다.
- subline이 맡기: 창의 그림·입력·접근성 트리를 에이전트에게 주는 자리로는 컴포지터인 subline이 더 가깝다. subline-terminal은 세션과 그 창을 잇는 쪽이다.

## 기기에서 확인할 것

자동 테스트가 덮지 못해 손과 눈으로 봐야 하는 것. 2026-12-03 이후의 것만 둔다. 2026-12-08 맥의 probe 창에서 확인한 것은 뺐다(`window.topbar_folders`, `sessions.preview_lines`, `sessions.simple`, `language`를 바꾸면 열린 창이 따르는 것, 사이드바의 마지막 줄들·구분선·시간 badge·키 표시, 손으로 고친 내 테마 파일을 창이 따르는 것).

### 태블릿 (Linux)

| 할 일 | 기대 결과 |
| --- | --- |
| `nix develop -c cargo test`, Linux 타깃 clippy | 통과하고 경고가 없다(`a_spinner_turning_in_a_title_does_not_send_the_list_again` 포함) |
| 이전 버전(프로토콜 30)을 release로 빌드해 `OLD_BUILD=… cargo test -p subline-terminal --test window older` | 통과한다 |
| pane의 경계를 손가락으로 끌기, 두 번 탭 | 마우스보다 넓은 범위에서 잡히고, 두 번 탭하면 두 pane이 같은 크기가 된다 |
| pane의 헤더를 길게 눌러 끌기 | pane이 따라오고 놓은 자리에 붙는다 |
| pane 둘에서 한글을 조합하는 중에 다른 pane을 마우스로·손가락으로 누르기 | 조합한 글이 원래 pane에 한 번만 들어가고, 누른 pane에는 들어가지 않는다 |
| Claude Code의 agent teams(`subline-terminal claude`)로 teammate 둘 띄우기, 끝내기 | teammate가 리더 옆 pane에 열리고 리더의 키는 리더에 간다. `terminal.log`에 모르는 tmux 명령이 없다 |
| 사이드바의 세션을 길게 눌러 메뉴가 뜬 뒤 그대로 끌기, 펜으로 끌기 | 메뉴가 닫히고 세션이 따라온다. 놓으면 남는다. 끌지 않고 떼면 메뉴가 남는다 |
| 사이드바, 설정 목록, 테마·글꼴 목록, 도움말을 손가락으로 끌기 | 목록이 넘어가고 스크롤바가 따라간다 |
| 사이드바의 [+ 새 세션], [? 도움말]을 손가락으로 누르기 | 새 세션이 뜨고, 도움말이 창 전체에 뜬다 |

### macOS

| 할 일 | 기대 결과 |
| --- | --- |
| 메뉴 막대를 열어 항목을 마우스로 고르기(새 세션, 나누기, 설정, 도움말) | 항목 옆의 키가 `[keys]`의 Cmd 조합이고, 앞 창에서 그 동작이 된다 |
| 설정의 키 항목에서 Enter 뒤 Cmd+N | 새 창이 뜨지 않고 키가 적힌다. 메뉴의 키 표시가 따라 바뀐다 |
| Cmd+Q, Cmd+H, Cmd+M, 도움말 메뉴의 검색 칸 | 종료, 가리기, 최소화, 메뉴 항목을 찾아 가리킨다 |
| Cmd+Shift+/ | 시스템의 도움말 메뉴가 아니라 터미널의 도움말이 뜬다 |
| pane의 경계와 사이드바의 오른쪽 변에 마우스 올리기, 끌기 | 좌우·상하 크기 바꾸기 포인터가 되고, 벗어나면 화살표로 돌아온다 |
| ⌘D·⌘⇧D(나누기), ⌘W(pane 닫기), ⌘⇧Enter(한 pane만 보기) | 그 동작을 하고 프로그램에는 가지 않는다 |
| 창 둘을 나눈 채 Cmd+Q 뒤 다시 열기 | 두 창이 배치 그대로 열린다 |
| 사이드바의 세션을 Shift+누름, Cmd+누름, Ctrl+누름 | 구간, 하나씩, 메뉴 |
| Fn+Ctrl+Shift+↑↓ | 보고 있는 세션이 목록에서 한 칸씩 옮겨 간다 |

### Windows

| 할 일 | 기대 결과 |
| --- | --- |
| pane의 경계와 사이드바의 오른쪽 변에 마우스 올리기, 끌기 | 좌우·상하 크기 바꾸기 포인터가 되고, 벗어나면 글자 포인터(I)로 돌아온다 |
| `fastfetch --logo-type kitty-direct`나 `chafa -f kitty 그림`(Git Bash) | 그림이 칸에 맞게 보이고 스크롤하면 따라 움직인다(Direct3D의 그림 그리기는 clippy로만 검사했다) |
| PowerShell 세션을 `split`, `split-down`으로 나누고 pane마다 치기, 경계 끌기 | pane마다 PowerShell이 제 크기로 다시 그려지고, 키는 포커스된 pane에 간다 |

### 어느 기기에서나

| 할 일 | 기대 결과 |
| --- | --- |
| 설정에서 colors.cursor에 `#ff0000`, 이어서 다른 색, 고친 줄에서 Delete | `colors.theme`이 `…-custom`이 되고 다른 색은 그대로다. 다음 색은 같은 파일에 쓰이고, Delete는 바탕 테마의 색으로 되돌린다 |
| 16색 줄에서 ←→, Enter 뒤 ↑↓·←→·PageUp·PageDown, Esc | 고른 색에 `▸`, 치는 대로 창 전체가 그 색이고 Esc면 돌아온다 |
| colors.theme 목록에서 Ctrl+D, Ctrl+R, Ctrl+X 두 번 | 내 테마가 생기고, 이름이 바뀌고, 지워진다. 쓰고 있던 테마를 지우면 바탕 테마의 색이 된다 |
| 넓은 창과 좁은 창의 설정, Tab·Shift+Tab, 왼쪽 분류 누르기, 아래 키 줄 | 넓으면 왼쪽에 분류, 좁으면 한 목록. 키 줄은 고른 줄에서 되는 것만 보인다. 모양이 마음에 드는지 |
| 사이드바의 세션을 마우스로 끌어 옮기기, Esc | 끄는 동안 다른 세션이 비켜나고, 놓으면 남는다. `ls`와 다른 창도 같은 순서다. Esc면 제자리 |
| pane이 하나인 창에서 Ctrl+Shift+←, ↑↓, → | 목록에 키가 가고, 세션을 고르고, pane으로 돌아온다. 사이드바를 접으면 그 키는 프로그램에 간다 |
| 세션을 여럿 골라 오른쪽 버튼의 [고른 세션 모두 종료] | `✓`와 짙은 바탕이 보이고, 모두 끝난다 |
| Claude Code(hook을 건 것)에 프롬프트를 보내고 기다리기 | 사이드바에 일하는 동안 `› 프롬프트`, 끝나면 답변의 마지막 줄들, 권한을 물으면 그 글 |
| Claude Code에게 사용 안내의 워커 흐름(`run --beside --name w -- claude …`)을 시키기 | 워커가 옆 pane에서 돌고, 리더의 키는 리더에 간다. 워커 세션에 `TMUX`가 없다 |
| 좁은 창과 넓은 창에서 도움말 | 넓으면 두 단, 좁으면 한 단. 한글·일본어 문단이 창 폭에서 줄이 바뀐다 |

## 한 일

| 언제 | 무엇 | 적힌 곳 |
| --- | --- | --- |
| 2026-10-17 | 데몬과 세션, 창과 그리기, 입력, 세션 고르기(T1~T4) | [세션](design.md#세션), [사는 자리](design.md#사는-자리) |
| 2026-10-17 | 스크롤과 관성, 선택, 핀치, 스크롤바(T5), 긴 줄 펴기 | [그리기](design.md#그리기) |
| 2026-10-17 | 데몬 핫 리스타트 | [사는 자리](design.md#사는-자리) |
| 2026-10-17 | 단위·데몬·창 테스트와 하네스(T6) | [AGENTS.md](../AGENTS.md) |
| 2026-10-17 | 설정 파일과 스키마, `[keys]`(T7) | [설정](guide.md#설정) |
| 2026-10-17 | kitty 키보드, 색 질의, OSC 52, 알림(T8), 마우스와 링크(T9), 찾기와 OSC 133·7(T10), 상자 글자·분수 배율·바뀐 줄만 보내기(T11) | [데몬과 터미널 사이](design.md#데몬과-터미널-사이), [그리기](design.md#그리기) |
| 2026-10-18 | 세션의 환경, 다국어, 색 테마, 설정 페이지, 내장 프롬프트, `run`과 `start` | [세션](design.md#세션), [설정](guide.md#설정), [셸 연동](guide.md#셸-연동-bash) |
| 2026-10-18~ | macOS(AppKit, Metal, 입력기, 번들과 서명, 스크립트 열기) | [macOS](design.md#macos-2026-10-18) |
| 2026-10-20 | 세션 매니저를 사이드바로, 목록 구독(프로토콜 14) | [세션 매니저](design.md#세션-매니저-사이드바-2026-10-20) |
| 2026-10-20 | passthrough attach(`attach --here`, 프로토콜 18) | [데몬과 터미널 사이](design.md#데몬과-터미널-사이), [다른 터미널 안에서 붙기](guide.md#다른-터미널-안에서-붙기-vs-code-등) |
| 2026-10-23 | 상단바, 문맥 줄, command palette, 명령 기록(프로토콜 16·17) | [창의 배치](design.md#창의-배치-2026-10-23) |
| 2026-10-25 | Windows(ConPTY, Win32·D3D11, IMM32, 터치, zip과 setup.exe), `shell`·`open.*` 설정 | [Windows](design.md#windows-2026-10-25) |
| 2026-10-31 | `capture`·`history`·`exec`(프로토콜 19) | [세션을 다른 프로그램과 같이 쓰기](guide.md#세션을-다른-프로그램과-같이-쓰기) |
| 2026-11-06 | UI 다듬기, 리팩터링(`crates/testkit`) | [창의 배치](design.md#창의-배치-2026-10-23) |
| 2026-11-07 | 세션의 상태, `peers`, `hook claude`(프로토콜 20·21) | [세션의 상태와 같은 트리의 다른 세션](guide.md#세션의-상태와-같은-트리의-다른-세션) |
| 2026-11-17 | 프로그램이 묻는 것(프로토콜 22), kitty 그림(23·24), 글꼴 고르기, 색 테마 29개, 화면마다의 키와 `end-session` | [데몬과 터미널 사이](design.md#데몬과-터미널-사이), [그림](design.md#그림-2026-10-23) |
| 2026-11-27 | 트랙패드의 핀치는 배율만 | [macOS](design.md#macos-2026-10-18) |
| 2026-11-28 | 조사에서 고른 열두 기능 R1~R12(프로토콜 25), cmux 조사에서 찾은 결함(2026-11-30) | [조사에서 고른 기능](design.md#조사에서-고른-기능-2026-11-28), [조사](research/README.md) |
| 2026-12-03 | 창 안의 분할 P1~P9, `run --beside`, tmux 호환(프로토콜 26~29) | [창 안의 분할](design.md#창-안의-분할-2026-12-03) |
| 2026-12-07 | 사이드바의 단추와 도움말, macOS의 메뉴 막대, `window.topbar_folders` | [세션 매니저](design.md#세션-매니저-사이드바-2026-10-20), [macOS](design.md#macos-2026-10-18) |
| 2026-12-08 | 사이드바의 마지막 줄들(프로토콜 30), 세션 순서 바꾸기와 여럿 고르기(31) | [세션 매니저](design.md#세션-매니저-사이드바-2026-10-20) |
| 2026-12-08 | 설정의 색은 내 테마에, 설정 목록의 휠·스크롤바·분류 | [설정](guide.md#설정) |
| 2026-12-08 | macOS(Metal)와 Windows(Direct3D)의 창도 그림을 그린다 | [그림](design.md#그림-2026-10-23) |
