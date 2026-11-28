# 다른 터미널 조사 (2026-11-28)

subline-terminal에 더할 만한 기능을 찾으려고 다른 터미널과 세션 도구 12개를 `external/`에 받아(얕은 clone, git이 따라가지 않는다) 문서와 코드를 읽었다. 이 글은 종합이고, 근거와 파일 경로는 프로젝트별 문서에 있다.

표의 "결정" 칸은 2026-11-28 사람이 이 글에 단 의견이다. 그 칸이 빈 것은 후보일 뿐 정한 것이 아니다. 구현하려면 [design.md](../design.md)에 \[잠정\]으로 적는 것부터 한다.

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

| 후보 | 본 곳 | 지금 | 건드리는 곳, 크기 | 결정 (2026-11-28) |
| --- | --- | --- | --- | --- |
| 프로그램 상태 OSC 7501 받기 | kaku, orca, zellij, cmux, ghostty(해석기만, 앱은 버린다) | 없다. `status` 명령과 `hook claude`로 받는다 | 데몬(`notes.rs`, `asks.rs`). 작다. `7501;?`에 답해야 프로그램이 보내기 시작한다(orca의 코드와 README. 이 맥의 Claude Code 2.1.332 실행 파일에 `PROGRAM_STATUS:7501`과 `probe: no reply to OSC 7501 ; ?`가 있어, 질의하고 답을 기다리는 것은 확인했다. 보내는 내용은 캡처하지 않았다). `done`·`error`·`kind`는 지금의 busy·idle·waiting에 없어 넣을지 정해야 한다. 데몬 소켓에 닿지 못하는 ssh 너머의 프로그램도 상태를 알릴 수 있다 | 사람: "진행" |
| 사이드바에 상태와 메모 보이기 | cmux, herdr, orca | `activity`와 메모는 데몬과 CLI(`ls --json`)에만 있다. 사이드바 행(`picker.rs`)은 상태 점, 벨·안 본 출력, 시각, 진행률, 제목만 그린다 | 창. 작다. 프로토콜은 그대로다. herdr의 "끝났는데 아직 안 본 것"(`done`)은 데몬이 busy에서 idle로 넘어간 때를 기억하면 된다 | 사람: "진행" |
| 상태를 기다리는 명령 | kaku(`wait`, `events`), herdr(`agent prompt --wait`), cmux, zellij | `ls --watch`와 `exec`뿐이다 | CLI. 작다. `wait NAME --for idle,waiting [--next] [--timeout]` | 사람: "진행" |
| 기다리는(안 읽은) 세션으로 가기 | kaku, cmux, zellij | 배지는 있고 가는 키는 없다 | 창(`[keys]`에 이름 하나). 작다 | 사람: "진행" |
| 끝난 명령 알림 | kitty, ghostty, warp | 프로그램이 낸 알림(OSC 9 등)만 띄운다. 데몬은 명령의 종료 코드와 걸린 시간을 이미 안다 | 데몬과 창, 설정(문턱 시간). 작다. 창에 포커스가 없고 명령이 문턱보다 오래 걸렸을 때만 | 사람: "진행" |
| 세션 사이의 메시지 | orca, cmux | plan의 4단계 \[미결\] | 정할 재료다. orca는 본문을 치지 않고 "메시지가 있다, 이 명령으로 읽어라" 한 줄만, 상대가 쉬며 입력을 받을 때만 친다. cmux는 치지 않고 hook으로만 넘기며, 받은 글에 사람의 지시가 아니라는 머리말을 붙인다 | 사람: "하지 않는다." |

### 셸과 입력

| 후보 | 본 곳 | 지금 | 건드리는 곳, 크기 | 결정 (2026-11-28) |
| --- | --- | --- | --- | --- |
| zsh·fish 셸 연동 | kitty, ghostty, waveterm, kaku, warp | bash와 PowerShell만. macOS의 기본 셸 zsh에서는 프롬프트 이동, `history`, `exec`, 내장 프롬프트가 돌지 않는다 | 데몬(`shell.rs`)과 스크립트. 중간. waveterm의 스크립트가 가장 작다(zsh 141행, fish 61행) | 사람: "하지 않는다. bash만 지원한다." |
| 붙여넣기 보호 | kitty, ghostty, Windows Terminal, tabby | 붙여넣는 글에서 `ESC[201~`만 뺀다(`view/input.rs`). 여러 줄이나 제어 문자를 묻지 않는다 | 창과 설정. 작다. bracketed paste가 꺼진 프로그램에 여러 줄을 붙일 때 묻는 것부터 | 사람: "진행." |
| 비밀번호 입력 감지 | ghostty, warp | 없다 | 데몬(PTY의 termios에서 ECHO 꺼짐과 ICANON 켜짐)과 창(커서 표시, macOS의 보안 키보드 입력). 중간 | 사람: "todo 로 남기고 생략." |
| 원격 셸에 연동 붙이기 | kitty, ghostty, warp | 없다. ssh 너머에서는 연동이 필요한 기능이 돌지 않는다 | 셸 연동 스크립트(`ssh` 감싸기). 중간 | 사람: "진행." |

### 화면의 글을 고르고 여는 것

사람(2026-11-28): "이 섹션은 무슨말인지 잘 모르겠음. 좀 더 풍부한 예시를 제공바람." 그래서 표 대신 후보마다 상황과 예를 적는다. 다섯 모두 창(`crates/terminal`)만 고친다. 사람이 다섯 모두 만들기로 했다(후보마다 "결정"에).

#### 파일 경로 링크 (kaku, tabby)

지금 Ctrl+클릭으로 열리는 것은 `https://…` 같은 주소뿐이다. 컴파일러나 에이전트가 출력한 파일 경로는 눌러도 아무 일이 없다.

```
error[E0308]: mismatched types
  --> crates/daemon/src/notes.rs:212:17
```

- 지금: `crates/daemon/src/notes.rs:212:17`을 Ctrl+클릭해도 열리지 않는다. 경로를 끌어서 복사하고 편집기에 붙여야 한다.
- 가져오면: Ctrl+클릭하면 `open.file`의 편집기가 그 파일의 212행 17열을 연다(`open.file = "code --goto {}"`면 `code --goto /…/notes.rs:212:17`).
- 링크로 보는 모양: `src/main.rs:12:5`(rustc, gcc), `index.ts(12,5)`(tsc), `File "app.py", line 12`(Python traceback), `~/notes/todo.md`, 다음 행으로 접힌 긴 URL.
- 잘못 잡지 않는 법: 세션의 폴더(OSC 7)에 경로를 이어 붙여 그 파일이 실제로 있을 때만 링크로 본다. `df.info()`나 `System.Net` 같은 코드는 파일이 없으므로 링크가 되지 않는다.
- 크기: 중간(`links.rs`, `opener.rs`).
- 결정: 한다. 사람: "매우 필요한 기능! 이 부분은 잘 만들어야 해." 에이전트의 답에서 경로 뒤에 한국어 조사가 붙는 것을 다뤄야 한다. 사람: "\"apps/page.tsx에 ..\" --> 여기서 `에`는 자연어 조사이고 경로와 무관해. 이렇게 올 수도 있어. \"... \`apps/page.tsx\`에 ...\"" 그래서 경로의 끝은 글자의 종류로 정하지 않고, 뒤에서부터 줄여 가며 실제로 있는 파일을 찾는다(`apps/page.tsx에`가 없으면 `apps/page.tsx`). 백틱·따옴표·괄호로 싸인 것은 그 안만 본다.

#### 키로 고르기, hints (kitty, alacritty)

위의 링크를 마우스 없이 여는 방법이다. 키 하나를 누르면 화면에 보이는 URL·경로·git 해시마다 한두 글자의 라벨이 붙고, 그 글자를 치면 그것을 연다(또는 복사한다).

```
$ git log --oneline
[a] d3b1b4b docs: a survey of twelve other terminals
[s] 63d823f cli test: on macOS the program /bin/sh runs is bash
$ cargo test
[d] crates/terminal/src/links.rs:41:9
[f] https://doc.rust-lang.org/error_codes/E0308.html
```

- 지금: 화면의 글을 여는 방법은 Ctrl+클릭(주소만)과 손가락으로 길게 누르기뿐이다.
- 가져오면: 예를 들어 Ctrl+Shift+E를 누르면 위처럼 `[a]`·`[s]`·`[d]`·`[f]`가 붙는다. `d`를 치면 `links.rs`의 41행이 편집기에 열리고, `a`를 치면 `d3b1b4b`가 클립보드에 들어간다.
- 쓰임: 키보드만으로 일할 때 마우스로 손을 옮기지 않는다. 태블릿에서는 손가락이 있으므로 값이 작다.
- 크기: 중간. 파일 경로 링크의 찾기를 그대로 쓰므로 그것을 먼저 한다.
- 결정: 한다. 사람: "키로 고로는 것도 좋아. 근데 이건 UI면에서 어떻게 나오는게 좋을지 고민이 되네. 고를 것이 있는 라인의 항상 앞에? 아니면 그 고를 것 앞에?" 추천은 고를 것의 첫 칸 위에 라벨을 덮어 그리는 것이다 \[미결\]. 한 행에 고를 것이 여럿이면 행의 앞에 둔 라벨은 어느 것의 라벨인지 알 수 없고, 눈은 이미 고를 것을 보고 있다. kitty와 alacritty가 그렇게 한다(위 예의 `[a]`는 설명을 위한 것이고, 실제로는 `d3b1b4b`의 `d` 자리에 `a`가 색을 달리해 그려진다). 고를 것 전체에는 옅은 배경을 깔아 범위를 보인다.

#### 키보드로 글 고르기 (alacritty의 vi 모드, Windows Terminal의 mark 모드)

지금 글을 골라 복사하려면 마우스로 끌거나 손가락으로 길게 눌러야 한다. 키만으로는 임의의 범위를 고를 수 없다(있는 것은 "모두 선택"과 "마지막 명령의 출력 복사").

- 가져오면: 키 하나로 선택 모드에 들어가면 화면 안에 따로 움직이는 커서가 생긴다. `h`·`j`·`k`·`l`이나 방향키로 스크롤백을 돌아다니고, `v`로 선택을 시작해 `w`(낱말)·`$`(줄 끝)로 넓히고, `y`로 복사하고 나온다. tmux의 copy mode와 같은 것이다.
- 예: 40행 위에 있는 오류 메시지 세 줄을 복사하려면 → 모드 진입 → `k`를 몇 번(또는 찾기로 그 자리로) → `V` → `jj` → `y`.
- 쓰임: 마우스가 없거나 손을 떼기 싫을 때. tmux를 떠나며 잃은 기능이기도 하다.
- 크기: 크다. 움직임의 계산은 `alacritty_terminal`의 `vi_mode`에 이미 있지만, 커서를 그리고 키를 가로채는 화면 하나가 새로 든다.
- 결정: 한다. 사람: "이것도 구현할 게 많겠지만.. 만들 가치가 있겠어."

#### 명령 단위 동작 (warp)

셸 연동(OSC 133)으로 터미널은 어디부터 어디까지가 한 명령과 그 출력인지 안다. 지금은 그것으로 "마지막 명령의 출력 복사"(Ctrl+Shift+Y)와 오른쪽 command history 패널의 "출력 복사"를 한다.

- 가져오면 command history 패널의 명령마다 할 수 있는 일이 는다:
  - 명령만 복사: `cargo test -p subline-terminal --test window older`
  - 명령과 출력을 함께 복사: 이슈나 채팅에 붙이기 좋은 모양으로(`$ 명령` 다음에 출력).
  - 입력 줄에 다시 넣기: 그 명령을 지금 프롬프트에 쳐 넣는다(실행은 하지 않는다). 고쳐서 다시 돌릴 때.
- 크기: 작다. 패널과 데이터가 이미 있다.
- 결정: 한다. 사람: "이건 뭔지 잘 모르겠으나, 만들어두어도 괜찮아보여."

#### 스크롤백·마지막 출력을 편집기로 (zellij, kitty, ghostty)

긴 출력을 터미널 안에서 스크롤하며 읽는 대신 편집기로 연다.

- 예: `cargo test`가 2000행을 찍었다. 키 하나를 누르면 그 출력(또는 스크롤백 전체)이 임시 파일에 써지고 `open.file`의 편집기가 그것을 연다. 편집기에서 찾고, 접고, 필요한 부분을 저장한다.
- 지금: `subline-terminal capture NAME > out.txt`를 직접 치고 그 파일을 열어야 한다.
- 크기: 작다. `capture`의 결과를 `open.file`에 넘기는 동작 하나다.
- 결정: 한다. 사람: "좋아. 이것도 만들어 둘 만 해 보여."

### 유지

- `alacritty_terminal` 올리기: 쓰는 버전은 0.26.0이고, 2026-11-28 현재 crates.io의 최신 릴리스도 0.26.0이다(다른 의존성은 이날 `cargo update`로 올렸다). 저장소의 HEAD에는 결합 문자가 끝없이 쌓이는 것, kitty 키보드 스택이 끝없이 늘어나는 것, PTY의 panic을 고친 것이 있다. 릴리스가 나왔는지는 확인하지 않았다([문서](windows-terminal-alacritty-tabby.md#alacritty_terminal-올리기)).
- Windows: 작업 표시줄 진행률(진행률은 이미 창에 온다), OSC 9;9(cmd.exe의 폴더), `conpty.dll`·`OpenConsole.exe`를 설치물에 함께 담기.

## 설계의 결정이 먼저인 것

| 무엇 | 본 곳 | 부딪히는 결정 | 결정 (2026-11-28) |
| --- | --- | --- | --- |
| 재부팅 뒤 되살리기 | zellij, kaku, warp, Windows Terminal, tabby, cmux, orca | "재부팅은 끝이다". 본 것 거의 모두가 한다. zellij는 세션의 배치와 foreground에서 돌던 명령을 주기적으로 파일에 쓰고, 되살릴 때 명령은 멈춘 채 두고 Enter를 받은 뒤에 돌린다. 이름·폴더·명령만 되살리는 것과 스크롤백까지 디스크에 두는 것은 다른 결정이다 | 사람: "안 한다. 해도 나중에 한다." |
| 다른 기기에서 붙기 | kaku(릴레이와 브라우저), zellij(웹 클라이언트), waveterm(끊겨도 사는 원격 세션), orca | "다른 기계에서 붙기는 필수가 아니다 \[확정\]". 필요해지면 passthrough attach를 더하기로 했다 | 사람: "SSH로 해결되는 문제 아닌가? 해야 할 이유가 있는지?" 답: SSH로 해결된다. `ssh -t HOST subline-terminal attach --here NAME`은 그 기계에서 CLI가 돌아 세션을 이쪽 터미널에 그린다(직접 해 보지는 않았다, 확인 필요). 다른 프로젝트들이 릴레이나 웹 클라이언트를 둔 이유는 SSH 클라이언트가 없는 기기(휴대폰의 브라우저)와 NAT 뒤의 기계 때문인데, VPN이 있으면 해당하지 않는다. 추천: 하지 않는다. guide에 ssh로 붙는 법만 적는다. 사람: "둘다 추천대로 안하는 것으로 닫자." |
| git worktree를 만들어 세션에 묶기 | herdr, orca | 부딪히지는 않지만 터미널이 git을 바꾸게 된다. `new --worktree BRANCH`는 CLI만으로 된다 | 사람: "에이전트를 위한 것인지? 무슨 가치가 있는건지 모르겠다." 답: 에이전트를 위한 것이다. 같은 레포에서 에이전트 여럿을 동시에 돌릴 때 서로의 파일을 덮어쓰지 않도록, 에이전트마다 worktree와 브랜치를 따로 만들고 거기서 세션을 여는 일을 명령 하나로 줄인 것이다. 여기서는 `git worktree add`와 `new`를 이어 치면 되고, 같은 트리에서 겹치는 것은 `peers`가 이미 알린다. 추천: 하지 않는다. 사람: "둘다 추천대로 안하는 것으로 닫자." |
| 세션이 연 포트, PR 상태를 사이드바에 | cmux | 사이드바는 세션만 다룬다. 한 줄이 비싸다 | 사람: "안 한다." |

## 이 조사의 한계

- 문서마다 "확인 필요"로 적은 것은 코드에서 확인하지 못한 것이다. 크기는 모두 감이다.
- Claude Code가 OSC 7501을 질의하는 것은 실행 파일(2.1.332)의 문자열로 확인했다. 실제로 보내는 내용과 Codex는 캡처해 보지 않았다.
- 대상 프로젝트는 읽기만 했다. 실제로 띄워 써 본 것은 없다.
