# tmux 호환

[← 설계](../design.ko.md) · [English](tmux.md)

Claude Code의 agent teams는 tmux 안에서 돌면 teammate를 tmux pane에 띄운다(`teammateMode`가 `tmux`이거나, `auto`이고 `TMUX`가 있을 때). `subline-terminal claude [ARGS...]`는 Claude Code가 tmux 대신 이 터미널의 [pane](panes.ko.md)을 쓰게 한다. macOS와 Linux만이다.

방법은 둘이다. Claude Code의 프로세스에만 tmux 안이라는 표시를 주고, 그 PATH 맨 앞에 `tmux`라는 이름의 이 프로그램을 둔다. 그 `tmux`는 Claude Code가 부르는 tmux 명령을 이 터미널의 세션으로 한다: pane은 세션이고, 새 pane은 [옆에 띄우기](beside.ko.md)다.

받는 명령은 Claude Code 2.1.335가 teammate를 띄울 때 부르는 것이다. Claude Code 안에서 쓰는 명령이라 버전마다 바뀔 수 있다. 그래서 Claude Code가 teammate를 띄우고 이름을 붙일 때 부르는 명령을 그 순서대로 부르는 테스트를 둔다([테스트](#테스트)).

## subline-terminal claude

- 그 세션에서 `claude --teammate-mode tmux ARGS...`를 실행한다.
- `--teammate-mode tmux`는 사용자 인자 앞에 둔다. Claude Code의 하위 명령(`mcp` 따위)도 이 뒤에서 그대로 읽힌다.
- 세션 밖(`SUBLINE_TERMINAL_ID`가 없다)에서 부르면 이유를 쓰고 1로 끝난다.
- 데몬이 없으면 띄운다.
- Windows에서는 지원하지 않는다고 쓰고 1로 끝난다.

그 프로세스에만 세 가지를 준다.

- `TMUX=<데몬 소켓>,<데몬 pid>,0`: tmux가 있다는 표시이고, tmux와 같은 형식이다. pid는 소켓 맞은편의 프로세스로 안다(macOS `LOCAL_PEERPID`, Linux `SO_PEERCRED`). 알 수 없으면 0이다.
- `TMUX_PANE=%<그 세션의 id>`.
- PATH 맨 앞의 `tmux`: shim의 폴더를 PATH 맨 앞에 두고, 이미 있던 같은 폴더는 뺀다.

세션 전체에 `TMUX`를 두지 않는다. 그러면 다른 프로그램이 tmux 안이라고 여긴다.

## 리더가 tmux 안이라고 여기는 것

`TMUX`가 있으면 Claude Code는 리더 자신도 tmux 안이라고 여긴다. 그래서 이렇게 된다.

- 시작할 때 `display-message`로 터미널을 묻는다. shim이 tmux처럼 답한다.
- 클립보드에 쓸 때 `tmux load-buffer -w -`를 먼저 부르고, OSC 52를 그대로 한 번, tmux passthrough로 감싸 한 번 보낸다.
  - shim은 `load-buffer -w`를 받아 데몬을 거쳐 그 세션을 보이는 창의 클립보드에 쓴다(`Act::Clipboard`, 아래 [세션은 id로](#세션은-id로)).
  - 데몬은 OSC 52처럼 그 세션의 owner 창에 `Notice::Clipboard`를 보낸다. owner가 없거나 owner가 그 세션을 보이고 있지 않으면 그 세션을 보이는 모든 창에 보낸다.
  - owner가 `attach --here`로 보는 클라이언트면 아무것도 보내지 않는다: 그대로 보낸 OSC 52가 바깥 터미널에 간다.
- 그림은 tmux passthrough가 있다고 답할 때만 그린다. shim은 passthrough가 없다고 답한다(`allow-passthrough`가 `off`). 그래서 `subline-terminal claude`의 리더는 그림을 그리지 않는다. passthrough를 받아 그림을 그리게 할지는 [미결 질문](../open-questions.ko.md)이다.

## tmux라는 이름의 프로그램

- `tmux`는 subline-terminal 바이너리를 가리키는 링크다. 자리는 데몬 소켓의 폴더의 `tmux-shim/tmux`다.
- `subline-terminal claude`가 부를 때마다 확인해, 없거나 다른 곳을 가리키면 다시 만든다.
- 바이너리는 제 이름이 `tmux`면 아래 명령만 받는다.

### 명령 줄 읽기

- tmux처럼 읽는다: 플래그는 `-dP`처럼 붙여도 되고, 값은 같은 낱말(`-t%3`)이나 다음 낱말이다. `--`나 옵션이 아닌 첫 낱말(`-` 하나도 옵션이 아니다)에서 옵션이 끝난다. 같은 옵션을 여러 번 주면 마지막 값을 쓴다(`-e`는 모두 쓴다).
- 줄인 이름도 받는다: `splitw`, `display`, `lsp`, `send`, `killp`, `selectp`, `respawnp`, `show`, `loadb`, `selectl`, `resizep`, `set`, `setw`.
- `\;`로 명령을 잇는 것은 읽지 않는다: `;`는 그 명령의 낱말로 남는다.
- 앞에 붙는 전역 옵션 `-S PATH`와 `-L NAME`은 받고 무시한다. Claude Code는 모든 호출에 `-S <TMUX의 첫 쉼표 앞>`을 붙인다.

### pane과 창

- pane id `%N`은 세션 id다.
- 창 `@N`과 tmux 세션 이름은 리더(`subline-terminal claude`를 부른 세션, `TMUX_PANE`)의 id다.
- `-t`가 없으면 `TMUX_PANE`이다. `TMUX_PANE`도 없으면 1로 끝난다.
- `-t`는 `%N`, `@N`, 세션 이름 `N`과 그 뒤의 `:0`(창은 하나다), `.P`(pane의 자리, `list-panes`의 순서)를 받는다. 그래서 `split-window -P`가 찍는 `N:0.P`도 받는다.
- 창을 가리키면 그 첫 pane이다.
- pane의 창: 리더의 창은 리더 자신이다(리더가 다른 세션 옆에 띄운 세션이어도). 다른 세션의 창은 그 세션의 부모(`parent`)이고, 없으면 제 id다.

### 세션은 id로

- shim은 대상을 세션 id로 정하고, 바꾸는 요청도 id로 보낸다: `Request::Session(Target::Id(id), act)`.
- shim이 쓰는 `Act`는 `Respawn { command, cwd }`·`Send`·`Kill`·`Rename { to, numbered }`·`Clipboard`·`SetParent`다.
- 그래서 teammate 둘을 한꺼번에 띄우는 동안 다른 세션의 이름이 바뀌거나 옛 이름을 다른 세션이 가져도 엉뚱한 세션을 건드리지 않는다.
- shim은 `Rename`을 `numbered`로 보낸다: 데몬이 다른 세션이 쓰지 않는 이름(`to`, `to-1`, …)을 한 번에 고르고, 이미 그 이름들 가운데 하나면 그대로 둔다.
- 그 id의 세션이 없으면 데몬이 거절하고 shim은 1로 끝난다.

## 받는 명령

### -V

- `tmux 3.4`를 찍는다.

### display-message

`display-message -p [-t T] [-F FORMAT | FORMAT]`: 형식을 그 pane의 값으로 채워 찍는다. `-F`와 `FORMAT`을 함께 주면 1이다.

| 변수 | 값 |
| --- | --- |
| `#{pane_id}` | `%`와 세션 id |
| `#{window_id}` | `@`와 창의 id |
| `#{session_name}` | 창의 id |
| `#{window_index}` | 늘 0 |
| `#{pane_index}` | `list-panes`의 순서 |
| `#{pane_title}` | 세션 이름 |
| `#{pane_dead}` | 끝난 세션이면 1, 아니면 0 |
| `#{pane_current_command}` | 앞에 도는 프로그램(`SessionInfo.program`). 세션이 띄운 프로그램 자신이 앞에 있거나 끝난 세션이면 빈 글이다 |
| `#{pane_current_path}` | 세션의 폴더. 모르면 빈 글이다 |

시작할 때 묻는 터미널 필드는 정해진 값으로 답한다.

| 변수 | 값 |
| --- | --- |
| `client_termtype` | `subline-terminal` |
| `allow-passthrough` | `off` |
| `focus-events` | `on` |
| `pane_top`, `pane_left` | 0 |
| `status` | `off` |
| `status-position` | `bottom` |
| `window_bigger` | 0 |

- 모르는 변수는 빈 글이고, `##`는 `#`이다. 그 밖의 `#`은 그대로 둔다.
- `-p`가 없으면(상태 줄에 띄우는 글) 아무것도 하지 않고 0으로 끝난다.

### split-window

`split-window [-bdfhvIPZ] [-l N] [-p N] [-t T] [-c DIR] [-e NAME=VALUE]... [-F FORMAT] [-- COMMAND...]`: `run --beside`다(`COMMAND`가 없으면 셸).

- 새 세션의 환경은 shim의 환경([새 세션에 넘기지 않는 것](#새-세션에-넘기지-않는-것)을 뺀 것)에 `-e`를 더한 것이다. 같은 이름의 변수는 `-e`의 값이 된다.
- 새 pane은 `-t`가 가리키는 pane을 기준으로 연다(창을 가리키면 그 첫 pane). 방향과 크기는 `run --beside`의 `--side`와 `--size`로 옮긴다([자리](beside.ko.md#자리)).

  | 플래그 | 옮긴 것 |
  | --- | --- |
  | `-h` | `--side right`, `-b`와 함께면 `left` |
  | `-v` | `--side below`, `-b`와 함께면 `above` |
  | `-l N` | `--size`: `-h`면 N칸, `-v`면 N행 |
  | `-l N%`, `-p N` | `--size N%` |

  - `-l`과 `-p`를 함께 주면 `-l`이다.
  - `-h`도 `-v`도 없으면 `-b`, `-l`, `-p`는 무시하고, 새 pane의 위치는 배치 방식이 정한다. tmux는 이때 `-v`로 나누지만, 방향을 주지 않은 호출은 배치 방식에 맡긴다.
  - `-h`와 `-v`를 함께 주면 마지막 것이다.
  - 읽지 못한 크기(숫자가 아니다, 0, 100% 이상)는 1로 끝나고 세션을 만들지 않는다.
  - `-f`, `-Z`, `-I`는 받고 무시한다.
- 새 세션의 부모는 `-t`가 가리키는 pane의 창(그 첫 pane)이다. teammate를 가리켜도 리더가 된다. 그래서 teammate의 부모는 한 겹이다(사용자가 목록에서 끌어 바꾸지 않는 한).
  - 기준 pane이 그 창의 첫 pane이 아니면, 옆에 띄운 뒤 `Act::SetParent`로 부모를 창의 첫 pane으로 되돌린다. 옆에 띄우기는 기준 세션을 부모로 두기 때문이다.
- Claude Code가 teammate를 띄우는 호출은 이렇게 된다.
  - 첫 teammate는 `-t <리더> -h -l 70%`다: 리더의 pane을 오른쪽으로 나누고 새 pane이 70%를 받는다.
  - 둘째는 `-t <첫 teammate> -v`다: 첫 teammate의 pane을 위아래로 반씩 나눈다.
  - 그래서 리더가 왼쪽, teammate들이 오른쪽에 위아래로 쌓인다. 자리가 모자라면 띄우지 않고 이유를 stderr에 쓴다(teammate는 돈다).
  - 그 뒤의 `select-layout main-vertical`과 `resize-pane -x 30%`는 아무것도 하지 않는다([아무것도 하지 않는 명령](#아무것도-하지-않는-명령)). 그래서 배치 방식이 auto가 아니면 셋째부터는 나뉜 pane이 다시 고르게 되지 않는다. 고르게 할지는 [미결 질문](../open-questions.ko.md#tmux-호환에서-select-layout)이다.
- `-P`면 새 pane을 `-F`의 형식(없으면 tmux처럼 `#{session_name}:#{window_index}.#{pane_index}`)으로 찍는다.
- `-d`가 없으면 tmux처럼 새 pane이 키를 받는다(`--focus`). Claude Code는 늘 `-d`를 준다.
- 세션 이름은 데몬이 프로그램의 파일 이름에서 정한다(다른 세션이 쓰면 `-1`, `-2`, …). 셸의 명령 줄이면 그 셸의 이름이고, `COMMAND`가 없으면 쓰이지 않는 첫 번호다.
- 폴더는 `-c`, 없으면 shim의 폴더다.
- 세션을 만든 연결에서 `beside`(`run --beside`의 `place`·`start`·`show`)를 그대로 쓴다. 띄우지 못한 이유는 stderr에 쓴다.
- 세션이 생겼으면 창에 보이지 못했어도 그 id를 찍고 0으로 끝난다(teammate는 돌고, 사이드바에서 볼 수 있다). `-t`의 pane이 없거나 세션을 만들지 못했을 때만 1이다.

`COMMAND`를 읽는 법(`respawn-pane`도 같다):

- 낱말 하나면 셸의 명령 줄이다(`$SHELL -c`, `$SHELL`이 절대 경로가 아니면 `/bin/sh`).
- 다만 프로그램 이름뿐인 낱말(영숫자와 `_-./`)이 PATH에 있으면 바로 실행해 세션이 그 이름(`cat`)을 받는다. PATH에 없으면(셸의 builtin이나 alias) 셸로 넘긴다.
- 낱말이 여럿이면 프로그램과 인자다.

### respawn-pane

`respawn-pane [-k] [-t T] [-c DIR] [-e NAME=VALUE]... [-- COMMAND...]`: 그 세션의 프로그램을 끝내고, 같은 세션(id, 이름, 부모)에서 `COMMAND`를 띄운다([프로그램 바꾸기](beside.ko.md)).

- Claude Code는 먼저 `cat`으로 pane을 만들고, teammate 명령을 이것으로 보낸다(`/bin/sh -c '…'`이거나 낱말 하나).
- `COMMAND`는 `split-window`와 같이 읽는다. 없으면 셸이다.
- `-k`가 없어도 끝낸다.
- 폴더는 `-c`, 없으면 세션의 폴더다.
- 환경은 `split-window`와 같다: 전의 프로그램의 것이 아니라 shim의 환경에 `-e`를 더한 것이다.
- 끝난 세션에서도 띄운다.

### list-panes

`list-panes [-as] [-t T] [-F FORMAT]`: 창의 pane을 한 줄씩 찍는다.

- 창은 `-t`가 가리키는 pane의 창이다.
- `-a`, `-s`는 받고 무시한다. 창은 하나다.
- 창의 첫 pane(리더)이 첫 줄이고, 그다음은 그 세션을 부모로 둔 세션들(`parent`)을 만든 순서(id의 순서)로 둔다.
- 지워진 세션은 목록에 없고, 끝난 세션은 남는다(`#{pane_dead}`가 1).
- `-F`가 없으면 `#{pane_index}: [#{pane_title}] #{pane_id}`로 찍는다.

### send-keys

`send-keys [-t T] [-l] KEYS...`: Claude Code가 teammate를 띄울 때는 부르지 않지만, tmux에 맞춘 다른 도구가 흔히 쓰므로 둔다.

- 글은 그대로 보내고, 키 이름은 그 바이트로 보낸다: `Enter`, `Escape`, `Tab`, `BTab`, `Space`, `BSpace`, 방향키(`Up`·`Down`·`Left`·`Right`), `Home`, `End`, `PageUp`(`PPage`), `PageDown`(`NPage`), `Delete`(`DC`), `Insert`(`IC`), `C-글자`, `M-글자`.
- 낱말 사이에 아무것도 넣지 않는다.
- `-l`이면 모두 글이다.
- 끝난 세션이면 1이다.

### kill-pane

- `kill-pane -t T`: 세션을 끝내고 목록에서 지운다.

### select-pane

`select-pane -t T [-T TITLE] [-P STYLE]`

- `-T`는 그 세션의 이름이 된다(다른 세션과 겹치면 `-1`, `-2`, …). 메모는 teammate가 상태를 알릴 때마다 덮이므로 쓰지 않는다.
- 포커스는 옮기지 않으므로 `-T`가 없으면(비어 있어도) 아무것도 하지 않는다.
- `-P`는 받고 무시한다.

### show-options

`show-options -Av -t T default-shell`: 셸 경로를 찍는다.

- 경로는 shim의 `$SHELL`(리더 세션의 셸이다)이고, 절대 경로가 아니면 `/bin/sh`다.
- `-v`가 없으면 `default-shell 경로`다.
- `-A`, `-g`, `-p`, `-q`, `-w`, `-t`는 받고 무시한다.
- 다른 옵션은 1이다.

### load-buffer

`load-buffer [-w] [-b NAME] [-t T] -`

- `-w`면 stdin을 클립보드로 보낸다. `-` 대신 파일 경로면 그 파일이다.
- 받는 창은 `TMUX_PANE`의 세션을 보이는 창이다. `-b`와 `-t`는 받고 무시한다.
- UTF-8이 아닌 바이트는 U+FFFD가 된다.
- `-w`가 없으면 tmux의 버퍼에만 넣는 것이고 그 버퍼는 없으므로, 읽고 버린 뒤 0으로 끝난다. Claude Code는 `-w`가 실패할 때만 이것을 부른다.

### 아무것도 하지 않는 명령

- 모양과 옵션만 바꾸는 명령(`select-layout`, `resize-pane`, `set-option`, `set-window-option`)은 아무것도 하지 않고 0으로 끝난다. 그 플래그와 인자는 읽지 않는다.
- Claude Code는 teammate마다 `set-option -p remain-on-exit`·`pane-border-format`, `select-layout main-vertical`, `resize-pane -x 30%`를 부른다.

### 모르는 명령과 실패

- 그 밖의 명령, 받는 명령의 모르는 플래그, 읽지 못한 명령 줄(값이 없는 옵션, 읽지 못한 `-t`, 남는 인자)은 1로 끝난다.
- 그때 stderr와 터미널 로그(데몬 소켓 옆의 `terminal.log`)에 명령 줄을 남긴다. 새 버전의 Claude Code가 무엇을 부르는지 보게 하려는 것이다.
- 읽은 명령이 실패하면(없는 pane, 데몬에 붙지 못함 따위) stderr에만 쓰고 1이다. shim은 데몬을 띄우지 않는다.

## 새 세션에 넘기지 않는 것

새 세션에는 `TMUX`, `TMUX_PANE`, shim이 붙인 PATH를 넘기지 않는다. teammate가 제 안에서 또 teammate를 띄우지 않게 하고, 리더의 pane을 제 것으로 여기지 않게 하려는 것이다.

- 이 셋은 Claude Code가 띄우는 프로그램(셸 도구 따위)에도 가므로, 빼는 일은 클라이언트가 제 프로세스의 환경을 데몬에 보낼 때 한다(`proto::env::process_vars`). 그래서 그 안에서 부른 `run --beside`, `run -d`, `new -d`, 창도 넘기지 않는다.
- macOS에서 이미 떠 있는 앱에 창을 넘길 때는 부른 프로세스의 환경을 그대로 앱에 보내고, 앱은 그 창의 세션에 그 환경을 쓴다.
- `TMUX`는 이 데몬의 소켓을 가리킬 때만 빼고(`TMUX_PANE`도 그때 함께), 진짜 tmux의 것은 둔다.
- PATH에서는 shim의 폴더를 뺀다.
- Claude Code가 제 자식에 두는 `CLAUDECODE`, `CLAUDE_CODE_ENTRYPOINT` 따위는 데몬이 모든 세션에서 뺀다(`proto::env::RUN_VARS`). 그래서 shim이 띄운 셸 pane의 `claude`가 제가 다른 Claude Code 안에 있다고 여기지 않는다.
- Claude Code의 teammate 명령은 필요한 것을 명령 줄에서 다시 준다(`env CLAUDECODE=1 …`).

## 구조

- `main`이 제 이름(`argv[0]`)이 `tmux`인지 먼저 본다(Unix만).
- 명령 줄 읽기와 형식(`#{…}`) 채우기는 `crates/terminal/src/cli/tmux.rs` 하나에 둔다.
- 하는 일은 있는 CLI의 함수(`beside::start`·`beside::show`, 세션 목록)와 `Request::Session`을 쓴다.
- 터미널 로그 파일을 여는 일은 core의 `window::terminal_log` 하나다(macOS 앱, Windows의 `subline-terminalw`와 같이 쓴다).

## 테스트

- CLI 테스트 하나(`claude_code_starts_its_teammates_in_sessions_beside_its_own_through_tmux`)가 Claude Code가 teammate를 띄울 때 부르는 명령을 그 순서대로 부른다.
  - `subline-terminal claude`가 `claude`에 주는 인자, `TMUX`, `TMUX_PANE`, PATH와 링크를 본다.
  - `-V`, `display-message`, `list-panes`, `split-window -d … -- cat`, `set-option`, `show-options -Av default-shell`, `respawn-pane -k`, `select-pane -T`, 둘째 teammate의 `split-window`, `select-layout`, `resize-pane`, `send-keys`, `kill-pane`을 차례로 부르고, 그때마다 세션의 id·이름·`parent`와 teammate가 받은 환경을 본다.
  - 모르는 명령이 1로 끝나고 `terminal.log`에 남는지 본다.
- Claude Code의 환경(`TMUX`, `TMUX_PANE`, shim의 PATH, `CLAUDECODE`)에서 부른 `run -d`와 `run --beside`의 세션이 그것을 받지 않고, 진짜 tmux의 `TMUX`는 받는지 보는 CLI 테스트가 있다.
- `split-window -t <teammate> -v -l 8`이 그 teammate를 보이는 창에 아래 8행으로 알려지고, 새 세션의 부모는 리더인지 보는 CLI 테스트가 있다.
- `load-buffer -w -`의 글이 세션을 보이는 창에 `Notice::Clipboard`로 가고 `-w`가 없는 것은 가지 않는지 보는 CLI 테스트가 있다.
- 명령 줄 읽기, `split-window`의 방향과 크기, `-t`의 형식, pane의 순서, 형식 채우기, 키 이름, `COMMAND` 읽기는 `crates/terminal/src/cli/tmux.rs`의 단위 테스트가 본다.
- Windows의 tmux 호환은 두지 않는다([창 안의 분할](panes.ko.md)).
