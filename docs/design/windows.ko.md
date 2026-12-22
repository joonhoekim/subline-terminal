# Windows

[← 설계](../design.ko.md) · [English](windows.md)

Windows를 지원하느라 복잡도가 지나치게 늘지 않게 한다: 다른 플랫폼과 같은 모양을 지키되, 비싼 것은 두지 않는다. Linux와 macOS의 동작은 바꾸지 않는다. Windows 10 1809 이상에서 돈다(ConPTY와 AF_UNIX 소켓이 그때부터 있다).

Windows의 창은 창에 의존하지 않는 core를 함께 쓰는 백엔드 가운데 하나다. 이 문서는 Windows에서만 다른 것과 그 이유를 적는다. 설치하는 순서는 [설치](../install.ko.md)에 있다.

## 창과 입력

- Win32를 `windows-sys`로 직접 쓴다. winit은 쓰지 않는다. [macOS](macos.ko.md)와 같은 이유다: 입력기를 직접 제어해야 한다.
- 입력기는 IMM32(`WM_IME_COMPOSITION`)로 다룬다. TSF는 두지 않는다.
- 조합하는 글은 터미널이 커서 자리에 그린다. 입력기의 조합 창은 보이지 않게 하고, 후보 창은 커서 아래에 둔다.

## 그리기

- Direct3D 11로 그린다. 시스템에 있어서 함께 배포할 DLL이 없다. 그릴 GPU가 없으면(가상 머신, 원격 세션) WARP로 그린다.
- core가 만든 프레임의 정점을 그대로 그린다.
- D3D11과 DXGI는 COM이라 `windows` 크레이트로 부른다. `windows-sys`에는 COM 인터페이스가 없다.
- 셰이더는 시작할 때 `d3dcompiler_47.dll`(Windows에 있다)로 컴파일한다.
- 창의 투명(`window.opacity`)은 없다. DirectComposition이 필요하다.
- 그림은 `WM_PAINT`에서 그린다. 알림이 몰려도 한 장을 그리고, 미끄러지는 동안은 화면 주기마다 그린다.
- GPU 장치를 잃으면(`DXGI_ERROR_DEVICE_REMOVED`, `DXGI_ERROR_DEVICE_RESET`) 같은 창과 크기로 렌더러를 새로 만들고 다시 그린다.

## 창 여럿

- Linux처럼 창마다 프로세스다.
- 작업 표시줄은 같은 실행 파일의 창을 묶는다.

## 실행 파일

| 실행 파일 | 하는 일 |
| --- | --- |
| `subline-terminal.exe` | 콘솔 프로그램: 명령과 창 |
| `subline-terminalw.exe` | 창 프로그램: 시작 메뉴와 탐색기에서 콘솔 없이 옆의 `subline-terminal.exe`를 같은 인자로 띄우고 끝난다. 띄운 프로그램의 stderr는 소켓 폴더의 `terminal.log`에 남는다 |
| `subline-terminald.exe` | 데몬 |

## 통로

- 데몬과 터미널은 AF_UNIX 소켓(`uds_windows`)으로 말한다.
- 소켓은 `%LOCALAPPDATA%\subline-terminal\sock`이다. `SUBLINE_TERMINAL_SOCKET`이 있으면 그 경로다.
- 폴더의 권한은 사용자 프로필의 것을 따른다.

통로의 나머지는 [프로토콜](protocol.ko.md)에 있다.

## PTY

- ConPTY를 쓴다. `alacritty_terminal`의 `tty::windows`를 감싼다.
- `alacritty_terminal`은 실행 파일 옆이나 PATH에 `conpty.dll`과 `OpenConsole.exe`가 있으면 그것을 쓴다. 시스템의 conhost는 OSC를 거를 수 있다(26100의 것은 넘긴다).
- 26100의 conhost는 APC와 DCS를 넘기지 않는다. 그 conhost에서는 프로그램이 출력한 그림([그림](pictures.ko.md))이 보이지 않고, XTGETTCAP과 DECRQSS 물음이 데몬에 오지 않는다.
- 제목은 conhost가 화면을 보낼 때 그때의 콘솔 제목으로 알린다. cmd는 명령이 끝나면 제목을 제 것으로 되돌린다. 그래서 cmd에서 곧 끝나는 프로그램이 OSC 0·2로 정한 제목은 오지 않는다.
- 세션을 끝낼 때는 셸 프로세스를 곧바로 끝내고(`TerminateProcess`) ConPTY를 닫는다.
- 프로그램이 끝난 뒤에 conhost가 마지막 출력을 내보낸다. 그래서 끝났다고 알리기 전에 출력이 잠잠해질 때까지(0.5초까지) 받는다.
- 물음(DA, DSR, OSC 11)은 conhost가 스스로 답한다.
- 데몬이 죽으면 conhost와 셸이 남는다. 닫히면 끝내는 작업 개체로 묶지 않는다: 묶으면 셸에서 띄운 창 프로그램까지 끝난다.
- 셸이 앞에 있는지는 셸 프로세스에 자식이 없는지로 본다.
- OSC 7의 경로는 드라이브의 것만 읽는다(`/C:/x`, MSYS의 `/c/x`).

## 핫 리스타트

- 핫 리스타트는 없다. Windows에는 exec이 없고, ConPTY(`HPCON`)를 다른 프로세스에 넘기는 길이 없다.
- 설치된 데몬 프로그램이 돌고 있는 데몬과 다르면, 붙는 클라이언트가 데몬에 새 프로그램으로 바꾸라고 청한다.
- 도는 세션이 하나도 없으면(끝난 세션은 세지 않는다) 옛 데몬이 끝나고 클라이언트가 새 데몬을 띄운다.
- 세션이 돌면, 프로토콜이 같을 때는 옛 데몬을 그대로 쓴다. 프로토콜이 다를 때는 돌고 있는 세션의 이름을 대며 그 세션을 끝내라고 말한다.

다른 플랫폼의 핫 리스타트는 [세션](sessions.ko.md)에 있다.

## 데몬이 사는 자리

- 데몬은 그것을 처음 필요로 한 창이나 셸이 콘솔 없이 띄운다(`DETACHED_PROCESS`). 띄운 쪽의 작업 개체가 허용하면 그 작업 개체에서 떨어진다(`CREATE_BREAKAWAY_FROM_JOB`). 터미널이 닫히면서 제 작업 개체의 프로세스를 끝낼 수 있기 때문이다.
- 로그오프와 재부팅에서 끝난다(macOS처럼).
- 데몬은 `%USERPROFILE%`에서 뜬다. 띄운 창의 폴더를 cwd로 쓰면 그 폴더를 지울 수 없다.
- 띄운 쪽의 핸들은 하나도 물려받지 않는다. 물려받으면 `new -d`의 출력을 파이프로 읽는 쪽이 데몬이 끝날 때까지 기다린다.

## 셸

- 셸은 이 순서로 고른다.
  1. 설정의 `shell`.
  2. `$SHELL`이 절대 경로의 파일이면 그것(Git Bash).
  3. PATH에 있으면 `pwsh.exe`.
  4. `powershell.exe`.
- PowerShell 연동은 OSC 7(폴더)과 OSC 133(프롬프트)만 준다.
- PowerShell 연동은 프로필 뒤에 `-EncodedCommand`로 준다. 실행 정책이 막지 않는다.
- bash에 주는 rc는 [macOS](macos.ko.md)처럼 로그인 bash가 읽는 것을 먼저 읽는다. Git Bash의 창이 로그인 셸을 띄우기 때문이다.
- 내장 프롬프트는 bash에서만 있다.
- 세션의 환경은 세션을 연 클라이언트의 것이다. `conpty.dll`을 찾는 PATH도 그렇다.
- 클라이언트의 `PWD`는 넘기지 않는다.

셸 연동의 나머지는 [셸 연동](shell-integration.ko.md)에 있다.

## 터치와 트랙패드

플랫폼 공통의 규칙은 [입력](input.ko.md)에 있다.

### 터치 화면과 펜

- 터치와 펜의 포인터 메시지(`WM_POINTERDOWN`·`WM_POINTERUPDATE`·`WM_POINTERUP`)를 core의 `touch_*`에 그대로 준다. DefWindowProc에 넘기지 않아 마우스 메시지가 생기지 않는다.
- 화면에 닿지 않은 펜은 마우스로 온다.
- 창의 누르고 있기 피드백과 탭 피드백은 끈다(`SetWindowFeedbackSetting`).
- 화면 가장자리에서 미는 Windows의 제스처는 창이 끌 수 없다.

### 정밀 터치패드

- DirectManipulation을 쓴다. 창에 뷰포트를 두고 `DM_POINTERHITTEST`의 터치패드 접촉을 그 뷰포트에 맡긴다.
- 뷰포트의 변환을 macOS처럼 두 손가락의 움직임(`pan_begin`·`pan_by`·`pan_end`)과 핀치(`magnify_*`)로 바꾼다. 움직이다가 배율이 바뀌면 그때부터 핀치다.
- 손을 떼면 터미널의 스크롤 물리가 미끄러뜨린다. DirectManipulation의 관성은 켜지 않는다.
- 변환은 제스처가 끝날 때마다 되돌린다.
- 뷰포트는 `MANUALUPDATE`라서, 상호작용이 이어지는 동안 그릴 때마다 `Update`를 부른다.
- 시각은 성능 카운터로 측정한다. 메시지 시각은 15 ms 단위라 속도가 튄다.
- DirectManipulation을 쓸 수 없으면 터치패드는 휠의 델타로 온다.

## 키

- Linux와 같다(Ctrl+Shift 바탕). 키를 고르는 규칙은 [키](keys.ko.md)에 있다.
- Win 키 조합과 Alt+F4는 Windows에 돌아간다.
- 오른쪽 Alt는 Meta도 Ctrl+Alt(AltGr)도 아니고 Windows가 만드는 글자를 친다(macOS의 오른쪽 Option처럼).
- Ctrl이나 왼쪽 Alt와 함께 누른 키는 Shift만 둔 자판의 글자로 읽는다. 그것이 ASCII가 아니면(한글, 키릴) US 자판의 글자로 읽는다.
- 한글 자판에서 조합하는 동안 글자를 치지 않는 키(방향키, Enter, Esc, Tab 따위)나 Ctrl·왼쪽 Alt와 함께 누른 키가 오면, 창이 입력기에 조합을 확정시키고(`CPS_COMPLETE`) 그 글을 보낸 뒤 키를 보낸다. Backspace는 입력기가 조합을 지우는 데 쓴다.
- 다른 입력기(일본어 따위)는 조합하는 동안 그런 키를 후보를 고르는 데 쓴다. 입력기가 가져간 키는 입력기에 두고, 가져가지 않은 키만 조합을 확정시킨 뒤 보낸다.

## 배포

- 다른 PC로는 zip(`install.ps1`이 들어 있다)과 Inno Setup의 setup.exe로 옮긴다(`tools/package-windows.sh`). x64용이고, 서명은 하지 않는다. 순서는 [설치](../install.ko.md)에 있다.
- SmartScreen은 처음 한 번 묻는다.
- `install.ps1`은 설치한 프로그램에서 인터넷에서 받았다는 표시를 지운다.
- C 런타임은 실행 파일에 넣는다.
- 덮어쓸 때 도는 데몬은 끝내지 않는다.
  - setup.exe는 Restart Manager를 쓰지 않는다. 쓰면 데몬과 세션이 끝난다.
  - 도는 프로그램은 `.old`로 이름을 바꿔 비킨다.
  - 프로그램을 바꾼 뒤 `subline-terminal daemon restart`를 부른다. 세션이 없는 데몬은 새 데몬으로 바뀌고, 세션이 도는 데몬은 그대로 남는다([핫 리스타트](#핫-리스타트)).
- 설치는 프로그램을 바꾸기 전에 돌고 있는 데몬이 무엇인지 묻는다([설치](../install.ko.md#돌고-있는-데몬)). setup.exe는 `install.ps1`과 다음이 다르다.
  - 세션을 넘기지 못하는 데몬이 돌면 그 데몬과 세션을 끝낼지 묻는다. 끝내지 않겠다고 하면(메시지 상자를 띄우지 않는 설치도 그렇다) 아무것도 설치하지 않고 끝난다.
  - 설치한 뒤 데몬이 새 데몬으로 바뀌지 못하면 메시지 상자와 설치 로그로 알린다. 종료 코드로는 알리지 않는다.
  - 데몬이 무엇인지 묻지 못하면 그것을 설치 로그에 쓰고 설치한다.
- setup.exe로 설치한 것을 지울 때는 그 폴더에서 도는 프로그램(창과 데몬)을 그 자식들(셸)과 함께 끝내고, 사용자 PATH에서 그 폴더를 뺀다. 돌고 있으면 먼저 묻는다. 설정과 로그는 남긴다.

## 링크 열기

`open.url`과 `open.file`이 비어 있을 때의 규칙이다([입력](input.ko.md)). 링크로 프로그램을 실행하지 않는다.

- `http`·`https`·`mailto` 주소만 Windows가 연다(브라우저, 메일 프로그램). 다른 주소는 열지 않는다.
- 파일은 메모장으로 연다. 실행 파일이어도 실행하지 않는다.
- 폴더는 탐색기로 연다.
- 사용자가 `open.url`·`open.file`에 정한 명령은 그대로 실행된다.

## 그 밖의 것

- 기본 글꼴의 후보에 Cascadia Mono와 Consolas가 이 순서로 있다. 후보 목록에서 앞선 글꼴을 설치했으면 그것이 먼저다([그리기](drawing.ko.md)).
- 클립보드에 넣는 글의 줄 끝은 CR LF다. 읽을 때는 LF로 바꾼다.
- probe를 준 창은 `WS_EX_NOACTIVATE`로 뒤에 뜬다. 키보드를 가져가지 않는다.
- 시스템 제목줄은 그대로 두고, 상단바는 그 아래에 그린다.
- 제목줄에 테마의 배경색과 글자색을 준다. Windows 11은 그 색을 그대로 쓴다. Windows 10은 다크/라이트만 따르고 테두리 색은 그대로다.
- 실행 파일과 창 클래스에 아이콘을 넣는다. 작업 표시줄에 고정한 단추는 다시 고정해야 바뀐다.

## 두지 않는 것

- 프로그램의 폴더 읽기. `/proc` 같은 것이 없어서 OSC 7만 쓴다.
- 핫 리스타트([핫 리스타트](#핫-리스타트)).
- 트랙패드의 두 손가락 두 번 탭(`smart_magnify`).
- 알림 배너. 창이 앞에 있지 않을 때 작업 표시줄의 단추를 깜박여 대신한다. 배너를 띄우고 클릭을 받으려면 AppUserModelID를 가진 시작 메뉴 바로 가기와 등록한 COM 서버를 설치해야 한다.
- primary selection. 가운데 클릭은 그 창에서 마지막으로 고른 글을 붙인다([입력](input.ko.md)).
- 창의 투명.
- `attach --here`([passthrough attach](attach-here.ko.md)).
- tmux 호환과 `subline-terminal claude`([tmux 호환](tmux.ko.md)).
- 셸에서 띄운 프로그램의 이름. 프로그램으로 띄운 세션의 프로그램만 안다([프로그램](programs.ko.md)).

## 테스트

- 단위, 데몬, core 테스트가 Windows에서 돈다. 창은 `$SUBLINE_TERMINAL_PROBE`로 그림을 받고 손으로 확인한다([테스트](../testing.ko.md)).
