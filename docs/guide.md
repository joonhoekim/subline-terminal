# 사용 안내

subline-terminal을 설치하고 쓰는 법. 설계와 경위는 [design.md](design.md), 남은 일은 [plan.md](plan.md)에 있다.

## 무엇인가

- `subline-terminald`(데몬)가 세션을 소유한다. 세션은 이름이 있는 셸(또는 프로그램) 하나다.
- `subline-terminal`(터미널)은 창을 띄워 세션을 그린다. 창 왼쪽은 세션 목록(사이드바), 오른쪽은 붙은 세션 하나다.
- 창을 닫거나 창이 죽어도 세션은 데몬에서 계속 돈다. 데몬은 터미널이 처음 필요할 때 스스로 뜬다. 따로 띄우거나 서비스로 등록하지 않는다.
- Linux는 Wayland 전용이다(X11 창은 없다). macOS는 13 이상이다. Windows는 10 1809 이상이다.

## 설치

레포는 GitHub 비공개다(`github.com/joonhoekim/subline-terminal`). 아래의 clone과 flake 입력은 그 레포에 접근할 수 있는 계정(SSH 키나 토큰)이 있어야 된다.

```sh
git clone git@github.com:joonhoekim/subline-terminal.git
```

Rust는 1.95 이상이 필요하다(`Cargo.toml`의 `rust-version`, edition 2024).

### NixOS

flake가 `packages.<system>.default`(= `subline-terminal`)와 `overlays.default`를 낸다. 지원하는 system은 `x86_64-linux`, `aarch64-linux`다. 패키지에는 두 바이너리, 데스크톱 항목, 아이콘이 들어 있고, EGL(libGL)은 rpath로 링크해 두었다.

시스템 flake에 입력으로 넣고 overlay로 쓴다.

```nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    subline-terminal = {
      # 비공개 레포라 SSH로 받는다
      url = "git+ssh://git@github.com/joonhoekim/subline-terminal";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { nixpkgs, subline-terminal, ... }: {
    nixosConfigurations.HOST = nixpkgs.lib.nixosSystem {
      modules = [
        ({ pkgs, ... }: {
          nixpkgs.overlays = [ subline-terminal.overlays.default ];
          environment.systemPackages = [ pkgs.subline-terminal ];
        })
      ];
    };
  };
}
```

- `inputs.nixpkgs.follows`는 그 nixpkgs의 rustc가 1.95 이상일 때만 쓴다. 아니면 그 줄을 빼서 flake 자신의 nixos-unstable로 빌드하게 둔다.
- overlay 없이 `subline-terminal.packages.${pkgs.stdenv.hostPlatform.system}.default`를 직접 넣어도 된다. home-manager라면 `home.packages`에 넣는다.
- 기본 브랜치가 아닌 버전은 URL에 `?ref=브랜치`를 붙인다.

설치하지 않고 띄우거나 프로필에 넣기:

```sh
nix run git+ssh://git@github.com/joonhoekim/subline-terminal
nix profile add git+ssh://git@github.com/joonhoekim/subline-terminal   # 옛 Nix는 nix profile install
```

핫 리스타트: `nixos-rebuild switch` 뒤 새 버전으로 창을 열거나 `subline-terminal upgrade`를 치면, 클라이언트가 디스크의 `subline-terminald`가 도는 데몬과 다른 것을 보고 데몬을 새 버전으로 바꾼다. 세션은 이어진다. 버전을 가리는 값은 파일 크기와 수정 시각인데 Nix 스토어의 수정 시각은 모두 같아서, 크기까지 같은 두 빌드는 다른 버전으로 알아채지 못할 수 있다(확인 필요).

작업 트리를 띄우기(개발): `tools/dev.sh [인자...]`. flake의 개발 환경(`nix develop .#subline-terminal`)에서 debug로 빌드하고, 제 소켓 `$XDG_RUNTIME_DIR/subline-terminal-dev.sock`의 데몬에 붙는다. 쓰고 있는 세션은 설치된 데몬에 그대로 있다.

### Linux, Nix 없이 (Debian 등)

필요한 것(`nix/package.nix`의 입력에서 옮김):

| 쓰임 | nix | Debian 패키지 (확인 필요) |
| --- | --- | --- |
| 빌드 도구 | `pkg-config` | `build-essential`, `pkg-config` |
| Wayland | `wayland` | `libwayland-dev` |
| 키보드 | `libxkbcommon` | `libxkbcommon-dev` |
| EGL·GLES (실행 때 연다) | `libGL` | `libegl1`, `libgles2` (Mesa 드라이버 포함) |

있으면 좋은 것: 알림 `notify-send`(`libnotify-bin`), 링크 열기 `xdg-open`(`xdg-utils`), 글꼴. 기본 글꼴은 시스템의 고정폭(fontconfig의 `monospace`, `fc-match`가 있을 때)이고, 그것이 없으면 JetBrains Mono, DejaVu Sans Mono, Noto Sans Mono, Liberation Mono 중 먼저 있는 것이다(`fonts-dejavu-core` 등). 한글을 보려면 한글 글꼴이 있어야 한다(예: `fonts-noto-cjk`, 확인 필요).

배포판의 rustc가 1.95보다 낮으면 rustup으로 설치한다.

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
cd subline-terminal
tools/install.sh
```

`tools/install.sh`는 release로 빌드하고 다음을 설치한다.

- `~/.local/bin/subline-terminal`, `~/.local/bin/subline-terminald` (`PREFIX`로 바꾼다)
- `$XDG_DATA_HOME/applications/io.github.joonhoekim.SublineTerminal.desktop`과 아이콘 (기본 `~/.local/share`)
- 데몬이 돌고 있으면 `subline-terminal upgrade`로 새 버전으로 바꾼다. 세션과 창은 이어진다.

`~/.local/bin`이 `PATH`에 있어야 한다. 갱신은 `git pull` 뒤 `tools/install.sh`를 다시 돌리는 것으로 끝난다.

로그아웃 뒤에도 세션이 살려면 logind의 `KillUserProcesses`가 `no`여야 한다(대부분 배포판의 기본). `yes`인 기계는 아직 정하지 않았다(design.md "사는 자리"). 재부팅하면 세션은 끝난다.

한글 입력은 Wayland의 text-input-v3로 받는다. 컴포지터(또는 그 위의 입력기)가 이를 지원해야 한다.

### macOS, nix-darwin

flake는 일부러 Linux만 낸다. macOS는 개인정보 보호 권한(로컬 네트워크, 폴더 등)을 앱의 서명에 묶는데, 앱을 각 맥에서 `tools/install.sh`로 빌드하고 서명해야 다시 빌드해도 권한이 이어진다(`flake.nix`의 주석). 그래서 nix-darwin에서는 앱을 Nix로 설치하지 않는다.

- Nix는 도구를 대는 데만 쓴다. 예: nix-darwin의 `environment.systemPackages`에 `pkgs.rustup`을 넣고 rustup으로 툴체인을 받는다. nixpkgs의 `cargo`·`rustc`로 직접 빌드해도 될 수 있지만 테스트하지 않았다(확인 필요).
- `codesign`, `lipo`, `sips`, `iconutil`, `qlmanage`과 링커는 macOS와 Xcode Command Line Tools의 것을 쓴다(`xcode-select --install`).
- 설치는 아래 "macOS, Nix 없이"와 같다. 새 버전으로 바꿀 때도 nix-darwin 설정은 그대로 두고 `tools/install.sh`만 다시 돌린다(도는 데몬은 세션을 유지한 채 핫 리스타트한다).

### macOS, Nix 없이

```sh
xcode-select --install          # 링커, codesign, lipo
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
cd subline-terminal
tools/install.sh
```

`tools/install.sh`가 하는 일:

- release로 빌드하고 `subline-terminal.app`을 만들어 `~/Applications`에 넣는다(`APPS`로 바꾼다). 새 앱을 옆에 놓고 이름을 바꿔 넣으므로, 돌고 있는 앱을 덮어쓰지 않는다.
- `~/.local/bin/subline-terminal`, `~/.local/bin/subline-terminald`를 앱 안의 것에 링크한다(`PREFIX`로 바꾼다). 이 폴더가 `PATH`에 없으면 그렇다고 알린다.
- 데몬이 돌고 있으면 새 버전으로 바꾼다. 세션과 창은 이어진다.
- 서명은 ad hoc이고, `SUBLINE_TERMINAL_SIGN`이 있으면 그 신원(키체인의 코드 서명 인증서 이름)으로 한다. 데몬은 어느 쪽이든 서명 식별자를 `subline-terminald`로 두므로, 다시 빌드해도 로컬 네트워크 권한이 이어진다(새 빌드의 첫 접속 한 번은 막히고 곧 풀린다).

다른 맥으로 옮기기:

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
tools/package-macos.sh          # target/subline-terminal-macos-VERSION.zip
```

zip에는 앱(Apple silicon과 Intel을 한 프로그램에), `install-app.sh`, `읽어보기.txt`가 들어 있다. 받은 맥에서 압축을 풀고 그 폴더에서 `bash install-app.sh`를 돌린다. Apple의 공증을 받지 않은 앱이라, 이 스크립트가 격리 표시(quarantine)를 지우고 `~/Applications`와 `~/.local/bin`에 설치한다. 앱을 손으로 옮겨 열었다면 시스템 설정 → 개인정보 보호 및 보안 → "그래도 열기".

macOS에서 알아 둘 것:

- 한 프로세스가 창 여럿을 띄운다. 셸에서 친 `subline-terminal new`·`attach`·`run`은 떠 있는 앱에 창을 열게 한다.
- Cmd+Q나 마지막 창 닫기는 앱을 끝내고, 세션은 산다. 로그아웃과 재부팅에서 세션이 끝난다.
- Finder에서 셸 스크립트(`.command`, `.sh` 등)를 subline-terminal로 열면 그 스크립트의 폴더에서 돌리는 창이 뜬다(파일 정보의 "다음으로 열기"에서 고른다). 끝난 뒤에도 창은 남는다.
- 서명 인증서 만들기: 키체인 접근 → 인증서 지원 → 인증서 생성에서 신원 유형 "자체 서명 루트", 인증서 유형 "코드 서명". 그 이름을 `SUBLINE_TERMINAL_SIGN`에 준다(`security find-identity -v -p codesigning`으로 확인).
- Mission Control의 Ctrl+숫자가 켜져 있으면 Ctrl+1~9는 창까지 오지 않는다(Cmd+1~9를 쓴다).
- Finder·Dock에서 띄운 앱의 stderr(panic의 backtrace 포함)는 `~/.local/state/subline-terminal/terminal.log`에 남는다. 1MB를 넘으면 `terminal.log.old`로 넘긴다.
- 셸 연동은 bash만 있다(아래 "셸 연동"). macOS의 기본 셸 zsh에서는 연동이 필요한 기능이 돌지 않는다. zsh 연동은 두지 않는다: `shell = "bash"`로 쓴다.

### Windows

[Rust](https://rustup.rs)(MSVC 툴체인, Visual Studio Build Tools의 C++ 도구)와 [Git for Windows](https://gitforwindows.org)를 설치하고, Git Bash에서:

```sh
cd subline-terminal
tools/install.sh
```

`tools/install.sh`가 하는 일:

- release로 빌드하고 `subline-terminal.exe`, `subline-terminalw.exe`, `subline-terminald.exe`를 `%LOCALAPPDATA%\Programs\subline-terminal`에 넣는다(`PREFIX`로 바꾼다). 돌고 있는 프로그램은 `.old`로 이름을 바꿔 비키고, 다음 설치가 지운다.
- 그 폴더를 사용자 `PATH`에 더하고(새로 연 셸부터 보인다. `%USERPROFILE%` 같은 항목은 그대로 둔다), 시작 메뉴에 `subline-terminal`을 만든다.
- 데몬이 돌고 있고 세션이 없으면 새 버전으로 바꾼다. 세션이 돌면 옛 데몬을 그대로 쓴다(프로토콜이 바뀐 버전이면 세션을 끝내라고 말한다). Windows에는 핫 리스타트가 없다.

다른 PC에 설치할 것은 Git Bash에서 `tools/package-windows.sh`가 만든다([Inno Setup 6](https://jrsoftware.org)이 있어야 한다. `ISCC`로 그 `ISCC.exe`를 가리킬 수 있다):

- `target/subline-terminal-windows-VERSION-setup.exe`: 관리자 없이 위와 같은 자리에 설치하고, 설정 › 앱에서 지운다. 지울 때 돌고 있으면 창과 세션이 닫힌다고 묻는다. 설정은 남는다.
- `target/subline-terminal-windows-VERSION.zip`: 풀어서 `powershell -ExecutionPolicy Bypass -File install.ps1`(`tools/install.sh`와 같은 일), 또는 그 폴더의 `subline-terminalw.exe`를 바로 연다.
- 둘 다 서명하지 않았다: 브라우저로 받은 것은 처음 열 때 SmartScreen이 묻는다("추가 정보" → "실행"). Visual C++ 재배포 패키지는 필요 없다.

Windows에서 알아 둘 것:

- 시작 메뉴와 탐색기에서는 `subline-terminalw.exe`(콘솔 창 없이 `subline-terminal.exe`를 띄운다)로 연다. 그 stderr는 `%LOCALAPPDATA%\subline-terminal\terminal.log`에 남는다.
- 설정 파일은 `%USERPROFILE%\.config\subline-terminal\config.toml`이다(Git Bash 밖에서도 같다). 글꼴을 정하지 않으면 Cascadia Mono, 없으면 Consolas다.
- 복사와 붙여넣기는 줄 끝을 Windows의 것(CR LF)으로 맞춘다.
- 셸은 `SHELL`이 Windows 경로로 가리키는 프로그램(Git Bash에서 연 창이면 bash), 없으면 `pwsh.exe`, 그다음 `powershell.exe`다. PowerShell 연동은 프롬프트의 경계와 지금 폴더만 알린다. 내장 프롬프트 테마는 bash에서만 돈다.
- 창마다 프로세스가 하나다. 로그오프와 재부팅에서 세션이 끝난다. 데몬을 작업 관리자에서 끝내면 셸이 남는다.
- Ctrl+클릭한 링크는 `http`·`https`·`mailto` 주소만 브라우저·메일 프로그램이 연다. 파일 링크와 설정 파일은 메모장에, 폴더는 탐색기에 열고, 프로그램은 실행하지 않는다.
- 없는 것: 알림 배너(작업 표시줄 단추가 깜박인다), 창의 투명도.
- 실행 파일 옆이나 `PATH`에 `conpty.dll`과 `OpenConsole.exe`(Windows Terminal의 것)가 있으면 시스템의 conhost 대신 그것을 쓴다.

## 활용

### 창과 세션

| 하는 일 | 명령 |
| --- | --- |
| 창 열기 (설정 `start`대로: 마지막에 닫은 나눈 창, 최근 세션, 또는 새 세션) | `subline-terminal` |
| 세션 목록을 먼저 보며 열기 | `subline-terminal pick` |
| 새 세션으로 창 열기 | `subline-terminal new [NAME]` |
| 있는 세션에 창으로 붙기 | `subline-terminal attach NAME` |
| 지금 터미널(VS Code 등) 안에서 붙기 | `subline-terminal attach --here [--create] NAME` |
| 셸 대신 프로그램을 도는 세션 (`--name`이 없으면 이름은 프로그램 파일 이름) | `subline-terminal run [--name NAME] [--] PROGRAM [ARGS...]` |
| 창 없이 세션만 만들기 (이름을 찍는다) | `subline-terminal new -d [NAME]`, `subline-terminal run -d [--name NAME] [--] PROGRAM [ARGS...]` |
| 지금 세션 옆의 pane에 세션 띄우기 (이름을 찍는다, 아래 "프로그램이 옆에 띄우기") | `subline-terminal run --beside [--focus] [--name NAME] [--] PROGRAM [ARGS...]`, `subline-terminal attach --beside [--focus] NAME` |
| Claude Code의 teammate를 옆의 pane에 (macOS, Linux, 아래 "Claude Code의 agent teams") | `subline-terminal claude [ARGS...]` |
| 세션 목록 (이름, 상태, 제목을 탭으로 나눠) | `subline-terminal ls` |
| 세션 목록을 JSON으로, 바뀔 때마다 한 줄씩 | `subline-terminal ls --json`, `subline-terminal ls --watch` |
| 지금 세션 (JSON), 지금 세션의 상태 알리기 | `subline-terminal self`, `subline-terminal status busy\|idle\|waiting\|done\|error [NOTE]`, `status clear` |
| 같은 git 작업 트리에서 일하는 다른 세션 | `subline-terminal peers [--json]` |
| 세션이 어떤 상태가 되기를 기다리기 | `subline-terminal wait NAME --for STATE[,STATE…] [--next] [--timeout 20m]` |
| 세션 끝내기 | `subline-terminal kill NAME` |
| 세션에 글 보내기 | `subline-terminal send NAME TEXT` |
| 세션의 글 읽기 (스크롤백까지, `-n`이면 마지막 그만큼의 행) | `subline-terminal capture NAME [-n LINES]` |
| 세션에서 친 명령들 (종료 코드, 걸린 시간, 명령) | `subline-terminal history NAME` |
| 세션에서 한 줄 실행하고 끝나기를 기다리기 | `subline-terminal exec NAME -- COMMAND...` |
| 데몬을 디스크의 새 버전으로 바꾸기 | `subline-terminal upgrade` |

- 이름을 주지 않으면 비어 있는 첫 숫자(`1`, `2`, …)가 이름이다. `run`의 세션은 프로그램 파일 이름으로 짓는다(겹치면 `-1`, `-2`).
- pane이나 창을 닫으면(Ctrl+Shift+W, macOS는 Cmd+W도. pane이 하나면 창이 닫힌다) 세션에서 떨어질 뿐이다. 다시 `subline-terminal`이나 `attach NAME`으로 붙는다. 다시 붙을 때 화면과 스크롤백은 데몬이 갖고 있던 그대로다.
- 세션 상태는 `attached (창 수)`, `detached`, `ended (종료 코드)`다. 끝난 세션은 치울 때까지 목록에 남는다.
- 같은 세션을 두 창이 볼 수 있다. 세션 크기는 마지막으로 입력했거나 포커스를 받은 창을 따른다.
- 세션 안에는 `SUBLINE_TERMINAL_SESSION`(만들 때의 세션 이름)과 `SUBLINE_TERMINAL_ID`(세션 번호, 이름을 바꿔도 그대로)가 있다.

### pane

창 하나를 pane 여럿으로 나눠 세션을 나란히 본다. pane마다 세션 하나를 보이고, 키는 포커스를 가진 pane에 간다.

| 키 (기본값) | `[keys]`의 이름 | 하는 일 |
| --- | --- | --- |
| Ctrl+Shift+D | `split` | 새 pane, 새 세션(지금 세션의 폴더에서). 자리는 배치(`panes.layout`)가 정한다 |
| (없음, macOS Cmd+D·Cmd+Shift+D) | `split-right`, `split-down` | 오른쪽·아래에 나누기 |
| Ctrl+Shift+←→↑↓ | `focus-left` 등 | 그쪽의 pane으로. 여럿이면 마지막에 포커스를 가졌던 것. 맨 왼쪽 pane에서 ←는 사이드바의 세션 목록으로, 목록에서 ↑↓는 세션 고르기, →는 pane으로 |
| Ctrl+Shift+] · [ (macOS Cmd+] · [도) | `next-pane`, `previous-pane` | 다음·이전 pane |
| Ctrl+Shift+M | `promote-pane` | 포커스의 pane을 master 자리로 (master stack에서) |
| Ctrl+Shift+S | `resize-panes` | 키로 크기와 위치 바꾸기(아래) |
| Ctrl+Shift+Enter (macOS Cmd+Shift+Enter도) | `zoom-pane` | 포커스의 pane만 터미널 영역 전체에 보이기, 다시 누르면 되돌리기 |
| (없음) | `move-pane-left` 등 | 그쪽의 pane과 자리 바꾸기 |
| Ctrl+Shift+W (macOS Cmd+W도) | `close-pane` | pane 닫기. 세션은 목록에 남는다. 마지막 pane이면 창이 닫힌다 |
| (없음) | `equalize-panes`, `retile-panes`, `pane-to-window`, `close-window` | 크기 고르게, 배치 모양으로 다시, pane의 세션을 새 창으로, 창 닫기 |

- pane의 키(←→↑↓, ] [, M, S, Enter)는 나눈 창에서만 터미널이 가진다. pane이 하나일 때는 프로그램에 간다. 사이드바가 보이는 동안은 pane이 하나여도 ←를 터미널이 가지고(목록으로 간다), 목록이 키를 가진 동안은 ↑↓→도 가진다. 그 밖에는 프로그램에 간다. I·J·K·L 같은 키로도 옮기려면 `[keys]`의 `focus-up`·`focus-left`·`focus-down`·`focus-right`에 준다. 처음 나눌 때 창 아래 줄이 그 키들을 한 번 알려 준다.
- 다른 pane을 누르거나 탭하면 포커스만 옮긴다(프로그램에는 가지 않는다). 조합 중인 글은 포커스가 옮겨 가기 전에 원래 pane에 들어간다.
- 휠과 손가락의 스크롤, 핀치는 그 아래의 pane이 받는다(포커스는 그대로).
- pane 사이의 경계를 끌면 크기가 바뀌고, 두 번 누르면 고르게 된다.
- `resize-panes`(Ctrl+Shift+S) 동안은 pane 아래 줄에 키가 보인다. ←→는 포커스의 pane의 오른쪽 경계(없으면 왼쪽)를 4칸씩, ↑↓는 아래 경계(없으면 위)를 2행씩 옮긴다. Shift와 함께면 네 배다. Ctrl+방향키는 그쪽의 pane과 자리를 바꾸고, `m`은 master와 바꾸고, `=`는 고르게 한다. Esc·Enter로 끝내고, 다른 키(한글 입력 포함)도 끝내며 프로그램에는 가지 않는다. 다른 pane·사이드바·palette로 키가 가거나 창이 포커스를 잃어도 끝난다. macOS는 Ctrl+방향키를 Spaces·Mission Control이 쓰므로, 시스템 설정에서 풀지 않았다면 command palette의 `move-pane-*`를 쓴다. 세션의 크기는 마지막 키에서 0.1초 뒤에 바뀐다.
- 한 pane만 보기(Ctrl+Shift+Enter, pane 머리를 두 번 누르기, 메뉴의 [한 pane만 보기]): 포커스의 pane이 머리 없이 터미널 영역 전체를 차지하고, 상단바에 `pane 2/3만`처럼 보인다. 가려진 pane의 세션은 크기가 그대로다. 포커스를 옮기거나 나누거나 배치를 바꾸면 먼저 풀린다. 핫 리스타트 뒤에도 그대로다.
- pane 머리를 누르면 포커스만 옮긴다. 오른쪽 끝의 ✕는 그 pane을 닫는다. 머리를 끌면(손가락은 길게 누른 뒤) pane을 옮긴다: 다른 pane의 변에 놓으면 그 pane과 반씩 나누고, 가운데에 놓으면 둘이 자리를 바꾸고, 창 가장자리에 놓으면 그 변 전체에서 1/3을 받는다. Esc로 그만둔다.
- 나눌 자리가 모자라면(pane마다 20칸 × 5행) 열지 않고 창 아래 줄에 말한다.
- 창이 좁아지면 먼저 사이드바가 접히고(pane들이 가장 작을 때의 너비가 남지 않으면), 그래도 pane들이 들어가지 않으면 포커스의 pane만 보인다(한 pane만 보기와 같은 모습). 그동안 포커스 키는 보이는 pane을 바꾸고, 나누기·[옆에 열기]·옮기기·크기 바꾸기·한 pane만 보기·배치 바꾸기는 창 아래 줄에 이유를 말하고 하지 않는다. 넓어지면 되돌아간다.
- 사이드바는 창의 pane들이 보이는 세션에 표시를 한다. 그런 세션을 고르면 그 pane으로 포커스가 간다. Ctrl+Tab과 최근 세션 고르기는 그 세션들을 건너뛴다. 사이드바의 세션 메뉴와 command palette의 [옆에 열기], 목록의 Ctrl+Enter(`list-open-beside`)는 그 세션을 새 pane에 연다.
- 포커스가 없는 pane에서 벨이나 알림이 오면 그 pane의 머리에 `!`를 단다. 창에 포커스가 없을 때는 알림을 띄운다.
- 다른 곳에서 목록에서 지운 세션의 pane은 닫힌다(pane이 하나면 최근 세션으로 간다).
- 창이 핫 리스타트하면 pane과 배치를 그대로 연다. 그사이 없어진 세션의 pane은 빠진다.
- pane이 둘 이상인 창을 닫으면 그 배치(배치 방식, 모양, 비율, 세션, 포커스, 한 pane만 보기)를 데몬이 맡는다. `start = "recent"`로 여는 창(`subline-terminal`)은 가장 최근에 닫은 배치를 되살린다. 열 때마다 닫은 창이 최근 것부터 하나씩 돌아오고, 다 돌아오면 지금처럼 최근 세션을 연다. 그사이 이름을 바꾼 세션은 바뀐 이름으로, 지운 세션과 다른 창이 보이는 세션은 그 pane을 닫은 것처럼 빠진다. macOS에서 Cmd+Q로 앱을 끝내면 모든 창(pane이 하나인 창도)의 배치를 한꺼번에 맡기고, 다음에 앱을 열면 그 창들이 연 순서대로 다시 열린다. 데몬이 끝나거나 재부팅하면 맡긴 배치는 사라진다(최근 8번까지).
- 배치는 command palette의 [배치: master stack], [배치: BSP]로 바꾼다. 설정은 `[panes]`에:

```toml
[panes]
layout = "master-stack"   # 또는 "bsp": 포커스의 pane을 긴 쪽으로 반 나눈다
master = 0.667            # master stack에서 master의 너비
dim = 0.3                 # 포커스가 없는 pane을 흐리게, 0이면 그대로
```

### 프로그램이 옆에 띄우기

세션 안의 프로그램은 제 옆의 pane에 다른 세션을 띄울 수 있다. 도우미를 띄워 일을 나눠 맡기는 프로그램을 위한 것이다.

- `run --beside [--name NAME] -- PROGRAM`은 새 세션에서 PROGRAM을 띄우고, 이 명령을 부른 세션을 보이는 창에 그 세션을 pane으로 연다(배치가 새 pane을 두는 자리에). `attach --beside NAME`은 있는 세션을 그렇게 연다.
- 키는 부른 쪽 pane에 그대로 있다. 사람이 칠 때처럼 새 pane으로 옮기려면 `--focus`. 한 pane만 보던 창은 모든 pane을 다시 보인다.
- 창이 pane을 열었다고 답하면(5초까지 기다린다) 세션 이름을 찍는다. 띄우지 못하면(부른 세션을 보이는 창이 없다, 자리가 모자라다, 답이 없다) 이유를 stderr에 쓰고 이름을 찍고 0으로 끝난다. 세션은 목록에 남아 사이드바에서 열 수 있다.
- 옆에 띄운 세션은 부른 세션을 기억한다(`ls --json`의 `beside`, 부른 세션의 id). 부른 세션을 목록에서 지우면 없어진다.

도우미를 띄우고 일을 맡겨 끝나기를 기다리는 흐름은 있는 명령으로 한다. 결과는 도우미가 파일로 쓰게 한다(`capture`는 스크롤백까지만 읽는다).

```sh
name=$(subline-terminal run --beside --name helper-1 -- my-helper)
subline-terminal send "$name" $'Summarize src/ into /tmp/helper-1.md, then stop.\r'
subline-terminal wait "$name" --for idle,waiting,done --next --timeout 20m
cat /tmp/helper-1.md
```

### Claude Code의 agent teams (`subline-terminal claude`)

macOS와 Linux에서, 세션 안에서 `claude` 대신 `subline-terminal claude [ARGS...]`로 띄우면 agent teams의 teammate가 그 옆의 pane에 뜬다. Claude Code가 tmux 안에서 teammate를 tmux pane에 띄우는 길을 그대로 쓴다.

- `claude --teammate-mode tmux ARGS...`를 실행하고, 그 프로세스에만 `TMUX`, `TMUX_PANE`과 PATH 맨 앞의 `tmux`(상태 폴더의 `tmux-shim/tmux`, subline-terminal을 가리키는 링크)를 준다. 셸과 teammate의 세션에는 없고, Claude Code가 띄운 프로그램에서 `subline-terminal run --beside` 따위로 만든 세션에도 넘어가지 않는다. ARGS는 그대로 붙으므로 `subline-terminal claude --resume`이나 하위 명령도 된다. agent teams는 Claude Code 쪽 설정으로 켠다.
- teammate는 각각 세션이고, 리더 세션 옆에 띄운 세션이다(`ls --json`의 `beside`). 이름은 Claude Code가 정한 teammate 이름이다(겹치면 `-1`). 키는 리더에 남는다.
- 리더를 보이는 창이 없거나 자리가 모자라 pane으로 보이지 못해도 teammate는 돈다. 사이드바에서 열 수 있다.
- 리더는 그림(kitty 그래픽)을 그리지 않는다: Claude Code가 tmux 안이라고 여겨 passthrough를 묻고, 없다는 답을 받는다. 복사는 된다.
- 이 `tmux`는 Claude Code가 부르는 명령만 안다. 모르는 명령은 1로 끝나고, 그 명령 줄이 상태 폴더의 `terminal.log`에 남는다. Claude Code를 새 버전으로 올린 뒤 teammate가 뜨지 않으면 거기를 본다.
- Windows에는 없다. teammate는 in-process로 돈다.

### 사이드바

| 키 (기본값) | 하는 일 |
| --- | --- |
| Ctrl+Shift+L (macOS Cmd+L) | 목록이 키를 갖는다: 찾기, ↑↓로 고르며 미리보기, Enter로 바꾸기, Esc로 터미널에 돌아가기 |
| Ctrl+Shift+B | 사이드바 접기·펴기 (창마다) |
| Ctrl+Tab, Ctrl+Shift+Tab | 다음·이전 세션을 이 창에 (Ctrl+PageDown·PageUp은 프로그램에 간다) |
| Ctrl+Shift+T | 이 창에 새 세션 (지금 세션의 폴더에서) |
| Ctrl+Shift+N (macOS Cmd+N) | 새 창, 새 세션 |
| Ctrl+Shift+R | 지금 세션 이름 바꾸기 |
| Ctrl+Shift+Q | 지금 세션 끝내기: 한 번 묻고, 한 번 더 누르면 끝낸다. 창은 남는다. 끝난 세션에서는 치운다 |
| Ctrl+1~9 (macOS Cmd+1~9도) | n번째 돌고 있는 세션 |
| Ctrl+Shift+PageUp · PageDown | 세션을 목록에서 한 칸 위·아래로(`move-session-up`, `move-session-down`): 목록이 키를 가진 동안은 고른 세션, 아니면 보고 있는 세션 |
| Ctrl+Shift+J (macOS Cmd+J도) | 사람을 기다리는 다음 세션: waiting, 없으면 done·error, 없으면 벨이 울린 것, 없으면 안 본 출력이 있는 것 |
| Ctrl+Shift+, (macOS Cmd+,) | 설정 탭 |
| Ctrl+Shift+/ (macOS Cmd+Shift+/도) | 도움말 탭(`help`): 이 터미널이 무엇인지와 자주 쓰는 키를 지금 걸린 대로 보인다. ↑↓·휠로 스크롤, Esc로 닫는다 |

- 사이드바 맨 위에 [+ 새 세션]과 [찾기], 맨 아래에 [? 도움말]과 [⚙ 설정] 단추가 있다. 접기는 상단바 왼쪽 끝의 단추다.
- 찾는 말이 있으면 [+ 새 세션]이 그 이름으로 만든다. 찾은 세션이 없으면 Enter도 그렇게 한다.
- 세션 아래에는 그 세션의 마지막 줄들이 보인다(`sessions.preview_lines`, 기본 2): 가장 새 명령의 출력 끝, 프롬프트 표시가 없으면 화면의 끝이다. Claude Code는 hook을 걸어 두면 보낸 프롬프트와 마지막 답변의 끝이 보인다(걸지 않으면 입력 칸 둘레의 글이 보인다).
- 숫자로 붙은 이름(`1`, `2`)은 세션에 제목이 있으면 제목으로 보인다.
- 세션이 많거나 창이 작으면 사이드바 맨 위의 `Simple`을 누른다: 세션마다 이름과 시간만 한 행에 보인다. 다시 누르면 돌아온다.
- 목록은 돌고 있는 세션 먼저, 만든 순서다. 순서는 바꿀 수 있다: 세션을 끌어 놓거나(마우스와 펜은 누른 채 끌고, 손가락은 길게 눌러 메뉴가 뜬 뒤 그대로 끈다. Esc로 그만둔다) Ctrl+Shift+PageUp·PageDown을 누른다. 돌고 있는 세션끼리만 옮기고, 찾는 말이 있는 동안은 옮기지 않는다. 순서는 데몬이 가져서 모든 창, `ls`, Ctrl+1~9가 같이 따르고 핫 리스타트 뒤에도 남는다. 안 본 출력, 벨, 알림(OSC 9 등)이 배지로 붙는다.
- 세션의 둘째 줄은 프로그램이 알린 상태로 시작한다: `▸` busy, `?` waiting, `✓` done, `✕` error. 그 뒤는 알린 메모, 없으면 제목이다.
- 세션을 여럿 골라 한꺼번에 끝낼 수 있다. Shift를 누른 채 세션을 누르면 보고 있는 세션(또는 마지막에 그냥 누른 세션)부터 그 세션까지 모두 고르고, Ctrl(macOS는 Cmd, 거기서 Ctrl+누름은 오른쪽 버튼이다)을 누른 채 누르면 그 세션 하나를 더 고르거나 뺀다(처음 고를 때는 보고 있는 세션도 함께 고른다). 목록이 키를 가진 동안 Shift+↑↓도 고른다. 고른 세션은 `✓`와 짙은 바탕으로 보인다. 고른 세션 가운데 하나를 오른쪽 버튼으로 누르면 [고른 세션 모두 종료]가 나오고, 목록의 끝내기 키(Ctrl+X, Delete)도 한 번 묻고 모두 끝낸다(끝난 세션은 목록에서 지운다). 그냥 누르거나 Esc를 누르거나 키가 터미널로 돌아가면 고른 것이 풀린다.
- 세션이 자리보다 많으면 목록 오른쪽 변에 스크롤바가 보인다(위치만 보이고 끌지는 못한다). 휠, 트랙패드의 두 손가락, 손가락으로 끌기가 목록을 넘긴다.
- 세션을 오른쪽 버튼으로 누르면(손가락은 길게) 메뉴가 나온다: 이름 바꾸기, 종료, 새 창에 열기, 옆에 열기.
- 목록에서 ^D는 한 번 묻고, 한 번 더 누르면 이 창의 pane들이 보이는 세션 말고 모두 끝낸다.

목록·설정·명령 기록·찾기가 키를 가진 동안의 키도 `[keys]`에서 바꾸고 끈다. 화면의 안내는 지금 걸린 키를 보인다.

| 화면 | `[keys]`의 이름 | 기본값 | 하는 일 |
| --- | --- | --- | --- |
| 목록 | `list-new` | Ctrl+N | 새 세션 (찾던 말이 이름) |
| 목록 | `list-rename` | Ctrl+R | 고른 세션 이름 바꾸기 |
| 목록 | `list-end` | Ctrl+X, Delete | 고른 세션 끝내기 (두 번), 끝난 세션은 치우기 |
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
| 명령 기록 | `history-copy` | Ctrl+C (macOS Cmd+C도) | 고른 명령의 출력 복사 |
| 명령 기록 | `history-copy-command` | Ctrl+Y | 고른 명령의 글만 복사 |
| 명령 기록 | `history-copy-both` | Ctrl+B | `$ 명령`과 그 아래 출력을 함께 복사 |
| 명령 기록 | `history-insert` | Ctrl+Enter | 고른 명령을 프롬프트에 넣는다(실행하지 않는다). 셸이 foreground일 때만 |
| 찾기 | `find-older` | Enter | 앞의(더 오래된) 찾은 곳으로 |
| 찾기 | `find-newer` | Shift+Enter | 뒤의 찾은 곳으로 |

↑↓, PageUp·PageDown, Home·End, Enter, Esc, Backspace, Tab은 어느 화면에서나 같고 바꾸지 못한다. PageUp·PageDown은 목록(세션, 설정, 테마와 글꼴, 도움말)을 한 화면씩 옮긴다.
- 창이 좁으면(목록 + 40칸 미만, 나눈 창은 목록 + pane들이 가장 작을 때의 너비 미만) 사이드바가 저절로 접힌다. 새 창이 접힌 채 열리게 하려면 `sessions.sidebar = false`.

### 그 밖의 키

복사 Ctrl+Shift+C, 붙여넣기 Ctrl+Shift+V, 찾기 Ctrl+Shift+F, 이전·다음 프롬프트 Ctrl+Shift+Z·X, 마지막 명령의 출력 복사 Ctrl+Shift+Y, 그 출력을 편집기로 열기 Ctrl+Shift+O(명령 기록에서는 고른 명령의 출력. 스크롤백 전체는 command palette의 `open-scrollback`. 파일은 캐시 폴더의 `subline-terminal/output/`에 쓰고 `open.file`의 프로그램이 연다. 하루가 지난 파일은 다음에 쓸 때 지운다), 긴 줄 접기·펴기 Ctrl+Shift+G, 글자 크기 Ctrl+=/-/0. macOS는 관례가 있는 것에 Cmd 조합을 함께 건다. macOS의 Cmd+←/→는 줄의 처음·끝으로(프로그램에 Home·End를 보낸다) 간다. Cmd+Backspace는 줄 처음부터 커서까지(Ctrl+U), Cmd+Fn+Delete는 커서부터 줄 끝까지(Ctrl+K) 지운다. 기본 키에는 Alt(Option)를 쓰지 않는다(창 관리자가 쓴다). 한 단어 앞·뒤와 다음 단어 지우기는 `[keys]`의 `word-back`·`word-forward`·`delete-word-forward`에 키를 주면 된다. Ctrl+Shift+K(macOS Cmd+K도)는 스크롤백을 지우고 프롬프트를 화면 맨 위에 남긴다. 모든 키와 설명은 `subline-terminal config schema`에 있다.

키보드로 선택하기(Ctrl+Shift+Space): 화면에 선택 커서가 생기고 vi처럼 움직인다. `h j k l`·방향키, `w b e`(낱말), `0 ^ $`(행의 처음·첫 글자·끝), `g G`(스크롤백의 맨 위·맨 아래), `H M L`(화면의 위·가운데·아래), Ctrl+U·Ctrl+D(반 화면), PageUp·PageDown. `v`로 글자 단위, `V`로 행 단위 선택을 시작하고 `o`로 반대쪽 끝으로 간다. `y`나 Enter가 복사하고 끝낸다. Esc는 선택을 풀고, 한 번 더 누르면 끝낸다. 스크롤백으로 넘어가는 긴 선택도 된다. 긴 줄을 접지 않고 보는 중(Ctrl+Shift+G)에는 쓰지 못한다.

끝난 명령 알림: 셸의 명령이 `notify.command_after`초(기본 30, 0이면 끔)보다 오래 걸려 끝나면, 창에 포커스가 없거나 창이 다른 세션을 보이고 있을 때 알림을 띄운다(세션 이름, 명령, 종료 코드, 걸린 시간). 셸 연동이 있는 세션에서만 된다.

붙여넣기: 여러 행의 글을 bracketed paste를 켜지 않은 프로그램에 붙이면(행마다 실행될 수 있다) 아래 줄에 몇 행인지와 첫 행을 보이고 묻는다. Enter는 붙이고 다른 키는 그만둔다. `paste.confirm`으로 바꾼다: `unbracketed`(기본), `multiline`(늘 묻는다), `never`. 탭과 줄바꿈 말고의 제어 문자는 붙이지 않는다. 가운데 클릭은 묻지 않는다.

스크롤은 픽셀 단위이고 관성이 있다. 두 손가락으로 핀치하면 글자 크기가 아니라 보기만 확대한다(열 × 행은 그대로).

선택: 마우스로 끌면 글자, 두 번 누르면 낱말, 세 번 누르면 행 단위다. 손가락은 길게 눌러 끈다. 고른 글은 주 선택(primary)이 되고 가운데 클릭이 그것을 붙인다. Ctrl+Insert·Shift+Insert도 복사·붙여넣기이고, Ctrl+Shift+A는 화면 전체를 고른다. 오른쪽 버튼(손가락은 길게 눌렀다 놓기)은 그 자리에 [링크 열기](링크 위일 때)·[복사](고른 것이 있을 때)·[붙여넣기]·[새 창]과 pane의 항목이 든 메뉴를 띄운다. 다른 곳을 누르거나 키를 치거나 휠을 굴리면 닫힌다.

스크롤: Shift+PageUp·PageDown은 한 화면씩, Shift+Home·End는 맨 위·맨 아래로 간다(전체 화면 프로그램에서는 프로그램에 간다). 위를 보는 동안 출력이 오면 오른쪽 아래에 "새 출력 ↓"이 뜬다. 스크롤하는 동안 오른쪽 가장자리에 스크롤바가 보이고(프롬프트와 찾은 곳에 눈금), 끌 수 있다.

찾기는 히스토리와 화면 전체에서 행마다 찾는다. 찾는 말이 소문자뿐이면 대소문자를 가리지 않는다. 정규식은 아니다. 마지막 명령의 출력 복사는 출력이 화면을 넘어도 통째로 복사한다.

긴 줄을 편 동안(Ctrl+Shift+G)은 옆으로 스크롤한다: 손가락(처음 간 방향으로 축이 고정된다), Shift+휠, 가로 휠. 치는 동안은 커서를, 찾을 때는 찾은 곳을 따라간다. 옆으로 옮긴 동안 아래쪽에 가로 스크롤바가 보이고 끌 수 있다. `wrap = false`면 창이 편 채로 열린다. 프로그램이 스스로 나눠 찍은 줄과 전체 화면 프로그램은 펴지지 않고, 2000칸을 넘는 줄은 잘린다.

Ctrl+글자는 프로그램의 키라 터미널의 동작은 Ctrl+Shift에 둔다. 글자 크기의 +, −, 0만 Ctrl만으로도 된다.

그림: kitty 그래픽 프로토콜을 받는다(`fastfetch --logo-type kitty-direct`, yazi, `chafa -f kitty`). 움직이는 그림과 sixel은 없다.

### 링크와 파일 경로

Ctrl+클릭(손가락은 길게 눌러 [링크 열기])이 화면의 글을 연다. 마우스를 올리면 열 수 있는 것에 밑줄이 그어진다. 마우스를 쓰는 프로그램(Claude Code, vim 등) 안에서도 링크 위의 Ctrl+클릭은 링크를 연다(밑줄은 Ctrl을 누른 동안 보인다).

- 주소: 프로그램이 표시한 링크(OSC 8)와 `https://`·`http://`·`file://`·`ftp://`·`mailto:`로 시작하는 글. 다음 행으로 접힌 것도 하나로 읽는다.
- 파일 경로: 실제로 있는 파일이나 폴더일 때만 링크다. 절대 경로, `~/`, 세션의 폴더, 그 git 작업 트리의 맨 위 폴더 순으로 찾는다. `/`나 `.`이 없는 낱말은 찾지 않는다.
- 경로 뒤의 위치: `src/main.rs:12:5`, `src/main.rs:12`, `index.ts(12,5)`, `README.md#L12`, `File "app.py", line 12`.
- 문장 속의 경로: 백틱·따옴표·괄호로 싸인 것은 그 안만 본다. 뒤에 붙은 조사와 문장 부호는 뗀다(`apps/page.tsx에서는` → `apps/page.tsx`).
- 편집기에서 그 줄로 열려면 `open.file`에 `{line}`·`{col}`을 쓴다(위치가 없으면 1).

  ```toml
  [open]
  file = "code --goto {}:{line}:{col}"   # VS Code
  # file = "zed {}:{line}:{col}"
  ```
- `ssh`가 돌고 있는 세션에서는 세션의 폴더에서 찾지 않는다(글은 다른 기계의 것이다).
- 키로 고르기(Ctrl+Shift+E, macOS는 Cmd+Shift+E도): 보이는 화면의 링크, 파일 경로, git 해시(16진수 7~40자)마다 바로 앞 칸에 글자 라벨이 붙고 상자로 둘러진다(행의 처음이라 앞에 칸이 없으면 라벨이 있는 동안 화면이 한두 칸 오른쪽으로 밀린다)(`a s d f g h j k l`, 아홉을 넘으면 두 글자). 그 글자를 치면 링크와 경로는 열고 해시는 복사한다. Shift와 함께 치면 무엇이든 복사한다(경로는 전체 경로로). 다른 키는 그만둔다. 모양은 `hints.style`(`box` 상자, 기본 / `underline` 밑줄만 / `label` 라벨만), 색은 `hints.color`(`yellow` 기본, `red`·`green`·`blue`·`magenta`·`cyan`: 색 테마의 그 색을 따른다)로 바꾼다.

### 세션에 글 보내기

`send`는 TEXT를 그대로 바이트로 보낸다. 줄바꿈은 붙이지 않으므로 명령을 실행하려면 직접 넣는다.

```sh
subline-terminal new -d build                 # 창 없이 build 세션
subline-terminal send build $'cargo test\n'   # 그 세션에서 cargo test 실행
subline-terminal attach build                 # 나중에 창으로 본다
```

`--wait [시간]`을 붙이면 보낸 뒤 세션의 출력이 오고 그 시간(기본 `500ms`, `1s`·`2m`처럼) 동안 더 오지 않을 때까지 기다린다. 그 뒤 `capture`로 읽는다. 셸의 명령이면 그 명령이 끝날 때까지 기다리는 `exec`가 맞고, `--wait`는 REPL처럼 프롬프트를 표시하지 않는 프로그램에 쓴다. 입력의 echo도 출력이므로, 말없이 오래 계산하는 프로그램에는 시간을 넉넉히 준다. spinner처럼 쉬지 않고 그리는 프로그램(Claude Code 등)은 잠잠해지지 않으니 `wait NAME --for idle,waiting`을 쓴다. `--timeout`(기본 1분)이 지나면 코드 2로 끝나고, 세션이 끝나면 곧 끝난다. 기다리는 동안 세션의 이름이 바뀌거나 세션이 목록에서 사라지면 오류다.

```sh
subline-terminal send py $'print(sum(range(10)))\n' --wait
subline-terminal capture py -n 3
```

`send`와 `ls`, `kill`은 데몬을 띄우지 않는다. 데몬이 없으면 `send`·`kill`은 오류로 끝나고 `ls`는 아무것도 찍지 않는다.

### 세션을 다른 프로그램과 같이 쓰기

사람이 창으로 보는 세션에서 다른 프로그램(스크립트, 에이전트)이 명령을 돌리고 결과를 받는다.

```sh
SHELL=bash subline-terminal new -d work       # 설정의 shell이 없으면 만드는 쪽의 $SHELL로 뜬다
subline-terminal attach work                  # 사람은 창으로 본다
subline-terminal exec work -- 'make && make test'
echo $?                                       # 그 줄이 끝난 상태
subline-terminal capture work -n 40           # 마지막 40행을 텍스트로
subline-terminal history work                 # 친 명령들
```

- `exec`는 COMMAND를 띄어 이어 한 줄로 프롬프트에 친다(따옴표 안의 파이프·`&&`는 셸이 읽는다). 다음 프롬프트가 오면 그 명령의 출력만 찍고 그 종료 코드로 끝난다. 출력이 없던 명령은 아무것도 찍지 않는다.
- 프롬프트는 셸 연동(OSC 133)이 알려 주므로, `exec`·`history`는 연동이 있는 셸(bash, PowerShell)의 세션에서만 된다. 연동이 없는 셸이면 `exec`는 5초 뒤 "shows no prompts"로 끝난다.
- 그 세션에서 명령이 아직 돌고 있거나, 전체 화면 프로그램(vim, less)이 떠 있거나, 셸이 끝났으면 `exec`는 치지 않고 끝난다(친 글이 그 프로그램에 가기 때문이다). 사람과 프로그램이 같은 세션에 동시에 치면 글이 섞이므로 세션을 나눈다.
- 명령의 출력이 스크롤백(10000행)보다 길면 그 명령의 프롬프트가 밀려 나가 어떻게 끝났는지 알 수 없다. `exec`는 그렇다고 말하고 끝난다.
- `capture -n`은 행을 센다: 터미널이 접은 긴 줄은 여러 행으로 나온다.
- `capture`·`history`·`exec`는 세션에 붙지 않는다: 창의 수도 세션 크기도 그대로다.

### 세션의 상태와 같은 트리의 다른 세션

세션마다 지금 무엇을 하는지(`activity`: `busy`, `idle`, `waiting`, `done`, `error`)가 있고, 다른 프로그램은 그것을 읽는다. 연동이 없어도 터미널로 짐작하고, 프로그램이 직접 알리면 그것을 쓴다. 에이전트가 아니어도 된다(긴 빌드, 배포 스크립트, 사람의 메모).

```sh
subline-terminal ls --json                         # id, name, cwd, program, tree, repo, branch, activity, status, progress...
subline-terminal peers                             # 이 레포에서 일하는 다른 세션
subline-terminal status busy 'migrating the db'    # 이 세션: busy, 메모와 함께
subline-terminal status busy --edited src/db.rs    # 고친 파일을 메모에 (최근 셋)
subline-terminal status idle                       # 메모는 그대로
subline-terminal status clear
subline-terminal say 'Done: 3 files changed'       # 사이드바에 보일 이 세션의 마지막 줄(여러 줄이면 끝의 4줄)
subline-terminal say                               # 다시 화면의 끝을 보인다
```

- 짐작(`activity_told: false`): 셸이 앞에 있으면 idle, 앞의 프로그램이 3초 안에 출력했으면 busy, 마지막 출력 뒤에 벨이나 알림(OSC 9 등)을 냈으면 waiting, 그 밖에는 idle. 시각으로 바뀌는 것이라 `ls --watch`는 짐작이 바뀐 것만으로는 새 줄을 찍지 않는다.
- 알린 상태(`status`, `activity_told: true`)가 짐작보다 앞선다. 알린 때 앞에 있던 프로그램이 끝나거나 바뀌면 저절로 지워진다(셸에서 알린 것은 셸 앞에 다른 프로그램이 오면). `status STATE`만 주면 메모는 그대로이고, `--edited FILE`은 그 파일을 메모 `edited …`의 맨 앞에 더한다(트리 안이면 트리에서의 경로).
- 프로그램은 명령 없이 OSC 7501로도 알린다: `printf '\e]7501;state=working\e\\'`. `state`는 `working`(busy), `blocked`(waiting), `done`, `error`, `idle`, `clear`이고, `msg=`(base64)는 메모, `progress=`(0~100)는 진행률이다. `id`가 있는 보고(프로그램의 하위 작업)는 읽지 않는다. `OSC 7501 ; ?`로 물으면 같은 글로 답한다.
- `done`과 `error`는 그 세션을 다시 쓸 때(입력하거나 창이 포커스를 받을 때) `idle`이 된다.
- `tail`은 세션의 마지막 줄들이다(4줄까지): 프로그램이 `say`로 알린 것, 없으면 가장 새 명령의 출력 끝, 프롬프트 표시가 없으면 화면의 끝. 사이드바가 세션 아래에 보이는 것이다.
- `progress`는 앞의 프로그램이 알린 진행률(OSC 9;4: `cargo`, `systemd` 등)이다: `{"state": "normal"|"error"|"indeterminate"|"paused", "percent": 0~100}`, 알리지 않으면 `null`. 창에서는 상단바 아래 가장자리의 막대와 사이드바의 `40%`로 보인다.
- `tree`는 세션 폴더의 git 작업 트리, `repo`는 그 레포의 git 폴더, `branch`는 그 트리의 브랜치다. 같은 레포의 다른 worktree는 `tree`가 다르고 `repo`가 같다.
- `peers`는 상태를 알렸거나 에이전트로 알려진 프로그램(`claude`, `codex`, `gemini`, `aider`, `opencode`)이 도는 다른 세션 중, 같은 작업 트리의 것과 같은 레포의 다른 작업 트리의 것(브랜치와 함께)을 찍는다. 없으면 아무것도 찍지 않는다.
- `peers --changed`는 쉬지 않는(idle이 아닌) 세션만, 이 세션이 지난번 `peers`로 받은 것과 달라졌을 때만 찍는다. 에이전트의 hook에서 프롬프트마다 부르기 좋다.
- `wait NAME --for done,waiting`은 세션이 그 상태 중 하나가 되면 그 상태를 찍고 0으로 끝난다. 상태는 `busy`·`idle`·`waiting`·`done`·`error`·`ended`(알린 것이 없으면 짐작한 것). `--timeout`(`20m`, `90s`, `2h`, 숫자만이면 초)이 먼저 지나면 2, 세션이나 데몬이 없으면 1이다. `--next`는 처음 본 상태를 떠난 뒤에만 센다: 이미 `done`인 세션에 일을 보내고 그다음 `done`을 기다릴 때 쓴다.

  ```sh
  subline-terminal send agent $'review the changes in src/auth\n'
  subline-terminal wait agent --for done,waiting,error --next --timeout 20m
  subline-terminal capture agent -n 100
  ```
- `ls --watch`는 목록이 바뀔 때마다 JSON 한 줄을 찍고, 데몬이 새 버전으로 바뀌어도 이어 간다.

어떤 에이전트든 제 hook 체계에서 이 명령들을 부르면 된다: 시작할 때 `status idle ''`와 `peers`, 프롬프트마다 `status busy`와 `peers --changed`(찍은 것을 맥락에 넣는다), 파일을 쓴 뒤 `status busy --edited FILE`, 끝나면 `status idle`.

Claude Code에는 그것을 한 번에 하는 `subline-terminal hook claude`가 있다. hook의 JSON(stdin)을 읽어 위와 같이 한다(권한·질문·계획의 승인을 기다릴 때 waiting, API 오류로 끝나면 error, 세션이 끝나면 `status clear`). 세션의 터미널에서 대화형으로 도는 Claude Code만 상태를 알린다: 그 안에서 돈 `claude -p`나, 세션에서 띄운 편집기의 Claude 패널은 알리지 않는다. Claude Code는 상태를 터미널에도 직접 알리므로(OSC 7501) hook은 그것이 닿지 않을 때(tmux 안, 이전 버전)의 보완이고, 메모(고친 파일)와 `peers`는 hook으로만 온다. `~/.claude/settings.json`:

```json
{
  "hooks": {
    "SessionStart": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "PreToolUse": [{ "matcher": "AskUserQuestion|ExitPlanMode", "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "PostToolUse": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "PostToolUseFailure": [{ "matcher": "AskUserQuestion|ExitPlanMode", "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "Notification": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "Stop": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "StopFailure": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }],
    "SessionEnd": [{ "hooks": [{ "type": "command", "command": "subline-terminal hook claude" }] }]
  }
}
```

세션 밖이나 데몬이 없을 때는 아무것도 하지 않고 늘 성공으로 끝나므로, 다른 터미널에서 Claude Code를 써도 걸어 둘 수 있다.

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

### 셸 연동 (bash)

데몬은 bash 세션을 `--rcfile`로 띄워, 사용자의 `~/.bashrc`(macOS는 로그인 bash가 읽는 파일들)를 읽은 뒤 터미널의 연동을 붙인다. `.bashrc`는 고치지 않는다. 연동이 프롬프트의 경계(OSC 133)와 지금 폴더(OSC 7)를 알려, 이전·다음 프롬프트, 마지막 출력 복사, 새 세션의 폴더, 내장 프롬프트 테마(`prompt.theme`)가 돈다.

ssh 너머로 연동 가져가기: `shell_integration.ssh = true`면 세션에서 친 `ssh HOST`가 원격에서 연동이 붙은 bash를 띄운다(원격에 bash와 base64가 있을 때. 없으면 원격의 로그인 셸 그대로). 원격의 파일은 건드리지 않는다. 원격 명령·포트 포워딩(`-N`)·`-T`가 있거나 `~/.ssh/config`에 그 호스트의 `RemoteCommand`가 있으면 `ssh`는 원래대로 돈다. 설정은 새 세션부터 쓰인다. 원격의 로그인 셸이 bash가 아니어도 bash가 뜨는 것에 주의한다.

```toml
[shell_integration]
ssh = true
```

내장 프롬프트(`prompt.theme`): 기본 `shell`은 bash가 만든 프롬프트 그대로다(starship 등). 테마 이름을 주면 터미널이 프롬프트를 그린다. 실어 둔 테마는 설정 탭의 `prompt.theme`에서 Enter로 그림과 함께 보며 고르고, `subline-terminal prompt --demo [NAME…]`로도 본다. 내 테마는 설정 파일 옆 `themes/NAME.toml`이다: 잇는 모양(ribbon·pill·text), 한 줄·두 줄, 조각과 순서(dir·git·status·duration·time·session·host), 폴더 줄이기(full·short·base), 조각마다 앞글자와 색. 리본과 알약 글자는 터미널이 직접 그려 글꼴이 없어도 된다. 테마를 바꾸면 열린 세션에도 적용한다: 셸이 앞에 있는 세션은 곧 다시 그리고(치던 글은 그대로), 프로그램이 돌고 있으면 다음 프롬프트부터다. 연동 없이 연 세션은 설정 탭이 그 셸에서 칠 줄을 보인다. 여러 줄 명령을 치는 중(PS2)이면 그 줄이 하나 넘어간다.

bash 5 미만(macOS의 `/bin/bash` 3.2)에서는 프롬프트의 표시와 폴더만 된다. 명령의 표시와 걸린 시간, 프롬프트 다시 그리기가 없어 `exec`·`history`·끝난 명령 알림이 돌지 않는다. `PROMPT_COMMAND`가 배열이면(bash 5.1부터) 연동의 hook을 그 처음과 끝에 넣는다. 연동은 `TERM_PROGRAM=subline-terminal`일 때만 붙는다.

연동 없이 연 bash에서는 `eval "$(subline-terminal shell-integration bash)"`로 붙인다. PowerShell은 `subline-terminal shell-integration powershell | Out-String | Invoke-Expression`. zsh와 fish 연동은 두지 않는다.

### 설정

파일은 `$XDG_CONFIG_HOME/subline-terminal/config.toml`(기본 `~/.config/subline-terminal/config.toml`, macOS도 같다)이다. 없으면 모두 기본값이다. 창의 설정 탭(Ctrl+Shift+,)에서 고치면 이 파일에 쓰고, 파일을 손으로 고치면 열린 창이 곧 따른다.

```toml
font = "JetBrains Mono"   # 없으면 시스템의 고정폭. 설정 탭에서 Enter로 목록을 보고 고른다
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
decorations = "client"    # 제목 표시줄을 주지 않는 데스크톱에서
topbar_folders = 2        # 상단바의 폴더를 마지막 두 개만(…/git/subline-terminal). 0(기본)이면 전체 경로

[keys]
new-window = "Ctrl+N"
select-all = []           # 끄기
list-end = "Ctrl+X"       # 화면마다의 키도 여기에
```

- `subline-terminal config schema`: 키마다 설명, 종류, 기본값.
- `subline-terminal config check [FILE]`: 경고를 찍는다. 경고가 있으면 실패로 끝난다. 틀린 값과 모르는 키는 경고일 뿐이고 그 키는 기본값을 지킨다.
- 셸과 여는 프로그램(`shell`, `open.url`, `open.file`): 비워 두면 지금과 같다. 셸은 `$SHELL`, 없으면 로그인 셸, `/bin/sh`(Windows는 Windows 경로의 `SHELL`, 없으면 `pwsh`, `powershell`). 링크는 `xdg-open`, macOS는 기본 앱(파일은 `open -t`), Windows는 웹·메일 링크만 브라우저와 메일 프로그램이, 파일은 메모장이 연다. 값은 프로그램과 인자를 띄어 쓴 명령 줄이고, 띄어쓰기가 든 것은 `"…"`나 `'…'`로 묶는다(프로그램의 전체 경로 하나만이면 묶지 않아도 된다). 역슬래시는 그대로 간다. `open.url`·`open.file`은 링크나 경로를 `{}` 자리에, `{}`가 없으면 끝에 붙인다. 파일은 전체 경로와 `file:` 링크이고, 폴더는 늘 데스크톱이 연다. bash와 PowerShell은 인자 없이 줄 때만 셸 연동이 붙는다. 바꾼 셸은 그다음 새 세션부터 쓰고, 띄울 수 없는 명령은 로그(콘솔에서 띄웠으면 stderr, 아니면 `terminal.log`)에 남는다.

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
- 색 테마: catppuccin-mocha(기본)·macchiato·frappe·latte, dracula, nord, gruvbox-dark·light, solarized-dark·light, tokyo-night·storm·day, one-dark·light, rose-pine·moon·dawn, everforest·light, kanagawa, nightfox, night-owl, ayu-dark·light, github-dark·light, monokai, material. 설정 파일 옆 `colors/NAME.toml`로 더한다.
- 색 고치기: 설정 탭에서 색(`colors.foreground`…`colors.palette.15`)을 고치면 `[colors]`에 쓰지 않고 내 테마에 쓴다. 실어 둔 테마를 쓰고 있었으면 그 테마를 통째로 옮긴 `colors/NAME-custom.toml`을 만들어 `colors.theme`을 그것으로 바꾸고, 이미 내 테마면 그 파일을 고친다. Delete는 그 색을 바탕이 된 테마(파일의 `base`)의 색으로 되돌린다. 다른 테마로 바꾸면 고친 색이 따라오지 않는다. 손으로 `[colors]`에 적은 색(`background = "#000000"`, `palette = […]`)은 지금처럼 테마 위에 덮이고, 설정 탭에서 색을 고칠 때 내 테마로 옮겨진다. 내 테마 파일을 손으로 고쳐도 열린 창이 곧 따른다.
- 색을 치는 동안 색으로 읽히는 대로 창에 바로 보인다(Esc면 원래 색, 쓰지 않는다). 치는 중에 ↑↓는 밝기, ←→는 색상, PageUp·PageDown은 채도를 바꾼다. 16색은 여덟 색씩 두 줄이고, 고른 줄에서 ←→(또는 누르기)로 색을 고른다.
- 색 테마 목록(colors.theme에서 Enter)에서 Ctrl+D는 고른 테마를 친 이름의 내 테마로 복사하고, Ctrl+R은 내 테마의 이름을 바꾸고, Ctrl+X·Delete(두 번)는 내 테마를 지운다. 쓰고 있는 테마의 이름을 바꾸면 설정 파일도 따르고, 지우면 바탕이 된 테마로 돌아간다. 실어 둔 테마는 복사만 된다.
- 설정 탭이 넓으면(104칸~) 왼쪽에 분류(시작·프로그램·글자·색·창·프롬프트·언어·키)가 늘어서고 목록은 고른 분류만 보인다. Tab·Shift+Tab이 다음·이전 분류로 가고, 찾기는 전체에서 찾는다. 줄마다 설정의 이름이 화면의 언어로 나오고 파일의 키가 흐리게 뒤따른다. 아래 키 줄은 고른 줄에서 되는 것만 보이고, 오른쪽 위의 파일 경로를 누르면 설정 파일이 열린다.
- 설정 탭의 목록과 테마·글꼴 목록은 휠(트랙패드 두 손가락, 손가락 끌기)로 넘기고, 오른쪽 변의 스크롤바가 어디쯤인지 보인다. 고른 줄은 그대로 있고, 키를 누르면 고른 줄이 다시 보인다.
- 설정 탭에서 바꾸면 곧 파일에 쓴다. 파일의 주석과 순서는 그대로 둔다. 거절된 값은 친 그대로 남고 이유가 옆에 보인다. ←→는 숫자와 고르기를 바꾸고, Enter는 값을 치거나 누를 키를 받는다. 고를 것이 셋을 넘는 설정은 Enter로 목록을 열어 고른다.
- 색 테마 목록에서 미리보기(Ctrl+P, 찾는 말이 비었으면 P)를 켜면 고르는 대로 창 전체가 그 테마의 색이 된다. 파일에는 쓰지 않는다. Enter는 그 테마를 쓰고, Esc나 목록을 나가면 원래 색으로 돌아간다. 창이 넓으면(100칸~) 목록 옆에 예시 패널(프롬프트, ls, git diff, 컴파일 오류, git log)이 붙는다.
- 색 테마가 원본과 다른 곳: 선택 색이 "글자색 뒤집기"인 테마(ayu, monokai, material, github)는 그 테마의 다른 색에서 골랐다. one-light는 터미널 팔레트가 없어 Atom의 값을 one-dark의 자리에 맞췄다. material은 Darker다. solarized-dark의 bright black은 base01로 올렸다(원래 것은 배경과 같다).
- 글꼴 목록(`font`에서 Enter): 맨 위는 "시스템 기본"이고 고르면 설정에서 `font`를 뺀다. 고정폭만 보이고 Ctrl+A(찾는 말이 없으면 A)로 모든 글꼴과 오간다. 목록에서 움직이는 대로 창의 글꼴이 바뀌고, Esc면 원래 글꼴로 돌아가고 Enter면 설정에 쓴다. 목록은 창이 처음 쓸 때 한 번 읽으므로, 그 뒤에 설치한 글꼴은 창을 다시 띄워야 보인다.
- `language`: `auto`(기본)는 `LC_ALL`, `LC_MESSAGES`, `LANG` 순으로 처음 있는 값을 본다(ko, ja, 그 밖은 영어). 설정의 설명(`config schema`)과 CLI의 말은 영어다.
- 그 밖의 키: `line_height`(글자 크기의 배수, 기본 1.3), `window.padding`(논리 픽셀, 기본 8), `window.opacity`(기본 배경만 비친다, 기본 1), `window.decorations`(`none`(기본) 또는 `client`: 창이 제목 표시줄과 닫기 단추를 직접 그린다).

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
| 자리 | 그 자체가 GUI 터미널이다(Linux Wayland, macOS AppKit). 다른 터미널 안에서는 `attach --here`로 세션 하나를 그대로 흘려 보일 뿐이다 | 다른 터미널 에뮬레이터 안에서 도는 TUI다 |
| 키 | prefix 키가 없다. 터미널의 동작은 Ctrl+Shift(macOS는 Cmd도)에 있고, 나머지 키는 모두 프로그램에 간다 | tmux는 prefix(Ctrl+B), zellij는 모드 키 |
| 그리기 | 데몬이 해석한 화면을 창이 직접 그린다. 픽셀 스크롤과 관성, 핀치 확대, 터치 선택, 입력기(한글 조합) 처리, kitty 키보드 프로토콜이 터미널 자체의 기능이다 | 바깥 터미널이 그린다. 스크롤은 copy mode 등 그 도구의 방식 |
| 스크롤백 | 다시 붙어도 데몬의 스크롤백을 그대로 스크롤한다 | 그 도구의 버퍼를 그 도구의 키로 본다 |
| 핫 리스타트 | 데몬을 새 버전으로 바꿔도 세션이 이어진다(`upgrade`, `install.sh`) | 서버를 새 버전으로 바꾸려면 세션을 끝내야 한다 |
| 세션 고르기 | 창 왼쪽의 사이드바(미리보기, 배지) | `choose-tree`, zellij의 session manager |

### 없는 것

- 터미널 안의 탭은 두지 않는다. 세션은 사이드바에서 고른다.
- 다른 기계에서 붙기: 데몬은 같은 사용자의 로컬 유닉스 소켓만 받는다. SSH 너머에서는 붙지 못한다(같은 기계의 다른 터미널 안에서는 `attach --here`).
- 레이아웃 파일, 플러그인, 스크립트용 명령 체계(tmux의 명령 언어·훅, zellij의 KDL 레이아웃·WASM 플러그인)는 없다. CLI는 위의 표에 있는 것이 전부다.
- 재부팅 뒤 세션 되살리기(tmux-resurrect, zellij의 session resurrection 같은 것)는 없다.
- 셸 연동은 bash만 있다.

### tmux와 같이 쓰기

원격 기계의 세션은 subline-terminal이 지키지 못한다. 네트워크가 끊겨도 원격의 일이 살아야 하면 원격에서 tmux(또는 zellij)를 쓰고, 그 SSH를 subline-terminal 세션 안에서 연다.

```sh
subline-terminal new server       # 로컬 세션 하나를 그 서버에 쓴다
ssh server -t tmux new -A -s main
```

- 로컬 세션이 살아 있으므로 창을 닫아도 SSH 연결은 유지된다. 연결이 끊기면 원격의 tmux가 일을 지킨다.
- tmux의 prefix(Ctrl+B)는 그대로 tmux에 간다. 터미널의 키는 Ctrl+Shift에 있어 겹치는 일이 적다.
- tmux 안의 프로그램이 OSC 52로 클립보드에 넣는 것은 창의 클립보드로 간다(tmux의 `set-clipboard` 설정에 따라, 확인 필요). 앱이 클립보드를 읽는 OSC 52는 답하지 않는다.
- tmux는 대체 화면(alt screen)에서 그리므로 그 안의 출력은 subline-terminal의 스크롤백에 쌓이지 않는다. 스크롤은 tmux의 copy mode나 마우스 모드로 한다.
- 원격 셸에는 기본으로 셸 연동이 없어서 이전·다음 프롬프트, 마지막 출력 복사는 그 세션에서 돌지 않는다(`shell_integration.ssh`로 가져갈 수 있지만, tmux 안의 셸에는 닿지 않는다).
