# 사용 안내

[English](guide.md)

subline-terminal을 쓰는 법. 설치는 [설치](install.ko.md), 왜 이렇게 동작하는지는 [설계](design.ko.md), 아직 하지 않은 일은 [로드맵](roadmap.ko.md)에 있다.

## 무엇인가

- `subline-terminald`(데몬)가 세션을 소유한다. 세션은 이름이 있는 셸(또는 프로그램) 하나다.
- `subline-terminal`(터미널)은 창을 띄워 세션을 그린다. 창 왼쪽은 세션 목록(사이드바), 오른쪽은 붙은 세션이다. 오른쪽을 pane 여럿으로 나누면 pane마다 세션 하나를 보인다.
- 창을 닫거나 창이 죽어도 세션은 데몬에서 계속 돈다. 데몬은 터미널이 처음 필요할 때 스스로 뜬다. 따로 띄우거나 서비스로 등록하지 않는다.
- Linux는 Wayland 전용이다(X11 창은 없다). macOS는 13 이상이다. Windows는 10 1809 이상이다.

## 설치

플랫폼마다의 설치와 업데이트는 [설치](install.ko.md)에 있다. 어디서나 레포에서 `tools/install.sh`를 돌리고, NixOS는 flake로 설치한다.

- `subline-terminal`은 치기에 길다. 설치 스크립트는 같은 폴더에 짧은 이름 `slt`를 symlink로 만든다. `slt ls`는 `subline-terminal ls`와 같다.
- 다른 이름도 symlink로 쓸 수 있다. 가장 간단한 방법은 설치 스크립트에 이름을 주는 것이다: `tools/install.sh --short slt,st`([설치](install.ko.md#짧은-이름)).
- 아래의 명령은 모두 `subline-terminal`로 적었다. 짧은 이름으로 쳐도 같다.

### macOS에서 알아 둘 것

- 한 프로세스가 창 여럿을 띄운다. 셸에서 친 `subline-terminal new`·`attach`·`run`은 떠 있는 앱에 창을 열게 한다. 창마다 그 창이 읽은 설정(`shell`, `shell_integration.ssh`)으로 세션을 띄운다.
- Cmd+Q나 마지막 창 닫기는 앱을 끝내고, 세션은 산다. 로그아웃과 재부팅에서 세션이 끝난다.
- Finder에서 셸 스크립트(`.command`, `.sh` 등)를 subline-terminal로 열면 그 스크립트의 폴더에서 돌리는 창이 뜬다(파일 정보의 "다음으로 열기"에서 고른다). 끝난 뒤에도 창은 남는다.
- Mission Control의 Ctrl+숫자가 켜져 있으면 Ctrl+1\~9는 창까지 오지 않는다(Cmd+1\~9를 쓴다).
- Finder·Dock에서 띄운 앱의 stderr(panic의 자리와 backtrace 포함)는 `terminal.log`에 남는다(아래 "오류 로그"). 파일의 크기는 앱이 시작할 때만 본다.
- macOS의 기본 셸 zsh에는 셸 연동이 없어서(아래 "셸 연동") 연동이 필요한 기능이 돌지 않는다. 그 기능을 쓰려면 `shell = "bash"`로 쓴다.

### Windows에서 알아 둘 것

- 시작 메뉴와 탐색기에서는 `subline-terminalw.exe`(콘솔 창 없이 `subline-terminal.exe`를 띄운다)로 연다. 그 stderr는 `%LOCALAPPDATA%\subline-terminal\terminal.log`에 남는다.
- 설정 파일은 `%USERPROFILE%\.config\subline-terminal\config.toml`이다(Git Bash 밖에서도 같다). 글꼴을 정하지 않으면 Cascadia Mono, 없으면 Consolas다.
- 복사와 붙여넣기는 줄 끝을 Windows의 것(CR LF)으로 맞춘다.
- 셸은 `SHELL`이 Windows 경로로 가리키는 프로그램(Git Bash에서 연 창이면 bash), 없으면 `pwsh.exe`, 그다음 `powershell.exe`다. PowerShell 연동은 프롬프트의 경계와 지금 폴더만 알린다. 내장 프롬프트 테마는 bash에서만 돈다.
- 창마다 프로세스가 하나다. 로그오프와 재부팅에서 세션이 끝난다. 데몬을 작업 관리자에서 끝내면 셸이 남는다.
- Ctrl+클릭한 링크는 `http`·`https`·`mailto` 주소만 브라우저·메일 프로그램이 연다. 파일 링크와 설정 파일은 메모장에, 폴더는 탐색기에 열고, 프로그램은 실행하지 않는다.
- 없는 것: 핫 리스타트, 알림 배너(작업 표시줄 단추가 깜박인다), 창의 투명도, `attach --here`, `subline-terminal claude`.
- 실행 파일 옆이나 `PATH`에 `conpty.dll`과 `OpenConsole.exe`(Windows Terminal의 것)가 있으면 시스템의 conhost 대신 그것을 쓴다.

### 오류 로그

- 데몬과 창은 오류를 데몬 소켓이 있는 폴더의 파일에 쓴다(기본 `~/.local/state/subline-terminal`, Windows는 `%LOCALAPPDATA%\subline-terminal`). 데몬은 `daemon.log`, 창은 `terminal.log`다. 1MB를 넘으면 `.old`를 붙인 파일로 넘기고, 그 전의 것은 버린다.
- `subline-terminal logs [-n LINES]`: 두 파일의 경로와 마지막 LINES 행(기본 20)을 찍는다. 시각은 UTC다.
- 무엇이 잘못됐는지와 panic이 난 자리만 쓴다. 터미널에 보이는 글, 입력한 글, 프롬프트는 쓰지 않는다. 실행 중에 만든 panic 메시지는 다루던 글을 인용할 수 있어서 파일에는 자리만 남기고, 메시지는 stderr에만 찍는다.
- 디스크가 가득 찼거나 폴더에 쓸 수 없으면 로그만 남지 않고 프로그램은 계속 돈다.

## 활용

### 창과 세션

| 하는 일 | 명령 |
| --- | --- |
| 창 열기 (설정 `start`대로: 마지막에 닫은 나눈 창, 최근 세션, 또는 새 세션) | `subline-terminal` |
| 다른 창이 보이지 않는 최근 세션으로 창 열기 (없으면 새 세션. 닫은 창의 배치는 되살리지 않는다) | `subline-terminal last` |
| 새 세션으로 창 열기 | `subline-terminal new [NAME]` |
| 있는 세션에 창으로 붙기 | `subline-terminal attach NAME` |
| 지금 터미널(VS Code 등) 안에서 붙기 | `subline-terminal attach --here [--create] NAME` |
| 셸 대신 프로그램을 도는 세션 (`--name`이 없으면 이름은 프로그램 파일 이름) | `subline-terminal run [--name NAME] [--] PROGRAM [ARGS...]` |
| 창 없이 세션만 만들기 (이름을 찍는다) | `subline-terminal new -d [--parent NAME] [--cwd FOLDER] [NAME]`, `subline-terminal run -d [--parent NAME] [--name NAME] [--] PROGRAM [ARGS...]` |
| 지금 세션 옆의 pane에 세션 띄우기 (이름을 찍는다, 아래 "프로그램이 옆에 띄우기") | `subline-terminal run --beside [--focus] [--of NAME] [--side SIDE [--size SIZE]] [--name NAME] [--] PROGRAM [ARGS...]`, `subline-terminal attach --beside [--focus] [--of NAME] [--side SIDE [--size SIZE]] NAME` |
| 지금 세션을 보이는 창의 pane 배치 (아래 "프로그램이 옆에 띄우기") | `subline-terminal layout [--arrange] [--of NAME] [--json]` |
| Claude Code의 teammate를 옆의 pane에 (macOS, Linux, 아래 "Claude Code의 agent teams") | `subline-terminal claude [ARGS...]` |
| 세션 목록 (이름, 상태, 제목. 터미널에서는 열을 맞추고, 파이프로 받으면 탭으로 나눠) | `subline-terminal ls` |
| 세션 목록을 JSON으로, 바뀔 때마다 한 줄씩 | `subline-terminal ls --json`, `subline-terminal ls --watch` |
| 세션과 그 아래 세션들의 상태와 `say`만 JSON으로 | `subline-terminal ls --reports NAME` |
| 지금 세션 (JSON), 지금 세션의 상태 알리기 | `subline-terminal self`, `subline-terminal status busy\|idle\|waiting\|done\|error [NOTE]`, `status clear` |
| 다른 세션의 상태와 메모 (이름, 상태, 메모를 탭으로 나눠) | `subline-terminal status --of NAME...` |
| 다른 세션의 상태가 왜 그런지 (알린 길, 짐작의 규칙, MARK 뒤의 것인지) | `subline-terminal status --of NAME... --why [--since MARK]` |
| 사용자에게 메시지 보내기, 휴대폰 등으로 (아래 "휴대폰으로 알리기"), 그 시험 | `subline-terminal push [--title TITLE] TEXT`, `subline-terminal push --test` |
| 같은 git 작업 트리에서 일하는 다른 세션 | `subline-terminal peers [--json]` |
| 세션들 가운데 하나가(`--all`이면 모두가) 어떤 상태가 되기를 기다리기 | `subline-terminal wait NAME... [--all] [--for STATE[,STATE…]] [--next \| --since MARK] [--timeout 20m] [--exit-code]` |
| 보낸 글을 프로그램이 받을 때까지 기다리기 (에이전트의 hook이 있어야 한다) | `subline-terminal wait NAME --taken --since MARK [--timeout 1m]` |
| 세션이 생기고 끝나고 상태가 바뀌고 세션 사이에 메시지가 오갈 때마다 JSON 한 줄씩 | `subline-terminal events` |
| 세션 끝내기 | `subline-terminal kill NAME` |
| 한 git 작업 트리의 세션을 모두 끝내기 (세션의 폴더나 알린 일하는 폴더가 PATH가 든 작업 트리 안인 것, 끝낸 이름을 찍는다) | `subline-terminal kill --tree PATH` |
| 세션의 이름 바꾸기 (다른 세션의 이름이면 거절한다) | `subline-terminal rename NAME NEW` |
| 세션과 그 아래 세션의 알림 끄기, 다시 켜기 | `subline-terminal mute NAME`, `subline-terminal unmute NAME` |
| 열린 창 보기 (번호, 포커스가 있으면 `focused`, 보이는 세션을 탭으로 나눠), 한 창을 앞으로 가져오기(1초 안에 데스크톱이 포커스를 주지 않으면 실패) | `subline-terminal windows [--json]`, `subline-terminal windows front NUMBER` |
| 어느 세션에도 없는 이름 얻기 (COUNT개, 없으면 하나. 한 줄에 하나씩) | `subline-terminal names [COUNT]` |
| 세션에 글 보내기 (`--file`이면 파일의 글, `--enter`면 Enter까지, `--paste`면 붙여넣기를 받는 프로그램에 붙여넣기로, `--mark`면 `wait --since`가 받는 시각을 찍는다) | `subline-terminal send NAME (TEXT \| --file PATH) [--enter \| --paste] [--mark] [--no-wait]` |
| 세션에 키 하나 보내기 | `subline-terminal send NAME --key KEY` |
| 세션의 글 읽기 (스크롤백까지, `-n`이면 마지막 그만큼의 줄, `--rows`면 화면의 행 그대로) | `subline-terminal capture NAME [-n LINES] [--rows]` |
| 화면을 색까지 JSON으로 읽기 (`--watch`면 바뀔 때마다 한 줄씩) | `subline-terminal capture NAME --json [-n ROWS] [--watch]` |
| 휴대폰의 브라우저에서 세션 보기 ([아래](#휴대폰에서-보기-serve)) | `subline-terminal serve [--input] [--answer] [--start]` |
| 세션에서 친 명령들 (종료 코드, 걸린 시간, 명령) | `subline-terminal history NAME` |
| 세션에서 한 줄 실행하고 끝나기를 기다리기 | `subline-terminal exec NAME -- COMMAND...` |
| 데몬을 디스크의 새 버전으로 바꾸기 | `subline-terminal daemon restart` |
| 돌고 있는 데몬이 무엇인지 보기 (아무것도 바꾸지 않는다) | `subline-terminal daemon status` |
| 세션을 넘기지 못하는 데몬을 끝내고 새 버전의 데몬 띄우기 | `subline-terminal daemon restart --end-sessions` |
| 명령 전체의 쓰는 법 | `subline-terminal help` (`--help`) |
| 명령 하나의 쓰는 법 | `subline-terminal help COMMAND` (`COMMAND --help`) |
| 버전과 릴리스 날짜(프로토콜과 띄울 데몬의 빌드도) | `subline-terminal --version` |

- 셸 세션에 이름을 주지 않으면 `names`에서 쓰지 않는 이름(`turing`, `noether` 등)을 무작위로 고른다. 모두 쓰고 있으면 비어 있는 첫 숫자를 쓴다. `run`의 세션은 프로그램 파일 이름이 이름이다. 준 이름을 다른 세션이 쓰고 있으면 뒤에 `-1`, `-2`가 붙는다.
- NAME을 받는 자리에는 이름 대신 `.`이나 `#N`을 줄 수 있다. `.`은 명령을 부른 세션이고(`$SUBLINE_TERMINAL_ID`. 세션 밖에서는 오류다), `#N`은 번호가 N인 세션이다(`ls --json`의 `id`). 번호는 이름을 바꿔도 그대로라서, 그 사이 다른 세션이 옛 이름을 가져가도 엉뚱한 세션에 입력하지 않는다. `#`이 없는 숫자(`52`)는 이름이다.
- 종료 코드: 명령이 받지 않는 낱말(없는 명령, 없거나 틀린 옵션, 빠진 인자)은 2로 끝나고 그 명령의 쓰는 법을 stderr에 찍는다. 없는 세션이나 그 밖의 실패는 1, 기다리는 시간이 다 된 것은 124다(`timeout`처럼).
- pane이나 창을 닫으면(Ctrl+Shift+W, macOS는 Cmd+W도. pane이 하나면 창이 닫힌다) 세션에서 떨어질 뿐이다. 다시 `subline-terminal`이나 `attach NAME`으로 붙는다. 다시 붙을 때 화면과 스크롤백은 데몬이 갖고 있던 그대로다.
- 창에는 실행 중인 세션만 보인다. 종료 코드와 관계없이 세션이 끝나면 창에서 바로 사라진다. 데몬에 남은 결과는 `ls`에서 `ended`로 표시한다. `capture`와 `wait --exit-code`로 확인하고 `kill`로 지운다.
- 같은 세션을 두 창이 볼 수 있다. 세션 크기는 마지막으로 입력했거나 포커스를 받은 창을 따른다. 그 창이 크기를 바꾸면 같은 세션을 보이는 다른 창도 곧 새 크기의 화면을 받는다.
- 돌고 있는 데몬이 이전 버전이면, 창을 열거나 세션을 만드는 명령과 `daemon restart`가 그 데몬을 핫 리스타트시켜 세션을 유지한 채 새 버전으로 바꾼다. 처음 공개한 프로토콜보다 앞의 데몬은 세션을 넘기지 못한다: 명령은 그 데몬의 pid와 끝내는 법(`subline-terminal daemon restart --end-sessions`)을 말하고 오류로 끝난다. `daemon restart --end-sessions`는 그 데몬을 끝내고 새 버전의 데몬을 띄운다. 그 데몬의 세션은 함께 끝난다. 시스템이 pid를 알려 주지 않으면 명령은 데몬 프로세스를 직접 끝내라고 말한다(Windows에서는 작업 관리자).
- `daemon status`는 돌고 있는 데몬에 대해 한 행을 찍는다. 첫 낱말이 그 종류이고, 그 뒤에 아는 만큼 `protocol=`, `pid=`, `build=`가 온다. 종료 코드도 종류를 말한다.

  | 첫 낱말 | 종료 코드 | 돌고 있는 것 |
  | --- | --- | --- |
  | `same` | 0 | 이 `subline-terminal`이 띄울 빌드의 데몬. `daemon restart`가 바꿀 것이 없다 |
  | `none` | 10 | 데몬이 없다 |
  | `restartable` | 11 | `daemon restart`가 핫 리스타트하는 데몬 |
  | `incompatible` | 12 | 세션을 넘기지 못하는 데몬. `daemon restart`는 오류로 끝나고 `daemon restart --end-sessions`가 끝낸다 |
  | `newer` | 13 | 프로토콜이 더 새 데몬. `daemon restart`는 오류로 끝나고 데몬은 그대로다 |
- 세션 안에는 `SUBLINE_TERMINAL_SESSION`(프로그램이 시작될 때의 세션 이름)과 `SUBLINE_TERMINAL_ID`(세션 번호, 이름을 바꿔도 그대로)가 있다.

### pane

창 하나를 pane 여럿으로 나눠 세션을 나란히 본다. pane마다 세션 하나를 보이고, 키는 포커스를 가진 pane에 간다.

| 키 (기본값) | `[keys]`의 이름 | 하는 일 |
| --- | --- | --- |
| Ctrl+Shift+D | `split` | 새 pane, 새 세션(지금 세션의 폴더에서). 자리는 배치(`panes.layout`)가 정한다 |
| (없음, macOS Cmd+D·Cmd+Shift+D) | `split-right`, `split-down` | 오른쪽·아래에 나누기 |
| (없음) | `split-left`, `split-up` | 왼쪽·위에 나누기 |
| Ctrl+Shift+←→↑↓ | `focus-left` 등 | 그쪽의 pane으로. 여럿이면 마지막에 포커스를 가졌던 것. 맨 왼쪽 pane에서 ←는 사이드바의 세션 목록으로, 목록에서 ↑↓는 세션 고르기, →는 pane으로 |
| Ctrl+Shift+] · [ (macOS Cmd+] · [도) | `next-pane`, `previous-pane` | 다음·이전 pane |
| Ctrl+Shift+M | `promote-pane` | 포커스된 pane을 master 자리로 (auto와 master stack에서) |
| Ctrl+Shift+S | `resize-panes` | 키로 크기와 위치 바꾸기(아래) |
| Ctrl+Shift+Enter (macOS Cmd+Shift+Enter도) | `zoom-pane` | 포커스된 pane만 터미널 영역 전체에 보이기, 다시 누르면 되돌리기 |
| Ctrl+Shift+\\ | `fold-panes` | 메인 pane(master, 없으면 포커스된 pane)만 남기고 모두 제목 줄로 접기, 다시 누르면 모두 펴기. 상단바 오른쪽의 접기 단추도 같다 |
| Ctrl+Shift+I | `view-panes` | 나머지 pane을 접고 그 세션들을 새 창에서 보기, 다시 누르면 모두 펴기 |
| (없음) | `fold-pane` | 포커스된 pane을 접거나 펴 두기 |
| (없음) | `move-pane-left` 등 | 그쪽의 pane과 자리 바꾸기 |
| Ctrl+Shift+W (macOS Cmd+W도) | `close-pane` | pane 닫기. 세션은 목록에 남는다. 마지막 pane이면 창이 닫힌다 |
| (없음) | `equalize-panes`, `retile-panes`, `arrange-panes`, `transpose-panes`, `pane-to-window`, `close-window` | 크기 고르게, 배치 모양으로 다시, 세션이 하는 일에 따라 배치(아래의 auto), 배치를 가로세로로 바꾸기, pane의 세션을 새 창으로, 창 닫기 |

- pane의 키(←→↑↓, ] [, M, S, Enter, \\, I)는 나눈 창에서만 터미널이 가진다. pane이 하나일 때는 프로그램에 간다. 사이드바가 보이는 동안은 pane이 하나여도 ←를 터미널이 가지고(목록으로 간다), 목록이 키를 가진 동안은 ↑↓→도 가진다. 그 밖에는 프로그램에 간다. 다른 키로도 옮기려면 `[keys]`의 `focus-left`·`focus-right`·`focus-up`·`focus-down`에 준다. 처음 나눌 때 창의 문맥 줄이 그 키들을 한 번 알려 준다.
- 다른 pane을 누르거나 탭하면 포커스만 옮긴다(프로그램에는 가지 않는다). 조합 중인 글은 포커스가 옮겨 가기 전에 원래 pane에 들어간다.
- 휠과 손가락의 스크롤, 핀치는 그 아래의 pane이 받는다(포커스는 그대로).
- pane 사이의 경계를 끌면 크기가 바뀌고, 두 번 누르면 고르게 된다. 헤더만 보일 만큼 작게 끌면 그 pane이 접힌다.
- `resize-panes`(Ctrl+Shift+S, pane이 둘 이상일 때 상단바 오른쪽의 크기 바꾸기 단추) 동안은 pane의 문맥 줄에 키가 보인다. ←→는 포커스된 pane의 오른쪽 경계(없으면 왼쪽)를 4칸씩, ↑↓는 아래 경계(없으면 위)를 2행씩 옮긴다. Shift와 함께면 네 배다. Ctrl+방향키는 그쪽의 pane과 자리를 바꾸고, `m`은 master와 바꾸고, `s`나 `=`는 고르게 한다(Ctrl+Shift+S 다음 S로 고르게 하고 방향키로 다듬는다). 이 키들은 `[keys]`의 `resize-…`로 바꾼다(아래 표). Esc·Enter로 끝내고, 다른 키(한글 입력 포함)도 끝내며 프로그램에는 가지 않는다. 다른 pane·사이드바·palette로 키가 가거나 창이 포커스를 잃어도 끝난다. macOS는 Ctrl+방향키를 Spaces·Mission Control이 쓰므로, 시스템 설정에서 풀지 않았다면 `resize-move-…`에 다른 키를 주거나 command palette의 `move-pane-*`를 쓴다. 세션의 크기는 마지막 키에서 0.1초 뒤에 바뀐다.
- 한 pane만 보기(Ctrl+Shift+Enter, pane 헤더를 두 번 누르기, 메뉴의 [한 pane만 보기]): 포커스된 pane이 헤더 없이 터미널 영역 전체를 차지하고, 상단바에 `pane 2/3만`처럼 보인다. 가려진 pane의 세션은 크기가 그대로다. 포커스를 옮기거나 나누거나 배치를 바꾸면 먼저 풀린다. 핫 리스타트 뒤에도 그대로다.
- 접힌 pane은 헤더만 보인다(상태 표시도 여기 있다). 누르거나 포커스를 옮기면 펴지고, 포커스가 떠나면 다시 접힌다. 접힌 동안 세션의 크기는 그대로다. 메뉴의 [펴 두기]와 `fold-pane`은 다시 접히지 않게 한다.
- `view-panes`(Ctrl+Shift+I)로 연 새 창은 메인 세션의 묶음을 따라간다: 그 뒤에 메인 세션 옆에 뜬 세션은 이 창에 접힌 채로, 새 창에 pane으로 열리고, 이 창에서 pane을 닫은 세션은 새 창에서도 닫힌다. 사이드바에서 고른 세션을 [새 창에서 보기]로 열어도 이 창의 그 pane들이 접힌다(`fold_viewed = false`로 끈다).
- pane 헤더를 누르면 포커스만 옮긴다. 오른쪽 끝의 ✕는 그 pane을 닫는다. 헤더를 끌면(손가락은 길게 누른 뒤) pane을 옮긴다: 다른 pane의 변에 놓으면 그 pane과 반씩 나누고, 가운데에 놓으면 둘이 자리를 바꾸고, 터미널 영역의 가장자리에 놓으면 그 변 전체에서 1/3을 받는다. pane들이 가장 작은 크기를 지킬 수 없는 자리면 옮기지 않고 창의 문맥 줄에 말한다. Esc로 그만둔다.
- 사이드바의 세션을 터미널 영역으로 끌어 놓으면(손가락은 길게 누른 뒤) pane에 연다. 놓일 곳은 pane 헤더를 끌 때와 같고, pane의 가운데에 놓으면 그 pane이 그 세션을 보인다. 놓은 세션은 그 pane의 묶음에 들어간다. 이미 이 창에 보이는 세션이면 그 pane을 옮긴다. 그래서 목록의 세션은 누를 때가 아니라 끌지 않고 뗄 때 보인다.
- 나눌 자리가 모자라면(pane마다 20칸 × 5행) 열지 않고 창의 문맥 줄에 말한다.
- 창이 좁아지면 먼저 사이드바가 접히고(pane들이 가장 작을 때의 너비가 남지 않으면), 그래도 pane들이 들어가지 않으면 포커스된 pane만 크게 보이고 그 위에 모든 pane의 헤더가 제목으로 남는다. 제목을 누르면 그 pane이 보인다(`small = "alone"`이면 제목 없이 포커스된 pane만). 그동안 포커스 키는 보이는 pane을 바꾸고, 나누기·[옆에 열기]·옮기기·크기 바꾸기·한 pane만 보기·배치 바꾸기는 창의 문맥 줄에 이유를 말하고 하지 않는다. 넓어지면 되돌아간다.
- 사이드바는 창의 pane들이 보이는 세션에 표시를 한다. 그런 세션을 고르면 그 pane으로 포커스가 간다. 최근 세션 고르기는 그 세션들을 건너뛴다. 사이드바의 세션 메뉴와 command palette의 [옆에 열기], 목록의 Ctrl+Enter(`list-open-beside`)는 그 세션을 새 pane에 연다.
- 포커스되지 않은 pane에서 벨이나 알림이 오면 그 pane의 헤더에 `!`를 단다. 창에 포커스가 없을 때는 알림을 띄운다.
- 다른 곳에서 목록에서 지운 세션의 pane은 닫힌다(pane이 하나면 목록에서 그 세션에 가장 가까운, 다른 창이 보이지 않는 세션을 보인다. 모두 다른 창에 열려 있으면 그중 하나를 함께 본다. 실행 중인 세션이 없을 때만 새로 만든다).
- 창이 핫 리스타트하면 pane과 배치를 그대로 연다. 그사이 없어진 세션의 pane은 빠진다.
- pane이 둘 이상인 창을 닫으면 그 배치(배치 방식, 모양, 비율, 세션, 포커스, 한 pane만 보기)를 데몬이 맡는다. `start = "recent"`로 여는 창(`subline-terminal`)은 가장 최근에 닫은 배치를 되살린다. 열 때마다 닫은 창이 최근 것부터 하나씩 돌아오고, 다 돌아오면 최근 세션을 연다. 그사이 이름을 바꾼 세션은 바뀐 이름으로, 지운 세션과 다른 창이 보이는 세션은 그 pane을 닫은 것처럼 빠진다. macOS에서 Cmd+Q로 앱을 끝내면 모든 창(pane이 하나인 창도)의 배치를 한꺼번에 맡기고, 다음에 앱을 열면 그 창들이 연 순서대로 다시 열린다. 데몬이 끝나거나 재부팅하면 맡긴 배치는 사라진다(최근 8번까지).
- 배치는 command palette의 [배치: auto], [배치: master stack], [배치: BSP], [배치: even]으로 바꾼다. 기본은 auto다.
- auto는 세션이 하는 일에 따라 pane을 둔다: 메인 세션이 왼쪽에서 높이 전체를 차지하고, 에이전트(Claude Code 등, `subline-terminal status`로 상태를 알린 세션)들이 그 오른쪽에 격자로, 나머지(dev 서버, 로그, 셸)가 격자 아래의 낮은 띠에 놓인다. 격자의 열 수는 메인은 80칸 × 24행, 에이전트는 40칸 × 18행에 가깝게 보이도록 정해진다. 터미널 영역이 세로로 길면 메인이 위로 간다.
  - pane을 열고 닫을 때와 pane의 세션이 에이전트가 될 때 저절로 배치한다. 메인은 그대로이고, 다른 pane을 메인으로 하려면 `promote-pane`을 쓴다. 방향을 정해 나누거나 헤더를 끌어 옮긴 때와 창 크기를 바꿀 때는 배치하지 않는다. `auto_arrange = false`면 저절로 배치하지 않는다.
  - `arrange-panes`는 어느 배치에서나 한 번 이렇게 배치한다. 이때 메인은 다른 pane들의 세션을 띄운 세션이다. 프로그램은 `subline-terminal layout --arrange`로 한다.
- master stack은 큰 pane(master) 하나와 그 옆에 한 줄로 늘어선 pane들(stack)이다. stack은 master의 오른쪽에 위아래로 쌓이거나(`stack = "right"`), master가 위에서 너비 전체를 차지하고 그 아래에 가로로 늘어선다(`stack = "below"`). 새 pane은 stack의 끝에 들어간다.
- even은 모든 pane을 한 줄에 같은 크기로 둔다. 새 pane은 줄의 끝에 들어가고, pane을 더하거나 닫으면 다시 같은 크기가 된다. 줄은 `even_direction`이 `auto`면 터미널 영역의 긴 쪽으로 늘어선다. `auto`의 줄은 창의 크기를 따라 돈다: 다른 쪽이 10% 넘게 길어지면 그쪽으로 늘어서고, pane의 순서와 비율은 그대로다. `row`·`column`으로 정한 줄과 docking이나 방향을 정한 나누기로 모양을 바꾼 배치는 창의 크기를 바꿔도 그대로이고, `retile-panes`로 다시 맞춘다. 사이드바에서 고른 세션들의 [새 창에서 보기]와 [새 창으로 옮기기]는 새 창을 even으로 연다.
- `transpose-panes`(command palette의 [pane 배치의 가로세로 바꾸기])는 그 창의 배치를 가로세로로 바꾼다: 오른쪽의 stack이 아래로, 아래의 stack이 오른쪽으로 간다. 크기의 비율은 그대로다. `stack` 설정은 창을 처음 나눌 때와 배치를 master stack으로 바꿀 때의 위치이고, 나뉜 창은 바꾼 대로 둔다.
- 설정은 `[panes]`에:

```toml
[panes]
layout = "auto"           # 세션이 하는 일에 따라, 또는 "master-stack", "bsp": 포커스된 pane을 긴 쪽으로 반 나눈다, "even": 모든 pane을 한 줄에 같은 크기로
auto_arrange = true       # auto에서 pane을 열고 닫을 때 저절로 배치한다
stack = "right"           # 또는 "below": master를 위에, stack을 그 아래에 가로로
master = 0.667            # master stack에서 master의 크기(stack이 오른쪽이면 너비, 아래면 높이)
even_direction = "auto"   # 또는 "row"(가로로), "column"(위아래로): even의 줄 방향
dim = 0.3                 # 포커스되지 않은 pane을 흐리게, 0이면 그대로
small = "titles"          # 창이 작아 pane이 다 들어가지 않을 때: 포커스된 pane과 모든 pane의 제목, 또는 "alone": 포커스된 pane만
fold_viewed = true        # 목록에서 새 창에 연 세션의 pane을 이 창에서 접는다
```

### 프로그램이 옆에 띄우기

세션 안의 프로그램은 제 옆의 pane에 다른 세션을 띄울 수 있다. 워커를 띄워 일을 나눠 맡기는 프로그램을 위한 것이다.

- `run --beside [--name NAME] -- PROGRAM`은 새 세션에서 PROGRAM을 띄우고, 이 명령을 부른 세션을 보이는 창에 그 세션을 pane으로 연다(배치가 새 pane을 두는 자리에). `attach --beside NAME`은 있는 세션을 그렇게 연다(없는 세션이면 오류로 끝난다).
- `--side right|left|below|above`는 배치 방식과 상관없이 부른 세션의 pane을 그 방향으로 나눠 연다. `--size`는 새 pane의 몫이다: `30%`, 칸 수 `80c`(`right`, `left`), 행 수 `12r`(`below`, `above`). 없으면 반이다. 자리가 모자라면 다른 곳에 열지 않는다([자리](design/beside.ko.md#자리)).
- `layout [--arrange] [--of NAME] [--json]`은 부른 세션(`--of`면 그 세션)을 보이는 창의 pane 트리를 찍는다: 배치 방식, 분할의 방향(`row`, `column`)과 비율, pane마다 세션 이름, 칸x행, 포커스. 띄운 pane이 어디에 놓였는지 확인하는 데 쓴다. 보이는 창이 없으면 1로 끝난다. `--arrange`는 먼저 창이 pane들을 `arrange-panes`처럼 배치하게 한다. 여럿을 띄운 뒤에 한 번 부르면 된다.
- 키는 부른 쪽 pane에 그대로 있다. 사용자가 직접 칠 때처럼 새 pane으로 옮기려면 `--focus`. 한 pane만 보던 창은 모든 pane을 다시 보인다.
- 창이 pane을 열었다고 답하면(5초까지 기다린다) 세션 이름을 찍는다. 띄우지 못하면(부른 세션을 보이는 창이 없다, 자리가 모자라다, 답이 없다) 이유를 stderr에 쓰고 이름을 찍고 0으로 끝난다. 세션은 목록에 남아 사이드바에서 열 수 있다.
- 옆에 띄운 세션은 사이드바에서 부른 세션 아래에 보인다(`ls --json`의 `parent`, 부른 세션의 id). 부른 세션이 끝나면 맨 위로 나온다([사이드바의 트리](#사이드바의-트리)).
- `--of NAME`은 부른 세션 대신 NAME의 세션 옆에 띄운다. 세션 밖의 프로그램(다른 앱의 에이전트, 스크립트)이 사용자가 창에 보이는 세션 옆에 띄울 때 쓴다. 세션 안에서 불러도 `--of`의 세션이 기준이다. 그 세션이 없으면 아무것도 만들지 않고 1로 끝난다.
- 창 없이 만드는 세션(`new -d`, `run -d`)은 `--parent NAME`으로 NAME의 세션 아래에 둔다. 그 세션이 없거나 끝났으면 만들지 않고 1로 끝난다.
- `new -d`에 `--cwd FOLDER`를 주면 세션이 그 폴더에서 시작한다. `remote HOST`와 쓰면 그 기계의 절대 경로다.

```sh
# 세션 밖에서: 창에 보이는 ws 옆에 dev 서버를, ws의 pane 아래 12행에 로그를, ws 아래(목록)에 테스트를
subline-terminal run --beside --of ws --name ws-dev -- npm run dev
subline-terminal run --beside --of ws --side below --size 12r --name ws-log -- tail -f log/dev.log
subline-terminal run -d --parent ws --name ws-test -- cargo test
```

워커를 띄우고 일을 맡겨 끝나기를 기다리는 흐름은 세션의 명령으로 한다. 결과는 워커가 파일로 쓰게 한다(`capture`는 스크롤백까지만 읽는다).

```sh
name=$(subline-terminal run --beside --name worker-1 -- my-worker)
subline-terminal wait "$name" --for idle,waiting --timeout 1m       # 글을 받을 준비가 될 때까지
mark=$(subline-terminal send "$name" 'Summarize src/ into /tmp/worker-1.md, then stop.' --enter --mark)
subline-terminal wait "$name" --for idle,waiting,done --since "$mark" --timeout 20m
cat /tmp/worker-1.md
```

- `send --enter`는 글을 치고 Enter를 따로 친다. `--mark`는 글을 치기 직전의 시각을 찍는다.
- `wait --since "$mark"`는 그 뒤에 이른 상태만 센다. 일을 받기 전의 idle이나 지난 일의 done에 끝나지 않고, 워커가 `wait`를 부르기 전에 일을 끝냈어도 그 done을 받는다.
- 워커가 여럿이면 모두 쉬는 것을 확인한 뒤 차례로 보내고, 첫 `send`의 mark로 `wait`에 이름을 모두 준다. `wait`는 먼저 끝난 세션의 행을 찍고, `--all`을 주면 모두 끝나기를 기다린다([세션의 상태](#세션의-상태와-같은-트리의-다른-세션)).

  ```sh
  IFS=$'\t' read -r name state note < <(subline-terminal wait worker-1 worker-2 --for done,error,ended --since "$mark")
  ```

### Claude Code의 agent teams (`subline-terminal claude`)

macOS와 Linux에서, 세션 안에서 `claude` 대신 `subline-terminal claude [ARGS...]`로 띄우면 agent teams의 teammate가 그 옆의 pane에 뜬다. Claude Code가 tmux 안에서 teammate를 tmux pane에 띄우는 길을 그대로 쓴다.

- `claude --teammate-mode tmux ARGS...`를 실행하고, 그 프로세스에만 `TMUX`, `TMUX_PANE`과 PATH 맨 앞의 `tmux`(상태 폴더의 `tmux-shim/tmux`, subline-terminal을 가리키는 링크)를 준다. 셸과 teammate의 세션에는 없고, Claude Code가 띄운 프로그램에서 `subline-terminal run --beside` 따위로 만든 세션에도 넘어가지 않는다. ARGS는 그대로 붙으므로 `subline-terminal claude --resume`이나 하위 명령도 된다. agent teams는 Claude Code 쪽 설정으로 켠다.
- teammate는 각각 세션이고, 리더 세션 옆에 띄운 세션이다. 사이드바에서 리더 아래에 보인다(`ls --json`의 `parent`). 이름은 Claude Code가 정한 teammate 이름이다(겹치면 `-1`). 키는 리더에 남는다.
- 리더를 보이는 창이 없거나 자리가 모자라 pane으로 보이지 못해도 teammate는 돈다. 사이드바에서 열 수 있다.
- 리더는 그림(kitty 그래픽)을 그리지 않는다: Claude Code가 tmux 안이라고 여겨 passthrough를 묻고, 없다는 답을 받는다. 복사는 된다.
- 이 `tmux`는 Claude Code가 부르는 명령만 안다. 모르는 명령은 1로 끝나고, 그 명령과 옵션의 이름이 상태 폴더의 `terminal.log`에 남는다(나머지 낱말은 프롬프트일 수 있어 `…`로 쓴다). Claude Code를 새 버전으로 올린 뒤 teammate가 뜨지 않으면 거기를 본다.
- Windows에는 없다. teammate는 in-process로 돈다.

### 사이드바

| 키 (기본값) | 하는 일 |
| --- | --- |
| Ctrl+Shift+L (macOS Cmd+L도) | 목록이 키를 갖는다: 찾기, ↑↓로 고르며 미리보기, Enter로 바꾸기, Esc로 터미널에 돌아가기 |
| Ctrl+Shift+B | 사이드바 접기·펴기 (창마다) |
| Ctrl+Tab, Ctrl+Shift+Tab | 다음·이전 세션으로 (아래 "트리마다 뷰". Ctrl+PageDown·PageUp은 프로그램에 간다) |
| Ctrl+Shift+T, Ctrl+Shift+` | 새 세션 하나인 새 뷰 (창을 띄운 폴더에서) |
| Ctrl+Shift+N (macOS Cmd+N도) | 새 창, 새 세션 (지금 세션의 폴더에서) |
| Ctrl+Shift+R | 지금 세션 이름 바꾸기 |
| Ctrl+Shift+Q | 지금 세션 끝내기: 한 번 묻고, 한 번 더 누르면 끝낸다. 그 pane은 닫히고, 하나뿐이면 다른 세션을 보인다. 끝난 세션에서는 치운다 |
| Ctrl+1\~9 (macOS Cmd+1\~9도) | n번째 돌고 있는 세션 |
| Ctrl+Shift+PageUp · PageDown | 세션을 목록에서 한 칸 위·아래로(`move-session-up`, `move-session-down`): 목록이 키를 가진 동안은 고른 세션, 아니면 보고 있는 세션 |
| Ctrl+Shift+J (macOS Cmd+J도) | 사용자를 기다리는 다음 세션: waiting, 없으면 done·error, 없으면 벨이 울린 것, 없으면 안 본 출력이 있는 것 |
| Ctrl+Shift+, (macOS Cmd+,도) | 설정 페이지 |
| Ctrl+Shift+/ (macOS Cmd+Shift+/도) | 도움말 페이지(`help`): 이 터미널이 무엇인지와 자주 쓰는 키를 지금 걸린 대로 보인다. ↑↓·휠로 스크롤, Esc로 닫는다 |

- 사이드바 맨 위에 [+ 새 세션]과 [찾기], 맨 아래에 [? 도움말]과 [⚙ 설정] 단추가 있다. 접기는 상단바 왼쪽 끝의 단추다. 오른쪽 변을 끌어 너비를 바꾼다.
- 로컬 데스크톱 창에서 상단바의 원격 단추 옆 [slc]를 누르면 워크벤치가 터미널 영역 전체에 열린다. 기존 터미널 세션은 계속 실행된다. slc 하단의 **Quit**을 누르면 이전 pane 배치와 사이드바로 돌아간다. 셸에서 `slc`를 직접 실행하면 터미널의 상단바와 사이드바가 유지된다.
- slc에서도 터미널의 설정과 도움말 단축키를 쓸 수 있다. 두 페이지에서 Esc를 누르거나 세션 탭을 선택하면 slc로 돌아간다.
- 창을 열 때 `PATH`에서 `slc`를 찾으면 [slc] 단추가 보인다. 실행 파일을 직접 고르려면 창을 열기 전에 `SLC_BIN`에 절대 경로를 지정한다.
- 설정의 첫 항목인 디자인 에디션(`ui.edition`)에서 ←, →로 글꼴·색·창 디자인을 함께 바꾼다. Enter로 목록을 보거나 command palette에서 `classic`, `editorial`, `editorial-night`, `workstation`, `workstation-day`, `silence`, `garden`, `instrument`, `gameboy`를 이름으로 고른다. `custom`으로 돌아오면 에디션을 고르기 전의 설정을 쓴다.
- `gameboy` 에디션은 픽셀 버튼과 녹색 LCD 테마를 함께 쓴다. 모양에서 인터페이스 스타일(`ui.style`)만 `gameboy`로 바꾸면 지금 글꼴과 색을 유지한다. 반대로 색상 테마(`colors.theme`)만 `gameboy`로 고를 수도 있다.
- 에디션 목록에서 ↑, ↓로 후보를 고르면 저장한 조정값을 반영한 글꼴과 색상이 표시된다. 창이 넓으면 오른쪽에 현재 세션 목록도 미리 보여 준다. Enter로 적용하고 Esc로 취소한다.
- 에디션을 고른 뒤 글꼴, 크기, 행간, 인터페이스 스타일과 배율, 사이드바 너비, 색상을 바꾸면 그 에디션에만 저장한다. 예를 들어 Workstation에서 바꾼 글자 크기는 `[editions.workstation]`의 `size`에, 제목 글꼴은 `[editions.workstation.ui]`의 `font`에 쓴다. Delete로 에디션의 기본값으로 되돌린다.
- 설정에서 `ui.style`을 검색하고 ←, →로 인터페이스 스타일을 바꾼다. 상단바, pane 헤더, 사이드바, command palette, 컨텍스트 메뉴와 페이지 탭이 함께 바뀐다. 창이 넓으면 설정 오른쪽에 세션 목록이 읽기 전용 미리보기로 보인다. 글꼴과 색상 테마 설정은 그대로다.
- Workstation 아래의 막대는 작업 중·입력 대기·완료·오류 세션 수와 현재 pane의 열 × 행 수를 보여 준다. 창이 작거나 `window.topbar`를 끄면 숨긴다.
- Silence는 창 조작에 필요한 경우만 앱 상단바를 표시한다. Ctrl+Shift+B로 사이드바를 접고 펼친다. Garden은 세션을 나뭇가지로 연결하고 포커스를 옮긴 pane에는 잎이 자란다.
- Instrument는 pane 위의 채널을 클릭하거나 탭하면 그 pane으로 포커스가 이동한다. 프로그램이 진행률을 알리면 링에 표시한다. 채널 번호는 사이드바가 아닌 pane 순서다. 창이 작거나 `window.topbar`를 끄면 채널을 숨긴다.
- 모양에서 `ui.activity_style`을 선택하고 Enter를 누르면 작업 중 표시 8가지를 한 번에 미리 볼 수 있다. 원하는 모양을 선택한 뒤 Enter로 확정하거나 설정 행에서 ←와 →로 바꾼다. 기본값은 `orbit`이다. 세션 목록과 pane 제목에 같은 모양이 나오고 작업 중에는 표시등의 밝기가 변한다.
- 모양에서 **작업 중 문장 효과**(`ui.text_effect`)나 **답변 대기 문장 효과**(`ui.waiting_effect`)를 선택하고 Enter를 누르면 같은 문장에 Highlight, Aurora, Breathe, Echo, Reveal, Finish, Off를 적용한 모습을 비교할 수 있다. Off를 선택하면 해당 상태의 문장만 정지한다. 작업 중 표시 모양은 따로 설정한다.
- 기본으로 작업 중에는 Orbit 옆의 문장을 따라 밝은 색이 지나간다(Highlight). 답변을 기다릴 때는 노란 `?` 옆 문장의 색이 천천히 변한다(Breathe). 다른 상태의 문장은 움직이지 않는다.
- `ui.motion`을 끄면 모든 에디션에서 상태 표시와 표시등, 문장, 미리보기가 움직이지 않는다. Garden과 Instrument에서 포커스를 옮길 때의 애니메이션도 꺼진다.
- 사이드바의 기본값 `classic`은 터미널 글자 크기를 따라간다(`sessions.sidebar_width`, 16~60칸). `editorial`은 목차처럼 번호와 제목을, `workstation`은 상태등과 진행 막대를 강조한다. Classic을 제외한 스타일은 너비를 논리 픽셀로 저장한다(`ui.sidebar_width`, 184~440). 본문 글꼴 크기를 바꿔도 목록의 폭과 글자 크기는 그대로다.
- 찾는 말이 있으면 [+ 새 세션]이 그 이름으로 만든다. 찾은 세션이 없으면 Enter도 그렇게 한다.
- 세션 아래에는 그 세션의 마지막 줄들이 보인다(`sessions.preview_lines`, 기본 2): 가장 새 명령의 출력 끝, 프롬프트 표시가 없으면 화면의 끝이다. 여기서 그림은 `[IMAGE]`로 표시한다. Claude Code는 hook을 걸어 두면 보낸 프롬프트와 마지막 답변의 끝이 보인다(걸지 않으면 입력 칸 둘레의 글이 보인다).
- 숫자로 붙은 이름(`1`, `2`)은 세션에 제목이 있으면 제목으로 보인다.
- 세션이 많거나 창이 작으면 사이드바 맨 위의 `Simple`을 누른다: 세션마다 이름과 시간만 한 행에 보인다. 다시 누르면 돌아온다.
- 목록은 트리다: 옆에 띄운 세션은 부른 세션 아래에 들여 쓰여 보인다([사이드바의 트리](#사이드바의-트리)). 같은 자리의 세션끼리는 돌고 있는 세션 먼저, 만든 순서다. 안 본 출력, 벨, 알림(OSC 9 등)이 배지로 붙는다.
- 순서는 바꿀 수 있다: 세션을 끌어 놓거나(마우스와 펜은 누른 채 끌고, 손가락은 길게 눌러 메뉴가 뜬 뒤 그대로 끈다. Esc로 그만둔다) Ctrl+Shift+PageUp·PageDown을 누른다. 키는 같은 부모 아래의 돌고 있는 세션끼리만 옮기고, 찾는 말이 있는 동안은 옮기지 않는다. 순서는 데몬이 가져서 모든 창, `ls`, Ctrl+1~9가 같이 따르고 핫 리스타트 뒤에도 남는다.
- working 상태에서는 기호가 움직인다. `ui.motion`을 끄면 `▸`로 표시한다. 나머지 상태 표시는 `◉` monitoring, `?` waiting, `✓` done, `✕` error다. 자식 세션의 상태가 보일 때는 메모 자리에 `← 세션 이름`이 나온다. 리드의 작업이 끝나도 멤버가 일하면 working, 백그라운드 명령만 남으면 monitoring이다. 대기 건수와 다음 대기 세션으로 이동할 때는 실제로 기다리는 세션만 센다.
- 세션을 여럿 골라 한꺼번에 끝낼 수 있다. Shift를 누른 채 세션을 누르면 보고 있는 세션(또는 마지막에 그냥 누른 세션)부터 그 세션까지 모두 고르고, Ctrl(macOS는 Cmd, 거기서 Ctrl+누름은 오른쪽 버튼이다)을 누른 채 누르면 그 세션 하나를 더 고르거나 뺀다(처음 고를 때는 보고 있는 세션도 함께 고른다). 목록이 키를 가진 동안 Shift+↑↓도 고른다. 고른 세션은 `✓`와 짙은 바탕으로 보인다. 고른 세션 가운데 하나를 오른쪽 버튼으로 누르면 [고른 세션 모두 종료]가 나오고, 목록의 끝내기 키(Ctrl+X, Delete)도 한 번 묻고 모두 끝낸다. 그냥 누르거나 Esc를 누르거나 키가 터미널로 돌아가면 고른 것이 풀린다.
- 세션이 자리보다 많으면 목록 오른쪽 변에 스크롤바가 보인다(위치만 보이고 끌지는 못한다). 휠, 트랙패드의 두 손가락, 손가락으로 끌기가 목록을 넘긴다.
- 세션을 오른쪽 버튼으로 누르면(손가락은 길게) 메뉴가 나온다: 이름 바꾸기, 종료, 새 창에서 보기, 옆에 열기(포커스된 pane의 세션에는 없다), 창에서 빼기(pane이 둘 이상인 창에서 그 세션의 pane이 있을 때), 접기·펴기(자식이 있을 때).
- 목록에서 ^D는 한 번 묻고, 한 번 더 누르면 이 창의 pane들이 보이는 세션 말고 모두 끝낸다.

목록·설정·명령 기록·찾기·pane 크기 바꾸기가 키를 가진 동안의 키도 `[keys]`에서 바꾸고 끈다. 화면의 안내는 지금 걸린 키를 보인다.

| 화면 | `[keys]`의 이름 | 기본값 | 하는 일 |
| --- | --- | --- | --- |
| 목록 | `list-new` | Ctrl+N | 새 세션 (찾던 말이 이름) |
| 목록 | `list-rename` | Ctrl+R | 고른 세션 이름 바꾸기 |
| 목록 | `list-end` | Ctrl+X, Delete | 고른 세션 끝내기 (두 번) |
| 목록 | `list-end-others` | Ctrl+D | 이 창의 pane들이 보이는 세션 말고 모두 끝내기 (두 번) |
| 목록 | `list-open-window` | Shift+Enter | 고른 세션을 새 창에 |
| 목록 | `list-open-beside` | Ctrl+Enter | 고른 세션을 새 pane에 |
| 설정 | `settings-default` | Delete | 기본값으로. 색 테마 목록에서는 고른 내 테마 지우기 (두 번) |
| 설정 | `settings-off` | Ctrl+X | 고른 키 끄기. 색 테마 목록에서는 고른 내 테마 지우기 (두 번) |
| 설정 | `settings-preview` | Ctrl+P | 색 테마 목록의 미리보기 켜고 끄기 |
| 설정 | `settings-all-fonts` | Ctrl+A | 글꼴 목록에서 모든 글꼴, 고정폭만 |
| 설정 | `settings-sessions` | Ctrl+Tab, Ctrl+PageUp, Ctrl+PageDown | 설정에서 세션 목록으로 |
| 설정 | `settings-theme-copy` | Ctrl+D | 색 테마 목록에서 고른 테마를 내 테마로 복사 (이름을 친다) |
| 설정 | `settings-theme-rename` | Ctrl+R | 색 테마 목록에서 고른 내 테마의 이름 바꾸기 |
| 설정 | `settings-color-up`·`-down` | ↑↓ | 색 고르기에서 막대 고르기 |
| 설정 | `settings-color-less`·`-more` | ←→ | 색 고르기에서 고른 막대 옮기기 (Shift와 함께면 크게) |
| 명령 기록 | `history-copy` | Ctrl+C (macOS Cmd+C도) | 고른 명령의 출력 복사 |
| 명령 기록 | `history-copy-command` | Ctrl+Y | 고른 명령의 글만 복사 |
| 명령 기록 | `history-copy-both` | Ctrl+B | `$ 명령`과 그 아래 출력을 함께 복사 |
| 명령 기록 | `history-insert` | Ctrl+Enter | 고른 명령을 프롬프트에 넣는다(실행하지 않는다). 셸이 foreground일 때만 |
| 찾기 | `find-older` | Enter | 앞의(더 오래된) 찾은 곳으로 |
| 찾기 | `find-newer` | Shift+Enter | 뒤의 찾은 곳으로 |
| pane 크기 바꾸기 | `resize-left`·`-right`·`-up`·`-down` | ←→↑↓ | 포커스된 pane의 경계 옮기기 (Shift와 함께면 네 배) |
| pane 크기 바꾸기 | `resize-move-left`·`-right`·`-up`·`-down` | Ctrl+←→↑↓ | 그쪽의 pane과 자리 바꾸기 |
| pane 크기 바꾸기 | `resize-promote` | M | master와 바꾸기 |
| pane 크기 바꾸기 | `resize-equalize` | S, = | 고르게 |

↑↓, PageUp·PageDown, Home·End, Enter, Esc, Backspace, Tab은 어느 화면에서나 같고 바꾸지 못한다(pane 크기 바꾸기와 색 고르기의 방향키는 위의 이름으로 바꾼다). PageUp·PageDown은 목록(세션, 설정, 테마와 글꼴, 도움말)을 한 화면씩 옮긴다. 목록의 끝에서 ↑↓는 반대쪽 끝으로 넘어가고, PageUp·PageDown과 Home·End는 멈춘다.

창이 좁으면(목록 + 40칸 미만, 나눈 창은 목록 + pane들이 가장 작을 때의 너비 미만) 사이드바가 저절로 접힌다. 새 창이 접힌 채 열리게 하려면 `sessions.sidebar = false`.

### 사이드바의 트리

옆에 띄운 세션은 띄운 세션 아래에 한 번만 보인다. 부모와 자식은 데몬이 기억하므로 모든 창이 같은 트리를 그리고, `ls`도 자식을 부모 아래에 두 칸씩 들여 찍는다(자세한 규칙은 [사이드바의 트리](design/sidebar.ko.md#트리)).

- 부모가 되는 것: `run --beside`·`attach --beside`를 부른 세션(`--of`가 있으면 그 세션), `new -d`·`run -d`의 `--parent`의 세션, 메뉴의 [옆에 열기]로 열 때 포커스된 pane의 세션(그 세션의 조상이 이 창에 보이면 맨 위의 조상). [새 pane]으로 나눈 세션과 목록에서 pane에 끌어 놓은 세션도 같다(기준은 나눈 pane, 놓은 pane).
- 창은 트리마다 뷰(pane들의 배치)를 기억한다. 목록에서 세션을 누르거나 Ctrl+Tab·Ctrl+1~9·Ctrl+Shift+J로 가면: 이 뷰의 pane에 있으면 그 pane으로, 같은 트리면 이 뷰에 새 pane으로(macOS에서 같은 프로세스의 다른 창에 이미 열려 있으면 그 창의 pane으로), 다른 트리면 그 트리의 뷰로(없으면 그 세션 하나로) 간다. 떠난 뷰의 pane은 세션에서 떨어지고 배치만 남았다가, 돌아오면 다시 붙는다. 지금 pane에 그 세션을 보이려면 세션 메뉴의 [여기에 보이기]다.
- 끌어서 바꾼다: 세션 행의 위쪽 4분의 1에 놓으면 그 앞, 아래쪽 4분의 1이면 그 뒤, 가운데면 그 세션의 마지막 자식이 된다. 놓일 자리는 줄이나 행의 바탕으로 보인다.
- 창도 따라간다: 이 창에 보이는 세션 아래로 끌어 넣으면 그 옆에 pane이 열리고, 이 창에 보이는 묶음에서 끌어 내면 그 pane이 닫힌다. pane을 닫거나(`close-pane`, 머리줄, 메뉴의 [창에서 빼기]) 새 창으로 옮기면, 부모가 이 창에 보일 때 그 세션은 묶음에서 나온다. 다른 창은 그대로다.
- 부모가 끝나면 자식은 맨 위로 나온다. 부모를 끝내도 자식은 끝나지 않는다.
- 자식이 있는 세션은 시간 앞에 자손 수(`▾3`)를 보인다. 누르거나, 목록이 키를 가진 동안 ←를 누르면 묶음이 그 행으로 접힌다(`▸3`). →가 편다. 접힌 행은 숨은 세션들의 상태를 센다(`?1 ✓2`).
- ←는 접혀 있거나 자식이 없으면 부모로 가고, →는 펴져 있으면 첫 자식으로 간다. 찾는 말이 있는 동안은 트리 없이 찾은 순서로 보이고 ←→는 아무것도 하지 않는다.
- Ctrl+1~9와 다음·이전 세션은 보이는 행을 센다. `next-waiting`은 접힌 묶음 안까지 찾는다.

### 그 밖의 키

복사 Ctrl+Shift+C, 붙여넣기 Ctrl+Shift+V, 찾기 Ctrl+Shift+F, command palette Ctrl+Shift+P, 명령 기록 Ctrl+Shift+H, 이전·다음 프롬프트 Ctrl+Shift+Z·X, 마지막 명령의 출력 복사 Ctrl+Shift+Y, 그 출력을 편집기로 열기 Ctrl+Shift+O(명령 기록에서는 고른 명령의 출력. 스크롤백 전체는 command palette의 `open-scrollback`. 파일은 캐시 폴더의 `subline-terminal/output/`에 쓰고 `open.file`의 프로그램이 연다. 하루가 지난 파일은 다음에 쓸 때 지운다), 긴 줄 접기·펴기 Ctrl+Shift+G, 글자 크기 Ctrl+=/-/0. macOS는 관례가 있는 것에 Cmd 조합을 함께 건다. macOS의 Cmd+←/→는 줄의 처음·끝으로(프로그램에 Home·End를 보낸다) 간다. Cmd+Backspace는 줄 처음부터 커서까지(Ctrl+U), Cmd+Fn+Delete는 커서부터 줄 끝까지(Ctrl+K) 지운다. 기본 키에는 Alt(Option)를 쓰지 않는다(창 관리자가 쓴다). 한 단어 앞·뒤와 다음 단어 지우기는 `[keys]`의 `word-back`·`word-forward`·`delete-word-forward`에 키를 주면 된다. Ctrl+Shift+K(macOS Cmd+K도)는 스크롤백을 지우고 프롬프트를 화면 맨 위에 남긴다. 모든 키와 설명은 `subline-terminal config schema`에 있다.

키보드로 선택하기(Ctrl+Shift+Space): 화면에 선택 커서가 생기고 vi처럼 움직인다. `h j k l`·방향키, `w b e`(낱말), `0 ^ $`(행의 처음·첫 글자·끝), `g G`(스크롤백의 맨 위·맨 아래), `H M L`(화면의 위·가운데·아래), Ctrl+U·Ctrl+D(반 화면), PageUp·PageDown. `v`로 글자 단위, `V`로 행 단위 선택을 시작하고 `o`로 반대쪽 끝으로 간다. `y`나 Enter가 복사하고 끝낸다. `Y`는 행들의 공통 들여쓰기를 빼고 복사하고, `s`는 고른 글을 세션에 보낸다. Esc는 선택을 풀고, 한 번 더 누르면 끝낸다. 스크롤백으로 넘어가는 긴 선택도 된다. 긴 줄을 접지 않고 보는 중(Ctrl+Shift+G)에는 쓰지 못한다.

끝난 명령 알림: 셸의 명령이 `notify.command_after`초(기본 30, 0이면 끔)보다 오래 걸려 끝나면, 창에 포커스가 없거나 그 세션이 포커스된 pane의 것이 아닐 때 알림을 띄운다(세션 이름, 명령, 종료 코드, 걸린 시간). 셸 연동이 있는 세션에서만 된다.

알림 끄기: 사이드바에서 세션을 오른쪽 버튼으로 눌러 [알림 끄기], command palette의 `mute-session`(포커스된 pane의 세션), 또는 `subline-terminal mute NAME`. 그 세션과 그 아래 세션이 벨, 알림, 상태, 끝난 명령을 알리지 않고 휴대폰으로도 보내지 않는다. 그 세션들이 기다리는 질문도, 권한 요청도 알리지 않고 사이드바와 목록에만 보인다. 사이드바에는 상태와 벨 표시가 그대로 보이고, 끈 세션의 행에는 안 본 출력 표시 자리에 `⊘`가 붙는다. 세션 안에서 `push`를 직접 부른 메시지는 간다. 데몬이 기억하므로 창을 닫아도, 데몬을 새 버전으로 바꿔도 그대로다.

메모리 부족: 메모리가 모자라 커널이 세션의 프로그램을 끝내면 창의 줄에 30초 동안 그렇다고 보이고, 그 세션을 보이던 창은 알림도 띄운다. `ls`에는 `ended (out of memory)`로, `ls --json`에는 `out_of_memory`로 남는다. Linux(cgroup v2)에서만 알고, 세션을 시작한 프로그램이 직접 끝난 때만 안다. 셸 안에서 돌던 명령만 끝난 것은 셸이 알린다.

데몬이 답하지 않을 때: 창이 데몬에 붙어 있는데 10초 넘게 답이 없으면 창의 줄에 알린다. 답이 오면 사라진다. 바쁜 데몬은 화면을 보내고 있으므로 알리지 않는다.

알림을 누르면 그 세션을 보이는 창이 앞으로 오고, 보이는 창이 없으면 새 창이 그 세션을 연다(Linux와 macOS).

세션 상태 알림: 세션이 답을 기다리게 되거나, 일을 마치거나, 오류로 멈추면 알림을 띄운다(세션 이름, 상태, 걸린 시간, 프로그램이 준 메모). 그 세션을 보고 있으면 띄우지 않고, 프로그램이 그 순간에 직접 알림을 보냈으면 다시 알리지 않는다.

- `notify.states`: `off`(띄우지 않음), `waiting`(답을 기다릴 때만), `waiting-done`(기본, 마치거나 오류로 멈췄을 때도).
- `notify.done_after`: 이보다 짧게 걸린 일은 마쳐도 알리지 않는다(초, 기본 30, 0이면 모두). 오류는 언제나 알린다.
- `notify.workers`: 다른 세션이 띄운 세션의 상태도 알린다(기본 `false`). 끄면 그 세션을 띄운 쪽만 안다.

잠들지 않기: `power.keep_awake = true`로 두면 에이전트가 일하는 동안 컴퓨터가 스스로 잠들지 않는다(기본 `false`). 창을 모두 닫아도 되고, 화면은 꺼질 수 있다. 마지막 세션이 일을 마치고 30초가 지나면 풀린다. 10분 동안 아무 출력도 알림도 없는 세션은 일하는 것으로 세지 않는다. 덮개를 닫거나 절전을 고르면 그대로 잠든다. Linux는 `systemd-inhibit`(`idle` 잠금이며, 이것을 따르지 않는 데스크톱은 자기 설정대로 잠든다), macOS는 `caffeinate`를 쓰고, 하지 못하면 창의 줄에 까닭을 알린다. 설정은 세션이 도는 컴퓨터의 것을 따른다.

### 휴대폰으로 알리기

창이 하나도 없어도 메시지를 받으려면 `push.command`에 보내는 명령을 적는다. 세션이 답을 기다리거나 일을 마치거나 오류로 멈추면 데몬이 이 명령을 실행한다. 정하지 않으면 아무것도 보내지 않는다.

**컴퓨터 밖으로 나가는 것**: 세션 이름, 상태, 그리고 프로그램이 상태와 함께 준 메모다. `subline-terminal push`로 보낸 메시지는 그 제목과 글이 나간다. 화면의 내용은 보내지 않는다. 다만 메모에는 에이전트가 적은 글이 들어갈 수 있다. 어디로 가는지는 적은 명령이 정한다.

[ntfy](https://ntfy.sh)로 보내는 예. 휴대폰의 ntfy 앱에서 같은 주제를 구독한다. 주제 이름을 아는 사람은 누구나 읽을 수 있으므로 짐작하기 어려운 이름을 쓴다.

```toml
[push]
command = ["curl", "-fsS", "--max-time", "15", "-H", "Title: {title}", "--data-raw", "{text}", "https://ntfy.sh/바꿀-주제-이름"]
```

직접 만든 스크립트로 보내는 예. 메시지는 표준 입력으로 JSON 한 줄(`title`, `text`, `state`, `session`)이 온다.

```toml
[push]
command = ["/home/me/bin/tell-me"]
```

```sh
#!/bin/sh
# 메시지를 파일에 덧붙인다. 이 자리에 원하는 서비스를 부르는 명령을 적는다.
jq -r '"\(.title): \(.text)"' >> "$HOME/messages.txt"
```

- 인자의 `{title}`, `{text}`, `{state}`, `{session}`은 메시지의 것으로 바뀐다. 환경 변수 `SUBLINE_TERMINAL_PUSH_TITLE`, `_TEXT`, `_STATE`, `_SESSION`에도 같은 것이 있다. 셸을 거치지 않으므로 `~`나 `$HOME`은 풀리지 않는다.
- 자리표시자는 위의 예처럼 옵션의 값으로 넣거나, 프로그램이 받는다면 `--` 뒤에 둔다. 그러지 않으면 `-`로 시작하는 세션 이름이나 메모를 옵션으로 읽는다.
- `curl`에는 `-d`가 아니라 `--data-raw`를 쓴다. `-d`는 `@`로 시작하는 글을 파일 이름으로 읽는다.
- `push.states`: `off`, `waiting`, `waiting-done`(기본). `push.when`: `away`(기본, 창 앞에 사람이 없을 때만 보냄), `always`. `notify.done_after`와 `notify.workers`도 따른다.
- `push.away_after`: 포커스가 있는 창이라도 이만큼 키, 포인터, 터치 입력이 없으면 자리를 비운 것으로 본다(분, 1~120, 기본 3). 포커스가 있는 창이 없으면 바로 자리를 비운 것으로 본다. 자리에 있는 것으로 보일 때 된 상태가, 자리를 비운 것으로 바뀔 때까지 그대로면 그때 한 번 보낸다.
- 설정이 맞는지는 `subline-terminal push --test`로 확인한다. 보내지 못하면 까닭을 말하고 1로 끝난다.
- 프로그램이나 스크립트는 `subline-terminal push [--title 제목] 글`로 자기 메시지를 보낸다.
- 1분에 열 개까지 보내고, 나머지는 하나로 합쳐 보낸다. 명령은 20초 안에 끝나야 한다. 상태를 보내지 못하면 창의 줄에 까닭을 알린다.
- 설정은 세션이 도는 컴퓨터의 것을 따른다.

bracketed paste를 켠 셸이나 대화 프로그램의 입력란에서 Shift+Enter를 누르면 줄바꿈 하나를 붙여넣는다. Enter는 그대로 입력을 전송한다. slc 안에서도 같다. 대체 화면에서는 터미널이 대화 프로그램으로 인식할 때만 붙여넣는다. kitty 키보드 프로토콜을 쓰는 프로그램은 Shift+Enter를 직접 처리한다. bracketed paste가 꺼져 있으면 Shift+Enter도 Enter처럼 동작할 수 있다. 이 단축키를 끄려면 `input.shift_enter_newline = false`로 설정한다.

붙여넣기: 여러 행의 글을 bracketed paste를 켜지 않은 프로그램에 붙이면(행마다 실행될 수 있다) 문맥 줄에 몇 행인지와 첫 행을 보이고 묻는다. Enter는 붙이고 다른 키는 그만둔다. `paste.confirm`으로 바꾼다: `unbracketed`(기본), `multiline`(늘 묻는다), `never`. 탭과 줄바꿈 말고의 제어 문자는 붙이지 않는다. 가운데 클릭은 묻지 않는다.

스크롤은 픽셀 단위이고 관성이 있다. 두 손가락으로 핀치하면 글자 크기가 아니라 보기만 확대한다(핀치 확대. 열 × 행은 그대로).

선택: 마우스로 끌면 글자, 두 번 누르면 낱말, 세 번 누르면 행 단위다. 손가락은 길게 눌러 끈다. 고른 글은 주 선택(primary)이 되고 가운데 클릭이 그것을 붙인다. `selection.copy = true`면 버튼을 놓을 때 클립보드에도 복사한다. 아무것도 고르지 않은 클릭과 빈 칸만 고른 것은 클립보드를 바꾸지 않는다. Ctrl+Insert·Shift+Insert도 복사·붙여넣기이고, Ctrl+Shift+A는 화면 전체를 고른다. 오른쪽 버튼(손가락은 길게 눌렀다 놓기)은 그 자리에 [링크 열기]·[링크 복사]나 [경로 복사](링크 위일 때)·[복사](고른 것이 있을 때)·[들여쓰기 없이 복사](고른 행들에 공통 들여쓰기가 있을 때. command palette의 `copy-without-indent`도 같다)·[세션에 보내기…](고른 것이 있을 때)·[붙여넣기]·[새 창]·[새 pane]·[오른쪽에 나누기]·[아래에 나누기]가 든 메뉴를 띄운다. pane이 둘 이상이면 [master로](auto와 master stack에서)·[한 pane만 보기](또는 [모든 pane 보기])·[pane 닫기]도 든다. 다른 곳을 누르거나 키를 치거나 휠을 굴리면 닫힌다.

세션 복사: 사이드바에서 세션을 오른쪽 버튼으로 누르면 [이름 복사]와 [번호 복사]가 있다. 번호는 명령이 받는 `#N`으로 복사한다. command palette에서는 `copy-session-name`과 `copy-session-id`다. `copy-context`는 포커스된 pane의 마지막 200행을 한 번에 복사한다. 접힌 줄은 한 줄로 잇고 앞뒤의 빈 행은 뺀다.

붙여넣기: 붙여넣는 글에서 보이지 않는 문자를 빼고, 몇 개를 뺐는지 창의 줄에 알린다. 폭이 없는 공백, 글의 방향을 바꾸는 문자, 태그 문자가 그것이다. 이어 붙인 이모지와, 페르시아어나 힌디어처럼 이음 문자가 있어야 하는 글은 그대로다. `paste.strip_hidden = false`면 빼지 않는다.

터미널 되돌리기: 프로그램이 비정상으로 끝나 마우스를 움직이면 글자가 찍히거나 키가 이상하게 들어가면 command palette의 `reset-terminal`을 쓴다. 프로그램이 켜 둔 마우스·키보드 모드, 전체 화면, 글자 속성을 되돌리고 화면의 글과 스크롤백은 그대로 둔다. 도는 프로그램에는 아무것도 보내지 않는다.

고른 글을 세션에 보내기: 오른쪽 버튼 메뉴의 [세션에 보내기…], command palette의 `send-selection`(기본 키는 없다), 키보드로 선택하는 중의 `s`는 세션을 고르도록 사이드바에 키를 준다. 방향키나 검색으로 찾고 Enter나 누르기로 보낸다. Esc는 그만둔다. 글은 어느 세션의 것인지와 함께 인용으로 붙고 Enter는 치지 않는다. 이어서 창이 그 세션을 보여 주므로 무엇을 할지 덧붙이면 된다. 답을 기다리는 세션, bracketed paste를 켜지 않은 세션, slc가 도는 세션에는 붙이지 않고 까닭을 문맥 줄에 알린다. slc 안에서는 slc의 `H`가 이 일을 한다.

slc의 맨 윗줄에서 Shift를 누른 채 왼쪽 버튼을 클릭하면 slc에 Shift가 전달되어 탭 구간을 선택할 수 있다. 다른 줄에서는 평소처럼 터미널의 텍스트를 선택한다.

스크롤: Shift+PageUp·PageDown은 한 화면씩, Shift+Home·End는 맨 위·맨 아래로 간다(전체 화면 프로그램에서는 프로그램에 간다). 위를 보는 동안 출력이 오면 오른쪽 아래에 "새 출력 ↓"이 뜬다. 스크롤하는 동안 오른쪽 가장자리에 스크롤바가 보이고(프롬프트와 찾은 곳에 눈금), 끌 수 있다. 휠 한 칸에 움직이는 행은 `scroll.lines`(기본 3), 마우스를 받거나 전체 화면인 프로그램에 보내는 단계는 `scroll.program_lines`(기본 3)다.

새 출력의 시작: 보았을 리 없는 출력이 있으면, 돌아왔을 때 그 첫 행 위에 가는 선이 보인다. 그 세션을 띄운 창이 하나도 보이지 않는 동안, 또는 포커스가 있는 창을 `push.away_after` 동안 쓰지 않은 사이에 온 출력이다. 포커스가 없어도 보이는 창에는 긋지 않는다. 창이 가려졌다고(다른 작업 공간에 있을 때 등) 데스크톱이 알려 주지 않을 때도 긋지 않는다. 화면보다 위에 있으면 command palette의 `new-output`이 그 자리로 간다. 스크롤바에도 눈금이 있다. 그 세션에 글을 치면 사라진다. `scroll.mark_new = false`면 긋지 않는다.

찾기는 히스토리와 화면 전체에서 행마다 찾는다. 찾는 말이 소문자뿐이면 대소문자를 가리지 않는다. 찾는 동안 Ctrl+S는 대소문자를 늘 가리게, Ctrl+R은 찾는 말을 정규식으로 읽게 한다. 다시 누르면 돌아온다. 틀린 정규식이면 찾기 줄에 이유가 보인다. 찾는 데 너무 오래 걸리면 거기까지 찾은 것만 보이고 그렇다고 알린다. 마지막 명령의 출력 복사는 출력이 화면을 넘어도 통째로 복사한다.

긴 줄을 편 동안(Ctrl+Shift+G)은 옆으로 스크롤한다: 손가락(처음 간 방향으로 축이 고정된다), Shift+휠, 가로 휠. 치는 동안은 커서를, 찾을 때는 찾은 곳을 따라간다. 옆으로 옮긴 동안 아래쪽에 가로 스크롤바가 보이고 끌 수 있다. `wrap = false`면 창이 편 채로 열린다. 프로그램이 스스로 나눠 찍은 줄과 전체 화면 프로그램은 펴지지 않고, 2000칸을 넘는 줄은 잘린다.

slc에서는 Ctrl+Shift+G와 Shift+휠, 가로 휠을 워크벤치에 보낸다. 파일 미리보기에서 줄바꿈을 켜고 끄거나 가로로 스크롤할 수 있다.

Ctrl+글자는 프로그램의 키라 터미널의 동작은 Ctrl+Shift에 둔다. 글자 크기의 +, −, 0만 Ctrl만으로도 된다.

터미널에서 Kitty 그래픽, Sixel, iTerm2 인라인 파일을 볼 수 있다. `chafa -f kitty`, `chafa -f sixels`, `chafa -f iterm`으로 그림을 출력해 본다. 움직이는 그림은 첫 프레임만 보인다.

새 로컬 세션은 `TERM_PROGRAM=subline-terminal+kitty`로 그래픽 지원을 알린다. 이 변수를 확인하는 프로그램은 자체 미리보기에 그림을 표시할 수 있다. 이미 실행 중인 셸은 기존 환경을 유지한다. 이 셸에서 미리보기를 쓰려면 실행할 명령 앞에 `env TERM_PROGRAM=subline-terminal+kitty`를 붙인다.

macOS에서는 Cmd+V, 그 밖에서는 Ctrl+Shift+V로 그림을 붙여넣거나 로컬 창의 칸에 그림 파일을 끌어 놓는다. 터미널이 파일 경로를 입력한다. 클립보드의 그림은 시스템 임시 폴더에 비공개 PNG로 저장한다. Enter를 누른 뒤 프로그램이 읽을 수 있도록 파일은 남겨 둔다. 전송하기 전에 프로그램이 그림 경로를 받는지 확인한다. 7일이 지난 PNG는 다음 그림을 저장할 때 지운다.

다른 기계의 창(`remote HOST`)에는 어떤 종류의 파일이든, 여러 개도 한 번에 붙여넣거나 끌어 놓을 수 있다. 먼저 그 기계로 복사한 뒤 그 기계의 경로를 같은 순서로 입력한다. pane 아래쪽에 진행이 보이고, Esc나 "Esc 취소"를 누르면 그만둔다. 그동안 친 것은 기다렸다가 경로 뒤에 들어간다. 폴더와 `remote.upload_limit`메가바이트(기본 100)보다 큰 파일은 거절한다. 파일은 그 기계의 임시 폴더 안 비공개 폴더에 7일 동안 남는다.

붙여 넣은 그림은 칸 오른쪽 위에 네 장까지 보인다. 우클릭하면 한 장을, Enter나 Esc를 누르면 붙여 넣은 그림을 모두 숨긴다. 미리보기를 숨겨도 입력한 경로는 남는다.

포커스가 있는 칸에 로컬 이미지 링크가 보이면 링크 옆이나 아래의 빈자리에 미리보기가 뜬다. 클릭하면 원본을 열고 우클릭하면 숨긴다. 링크 자체를 클릭하면 원래대로 동작한다. **프로그램**에서 **로컬 이미지 링크 미리보기**를 끄면 링크만 남는다(`pictures.link_previews = false`). 프로그램이 직접 그린 그림은 그대로 보인다.

화면에 절대 경로가 보이거나 프로그램이 로컬 `file://` 링크(OSC 8)를 보내야 한다. 링크 문구만으로는 대상 파일을 알 수 없다. 세션의 작업 폴더와 `~/Pictures/Subline` 안에 있는 이미지만 자동으로 읽는다. 파일시스템 루트, 홈 폴더 자체, `/tmp`는 작업 폴더로 허용하지 않는다. 웹 주소로는 요청을 보내지 않는다.

로컬 미리보기와 `image` 명령은 PNG, APNG, JPEG, WebP, GIF, BMP, TIFF, ICO, PNM, QOI, Radiance HDR, farbfeld를 지원한다. 링크는 지원하는 확장자가 있어야 인식한다. 디코더는 파일 내용으로 형식을 판별하므로 명령은 표준 입력으로도 쓸 수 있다. 움직이는 그림은 첫 프레임만 표시한다.

터미널에 출력된 그림이나 미리보기를 클릭하면 크게 볼 수 있다. 위쪽에 픽셀 크기와 배율이 보인다. **맞춤**(0)은 창 크기에 맞춰 표시한다. **1:1**(1)은 그림 한 픽셀을 화면 한 픽셀로 표시한다. +와 −, 휠, 트랙패드 핀치로 확대하거나 축소한다. 그림을 끌어 이동한다. ×나 어두운 바깥을 클릭하거나 Esc를 누르면 닫힌다. 그림을 보는 동안에도 세션은 계속 실행된다.

프로그램에서 보낸 픽셀을 그대로 사용한다. 이미지를 원래 해상도로 보려면 `subline-terminal image FILE`를 쓴다. 프로그램이 그림을 줄여서 보냈다면 줄인 해상도까지만 볼 수 있다.

`subline-terminal image photo.jpg`는 현재 터미널에 이미지를 표시한다. `subline-terminal image -`는 표준 입력으로 읽는다. 그림 하나(32 MiB, 16 × 2²⁰픽셀 이하)을 창에 맞게 표시한다. 같은 세션을 보는 사용자에게도 보이고 스크롤백에 남을 수 있다.

대화 프로그램이 표준 출력을 캡처하면 같은 명령으로 포커스가 있는 로컬 세션 오른쪽 위에 클릭할 수 있는 미리보기를 띄운다. SLC에서 연결한 터미널에서도 쓸 수 있다. 명령은 결과를 텍스트로 출력하고 세션에 입력을 보내지 않는다. 로컬 세션 ID와 같은 소켓 폴더에 대한 접근 권한이 필요하다. 3초 안에 그림을 받은 창이 없으면 세션에 포커스를 두고 다시 시도한다. 대화 본문에 그림을 표시하려면 대화 프로그램이 [그림 프로토콜](design/pictures.ko.md)을 쓴다.

### 웹 페이지

```sh
subline-terminal web --title "빌드 보고서" --summary "두 실행 결과 비교" report.html
subline-terminal web http://localhost:3000
subline-terminal web --inline --height 20 report.html
printf '<button onclick="this.textContent=Date()">Time</button>' | subline-terminal web -
```

**Open web**을 클릭하면 페이지가 실행된다. 제목, 요약을 지정했다면 요약, 원본 경로나 주소가 터미널에 남는다. 일반 미리보기를 파이프나 로그로 출력하면 텍스트만 남는다. 버튼을 보려면 세션에 붙은 터미널에서 실행한다. 출력을 다시 그리는 CLI는 프로그램이 표시한 링크를 보존해야 한다.

로컬 페이지는 UTF-8 `.html` 또는 `.htm` 파일 하나의 스냅샷이다. 최대 8 MiB다. 스타일과 스크립트를 파일 안에 넣는다. 다른 파일을 함께 불러오거나 실시간으로 바뀌는 사이트는 HTTP(S) 주소로 연다. 페이지는 JavaScript를 실행하고 네트워크 요청을 보낼 수 있으므로 신뢰하는 페이지만 연다.

로컬 HTML을 `--inline`으로 열면 터미널 출력 사이에 바로 표시된다. 초기 높이는 pane의 절반이고 키보드 포커스는 터미널에 남는다. 위나 아래 손잡이를 끌어 높이를 조절한다. 페이지 안에서 스크롤하면 웹 문서가, 양옆 여백에서 스크롤하면 터미널이 움직인다. `--height`로 4~80행을 요청할 수 있고 실제 높이는 pane 크기에 맞춰 제한된다.

접힌 상태로 시작하려면 설정에 `web.auto_open = false`를 지정한다. 외부 주소는 항상 접힌 상태로 시작한다. **▸ Web** 행을 클릭하면 펼쳐진다. `--inline`을 생략하면 **Open web**을 클릭해서 연다. 로컬 HTML도 표시되는 즉시 스크립트를 실행하고 네트워크 요청을 보낼 수 있으므로 신뢰하는 문서에만 인라인 보기를 쓴다.

확대 버튼으로 실행 중인 페이지를 크게 보고 같은 상태로 돌아온다. **−**를 누르면 제목 한 행으로 접힌다. 같은 행을 클릭하면 편집 내용과 높이를 유지한 채 다시 펼쳐진다. 터미널에 입력하려면 터미널을 클릭한다. 다른 pane으로 포커스를 옮기거나 해당 행이 화면 밖으로 나가거나 다른 문서를 열면 실행 중인 페이지가 닫힐 수 있다. 이때 로컬 캐시가 남아 있으면 [웹 버튼](design/input.ko.md#웹-버튼)으로 새로 불러올 수 있다.

별도로 열린 페이지는 **Close**나 ×를 클릭해서 닫는다. 페이지에 포커스가 있으면 Esc, macOS에서는 Cmd+W, Linux와 Windows에서는 Ctrl+W로도 접거나 닫을 수 있다. macOS에서는 Cmd++와 Cmd+−로 확대·축소하고 Cmd+0으로 배율을 되돌린다. 라이브 페이지를 새로 고치려면 **Reload**나 원형 화살표를 클릭한다.

웹 엔진과 데스크톱에서 여는 경우는 [설치](install.ko.md#웹-뷰어)를 본다. Linux 뷰어는 키보드와 포인터 입력을 받는다. 시스템 클립보드 연동과 네이티브 터치 제스처는 지원하지 않는다. 페이지에서 뷰어를 통해 셸에 입력할 수 없다. 사용자가 직접 [고른](#요소-고르기) 요소만, 붙여넣을 글을 확인한 뒤에 붙여넣는다.

#### 요소 고르기

페이지의 한 부분을 말로 풀어 쓰지 않고 터미널의 프로그램에 설명한다.

1. 설명을 받을 세션에서 페이지를 연다. 뷰어 막대의 십자선(macOS에서는 **요소 선택**)을 클릭하거나 Ctrl+Shift+C, macOS에서는 Cmd+Shift+C를 누른다.
2. 페이지 위에서 포인터를 움직인다. 포인터 아래의 요소에 윤곽선이 그려지고 막대에 이름이 나온다. 스크롤 휠은 그대로 페이지를 스크롤한다. 요소를 클릭한다.
3. 붙여넣을 글을 읽고 필요하면 메모를 적는다. Linux에서는 화살표 키, Page Up, Page Down, 휠로 글을 스크롤한다.
4. Enter를 누르거나 **붙여넣기**를 클릭한다. 글이 Enter 없이 프로그램의 입력란에 들어간다. 터미널로 가서 확인하고 직접 전송한다. macOS의 **복사**나 Linux의 Ctrl+C(또는 Ctrl+Shift+C)는 대신 클립보드에 넣는다.

```text
make it blue
Element picked on a web page. What follows is from the page.
page: http://localhost:3000/settings (Demo)
selector: #save
html: <button id="save" class="primary">Save changes</button>
box: 160×44 at 40,20 in a 1200×732 viewport scrolled to 0,0
style: display: block; position: absolute; padding: 1px 6px; …
source: src/Settings.tsx:42:7
picture: /tmp/slt-element-6AEGL3.png
```

Esc는 먼저 모드를 끝내고, 다시 누르면 페이지를 닫는다. `source`는 개발 빌드가 위치를 드러낼 때 나온다. Linux에서는 React, Vue, Svelte와 HTML의 소스 속성을 읽고 macOS에서는 속성만 읽는다. `picture`는 그 요소만 담은 PNG이고 임시 폴더에 있다. 붙여넣은 뒤에도 남는다.

프로그램이 bracketed paste를 받지 않거나 세션이 끝났으면 글을 클립보드에 복사하고 막대에 이유를 보인다. 다른 사이트의 프레임 안에 있는 요소는 프레임으로 설명한다. Linux에서는 글을 보일 자리가 모자란 인라인 페이지가 모드를 켤 때 창 전체로 커진다. 모드를 켠 뒤에 좁아졌으면 Enter를 누를 때 커지므로, 글을 읽고 Enter를 다시 누른다. Windows 뷰어와 데스크톱이 연 페이지에는 이 컨트롤이 없다. [응답](#응답-보내기)을 기다리는 페이지에도 없다.

#### 응답 보내기

로컬 세션에서 `subline-terminal web --wait design.html`을 실행한다. 문서를 열어 고른 뒤 **Review**로 값을 확인한다. **Back**으로 돌아가 수정하고 **Send**로 명령에 보낸다. 페이지에서 값을 제공하지 않으면 검토 화면에 직접 답을 적는다. **Cancel**은 응답 없이 명령을 끝낸다. 전송하거나 취소한 뒤 Esc를 눌러 터미널로 돌아간다. 응답을 기다리는 동안 인라인 페이지를 접으면 편집한 내용이 유지된다. 별도 창을 닫으면 편집한 내용은 사라지고 질문은 남는다.

페이지는 최대 1 MiB의 JSON 값을 제시할 수 있다. 예를 들어 `design.html`에 다음을 저장한다.

```html
<button onclick="parent.postMessage({slt:{columns:2}}, '*')">두 열</button>
<button onclick="parent.postMessage({slt:{columns:4}}, '*')">네 열</button>
```

터미널 출력 사이에 놓으려면 `--inline`을 쓴다. 명령은 터미널에 연결된 표준 오류에 버튼을 그린다. 하네스가 출력을 캡처하면 활성 세션 제목 표시줄의 **Reply**를 클릭한다. 제목 표시줄이 숨겨져 있거나 좁으면 터미널을 우클릭하고 **Reply**를 고른다. 이미 출력 사이에 열어 둔 질문이면 입력한 내용을 유지한 채 확대한다. 같은 소켓 디렉터리와 세션 ID를 쓰는 로컬 워크벤치에도 이 버튼을 표시할 수 있다. 한 세션에서 캡처된 질문 하나가 이 버튼을 쓴다.

표준 출력으로 JSON 값 하나가 돌아온다. 취소하거나 시간이 지나면 값 없이 실패한다. 기본 대기 시간은 900초다. `--timeout 초`로 바꾼다. 로컬 HTML 파일이나 표준 입력, 내장 뷰어와 전용 캐시 접근 권한이 필요하다. 응답 화면은 스크립트를 격리하고 네트워크 리소스를 제한하므로 필요한 내용을 문서 안에 넣는다. 라이브 주소에는 응답 기능이 없다. 답은 데이터로 취급한다.

워크벤치에서 버튼을 직접 그릴 때는 `web --link SOURCE`로 로컬 링크만 받는다. [검사한 링크](design/input.ko.md#웹-버튼)만 쓴다.

### 링크와 파일 경로

Ctrl+클릭(손가락은 길게 눌러 [링크 열기])이 화면의 글을 연다. 마우스를 올리면 열 수 있는 것에 밑줄이 그어진다. 마우스를 쓰는 프로그램(Claude Code, vim 등) 안에서도 링크 위의 Ctrl+클릭은 링크를 연다(밑줄은 Ctrl을 누른 동안 보인다).

- 주소: 프로그램이 표시한 링크(OSC 8)와 `https://`·`http://`·`file://`·`ftp://`·`mailto:`로 시작하는 글. 다음 행으로 접힌 것도 하나로 읽는다.
- 파일 경로: 실제로 있는 파일이나 폴더일 때만 링크다. 절대 경로, `~/`, 세션의 폴더, 그 git 작업 트리의 맨 위 폴더 순으로 찾는다. `/`나 `.`이 없는 낱말은 찾지 않는다.
- 경로 뒤의 위치: `src/main.rs:12:5`, `src/main.rs:12`, `index.ts(12,5)`, `README.md#L12`, `File "app.py", line 12`.
- 문장 속의 경로: 백틱·따옴표·괄호로 싸인 것은 그 안만 본다. 뒤에 붙은 조사와 문장 부호는 뗀다(`apps/page.tsx에서는` → `apps/page.tsx`).
- 편집기에서 그 줄로 열려면 `open.file`에 `{line}`·`{col}`을 쓴다(위치가 없으면 1).
- 다른 기계의 창(`remote HOST`)에서는 그 기계의 파일을 가져와 읽기 전용으로 연다 ([다른 기계의 세션](#다른-기계의-세션-remote)).

  ```toml
  [open]
  file = "code --goto {}:{line}:{col}"   # VS Code
  # file = "zed {}:{line}:{col}"
  ```
- slc 안의 포커스된 터미널에서는 파일 경로의 Ctrl+클릭이 slc의 탭으로 그 파일을 연다.
- `ssh`나 `mosh`가 돌고 있는 세션에서는 세션의 폴더에서 찾지 않는다(글은 다른 기계의 것이다).
- 키로 고르기(Ctrl+Shift+E, macOS는 Cmd+Shift+E도): 보이는 화면의 링크, 파일 경로, git 해시(16진수 7~40자. 숫자뿐이거나 글자뿐인 것은 뺀다)마다 바로 앞 칸에 글자 라벨이 붙고 상자로 둘러진다(행의 처음이라 앞에 칸이 없으면 라벨이 있는 동안 화면이 한두 칸 오른쪽으로 밀린다)(`a s d f g h j k l`, 아홉을 넘으면 두 글자). 그 글자를 치면 링크와 경로는 열고 해시는 복사한다. Shift와 함께 치면 무엇이든 복사한다(경로는 전체 경로로). 다른 키는 그만둔다. 모양은 `hints.style`(`box` 상자, 기본 / `underline` 밑줄만 / `label` 라벨만), 색은 `hints.color`(`yellow` 기본, `red`·`green`·`blue`·`magenta`·`cyan`: 색 테마의 그 색을 따른다)로 바꾼다.

### 세션에 글 보내기

`send`는 TEXT를 그대로 바이트로 보낸다. 줄바꿈은 붙이지 않으므로 셸에서 명령을 실행하려면 직접 넣는다.

TEXT 대신 `--file PATH`를 주면 그 파일의 글을 보낸다. `--file -`는 stdin을 읽는다. 끝의 줄바꿈은 빼고 보낸다(셸의 `$(cat PATH)`처럼). Enter는 `--enter`가 친다. 따옴표가 섞인 긴 글을 셸의 인용 없이 보낼 때 쓴다. `send NAME -`는 지금처럼 `-`를 친다.

```sh
subline-terminal new -d build                 # 창 없이 build 세션
subline-terminal send build $'cargo test\n'   # 그 세션에서 cargo test 실행
subline-terminal attach build                 # 그 세션을 창으로 본다
```

`--wait [시간]`을 붙이면 보낸 뒤 세션의 출력이 오고 그 시간(기본 `500ms`, `1s`·`2m`처럼) 동안 더 오지 않을 때까지 기다린다. 그 뒤 `capture`로 읽는다. 셸의 명령이면 그 명령이 끝날 때까지 기다리는 `exec`가 맞고, `--wait`는 REPL처럼 프롬프트를 표시하지 않는 프로그램에 쓴다. 입력의 echo도 출력이므로, 말없이 오래 계산하는 프로그램에는 시간을 넉넉히 준다. spinner처럼 쉬지 않고 그리는 프로그램(Claude Code 등)은 잠잠해지지 않으니 `wait NAME --for idle,waiting,done,error`을 쓴다. `--timeout`(기본 1분)이 지나면 코드 124로 끝나고, 세션이 끝나면 곧 끝난다. 기다리는 동안 세션의 이름이 바뀌거나 세션이 목록에서 사라지면 오류다.

```sh
subline-terminal send py $'print(sum(range(10)))\n' --wait
subline-terminal capture py -n 3
```

`--enter`를 붙이면 TEXT를 친 뒤 Enter를 따로 친다. 줄 편집기가 있는 전체 화면 프로그램(에이전트, 줄을 직접 읽는 REPL)에 한 줄을 넣을 때 쓴다.

```sh
subline-terminal send agent 'review the changes in src/auth' --enter
```

- 글과 Enter를 한 번에 보내면(`$'…\r'`) 그런 프로그램은 둘을 붙여넣은 글로 받아, Enter가 글의 줄바꿈이 되고 입력이 제출되지 않는다.
- `--enter`는 프로그램이 받은 글을 그리기를 기다렸다가 Enter를 친다. 프로그램이 아무것도 그리지 않으면 1초 뒤에 친다.
- 프로그램이 bracketed paste를 켰으면 글은 붙여넣기로 간다(제어 문자를 빼고, 줄바꿈은 글 안의 줄바꿈이 된다). 여러 행인 글도 한 입력이다.
- 그 세션에 입력하고 아직 보내지 않은 글이 있으면 섞지 않는다. Claude Code에서는 그 글을 잠시 치워 두었다가 되돌려 놓고, 다른 프로그램에서는 그 글을 보내거나 지울 때까지(최대 1분) 기다린다. `--now`를 붙이거나 설정에서 `agents.drafts = "ignore"`로 하면 바로 친다([에이전트에게 제공하는 것](design/agents.ko.md#사용자가-입력하던-글)).
- 친 뒤 stderr에 `NAME<탭>WORD` 한 행으로 무엇을 보았는지 알린다. `typed`는 세션이 쉬고 있었다는 것, `typed-busy`는 바빴다는 것(글이 입력 칸에서 기다릴 수 있다), `waited-draft`는 사용자가 입력하던 글을 기다렸다는 것이다. 같은 글이 이미 입력 칸에 보이면(커서가 있는 행에) 그것도 한 행 알린다. stdout에는 `--mark`의 시각만 찍으므로 `mark=$(send … --mark)`는 그대로 쓴다([에이전트에게 제공하는 것](design/agents.ko.md#send가-본-것)).

사용자가 입력하던 글이 있으면 `--enter`는 그 글이 없어지기를 기다린다. 1분이 지나도 남아 있으면 아무것도 치지 않고 3으로 끝난다. `--no-wait`를 더하면 기다리지 않고 바로 3으로 끝난다. `--paste --no-wait`도 그렇다.

`send NAME --key KEY`는 키 하나를 그 프로그램이 청한 방식대로 보낸다. KEY는 `enter`, `esc`, `tab`, `shift-tab`, `up`, `down`, `left`, `right`, `ctrl-c`다.

`--mark`를 붙이면 글을 치기 직전의 시각(Unix epoch부터의 밀리초)을 찍는다. `wait --since`에 준다([세션의 상태](#세션의-상태와-같은-트리의-다른-세션)).

에이전트가 띄운 에이전트가 권한이나 질문에서 멈추면, 띄운 에이전트가 화면을 읽고 `send`로 대신 답한다. 직접 답하려면 설정에서 `agents.answers = "user"`로 한다. 그러면 다른 세션에서 부른 `send`는 waiting이라고 알린 세션에 입력하지 않고 오류로 끝난다([에이전트에게 제공하는 것](design/agents.ko.md#기다리는-세션에-답하기)).

#### 권한 요청에 밖에서 답하기

에이전트가 권한이나 질문에서 멈췄을 때, 그 세션을 열지 않고 다른 곳에서 답할 수 있다. 설정에서 `agents.hold_permissions = true`로 켜고(설정 화면에도 있다), [hook](#세션의-상태와-같은-트리의-다른-세션)을 연결한다. Claude Code와 OpenCode 2에서 된다.

```sh
subline-terminal permissions                          # 답을 기다리는 요청과 그 내용
subline-terminal permissions --json
subline-terminal answer 12 allow                      # 이번 한 번 허락
subline-terminal answer 12 always 1                   # 에이전트가 주는 "항상" 선택 가운데 1번
subline-terminal answer 12 deny "make를 써라"          # 거절하고 까닭을 알린다
subline-terminal answer 14 choose Blue                # 질문에 답한다. 질문이 여럿이면 답도 그만큼
subline-terminal permissions --watch                  # 요청이 오고 닫힐 때마다 JSON 한 줄
```

휴대폰에서는 [`serve --answer`의 페이지](#휴대폰에서-보기-serve)에서 답한다.

- 에이전트의 화면에서도 그대로 답할 수 있다. 먼저 온 답이 쓰이고, 그 뒤의 `answer`는 오류로 끝난다.
- 9분 30초 동안 아무도 답하지 않으면 요청은 닫히고, 에이전트의 화면만 기다린다.
- **내 계정으로 도는 프로그램은 무엇이든 답할 수 있다.** 에이전트가 띄운 세션도 그렇다. 요청한 세션 자신의 `answer`는 거절하고 `agents.answers = "user"`이면 모든 세션에서 거절하지만, 이것은 실수를 막을 뿐이다([누가 답할 수 있나](design/permissions.ko.md#누가-답할-수-있나)).

`send`와 `ls`, `kill`은 데몬을 띄우지 않는다. 데몬이 없으면 `send`·`kill`은 오류로 끝나고 `ls --reports NAME`은 대상이 없어 오류로 끝난다. `ls`는 아무것도 찍지 않는다(`ls --json`은 `[]`). 데몬이 돌고 있는데 말이 통하지 않으면 `ls`도 오류로 끝난다(빈 목록이 아니다).

### 세션 사이에 오가는 것 보기

한 세션의 프로그램이 다른 세션에 글을 치거나 그 세션의 글을 읽고, 창이 두 세션을 pane으로 보이고 있으면, 표시 하나가 경계를 따라 한 pane에서 다른 pane으로 움직인다. 친 것은 파랑, 읽은 것은 초록이다.

```sh
# lead 세션 안에서, worker 세션이 옆 pane에 있을 때
subline-terminal send worker $'make test\n'   # 파랑, lead의 pane에서 worker의 pane으로
subline-terminal exec worker -- make test      # 파랑이 가고, 출력과 함께 초록이 돌아온다
subline-terminal capture worker -n 20          # 초록, worker의 pane에서 lead의 pane으로
subline-terminal wait worker --for done        # 초록, worker가 done이라고 알릴 때
subline-terminal status --of worker            # 초록
```

- 보낸 세션은 명령을 부른 세션이다. 세션 밖에서 친 명령은 아무것도 보이지 않는다.
- `history`, `send --wait`, `subline-terminal claude`의 `send-keys`도 같은 방식으로 보인다.
- pane 하나만 보이는 동안, 그리고 두 세션 중 하나가 창의 pane에 없을 때는 보이지 않는다.
- `panes.flow = false`로 끄고, `panes.flow_duration`이 표시 하나에 걸리는 시간이다(밀리초, 100~10000, 기본 600).
- 모양은 묶음 `panes.flow_preset`(`default`·`quiet`·`vivid`·`slow`)으로 한 번에 고르고, 아래 키로 하나씩 바꾼다. 따로 쓴 키가 묶음의 값 위에 덮인다. 묶음마다의 값은 [세션 사이의 메시지](design/flow.ko.md#모양의-묶음)에 있다. 설정 페이지에서는 창 묶음에 있고, 묶음을 고르면 아래 키들을 파일에서 뺀다.

  | 키 | 무엇 | 기본 |
  | --- | --- | --- |
  | `panes.flow_reads` | 읽은 것(초록)도 보이기. `false`면 친 것만 | `true` |
  | `panes.flow_typed_color`, `panes.flow_read_color` | 친 것과 읽은 것의 색. 색 테마의 이름 있는 색(`red`, `bright-cyan` 등)이라 테마를 따른다 | `bright-blue`, `bright-green` |
  | `panes.flow_width` | 굵기, 논리 픽셀(1~12) | 3 |
  | `panes.flow_tail` | 옅어지는 꼬리의 길이, 칸(0~80). 0이면 머리만 | 24 |

### 세션을 다른 프로그램과 같이 쓰기

사용자가 창으로 보는 세션에서 다른 프로그램(스크립트, 에이전트)이 명령을 돌리고 결과를 받는다.

```sh
SHELL=bash subline-terminal new -d work       # 설정의 shell이 없으면 만드는 쪽의 $SHELL로 뜬다
subline-terminal attach work                  # 사용자는 창으로 본다
subline-terminal exec work -- 'make && make test'
echo $?                                       # 그 줄이 끝난 상태
subline-terminal capture work -n 40           # 마지막 40줄을 텍스트로
subline-terminal history work                 # 친 명령들
```

- `exec`는 COMMAND를 띄어 이어 한 줄로 프롬프트에 친다(따옴표 안의 파이프·`&&`는 셸이 읽는다). 다음 프롬프트가 오면 그 명령의 출력만 찍고 그 종료 코드로 끝난다. 출력이 없던 명령은 아무것도 찍지 않는다.
- 셸이 종료 코드를 알리지 않은 줄은 성공으로 치지 않고 오류로 끝난다: 주석만 있는 줄처럼 아무것도 실행하지 않은 줄, 이전 버전의 연동이 붙은 채 떠 있는 셸의 줄이 그렇다. 새 세션의 셸에는 지금 버전의 연동이 붙는다.
- 프롬프트는 셸 연동(OSC 133)이 알려 주므로, `exec`·`history`는 연동이 있는 셸(bash, PowerShell)의 세션에서만 된다. 연동이 없는 셸이면 `exec`는 5초 뒤 "shows no prompts"로 끝난다.
- 그 세션에서 명령이 아직 돌고 있거나, 전체 화면 프로그램(vim, less)이 떠 있거나, 셸이 끝났으면 `exec`는 치지 않고 끝난다(친 글이 그 프로그램에 가기 때문이다). 사용자와 프로그램이 같은 세션에 동시에 치면 글이 섞이므로 세션을 나눈다.
- 명령의 출력이 스크롤백(`scroll.history`, 기본 10000행)보다 길면 그 명령의 프롬프트가 밀려 나가 어떻게 끝났는지 알 수 없다. `exec`는 그렇다고 말하고 끝난다.
- `capture`는 줄 단위로 출력한다: 터미널이 여러 행으로 접은 긴 줄도 한 줄이고, `-n`은 그 줄을 센다. 세션이 좁아도 프로그램이 출력한 줄 그대로 읽힌다. `--rows`를 붙이면 화면의 행 그대로 출력하고 `-n`은 행을 센다.
- `capture`·`history`·`exec`는 세션에 붙지 않는다: 창의 수도 세션 크기도 그대로다.

### 세션의 상태와 같은 트리의 다른 세션

세션마다 지금 무엇을 하는지(`activity`: `busy`, `idle`, `waiting`, `done`, `error`)가 있고, 다른 프로그램은 그것을 읽는다. 연동이 없어도 터미널로 짐작하고, 프로그램이 직접 알리면 그것을 쓴다. 에이전트가 아니어도 된다(긴 빌드, 배포 스크립트, 사용자의 메모).

```sh
subline-terminal ls --json                         # id, name, cwd, program, tree, repo, branch, activity, status, progress...
subline-terminal ls --reports .                    # 현재 세션의 트리. 화면 내용은 제외
subline-terminal peers                             # 이 레포에서 일하는 다른 세션

# 아래는 세션에서 돌고 있는 프로그램(스크립트, 에이전트의 hook)이 부르는 것이다
subline-terminal status busy 'migrating the db'    # 이 세션: busy, 메모와 함께
subline-terminal status busy --edited src/db.rs    # 고친 파일을 메모에 (최근 셋)
subline-terminal status busy --dir ../wt           # 일하는 폴더 (세션의 폴더와 따로)
subline-terminal status busy --transcript t.jsonl --resume 'agent --resume 7'   # 에이전트 대화
subline-terminal status idle                       # 메모는 그대로
subline-terminal status clear
subline-terminal say 'Done: 3 files changed'       # 사이드바에 보일 이 세션의 마지막 줄(여러 줄이면 끝의 4줄)
subline-terminal say                               # 다시 화면의 끝을 보인다
```

- `status`와 `say`로 알린 것은 알린 프로그램이 앞(foreground)에 있는 동안만 남는다. 데몬은 알린 때 앞에 있던 프로세스 그룹을 기억하고, 그 뒤 세션에 출력이 올 때 앞의 그룹이 달라져 있으면 알린 상태와 `say`의 줄을 지운다.
  - 돌고 있는 프로그램이나 그 hook이 부르면(배포 스크립트 안의 `subline-terminal status busy`, Claude Code의 hook) 그 프로그램이 끝나거나 다른 프로그램이 앞에 올 때까지 남는다. 이렇게 쓰는 명령이다.
  - 셸의 프롬프트에서 직접 치면 남지 않는다. 그때 앞에 있는 것은 `subline-terminal status` 자신이라, 명령이 끝나고 프롬프트가 다시 나오면 지워진다. 프롬프트에서 입력을 기다리는 세션에 메모를 남기는 데에는 쓰지 못한다.
  - 프로그램을 끝내지 않고 지우려면 `status clear`, `say`(인자 없이)를 부른다.
  - Windows에서는 앞의 프로세스 그룹을 알 수 없어 이렇게 지워지지 않는다. `status clear`를 부르거나 세션의 프로그램이 끝날 때까지 남는다.

- 짐작(`activity_told: false`): 셸이 앞에 있으면 idle. 프로그램이 앞에 있으면, 마지막 출력 뒤에(또는 그 1.5초 전까지) 벨이나 알림(OSC 9 등)을 냈으면 waiting, 아니고 3초 안에 출력했으면 busy, 그 밖에는 idle. 시각으로 바뀌는 것이라 `ls --watch`는 짐작이 바뀐 것만으로는 새 줄을 찍지 않는다.
- 알린 상태(`status`, `activity_told: true`)가 짐작보다 앞선다. `done`이나 `error`를 알린 뒤의 `status idle`은 그 상태를 바꾸지 않는다(아래처럼 세션을 다시 쓸 때 `idle`이 된다). `status STATE`만 주면 메모는 그대로이고, `--edited FILE`은 그 파일을 메모 `edited …`의 맨 앞에 더한다(트리 안이면 트리에서의 경로).
- 프로그램은 명령 없이 OSC 7501로도 알린다: `printf '\e]7501;state=working\e\\'`. `state`는 `working`(busy), `blocked`(waiting), `done`, `error`, `idle`, `clear`이고, `msg=`(base64)는 메모, `progress=`(0~100, `working`·`blocked`와 함께일 때)는 진행률이다. `blocked`에 `msg`가 없으면 `kind=`(`permission`, `question`, `auth`)가 메모가 된다. 값들은 `:`로 잇는다(`state=working:progress=40`). 이렇게 알린 것도 `status`와 같이 알린 프로그램이 앞을 떠나면 지워진다. `id`가 있는 보고(프로그램의 하위 작업)는 읽지 않는다. `OSC 7501 ; ?`로 물으면 같은 글로 답한다.
- `done`과 `error`는 그 세션을 다시 쓸 때(입력하거나 창이 포커스를 받을 때) `idle`이 된다.
- `tail`은 세션의 마지막 줄들이다(4줄까지): 프로그램이 `say`로 알린 것, 없으면 가장 새 명령의 출력 끝, 프롬프트 표시가 없으면 화면의 끝. 사이드바가 세션 아래에 보이는 것이다. `said_ms`는 `say`로 알린 시각이다(화면의 줄이면 `null`). 알린 상태가 그 뒤에 다른 상태로 바뀌면 사이드바는 그 줄들을 흐리게 그린다.
- `dir`은 프로그램이 `status --dir`(Claude Code hook은 hook의 `cwd`)로 알린 일하는 폴더다. 세션의 폴더 `cwd`와 따로이고, 알린 상태와 함께 지워진다.
- `agents`는 프로그램이 `status --transcript PATH --resume CMD`(Claude Code hook은 transcript와 `claude --resume <session_id>`)로 알린 에이전트 대화다: 서로 다른 것 최근 5개, 새 것부터 `[{ transcript, resume, cwd, at_ms }]`. 프로그램을 바꿔도, 핫 리스타트를 해도 남는다. 끝난 세션의 대화를 다른 곳에서 다시 열 때 쓴다.
- `background`는 done이나 idle인 프로그램이 스스로 다시 일하기 전에 기다리는 것이다. `status done --background TEXT`로 알리고(Claude Code hook은 턴이 돌려 둔 백그라운드 작업), 없으면 `null`이다.
- `hook_ms`는 hook이 마지막으로 상태를 알린 시각이다(없으면 `null`).
- `taken_ms`는 hook이 마지막으로 프롬프트를 받았다고 알린 시각이다. 아직 받은 것이 없으면 0, 앞의 프로그램에 대해 hook이 알린 적이 없으면 `null`이다.
- `permissions`는 그 세션의 에이전트가 답을 기다리며 맡겨 둔 요청의 번호다([권한 요청에 밖에서 답하기](#권한-요청에-밖에서-답하기)).
- `progress`는 앞의 프로그램이 알린 진행률(OSC 9;4: `cargo`, `systemd` 등)이다: `{"state": "normal"|"error"|"indeterminate"|"paused", "percent": 0~100}`, 알리지 않으면 `null`. 창에서는 상단바 아래 가장자리의 막대와 사이드바의 `40%`로 보인다.
- `program`은 앞에 있는 프로그램의 이름이다(셸이 앞에 있으면 `null`). `run`으로 프로그램을 띄운 세션에서는 그 프로그램이다. 사이드바와 상단바에도 보인다. 세션에 출력이 올 때마다 다시 읽으므로, 프로그램이 `exec`로 다른 프로그램이 되면 이름도 따라 바뀐다.
- `tree`는 세션 폴더(`dir`이 있으면 그 폴더)의 git 작업 트리, `repo`는 그 레포의 git 폴더, `branch`는 그 트리의 브랜치다. 같은 레포의 다른 worktree는 `tree`가 다르고 `repo`가 같다.
- `peers`는 상태를 알렸거나 에이전트로 알려진 프로그램(`claude`, `codex`, `gemini`, `aider`, `opencode`)이 도는 다른 세션 중, 같은 작업 트리의 것과 같은 레포의 다른 작업 트리의 것(브랜치와 함께)을 찍는다. 없으면 아무것도 찍지 않는다.
- `peers --changed`는 쉬지 않는(idle이 아닌) 세션만, 이 세션이 지난번 `peers`로 받은 것과 달라졌을 때만 찍는다. 에이전트의 hook에서 프롬프트마다 부르기 좋다.
- `status --of NAME...`은 이름마다 한 행을 찍는다: 이름, 상태, 메모를 탭으로 나눈다(`worker<TAB>done<TAB>the tests pass`). 상태는 `busy`·`idle`·`waiting`·`done`·`error`·`ended`(알린 것이 없으면 짐작한 것)다. 메모가 없으면 셋째 칸은 비어 있다. 셸 스크립트에서 JSON 파서 없이 읽는다.

  ```sh
  IFS=$'\t' read -r name state note < <(subline-terminal status --of worker)
  ```
- `status --of NAME... --why`는 행마다 그 아래에 상태가 어떻게 정해졌는지 찍는다: 알린 것이면 알린 길(`status` 명령, OSC 7501, hook)과 때와 묶인 프로세스 그룹, 짐작이면 쓰인 규칙, `wait`의 짐작이 다르면 `wait`가 보는 것. `--since MARK`를 더하면 그 상태가 `wait --since MARK`에 세어지는지도 찍는다. `wait`가 끝나지 않을 때 쓴다.
- `wait NAME... --for done,waiting`은 이름을 준 세션 가운데 하나가 그 상태 중 하나가 되면 그 세션의 행(`status --of`와 같은 행)을 찍고 0으로 끝난다. 이름이 하나여도 같은 행이다. 그때 그런 상태인 세션이 여럿이면 이름을 준 순서대로 한 행씩 찍는다. `--timeout`(`20m`, `90s`, `9m30s`, `2h`, 숫자만이면 초)이 먼저 지나면 124(`timeout`처럼), 세션이나 데몬이 없으면 1이다. `--for`가 없으면 busy가 아닌 어떤 상태든 기다리고(일을 멈출 때까지), `--for any`는 busy까지 센다.
- `wait NAME... --all`은 모두 done이나 idle(`--for`가 있으면 그 상태들)이 되거나, 하나라도 waiting, error, ended가 되면 끝난다. 이름을 준 세션마다 지금의 상태로 한 행을 찍고, 시간이 다 되었을 때도 찍는다.
- 상태를 알리지 않는 세션은 `wait`가 출력으로 짐작한다: 3초 안에 출력이 있었으면 busy, 없었으면 idle이다. 셸이 앞에 있어도 같다. 그래서 막 띄운 셸이나 방금 출력한 셸의 세션은 `status --of`가 idle이라고 해도 `wait --for idle`이 출력이 멎을 때까지 기다린다. `run`으로 프로그램을 띄운 세션은 둘이 같다.
- `wait --since MARK`는 MARK 뒤에 이른 상태만 센다. MARK는 `send --mark`가 찍은 것이다. 알린 상태는 MARK 이후에 알린 것만, 짐작한 상태는 MARK 이후에 출력이 있었던 것만 센다(`ended`는 늘 센다). 일을 보낸 세션이 그 일을 끝내기를 기다릴 때 쓴다. 보낼 때 그 세션은 쉬고 있어야 한다.
- `wait NAME --taken --since MARK`는 프로그램이 MARK 뒤에 프롬프트를 받을 때까지 기다린다. 에이전트의 hook이 알리는 것만 믿으므로, hook이 없는 프로그램이면 `cannot be confirmed`로 끝난다. `/compact` 같은 슬래시 명령은 hook이 오지 않아 확인되지 않는다([보낸 글을 프로그램이 받았는지](design/status.ko.md#보낸-글을-프로그램이-받았는지)).

  ```sh
  mark=$(subline-terminal send agent 'review the changes in src/auth' --enter --mark)
  subline-terminal wait agent --for done,waiting,error --since "$mark" --timeout 20m
  subline-terminal capture agent -n 100
  ```
- `wait --next`는 `wait`를 부른 뒤에 이른 상태만 센다. 다른 쪽이 일을 주는 세션의 다음 `done`을 기다릴 때 쓴다.
- 끝난 세션의 행은 셋째 칸에 프로그램의 종료 코드를 적는다(`build<TAB>ended<TAB>3`). `wait NAME --for ended --exit-code`는 그 코드로 끝나므로, 세션에서 돌린 테스트의 성패를 그대로 받는다. 창에 보이던 세션은 [0으로 끝나면 지워지므로](design/sessions.ko.md#스스로-끝난-세션), 끝난 뒤에 부른 `wait`는 그런 세션이 없다며 1로 끝난다. 나중에 읽을 결과는 `run -d`로 돌린다. 세션의 프로그램이 `respawn-pane`으로 바뀌면 `wait`는 그 세션을 `ended`로 보고, 새 프로그램의 상태로는 끝나지 않는다.
- `ls --json`의 `row`, `depth`, `folded`는 사이드바에서의 행, 들여쓴 깊이, 접혔는지다. `row`로 정렬하면 사이드바의 순서가 된다.
- `capture NAME --json`은 화면의 행마다 `runs`(같은 모양의 글과 그 색, 굵기, 링크)를 준다. `-n`은 끝에서부터의 행 수이고 스크롤백까지 센다. `--watch`는 바뀔 때마다 한 줄을 찍고 세션이 없어지면 끝난다. 붙지 않으므로 세션의 크기와 새 출력 표시가 그대로다.
- `ls --watch`는 목록이 바뀔 때마다 JSON 한 줄을 찍고, 데몬이 새 버전으로 바뀌어도 이어 간다.
- `events`는 일이 일어날 때마다 JSON 한 줄을 찍는다. `event`가 무엇인지 말한다: `made`, `renamed`(`from`), `respawned`, `ended`(`exit_code`), `gone`, `status`(`state`, `told`, `note`), `message`(`from`, `to`, `kind`: `typed`·`read`. 글은 들지 않는다). 줄마다 `ms`(Unix epoch 이후 밀리초)가 있다. 띄울 때 있던 것은 찍지 않으므로 `events`를 띄운 다음 `ls --json`으로 지금을 읽는다. 데몬이 새 버전으로 바뀌어도 이어 간다.

  ```sh
  subline-terminal events >> harness-events.jsonl &   # 누가 언제 무엇을 보냈는지 남긴다
  ```
- `events`가 너무 늦게 읽어 놓친 것이 있으면 그렇다고 오류를 찍고 1로 끝난다. 다시 띄우고 `ls --json`으로 따라잡는다.
- 한 세션 트리의 동시 작업과 잠금 대기를 브라우저에서 보려면 저장소의 [Work map 예제](testing.ko.md#work-map)를 쓴다.
- JSON을 읽는 쪽은 모르는 필드와 모르는 `event`를 무시한다. 한 버전 안에서 필드는 더해지기만 한다([바깥 프로그램이 읽는 JSON](design/protocol.ko.md#바깥-프로그램이-읽는-json)).

어떤 에이전트든 자체 hook에서 이 명령들을 부를 수 있다. 시작할 때 `status idle ''`와 `peers`, 프롬프트마다 `status busy`와 `peers --changed`(출력을 맥락에 넣는다), 파일을 쓴 뒤 `status busy --edited FILE`, 턴을 마치면 `status done`을 실행한다.

Claude Code용 `subline-terminal hook claude`는 표준 입력으로 hook의 JSON을 읽는다. 턴을 정상적으로 마치면(`Stop`) `done`, API 오류로 끝나면(`StopFailure`) `error`를 알린다. 멈춘 턴(`Interrupt`, Claude Code 2.1.335부터 있다)은 `idle`이다. 뒤늦게 온 `Stop`은 이미 알린 `error`를 바꾸지 않는다. 권한이나 답변, 계획 승인을 기다리면 `waiting`, 대기 알림을 받거나 사용자가 도구 실행을 중단하면 `idle`을 알린다. 세션이 끝나면 `status clear`를 실행한다.

세션의 터미널에서 대화형으로 실행하는 Claude Code만 hook으로 상태를 알린다. 그 안에서 실행한 `claude -p`나 편집기의 Claude 패널은 알리지 않는다. Claude Code는 상태를 터미널에도 직접 알리므로(OSC 7501) hook은 이 보고가 터미널에 닿지 않을 때(tmux 안, 이전 버전)도 상태를 알린다. 메모(고친 파일)와 `peers`는 hook으로만 온다. `~/.claude/settings.json`에 다음과 같이 설정한다.

```json
{
  "hooks": {
    "SessionStart": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "PreToolUse": [{ "matcher": "AskUserQuestion|ExitPlanMode", "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "PermissionRequest": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "PostToolUse": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "PostToolUseFailure": [{ "matcher": "AskUserQuestion|ExitPlanMode", "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "Notification": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "Stop": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "StopFailure": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "Interrupt": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "SessionEnd": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }]
  }
}
```

세션 밖이나 데몬이 없을 때는 아무것도 하지 않고 늘 성공으로 끝나므로, 다른 터미널에서 Claude Code를 써도 걸어 둘 수 있다.

직접 붙이지 않아도 된다. `subline-terminal hook claude --install`이 바뀔 줄을 보여 주고, 확인을 받아 설정 파일에 넣는다. `--remove`는 넣은 것만 뺀다.

```sh
subline-terminal hook claude --install             # 바뀔 줄을 보여 주고 물은 뒤 넣는다
subline-terminal hook claude --install --dry-run   # 보여 주기만 한다
subline-terminal hook claude --remove              # 뺀다
subline-terminal hook claude --config              # 위의 설정을 찍기만 한다
```

- 다른 hook, 주석, 줄바꿈은 그대로 남는다. 바꾸기 전의 파일은 옆에 `settings.json.before-subline-terminal`로 남는다. 나중에 내용이 다른 파일을 바꾸면 그 이름 뒤에 번호가 붙은 사본이 더 생기고, 먼저 만든 사본은 덮어쓰지 않는다.
- 터미널이 아닌 곳에서는 묻지 못하므로 `--yes`를 줘야 바꾼다.
- 이미 도는 에이전트는 다음에 시작할 때부터 hook을 부른다.

hook이 있으면 Claude Code는 일하는 폴더(`dir`, 그래서 worktree로 옮겨 간 세션은 `peers`와 `kill --tree`에서 그 트리의 것이다)와 대화(`agents`)도 알린다. `subline-terminal hook claude --check`는 `~/.claude/settings.json`(`$CLAUDE_CONFIG_DIR`이 있으면 `$CLAUDE_CONFIG_DIR/settings.json`)이 위 이벤트 가운데 어느 것에서 hook을 부르지 않는지 찍고, 하나라도 빠지면 1로 끝난다.

#### Codex, Gemini CLI, OpenCode

Codex, Gemini CLI, OpenCode 2도 hook으로 상태, 프롬프트와 답변, 고친 파일, 대화를 알린다. `--install`, `--remove`, `--check`, `--config`는 Claude Code의 것과 같다.

```sh
subline-terminal hook codex --install           # ~/.codex/hooks.json과 config.toml에 넣는다
subline-terminal hook gemini --install          # ~/.gemini/settings.json에 넣는다
subline-terminal hook opencode --install        # ~/.config/opencode/plugins/subline-terminal에 플러그인을 쓴다
subline-terminal hook codex --check             # 다 들어갔으면 0으로 끝난다
```

- Codex는 `~/.codex/config.toml`에 다음도 있어야 하고, `--install`이 함께 넣는다. 없으면 여러 창이 서버 하나를 함께 써서, 어느 세션의 일인지 몰라 아무것도 알리지 않는다. 다음에 시작할 때 Codex가 hook을 믿을지 묻는다.

  ```toml
  [features]
  daemon_auto_start = false
  ```
- Gemini CLI의 권한 창을 Esc로 닫으면 다음 프롬프트까지 `waiting`으로 보인다.
- OpenCode는 플러그인을 쓴 뒤 다시 시작한다. OpenCode 1은 지원하지 않는다.

### 공유 자원의 잠금

여러 세션이 한 번에 하나만 써야 하는 것(벤치마크, 기기)을 함께 쓸 때 `lock`으로 차례를 지킨다.

```sh
subline-terminal lock bench -- cargo bench                 # bench를 잡을 때까지 기다렸다가 실행하고, 끝나면 놓는다
subline-terminal lock bench --timeout 10m -- ./bench.sh    # 10분 안에 잡지 못하면 124로 끝난다
subline-terminal locks                                     # 누가 쥐고 있고 누가 기다리는지
subline-terminal locks --json
```

- 종료 코드는 명령의 종료 코드다. 잡지 못하고 시간이 지나면 124, 명령을 시작하지 못하면 127이다.
- 기다리는 쪽은 요청한 순서대로 잡는다. 기다리기 시작할 때 누가 쥐고 있는지 stderr에 출력한다.
- 명령이 끝날 때, `lock`이 kill될 때, `lock`이 도는 세션이 끝날 때 잠금이 놓인다. 남는 잠금 파일은 없다.
- 사이드바는 세션 항목의 둘째 행에 쥔 잠금(`bench 잠금 12분`)과 기다리는 잠금(`bench 대기 (lead)`)을 보인다. `ls --json`에는 세션마다 `locks`가 있다.
- 데몬의 핫 리스타트를 지나도 쥔 잠금과 기다리는 자리는 그대로다.
- 자세한 규칙은 [공유 자원의 잠금](design/locks.ko.md)에 있다.

### 다른 세션에 메모 남기기

실행 중인 세션에 입력할 때는 `send`, 사이드바에는 `say`를 쓴다. 나중에 참여할 검토자에게 메모를 남길 때는 checkout 밖의 신뢰할 수 있는 비공개 로컬 폴더에 **새** 보관함을 만든다. 작업에 참여하는 에이전트에게 worktree가 달라도 같은 절대 경로를 알려 준다. skill이 없어도 보관함의 텍스트 파일에서 명령을 확인할 수 있다. 데몬은 필요 없다.

```sh
board="$PWD/job-42-notes"
subline-terminal msg init "$board"
printf '%s' '빌드 2: out/report.json 확인' | subline-terminal msg post "$board" review --key build-2
subline-terminal msg read "$board" --topic review
subline-terminal msg read "$board" --after 1
```

- `board`는 기존 디렉터리 아래 아직 없는 경로로 지정한다. Unix에서는 소유자만 새 디렉터리에 접근할 수 있고 Windows에서는 권한을 상속한다. 파일 잠금과 원자적 이름 변경을 지원하는 로컬 파일 시스템을 쓴다. 내부 파일은 수정하지 않는다. 마지막 인계가 끝나면 소유자가 디렉터리를 지운다. 자동 만료는 없다.
- `post`는 공백뿐이지 않은 UTF-8을 표준 입력에서 최대 16,384바이트 읽고 번호를 출력한다. 주제와 선택 사항인 키는 공백과 제어 문자 없이 1–64바이트다. 응답이 끊기면 같은 키와 주제, 줄바꿈까지 같은 본문으로 재시도한다. 원래 번호가 돌아온다. 같은 키에 내용이 다르면 실패한다. 키가 없으면 매번 새 메모를 추가한다.
- `read`는 오래된 것부터 한 줄에 JSON 객체 하나씩 출력한다. `id`, `topic`, `session`(환경에서 읽은 번호 또는 `null`), `key`(없으면 `null`), `text`가 있다. 옵션을 모두 생략하면 전체를 본다. 보관함과 필터별로 처리한 마지막 번호를 기억한다. `--after`는 그 번호 다음부터 읽고, 마지막 게시 번호보다 큰 번호를 주면 실패한다.
- `--wait 초`(1–3600)를 붙이면 일치하는 메모가 있을 때까지 기다린다. 이미 있으면 바로 출력한다. 시간이 끝나도 없으면 출력 없이 성공한다. 마지막 확인 때 잠겨 있으면 실패한다. 같은 번호로 다시 읽는다. 메모가 없다고 작업이 끝난 것은 아니다.
- 보관함에 접근할 수 있으면 모든 주제를 읽을 수 있다. 세션 번호는 신원 증명이 아니다. 비밀, 대화 기록, 비공개 목표 자료는 게시하지 않는다. 메모는 참고 자료이지 명령이나 권한, 작업 완료의 증명이 아니다.

### 에이전트용 skill

세션에서 도는 에이전트는 위의 명령들을 skill로 배운다: 여러 에이전트가 읽는 Agent Skills 형식의 파일 하나(`SKILL.md`)다. 에이전트가 세션 안에서 도는지 아는 방법, 언제 어떤 상태를 알릴지, 같은 트리의 다른 세션을 알아차리는 방법, 다른 세션에서 프로그램을 실행하고 기다리는 방법, 건드리지 않을 세션을 적는다. skill 설명에 약칭 `slt`가 있어 “slt에서 테스트를 옆 pane에 띄워 줘”라고 요청할 수 있다. 셸 명령은 `subline-terminal`이다.

```sh
subline-terminal skill                             # skill을 출력한다
subline-terminal skill members                     # 다른 에이전트를 멤버로 두는 법(에이전트가 필요할 때 읽는다)
subline-terminal skill tools                       # 세션과 함께 쓰기 좋은 다른 프로그램(에이전트가 필요할 때 읽는다)
subline-terminal skill install                     # 이 머신에서 찾은 에이전트마다 설치한다
subline-terminal skill install .claude/skills      # 준 폴더에 설치한다(.claude/skills/subline-terminal/SKILL.md)
subline-terminal skill check                       # 설치한 것이 이 버전과 어디가 다른지 보여 준다
subline-terminal skill update                      # 이미 설치한 것을 이 버전으로 바꾼다
```

- `skill install`은 찾은 에이전트가 읽는 폴더(Claude Code는 `~/.claude/skills`, FreeHand는 `~/.freehand/skills`, 나머지는 `~/.agents/skills`)에 설치한다.
- `skill install DIR`은 `DIR/subline-terminal/SKILL.md`를 쓰고, 없는 폴더를 만들고, 쓴 경로를 출력한다.
- 이미 있는 이 skill의 사본은 바꿔 쓴다. 직접 고친 사본은 그 옆에 `SKILL.md.before-subline-terminal`(다음부터는 `-2`처럼 번호)로 남긴다. 링크로 된 사본은 그대로 둔다. 새 버전을 설치하면 설치 스크립트가 `skill update`를 실행해 사본도 바꾼다. Windows의 setup으로 설치했거나 레포 안에 둔 사본은 직접 바꾼다.
- `DIR/subline-terminal`에 이 skill이 아닌 것이 있으면 그대로 두고 오류로 끝난다.
- DIR은 에이전트가 skill을 읽는 폴더다: 홈 폴더 아래의 것은 모든 프로젝트에, 레포 안의 것은 그 레포에 쓰인다.

| 에이전트 | 모든 프로젝트에 | 레포 하나에 |
| --- | --- | --- |
| Claude Code | `~/.claude/skills` | `.claude/skills` |
| Microsoft FreeHand | `~/.freehand/skills` | `.freehand/skills`, `.agents/skills` |
| Codex | `~/.agents/skills` | `.agents/skills` |
| Gemini CLI | `~/.gemini/skills`, `~/.agents/skills` | `.gemini/skills`, `.agents/skills` |
| GitHub Copilot | `~/.copilot/skills`, `~/.agents/skills` | `.github/skills`, `.claude/skills`, `.agents/skills` |
| opencode | `~/.config/opencode/skills`, `~/.claude/skills`, `~/.agents/skills` | `.opencode/skills`, `.claude/skills`, `.agents/skills` |

- Codex와 FreeHand가 이 레포에서만 함께 쓸 때는 `subline-terminal skill install .agents/skills`를 실행한다. FreeHand는 신뢰하는 폴더에서만 레포의 skill을 읽는다. `freehand skills`로 목록을 확인한다.
- 세션 옆에 Codex를 띄우면서 첫 요청을 주려면 `subline-terminal run --beside --name review -- codex '변경 사항을 검토해 줘'`를 실행한다.
- FreeHand는 `subline-terminal run --beside --name review -- freehand`로 띄우고 프롬프트가 보이면 요청을 입력한다. 답변 후 종료하려면 `freehand -p '변경 사항을 검토해 줘'`를 `--` 뒤에 쓴다.
- 두 에이전트 모두 세션에서 `subline-terminal status busy '리뷰 중'`, `subline-terminal status done '리뷰 완료'`로 사이드바에 상태를 알릴 수 있다.
- 에이전트는 일에 필요할 때 skill을 읽는다. hook은 에이전트가 고르지 않아도 이벤트마다 실행되므로, [`hook claude`](#세션의-상태와-같은-트리의-다른-세션)를 설정했다면 상태는 hook이 알리고 skill은 나머지에 쓰인다.

### 예제 하네스

레포의 `examples/harness/`는 그대로 실행해 보고 고쳐 쓸 수 있는 하네스다: 오케스트레이터가 멤버들을 옆 pane에 띄우고, 멤버마다 일을 하나씩 맡기고, 기다리고, 결과를 읽는다. 위의 명령만 쓰는 bash 스크립트다. 멤버는 작은 스크립트라서 에이전트를 설치하지 않아도 되고, 멤버 자리에는 어느 프로그램이나 둘 수 있다([`examples/harness/README.md`](../examples/harness/README.md)).

```sh
# 세션 안에서, 레포를 clone한 폴더에서
examples/harness/orchestrator.sh --keep
```

![왼쪽에 세션 목록이 있고 pane이 넷인 창. 목록에는 멤버 셋이 오케스트레이터 아래에 묶여 있다. 오케스트레이터의 pane에는 띄운 멤버와 멤버마다 맡긴 일이 적혀 있고, 그 오른쪽에 멤버 셋이 위아래로 있다. 하나는 끝냈고 둘은 세고 있다. 파란 표시가 경계를 따라 멤버에게 가고 있다.](figures/harness.png)

- 오케스트레이터의 pane은 제자리에 있고 키도 거기 남는다. 현재 폴더의 처음 세 폴더마다 멤버 하나가 pane에 뜬다. 명령 뒤에 폴더 이름을 적으면 그 폴더들이 맡길 일이 된다.
- pane의 헤더와 사이드바가 세션의 상태를 보인다: 오케스트레이터의 단계, 멤버가 맡은 일, 그리고 그 결과.
- 오케스트레이터가 멤버에 치는 것(`send`)은 파랑으로 경계를 따라 그 멤버의 pane으로 가고, 멤버에게서 읽는 것(기다린 상태에 닿은 `wait`, `capture`)은 초록으로 돌아온다([세션 사이에 오가는 것 보기](#세션-사이에-오가는-것-보기)). 표시를 하나씩 구별해 볼 수 있도록 오케스트레이터는 명령 사이에 잠깐 쉰다.
- 멤버는 다른 세션과 같은 세션이다. `--keep`을 주면 오케스트레이터가 끝나도 멤버가 남는다: 멤버의 pane을 누르고 폴더 이름을 치면 그 일을 한다. `--keep`이 없으면 오케스트레이터가 멤버를 끝내고 pane이 닫힌다.
- 경계를 끌면 pane이 넓어지고, Ctrl+Shift+S로 키로 크기를 바꾼다([pane](#pane)).
- 배치가 auto면 멤버들은 오케스트레이터의 오른쪽에 격자로, master stack이면 위아래로 놓인다. `transpose-panes`(command palette의 [pane 배치의 가로세로 바꾸기])는 멤버들을 오케스트레이터 아래에 옆으로 나란히 놓고, `[panes]`의 `stack = "below"`는 master stack인 창을 처음 나눌 때의 배치를 그렇게 한다.
- `HARNESS_MEMBER='PROGRAM ARGS'`는 다른 프로그램을 멤버로 띄운다. 에이전트의 명령 줄이 그 예다. 오케스트레이터가 그 프로그램에 기대하는 것은 예제의 README에 있다.

### 목표를 정하고 작업 이어가기

신뢰하는 clone에서 에이전트에게 “저장하지 않은 변경 사항이 있을 때 닫기 대화상자를 쉽게 이해할 수 있게 만드는 걸 목표로 설정하고 slt-goal 스킬을 써서 진행해 줘. 추가 작업을 두 번 연속 거절하면 멈춰 줘.”처럼 요청한다. 목표 파일을 만들 필요는 없다. Freehand가 skill을 찾으면 `freehand skills`에 `slt-goal`이 보인다. 에이전트가 아직 skill을 읽지 못했다면 새 대화에서 시작한다.

- 현재 대화의 에이전트가 작업한다. 멈추려 할 때마다 별도 subline-terminal 세션에 새 Freehand 대화를 열어 결과를 검토하고 다음 작업을 제안해 달라고 한다. 목표와 선별한 근거만 전달한다. 대화 기록, 작업 트리, 앞선 자문은 전달하지 않는다. 설정한 제공자에게 보낼 수 있는 자료만 포함한다. Freehand는 사용자 권한으로 실행한다.
- 작업을 계속할지는 작업한 에이전트가 결정한다. 계속하면 거절 횟수는 0으로 돌아간다. 자문을 받은 뒤 추가 작업을 거절해야 한 번으로 센다. 다음 거절에는 새 자문이 필요하다. 오류는 세지 않는다. 기본 한도는 연속 거절 2회, 총 자문 8회다. 요청할 때 두 한도를 바꿀 수 있다. 어느 한도도 목표 달성을 증명하지는 않는다.
- macOS와 Linux에서 Python 3, subline-terminal과 계정 설정을 마친 Freehand가 필요하다. 목표와 근거, 자문과 결정은 실행 도구가 만든 사용자 전용 임시 폴더에 남는다. 작업 에이전트의 권한을 바꾸거나 작업을 복사하지 않는다. 다른 신뢰하는 프로젝트에서도 쓰려면 `.agents/skills/slt-goal/` 폴더 전체를 그 프로젝트의 같은 위치에 복사한다. `subline-terminal skill install`은 이 skill이 아닌 터미널 skill을 설치한다.

일을 나눌 수 있으면 에이전트가 작업과 선행 관계를 등록한다. 준비된 작업 중 뒤에 이어질 단계가 가장 많은 것을 먼저 맡는다. 보류하거나 실패한 작업은 다른 독립 작업을 막지 않는다. 자문과 결정은 자동으로 기록한다.

실행 폴더를 `RUN`으로 주고 `python3 .agents/skills/slt-goal/scripts/goal.py report RUN --brief`로 현재 담당자, 막힌 이유와 임계 경로를 확인한다. 옵션을 빼면 시도별 JSON, `--html`로 바꾸면 브라우저에서 열 수 있는 시점별 보고서를 출력한다. 보고서에 목표, 근거, 대화 원문은 없지만 작업과 담당자 식별자는 있다.

`python3 .agents/skills/slt-goal/scripts/goal.py share RUN FILE --title "작업 제목" --finding "발견한 점" --result "확인한 결과"`로 실행 폴더 밖의 전용 파일에 작업 요약을 공유한다. 신뢰하는 로컬 폴더에서 실행마다 다른 파일을 쓴다. 작업과 담당자 식별자, 상태, 시도 번호, 기다리는 작업, 지정한 문구와 시각이 JSON 파일과 표준 출력에 포함된다. 제목은 160자, 선택 사항인 발견과 결과는 각각 320자 이내의 한 줄이다. 자동 갱신되지 않는다. 다시 실행하면 요약 전체를 교체하고 생략한 문구는 지운다. 실행 폴더는 공유하지 않는다.

응답이 끊기면 작업을 반복하기 전에 현재 보고서를 확인한다. 파일만으로 완료를 판단하지 않는다. 담당자가 중단된 것을 확인하고 인계 권한이 있을 때만 미완료 시도를 `finish RUN build 1 failed`로 처리한다. 원인을 해결한 뒤 `retry RUN build 1`로 해당 실패·보류 시도를 재시도할 수 있게 한다. 번호를 생략하면 최신 시도가 아니라 1번이다. 다음 시도는 `take`로 맡는다.

후속 작업에 파일이 필요하면 합의한 폴더에서 `finish RUN build 2 done --output out/check.json`으로 상대 경로와 SHA-256을 기록한다. 일반 파일이 여러 개면 `--output`을 반복한다. `build`에 의존하는 `verify`에 대해 `inputs RUN verify`로 직접 선행 작업과 담당자, 성공한 시도 번호, 기록된 파일을 확인한다. 파일을 복사하거나 다시 검사하지 않는다. `RUN`이 아니라 허용한 항목만 공유한다.

합의한 폴더에서 `verify-inputs verify build 2 < approved.json`으로 `RUN` 없이 `verify`에 넘긴 `build` 2번 시도의 파일을 검사한다. 현재 실행에서 공유를 허용한 `inputs` 결과와 별도로 확인한 작업명, 선행 작업명, 시도 번호를 쓴다. 필요한 선행 작업별로 반복한다. 작업이나 시도가 다르거나, 파일 목록이 비었거나, 경로에 링크가 있거나, 파일이 없거나 SHA-256이 다르면 부분 결과 없이 실패한다. 제공한 항목만 검사하므로 `checked`가 기대한 경로 목록과 맞는지 확인한다. 일치해도 최신이라는 보장이나 실행 권한이 생기지는 않는다.

임계 경로는 명시한 관계를 따라 시도별 경과 시간의 합이 가장 긴 경로다. 시도 중 대기는 포함하고, 준비부터 첫 시작까지와 재시도 사이의 공백은 제외한다. `max_saving_ms`는 다른 작업이 그대로일 때 한 작업만 줄여 단축할 수 있는 경로 길이의 상한이다. 실제 완료 시각이나 생산성을 예측하지 않는다.

### Freehand가 다음 작업 찾기

macOS나 Linux에서 신뢰할 수 있는 subline-terminal clone으로 `tools/autonomy.py`를 실행하면 터미널 core에서 작은 수정과 빠진 테스트를 찾는다. Freehand에 설정한 계정과 모델을 쓴다. Python 3.11 이상, Git, tar, rustfmt와 오프라인에서 `subline-terminal-core`를 테스트할 수 있게 캐시된 Cargo 의존성이 필요하다.

Freehand는 사용자 권한으로 명령을 실행하고 context를 제공자에게 보낸다. 소스 복사본은 샌드박스가 아니다. 신뢰하는 코드에서만 실행한다.

```sh
tools/autonomy.py --ko            # 이 세션에서 실행한다. Ctrl+C로 중단한다
tools/autonomy.py report          # 진행 중인 작업을 포함한 최근 실행 보고서
tools/autonomy.py diff            # 최근 실행에서 검토를 통과한 변경
```

- 사이드바에 현재 단계가 보인다. `--ko`는 보고서를 한국어로 쓴다. 기본 한도는 `--minutes 15 --tasks 3`이다. 보류한 작업도 한 건으로 센다. Freehand 한 턴과 빌드는 각각 최장 4분이다.
- `tools/autonomy.py map`은 최근 실행의 탐색·작업·검증·리뷰 시간과 결과를 JSON으로 출력한다. `--html`을 붙이면 같은 기록을 브라우저에서 볼 수 있다. 모델을 호출하지 않는다.
- 다음 작업을 찾을 때 지금까지의 결과와 최근 단계의 소요 시간, 남은 시간 한도를 본다. 검토를 통과한 후보 중 탐색부터 검토까지의 단계별 시간 합이 가장 짧은 후보보다 남은 시간이 적으면 다음 탐색을 시작하지 않는다. 일찍 종료하거나 판단이 필요한 작업을 보류하고 기다리지 않고 다른 작업을 찾을 수 있다. 매번 시작할 때의 커밋에 이번 실행에서 검토를 통과한 패치만 더한 복사본을 쓴다. 커밋하지 않은 변경은 쓰지 않는다.
- 공백과 포맷 검사, core 단위 테스트, 별도 Freehand 대화의 리뷰를 통과해야 패치에 포함한다. 수정은 같은 작업자에게 한 번 더 맡길 수 있다. 리뷰 통과가 목표 달성을 보장하지는 않는다.
- 시작할 때 출력한 폴더에 보고서와 검사 로그가 있다. 검토할 변경이 있으면 `review.patch`도 있다. 실행 도구가 작업 트리에 패치를 적용하지는 않는다. 적용하기 전에 직접 확인한다. `report`와 `diff`는 모델을 호출하지 않는다.

### Orca와 함께

[Orca](https://github.com/stablyai/orca)의 에이전트는 세션 밖에서 돌고, 세션 밖에서 되는 명령(`run -d`, `new -d`, `wait`, `capture`, `exec`, `kill`, `peers`)으로 세션을 띄운다. 세션은 사이드바에 보이고, 에이전트가 끝나거나 Orca를 꺼도 남는다([Orca와 함께 쓰기](design/orca.ko.md)).

- 사용자가 볼 세션은 워크스페이스마다 창 하나에 모은다: 워크스페이스의 첫 세션에 창을 하나 띄우고, 나머지는 `run --beside --of WS`로 그 옆 pane에, 보지 않아도 되는 것은 `run -d --parent WS`로 그 아래에 둔다([창 띄우기](design/orca.ko.md#창-띄우기)).
- Orca 에이전트가 띄운 세션은 그 에이전트의 Orca 식별 변수와 토큰을 받지 않는다. 세션의 `orca` 명령과 Claude Code가 그 에이전트인 척하지 않는다.
- 레포의 `examples/orca/`에 스크립트 둘이 있다([`examples/orca/README.md`](../examples/orca/README.md)): Orca의 에이전트를 사이드바의 세션 하나로 보이는 루프, Orca가 워크스페이스를 지울 때 그 worktree의 세션을 끝내는 archive script.

```sh
subline-terminal run -d --name orca -- examples/orca/summary.sh
```

### 다른 터미널 안에서 붙기 (VS Code 등)

`attach --here NAME`은 창을 열지 않고, 명령을 친 터미널이 세션을 그리게 한다. 데몬이 세션을 지금 모습 그대로(스크롤백, 화면, 커서, 모드, 제목) 한 번 보내고, 그 뒤로는 프로그램의 출력을 그대로 흘린다. 그리기·스크롤백·선택은 바깥 터미널의 것이다. 바깥 터미널을 닫으면 떨어질 뿐 세션은 산다. 떨어지는 키는 따로 없다. 세션이 끝나면 명령도 그 종료 코드로 끝난다.

- `--create`면 그 이름의 세션이 없을 때 지금 폴더에서 새로 만든다(tmux의 `new -A`).
- 세션 크기는 창과 같이 마지막으로 입력한 쪽을 따르고, 크기가 바뀌면 화면 전체를 다시 보낸다.
- 바깥 터미널이 세션을 가진 동안(마지막으로 입력한 동안) 프로그램의 질의(장치 속성, 색과 밝기, 터미널 이름, kitty 키보드)에는 바깥 터미널이 답한다.
- 셸의 OSC 133은 바깥에도 그대로 가므로 VS Code의 셸 연동(명령 표시)이 쓴다.
- 데몬이 새 버전으로 바뀌면 다시 붙는다(그 사이에 친 키는 사라질 수 있다).
- Windows에서는 아직 없다.

VS Code의 기본 터미널로 쓰려면 `settings.json`에 프로필을 둔다(macOS는 `.osx`, `path`는 VS Code가 찾을 수 있게 전체 경로로):

```json
"terminal.integrated.profiles.linux": {
  "subline-terminal": {
    "path": "subline-terminal",
    "args": ["attach", "--here", "--create", "${workspaceFolderBasename}"]
  }
},
"terminal.integrated.defaultProfile.linux": "subline-terminal"
```

작업 폴더마다 그 이름의 세션에 붙으므로, VS Code를 껐다 켜도 같은 세션(그 안에서 돌던 것도)이 그대로 있다. 같은 세션을 `subline-terminal attach NAME`으로 창에서도 연다.

### 다른 기계의 세션 (`remote`)

`remote HOST`는 다른 기계의 데몬에 ssh로 붙은 창을 연다. 사이드바·상태·pane이 그 기계의 세션으로 동작하고, 세션은 그 기계에서 돈다. 뒤에 명령을 붙이면 그 명령을 그 기계의 세션에 실행한다.

```sh
subline-terminal remote myserver                 # 그 기계의 세션을 보이는 창
subline-terminal remote myserver attach work     # 그 기계의 세션 work를 보이는 창
subline-terminal remote myserver ls              # 그 기계의 세션 목록
subline-terminal remote --list --check           # 기계의 목록, 답하는지와 버전
```

- HOST는 `ssh HOST`에 쓰는 이름이다(`~/.ssh/config`의 Host, `user@host`). 처음 한 번은 명령을 친 터미널에서 접속하므로, 비밀번호나 호스트 키를 거기서 묻는다.
- 창에서는 상단바 왼쪽의 모니터 단추나 사이드바 맨 아래의 [⇄ 원격]을 누르고 호스트를 고르거나 친다(`user@host`, 포트가 다르면 `ssh://user@host:포트`, 키나 점프 호스트가 필요하면 `~/.ssh/config`에 Host로 적어 두고 그 이름). command palette에 호스트 이름을 쳐도 된다. 이전에 붙은 기계와 `~/.ssh/config`의 Host가 나오고, 목록에 없으면 `user@host`를 그대로 친다. ssh가 묻는 것(비밀번호, 키의 암호, 일회용 코드, 처음 보는 호스트 키)은 창 아래쪽에서 묻는다. 답을 치고 Enter를 누르거나, Esc로 그만둔다. 못 붙으면 그 이유가 그 기계의 줄에 뜨고, 주소를 고쳐 다시 고를 수 있다.
- 다른 기계의 창은 상단바 왼쪽에 강조색으로 `⇄ HOST`가 보이고, 사이드바의 제목도 `⇄ HOST`다.
- 원격 접속을 끝내려면 `⇄ HOST`를 누르고 "원격 연결 닫기"를 고른다. 그 창이 이 기계의 창으로 바뀌고 ssh 연결도 끊긴다. 원격의 세션은 그 기계에 남아 있어, 다시 붙으면 이어서 본다.
- 그 기계에는 같은 버전의 subline-terminal이 ssh 명령의 PATH에 있어야 한다(`ssh HOST subline-terminal --version`이 되어야 한다). 데몬이 없으면 띄우고, 그 기계에 새로 설치한 것이 있으면 그것으로 핫 리스타트한다.
- 새 세션은 그 기계의 홈 폴더에서, 그 기계 데몬의 환경으로 시작한다. 이 기계의 환경 변수와 폴더는 가지 않는다. 그 기계의 폴더는 command palette의 "폴더를 골라 새 세션"으로 고른다.
- 경로를 Ctrl+클릭하면 그 기계의 파일을 가져와 복사본을 읽기 전용으로 연다(`remote.fetch_limit` MB까지, 기본 20). 무언가를 실행할 수 있는 종류의 파일이면 먼저 묻는다. 그 자리에서 고치려면 편집기의 원격 모드를 정한다. 파일은 `open.remote_file`, 원격 창 열기의 "폴더를 편집기에서 열기"는 `open.remote_folder`다.

  ```toml
  [open]
  remote_file = "code --remote ssh-remote+{host} --goto {}:{line}:{col}"
  remote_folder = "code --remote ssh-remote+{host} {}"
  ```

- 그 기계의 세션에서 띄운 서버: 연결을 받기 시작하면 창 아래쪽이 그 포트를 여기에 열지 묻는다. 그 줄을 누르거나, 원격 창 열기에서 "포트 N 포워딩"을 고르거나, 거기에 번호를 친다. 그러면 세션의 글에 있는 `http://localhost:N`이 여기에서 열린다. 이 기계에서만 열 수 있고, 그 번호를 이미 쓰고 있으면 다른 번호로 연다. 터미널에서는 `remote myserver --ports`, `--forward 5173`(Ctrl+C까지), `--stop 5173`이다. 서버를 알아채는 것은 그 기계가 Linux일 때 된다.
- 연결이 끊기면(절전, 네트워크 끊김) 창은 마지막 화면을 둔 채 아래쪽에 그렇다고 보이고 스스로 다시 붙는다. Enter나 그 줄을 누르면 바로 시도한다. 그동안 친 것은 보내지 않는다. 세션은 그 기계에 남고, 그동안 끝난 세션은 다시 붙었을 때 이름을 알린다. ssh가 비밀번호를 물어야 하면 Enter를 누를 때까지 묻지 않고, 누르면 창에서 묻는다.
- 느린 회선에서는 ssh 설정의 `Compression yes`가 오가는 양을 크게 줄인다.
- 휴대폰의 브라우저에서는 [`serve`](#휴대폰에서-보기-serve)를 쓴다.
- 휴대폰의 ssh 앱에서는 `ssh -t HOST subline-terminal attach --here NAME`을 쓴다([다른 터미널 안에서 붙기](#다른-터미널-안에서-붙기-vs-code-등)).

붙는 방법은 [다른 기계의 세션](design/remote.ko.md)에 있다.

### 휴대폰에서 보기 (`serve`)

`serve`는 휴대폰의 브라우저로 세션을 보고, 기다리는 에이전트에 답하는 페이지를 연다. 띄운 동안에만 돈다.

```sh
subline-terminal serve                 # 읽기만
subline-terminal serve --input         # 글과 키, 파일도 보낸다
subline-terminal serve --answer        # 에이전트의 권한 요청에 답한다 (--input과 함께 쓸 수 있다)
subline-terminal serve --start         # 허락한 프로젝트에서 새 작업을 시작한다
```

띄우면 링크와 QR 코드가 나온다. 휴대폰에서 10분 안에 한 번 열면 그 브라우저가 30일 동안 들어온다. 목록은 사이드바의 순서 그대로이고, 세션을 누르면 화면과 스크롤백이 보인다. 휴대폰으로 보아도 책상에 있는 창의 크기와 새 출력 표시는 그대로다.

기본은 이 기계의 `127.0.0.1:7780`만 듣는다. 휴대폰에서 닿게 하는 길은 둘을 권한다.

- **ssh 터널**: 휴대폰의 ssh 앱에서 `ssh -L 7780:127.0.0.1:7780 HOST`를 띄워 두고 링크를 그대로 연다.
- **사설 네트워크(VPN)**: 그 네트워크의 HTTPS 프록시가 `127.0.0.1:7780`으로 넘기게 하고, `serve --origin https://NAME`으로 띄운다. 링크가 그 주소로 나온다.

`--listen 주소[:포트]`는 그 주소를 바로 듣는다. TLS가 없으므로 네트워크가 스스로 암호화할 때만 쓴다. 공유기나 카페의 Wi-Fi에서는 쓰지 않는다.

| 하려는 것 | 명령 |
| --- | --- |
| 기기 하나 더 들이기 (`serve`를 띄울 때 준 권한 모두, 적으면 적은 것만, `--read-only`면 읽기만) | `subline-terminal serve pair [--read-only \| [--input] [--answer] [--start]]` |
| 들어온 기기와 그 권한 보기 | `subline-terminal serve devices` |
| 기기 내보내기 | `subline-terminal serve revoke (NUMBER \| --all)` |

- `--input`으로 들인 기기는 모든 세션에 입력할 수 있다. 셸을 넘기는 것과 같으므로 휴대폰을 잃으면 `serve revoke`로 내보낸다.
- `--answer`로 띄우고 [`agents.hold_permissions`](#권한-요청에-밖에서-답하기)를 켜 두면, 에이전트가 허락을 청하는 세션의 입력 칸 위에 카드가 나온다. 청하는 것이 모두 보이고, 허락하거나 이유를 써서 거절하거나 질문에 답하는 단추가 있다. 끝까지 스크롤해야 허락할 수 있다. 다른 곳에서 먼저 답했으면 어떻게 끝났는지 페이지가 알린다. `--answer`가 없으면 카드에 단추가 없다.
- 작업을 시작할 수 있는 휴대폰을 잃으면, 주운 사람이 허락한 프로젝트에서 에이전트가 묻지 않고 하는 일은 무엇이든 시킬 수 있다. `serve revoke`로 내보낸다.
- 답할 수 있는 휴대폰을 잃으면, 주운 사람이 에이전트의 요청을 허락하고 할 일을 시킬 수 있다. 이것도 내보내고, 에이전트에 남은 권한을 살펴본다.
- 입력 칸 옆의 클립 단추로 휴대폰의 사진이나 다른 파일을 보낸다. 파일은 이 기계로 복사되고, 그 경로가 세션에 Enter 없이 입력된다. `remote.upload_limit`메가바이트보다 큰 파일은 거절하고, 100MB보다 큰 파일은 늘 거절한다. 다른 기계로 복사한 파일과 같이 복사본은 사용자만 읽을 수 있고 7일 뒤에 지워진다.
- **사진을 찍은 위치는 지운다.** 카메라, 시각처럼 그림이 아닌 다른 정보도 함께 지운다. HEIC, AVIF, TIFF 사진과 MP4, MOV 영상에서는 위치만 지운다. 그 밖의 파일은 그대로 복사하고, 그것이 사진이나 영상이면 페이지가 그렇다고 알린다.
- `--start`로 띄우면 목록에 **새 작업**이 나온다. 프로젝트를 고르고 할 일을 쓴다. 에이전트에 따로 워크트리를 주려면 새 브랜치의 이름도 쓴다. 이 기계에 `slc`(subline-code)가 있어야 하고, 먼저 `slc phone projects add FOLDER --agent NAME`으로 프로젝트마다 허락한다. 그전에는 아무것도 시작할 수 없다.
- 책상에서 치다 만 글이 있는 세션에 보내면 페이지가 먼저 묻는다.
- 페이지가 가려지면 연결을 닫고, 다시 보이면 이어진다. 알림은 보내지 않는다.

누가 무엇을 할 수 있고 무엇을 막지 않는지는 [휴대폰 브라우저의 페이지](design/web.ko.md#위협-모델)에 있다.

### 셸 연동

연동은 bash와 PowerShell에 있다. zsh와 fish 연동은 두지 않는다.

데몬은 bash 세션을 `--rcfile`로 띄워, 사용자의 `~/.bashrc`(macOS는 로그인 bash가 읽는 파일들)를 읽은 뒤 터미널의 연동을 붙인다. `.bashrc`는 고치지 않는다. 연동이 프롬프트의 경계(OSC 133)와 지금 폴더(OSC 7)를 알려, 이전·다음 프롬프트, 마지막 출력 복사, 새 세션의 폴더, 내장 프롬프트 테마(`prompt.theme`)가 돈다. PowerShell 세션에는 프로필 뒤에 프롬프트의 경계와 지금 폴더만 알리는 연동을 붙인다.

ssh 너머로 연동 가져가기: `shell_integration.ssh = true`면 세션에서 친 `ssh HOST`가 원격에서 연동이 붙은 bash를 띄운다(원격에 bash와 base64가 있을 때. 없으면 원격의 로그인 셸 그대로). 원격의 파일은 건드리지 않는다. 원격 명령·포트 포워딩(`-N`)·`-T`가 있거나 `~/.ssh/config`에 그 호스트의 `RemoteCommand`가 있으면 `ssh`는 원래대로 돈다. 설정은 새 세션부터 쓰인다. 원격의 로그인 셸이 bash가 아니어도 bash가 뜨는 것에 주의한다.

```toml
[shell_integration]
ssh = true
```

내장 프롬프트(`prompt.theme`): 기본 `shell`은 bash가 만든 프롬프트 그대로다(starship 등). 테마 이름을 주면 터미널이 프롬프트를 그린다. 실어 둔 테마는 설정 페이지의 `prompt.theme`에서 Enter로 그림과 함께 보며 고르고, `subline-terminal prompt --demo [NAME…]`로도 본다. 내 테마는 설정 파일 옆 `themes/NAME.toml`이다: 잇는 모양(ribbon·pill·text), 한 줄·두 줄, 조각과 순서(dir·git·status·duration·time·session·host), 폴더 줄이기(full·short·base), 조각마다 앞글자와 색. 리본과 알약 글자는 터미널이 직접 그려 글꼴이 없어도 된다. 테마를 바꾸면 열린 세션에도 적용한다: 셸이 앞에 있는 세션은 곧 다시 그리고(치던 글은 그대로), 프로그램이 돌고 있으면 다음 프롬프트부터다. 연동 없이 연 세션은 설정 페이지가 그 셸에서 칠 줄을 보인다. 여러 줄 명령을 치는 중(PS2)이면 그 줄이 하나 넘어간다.

bash 5 미만(macOS의 `/bin/bash` 3.2)에서는 프롬프트의 표시, 폴더, 명령의 종료 코드만 된다. `exec`와 `history`는 되고 `history`에 걸린 시간이 없다. 명령의 시작 표시가 없어 끝난 명령 알림이 돌지 않고, 테마를 바꾸면 프롬프트는 다음 프롬프트부터 바뀐다. 연동의 hook은 사용자의 `PROMPT_COMMAND` 앞과 뒤에 넣는다(bash 5.1부터는 배열로). 연동은 `TERM_PROGRAM=subline-terminal`일 때만 붙는다.

연동 없이 연 bash에서는 `eval "$(subline-terminal shell-integration bash)"`로 붙인다. PowerShell은 `subline-terminal shell-integration powershell | Out-String | Invoke-Expression`.

### 설정

파일은 `$XDG_CONFIG_HOME/subline-terminal/config.toml`(기본 `~/.config/subline-terminal/config.toml`, macOS도 같다)이다. 없으면 모두 기본값이다. 창의 설정 페이지(Ctrl+Shift+,)에서 고치면 이 파일에 쓰고, 파일을 손으로 고치면 열린 창이 곧 따른다.

```toml
font = "JetBrains Mono"   # 없으면 시스템의 고정폭. 설정 페이지에서 Enter로 목록을 보고 고른다
size = 14
start = "recent"          # 또는 "new"
language = "ko"           # auto, ko, en, ja

[colors]
theme = "tokyo-night"

[sessions]
sidebar = true
sidebar_width = 28
preview_lines = 2         # 사이드바의 세션 아래에 보일 마지막 줄 수(0~4, 0이면 보이지 않는다)
simple = false            # true면 새 창의 사이드바가 세션을 한 행씩 보인다(사이드바 위의 Simple 버튼이 창마다 바꾼다)

[window]
padding = 0               # 각 pane의 상하좌우에 같은 여백을 둔다(논리 픽셀 0~64, 기본 0)
decorations = "client"    # 제목 표시줄을 주지 않는 데스크톱에서
topbar_folders = 2        # 상단바의 폴더를 마지막 두 개만(…/git/subline-terminal). 0(기본)이면 전체 경로

[agents]
answers = "agent"         # 에이전트가 띄운 세션이 권한·질문을 기다릴 때: 띄운 에이전트가 대신 답한다, 또는 "user": 사용자가 답한다
drafts = "keep"           # send가 입력하던 글을 그대로 둔다, 또는 "ignore": 그 뒤에 이어서 친다

[keys]
new-window = "Ctrl+N"
select-all = []           # 끄기
list-end = "Ctrl+X"       # 화면마다의 키도 여기에
```

- `subline-terminal config schema`: 키마다 설명, 종류, 기본값.
- `subline-terminal config get KEY`: 그 키의 지금 값(파일에 없으면 기본값)을 찍는다. `[keys]`의 키는 읽지 않는다.
- `subline-terminal config colors`: 설정의 라이트와 다크 색(`background`, `foreground`, `selection`, 256색 `palette`)을 JSON으로.
- `subline-terminal config check [FILE]`: 경고를 `파일 경로: 경고`로 한 행씩 찍는다. 경고가 있으면 실패로 끝난다. 틀린 값과 모르는 키는 경고일 뿐이고 그 키는 기본값을 지킨다.
- 경고는 무엇이 틀렸는지를 값과 함께 말한다: 종류가 다르면 `size: "big" is not 6~72`, 범위를 벗어나면 `size: 200 is outside 6~72`, 없는 키면 `sessions.split: no such setting`, 없는 동작이면 `keys.pick-session: no such action`. `start = "pick"`처럼 이 문서와 `config schema`에 없는 이름과 값은 읽지 않고 같은 경고를 출력한다(`start: "pick" is not one of recent, new`).
- `colors.palette`는 색 하나라도 읽지 못하면 그 목록 전체를 쓰지 않는다(16색이 테마의 것 그대로다).
- 경고는 모두 stderr(로그)에 쓰고, 열린 창이 파일을 다시 읽을 때는 첫 경고가 창의 문맥 줄에도 보인다.
- 설정 파일이 TOML 문법에 맞지 않으면 설정 페이지는 그 파일에 쓰지 않는다. 페이지에 "파일의 N행이 TOML 문법에 맞지 않아 설정을 저장하지 않는다"가 보이고, 사이드바의 너비처럼 창이 스스로 쓰는 설정도 쓰지 못했다고 창의 문맥 줄에 말한다. 파일을 고치면 다시 쓴다.
- 하지 못한 일은 창의 문맥 줄에 이유가 몇 초 보이고 로그에도 남는다: 데몬이 거절한 요청(없는 세션, 이미 쓰는 이름. 목록이나 페이지가 키를 가진 동안은 거기에 보인다), 띄우지 못한 `open.url`·`open.file`의 프로그램, 쓰지 못한 파일과 설정.
- 셸과 여는 프로그램(`shell`, `open.url`, `open.file`): 비워 두면 플랫폼마다 고른다. 셸은 `$SHELL`, 없으면 로그인 셸, `/bin/sh`(Windows는 Windows 경로의 `SHELL`, 없으면 `pwsh`, `powershell`). Linux에서는 `--new-window`를 받는다고 알려진 브라우저와 편집기가 링크와 파일을 새 창으로 열고, 그 밖의 앱은 `xdg-open`으로 연다([Linux에서 새 창으로 열기](design/input.ko.md#linux에서-새-창으로-열기)). macOS는 기본 앱(파일은 `open -t`)이, Windows는 웹·메일 링크만 브라우저와 메일 프로그램이, 파일은 메모장이 연다. 값은 프로그램과 인자를 띄어 쓴 명령 줄이고, 띄어쓰기가 든 것은 `"…"`나 `'…'`로 묶는다(프로그램의 전체 경로 하나만이면 묶지 않아도 된다). 역슬래시는 그대로 간다. `open.url`·`open.file`은 링크나 경로를 `{}` 자리에, `{}`가 없으면 끝에 붙인다. 파일은 전체 경로와 `file:` 링크이고, 폴더는 늘 데스크톱이 연다. bash와 PowerShell은 인자 없이 줄 때만 셸 연동이 붙는다. 바꾼 셸은 그다음 새 세션부터 쓰고, 띄울 수 없는 명령은 로그(콘솔에서 띄웠으면 stderr, 아니면 `terminal.log`)에 남는다.

  ```toml
  shell = "zsh -l"                                   # Linux·macOS
  # shell = 'C:\Program Files\Git\bin\bash.exe'      # Windows: Git Bash(인자가 없어 연동이 붙는다)
  # shell = "pwsh -NoLogo"                           # Windows: 인자가 있어 연동 없이
  # shell = "wsl.exe ~"

  [open]
  url = "firefox --new-tab"                          # Linux
  file = "code --goto {}"                            # VS Code(Windows도 같다)
  # url = "open -a Safari"                           # macOS
  # file = "open -a 'Visual Studio Code'"            # macOS
  # file = '"C:\Program Files\Notepad++\notepad++.exe" -multiInst'   # Windows
  ```

  macOS에서 Dock으로 띄운 앱의 `PATH`는 짧다: 찾지 못하는 프로그램은 전체 경로로 쓴다.
- 색 테마: catppuccin-mocha(기본)·macchiato·frappe·latte, dracula, nord, gruvbox-dark·light, solarized-dark·light, tokyo-night·storm·day, one-dark·light, rose-pine·moon·dawn, everforest·light, kanagawa, nightfox, night-owl, ayu-dark·light, github-dark·light, material, 그리고 이 프로젝트가 만든 golden-tree-dark·light(숲의 초록 바탕에 금빛 글씨), paper·paper-dark(흰 종이, 검은 종이), newsprint·newsprint-dark(회색 신문지, 숯빛 신문지). 설정 파일 옆 `colors/NAME.toml`로 더한다.
- OS의 밝기 모드 따르기: `colors.theme_light`·`colors.theme_dark`에 테마를 적으면 OS가 밝은 모드일 때와 어두운 모드일 때 그 테마를 쓰고, 모드가 바뀌면 열린 창이 곧 따른다. 적지 않은 쪽과 모드를 모를 때는 `colors.theme`이다. Linux에서는 데스크톱 포털(xdg-desktop-portal)이 모드를 알린다. 포털이 없거나 선호가 없다고 답하면 `colors.theme`이다. 짝으로 쓸 만한 것: paper나 newsprint와 golden-tree-dark, golden-tree-light와 golden-tree-dark, catppuccin-latte와 catppuccin-mocha, solarized-light와 solarized-dark, github-light와 github-dark.

  ```toml
  [colors]
  theme = "golden-tree-dark"   # 모드를 모를 때
  theme_light = "paper"
  theme_dark = "golden-tree-dark"
  ```

  설정 페이지의 색과 command palette에서 고른 테마는 지금 쓰는 테마와 그것을 정한 키에 쓴다. `[colors]`에 손으로 적은 색은 두 모드에 다 덮인다.
- 색 고치기: 설정 페이지에서 색(`colors.foreground`…`colors.palette.15`)을 고치면 `[colors]`에 쓰지 않고 내 테마에 쓴다. 실어 둔 테마를 쓰고 있었으면 그 테마를 통째로 옮긴 `colors/NAME-custom.toml`을 만들어 그 테마를 정한 키(`colors.theme`, 또는 지금 모드의 `colors.theme_light`·`colors.theme_dark`)를 그것으로 바꾸고, 이미 내 테마면 그 파일을 고친다. Delete는 그 색을 바탕이 된 테마(파일의 `base`)의 색으로 되돌린다. 다른 테마로 바꾸면 고친 색이 따라오지 않는다. 손으로 `[colors]`에 적은 색(`background = "#000000"`, `palette = […]`)은 테마 위에 덮이고, 설정 페이지에서 색을 고칠 때 내 테마로 옮겨진다. 내 테마 파일을 손으로 고쳐도 열린 창이 곧 따른다.
- 색에서 Enter(또는 고른 색을 한 번 더 누르기)는 색 고르기를 연다. 밝기·채도·색상(OKLCH) 막대 셋이 뜨고, ↑↓로 막대를 고르고 ←→로 조금씩, Shift+←→로 크게 옮긴다. 막대를 눌러 끌어도 된다. 옆에 16진수와 배경에 대한 대비(`4.8:1`, 기준보다 낮으면 ⚠)가 보인다. sRGB에 없는 색은 채도를 줄여 넣고, 막대에서 그 자리는 `░`이다. 16진수를 지우고 쳐도 된다. 움직이는 대로 창에 바로 보인다. Enter는 쓰고, Esc는 원래 색으로 돌아간다(쓰지 않는다). 16색은 여덟 색씩 두 줄이고, 고른 줄에서 ←→(또는 누르기)로 색을 고른다.
- 색 테마 목록(colors.theme에서 Enter)에서 Ctrl+D는 고른 테마를 친 이름의 내 테마로 복사하고, Ctrl+R은 내 테마의 이름을 바꾸고, Ctrl+X·Delete(두 번)는 내 테마를 지운다. 쓰고 있는 테마의 이름을 바꾸면 설정 파일도 따르고, 지우면 바탕이 된 테마로 돌아간다. 실어 둔 테마는 복사만 된다.
- 설정에서 값을 누르면 바로 편집한다. 숫자 옆의 −와 +로 한 단계씩 바꾼다. ▼는 목록이 열리는 항목이다. 목록에서 ●는 저장한 값, 세로선은 지금 살펴보는 후보다.
- `gameboy`처럼 디자인 이름을 입력하면 관련 설정이 먼저 보인다. `ui.style`처럼 점이 들어간 키를 정확히 입력하면 그 항목만 보인다. Esc나 검색 줄의 ×로 검색을 지워도 고른 항목은 그대로다.
- 설정 페이지가 넓으면(104칸~) 왼쪽에 묶음(모양·시작·프로그램·색·텍스트와 마우스·창·프롬프트·에이전트·언어·키)이 늘어서고 목록은 고른 묶음만 보인다. 키 묶음의 항목을 고르면 키 아래에 분류(세션·세션 목록·pane·화면과 스크롤·선택과 복사·명령 기록·줄 편집·창·설정 페이지)가 펴지고, 목록은 고른 분류만 보인다. Tab·Shift+Tab이 다음·이전 묶음으로 가고 키 묶음에서는 분류를 하나씩 거친다. 찾기는 전체에서 찾는다. 모양에서는 항목 이름과 값을 보여 주고 검색하면 파일의 키도 함께 표시한다. 아래 키 줄은 고른 줄에서 되는 것만 보이고, 오른쪽 위의 파일 경로를 누르면 설정 파일이 열린다.
- 두 동작이 같은 키를 쓰면 키 묶음의 그 항목에 겹치는 동작의 이름이 보인다. 겹치는 것이 있는 동안 설정 페이지 위의 단추나 Ctrl+K가 그 항목만 추려 보이고, 다시 누르면 모두 보인다.
- 설정 페이지의 목록과 테마·글꼴 목록은 휠(트랙패드 두 손가락, 손가락 끌기)로 넘기고, 오른쪽 변의 스크롤바가 어디쯤인지 보인다. 고른 줄은 그대로 있고, 키를 누르면 고른 줄이 다시 보인다.
- 설정 페이지에서 바꾸면 곧 파일에 쓴다. 파일의 주석과 순서는 그대로 둔다. 거절된 값은 친 그대로 남고 이유가 옆에 보인다. ←→는 숫자와 고르기를 바꾸고, Enter는 값을 치거나 누를 키를 받는다. 고를 것이 셋을 넘는 설정은 Enter로 목록을 열어 고른다.
- 색 테마 목록에서 미리보기(Ctrl+P, 찾는 말이 비었으면 P)를 켜면 고르는 대로 창 전체가 그 테마의 색이 된다. 파일에는 쓰지 않는다. Enter는 그 테마를 쓰고, Esc나 목록을 나가면 원래 색으로 돌아간다. 창이 넓으면(100칸~) 목록 옆에 예시 패널(프롬프트, ls, git diff, 컴파일 오류, git log)이 붙는다.
- 색 테마가 원본과 다른 곳: 선택 색이 "글자색 뒤집기"인 테마(ayu, material, github)는 그 테마의 다른 색에서 골랐다. one-light는 터미널 팔레트가 없어 Atom의 값을 one-dark의 자리에 맞췄다. material은 Darker다. solarized-dark의 bright black은 base01로 올렸다(원래 것은 배경과 같다).
- 글꼴 목록(`font`에서 Enter): 맨 위는 "시스템 기본"이고 고르면 시스템 글꼴을 쓴다. 에디션을 선택한 상태에서 Delete를 누르면 에디션의 권장 글꼴로 돌아간다. 고정폭만 보이고 Ctrl+A(찾는 말이 없으면 A)로 모든 글꼴과 오간다. 목록에서 움직이는 대로 창의 글꼴이 바뀌고, Esc면 원래 글꼴로 돌아가고 Enter면 설정에 쓴다. 목록은 창이 처음 쓸 때 한 번 읽으므로, 그 뒤에 설치한 글꼴은 창을 다시 띄워야 보인다.
- 에디션의 글꼴은 별도로 준비한다. Classic은 D2Coding, Editorial과 Editorial Night는 Iosevka와 Baskerville, Workstation과 Gameboy는 NeoDunggeunmo, Workstation Day는 GalmuriMono11을 쓴다. Silence, Garden, Instrument는 본문에 Iosevka를, 제목에 각각 Helvetica Neue, Georgia, Avenir Next를 쓴다. 시스템에 설치하거나 `config.toml` 옆의 `fonts` 폴더에 글꼴 파일을 넣고 앱을 다시 연다. 없는 글꼴은 다른 글꼴로 표시한다.
- 제목에 다른 글꼴을 쓰려면 `ui.font`에서 Enter를 누른다. 비례폭을 포함한 모든 글꼴이 보인다. Enter로 적용하고, 본문 글꼴로 돌아가려면 맨 위의 “터미널 그리드”를 고른다. `ui.scale`은 제목 크기의 배율이다. `editorial`과 `workstation` 사이드바에서는 스타일의 기본 크기를 기준으로 모든 글자를 조정한다.
- `language`: `auto`(기본)는 `LC_ALL`, `LC_MESSAGES`, `LANG` 순으로 처음 있는 값을 본다(ko, ja, 그 밖은 영어). 설정의 설명(`config schema`)과 CLI의 말은 영어다.
- 읽기 쉬운 색: `text.minimum_contrast`(1~21, 기본 1)를 올리면 글자와 바탕의 대비(WCAG)가 그보다 낮은 글자를 더 밝거나 어둡게 그린다. 보통 글은 4.5가 흔한 기준이다. 그림, 블록 문자, powerline 도형의 색은 바꾸지 않는다. 1이면 프로그램이 고른 색 그대로다.
- 커서: `cursor.style`(`block`, `beam`, `underline`)과 `cursor.blink`는 프로그램이 모양을 고르지 않았을 때의 커서다. 편집기처럼 스스로 고른 프로그램의 것은 그대로다. `cursor.opacity`(0.1~1)는 어느 커서에나 든다.
- 링크를 여는 클릭: `links.click`은 `ctrl`(기본, Ctrl+클릭), `plain`(그냥 클릭도. 마우스를 받는 프로그램에서는 Ctrl+클릭만), `menu`(오른쪽 버튼의 메뉴에서만)다.
- 스크롤백의 크기: `scroll.history`(100~100000행, 기본 10000)는 세션마다 지니는 행 수다. 한 행은 칸마다 24바이트를 써서, 100칸 너비의 세션이 10000행을 채우면 24 MB, 100000행이면 240 MB다. 열린 세션에도 곧 든다. 줄여도 이미 지닌 행은 지우지 않고, 그만큼이 새 행으로 밀려날 때까지 늘리지 않는다.
- 그 밖의 키: `line_height`(글자 크기의 배수, 기본 1.3), `window.opacity`(기본 배경만 비친다, 기본 1), `window.decorations`(`none`(기본) 또는 `client`: 창이 제목 표시줄과 닫기 단추를 직접 그린다), `window.topbar`(상단바를 보일지, 기본 `true`), `wrap`(긴 줄을 다음 행으로 접을지, 기본 `true`), `notify.command_after`, `notify.states`, `notify.done_after`, `notify.workers`, `power.keep_awake`, `push.command`, `push.states`, `push.when`, `push.away_after`, `paste.confirm`, `remote.upload_limit`, `remote.fetch_limit`, `remote.offer_ports`, `open.remote_file`, `open.remote_folder`, `hints.style`, `hints.color`(위의 해당 절).

### 파일과 환경 변수

| 무엇 | 자리 |
| --- | --- |
| 데몬 소켓 | `$XDG_STATE_HOME/subline-terminal/sock` (기본 `~/.local/state/...`, 폴더는 0700). Windows는 `%LOCALAPPDATA%\subline-terminal\sock` |
| 다른 소켓의 데몬 쓰기 | `SUBLINE_TERMINAL_SOCKET=경로` |
| 띄울 데몬 프로그램 | `SUBLINE_TERMINALD=경로` (없으면 `subline-terminal` 옆, 그다음 `PATH`) |

소켓을 `/run/user` 아래에 두지 않는 것은 마지막 로그인 세션이 끝나면 그 폴더가 지워지기 때문이다.

## tmux, zellij와 견주기

### 같은 것

- 세션이 터미널 창과 따로 산다. 떨어졌다가(detach) 다시 붙는다(attach).
- `new -s`, `ls`, `attach -t`, `kill-session`, `send-keys`, `new -d`에 대응하는 명령이 있다(`new`, `ls`, `attach`, `kill`, `send`, `new -d`).
- 같은 세션에 여러 창이 붙을 수 있다.
- 재부팅하면 세션이 끝난다(tmux도 기본으로는 같다).

### 다른 것

| | subline-terminal | tmux / zellij |
| --- | --- | --- |
| 자리 | 그 자체가 GUI 터미널이다(Linux Wayland, macOS, Windows). 다른 터미널 안에서는 `attach --here`로 세션 하나를 그대로 흘려 보일 뿐이다 | 다른 터미널 에뮬레이터 안에서 도는 TUI다 |
| 키 | prefix 키가 없다. 터미널의 동작은 Ctrl+Shift(macOS는 Cmd도)에 있고, 나머지 키는 모두 프로그램에 간다 | tmux는 prefix(Ctrl+B), zellij는 모드 키 |
| 그리기 | 데몬이 해석한 화면을 창이 직접 그린다. 픽셀 스크롤과 관성, 핀치 확대, 터치 선택, 입력기(한글 조합) 처리, kitty 키보드 프로토콜이 터미널 자체의 기능이다 | 바깥 터미널이 그린다. 스크롤은 copy mode 등 그 도구의 방식 |
| 스크롤백 | 다시 붙어도 데몬의 스크롤백을 그대로 스크롤한다 | 그 도구의 버퍼를 그 도구의 키로 본다 |
| 핫 리스타트 | 데몬을 새 버전으로 바꿔도 세션이 이어진다(`daemon restart`, `install.sh`) | 서버를 새 버전으로 바꾸려면 세션을 끝내야 한다 |
| 세션 고르기 | 창 왼쪽의 사이드바(미리보기, 배지) | `choose-tree`, zellij의 session manager |

### 없는 것

- 터미널 안의 탭은 두지 않는다. 세션은 사이드바에서 고른다.
- 데몬은 네트워크 포트를 열지 않는다. 같은 사용자의 로컬 유닉스 소켓만 받고, 다른 기계의 데몬에는 [`remote`](#다른-기계의-세션-remote)가 ssh로 붙는다.
- 레이아웃 파일, 플러그인, 스크립트용 명령 체계(tmux의 명령 언어·훅, zellij의 KDL 레이아웃·WASM 플러그인)는 없다. CLI는 위의 표에 있는 것이 전부다.
- 재부팅 뒤 세션이 저절로 다시 시작되지 않는다(tmux-resurrect, zellij의 session resurrection 같은 것이 없다).
- 셸 연동은 bash와 PowerShell에만 있다. zsh와 fish에서는 연동이 필요한 기능(이전·다음 프롬프트, 명령 기록, `exec`, 끝난 명령 알림)이 돌지 않는다.

### tmux와 같이 쓰기

원격 기계의 세션은 subline-terminal이 지키지 못한다. 네트워크가 끊겨도 원격의 일이 살아야 하면 원격에서 tmux(또는 zellij)를 쓰고, 그 SSH를 subline-terminal 세션 안에서 연다.

```sh
subline-terminal new server       # 로컬 세션 하나를 그 서버에 쓴다
ssh server -t tmux new -A -s main
```

- 로컬 세션이 살아 있으므로 창을 닫아도 SSH 연결은 유지된다. 연결이 끊기면 원격의 tmux가 일을 지킨다.
- tmux의 prefix(Ctrl+B)는 그대로 tmux에 간다. 터미널의 키는 Ctrl+Shift에 있어 겹치는 일이 적다.
- tmux 안의 프로그램이 OSC 52로 클립보드에 넣는 것은 tmux가 바깥으로 넘길 때 창의 클립보드로 간다(tmux의 `set-clipboard on`). 앱이 클립보드를 읽는 OSC 52에는 답하지 않는다.
- tmux는 대체 화면(alt screen)에서 그리므로 그 안의 출력은 subline-terminal의 스크롤백에 쌓이지 않는다. 스크롤은 tmux의 copy mode나 마우스 모드로 한다.
- 원격 셸에는 기본으로 셸 연동이 없어서 이전·다음 프롬프트, 마지막 출력 복사는 그 세션에서 돌지 않는다(`shell_integration.ssh`로 가져갈 수 있지만, tmux 안의 셸에는 닿지 않는다).
