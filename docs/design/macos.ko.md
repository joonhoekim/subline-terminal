# macOS

[← 설계](../design.ko.md) · [English](macos.md)

Linux(subline)가 주 플랫폼이고 그쪽 동작은 바꾸지 않는다. macOS의 창은 창에 의존하지 않는 core를 함께 쓰는 백엔드 가운데 하나다: 입력을 core에 넘기고, core가 돌려준 할 일을 하고, core가 만든 프레임을 그린다. 이 문서는 macOS에서만 다른 것과 그 이유를 적는다.

설치하는 순서는 [설치](../install.ko.md)에, 쓰는 법은 [사용 안내](../guide.ko.md)에 있다.

## 창과 입력

- AppKit을 objc2로 직접 쓴다. winit은 쓰지 않는다.
  - winit(0.30)은 macOS에서 한글 입력이 깨진다: 스페이스가 두 번 들어가고, 확정된 글자가 사라지고, 첫 음절이 쪼개진다.
  - winit 아래의 `NSTextInputClient`는 바꿀 수 없다.
- 첫 음절이 쪼개지는 문제는 macOS 쪽에도 있어서, `insertText`와 `setMarkedText`를 직접 다뤄야 피할 수 있다.
  - 앱을 띄우거나 입력 소스를 바꾼 직후 한글 입력 소스가 조합하지 않고 낱자모만 `insertText`로 확정하면, 창이 그 낱자모를 버리고 같은 키를 20 ms 뒤에 입력기에 다시 준다(15번까지).
  - 그사이 친 키는 순서대로 기다린다.
- `SUBLINE_TERMINAL_IME_LOG=파일`을 주면 입력기의 호출이 그 파일에 남는다.

## 그리기

- Metal(`CAMetalLayer`)로 그린다. OpenGL은 macOS에서 deprecated다.
- 프레임은 8ms에 한 번까지 그린다. 그사이에 바뀐 것은 다음 프레임이 함께 보인다.
- 데몬이 보낸 것은 쌓인 만큼 한 번에 view에 넘긴 뒤 그린다. 하나마다 그리면, 화면 버퍼를 기다리는 동안 pane들의 출력이 그리는 것보다 빨리 쌓여 창이 점점 뒤처진다.

## 글자

- 글자는 다른 플랫폼처럼 cosmic-text가 맡는다.
- 기본 글꼴의 후보에 SF Mono와 Menlo가, 이모지 글꼴의 후보에 Apple Color Emoji가 있다.
- 시스템의 SF Mono는 숨은 이름이라 잡히지 않는다. 따로 설치했을 때만 쓰인다. 후보 목록에서 앞선 글꼴을 하나도 설치하지 않은 맥에서는 Menlo가 된다.
- 한글 대체는 cosmic-text의 macOS 목록(Apple SD Gothic Neo)이 한다.
- 고른 글꼴 말고는 기울인 face를 글꼴 DB에서 뺀다. cosmic-text가 대체 글꼴을 고를 때 스타일을 보지 않기 때문이다. 다른 플랫폼도 같다.

글꼴의 나머지 규칙은 [그리기](drawing.ko.md)에 있다.

## 입력기와 키

- 한글 입력 상태에서도 Ctrl과 단축키는 ASCII 자판으로 다시 읽는다(`UCKeyTranslate`).
- Ctrl이나 왼쪽 Option과 함께 누른 키, 터미널이 가져가는 Cmd 키는 입력기에 주지 않는다. 조합하던 글이 있으면 창이 그것을 먼저 확정해 보내고 키를 보낸다.
- 그 밖의 키는 입력기에 먼저 준다. 입력기가 조합을 확정하면서 돌려준 키(Esc, 화살표, Enter)는 확정된 글 뒤에 간다.
- 이 순서는 macOS 백엔드가 맡는다. core는 늘 입력기를 지난 키를 받는다.
- 길게 누르기 팝업은 끈다(`ApplePressAndHoldEnabled=NO`). 누르고 있는 키는 반복된다.

## Cmd 키

터미널의 키는 Linux와 같다(Ctrl+Shift 바탕, 목록 화면의 Ctrl+Tab·Ctrl+N 따위도). 키를 고르는 규칙은 [키](keys.ko.md)에 있다. macOS에서는 Linux의 키에 더해 아래의 Cmd 키가 기본으로 걸린다.

| `[keys]`의 이름 | Cmd 키 | 하는 일 |
| --- | --- | --- |
| `copy` | Cmd+C | 선택을 복사한다 |
| `paste` | Cmd+V | 클립보드를 붙여넣는다 |
| `select-all` | Cmd+A | 모두 선택한다 |
| `new-window` | Cmd+N | 새 창을 연다 |
| `close-pane` | Cmd+W | pane을 닫는다. pane이 하나면 창을 닫는다 |
| `find` | Cmd+F | 찾기 |
| `sessions` | Cmd+L | 세션 목록에 키를 준다 |
| `open-config` | Cmd+, | 설정 |
| `help` | Cmd+Shift+/ | 도움말 |
| `font-bigger` | Cmd+=, Cmd++, Cmd+Shift+= | 글자를 키운다 |
| `font-smaller` | Cmd+- | 글자를 줄인다 |
| `font-reset` | Cmd+0 | 글자 크기를 설정의 값으로 되돌린다 |
| `line-start` | Cmd+← | 프로그램에 Home을 보낸다(줄의 처음) |
| `line-end` | Cmd+→ | 프로그램에 End를 보낸다(줄의 끝) |
| `delete-to-line-start` | Cmd+Backspace | 프로그램에 Ctrl+U를 보낸다(줄의 처음까지 지운다) |
| `delete-to-line-end` | Cmd+Delete(앞으로 지우는 키. 노트북 자판에서는 Cmd+Fn+Delete) | 프로그램에 Ctrl+K를 보낸다(줄의 끝까지 지운다) |
| `clear-history` | Cmd+K | 스크롤백을 지운다 |
| `palette` | Cmd+Shift+P | command palette |
| `history` | Cmd+Shift+H | 명령 기록 |
| `next-waiting` | Cmd+J | 기다리는 세션으로 간다 |
| `hints` | Cmd+Shift+E | hints |
| `split-right` | Cmd+D | 오른쪽으로 나눈다 |
| `split-down` | Cmd+Shift+D | 아래로 나눈다 |
| `next-pane`, `previous-pane` | Cmd+], Cmd+[ | 다음 pane, 앞 pane |
| `zoom-pane` | Cmd+Shift+Enter | 한 pane만 보기 |
| `session-1` … `session-9` | Cmd+1 … Cmd+9 | 목록의 돌고 있는 세션 가운데 그 순서의 세션을 보인다 |
| `history-copy` | Cmd+C | 명령 기록에서 고른 명령의 출력을 복사한다 |

각 동작이 하는 일은 그 동작의 문서에 있다: [pane](panes.ko.md), [사이드바](sidebar.ko.md), [터미널 둘레](window.ko.md), [입력](input.ko.md).

- Cmd는 macOS에 관례가 있는 것에만 함께 건다.
- `line-start`와 `line-end`는 bash 프롬프트와 TUI 프로그램의 입력창에서 통한다.
- 줄 지우기에는 터미널만이 아니라 맥의 다른 프로그램에서도 통하는 키만 넣는다. Cmd+↑/↓, Cmd+Shift+[ / ]는 앱마다 달라서 넣지 않는다.
- `clear-history`는 스크롤백과 프롬프트 위의 화면을 지운다. 셸이 앞에 있으면 프롬프트가, 프로그램이 돌면 커서의 줄이 맨 위에 남는다. 전체 화면 프로그램의 화면은 그대로다.
- 터미널의 키가 아닌 Cmd 조합은 프로그램에 가지 않고 macOS에 돌아간다(Cmd+\` 같은 시스템의 키).
- 왼쪽 Option은 Meta(Alt)다. 오른쪽 Option은 macOS가 만드는 글자를 친다.
- 메뉴의 키(Cmd+Q, Cmd+H, Cmd+Option+H, Cmd+M)가 먼저다.
- 한 단어 앞·뒤와 다음 단어 지우기(`word-back`, `word-forward`, `delete-word-forward`: 프로그램에 Alt+B, Alt+F, Alt+D를 보낸다)에는 기본 키가 없다. 기본 키에 Alt를 쓰지 않기 때문이다([키](keys.ko.md)).
- `[keys]`에는 `Cmd+`나 `Command+`로도 쓴다. `Super+`와 같다.

## 트랙패드

플랫폼 공통의 규칙은 [입력](input.ko.md)에 있다. macOS에서 다른 것:

- 두 손가락의 움직임은 화면을 미는 손가락 하나처럼 페이지를 움직인다(`pan_begin`·`pan_by`·`pan_end`). 휠의 눈금은 휠로 간다.
- 두 손가락으로 민 뒤에 macOS가 보내는 관성은 버린다. 손을 놓은 뒤에는 터미널의 스크롤 물리가 미끄러뜨린다.
- 핀치는 확대·축소만 한다. macOS의 핀치 이벤트에는 `NSTouch`가 실리지 않고, 따로 오는 터치 이벤트로 계산한 움직임은 손에 어색하다.
- 두 손가락 두 번 탭(`smart_magnify`)은 포인터 아래 pane의 핀치 확대를 원래 크기로 되돌린다. macOS에만 있다.

## 창 여럿

- 한 프로세스가 창 여럿을 띄운다. 창마다 프로세스면 Dock 아이콘이 창마다 생기고 Cmd+\`로 창을 돌 수 없다.
- 앱이 떠 있을 때 셸에서 친 창을 여는 명령(`subline-terminal`, `last`, `new`, `attach`, `run`)은 그 앱에 명령의 인자, cwd, 환경을 넘기고 끝난다. 앱이 그 창을 열고, 그 창의 새 세션은 넘겨받은 cwd와 환경에서 시작한다.
- 넘기는 통로는 데몬의 소켓 옆의 `app.sock`이다. 동시에 뜬 프로세스 가운데 하나만 앱이 되도록 그 옆의 잠금 파일을 잡고 확인한다.
- 새 창은 마지막 창의 오른쪽 아래에 뜬다. 첫 창은 화면 가운데에 뜬다.
- Dock이나 Finder에서 뜬 앱의 cwd는 `/`다. cwd가 `/`인 창의 세션은 홈 폴더에서 시작한다.
- 세션의 환경은 창마다 따로 데몬에 알린다. 창을 열 때 읽은 설정의 셸과, 창이 넘겨받은 환경이 있으면 그것이다. 한 앱의 창들이 서로의 것을 쓰지 않는다([pane](panes.ko.md)).
- 가운데 클릭이 붙이는 글은 앱의 창들이 함께 기억한다([입력](input.ko.md)).
- Linux와 Windows는 창마다 프로세스다([미결 질문](../open-questions.ko.md)).

## 앱의 모양

### 메뉴 막대

- 앱 메뉴에 설정, 가리기, 다른 앱 가리기, 모두 보기, 종료가 있다.
- 파일·편집·보기 메뉴에 터미널의 동작이 있다.
- 윈도우 메뉴(최소화, 확대/축소)와 도움말 메뉴가 있다.
- 터미널의 동작 항목은 keymap에서 Cmd가 든 키를 옆에 보인다. `[keys]`와 언어가 바뀌면 따라 바뀐다.
- 그 키를 누르면 메뉴가 아니라 창이 처리한다. 설정이 키를 받아 적는 중이면 설정이 받아 적는다.
- 항목을 눌러 고를 때만 메뉴가 앞 창에 그 동작을 시킨다.
- AppKit의 항목(종료, 가리기, 최소화)의 키는 메뉴가 먼저 처리한다.

### 탭과 Dock

- 자동 탭은 끈다. macOS의 창 탭은 두지 않는다: 세션은 창 안의 [사이드바](sidebar.ko.md)가 바꿔 보인다.
- Dock이나 Finder에서 앱을 열면 `start` 설정대로 연다.
- 제목줄의 모양은 [터미널 둘레](window.ko.md)에 있다.

### 끝내기

- Cmd+Q와 마지막 창 닫기는 앱을 끝낸다. 세션은 산다.
- 앱을 끝낼 때와 다시 열 때의 창과 pane은 [pane](panes.ko.md)에 있다.

## 셸

- bash는 로그인 셸로 띄우지 않는다. 로그인 bash는 `--rcfile`을 무시한다.
- 데몬이 주는 rc가 로그인 셸이 하는 일(`/etc/profile`, 그리고 `~/.bash_profile`·`~/.bash_login`·`~/.profile` 중 처음 있는 것)을 먼저 하고 연동을 붙인다.
- Dock에서 띄운 앱의 환경에는 `LANG`이 없고 `PATH`가 짧다.
  - `LC_ALL`, `LC_CTYPE`, `LANG`이 모두 비어 있으면 `LANG`에 사용자 로캘의 UTF-8 이름을 넣는다(`ko_KR.UTF-8`). C 라이브러리에 그 로캘이 없으면 `en_US.UTF-8`이다.
  - `__CFBundleIdentifier`, `XPC_SERVICE_NAME`, `XPC_FLAGS`는 지운다.
- `SHELL`이 없으면 `getpwuid`의 셸을 쓴다. 그것도 없으면 `/bin/sh`다.
- zsh·fish 연동은 두지 않는다. 연동이 있는 셸은 [셸 연동](shell-integration.ko.md)에 있다.

## 핫 리스타트

핫 리스타트의 규칙은 [세션](sessions.ko.md)에 있다. macOS에서 다른 것:

- 상태는 memfd 대신 소켓 폴더에 만들고 곧바로 지운 파일로 넘긴다.
- 설치는 새 앱을 옆에 쓰고 rename한다. Apple Silicon에서 실행 중인 서명된 바이너리를 덮어쓰면 다음 exec이 죽는다.
- 열려 있는 앱은 exec하지 않는다. 새로 설치된 프로그램을 새 프로세스로 띄우고 끝나며, 다른 창들은 `SUBLINE_TERMINAL_REOPEN`으로 넘긴다([pane](panes.ko.md)). 띄우지 못하면 앱은 그대로 남아 데몬에 다시 붙는다.

## 데몬이 사는 자리

- 세션은 창을 닫거나 앱을 끝내도 산다. 로그아웃과 재부팅에서 끝난다(Linux의 재부팅처럼).
- 데몬은 그것을 처음 필요로 한 창(앱)이나 셸이 띄운다. LaunchAgent와 LaunchDaemon은 두지 않는다.
  - 셸, 앱, `gui/`와 `user/`의 LaunchAgent 어디서 띄워도 로그아웃하면 데몬이 죽는다.
  - Keychain은 `user/`(Background)에서 띄운 데몬에서만 안 된다.
  - 로그아웃을 넘기는 길은 root가 설치하는 LaunchDaemon뿐이고, 그것은 Keychain과 GUI에서 멀다.
- 데몬은 자기 자신이 책임 프로세스가 되게 띄운다(`responsibility_spawnattrs_setdisclaim`).
  - 그러지 않으면 macOS가 개인정보 권한(로컬 네트워크)을 데몬을 띄운 앱에 묻는다. 앱이 끝난 뒤에는 물을 곳이 없어 조용히 거부된다.
- 권한 창에는 `subline-termina`(데몬)로 뜬다. 같은 인증서로 서명한 빌드는 허용이 이어진다.
- 이미 떠 있던 데몬의 세션에서 막힌 권한은 데몬을 새로 띄워야 풀린다. 핫 리스타트는 같은 프로세스다.

플랫폼 공통의 규칙은 [세션](sessions.ko.md)에 있다.

## 서명과 배포

- 빌드한 앱을 다른 맥으로 옮겨 쓰는 것과 각 맥에서 직접 빌드하는 것 둘 다 된다. 순서는 [설치](../install.ko.md)에 있다.
- 옮길 것은 `tools/package-macos.sh`가 만드는 zip이다. Apple silicon과 Intel을 한 프로그램에 담고, macOS 13 이상에서 돈다.
- 받은 맥에서 `bash install-app.sh`가 격리 표시를 지우고 설치한다.
- 직접 빌드해 설치하는 것은 `tools/install.sh`다.
- 서명은 `SUBLINE_TERMINAL_SIGN`의 신원(자체 서명 인증서)으로 하고, 없으면 ad hoc이다.
- 어느 쪽도 Apple의 공증이 아니라서 Gatekeeper는 받은 앱을 막는다. `install-app.sh`가 그것을 푼다.
- 데몬은 어느 쪽으로 서명하든 서명 식별자를 `subline-terminald`로 정해 둔다. 정하지 않으면 ad hoc으로 서명한 프로그램의 식별자에 그 빌드의 해시가 붙어 빌드마다 달라진다.
- macOS는 개인정보 보호 권한을 서명에 묶어 둔다. 신원으로 서명한 빌드는 다시 빌드해도 권한이 이어진다. ad hoc으로 서명한 빌드는 이어지지 않을 수 있다.
- 번들의 `Info.plist`는 로컬 네트워크를 쓰는 이유(`NSLocalNetworkUsageDescription`)를 적어 둔다.
- 공증(Developer ID, 유료)은 두지 않는다.

## 스크립트 열기

- Finder에서 연 셸 스크립트를 `run` 창에서 돌린다: `.command`·`.tool`, 실행 파일, sh·bash·zsh·ksh·csh·tcsh 스크립트.
- 번들이 그 형식들을 여는 앱으로 선언한다. 기본 앱으로 삼는 것은 사용자가 고른다.
- 폴더는 스크립트가 있는 폴더다.
- 실행 권한이 없으면 확장자의 셸(`bash`·`zsh`·`ksh`·`csh`·`tcsh`, 나머지는 `sh`)로 돌린다.
- 스크립트가 끝나면 창은 다른 세션으로 전환한다. [결과 보관](sessions.ko.md#스스로-끝난-세션)은 `run`과 같다.
- 파일을 열려고 뜬 앱은 빈 창을 열지 않는다.
- perl·python·ruby는 선언하지 않는다.

## 알림

- 번들로 돌 때는 UNUserNotificationCenter로 알린다. 배너를 누르면 그 세션을 보이는 창이 앞으로 온다([프로그램](programs.ko.md#알림과-벨)). 알림은 창과 세션의 번호와 세션 이름을 가지고 있어, 창이 모두 닫혔으면 그 이름의 세션을 새 창에 연다.
- 알림 권한은 첫 알림을 띄울 때 묻는다. 앱이 앞에 있어도 배너를 보인다.
- 번들 없이(`cargo run`) 돌 때는 `osascript`로 알린다.
- 앱이 임시 폴더(`/private/tmp`)에 있으면 macOS가 알림을 받지 않는다. 서명과 상관없다.

알림을 띄우는 규칙은 [프로그램](programs.ko.md)에 있다.

## 로그

- stderr가 터미널이 아닌 앱(Finder나 Dock에서 뜬 것)의 메시지와 panic의 backtrace는 소켓 폴더의 `terminal.log`에 남는다. 1 MB를 넘으면 `terminal.log.old`로 옮긴다.

## 테스트

- 단위 테스트와 데몬 테스트는 macOS에서도 돈다. 창 테스트는 core 테스트(이벤트를 넣고 상태와 할 일을 본다)로 대신한다.
- macOS의 창은 `$SUBLINE_TERMINAL_PROBE`를 준 창으로 본다. 그 창은 뒤에 떠서 키보드를 가져가지 않고, probe 소켓으로 상태와 그림(`png PATH`)을 준다([테스트](../testing.ko.md)).
