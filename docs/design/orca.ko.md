# Orca와 함께 쓰기

[← 설계](../design.ko.md) · [English](orca.md)

[Orca](https://github.com/stablyai/orca)는 git worktree마다 작업 공간을 두고 그 안에서 에이전트를 띄우고 감독하는 데스크톱 앱이다. subline-terminal과 Orca를 한 기계에서 함께 쓸 때 어느 쪽이 무엇을 맡는지, 지금 되는 것과 되지 않는 것, 바꿀 후보를 적는다.

이 문서의 "지금"은 subline-terminal 0.2.0-dev와 Orca 1.4.300에서 확인한 동작이다. [제안](#제안)과 [열린 질문](#열린-질문)은 아직 정하지 않은 것이다.

## Orca의 개념

subline-terminal과 맞닿는 것만 적는다.

| Orca의 말 | 무엇 | subline-terminal에서 가까운 것 |
| --- | --- | --- |
| 프로젝트, 레포 | Orca에 등록한 git 레포나 폴더 | 없다 |
| 워크스페이스(worktree) | 레포의 git worktree 하나와 그 메타데이터(이름, 코멘트, 상태, PR, 이슈, 부모 워크스페이스). 작업 하나의 단위다 | 세션의 `tree`(세션의 폴더에서 찾은 git 작업 트리) |
| 터미널 | Orca 창 안의 xterm 탭과 pane. Orca가 PTY를 소유하고 `terminal_…` 핸들로 가리킨다 | 세션 |
| 에이전트 | 워크스페이스 안에서 도는 Claude Code, Codex 등. chat(Orca가 그리는 대화창)이거나 terminal(터미널 안의 CLI)이다. `orca_session_id`로 가리킨다 | 에이전트가 도는 세션 |
| 에이전트 상태 | Orca가 에이전트에 건 hook으로 아는 `working`, `blocked`, `waiting`, `done` | 알린 상태(`busy`, `waiting`, `done` …) |
| 오케스트레이션 | coordinator 에이전트가 worker 에이전트에게 task를 dispatch하고, Orca의 메일(`orchestration send`, `ask`, `worker_done`)로 주고받는다. worker는 제 워크스페이스나 새 worktree에서 돈다 | 하네스(`run --beside`, `send --mark`, `wait --since`) |
| `orca serve` | 창 없이 도는 Orca 런타임. 다른 기계의 Orca 앱이 pairing code로 붙어(`environment add`) 그 기계의 워크스페이스와 에이전트를 다룬다 | 없다(데몬은 같은 사용자의 로컬 소켓만 받는다) |
| 플러그인 | Orca 사이드바의 패널, 명령, hook. trusted worker는 Node 코드로 워크스페이스·에이전트 이벤트를 받는다 | 없다 |

- `orca terminal read`는 지정한 범위의 출력이나 지금 화면을 한 번 읽는다. PTY의 흐름에 붙는 것이 아니다. 그래서 Orca 밖에서 Orca 터미널을 계속 보이는 방법은 없다.
- Orca는 에이전트끼리 터미널에 글을 치지 말고 메일로 주고받으라고 가르친다(`orca skills get orca-cli`).

## 역할

| | Orca | subline-terminal |
| --- | --- | --- |
| 쓰는 때 | 작업을 시작하고, 나누고, 감독하고, 정리할 때. 늘 켜 두는 앱이 아니다 | 셸과 프로그램을 쓰는 모든 때. 바로 뜨는 창 |
| 맡는 것 | 워크스페이스(worktree 만들기와 지우기, PR, 이슈), 에이전트 띄우기와 그 상태, worker 감독과 메일, 원격 기계의 워크스페이스 | 세션(창보다 오래 사는 PTY), 사이드바의 상태, pane, 핫 리스타트, 다른 도구가 띄우는 세션 |
| 하지 않는 것 | 가벼운 터미널. 창이 닫혀도 사는 세션 | worktree 묶기, PR 표시([설계](../design.ko.md#하지-않는-것)). 다른 기기에서 붙기 |

- 둘은 서로를 대체하지 않는다. Orca가 ghostty나 alacritty를 대체하지 않는 것처럼 subline-terminal도 대체하지 않는다.
- subline-terminal은 세 가지로 쓰인다: 사용자가 직접 쓰는 창, 다른 도구(Orca 포함)가 세션을 띄우는 터미널, 그 자체로 도는 하네스. 하네스(`examples/harness/`, [프로그램이 옆에 띄우기](beside.ko.md), [세션 사이의 메시지](flow.ko.md), [`subline-terminal claude`](tmux.ko.md))는 Orca가 있다고 줄이지 않는다.

### 겹치는 것과 어느 쪽이 정하는가

| 겹치는 것 | 정하는 쪽 | 이유 |
| --- | --- | --- |
| 작업 단위(어느 worktree에서 무슨 일을 하는가) | Orca | worktree를 만들고 지우는 것이 Orca다. subline-terminal은 세션의 폴더에서 `tree`를 읽을 뿐이다 |
| 세션이 사는 곳 | subline-terminal | 창과 Orca가 꺼져도 살아야 하는 것(dev 서버, 사용자에게 넘긴 셸)은 데몬에 둔다 |
| 에이전트의 상태 | 에이전트가 도는 쪽 | Orca 터미널의 에이전트는 Orca의 hook이, 세션의 에이전트는 `hook claude`와 `status`가 알린다. 한 에이전트를 두 쪽이 알리지 않는다 |
| 에이전트에게 일을 주는 길 | 그 에이전트를 띄운 쪽 | Orca가 띄운 에이전트는 Orca 메일로, 세션에 띄운 에이전트는 `send`와 `wait`로 |
| Claude Code의 agent teams | 리더가 도는 쪽 | Orca 터미널에서는 `orca claude-teams`, 세션에서는 `subline-terminal claude` |

## Orca 에이전트가 세션을 띄우기 (지금)

Orca 에이전트는 세션 밖에서 돈다: 환경에 `SUBLINE_TERMINAL_ID`가 없다. 세션 밖에서 되는 명령으로 세션을 띄우고 다룬다.

### 세션 밖에서 되는 명령

| 되는 것 | 되지 않는 것 |
| --- | --- |
| `run -d`, `new -d`, `ls --json`, `status --of`, `wait`, `capture`, `history`, `send`, `exec`, `kill`, `peers`(명령을 부른 폴더의 트리로 찾는다), `attach NAME`(창을 띄울 수 있는 환경에서) | `self`, `status`, `say`(1로 끝난다). `run --beside`는 세션을 만들지만 보이지 않는다. [메시지](flow.ko.md)의 표시가 없다(보낸 세션이 없다) |

쓰임마다:

| 쓰임 | 명령 |
| --- | --- |
| dev 서버 | `run -d --name WS-dev -- npm run dev`. 에이전트가 끝나도, Orca를 꺼도 돈다 |
| 빌드, 테스트 | `run -d --name WS-test -- cargo test` 뒤 `wait --for ended`와 `capture`. Orca 터미널에서 돌려도 되는 일이고, 세션으로 하면 사용자가 사이드바에서 열어 본다 |
| 대화형 셸 넘겨주기 | `new -d WS-shell` 뒤 `exec WS-shell -- '…'`으로 준비하고 이름을 사용자에게 알린다. 사용자는 사이드바에서 연다 |
| 셸의 한 줄과 그 exit code | `exec` |

`WS`는 Orca 워크스페이스의 이름이다([이름](#이름)).

### Orca 워크스페이스와 세션을 묶기

- 묶음은 세션의 폴더다. `run -d`와 `new -d`의 세션은 명령을 친 폴더에서 뜨고, Orca 에이전트의 폴더는 워크스페이스의 worktree다. 그래서 `ls --json`의 `tree`가 Orca의 `worktree.path`와 같다. 이름 규칙이 없어도 어느 워크스페이스의 세션인지 안다.
- `peers`는 세션 밖에서도 부른 폴더의 트리로 찾는다. Orca 에이전트는 `peers`로 같은 worktree에서 일하는 세션의 에이전트(사용자가 subline-terminal에서 띄운 Claude Code 따위)를 본다.
- 반대로 세션의 에이전트는 `peers`로 Orca 터미널의 에이전트를 보지 못한다. 그것은 세션이 아니다.
- 부모: 세션 밖에서 띄운 세션은 부모가 없다(사이드바의 맨 위). 세션 밖에서 부모를 둘 명령은 없다([제안](#제안)).

#### 이름

- 데몬의 이름은 모든 세션에서 하나씩이다. 워크스페이스 둘이 `dev`를 띄우면 둘째는 `dev-1`이 된다.
- 그래서 Orca 에이전트는 이름 앞에 워크스페이스의 이름을 붙인다: `slt-orca-design-dev`. 사이드바에서 어느 워크스페이스의 것인지 읽힌다.
- 명령이 찍은 이름을 쓴다(겹치면 `-1`이 붙는다).

### 정리

- 세션은 그것을 띄운 에이전트가 끝낸다(skill의 규칙). 에이전트가 끝나거나 Orca의 worker가 닫혀도 세션은 남는다. 그것이 세션을 쓰는 이유이기도 하다.
- Orca가 워크스페이스를 지우면(`worktree rm`, 정리 규칙) 그 worktree의 세션은 지워진 폴더에서 계속 돈다. Orca는 세션을 모른다.
- 사용자가 남겨 둘 세션(넘겨받은 셸, 쓰는 중인 dev 서버)은 에이전트가 끝내지 않는다. 에이전트는 띄운 것과 남긴 것을 사용자에게 알린다.

### 창 띄우기

- 에이전트는 창을 띄우지 않는다. 세션은 사이드바에 있고, 사용자가 연다. 창을 띄우면 사용자가 보던 것을 가린다.
- `attach NAME`은 창을 띄울 수 있는 환경(Wayland의 `WAYLAND_DISPLAY`, macOS의 로그인 세션)에서만 된다. Orca 앱이 띄운 에이전트는 그 환경을 물려받고, ssh로 띄운 `orca serve`의 에이전트는 물려받지 않는다.
- `run --beside`와 `attach --beside`는 부른 세션 옆에 띄운다. 세션 밖에서는 옆이 없으므로 보이지 않는다.

### 원격: Linux의 `orca serve`

- macOS의 Orca 앱이 Linux 데스크톱의 `orca serve`에 붙으면, 그 워크스페이스와 에이전트는 Linux에서 돈다. 에이전트가 부른 `subline-terminal`은 Linux의 데몬에 간다. 세션은 에이전트와 같은 기계에 산다.
- Linux 데스크톱 앞에서는 subline-terminal의 사이드바에 그 세션이 보인다.
- macOS에서 그 세션을 보는 길은 둘이다. 둘 다 Linux에서 `attach --here`를 돌리고, 기기 사이의 연결은 다른 것이 맡는다.

  | 길 | 명령 |
  | --- | --- |
  | Orca의 원격 터미널 | `orca terminal create --environment LINUX --command "subline-terminal attach --here NAME"` |
  | ssh | `ssh -t LINUX subline-terminal attach --here NAME` |

- subline-terminal이 다른 기기에서 붙는 기능을 두지 않는다는 결정([설계](../design.ko.md#하지-않는-것))은 그대로다. 기기 사이는 Orca나 ssh가 잇는다.
- `orca serve`가 그래픽 세션 밖(ssh, systemd 사용자 서비스)에서 떴으면 그 에이전트는 Linux에 창을 띄우지 못한다. 확인하지 않았다.

### 세션에 넘어가는 Orca의 환경

- 세션은 그것을 만든 연결의 환경으로 뜬다([세션과 데몬](sessions.ko.md#환경과-셸)). Orca 에이전트가 띄운 세션에는 그 에이전트의 Orca 변수가 그대로 들어간다: `ORCA_TERMINAL_HANDLE`, `ORCA_AGENT_SESSION_ID`, `ORCA_AGENT_SESSION_SPAWN_TOKEN`, `ORCA_STRUCTURED_SESSION` 등(확인했다).
- 이 변수는 "이 프로세스가 어느 Orca 에이전트의 것인가"를 말한다. 세션에서 띄운 다른 에이전트나 `orca` 명령이 제가 띄운 쪽의 에이전트라고 여길 수 있다. Orca가 이 변수로 무엇을 하는지는 확인하지 않았다.
- Claude Code가 제 자식에 두는 변수는 같은 이유로 이미 뺀다(`proto::env::RUN_VARS`, [tmux 호환](tmux.ko.md#새-세션에-넘기지-않는-것)). Orca의 것은 빼지 않는다([열린 질문](#orca의-변수를-뺄지)).

## subline-terminal에서 Orca를 보기

- 지금은 아무것도 없다. 사이드바는 세션만 보인다.
- subline-terminal은 특정 프로그램에 의존하지 않는다([원칙](../design.ko.md#원칙) 6). 사이드바가 Orca를 직접 읽는 코드는 두지 않는다.
- 그 원칙 안에서 되는 길은 세션 하나가 Orca를 읽어 제 상태로 알리는 것이다. 코드를 바꾸지 않는다.

  ```sh
  # 세션 "orca"에서 도는 루프. Orca의 상태를 이 세션의 상태와 마지막 줄들로 알린다.
  while :; do
    # orca agent list --json → 사람을 기다리는 에이전트(blocked, waiting)를 센다
    # 있으면: subline-terminal status waiting '2 agents wait'
    #        subline-terminal say $'slt-orca-design: claude waits\nrift-grid: codex waits'
    # 없고 일하는 것이 있으면: status busy, 없으면: status idle
    sleep 5
  done
  ```

  | Orca의 에이전트 상태 | 세션의 상태 |
  | --- | --- |
  | `blocked`, `waiting` 가운데 하나라도 | `waiting` |
  | `working`이 하나라도 | `busy` |
  | `done`만 있다 | `done` |
  | 없다 | `idle` |

- 사이드바의 `orca` 행 하나가 Orca 전체를 요약하고, 배지와 알림은 다른 세션과 같이 온다. 행을 열면 루프의 출력(워크스페이스마다 한 줄)이 보인다.
- 에이전트마다 세션을 하나씩 두어 그 화면을 `orca terminal read --screen`으로 비추는 것도 된다. 그러나 읽기가 흐름이 아니라서 화면이 늦고, 세션이 Orca의 에이전트 수만큼 생긴다. 하지 않는다.

## 하네스와 오케스트레이션이 함께 있을 때

- 한 일에는 오케스트레이터가 하나이고 길이 하나다. Orca의 coordinator가 맡긴 worker는 Orca 메일로, 세션의 오케스트레이터가 띄운 멤버는 `send`와 `wait`로 다룬다. 한 에이전트를 두 길로 다루지 않는다.
- 중첩은 된다.

  | 바깥 | 안 | 되는가 |
  | --- | --- | --- |
  | Orca coordinator | Orca worker | Orca의 것 |
  | Orca worker | 세션들(`run -d`, `wait`, `send`, `capture`) | 된다. 세션 밖의 하네스라서 pane과 메시지의 표시가 없다. 사용자는 사이드바에서 멤버를 본다 |
  | 세션의 오케스트레이터 | 세션의 멤버 | 하네스. pane, 메시지의 표시, 사이드바의 트리 |
  | 세션의 에이전트 | Orca 워크스페이스의 에이전트(`orca worktree create --agent --prompt`) | 넘기기만 된다. Orca 메일은 Orca 터미널과 chat에만 가므로, 세션의 에이전트는 결과를 메일로 받지 못한다. 결과는 PR이나 Orca에서 본다 |

- Orca 터미널에서 `subline-terminal attach --here NAME`으로 세션을 보일 때, Orca의 `terminal send`가 그 터미널에 치면 세션에 간다. 세션은 `subline-terminal`의 명령으로 다룬다: 그래야 메시지의 표시와 `send --enter`의 규칙이 맞다.

## skill

- skill(`skills/subline-terminal/SKILL.md`)은 세션 안의 에이전트를 앞에 두고 쓰여 있다. 세션 밖은 "Is this a session"의 한 항목뿐이다.
- 세션 밖에서 부르는 에이전트를 위해 바꿀 것:
  - description에 세션 밖의 쓰임을 넣는다: 세션 밖에서 사용자가 열어 볼 수 있는 세션에 프로그램을 띄울 때.
  - "Outside a session" 절: 되는 명령과 되지 않는 명령([위의 표](#세션-밖에서-되는-명령)), 사용자가 세션을 보는 곳(사이드바), 창을 띄우지 않는다는 것, 이름 앞에 작업 단위의 이름을 붙이는 것, 남긴 세션을 알리는 것.
  - 틀린 줄: "Outside a session … `peers` prints nothing"은 지금의 동작과 다르다. `peers`는 부른 폴더의 트리로 찾는다.
- skill은 어느 에이전트와 앱의 이름도 적지 않는다([에이전트에게 제공하는 것](agents.ko.md#skill)). Orca의 이름과 Orca 쪽 규칙(워크스페이스의 이름, `orca` 명령)은 skill에 넣지 않는다. 사용자가 Orca의 에이전트에 주는 지시(전역 `CLAUDE.md` 따위)나 Orca 플러그인에 둔다.

## 제안

### subline-terminal 쪽

| 무엇 | 크기 | 우선 | 내용 |
| --- | --- | --- | --- |
| skill의 세션 밖 절 | 작다 | 1 | [skill](#skill)의 것. skill의 테스트가 명령 줄을 맞춘다 |
| Orca의 에이전트 변수를 세션에 넘기지 않기 | 작다 | 1 | `RUN_VARS`에 Orca의 에이전트 식별 변수를 더하거나, 설정으로 받는다([열린 질문](#orca의-변수를-뺄지)) |
| 세션 밖에서 부모 두기: `run -d --parent NAME`, `new -d --parent NAME` | 작다 | 2 | `Act::SetParent`가 있으므로 프로토콜을 바꾸지 않는다. 워크스페이스마다 맨 위 세션 하나를 두고 그 아래에 모으는 데 쓴다 |
| 세션 밖에서 옆에 띄우기: `run --beside --of NAME`, `attach --beside --of NAME` | 작다 | 3 | `Act::ShowBeside { of }`가 있으므로 CLI가 이름을 번호로 바꾸기만 한다. Orca 에이전트가 사용자의 세션 옆에 dev 서버를 띄운다 |
| 트리의 세션 정리: `kill --tree PATH` 또는 `ls --tree PATH` | 작다 | 3 | 워크스페이스를 지울 때 그 worktree의 세션을 끝낸다. 지금은 `ls --json`을 JSON 파서로 걸러야 한다 |
| Orca 요약 세션의 예제: `examples/orca/` | 작다 | 2 | [위의 루프](#subline-terminal에서-orca를-보기)를 bash로. subline-terminal의 코드는 바꾸지 않는다 |

### Orca 쪽

| 무엇 | 길 | 우선 |
| --- | --- | --- |
| Orca 사이드바에 워크스페이스의 세션 보이기 | Orca 플러그인(trusted worker)이 `subline-terminal ls --json`을 읽어 `tree`가 워크스페이스의 경로인 세션을 보이고, 누르면 `orca terminal create --command "subline-terminal attach --here NAME"`으로 연다 | 2 |
| 워크스페이스를 지울 때 그 세션을 끝내기 | 같은 플러그인의 hook, 또는 레포의 archive hook(`orca.yaml`)에서 트리의 세션을 끝낸다. 플러그인이 워크스페이스를 지우는 이벤트를 받는지는 확인하지 않았다 | 3 |

Orca에 없는 것:

- Orca 밖의 프로그램이 Orca 터미널의 흐름에 붙는 길. `terminal read`는 범위를 정해 읽는다.
- Orca 터미널의 PTY를 다른 프로그램이 소유하게 하는 길(subline-terminal을 Orca 터미널의 바탕으로 쓰기). 지금은 Orca 터미널에서 `attach --here`를 돌리는 것이 그 대신이다.
- Orca 메일을 Orca 밖의 에이전트에게 보내는 길.

## 열린 질문

정하면 정한 것을 이 문서와 [미결 질문](../open-questions.ko.md)·[로드맵](../roadmap.ko.md)에 옮긴다.

### Orca의 변수를 뺄지

- **지금**: 세션은 만든 연결의 Orca 변수를 그대로 받는다.
- **선택지**: (가) `RUN_VARS`처럼 Orca의 에이전트 식별 변수(`ORCA_TERMINAL_HANDLE`, `ORCA_AGENT_SESSION_ID`, `ORCA_AGENT_SESSION_SPAWN_TOKEN`, `ORCA_STRUCTURED_SESSION`)를 코드에서 뺀다. (나) 빼는 변수를 설정으로 받는다. (다) 그대로 둔다.
- **추천**: (가). 이유가 `RUN_VARS`와 같고(프로그램이 제 실행에 대해 자식에 두는 변수), Orca의 설정 변수(`ORCA_CLI_COMMAND` 따위)는 남긴다. 그 전에 Orca가 이 변수로 무엇을 하는지 확인한다.

### 워크스페이스의 세션을 사이드바에서 묶을지

- **지금**: 세션 밖에서 띄운 세션은 맨 위에 흩어진다. git worktree 묶기는 [하지 않는 것](../design.ko.md#하지-않는-것)이다.
- **선택지**: (가) 이름 앞에 워크스페이스의 이름을 붙이는 것만. (나) `--parent`를 더하고, 에이전트가 워크스페이스마다 맨 위 세션(그 worktree의 셸)을 두고 그 아래에 띄운다. (다) 사이드바가 `tree`로 묶는다.
- **추천**: (가)로 시작하고, 흩어지는 것이 불편하면 (나). (다)는 하지 않는 것을 바꾸는 결정이다.

### Orca 에이전트가 창을 띄울지

- **지금**: skill에 규칙이 없다. `attach NAME`은 환경이 되면 창을 띄운다.
- **선택지**: (가) 띄우지 않는다: 사이드바에 두고 이름을 알린다. (나) 사용자가 보라고 할 때만 `attach NAME`. (다) `run --beside --of NAME`(제안)으로 사용자가 보는 세션 옆에.
- **추천**: (가)를 규칙으로 하고, 사용자가 말하면 (나).

### 정리를 누가 할지

- **지금**: 띄운 에이전트가 `kill`한다. 워크스페이스를 지워도 세션은 남는다.
- **선택지**: (가) 에이전트의 규칙만. (나) Orca 쪽(플러그인이나 archive hook)이 워크스페이스를 지울 때 그 트리의 세션을 끝낸다. (다) 데몬이 폴더가 사라진 세션을 알린다.
- **추천**: (가)에 더해 (나). 사용자에게 넘긴 셸까지 끝내므로, 남길 세션을 가리는 표시(이름 규칙 따위)를 함께 정한다.

### Orca의 요약을 subline-terminal에 둘지

- **지금**: 없다.
- **선택지**: (가) `examples/orca/`의 루프를 사용자가 세션 하나에 띄운다. (나) 두지 않는다: Orca의 상태는 Orca에서 본다.
- **추천**: (가). 코드가 없고, Orca를 띄우지 않고도 사람을 기다리는 에이전트를 사이드바에서 안다.

### Orca 플러그인을 어디에 둘지

- **지금**: 없다.
- **선택지**: (가) 이 레포의 `examples/`나 `integrations/`에. (나) 따로 된 레포에.
- **추천**: (나). Orca의 플러그인 API를 따라 바뀌고, 이 레포의 테스트(Rust, CI)와 상관없다.
