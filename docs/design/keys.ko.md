# 키

[← 설계](../design.ko.md) · [English](keys.md)

터미널이 스스로 쓰는 키는 [하드코딩한 키](#하드코딩한-키)를 빼고 모두 `[keys]`에 이름이 있고, 사용자가 바꾸거나 끌 수 있다. 여기에는 기본 키를 고르는 규칙, 화면마다의 키, 키의 분류, 이름 없이 하드코딩한 키, 키를 누가 받는지, 다른 화면이 키를 가진 동안 터미널의 키가 어떻게 도는지를 적는다.

키마다의 기본값은 그 기능의 문서에 있다: 세션은 [사이드바](sidebar.ko.md), 분할은 [pane](panes.ko.md), macOS의 ⌘ 키는 [macOS](macos.ko.md), 그 밖은 [터미널 둘레](window.ko.md)와 [입력](input.ko.md). 모든 키의 목록과 바꾸기는 설정 페이지의 키 항목이 맡는다([사용 안내](../guide.ko.md)).

## 기본 키를 고르는 규칙

- 기본 키에 Alt(macOS의 Option)는 쓰지 않는다. rift-grid 같은 창 관리자가 모든 키를 Alt에 두기 때문이다. 그래서 `toggle-wrap`은 Ctrl+Shift+G이고, 단어 이동·지우기(`word-back`·`word-forward`·`delete-word-forward`)에는 macOS에서도 기본 키가 없다.
- 테스트가 모든 기본 키에 Alt가 없는지 본다.
- Linux와 Windows는 Ctrl+Shift 바탕이다.
- macOS는 그 키들에 iTerm2·Ghostty의 관례인 ⌘ 키를 더한다. Linux·Windows에 기본 키가 없는 것에도 더한다(`split-right`의 Cmd+D 따위).
- 같은 조합이 화면마다 다른 일을 해도 된다(Ctrl+X: 목록에서는 끝내기, 설정에서는 키 끄기).

## 기본 키와 그 이유

- `session-1`\~`session-9`는 Ctrl+1\~9다. Alt+숫자는 셸과 TUI가 쓴다. macOS는 Cmd+1\~9도 건다.
- `next-session`·`previous-session`은 Ctrl+Tab·Ctrl+Shift+Tab이다. Ctrl+PageDown·PageUp은 걸지 않는다: neovim 따위가 탭을 바꾸는 키다. 설정 페이지에서 세션 목록으로 나가는 `settings-sessions`에는 Ctrl+PageUp·PageDown이 Ctrl+Tab과 함께 걸려 있다.
- `clear-history`는 Ctrl+Shift+K다. macOS의 Cmd+K와 같은 글자이고, macOS는 Cmd+K도 건다.
- `history-copy`는 Ctrl+C이고, macOS는 Cmd+C도 건다.
- `end-session`은 Ctrl+Shift+Q다([세션 끝내기](#세션-끝내기)).

## 화면마다의 키

터미널의 화면(세션 목록, 설정, 명령 기록, 찾기, pane 크기 바꾸기)이 키를 가진 동안에만 도는 키도 `[keys]`에 이름이 있다.

| 화면 | 이름 | 기본 키 | 하는 일 |
| --- | --- | --- | --- |
| 세션 목록 | `list-new` | Ctrl+N | 찾는 말을 이름으로 새 세션을 만든다 |
| | `list-rename` | Ctrl+R | 고른 세션의 이름을 바꾼다 |
| | `list-end` | Ctrl+X, Delete | 고른 세션을 끝낸다(두 번 누른다). 표시한 세션이 있으면 그것들을 끝낸다 |
| | `list-end-others` | Ctrl+D | 이 창이 보이는 세션 말고 모두 끝낸다(두 번 누른다) |
| | `list-open-window` | Shift+Enter | 고른 세션을 새 창에 보인다. 표시한 세션이 있으면 그것들을 새 창 하나에 보인다 |
| | `list-open-beside` | Ctrl+Enter | 고른 세션을 이 창의 새 pane에 보인다 |
| 설정 | `settings-default` | Delete | 기본값으로 되돌린다. 색 테마 목록에서는 사용자가 만든 테마를 지운다(두 번 누른다) |
| | `settings-off` | Ctrl+X | 고른 키를 끈다. 색 테마 목록에서는 사용자가 만든 테마를 지운다(두 번 누른다) |
| | `settings-preview` | Ctrl+P | 색 테마 목록에서 창이 고른 테마를 따라 바뀔지 |
| | `settings-all-fonts` | Ctrl+A | 글꼴 목록에서 모든 글꼴과 고정폭 글꼴 사이를 오간다 |
| | `settings-sessions` | Ctrl+Tab, Ctrl+PageUp, Ctrl+PageDown | 설정이나 도움말 페이지를 나가 세션 목록으로 간다 |
| | `settings-theme-copy` | Ctrl+D | 고른 테마에서 사용자의 테마를 만든다 |
| | `settings-theme-rename` | Ctrl+R | 사용자가 만든 테마의 이름을 바꾼다 |
| | `settings-conflicts` | Ctrl+K | 같은 키를 쓰는 동작만 추려 보이고, 다시 누르면 모두 보인다 |
| | `settings-color-up`·`-down`, `settings-color-less`·`-more` | ↑↓, ←→ | [색 고르기](drawing.ko.md#색-고르기)에서 막대를 고르고 값을 옮긴다(Shift와 함께면 큰 걸음) |
| 명령 기록 | `history-copy` | Ctrl+C(macOS는 Cmd+C도) | 고른 명령의 출력을 복사한다 |
| | `history-copy-command` | Ctrl+Y | 명령의 글만 복사한다 |
| | `history-copy-both` | Ctrl+B | `$ 명령`과 출력을 함께 복사한다 |
| | `history-insert` | Ctrl+Enter | 명령을 프롬프트에 넣는다(실행하지 않는다) |
| 찾기 | `find-older` | Enter | 앞의(더 오래된) 찾은 곳으로 간다 |
| | `find-newer` | Shift+Enter | 뒤의(더 새) 찾은 곳으로 간다 |
| | `find-regex` | Ctrl+R | 찾는 말을 정규식으로 읽거나 글자 그대로 읽는다 |
| | `find-case` | Ctrl+S | 대소문자를 늘 가리거나, 찾는 말에 대문자가 있을 때만 가린다 |
| pane 크기 바꾸기 | `resize-left`·`-right`·`-up`·`-down`, `resize-move-…`, `resize-promote`, `resize-equalize` | ←→↑↓, Ctrl+←→↑↓, M, S·= | [키로 크기와 위치 바꾸기](panes.ko.md#키로-크기와-위치-바꾸기) |

- 화면의 안내(목록의 키 줄, 설정의 단추, 찾기·명령 기록·pane 크기 바꾸기의 줄)는 지금 걸린 키를 보이고, 꺼 둔 키는 빼고 보인다.
- 화면의 안내 문구는 낱말만 번역에 두고 키는 keymap에서 가져와 잇는다.
- 명령 기록의 키가 하는 일은 [터미널 둘레](window.ko.md)에 있다.

## 키의 분류

도움말 페이지와 설정 페이지의 키 묶음은 키를 같은 분류로 나누어 보인다([터미널 둘레](window.ko.md#설정과-도움말-페이지)).

| 분류 | 키 |
| --- | --- |
| 세션 | `new-session`, `new-session-in`, `sessions`, `next-session`, `previous-session`, `session-1`\~`session-9`, `last-session`, `next-waiting`, `rename-session`, `mute-session`, `end-session`, `move-session-up`, `move-session-down`, `sidebar` |
| 세션 목록 | 세션 목록의 키(`list-…`) |
| pane | `split`, `split-right`, `split-left`, `split-down`, `split-up`, `focus-…`, `next-pane`, `previous-pane`, `promote-pane`, `move-pane-…`, `resize-panes`와 그 안의 키(`resize-…`), `equalize-panes`, `retile-panes`, `arrange-panes`, `transpose-panes`, `zoom-pane`, `close-pane`, `pane-to-window` |
| 화면과 스크롤 | `scroll-…`, `toggle-wrap`, `clear-history`, `find`과 찾기의 키(`find-older`, `find-newer`, `find-regex`, `find-case`), `new-output`, `reset-terminal`, `hints`, `open-scrollback` |
| 선택과 복사 | `copy`, `copy-without-indent`, `copy-context`, `copy-session-name`, `copy-session-id`, `send-selection`, `paste`, `select-all`, `select-mode` |
| 명령 기록 | `history`, `previous-command`, `next-command`, `copy-output`, `open-output`, 명령 기록의 키(`history-…`) |
| 줄 편집 | 셸에 줄 편집 키를 보내는 것(`line-start`, `line-end`, `word-back`, `word-forward`, `delete-…`) |
| 창 | `new-window`, `close-window`, `font-bigger`, `font-smaller`, `font-reset`, `palette`, `remote`, `open-config`, `help` |
| 설정 페이지 | 설정의 키(`settings-…`) |

- 모든 동작과 화면마다의 키는 분류 하나에만 든다. 동작을 더하면 분류를 정하기 전에는 빌드되지 않고, 테스트가 `[keys]`의 이름마다 분류가 하나인지 본다.
- 두 동작이 같은 키를 쓰면 설정의 키 묶음이 두 항목에 서로의 이름을 보인다. 터미널의 동작끼리, 한 화면의 키끼리, 그리고 터미널의 동작과 화면의 키가 겹친 것이다. pane 크기 바꾸기의 키는 그동안 터미널의 동작보다 먼저라 겹친 것으로 치지 않는다.
- 화면마다의 키는 그 화면을 여는 동작과 같은 분류다. 찾기의 키는 `find`와 같이 화면과 스크롤에 든다.
- 분류와 그 이름은 한 곳(`bindings.rs`와 `lang/`)에 있고, 도움말과 설정이 같이 쓴다. 도움말은 그 가운데 자주 쓰는 키만 보인다.

## 하드코딩한 키

- 목록을 오가고 줄을 고치는 키는 `[keys]`에 이름이 없다: ↑↓, ←→(설정의 값 바꾸기, 세션 목록의 묶음 접기. 색 고르기의 방향키는 위의 이름으로 바꾼다), PageUp·PageDown, Home·End, Enter, Esc, Backspace, Tab, 도움말 페이지의 Space. 어느 화면에서나 같은 키라 이름을 주지 않았다.
- 목록(세션 목록, 설정 페이지, 테마와 글꼴 목록, command palette, 명령 기록)에서 ↑↓는 끝에서 반대쪽 끝으로 넘어간다. PageUp·PageDown과 Home·End는 끝에서 멈춘다.
- 한 동작이 키를 가진 동안의 키도 이름이 없다: 붙여넣기 물음의 Enter, hints의 라벨 글자, 키보드로 글 고르기의 키([입력](input.ko.md)), pane이나 사이드바의 세션을 끌어 옮기는 것을 그만두는 Esc, 다른 기계로 파일을 복사하는 것을 취소하는 Esc, 연결이 끊긴 기계에 다시 붙는 Enter ([다른 기계의 세션](remote.ko.md)).
- 테마 목록에서 찾는 말이 비었을 때의 P(미리보기)와 글꼴 목록에서 찾는 말이 비었을 때의 A(모든 글꼴)도 하드코딩이다. 글자라서 자판과 입력기를 따른다. 두벌식 한글 자판의 같은 자리 글자(ㅔ, ㅁ)도 받는다.

## 키를 받는 순서

누른 키는 아래에서 떠 있는 것 가운데 가장 앞의 것이 받는다. 붙여넣기 물음, hints, 키보드로 글 고르기, 명령 기록, 찾기, 끝난 세션은 포커스된 pane의 것만 센다.

1. 붙여넣기 물음: Enter는 붙이고 다른 키는 그만둔다. modifier만 누른 것은 세지 않는다.
2. hints: 라벨 글자는 좁히거나 고르고 다른 키는 그만둔다. modifier만 누른 것은 세지 않는다.
3. 키보드로 글 고르기: `select-mode`와 글자 크기 키만 터미널의 키로 돌고, 나머지는 고르는 키다.
4. 설정이나 도움말 페이지
5. command palette
6. 명령 기록
7. 사이드바(목록이 키를 가지고 보이는 동안)
8. pane 크기 바꾸기(`resize-panes`)
9. 종료 알림을 받고 다음 세션을 기다리는 동안에는 터미널의 키만 동작한다.
10. 찾기: 터미널의 키가 먼저 돌고, 나머지가 찾는 말에 간다.
11. 세션: 터미널의 키가 먼저 돌고, 나머지가 프로그램에 간다.

- 문맥 줄에 무엇이 보이는지는 이 순서와 따로 정해져 있어, 둘이 함께 떠 있으면 보이는 줄과 키를 받는 것이 다를 수 있다([터미널 둘레](window.ko.md#줄과-키를-받는-것)).
- 메뉴가 떠 있으면 어느 키든 메뉴를 닫고, 그 키는 위 순서대로 간다.
- 누르고 있어 반복되는 키는, 터미널의 키면 누른 것으로 치고 아니면 반복으로 프로그램에 간다.

키를 떼는 것:

- 프로그램이 떼는 것도 알려 달라고 했을 때(kitty 키보드 프로토콜)만 프로그램에 보낸다.
- 페이지나 pane 크기 바꾸기가 키를 가진 동안은 보내지 않는다. pane 크기 바꾸기를 끝낸 키를 떼는 것도 보내지 않는다.
- 그 밖의 것(붙여넣기 물음, hints, 키보드로 글 고르기, command palette, 명령 기록, 사이드바, 끝난 세션, 찾기)이 키를 가진 동안은 누른 키가 프로그램에 가지 않아도 떼는 것은 간다([미결 질문](../open-questions.ko.md)).

입력기가 확정한 글과 붙여넣은 글:

- 키와 다른 순서로 간다: 설정 페이지 > command palette > 사이드바(키를 가지고 보이는 동안) > 명령 기록(받지 않고 버린다) > 찾기 > 세션. 여러 행의 붙여넣기를 묻는 것은 세션에 갈 때뿐이다([입력](input.ko.md)).
- 붙여넣기 물음, hints, 끝난 세션은 글을 받지 않는다. 그동안 입력기가 확정한 글은 그것들을 그대로 둔 채 위 순서대로 가서, 다른 것이 없으면 세션에 간다([미결 질문](../open-questions.ko.md)).
- pane 크기 바꾸기나 키보드로 글 고르기가 키를 가진 동안 입력기의 글(조합 중인 것도)이 오면 그것을 끝내고 글은 버린다.

## 다른 화면이 키를 가진 동안

목록이나 찾기가 키를 가진 동안에도 터미널의 키가 먼저다. 그 화면에서 뜻이 있는 것만 돌고, 나머지 키는 그 화면의 것이다.

- 사이드바가 키를 가진 동안 도는 것: 설정과 도움말 페이지, 새 창, 창 닫기와 pane 닫기, 글자 크기, 붙여넣기(찾는 말에 들어간다), 새 세션, 다음·이전 세션, n번째 세션, `next-waiting`, `last-session`, 세션 옮기기, 세션 끝내기, 사이드바 접기. pane 사이를 가는 키는 목록 안에서 위·아래의 세션을 고르고, 오른쪽은 키를 pane에 돌려준다. `sessions`와 `focus-left`는 아무 일도 하지 않는다.
- 설정이나 도움말 페이지가 떠 있는 동안 도는 것: 설정·도움말 페이지 사이를 오가기, 세션 목록으로 가기, 새 창, 창 닫기와 pane 닫기, 글자 크기, 붙여넣기.
- 찾기 중에는 터미널의 키가 모두 돈다. `find`는 찾기를 닫는다. 줄을 고치는 동작(`line-start`, `word-back` 따위)은 프로그램에 가지 않는다. 붙여넣기는 찾는 말에 들어간다.
- 명령 기록이 키를 가진 동안 도는 것: 글자 크기, 창 닫기와 pane 닫기, command palette, `open-output`, 그리고 패널을 닫는 `history`.
- command palette가 떠 있는 동안 도는 것: 글자 크기, 창 닫기와 pane 닫기, 그리고 palette를 닫는 `palette`.
- 키보드로 글 고르기 중에 도는 것: 글자 크기, 그리고 고르기를 끝내는 `select-mode`.
- 붙여넣기 물음, hints, pane 크기 바꾸기가 키를 가진 동안은 터미널의 키가 돌지 않는다.
- 설정에서 키를 받아 적는 동안만 모든 키가 그대로 그리로 간다.

## 세션 끝내기

- `end-session`의 기본 키는 Ctrl+Shift+Q다. `close-pane`의 Ctrl+Shift+W 옆이고 다른 동작이 쓰지 않는 키다. Ctrl+Shift+X는 `next-command`(다음 프롬프트로)이고 Ctrl+Shift+Z와 짝이다.
- macOS에 Cmd 조합은 주지 않는다. Cmd+Q는 앱을 끝내고 세션은 산다.
- 한 번 누르면 목록이 키를 갖고 지금 세션에 "정말? 한 번 더"를 묻는다(목록의 `list-end`와 같은 물음). 한 번 더 누르면 끝낸다. 다른 키는 그만둔다.
- 끝내기 물음 사이에 modifier만 누르거나 떼는 것은 물음을 그만두지 않는다.
- 끝나면 그 pane은 세션을 [치울 때](panes.ko.md#세션이-끝난-pane)와 같이 된다. 끝남으로 남은 세션에서 누르면 Enter처럼 치운다.
- command palette에도 있다.
