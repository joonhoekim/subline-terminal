# cmux: 셸 연동, 포트, git과 PR, 그 밖

cmux macOS 앱의 셸 연동(zsh·bash·fish·nushell에 넣는 법, 소켓으로 보내는 메시지, hook의 자세한 동작), 세션이 연 포트를 찾는 법, git 브랜치·dirty와 PR 표시, 그리고 나머지 기능(브라우저, diff 뷰어, sudo broker, 클립보드 신뢰, 텔레메트리, 관리 정책)과 엔지니어링 관례를 다룬다. 확인한 커밋: `dd9d6548`. [../cmux.md](../cmux.md)의 자세한 짝이다. 라이선스는 GPL-3.0-or-later(`external/cmux/LICENSE`)이므로 코드를 옮기지 않고 방식만 참고한다. 경로는 subline-terminal 루트에서 본 것이고, 행 번호는 이 커밋의 것이다.

[../cmux.md](../cmux.md)는 큰 모양(셸이 `report_tty`/`ports_kick`을 보내고, libproc으로 찾고, PR은 `gh auth token`과 REST)을 이미 적었다. 이 문서는 그 아래를 적는다.

## 셸 연동

### 파일과 맡은 일

| 파일 | 행 수 | 하는 일 |
| --- | --- | --- |
| `external/cmux/Resources/shell-integration/.zshenv` | 81 | ZDOTDIR bootstrap: 사용자의 ZDOTDIR을 되돌리고, 사용자 `.zshenv`를 읽고, Ghostty와 cmux의 zsh 연동을 읽는다 |
| `external/cmux/Resources/shell-integration/.zshrc`, `.zprofile`, `.zlogin` | 각 20쯤 | "should never be reached" shim: ZDOTDIR을 되돌리고 같은 이름의 사용자 파일을 읽는다 |
| `external/cmux/Resources/shell-integration/cmux-zsh-integration.zsh` | 2480 | zsh hook |
| `external/cmux/Resources/shell-integration/cmux-bash-bootstrap.bash` | 52 | `PROMPT_COMMAND`의 *값*으로 export한다(bash가 읽는 파일이 아니다) |
| `external/cmux/Resources/shell-integration/cmux-bash-integration.bash` | 1727 | bash hook |
| `external/cmux/Resources/shell-integration/fish/config.fish` | 737 | fish hook과 사용자 fish 설정을 손으로 읽기 |
| `external/cmux/Resources/shell-integration/nushell/*.nu` | 26 + 385 | nushell(`-e` payload) |
| `external/cmux/docs/shell-integration.md` | 108 | `CMUX_NO_GIT_WATCH=1`(감시가 프로세스를 많이 띄우는 것을 끄는 스위치)만 적는다 |

먼저 알아 둘 것: **cmux 자신의 연동은 OSC 133을 내지 않는다.** 프롬프트 표시는 cmux가 이어서 읽는 Ghostty의 번들 연동에서 온다(`CMUX_LOAD_GHOSTTY_ZSH_INTEGRATION` / `CMUX_LOAD_GHOSTTY_BASH_INTEGRATION`. 사용자의 Ghostty 설정이 `shell-integration = none`이면 읽지 않는다). cmux의 스크립트는 앱의 **Unix 소켓**에 글 명령을 보낼 뿐이다. 앱은 셸 상태를 OSC 133에서 얻지 않는다: Ghostty의 `GHOSTTY_ACTION_COMMAND_FINISHED`를 일부러 무시한다(`external/cmux/Sources/GhosttyHostAction.swift` 85행). OSC 7(`GHOSTTY_ACTION_PWD`, `external/cmux/Sources/GhosttyTerminalView.swift` 3559행)은 소켓의 `report_pwd`와 함께 쓴다. OSC 133은 되살리기에서 에이전트 TUI를 짐작하는 데만 쓴다(`external/cmux/Sources/Workspace+AgentLifecycle.swift` 321행, 341행. 주석: "A TUI turn (OSC 133;C) from the agent itself" / "A TUI prompt mark (OSC 133;A) is not the shell prompt returning").

### 넣기(앱 쪽)

`external/cmux/Packages/macOS/CmuxTerminal/Sources/CmuxTerminal/Spawn/TerminalSurface+StartupEnvironment.swift`의 `applyManagedShellStartupPlan`(288~395행 근처)을 `external/cmux/Packages/macOS/CmuxTerminal/Sources/CmuxTerminal/Surface/TerminalSurface+RuntimeSurfaceCreation.swift` 230~255행이 부른다. 모든 셸에 주는 환경(`RuntimeSurfaceCreation.swift` 200~245행):

- `CMUX_SHELL_INTEGRATION=1`, `CMUX_SHELL_INTEGRATION_DIR=<bundle>/Resources/shell-integration`
- 설정에서 온 `CMUX_NO_GIT_WATCH` / `CMUX_NO_PR_WATCH`(`StartupEnvironment.swift` 112~122행)
- 앞에 `<bundle>/Resources/bin`과 surface마다의 에이전트 shim 폴더를 둔 `PATH`
- `CMUX_SOCKET_PATH`, `CMUX_TAB_ID`(workspace), `CMUX_PANEL_ID`(surface)
- `CMUX_SOCKET_CAPABILITY`(서명한 토큰, 아래 "덮어쓰지 않기와 보안")

이것들은 "보호 키"여서 사용자가 덮어쓸 수 없다.

옮길 만한 guard: **번들의 연동 폴더나 bootstrap 파일을 읽을 수 없으면 경로를 돌리는 키를 하나도 정하지 않는다**(`shellIntegrationDirectoryExists`, `bundledBootstrapIsReadable`, `StartupEnvironment.swift` 251~266행, 309~318행). 주석의 이유: 없는 폴더를 가리키는 ZDOTDIR은 `~/.zshenv`, `~/.zprofile`, `~/.zshrc`를 말없이 건너뛴다. 연동을 잃는 것은 받아들일 수 있지만 사용자 설정을 잃는 것은 아니다.

셸마다:

- **zsh: ZDOTDIR 돌리기.** `ZDOTDIR=<연동 폴더>`. 사용자에게 Ghostty의 것이 아닌 ZDOTDIR이 있었으면 `CMUX_ZSH_ZDOTDIR`에 둔다(`StartupEnvironment.swift` 320~334행). `.zshenv`(bootstrap, 그 파일의 1~81행):
  1. ZDOTDIR을 *먼저* 되돌린다. `GHOSTTY_ZSH_ZDOTDIR`, 없으면 `CMUX_ZSH_ZDOTDIR`(연동 폴더나 `*/Contents/Resources/shell-integration`과 같은 값은 되풀이가 되므로 거절), 없으면 `unset ZDOTDIR`. 머리 주석의 이유: `/etc/zshrc`가 `HISTFILE`을 ZDOTDIR 기준으로 정하고, 그러면 zsh가 사용자의 `.zprofile`/`.zshrc`를 보통대로 읽으므로 다른 shim 파일에는 닿지 않는다.
  2. `${ZDOTDIR-$HOME}/.zshenv`를 읽는다.
  3. `always` 블록 안에서(사용자의 `.zshenv`가 오류를 내도 돈다): 대화형이면 Ghostty의 zsh 연동, 그다음 cmux의 것을 읽는다. 연동을 `.zshenv`에서, 곧 `.zshrc` *전에* 읽는다. hook은 `add-zsh-hook`으로 등록하므로 남고, cmux는 첫 `precmd`에서 PATH와 wrapper를 다시 맞춘다(`_cmux_fix_path`, zsh 2431~2448행, `add-zsh-hook -d`로 자기를 지운다).
  4. TERM 다루기(`.zshenv` 94~107행 근처): 시작하는 동안 `TERM=xterm-ghostty`로 두고(테마가 Ghostty를 아는 경로를 고르게), 첫 명령 전에 `xterm-256color`로 되돌린다(`_cmux_restore_terminal_identity_after_startup`, zsh 2461행).
- **bash: `PROMPT_COMMAND`를 bootstrap으로.** macOS의 `/bin/bash`는 3.2이고, 주석은 거기서 HOME wrapper로 시작하는 것이 믿을 수 없다고 적는다. 그래서 cmux는 `cmux-bash-bootstrap.bash`를 읽어 행 전체가 주석인 것과 빈 행을 빼고, 스크립트 전체를 `PROMPT_COMMAND`로 export한다(`StartupEnvironment.swift` 335~352행). bash는 사용자의 `.bashrc`를 보통대로 읽고, 첫 프롬프트에서 bootstrap이 돈다:
  - `PROMPT_COMMAND="${PROMPT_COMMAND##*__cmux_bash_bootstrap_marker__}"`가 끝의 표시(`: __cmux_bash_bootstrap_marker__`, 마지막 행)까지의 자기를 지우고, 사용자 rc가 *뒤에 붙인* 것은 남긴다(starship의 `starship_precmd`, issue #5164; `cmux-bash-bootstrap.bash` 9~19행, 36행).
  - Ghostty의 bash 연동, 그다음 cmux의 것을 읽는다(39~46행).
  - `export -n PROMPT_COMMAND`(49행): bootstrap은 bash에 닿으려고 export해야 했지만, 합친 함수 이름이 그것을 정의하지 않은 자식 bash로 새면 안 된다(issue #11257, `external/cmux/tests/test_issue_11257_prompt_command_export.py`).
  - 첫 프롬프트를 위해 `_cmux_prompt_command`를 한 번 부른다(51행).
  - 넣기의 제약(31~35행): export 전에 주석을 빼므로 실행되는 행은 저마다 혼자 서야 한다.
- **fish:** `fish -il --init-command 'source "$CMUX_FISH_INTEGRATION_FILE"'`(`StartupEnvironment.swift` 426~430행). 그다음 `config.fish` 703~737행이 사용자의 `~/.config/fish/{functions,completions,conf.d,config.fish}`를 직접 읽는데, `CMUX_FISH_USER_CONFIG_ALREADY_LOADED`가 막는다(앱이 1로 정하므로 보통 경로에서는 fish 자신의 읽기를 믿는다. 손으로 읽는 경로는 `CMUX_FISH_CONFIG_HOME`이 다를 때를 위한 것이다). `_cmux_fix_path`는 사용자 설정 뒤에 돌아 번들의 `cmux`가 맨 앞에 남게 한다.
- **nushell:** `nu -l -e '<payload>'`. payload = 한 행으로 `; `로 이은 bootstrap과 글자 그대로의 `source "<path>"`(nushell의 `source`는 해석 때의 상수가 필요하다)(`StartupEnvironment.swift` 383~412행). bootstrap은 에이전트 shim 폴더와 그 조상 전체가 사용자나 root 소유이고 group/other가 쓸 수 없음을 확인한 뒤 PATH 맨 앞에 다시 둔다(`external/cmux/Resources/shell-integration/nushell/cmux-nushell-bootstrap.nu` 18~26행).
- **원격(ssh) 셸**: 따로 된 builder `external/cmux/Sources/RemoteInteractiveShellBootstrapBuilder.swift`가 `bash --rcfile "${CMUX_SHELL_INTEGRATION_DIR}/.bashrc" -i`(156행)를 쓰고 연동을 원격 state 폴더로 복사한다.

### 전송: OSC가 아니라 소켓

`_cmux_send`(bash 30~54행, zsh 74~106행): 메시지마다 글 한 행을 `$CMUX_SOCKET_PATH`로, **바깥 프로세스**를 거쳐 보낸다. `/usr/bin/nc -w 1 -U`가 먼저다(Apple nc. 주석은 거기서 `-N`이 다른 뜻이고 Homebrew의 GNU netcat에는 `-U`가 없어서 "dropped every hook message"였다고 적는다). 없으면 ncat/socat/nc. `_cmux_send_bg`는 그것을 떨어진 subshell `( ... & )`로 감싼다. 그래서 보고마다 nc의 fork+exec가 든다. 앱은 `OK`/`ERROR: ...`로 답한다.

행 형식: `<cmd> <위치 인자> --tab=<workspace uuid> --panel=<surface uuid> [--k=v]`, 앞에 선택적으로 `_cmux_capability_v1 <token> `(bash 18~28행). 나누는 곳: `external/cmux/Packages/macOS/CmuxControlSocket/Sources/CmuxControlSocket/Coordinator/Sidebar/ControlCommandCoordinator+SidebarV1.swift` 112~123행. handler는 같은 폴더의 `ControlCommandCoordinator+SidebarReportsV1.swift` 320~420행. 범위가 명시된 경로(id 둘 다 있음)는 "parse + dedupe + enqueue on an ordered mutation bus, zero main-thread hops"이다. `report_tty`와 `ports_kick`이 그 bus를 함께 쓰므로 TTY 보고 뒤에 넣은 kick은 그 뒤에 처리된다(`SidebarReportsV1.swift` 358~364행). tmux 안에서는 `--panel`을 빼고 앱이 대신 동기로 푼다.

셸이 보내는 메시지:

| 메시지 | 때 | 내용 |
| --- | --- | --- |
| `report_tty <ttys00N>` | 셸마다 한 번(tmux 환경이 바뀌면 다시) | `$TTY`/`tty(1)`의 tty basename |
| `report_shell_state prompt\|running` | precmd / preexec, 마지막 값과 같으면 보내지 않음 | 선택적인 `--terminal-lifecycle-id` |
| `report_pwd "<path>"` | `$PWD`가 바뀐 precmd(`claude` 명령 뒤에도 보낸다. Claude는 자기 cwd를 hook으로 알리고 `claude --worktree`가 그것을 옮기기 때문이다, bash 1195~1213행) | 따옴표 친 경로 |
| `ports_kick --reason=command\|refresh` | preexec(`command`). precmd에서는 지난 kick 뒤 10초 이상이면 `refresh`(bash 1658행), zsh는 명령이 2초 이상 돌았을 때도(zsh 2421행, "common when stopping a server"), fish는 5초 이상마다(`config.fish` 695행) | |
| `report_git_branch <branch> --status=unknown` / `clear_git_branch` | precmd의 비동기 job | git 없이 `.git/HEAD`에서 읽은 브랜치 |
| `clear_pr` | 지난 프롬프트 뒤 HEAD 내용이 바뀌었을 때 | |
| `report_pr_action <merge\|close\|reopen\|create\|checkout\|ready\|edit\|view> [--target=X]` | `gh pr <action>`이 성공(`$? == 0`)한 뒤의 precmd | 명령 행에서 해석 |

### bash hook 자세히

- **설치**(`_cmux_install_prompt_command`, bash 1665~1705행): `PROMPT_COMMAND` 앞에 `_cmux_prompt_command`를 붙인다. 문자열 꼴과 **배열 꼴**(bash 5.1+, `declare -p PROMPT_COMMAND`가 `declare -a`로 시작하는지로 안다)을 둘 다 다루고, 여러 번 해도 같다. `_cmux_prompt_command`는 `$?`를 먼저 잡고 끝에 **그것을 돌려준다**(bash 1499행, 1662행). 그래서 뒤의 hook(starship)이 사용자의 상태를 그대로 본다.
- **DEBUG trap 없는 preexec**: PS0에 덧붙인다(bash 1693~1702행). bash 5.3 이상에서는 fork 없는 새 명령 치환 `${ _cmux_bash_preexec_hook; }`를 쓰고, 5.3 전에는 `$(_cmux_bash_preexec_hook_subshell >/dev/null)`, 곧 명령마다 subshell 하나다. 그 subshell은 부모의 변수를 정할 수 없으므로, 남아야 하는 상태는 개인 state 폴더의 작은 파일로 넘기고(`_CMUX_PWD_REREPORT_FILE`, `_CMUX_PR_ACTION_HINT_FILE`, bash 585~590행) 다음 프롬프트에서 읽는다. 명령 글은 임시 파일에 쓴 `history 1`에서 얻고(`_cmux_bash_history_command`, bash 1248~1272행, history 번호로 중복을 거른다), 안 되면 PS0의 인자를 쓴다.
- **bash 4.4 미만(macOS 3.2): PS0이 아예 없다**(`_CMUX_BASH_PROMPT_HISTORY=1`, bash 595~602행). "running" 보고가 없다. PR 힌트 해석기는 프롬프트에서 마지막 history 항목을 보고 돈다. history snapshot을 "premark/mark" 한 쌍으로 두어서, 다른 hook의 `history -n` 때문에 다른 터미널의 명령에 반응하지 않게 한다(bash 1327~1497행). 주석이 분명히 적는다: "a missed report is better than marking the wrong PR". `CMUX_BASH_TEST_PROMPT_HISTORY=1`은 새 bash에서 이 경로를 강제해 Linux CI가 덮게 한다.
- **프롬프트마다 남은 터미널 모드 초기화**(bash 960~979행, zsh 1115~1134행, fish 645~649행): `CSI > m`(xterm modifyOtherKeys 끔) + `CSI < 8 u`(kitty 키보드 단계 8개 pop). 마우스 모드 9/1000/1002/1003/1005/1006/1015/1016, focus 1004, bracketed paste 2004 끔, 커서 보이기(`?25h`). tmux/screen 밖에서는 `ESC 7` 다음 `?1049l`로 남아 있는 alternate screen을 프롬프트를 옮기지 않고 나간다. 이유: SIGKILL로 죽은 TUI가 마우스 보고를 켠 채 두면 프롬프트에 `35;1;13M`이 쳐진다.
- **안에서 띄운 셸 알아보기**(`_cmux_command_starts_nested_shell`, bash 1145~1193행): `VAR=x`, `exec/command/builtin/noglob/time`, `env [-opts] [VAR=x]`를 건너뛰고 `bash|zsh|sh|fish|nu|nix-shell|nix develop|nix shell`과 맞춘다. zsh는 이것으로 안에서 띄운 셸에 HEAD 감시를 시작하지 않는다.
- **터미널마다의 history**를 전역 history 위에 겹친다(`_cmux_terminal_history_prompt`, bash 1296~1325행): `HISTFILE`은 건드리지 않는다. 새 history 번호마다 그 명령을 `CMUX_HISTORY_FILE`(surface마다)에도 덧붙인다. 되살린 터미널에서는 그 행들을 `history -r`로 위에 읽어서 Up이 이 터미널의 명령을 먼저 부른다. HISTCONTROL이 버린 명령은 history 번호가 오르지 않으므로 기록하지 않는다.
- **스크롤백 되살리기**(bash 245~263행): `CMUX_RESTORE_SCROLLBACK_FILE`을 개인 표시 `OSC 1337;CurrentDir=kitty-shell-cwd://host/.cmux/session-scrollback-replay/<token>/start|end` 두 개 사이에서 터미널로 `cat`하고, 그다음 진짜 cwd를 알린다. 표시가 Ghostty의 PWD 동작을 거쳐 PTY 순서대로 오므로 앱은 어느 바이트가 replay였는지 정확히 안다([persistence-remote.md](persistence-remote.md)의 "스크롤백 replay").
- **환영 글은 한 번만**, 토큰 파일로: 토큰을 `rm`하는 데 성공한 셸만 찍는다(bash 270~286행). 변수를 물려받은 자식은 되풀이하지 않는다.
- **tmux 환경 맞추기**(bash 640~792행): tmux 밖에서는 `CMUX_*` 키를 tmux 전역 환경으로 밀어 넣고(`tmux set-environment -g`) 거기서 surface에 묶인 키(`CMUX_PANEL_ID`, `CMUX_SURFACE_ID`, `CMUX_HISTORY_FILE`)를 *지운다*. tmux 안에서는 프롬프트마다 그것을 당겨 오고, 바뀌면 "이미 보고함" 상태를 초기화한다. `<socket>.cmux-unreachable` 표시가 죽은 서버에 대고 tmux를 다시 fork하지 않게 한다.

### zsh hook 자세히

`add-zsh-hook preexec/precmd/chpwd/zshexit`(zsh 2475~2480행).

- `_cmux_preexec`(zsh 2150~2199행): HEAD 감시가 있으면 멈추고, `running`을 보고하고, PR 힌트를 기록하고, 행이 `git|gh|lazygit|tig|gitui|stg|jj`로 시작하면 `_CMUX_GIT_FORCE`를 정하고, `report_tty`를 한 번, `ports_kick command`, 안에서 띄운 셸이 아니면 **백그라운드 HEAD 감시를 시작한다**(`_cmux_start_git_head_watch`, zsh 2040~2083행): 1초마다 `.git/HEAD` 내용을 견주고 바뀌면 브랜치와 `clear_pr`를 보고하는 `&!` 루프. 이유(zsh 2306~2308행): 오래 도는 foreground 명령 안에서 에이전트가 `git checkout`을 해도 사이드바가 빨리 바뀌어야 한다.
- 감시는 `zselect -t 100`으로 fork 없이 잔다(`_cmux_sleep_cs`, zsh 16~36행. issue #15066은 endpoint-security 에이전트가 본 `/bin/sleep`의 잦은 실행이었다). 살아 있음의 guard는 tick마다 `kill -0`과, 30 tick마다 부모 신원 확인(pid + 커널 시작 시각. `sysctl kern.proc.pid.N`을 `od`로 해석, 안 되면 `ps -o lstart=`)이다(`_cmux_watcher_guard_tick`, zsh 1931~1957행). 매초 fork하지 않고 PID 재사용을 넘긴다.
- `_cmux_precmd`(zsh 2234~2423행): 감시를 멈추고, 모드를 초기화하고, `prompt`, cwd. git: HEAD를 제자리에서 읽는다(명령 치환 없이. "a command substitution here forked every prompt"). 첫 값은 기준일 뿐이다(되살리기가 채운 PR 배지를 지우지 않게). HEAD가 바뀌면 probe를 강제한다. 아니면 cwd가 바뀌었을 때, 강제했을 때, 또는 3초 이상마다 probe한다. 비동기 probe job은 최대 하나이고, cwd가 바뀌면 죽이고 바꾸며, 20초 뒤에는 오래된 것으로 본다(`_CMUX_ASYNC_JOB_TIMEOUT`, zsh 651행).
- `_cmux_chpwd`(zsh 2450~2459행)는 "지금 cwd" 표시 파일만 바꾼다. 감시를 죽이지 *않는다*. `cd foo && pnpm dev`에서는 chpwd가 행 중간에 불리기 때문이다. 비동기 브랜치 보고는 보내기 전에 그 표시를 보고, 셸이 떠난 레포에 대한 보고는 버린다(`_cmux_git_report_path_is_active`, bash 857~877행: cwd가 같거나 푼 HEAD 경로가 같으면 허용).
- **job 표가 가득 차는 것 막기**(zsh 38~49행, 844~932행): `${#jobstates}`가 900 이상이면 hook이 바로 돌아간다. cmux는 Ghostty의 zsh hook 함수도 *고쳐서*(`functions[...]` 본문을 다시 써서, `_ghostty_deferred_init` 안에 든 정의까지) 같은 guard를 넣는다. 프롬프트마다의 백그라운드 `&!` job이 zsh의 job 표를 채울 수 있다.

### 덮어쓰지 않기와 보안

- ZDOTDIR은 사용자 파일보다 먼저 되돌린다. `always` 블록. bootstrap을 읽을 수 있는지의 guard(위 "넣기").
- bash bootstrap은 `PROMPT_COMMAND`에서 자기만 지우고 사용자가 붙인 꼬리는 남긴다. `export -n`.
- hook을 거쳐도 `$?`를 지킨다.
- PATH: 번들의 `Resources/bin`을 맨 앞으로 옮기고 `Contents/MacOS`를 빼서, `cmux`라는 이름의 GUI 바이너리가 CLI를 가리지 않게 한다(`_cmux_fix_path`, bash 1708~1722행). wrapper 함수(`claude`, `grok`, `muse`)는 사용자 시작 뒤에 다시 단다.
- shim 폴더는 글자 그대로의 경로와 푼 경로 전체에서 사용자 소유이고 다른 사람이 쓸 수 없을 때만 믿는다(`_cmux_private_path_chain*`, bash 335~408행).
- `CMUX_SOCKET_CAPABILITY`: "the signed capability inherited by every cmux-created terminal. This keeps detached reporters authorized after launchd or tmux reparents them"(bash 16~17행). 소켓의 기본 모드 `cmuxOnly`는 호출자의 프로세스 조상을 보는데, 떨어진 `nc` 자식은 그 조상을 잃으므로 토큰이 필요하다. 일부러 tmux 전역 환경에 넣지 않는다(bash 611~612행: "tmux's global environment is readable by clients that were not started inside cmux").

### 프로세스가 많이 뜨던 문제와 끄는 스위치

`external/cmux/docs/shell-integration.md`: zsh/bash 연동이 `sleep`/`nc`/`git` 프로세스를 충분히 많이 띄워서 관리되는 맥의 보안 에이전트 감사 로그를 채웠다. 그동안의 고침: fork 없는 `zselect` 기다리기(#6032), 셸마다의 PR 폴링 빼기(#2924, #15075), 명령 치환 없이 HEAD 읽기, `ps`/`lsof` 대신 `KernelPortProcessTable`(아래 "포트 찾기"). `CMUX_NO_GIT_WATCH=1`(글자 그대로 `1`만)이 지원하는 스위치이고 다음 프롬프트부터 적용된다. 문서는 자식 프로세스가 0이 된다고 약속하지 않는다고 조심해서 적는다: 보고마다의 `nc`는 남는다. `external/cmux/tests/test_shell_first_prompt_spawns.py`가 첫 프롬프트에서 꺼진 기능에 대해 아무것도 띄우지 않음을 확인한다.

## 포트 찾기

### 데이터 흐름

1. 셸 → `report_tty ttys004 --tab --panel`을 한 번, 명령 시작과 몇몇 프롬프트에서 `ports_kick`(위 "전송: OSC가 아니라 소켓").
2. `PortScanner.registerTTY(workspaceId:panelId:ttyName:)`(`external/cmux/Sources/PortScanner.swift` 127~148행)가 `PanelKey → 정규화한 tty`와 **TTY 세션 신원**을 기록한다. 신원은 장치 번호로 `KERN_PROC_TTY`를 써서 찾은 그 tty의 session leader이고, *tty를 열지 않는다*(pty에 대한 `open(2)`이 막히면 앱이 멈출 수 있다)(`external/cmux/Sources/TerminalTTYSessionIdentity.swift` 17~40행). 다시 등록하면 revision이 오르고 옛 tty에 대해 `[]`를 알린다.
3. `kick()`(`PortScanner.swift` 184~191행)은 TTY가 없는 panel과 훑기가 꺼졌을 때를 무시한다.
4. 모으기와 연달아 훑기(머리 주석 `PortScanner.swift` 6~19행, 상수 88~95행):
   - kick → `pendingKicks`에 더하고 `scansRemainingForPendingKicks = 3`. 연달아 훑는 중이 아니면 **200ms** 모으기 타이머를 시작한다.
   - 타이머가 울리면 → 절대 시점 **0.5, 1.5, 3, 5, 7.5, 10초**에 훑는다.
   - 연달아 훑는 중의 kick은 "훑기 3번이 더 남음"을 다시 정할 뿐이다. 남은 것이 3번보다 적었으면 지금 것이 끝난 뒤 이어지는 묶음을 시작한다(`runBurst`, 348~376행).
   - 훑기마다 kick한 panel만이 아니라 **등록한 panel 모두**를 덮는다(`runScan`, 383~388행). 한 셸의 명령이 다른 곳에 포트를 열 수 있기 때문이다.
   - `burstGeneration` 카운터가 마지막 panel이 등록을 풀거나 훑기가 꺼질 때 타이머를 무효로 한다.
5. `finishScan`(410~640행):
   1. `KernelPortProcessTable.processesOnTerminals`(`external/cmux/Sources/KernelPortProcessTable.swift` 60~92행): `stat("/dev/<tty>")` → `st_rdev`. `proc_listallpids`로 한 번 세고, `e_tdev`가 그 장치 중 하나와 같은 프로세스를 남긴다. tty가 없으면 확실히 비어 있는 것이고, 읽을 수 없으면 불완전한 것이다.
   2. 그 PID들의 `(pid, 시작 초, 시작 µs)` 신원을 잡는다.
   3. `ListeningPortLookup.ports(pid:)`(`external/cmux/Sources/ListeningPortLookup.swift`): 여유 32칸으로 `proc_pidinfo(PROC_PIDLISTFDS)`, 그다음 소켓 fd마다 `proc_pidfdinfo(PROC_PIDFDSOCKETINFO)`. `tcpsi_state == TSI_S_LISTEN`인 `SOCKINFO_TCP`를 남기고, 포트는 `insi_lport`(네트워크 순서)에서. EPERM/EACCES → `.denied`, 그 밖 → `.unavailable`. TCP만이고, struct 하나가 v4와 v6를 덮는다. 주석: lsof는 먼저 `kern.maxfilesperproc`(138,240)까지의 모든 fd 번호를 `close()`하고 그것을 되풀이하는 자식을 fork한다. 주석에 잰 비용: 프로세스마다 약 1.25µs(`external/cmux/Sources/PortScanner+Process.swift` 465~475행).
   4. **소켓을 읽은 뒤 터미널 프로세스 표를 다시 읽고** 신원이 그대로이고 아직 그 tty에 있는 PID만 남긴다(`revalidatePanelPIDOwnership`). 단계 사이에 끝나고 다시 쓰인 PID가 포트를 가져가지 못하게.
   5. pid→tty와 pid→포트를 이어 tty→포트 → panel→포트(여러 panel이 tty 하나를 함께 쓸 수 있다, 예: tmux).
6. `PortScanSnapshotReconciler`(`external/cmux/Packages/macOS/CmuxCore/Sources/CmuxCore/Ports/PortScanSnapshotReconciler.swift` 1~150행)가 훑은 것을 안정된 snapshot으로 바꾼다:
   - 새로 본 포트는 바로 알린다.
   - 포트는 **완전한 훑기 3번 연달아** 없을 때만 사라진다(`missingPortRetentionLimit = 2`, 그다음 없음이 지운다). 그래서 kick마다 훑기 3번이 남는다.
   - *불완전한* 훑기는 아무것도 지우지 않는다. 불완전한 훑기에서만 안 포트는 상한이 있다(키마다 256개, 최근 것부터).
   - 포트마다의 완전함: 포트를 가졌던 바로 그 PID를 확실히 살폈으면, 상관없는 다른 PID 때문에 훑기가 불완전해도 그 없음을 센다(`panelPortOwnersByKey`).
7. main actor에서 `onPortsUpdated(workspaceId, panelId, ports)`로 알린다. workspace는 surface, 에이전트, 원격에서 찾은 것, 원격 forward한 포트를 합친다(`external/cmux/Sources/Workspace+PanelLifecycle.swift` 386~390행). 사이드바는 `:PORT`와 tooltip "Open localhost:PORT"를 보인다(`external/cmux/Sources/SidebarPortDisplayText.swift`).

### 에이전트의 포트

에이전트(Claude Code, Codex …)는 hook으로 자기 PID를 알린다(`set_agent_pid`. 예: `external/cmux/CLI/CMUXCLI+CodexFireAndForgetHooks.swift` 480행은 `$CMUX_CODEX_PID`나 `$PPID`를 쓴다). 이 "에이전트 뿌리"는 tty가 아니라 **프로세스 트리**로 훑는다(`parentsByPID()`의 ppid 펼치기). 에이전트를 하나라도 따라가는 동안 **2초**마다(`agentRescanInterval`, `PortScanner.swift` 95행, 771~789행). 그래서 에이전트가 제어 터미널 없이 띄운 개발 서버도 보인다. **에이전트 뿌리 자신의 listener는** panel 포트와 에이전트 포트 둘 다에서 **뺀다**("so a foreground agent's own listeners never badge its panel; its child processes still contribute", `PortScanner.swift` 512~515행).

### 끄는 스위치

`setScanningEnabled`(`PortScanner.swift` 261~292행)는 사이드바의 "ports" 보이기 설정을 따른다. 숨기면 → 타이머를 취소하고 모든 곳에 `[]`를 알린다(그래서 CLI/소켓으로 읽는 쪽이 멈춘 목록이 아니라 "훑지 않음"을 본다). 다시 보이면 → panel마다 한 번 다시 훑는다(issue #6123).

### 파일

`external/cmux/Sources/` 아래: `PortScanner.swift`(1053행), `PortScanner+Process.swift`(505행, 신원·다시 확인·완전함), `PortScanner+Publication.swift`, `PortScanPublication{State,Buffer,Batch}.swift`(늦은 훑기가 더 새 lifecycle을 덮지 못하게 하는 revision 막기), `PortScanCoordination.swift`(요청 ID, 한 번에 panel 훑기 하나), `AgentPort*.swift`(작은 값 타입), `KernelPortProcessTable.swift`, `ListeningPortLookup.swift`, `PortTerminalDeviceLookup.swift`, `PortProcessTableReading.swift`(테스트를 위한 프로토콜 경계).

## git과 pull request

같은 브랜치·dirty·PR 배지를 두 출처가 채운다: 셸(위 "전송: OSC가 아니라 소켓", 싼 힌트)과 앱(기준). 앱 쪽은 `external/cmux/Packages/macOS/CmuxGit`(파일 시스템 읽기, PR probe)와 `external/cmux/Packages/macOS/CmuxSidebarGit`(상태 기계, 일정)에 있다. 아래에서 `CmuxGit/…`은 `external/cmux/Packages/macOS/CmuxGit/Sources/CmuxGit/…`, `CmuxSidebarGit/…`은 `external/cmux/Packages/macOS/CmuxSidebarGit/Sources/CmuxSidebarGit/…`이다.

### 브랜치와 dirty, 보통 경로에서 `git` 없이

`GitMetadataService.workspaceMetadata(for:)`(`CmuxGit/GitMetadataService.swift` 96~157행):

1. 레포까지 올라간다(`.git` 폴더나 worktree/submodule의 `gitdir:` 파일).
2. 함께: ref snapshot(HEAD → 브랜치. reftable이나 files가 아닌 백엔드는 제한 아래에서 `git` plumbing을 쓴다, `CmuxGit/Refs/SystemGitReferenceReader*.swift`)과 추적하는 변경 snapshot.
3. dirty = **추적하는 변경만**. `CmuxGit/Parsing/GitMetadataService+Index.swift` 21~53행, 255~271행이 `.git/index` v2/v3/v4(접두어 압축 경로, 확장 플래그. skip-worktree와 assume-unchanged는 뺀다)를 해석하고, 항목마다 `lstat`해서 크기, mode, mtime을 git 자신의 stat 검사처럼 견준다. gitlink는 submodule의 HEAD와 index의 object id를 견준다.
4. 예산(`CmuxGit/Status/GitMetadataSafety.swift`): 직접 훑기는 **항목 4,096개 / 100ms / index 32 MiB**까지, submodule 깊이 4. 넘으면 → 한도 있는 대체 `git status --porcelain=v1 -z --untracked-files=no --ignore-submodules=dirty --no-renames`, 벽시계 2초와 **출력 1바이트 상한**(바이트가 하나라도 오면 dirty이고, 첫 바이트 뒤에 프로세스를 죽일 수 있다)(`CmuxGit/Status/GitDirtyStatusReading.swift` 30~65행).
5. index를 훑은 뒤 HEAD를 다시 읽는다. 바뀌었으면 index를 다시 훑는다(HEAD와 index는 따로 쓰인다).
6. index 항목의 (path, mode, oid)에 대한 FNV-1a 내용 서명이 index를 다시 써도 내용이 바뀌었는지 알아본다(`+Index.swift` 268~271행).

### 언제 다시 읽나

`CmuxSidebarGit/Service/SidebarGitMetadataService.swift` 5~24행: 첫 probe는 **0, 0.5, 1.5, 3, 6, 10초**에 다시 하고, 그 뒤로는 **이벤트로만**(주기적으로 다시 stat하지 않는다). 감시자 = `RecursivePathWatcher`(FSEvents, `external/cmux/Packages/macOS/CmuxFoundation/Sources/CmuxFoundation/FileWatch/`), 대상은 work-tree 루트, `HEAD`, `index`, `refs`, `packed-refs`, `include`/`includeIf` 대상을 포함한 닿는 모든 `config`, submodule의 같은 것들(`CmuxGit/GitMetadataService.swift` 176~212행, `CmuxGit/Parsing/GitMetadataService+WatchPaths.swift`, `+ConfigWatchPaths.swift`). 이벤트는 관련으로 거른다: git 메타데이터나 **추적하는** 파일의 경로만 probe를 부른다(`CmuxGit/Model/GitWorkspaceMetadataWatchDescriptor.swift` 66~89행). 그래서 빌드 출력과 추적하지 않는 파일은 부르지 않는다. 앞쪽 throttle 250ms. 추적하는 경로가 200,000개를 넘는 레포에서는 거르기를 빼고 throttle을 30초로 한다("degradation"). 프로세스 전체의 제한이 **probe 2개를 함께** 허락한다(`external/cmux/Sources/TabManager.swift` 553행). 감시자는 감시 경로의 키마다 함께 쓴다.

### PR probe

- 레포 slug는 git config의 remote에서(include를 따라), 순서는 `upstream`, `origin`, 나머지(`CmuxGit/Parsing/GitMetadataService+Slugs.swift` 8행, 48~51행). GitHub만.
- 인증(`CmuxGit/Probe/PullRequestProbeService+Auth.swift`): 앱 환경의 `GH_TOKEN`/`GITHUB_TOKEN`, 없으면 `gh auth token`(띄움, 5초 시간 한도). 성공하면 5분, 실패하면 60초 캐시(`CmuxGit/Probe/GitHubAuthHeaderCache.swift` 11~17행). **익명 요청은 없다**: 토큰이 없으면 트래픽도 없다.
- 요청: `GET repos/{owner}/{repo}/pulls?state=all&head={owner}:{branch}&sort=updated&direction=desc&per_page=100`(`CmuxGit/Probe/PullRequestProbeService+Fetch.swift` 294~320행). 브랜치마다 하므로 응답이 작고 ETag가 안정적이다. `merged_at`이 있으면 MERGED(322~332행).
- `GitHubPullRequestRequestCoordinator`(모든 창이 함께 쓰는 actor, `CmuxGit/Probe/GitHubPullRequestRequestCoordinator.swift`): ephemeral URLSession, 시간 한도 8초 이상. ETag 캐시(응답 128개 / 4 MiB)로 `If-None-Match`, 304 → 캐시한 본문(202행, 215행). (endpoint, 인증 헤더의 SHA-256)마다 진행 중인 요청을 합친다. 전송은 최대 3개를 함께. 토큰 fingerprint마다 `X-RateLimit-Reset`(+1초)과 403/429의 `Retry-After`로 정한 rate-limit 기한(300~322행). User-Agent `cmux-workspace-pr-poller/<version>`.
- 주기(`CmuxSidebarGit/Service/PullRequestPollService.swift` 19~30행): **고른 workspace는 10초, 뒤에 있는 것은 60초, ±10% jitter**. 병합·닫힌 PR은 15분마다 다시 본다. 새로고침 묶음마다 panel 최대 3개, 레포 캐시 15초(`CmuxGit/PullRequestProbeService.swift` 63행), 폴링 기한 하한 0.25초.
- 셸 힌트: `gh pr merge` 따위가 성공한 뒤의 `report_pr_action`은 배지를 로컬에서 맞추고 바로 새로고침을 잡는다(`CmuxSidebarGit/Service/PullRequestPollService+CommandHints.swift` 26~58행). HEAD가 바뀌면 `clear_pr`. PR 배지를 숨기면 폴링을 멈춘다.

## 나머지

- **내장 브라우저**(`external/cmux/Packages/macOS/CmuxBrowser`, 파일 346개: WKWebView panel, omnibar, 프로필, 쿠키, 내려받기, proxy, 클라이언트 인증서, WebAuthn, design mode, REPL, 스크린샷). 자동화 API는 vercel-labs/agent-browser에서 옮긴 것이다(`external/cmux/docs/agent-browser-port-spec.md`): 잠깐 쓰는 요소 ref `@e1`이 붙은 접근성 snapshot, click/fill/type/hover, 네트워크와 콘솔, 바꾸는 호출의 `snapshot_after`. handle 결정(242~247행, 414~431행): 짧은 ref `surface:N`, `pane:N`, `workspace:N`, `window:N`은 **전역이고, 단조 증가하며, 데몬을 다시 띄울 때까지 다시 쓰지 않는다**. CLI는 UUID나 ref를 받고 `--id-format refs|uuids|both`. 옮기거나 순서를 바꿔도 `surface_id`를 지킨다. `system.identify`가 "나는 어디에 있나"의 기준 호출이다. 관리 정책으로 제한할 수 있다(`BrowserURLAllowlist`, localhost/file 허용 키).
- **diff 뷰어와 코멘트**: 뷰어는 사용자 scheme `cmux-diff-viewer://`로 서빙하는 React webview다(TCP listener 없음). `external/cmux/Native/DiffSidecar`는 stdin/stdout으로 말하는 Rust 바이너리(`cmux-diff-sidecar`, Rust 1.88 고정)다. 요청 하나는 1 MiB 이하, 10초 안에 EOF, 요청마다 끝난다. 프로토콜 타입은 TypeScript로 만들어 내고 CI가 오래된 것을 거절한다. 바이너리 검사(시스템 것이 아닌 dylib 없음, 5 MiB 이하)(`external/cmux/Native/DiffSidecar/README.md`). 리뷰 코멘트(`external/cmux/Packages/macOS/CmuxDiffComments/Sources/CmuxDiffComments/DiffComment.swift`): 파일, 쪽, 행 범위, 행 번호가 바뀔 때 다시 자리 잡기 위해 저장한 `lineText`, 메시지. 레포마다 저장하고 workspace의 "pending pool"에 넣는데, 이것이 **다음에 일어나는 터미널 TextBox 제출에 덧붙는다**(코멘트가 에이전트에 닿는 길이다). 그 뒤 `consumedAt`으로 표시한다(`external/cmux/Sources/Panels/DiffCommentsBridge.swift` 1~7행). 소켓 `comments.list`(`external/cmux/Sources/TerminalController+CommentsCommands.swift`).
- **파일 미리보기**(`external/cmux/Packages/macOS/CmuxFilePreviewCore`): 큰 글의 gutter를 위한 행 index일 뿐이다(UTF-16 행 시작, 편집 때 게으른 뒤쪽 delta, LF/CR/CRLF/유니코드 구분자).
- **Vault**(`external/cmux/docs/vault.md`): `cmux.json` 등록으로 하는 에이전트 세션 resume. `detect`(`processName`, `argvContains`), `sessionIdSource`(`argvOption "--session"`, `piSessionFile`, 그리고 내부의 `grokSessionDirectory`, `persistedStore`, `cmuxHookStore`), `{{sessionId}} {{sessionPath}} {{executable}} {{cwd}} {{sessionDir}}`가 든 `resumeCommand`/`forkCommand` 틀, `sessionDirectory`. 세션 JSONL 파일(512 KiB 이하)을 훑어 `sessionId|session_id|id`, `cwd|workingDirectory|…`, `gitBranch|branch`를 찾는다(`external/cmux/Sources/SessionIndexRegisteredAgents.swift` 740~791행). 알아보기는 hook이 아니라 프로세스 이름과 argv로 한다.
- **sudo broker**(`external/cmux/Packages/macOS/CmuxSudoBroker`, 파일 86개; `external/cmux/CLI/CMUXCLI+Sudo.swift`). 문제: 에이전트(나 대화형이 아닌 호출자)는 sudo 비밀번호 물음에 답할 수 없고, 에이전트의 터미널에 친 비밀번호는 그 맥락에 남는다. `cmux sudo run [-r reason] [-t timeout] (-c cmd | script.sh | -)`가 개인 spool에 요청을 쓴다. 앱이 검토한 스크립트 그대로와 요청자를 보이는 허락 시트를 띄운다. 허락하면 숨은 runner(`__cmux-sudo-runner`, 부모가 앱인지 확인한다)가 `sudo`로 `__cmux-sudo-privileged-executor`를 돌린다(root가 아니면 126으로 끝난다. 검토한 바이트 수, 기한, 토큰을 받는다). 프로세스 트리 기한 아래에서 돈다(+90초 유예, `external/cmux/Packages/macOS/CmuxSudoBroker/Sources/CmuxSudoBroker/SudoBroker.swift` 6행). 인증은 Touch ID를 생각한 것이다(`/etc/pam.d/sudo_local` / `sudo`에서 `pam_tid.so`를 찾는다, `SudoPAMConfiguration.swift`; `cmux sudo setup-touch-id`). 그래도 sudo가 비밀번호를 물으면 출력에서 정해 둔 물음 문자열을 알아보고 요청을 실패시킨다(`SudoAuthenticationOutputDetector.swift`). 번들한 도우미의 코드 서명은 고정한다. 종료 코드 = 명령의 것.
- **SSH 클립보드 신뢰**(`external/cmux/Packages/macOS/CmuxSSHClipboardTrust`): cmux가 관리하는 SSH surface의 OSC 52는 사용자가 **endpoint 신원 digest마다**(목적지, 포트, identity 파일, 지속되는 ssh 옵션. 그래서 한 호스트를 믿어도 표시 이름이 같은 다른 경로를 믿지 않는다) 허락할 때까지 거절한다. 허락은 **쓰기만**이고 읽기는 늘 거절한다(`external/cmux/Packages/macOS/CmuxSSHClipboardTrust/Sources/CmuxSSHClipboardTrust/SSHClipboardWriteTrustStore.swift` 4~71행). Cloud 미러는 provider 허락을 지킨다.
- **computer use**(`external/cmux/docs/computer-use.md`, `external/cmux/Packages/macOS/CmuxComputerUse`): `cmux-cua`(trycua/cua의 fork)를 MCP 서버로 번들하고, wrapper 스크립트로 cmux가 띄운 Claude Code / Codex에 넣는다. 손쉬운 사용과 화면 기록 권한은 터미널이 아니라 따로 된 도우미 앱에 준다. 소켓 proxy는 cmux 자신의 프로세스 트리만 가진 실행마다의 자격이 필요하다.
- **Simulator pane**(`external/cmux/docs/simulator-pane.md`, `external/cmux/Packages/macOS/CmuxSimulator`, 파일 430개): iOS Simulator 하나를 네이티브로 그린다. 비공개 CoreSimulator/SimulatorKit 일은 BGRA 링 버퍼에 쓰는 감독받는 자식에서 돈다. 첫 크래시에는 다시 띄우고, 둘째에는 더 띄우지 않고 마지막 frame을 둔다. CLI `cmux simulator tap 0.5 0.5` 따위, 좌표는 정규화한 것.
- **텍스트 동작**(`external/cmux/Packages/macOS/CmuxTextActions`): `type: "text"` 설정 동작(snippet). 글은 붙여넣고(앱이 켰으면 bracketed), `submit: true`일 때만 제출한다. 검사하는 initializer가 bidi와 zero-width 문자를 지우고 **모든 터미널 제어 문자를 거절**해서, escape를 넣는 snippet은 만들 수조차 없다(`external/cmux/Packages/macOS/CmuxTextActions/Sources/CmuxTextActions/CmuxTextActionPayload.swift` 3~33행).
- **업데이터**(`external/cmux/Packages/macOS/CmuxUpdater`): 채널마다·아키텍처마다 appcast를 쓰는 Sparkle(`UpdateFeedResolver.swift` 3~10행). 자체 UI는 "checking"을 최소 2초 보이고, 확인 시간 한도 10초, 멈춘 설치를 보이는 오류로 바꾸는 설치 watchdog(`InstallWatchdog.swift`, `UpdateTiming.swift`). MDM `DisableAutoUpdate`.
- **분석·텔레메트리**: PostHog(제품 이벤트)와 Sentry(크래시), 원격 feature flag 가져오기. 모두 익명 설치 id를 담는다. 설정 "Send anonymous telemetry"는 **기본으로 켜져 있다**(`external/cmux/Packages/macOS/CmuxSettings/Sources/CmuxSettings/Keys/AppCatalogSection.swift` 179~183행). 실행마다 한 번 읽고, MDM `DisableTelemetry`가 이긴다(`external/cmux/Sources/TelemetrySettings.swift`). XCTest와 debug 빌드에서는 `CMUX_POSTHOG_ENABLE=1`이 아니면 꺼진다. 적힌 내용 정책(`external/cmux/docs/posthog/mac-product-analytics.md` 12~26행): 속성은 enum, 개수, boolean, 버전, 시간 구간이다. 터미널 내용, 경로, 명령, 프롬프트, 호스트 이름, 레포 이름, 이메일, 오류 메시지는 절대 담지 않는다. 이벤트에는 `cmux_daily_active`, `cmux_hourly_active`, `cmux_feature_used`(기능마다 UTC 하루의 첫 사용)가 있고, 공통 속성은 앱 버전, 채널, macOS 버전, 요금제, 로그인 여부, workspace 수 구간이다. 로그인하면 `distinct_id`가 계정 id가 된다. `cmux feedback`은 사용자가 준 글과 그림을 보낸다.
- **관리 기기 정책**(`external/cmux/docs/managed-device-policies.md`): 도메인 `com.cmuxterm.app`의 강제 설정(nightly/rc 빌드도 따른다). boolean `DisableEmbeddedBrowser`, `DisableRemoteControl`, `DisableDeviceDiscovery`, `DisableIncomingDeviceAccess`, `DisableCloud`, `DisableRemoteConnections`, `DisableFileTransfer`, `DisableIrohNetworking`, `DisableTelemetry`, `DisableAutoUpdate`, `DisableAutomationWebhooks`, `DisableTLSTrustBypass`, `DisableComputerUse`, `DisableCustomSidebars`, `DisableAICredentialUpload`. enum `SocketControlMode`(`cmuxOnly`|`off`, 더 넓은 것은 `off`로 닫힌다). 브라우저 허용 목록 키. 프로필이 강제한 값만 센다. `defaults write`로 정책을 흉내 낼 수 없다. UI는 "Managed by your organization"을 보이고, palette는 명령을 숨기고, CLI는 관리 정책 오류로 거절한다. 셸에 사용자가 직접 친 `ssh`/`scp`는 범위 밖이라고 분명히 적는다.

## 엔지니어링 관례(짧게)

- `external/cmux/AGENTS.md`와 `CLAUDE.md`는 똑같다(111행). 레포 전체의 결정만 담고, 절차는 영역마다 `skills/*/SKILL.md`(testing, debugging, architecture, ghostty, localization, shortcuts, shared-behavior, socket-policy)에 있으며 에이전트는 맞는 skill을 먼저 읽어야 한다. 볼 만한 규칙: 사용자가 돌리고 있는 cmux를 절대 건드리지 않는다(태그 붙은 개발 빌드만). **고치기 전에 실패하는 회귀 테스트를 먼저 commit**하고, PR 본문에 red/green 명령과 "Observed / Not run"을 적는다. 독립적인 리뷰 하위 에이전트가 head를 통과시키면 PR을 병합한다(사람의 허락은 필요 없다). 새 소켓/원격 메서드는 모두 기본 거부이고 분석을 적어야 한다.
- `external/cmux/STYLE.md`(40행): PR/issue 글. 동작 변화부터 쓴다. 무엇을 돌렸고 그것이 무엇을 증명하는지 정확히 쓴다. 건너뛴 테스트는 아무것도 증명하지 않는다. 조사 과정을 늘어놓지 않는다.
- `external/cmux/REVIEW.md`(149행): 한 달 동안 고침으로 이어진 리뷰 코멘트 4,664개(모두 리뷰 봇의 것)에서 뽑았다. 큰 묶음: 변경을 테스트하지 않는 테스트(963), 취소·오래된 결과·경쟁(555), 경계 사례(512), 지역화(315), 보안(232), 고정 sleep과 폴링(228), CI(215), 진실의 출처 하나, 삼킨 오류, 정리·수명, 메인 스레드 일. 셸에 대한 규칙 하나: "Bash 3.2 and `set -u`: guard empty array expansion".
- 테스트: `external/cmux/tests/`(파일 745개, 대부분 진짜 셸이나 소켓을 모는 Python. 많은 것이 `test_issue_NNNN_*.py`. 셸 것의 예: `test_issue_5164_starship_prompt_composition.py`, `test_issue_11257_prompt_command_export.py`, `test_issue_15067_bash_watcher_churn.py`, `test_shell_first_prompt_spawns.py`, `test_shell_git_branch_stale_cwd.py`), `tests_v2/`(146개, v2 소켓 API), `cmuxTests/`, `cmuxUITests/`, 그리고 패키지마다 SwiftPM 테스트(`swift test --package-path Packages/macOS/X`). 순수 로직은 앱 host 없이 테스트하도록 패키지를 나눴다.
- CI: workflow 파일 242개(자체 runner, 청소 job, 예산 측정, 귀속). `scripts/verify-local.py`가 범위에 맞는 로컬 검사를 고른다.

## subline-terminal에 쓸 것

cmux가 보인 것에 묶은 생각과 함정이다. 크기는 대강이다.

1. **셸의 도움 없이 포트 찾기.** cmux는 앱이 PTY를 소유하지 않아서 `report_tty`가 필요하다. 이쪽 데몬은 PTY를 소유하므로 slave 장치(`stat` → `st_rdev`)와 자식을 안다. Linux: `/proc/PID/stat`의 7번 필드(`tty_nr`)가 그 장치와 같은 프로세스, 그것들의 `/proc/PID/fd/*` → `socket:[inode]`, 그것을 `/proc/net/tcp`와 `/proc/net/tcp6`의 LISTEN(상태 `0A`) 행과 맞춘다(훑기마다 한 번 읽는다. 네트워크 namespace마다이므로 컨테이너 netns의 프로세스는 맞지 않는데, 그래도 된다). macOS: cmux가 쓰는 libproc 호출 그대로(`proc_listallpids` + `kinfo_proc.e_tdev`, `PROC_PIDLISTFDS`, `PROC_PIDFDSOCKETINFO`, `TSI_S_LISTEN`), lsof 없이. 데몬에 이미 있는 계기: OSC 133 C와 D, foreground 프로세스 그룹이 바뀜. 실제 깜빡임에 맞춰 다듬은 일정을 그대로 쓴다: 200ms 모으기, 계기 뒤 0.5/1.5/3/5/7.5/10초에 훑기, 훑기마다 모든 세션, 포트는 바로 더하고 완전한 없음 3번 뒤에만 빼고, 불완전한 훑기로는 빼지 않는다. 포트를 보이는 창이 없으면 훑지 않는다(cmux의 `setScanningEnabled`). 신원 = pid + 시작 시각이고, 소켓을 읽은 뒤 pid→tty를 다시 확인한다(pid 재사용). 프로토콜: `SessionInfo`에 `ports: Vec<u16>`(`proto::VERSION`을 올린다). 중간.
2. **tty 밖의 백그라운드 서버.** `setsid`/`nohup`으로 띄웠거나 떨어져 나간 에이전트가 띄운 서버는 제어 tty를 잃고, tty 훑기는 그것을 놓친다. cmux는 에이전트 PID의 프로세스 트리를 2초마다 훑어 푼다. 데몬은 에이전트 hook 없이 세션의 뿌리 PID(자기 자식)에서 ppid를 펼쳐 범용으로 같은 일을 할 수 있다. foreground 프로그램 자신의 listener를 뺄지 정해야 한다(cmux는 에이전트 뿌리를 빼서 Claude Code의 IDE/MCP 포트가 보이지 않게 한다). subline-terminal에서는 "셸의 직접 자식"이 늘 에이전트가 아니므로 규칙이 필요하다. \[미결\] 후보.
3. **프롬프트에 남은 모드.** cmux는 프롬프트마다 초기화를 찍는다(마우스 9/1000/1002/1003/1005/1006/1015/1016, focus 1004, bracketed paste 2004, `?25h`, kitty 키보드 pop `CSI < 8 u`, modifyOtherKeys 끔, 남은 alt screen을 `ESC 7` + `?1049l`로 나가기). 이쪽 데몬은 `Term`을 소유하므로, 앞 명령이 죽임을 당한 채 OSC 133 A를 해석할 때 셸에서 바이트를 받지 않고 그 모드를 스스로 지울 수 있다. subline-terminal이 이미 그러는지는 확인 필요다(`crates/daemon/src`에서 그런 코드를 찾지 못했고, `screen.rs` 258행의 모드 읽기만 있다). 작다.
4. **macOS의 Bash 3.2.** `crates/proto/src/integration.rs`는 PS0(bash 4.4 이상), `${EPOCHREALTIME}`(5.0 이상), `${var@P}`(4.4 이상)를 쓴다. cmux는 `/bin/bash` 3.2를 실제 경우로 보고 PS0 없는 경로를 따로 둔다. 맥 사용자의 `$SHELL`이 `/bin/bash`면 `crates/daemon/src/pty.rs` 118~122행이 그 연동과 함께 `--rcfile`을 준다. macOS의 `/bin/bash` 3.2.57로 이 스크립트를 source해 보면: source는 성공하지만 PS0가 없어 133 C가 나가지 않고, `__st_t0`이 채워지지 않아 133 D와 걸린 시간도 없다. 프롬프트를 다시 그리는 키(`__st_again`)는 `${__st_set@P}`에서 `bad substitution`으로 실패한다. 133 A/B와 OSC 7은 나간다. macOS의 기본 셸은 zsh이므로 `$SHELL`을 `/bin/bash`로 둔 경우에만 해당한다. 적어도 `BASH_VERSINFO`로 연동을 나눠서 3.2는 133 A/B와 OSC 7만 받게 한다. 작다.
5. **배열인 `PROMPT_COMMAND`.** cmux는 `declare -p PROMPT_COMMAND`가 `declare -a`인지(bash 5.1+) 보고 배열 앞에 붙인다. subline-terminal의 문자열 대입(`integration.rs` 14행)은 배열 변수에 대해 0번 원소만 다시 쓰므로, 사용자의 배열에 원소가 더 있으면 `__st_prompt`가 마지막 hook이 아니게 되고 뒤의 hook이 그 뒤에 PS1을 바꿀 수 있다. bash 5.3에서 `PROMPT_COMMAND=(a b)`에 이 대입을 하면 `([0]="__st_status;a;__st_prompt" [1]="b")`가 되어 `b`가 `__st_prompt` 뒤에 돈다. 작다.
6. **fork 없는 프롬프트 hook.** cmux는 fork 비용을 거듭 찾아냈다(보안 에이전트 로그, issue #15066, #15067): `$(...)` 대신 `read -r <`로 HEAD 읽기, `sleep` 대신 `zselect`, `ps`/`lsof` 대신 커널 읽기. subline-terminal의 `__st_prompt`는 프롬프트마다 `$("$__st_bin" prompt ...)`를 돌린다. 설계상 프롬프트마다 fork+exec 한 번이다. 그것만으로는 괜찮지만 그것 하나로 둔다. cmux가 끝내 빼지 못한 것이 보고마다의 `nc`다. subline-terminal의 OSC만 쓰는 설계(표시와 cwd가 PTY로 가고, 셸에서 소켓을 쓰지 않는다)는 그런 종류의 비용이 아예 없다. 그대로 둔다.
7. **창에 브랜치와 dirty를 더한다면.** cmux의 방식은 `status.rs`(브랜치는 이미 프로세스 없이 읽는다)에 잘 맞는다: HEAD 읽기(worktree의 `gitdir:`를 안다). dirty = 추적하는 것만, `.git/index`를 해석해 `lstat`의 크기/mode/mtime을 견주고, 예산(항목 4,096개 / 100ms)과 첫 출력 바이트에서 멈추는 한도 있는 `git status --untracked-files=no` 대체. 타이머가 아니라 OSC 133 D와 `HEAD`, `index`, `refs`, `packed-refs`의 파일 시스템 감시(inotify/FSEvents)에서 새로고침한다. 중간. 추적 파일 거르기까지는 처음에 필요 없다.
8. **PR을 하게 된다면.** cmux에서 가져올 최소한의 책임 있는 클라이언트: `GH_TOKEN`/`GITHUB_TOKEN`의 토큰, 없으면 5분 캐시한 `gh auth token`. 익명은 절대 없다. 브랜치마다 `pulls?head=owner:branch&state=all`. ETag/If-None-Match(304는 rate limit에 세지 않는다). `X-RateLimit-Reset`과 `Retry-After`를 따른다. 보이는 세션은 10초, 나머지는 jitter를 둔 60초. 기본으로 꺼 둔다.
9. **bash 연동에 옮길 만한 셸 쪽 guard**: 첫 hook에서 잡은 `$?`를 돌려준다. 함수 이름을 담은 것을 export하지 않는다(cmux의 #11257). 연동은 사용자 rc 뒤에 읽는다(이미 그렇다). rc 파일을 쓸 수 없으면 깨진 `--rcfile`보다 `--rcfile` 없이 bash를 띄운다(cmux의 "읽을 수 있는 bootstrap이 아니면 돌리지 않는다" 규칙). `crates/daemon/src/shell.rs` 22~29행: `bash_rc()`가 쓰기에 실패하면 `None`을 돌려주고 `pty.rs`가 그때 `--rcfile`을 넘기지 않으므로 이미 맞다.
10. **zsh를 하게 된다면.** cmux의 ZDOTDIR 방식이 참고다: `ZDOTDIR`을 어느 폴더로 정하고, 그 폴더의 `.zshenv`가 먼저 진짜 ZDOTDIR을 되돌리고, 사용자의 `.zshenv`를 읽고, `always` 블록 안에서 `add-zsh-hook`으로 hook을 등록한다. `.zshrc`/`.zprofile`/`.zlogin` shim은 안전망으로 둔다. 사용자가 이미 정한 `ZDOTDIR`을 다룬다. 지금은 범위 밖이다(bash와 PowerShell만).
11. **에이전트를 위한 ID.** agent-browser-port-spec의 결정: `session:N` 식의 짧은 ref, 전역, 단조 증가, 데몬이 사는 동안 다시 쓰지 않음, 긴 id와 함께 받음. subline-terminal의 세션 이름은 사용자가 보는 것이다. 데몬마다 다시 쓰지 않는 숫자 ref(핫 리스타트를 넘어 지킨다)가 있으면 에이전트가 이름이 바뀐 뒤에도 세션을 가리킬 수 있다. 작다, CLI와 proto.
12. **snippet의 안전 규칙.** cmux의 텍스트 동작은 타입의 생성자에서 모든 터미널 제어 문자를 거절하고 bidi/zero-width 문자를 지운다. `[[commands]]`나 `send --paste`가 생기면([../cmux.md](../cmux.md)) 같은 식으로 검사한다. 작다.
13. **OSC 52 정책.** cmux는 클립보드 *쓰기*를 SSH endpoint마다 허락하고 읽기는 절대 하지 않는다. 데몬이 프로그램의 OSC 52 읽기 요청(`?`)을 어떻게 다루는지 볼 만하다. 쓰기만 하는 기본이 안전하다(subline-terminal에 대해서는 확인 필요).
14. **텔레메트리의 선례.** cmux는 분석을 기본으로 켜고 내용 거부 목록과 MDM 끄기 스위치를 둔다. subline-terminal에는 없다. 가져올 것은 없고, 크래시를 보고하게 되면 `external/cmux/docs/posthog/mac-product-analytics.md` 24~26행의 거부 목록이 쓸 만한 목록이다.
15. **셸 연동 테스트.** cmux의 테스트는 진짜 연동 파일을 가짜 소켓과 함께 격리한 셸에서 돌리고 띄운 프로세스를 세거나(`tests/test_shell_first_prompt_spawns.py`) starship과의 조합을 본다(`test_issue_5164_*`). subline-terminal에서 같은 것은 데몬 테스트 층에 맞는다: rc와 함께 bash를 PTY에서 띄우고, OSC sequence의 순서와 사용자의 `PROMPT_COMMAND`(문자열과 배열)가 여전히 도는지 확인한다.
