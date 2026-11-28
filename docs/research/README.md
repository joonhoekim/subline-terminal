# 다른 터미널 조사 (2026-11-28)

subline-terminal에 더할 만한 기능을 찾으려고 다른 터미널과 세션 도구 12개를 `external/`에 받아(얕은 clone, git이 따라가지 않는다) 문서와 코드를 읽었다. 이 글은 종합이고, 근거와 파일 경로는 프로젝트별 문서에 있다.

여기 적힌 것은 후보일 뿐 정한 것이 아니다. 구현하려면 [design.md](../design.md)에 \[잠정\]으로 적는 것부터 한다.

## 본 것

GitHub의 `terminal`·`terminal-app` 토픽에서 별이 많은 순으로 보고, 터미널 에뮬레이터이거나 세션·에이전트를 다루는 것을 골랐다. `terminal-app` 토픽은 대부분 터미널 안에서 도는 프로그램(파일 관리자, 편집기)이라 kaku만 골랐다. ghostty는 토픽이 없지만 kitty와 견주려고 넣었다. wezterm은 kaku의 바탕이라 따로 보지 않았다.

| 문서 | 프로젝트 | 커밋 | 라이선스 |
| --- | --- | --- | --- |
| [kaku.md](kaku.md) | tw93/Kaku | `2a416f2` | MIT |
| [cmux.md](cmux.md) | manaflow-ai/cmux | `dd9d6548` | GPL-3.0-or-later (서버 쪽 BUSL-1.1) |
| [herdr-orca.md](herdr-orca.md) | herdrdev/herdr, stablyai/orca | `e8d7d97`, `7249773d` | Apache-2.0, MIT |
| [zellij.md](zellij.md) | zellij-org/zellij | `29fbeb1` | MIT |
| [kitty-ghostty.md](kitty-ghostty.md) | kovidgoyal/kitty, ghostty-org/ghostty | `04e18c0`, `c4b980b` | GPL-3.0, MIT |
| [warp-waveterm.md](warp-waveterm.md) | warpdotdev/warp, wavetermdev/waveterm | `6b5d34e`, `9f1c967` | AGPL-3.0, Apache-2.0 |
| [windows-terminal-alacritty-tabby.md](windows-terminal-alacritty-tabby.md) | microsoft/terminal, alacritty/alacritty, Eugeny/tabby | `9a8127f`, `791efff`, `dc72f05` | MIT, Apache-2.0, MIT |

GPL·AGPL인 것(cmux, kitty, warp)은 코드를 옮기지 않고 방식만 참고한다.

## 여러 곳에서 겹친 후보

여러 프로젝트가 같은 것을 하고 있으면 그만큼 쓰임이 확인된 것으로 보고 앞에 두었다. "지금"은 이 레포의 코드에서 확인한 것이다.

### 세션의 상태와 알림

| 후보 | 본 곳 | 지금 | 건드리는 곳, 크기 |
| --- | --- | --- | --- |
| 프로그램 상태 OSC 7501 받기 | kaku, orca, zellij, cmux, ghostty(해석기만, 앱은 버린다) | 없다. `status` 명령과 `hook claude`로 받는다 | 데몬(`notes.rs`, `asks.rs`). 작다. `7501;?`에 답해야 프로그램이 보내기 시작한다(orca의 코드와 README, 직접 확인하지 않음). `done`·`error`·`kind`는 지금의 busy·idle·waiting에 없어 넣을지 정해야 한다. 데몬 소켓에 닿지 못하는 ssh 너머의 프로그램도 상태를 알릴 수 있다 |
| 사이드바에 상태와 메모 보이기 | cmux, herdr, orca | `activity`와 메모는 데몬과 CLI(`ls --json`)에만 있다. 사이드바 행(`picker.rs`)은 상태 점, 벨·안 본 출력, 시각, 진행률, 제목만 그린다 | 창. 작다. 프로토콜은 그대로다. herdr의 "끝났는데 아직 안 본 것"(`done`)은 데몬이 busy에서 idle로 넘어간 때를 기억하면 된다 |
| 상태를 기다리는 명령 | kaku(`wait`, `events`), herdr(`agent prompt --wait`), cmux, zellij | `ls --watch`와 `exec`뿐이다 | CLI. 작다. `wait NAME --for idle,waiting [--next] [--timeout]` |
| 기다리는(안 읽은) 세션으로 가기 | kaku, cmux, zellij | 배지는 있고 가는 키는 없다 | 창(`[keys]`에 이름 하나). 작다 |
| 끝난 명령 알림 | kitty, ghostty, warp | 프로그램이 낸 알림(OSC 9 등)만 띄운다. 데몬은 명령의 종료 코드와 걸린 시간을 이미 안다 | 데몬과 창, 설정(문턱 시간). 작다. 창에 포커스가 없고 명령이 문턱보다 오래 걸렸을 때만 |
| 세션 사이의 메시지 | orca, cmux | plan의 4단계 \[미결\] | 정할 재료다. orca는 본문을 치지 않고 "메시지가 있다, 이 명령으로 읽어라" 한 줄만, 상대가 쉬며 입력을 받을 때만 친다. cmux는 치지 않고 hook으로만 넘기며, 받은 글에 사람의 지시가 아니라는 머리말을 붙인다 |

### 셸과 입력

| 후보 | 본 곳 | 지금 | 건드리는 곳, 크기 |
| --- | --- | --- | --- |
| zsh·fish 셸 연동 | kitty, ghostty, waveterm, kaku, warp | bash와 PowerShell만. macOS의 기본 셸 zsh에서는 프롬프트 이동, `history`, `exec`, 내장 프롬프트가 돌지 않는다 | 데몬(`shell.rs`)과 스크립트. 중간. waveterm의 스크립트가 가장 작다(zsh 141행, fish 61행) |
| 붙여넣기 보호 | kitty, ghostty, Windows Terminal, tabby | 붙여넣는 글에서 `ESC[201~`만 뺀다(`view/input.rs`). 여러 줄이나 제어 문자를 묻지 않는다 | 창과 설정. 작다. bracketed paste가 꺼진 프로그램에 여러 줄을 붙일 때 묻는 것부터 |
| 비밀번호 입력 감지 | ghostty, warp | 없다 | 데몬(PTY의 termios에서 ECHO 꺼짐과 ICANON 켜짐)과 창(커서 표시, macOS의 보안 키보드 입력). 중간 |
| 원격 셸에 연동 붙이기 | kitty, ghostty, warp | 없다. ssh 너머에서는 연동이 필요한 기능이 돌지 않는다 | 셸 연동 스크립트(`ssh` 감싸기). 중간 |

### 화면의 글을 고르고 여는 것

| 후보 | 본 곳 | 지금 | 건드리는 곳, 크기 |
| --- | --- | --- | --- |
| 파일 경로 링크 | kaku, tabby | scheme 다섯 가지만, 한 행 안에서(`links.rs`) | 창. 중간. 세션의 폴더에 붙여 그 파일이 있을 때만 링크로 본다. `path:line:col`을 `open.file`에 넘긴다 |
| 키로 고르기(hints) | kitty, alacritty | 없다 | 창. 중간. 화면의 URL·경로·해시에 라벨을 붙여 키로 고르고 열거나 복사한다. 경로 링크와 같은 찾기를 쓴다 |
| 키보드로 글 고르기 | alacritty(vi 모드), Windows Terminal(mark 모드) | 없다. 선택은 마우스와 터치뿐이다 | 창. 크다. `alacritty_terminal`의 `vi_mode`가 이미 들어 있다 |
| 명령 단위 동작 | warp | 마지막 출력 복사, history 패널의 출력 복사 | 창. 작다. 명령만 복사, 명령과 출력 복사, 입력 줄에 다시 넣기 |
| 스크롤백·마지막 출력을 편집기로 | zellij, kitty, ghostty | `capture`로 글을 받을 수는 있다 | 창. 작다. `capture`의 결과를 `open.file`로 연다 |

### 유지

- `alacritty_terminal` 올리기: 쓰는 버전은 0.26.0이다. 저장소의 HEAD에는 결합 문자가 끝없이 쌓이는 것, kitty 키보드 스택이 끝없이 늘어나는 것, PTY의 panic을 고친 것이 있다. 릴리스가 나왔는지는 확인하지 않았다([문서](windows-terminal-alacritty-tabby.md#alacritty_terminal-올리기)).
- Windows: 작업 표시줄 진행률(진행률은 이미 창에 온다), OSC 9;9(cmd.exe의 폴더), `conpty.dll`·`OpenConsole.exe`를 설치물에 함께 담기.

## 설계의 결정이 먼저인 것

| 무엇 | 본 곳 | 부딪히는 결정 |
| --- | --- | --- |
| 재부팅 뒤 되살리기 | zellij, kaku, warp, Windows Terminal, tabby, cmux, orca | "재부팅은 끝이다". 본 것 거의 모두가 한다. zellij는 세션의 배치와 foreground에서 돌던 명령을 주기적으로 파일에 쓰고, 되살릴 때 명령은 멈춘 채 두고 Enter를 받은 뒤에 돌린다. 이름·폴더·명령만 되살리는 것과 스크롤백까지 디스크에 두는 것은 다른 결정이다 |
| 다른 기기에서 붙기 | kaku(릴레이와 브라우저), zellij(웹 클라이언트), waveterm(끊겨도 사는 원격 세션), orca | "다른 기계에서 붙기는 필수가 아니다 \[확정\]". 필요해지면 passthrough attach를 더하기로 했다 |
| git worktree를 만들어 세션에 묶기 | herdr, orca | 부딪히지는 않지만 터미널이 git을 바꾸게 된다. `new --worktree BRANCH`는 CLI만으로 된다 |
| 세션이 연 포트, PR 상태를 사이드바에 | cmux | 사이드바는 세션만 다룬다. 한 줄이 비싸다 |

## 이 조사의 한계

- 문서마다 "확인 필요"로 적은 것은 코드에서 확인하지 못한 것이다. 크기는 모두 감이다.
- Claude Code와 Codex가 OSC 7501을 낸다는 것은 kaku와 orca의 문서에 적힌 것이고, 직접 캡처해 보지 않았다.
- 대상 프로젝트는 읽기만 했다. 실제로 띄워 써 본 것은 없다.
