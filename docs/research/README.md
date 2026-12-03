# 다른 터미널 조사 (2026-11-28)

subline-terminal에 더할 기능을 찾으려고 다른 터미널과 세션 도구 12개의 문서와 코드를 읽었다(`external/`의 얕은 clone, git이 따라가지 않는다). 근거와 파일 경로는 프로젝트별 문서에, 고른 것의 설계는 [design.md](../design.md#조사에서-고른-기능-2026-11-28)에, 순서는 [plan.md](../plan.md#조사에서-고른-것-2026-11-28)에 있다.

## 본 것

| 문서 | 프로젝트 | 커밋 | 라이선스 |
| --- | --- | --- | --- |
| [kaku.md](kaku.md) | tw93/Kaku | `2a416f2` | MIT |
| [cmux.md](cmux.md), [cmux/](cmux/README.md) | manaflow-ai/cmux | `dd9d6548` | GPL-3.0-or-later (서버 쪽 BUSL-1.1) |
| [herdr-orca.md](herdr-orca.md) | herdrdev/herdr, stablyai/orca | `e8d7d97`, `7249773d` | Apache-2.0, MIT |
| [zellij.md](zellij.md) | zellij-org/zellij | `29fbeb1` | MIT |
| [kitty-ghostty.md](kitty-ghostty.md) | kovidgoyal/kitty, ghostty-org/ghostty | `04e18c0`, `c4b980b` | GPL-3.0, MIT |
| [warp-waveterm.md](warp-waveterm.md) | warpdotdev/warp, wavetermdev/waveterm | `6b5d34e`, `9f1c967` | AGPL-3.0, Apache-2.0 |
| [windows-terminal-alacritty-tabby.md](windows-terminal-alacritty-tabby.md) | microsoft/terminal, alacritty/alacritty, Eugeny/tabby | `9a8127f`, `791efff`, `dc72f05` | MIT, Apache-2.0, MIT |

GPL·AGPL인 것(cmux, kitty, warp)은 코드를 옮기지 않고 방식만 참고한다.

## 고른 것

| 단계 | 기능 | 본 곳 |
| --- | --- | --- |
| R1 | 프로그램 상태 OSC 7501 받기 | kaku, orca, zellij, cmux, ghostty(해석기만) |
| R2 | 사이드바에 상태와 메모 | cmux, herdr, orca |
| R3 | 기다리는 세션으로 가는 키 | kaku, cmux, zellij |
| R4 | 상태를 기다리는 `wait` 명령 | kaku, herdr, cmux, zellij |
| R5 | 끝난 명령 알림 | kitty, ghostty, warp |
| R6 | 붙여넣기 보호 | kitty, ghostty, Windows Terminal, tabby |
| R7 | 원격 셸의 연동 | kitty, ghostty, warp |
| R8 | 파일 경로 링크 | kaku, tabby |
| R9 | 키로 고르기(hints) | kitty, alacritty |
| R10 | 명령 단위 동작 | warp |
| R11 | 출력을 편집기로 | zellij, kitty, ghostty |
| R12 | 키보드로 글 고르기 | alacritty, Windows Terminal |

## 고르지 않은 것

| 기능 | 본 곳 | 이유 |
| --- | --- | --- |
| 세션 사이의 메시지 | orca, cmux | 하지 않는다 |
| zsh·fish 셸 연동 | kitty, ghostty, waveterm, kaku, warp | bash만 지원한다 |
| 재부팅 뒤 되살리기 | zellij, kaku, warp, Windows Terminal, tabby, cmux, orca | 하지 않는다. 하더라도 나중이다 |
| 다른 기기에서 붙기(릴레이, 웹 클라이언트) | kaku, zellij, waveterm, orca | ssh로 한다 |
| git worktree를 만들어 세션에 묶기 | herdr, orca | `git worktree add`와 `new`로 충분하고, 같은 트리의 충돌은 `peers`가 알린다 |
| 세션이 연 포트, PR 상태를 사이드바에 | cmux | 사이드바는 세션만 다룬다 |
| 비밀번호 입력 감지 | ghostty, warp | TODO로 남긴다 |

그 밖에 프로젝트별 문서의 "맞지 않는 것"(pane, 탭, AI 채팅, 전역 핫키 창, 셸 플러그인 묶음 등).

## 유지

- `alacritty_terminal`은 0.26.0이 최신 릴리스다. 저장소의 HEAD에는 결합 문자가 끝없이 쌓이는 것, kitty 키보드 스택이 끝없이 늘어나는 것, PTY의 panic을 고친 것이 있어 다음 릴리스에 올린다([문서](windows-terminal-alacritty-tabby.md#alacritty_terminal-올리기)).
- Windows에서 볼 것: 작업 표시줄 진행률, OSC 9;9(cmd.exe의 폴더), `conpty.dll`·`OpenConsole.exe`를 설치물에 함께 담기.

## 한계

- 프로젝트별 문서에 "확인 필요"로 적은 것은 코드에서 확인하지 못한 것이다.
- 대상 프로젝트는 읽기만 했고 띄워 쓰지 않았다.
- Claude Code가 OSC 7501을 질의하는 것은 실행 파일(2.1.332)의 문자열로 확인했다. 보내는 내용과 Codex는 캡처하지 않았다.

## 그 뒤

- [panes.md](panes.md) (2026-12-03): 한 창 안의 분할. 위의 clone으로 다시 읽었다.
