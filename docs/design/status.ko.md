# 세션의 상태

[← 설계](../design.ko.md) · [English](status.md)

세션이 지금 무엇을 하는지는 두 가지로 안다. 세션 안의 프로그램이 스스로 알린 것(상태와 메모), 알리지 않으면 터미널이 본 것(출력, 벨, 알림)으로 짐작한 것이다. 사이드바가 이것을 보이고([사이드바](sidebar.ko.md)), 다른 프로그램은 `ls --json`과 `peers`로 읽는다.

특정 에이전트에 의존하지 않는다. 알리는 길은 범용 명령(`status`, `say`)과 OSC 7501이고, 에이전트마다의 것은 그 에이전트의 hook을 범용 명령으로 옮기는 변환기뿐이다.

## 알린 상태

- 상태는 `busy`, `idle`, `waiting`, `done`, `error`다(`Activity`).
  - `waiting`은 사용자를 기다리는 것이다(권한, 질문).
  - `done`은 끝났고 사용자가 아직 보지 않은 것, `error`는 오류로 멈췄고 아직 보지 않은 것이다.
- 상태에는 메모가 붙는다.
- 알리는 길은 `status` 명령과 OSC 7501 둘이고, 같은 자리에 쓴다. 나중에 온 것이 이긴다. 다만 idle은 done과 error를 덮지 않고([done과 error](#done과-error)), `status` 명령의 메모는 OSC 7501의 메모보다 [오래 남는다](#명령의-메모).
- 알린 상태는 [알린 프로그램이 앞에서 물러나면](#알린-상태가-지워질-때) 지워진다.
- 알린 상태와 메모(적어 둔 프로세스 그룹과 함께), 알린 길과 상태가 지금 것이 된 시각, [일하는 폴더](#일하는-폴더), hook이 마지막으로 알린 시각, [에이전트 대화](#에이전트-대화), 벨·알림의 시각(짐작에 쓰는 것)은 핫 리스타트에 넘긴다. 진행률은 넘기지 않는다([세션과 데몬](sessions.ko.md)).

### status 명령

- `subline-terminal status busy|idle|waiting|done|error [NOTE | --edited FILE] [--dir PATH] [--transcript PATH] [--resume CMD]`은 이 명령이 도는 세션의 상태를 알린다. 옵션은 메모의 앞이든 뒤든 놓을 수 있다.
- 메모를 주지 않으면 있던 메모가 남는다.
- `--edited FILE`은 메모를 고친 파일의 목록으로 둔다(`edited 파일, 파일, 파일`, 최근 셋이고 새 것이 앞). 있던 메모가 이 꼴이 아니면 버린다. 파일이 명령을 부른 폴더의 git 작업 트리 안에 있으면 그 안의 경로로 적는다. 경로는 그 플랫폼이 쓰는 대로 적는다(Windows에서는 `src\db.rs`).
- `--dir PATH`는 [일하는 폴더](#일하는-폴더)를, `--transcript PATH`와 `--resume CMD`는 [에이전트 대화](#에이전트-대화)를 함께 알린다. 경로는 명령을 부른 폴더에서 절대 경로로 바꾼다.
- `status clear`는 알린 상태와 일하는 폴더를 지운다.
- 세션은 환경의 `SUBLINE_TERMINAL_ID`(세션의 번호)로 안다. 없으면 `SUBLINE_TERMINAL_SESSION`의 이름으로 찾는다.
- 세션 밖에서 부르거나 그 세션의 프로그램이 끝났으면 오류를 찍고 1로 끝난다.
- `subline-terminal status --of NAME...`은 다른 세션의 상태를 읽는다. 셸 스크립트가 JSON 파서 없이 읽을 수 있는 꼴이다.
  - 이름마다 한 행을 찍는다. 행은 이름, 상태, 메모를 탭으로 나눈 것이다(파이프로 받은 `ls`의 행과 같은 방식).
  - 상태는 `wait`가 세는 것이다: 알린 상태, 없으면 짐작한 상태, 프로그램이 끝났으면 `ended`.
  - 메모가 없으면 셋째 칸은 비어 있다. 메모 안의 탭과 줄바꿈은 공백으로 찍는다.
  - 세션 밖에서도 부를 수 있다. 그런 이름의 세션이 없으면 오류를 찍고 1로 끝난다.

### 명령의 메모

`status` 명령으로 알린 메모는 프로그램의 OSC 7501 보고가 덮지 않고, 프로그램이 다음 일을 시작할 때까지 남는다. 에이전트가 남긴 한 줄(`status done '세 파일을 고침'`)을, 같은 에이전트가 스스로 하는 보고가 곧바로 지우지 않게 한다.

- 다음 일은 메모를 알린 뒤 프로그램이 idle·done·error를 보고했다가 다시 busy를 보고하는 것이다. 메모를 알린 턴이 끝나기까지의 busy는 같은 일이다.
- 상태는 보고대로 바뀐다. 메모만 남는다.
- waiting 보고에 메모가 있으면 기다리는 동안 그것을 보인다. 사용자가 답할 것이기 때문이다.
- 보고에 있던 메모를 `status` 명령이 그대로 다시 쓰면(메모를 주지 않은 `status busy`) 명령의 메모로 세지 않는다.
- 빈 메모(`status busy ''`)를 알리면 다시 보고의 메모를 보인다. 상태를 지울 때도 같다.
- 핫 리스타트 뒤에는 보이던 메모가 남지만, 다음 보고가 덮는다.

### 알린 상태가 지워질 때

- 데몬은 상태를 받을 때 그 세션 PTY의 foreground 프로세스 그룹을 함께 적어 둔다. 누가 보냈는지는 보지 않는다: `status` 명령이든 OSC 7501이든 받은 때 앞에 있는 그룹을 적는다.
- 데몬은 세션에 출력이 올 때와 상태·진행률·마지막 줄들을 받을 때 앞의 그룹을 다시 본다. 그룹이 적어 둔 것과 달라졌으면 알린 상태를 지운다.
  - 프롬프트에서 친 `subline-terminal status …`는 그 명령 자신이 앞의 그룹이다. 명령이 끝나고 셸이 프롬프트를 다시 찍을 때 지워진다.
  - 프로그램이 도는 동안 알린 것(그 프로그램의 OSC 7501, 그 프로그램이 부른 hook의 `status`)은 그 프로그램의 그룹으로 적힌다. 프로그램이 앞에 있는 동안 남고, 프로그램이 끝나거나 멈춰서 셸이나 다른 프로그램이 앞에 오면 지워진다.
  - 그룹을 출력이 올 때 보므로, 앞이 바뀐 뒤 아무것도 찍히지 않는 동안은 남아 있다.
- 세션의 프로그램이 끝날 때와 세션의 프로그램을 바꿀 때([프로그램 바꾸기](beside.ko.md#프로그램-바꾸기))도 지운다.
- 핫 리스타트 뒤에는 넘겨받은 그룹과 견준다: 같은 그룹이 앞에 있으면 남는다.
- Windows에는 물어볼 foreground 그룹이 없어 앞이 바뀐 것으로는 지우지 않는다. `clear`, 프로그램이 끝날 때, 프로그램을 바꿀 때만 지운다.

### done과 error

- done과 error는 그 세션을 다시 쓸 때 idle이 된다: 붙은 창에서 입력하거나, 그 세션을 보이는 창이 포커스를 받거나, 창이 그 세션에 붙을 때다. `send`로 보낸 글은 쓴 것이 아니다.
- 창이 보이고만 있는 것은 쓴 것이 아니다.
- idle 보고는 done과 error를 덮지 않는다. 같은 자리에 쓰는 프로그램의 보고와 `status` 명령(hook)이 차례 없이 오므로, 턴이 끝날 때의 idle이 done을 지우지 않게 한다.

### 일하는 폴더

에이전트는 세션의 폴더를 떠나 다른 worktree에서 일하기도 한다(Claude Code는 worktree에 들어가도 제 프로세스의 폴더를 그대로 둔다). 그래서 세션의 폴더만으로는 그 세션이 어느 트리에서 일하는지 알 수 없다.

- 프로그램은 상태와 함께 일하는 폴더를 알린다(`status STATE --dir PATH`, [Claude Code hook](#claude-code-hook)은 hook 입력의 `cwd`).
- 세션은 자기 폴더(`cwd`, 셸이 OSC 7로 알린 폴더나 프로그램의 폴더)와 알린 폴더(`dir`)를 따로 둔다. `self`와 `ls --json`은 둘 다 보인다.
- 알린 폴더는 알린 상태와 같은 규칙으로 지워진다([알린 상태가 지워질 때](#알린-상태가-지워질-때)). `status clear`도 지운다. 폴더 없이 상태만 알리면 있던 폴더가 남는다.
- 알린 폴더가 있으면 `ls --json`의 `tree`·`repo`·`branch`, `peers`, 사이드바의 폴더는 그것을 쓴다.
- `kill --tree PATH`는 두 폴더 가운데 하나라도 그 작업 트리 안이면 세션을 끝낸다. worktree를 치울 때 그리로 옮겨 간 세션도 함께 끝난다.

### 에이전트 대화

세션은 오래 살고, 그 안의 에이전트 대화는 자주 바뀐다(새 대화, `/clear`, 갈래). 다른 곳에서 이어 가거나 끝난 세션을 다시 열려면 그 세션이 돌린 마지막 대화와 그것을 다시 여는 명령이 필요하다.

- 프로그램은 상태와 함께 대화를 알린다: `--transcript PATH`(대화가 적히는 파일)와 `--resume CMD`(대화를 다시 여는 명령), 하나나 둘 다. 특정 에이전트에 매이지 않는다.
- 세션은 서로 다른 대화를 최근 5개까지 둔다. 대화마다 알린 때의 폴더(알린 폴더, 없으면 세션의 폴더)와 시각을 함께 둔다. 같은 대화를 다시 알리면 맨 앞으로 오고 폴더와 시각이 바뀐다.
- `self`와 `ls --json`의 `agents`가 새 것부터 보인다: `[{ transcript, resume, cwd, at_ms }]`.
- 세션의 것이라 프로그램을 바꿔도([프로그램 바꾸기](beside.ko.md#프로그램-바꾸기)), 핫 리스타트를 해도 남는다. 재부팅 뒤 되살리지는 않는다([재부팅](sessions.ko.md#재부팅)).

## 짐작한 상태

프로그램이 알리지 않으면 터미널이 본 것으로 짐작한다. 순서는 다음과 같다.

1. 셸이 앞이면 idle.
2. 벨·알림이 마지막 출력보다 늦거나 그 1.5초 전 안이면 waiting. 프로그램은 질문을 그린 뒤 벨을 울린다.
3. 3초 안에 출력했으면 busy.
4. 그 밖은 idle.

- 짐작은 읽는 쪽(창과 CLI)이 목록의 시각들로 한다.
- 끝난 세션에는 알린 상태도 짐작한 상태도 없다.
- 프로그램으로 띄운 세션(`run`)에는 앞에 있을 셸이 없다. 그 프로그램이 도는 동안 앞에 있는 프로그램이므로([프로그램이 기대하는 것](programs.ko.md#폴더와-앞의-프로그램)) 첫 규칙에 해당하지 않고, 나머지 규칙으로 짐작한다.
- Windows는 셸로 띄운 세션의 앞의 프로그램을 알지 못하므로([프로그램이 기대하는 것](programs.ko.md)) 그 세션의 짐작은 늘 idle이다. 프로그램으로 띄운 세션은 다른 플랫폼과 같이 짐작한다.

## 자식 세션이 있는 목록

리드가 답을 마친 뒤에도 멤버가 일하거나 질문할 수 있다. 목록은 세션을 접거나 필터링하기 전에 실행 중인 자식부터 부모까지 표시 상태를 계산한다. 세션이 직접 알린 상태와 `status`·`wait`의 판정은 그대로 둔다.

- 우선순위는 waiting, error, working, monitoring 순이다. 우선순위가 같으면 자신의 상태를 쓰고, 자식끼리는 세션 번호가 작은 쪽을 쓴다. 자식의 done·idle은 부모에 표시하지 않는다.
- 직접 알린 상태가 우선이다. 보고가 없으면 앞에서 실행 중인 프로그램의 벨·알림으로 waiting을 짐작한다. 부모가 있고 창에 붙지 않은 세션에서 에이전트 이외의 명령이 실행 중이면 monitoring으로 본다. 셸 프롬프트나 출력이 끊긴 것만으로는 monitoring이나 done이 되지 않는다.
- 창은 다음 목록이 올 때까지 유지할 수 있는 표시만 쓴다. `ls --json`과 `ls --watch`는 목록을 출력하는 시점에 알려진 에이전트의 최근 3초 출력도 반영한다. `display_state`는 표시 상태, `display_source`는 그 상태를 낸 세션 번호, `display_inferred`는 짐작한 상태인지다. `activity`와 `status`는 각 세션의 값이다.

## OSC 7501

- 프로그램이 `OSC 7501 ; state=…:msg=…:progress=… ST`로 제 상태를 알리면 데몬이 세션의 알린 상태로 넣는다.
- 질의 `OSC 7501 ; ? ST`에는 같은 글로 답한다. 터미널이 이 보고를 읽는다는 뜻이고, 프로그램은 답을 받은 뒤에 보내기 시작한다.

  | 7501의 `state` | 세션의 상태 |
  | --- | --- |
  | `working` | busy |
  | `blocked` | waiting. `kind`(`permission`·`question`·`auth`)는 메모가 비었을 때 메모로 쓴다 |
  | `done` | done |
  | `error` | error |
  | `idle` | idle |
  | `clear` | 알린 상태를 지운다 |

- `msg`는 메모다(base64를 푼다. 끝의 `=`는 없어도 된다).
- 보고는 메모를 통째로 바꾼다. `msg`가 없으면 비운다. [`status` 명령의 메모](#명령의-메모)가 남아 있는 동안은 그것을 보인다.
- `progress`는 세션의 진행률이다(OSC 9;4와 같은 자리, [프로그램이 기대하는 것](programs.ko.md)). `working`·`blocked` 보고의 0~100만 읽는다. `progress`가 없는 보고는 있던 진행률을 그대로 둔다.
- 같은 키가 여러 번 오면 마지막 것을 읽는다.
- `app`과 `title`은 읽지 않는다.
- `id`가 있는 보고는 프로그램의 하위 작업이라 버린다: 세션의 상태는 하나다.
- 다음 보고는 버린다.
  - 전체가 4096바이트를 넘는다.
  - 푼 메모가 2048바이트를 넘는다.
  - `state`가 없거나 위 표에 없는 값이다.
  - `msg`가 base64가 아니거나, 푼 것이 UTF-8이 아니거나 제어 문자가 들었다.
- 메모에서 글의 읽는 방향을 바꾸거나 폭이 없는 문자는 뺀다.

## 마지막 줄들을 알리기

사이드바는 세션마다 마지막 줄들을 보인다([사이드바](sidebar.ko.md)). 화면이 제 입력창으로 끝나는 프로그램(에이전트)은 화면의 끝이 쓸모가 없으므로 마지막 줄들을 직접 알린다.

- `subline-terminal say TEXT`가 알린다(`Act::Say`, 세션의 번호로 보낸다). 글의 빈 줄을 뺀 마지막 4줄까지다.
- 빈 것을 알리면 다시 화면에 맡긴다.
- 알린 상태와 같은 규칙으로 지워진다([알린 상태가 지워질 때](#알린-상태가-지워질-때)): 알린 때 앞에 있던 프로세스 그룹이 앞에서 물러나면 지워지고, 세션의 프로그램을 바꿀 때도 지워진다. 세션의 프로그램이 끝나는 것만으로는 지워지지 않는다.
- 핫 리스타트에 넘긴다.
- 알린 시각을 둔다(`ls --json`과 `self`의 `said_ms`, 화면에서 온 줄이면 `null`). 알린 상태가 그 뒤에 다른 상태로 바뀌었으면 그 줄들은 지난 일의 것이다. 사이드바는 그 줄들을 흐리게 그린다. 저절로 지우지는 않는다.
- 메모와는 따로다: `peers`가 찍는 글에는 메모가 들고 마지막 줄들은 들지 않는다. JSON(`ls --json`, `peers --json`)에는 둘 다 든다(`status.note`, `tail`).

## 다른 세션을 읽기

- 다른 프로그램은 `ls --json`과 `peers`로 세션들을 읽는다.
- `ls --reports NAME`은 호출 관계로 작업을 나눠 볼 때 쓴다. CLI는 접힌 상태와 관계없이 지정한 세션(`parent`는 `null`)과 그 아래 세션만 출력한다. 세션의 ID와 이름, 상태와 활동, `status`와 `say`만 포함한다. `say`가 없으면 `tail`은 빈 배열이다. 화면 내용이나 대화 경로가 필요 없기 때문이다. 이는 출력 필터이지 접근 권한을 제한하지 않는다.
- `peers`는 같은 git 작업 트리에서 일하는 다른 세션과, 같은 레포의 다른 작업 트리에서 일하는 세션을 알린다.
- 일하는 세션은 상태를 알렸거나 스스로 일하는 프로그램(`claude`, `codex`, `gemini`, `aider`, `opencode`)이 앞에 있는 세션이다.
- git 작업 트리(tree), 레포의 git 폴더(repo), 브랜치는 CLI가 세션의 폴더(프로그램이 [일하는 폴더](#일하는-폴더)를 알렸으면 그 폴더)에서 위로 올라가며 찾는다. 데몬은 git을 모른다.
- 끝난 세션과 이 명령이 도는 세션은 뺀다. 명령을 부른 폴더가 git 작업 트리 안이 아니면 아무것도 찍지 않는다.
- `peers --changed`는 쉬지 않는(idle이 아닌) 세션만, 지난번에 알린 것과 달라졌을 때만 알린다. 견주는 것은 세션의 번호, 상태, 메모다. 지난번에 알린 것은 소켓 폴더의 `told-ID`에 둔다(`peers`를 부를 때마다 쓴다).
- `peers --json`은 `tree`, `same_tree`, `other_trees`를 JSON으로 찍는다. 세션 하나의 꼴은 `ls --json`과 같다.

## 상태를 기다리는 명령

```
subline-terminal wait NAME... [--all] [--for STATE[,STATE…]] [--next | --since MARK] [--timeout 20m] [--exit-code]
```

- STATE는 `busy`, `idle`, `waiting`, `done`, `error`, `ended`다. `--for any`는 그 모두다.
- `--for`가 없으면 busy가 아닌 모든 상태다. 맡긴 일이 어떻게 멈추든 끝나야 하는 기다림이 가장 흔하고, 상태 하나를 빠뜨리면 끝없이 기다리기 때문이다.
- 이름을 준 세션 가운데 하나가 그 상태가 되면 그 세션의 행을 찍고 0으로 끝난다. 행은 `status --of`가 찍는 것과 같다(이름, 상태, 메모).
- 끝난 세션의 행은 메모 자리에 프로그램의 종료 코드를 적는다(`worker<TAB>ended<TAB>3`). 코드가 없으면(죽였거나 바뀌었으면) 비어 있다. 실패한 테스트가 통과한 것으로 읽히지 않게 하기 위해서다.
- `--exit-code`를 주면 행에 든 세션 가운데 처음 끝난 것의 종료 코드로 끝난다. 코드가 없으면 1, 끝난 세션이 없으면 0이다.
- 이름이 하나여도 같은 행을 찍는다. 끝난 세션을 빼 가며 도는 루프가 마지막 하나에서 다른 꼴을 받지 않는다.
- 그때 그런 상태인 세션이 여럿이면 이름을 준 순서대로 저마다 한 행을 찍는다. done인 세션이 waiting인 세션을 가리지 않는다.
- 시간이 다 되면 124(`timeout`의 관례), 데몬이 없거나 이름을 준 세션 가운데 없는 것이 있으면 1로 끝난다.
- 기다리던 세션이 목록에서 사라지면 `ended`로 센다.
- 세션의 프로그램이 다른 것으로 바뀌면(tmux 호환의 `respawn-pane`, `Act::Respawn`) 그 세션도 `ended`로 센다. `wait`는 처음 본 프로그램을 그 프로세스(`SessionInfo::pid`)로 기억하고, 새 프로그램이 알리는 상태로는 끝나지 않는다. 세션은 번호를 그대로 지니므로 번호만으로는 바뀐 것을 모른다.
- 처음 찾은 세션을 id로 따라간다. 기다리는 동안 이름이 바뀌어도 계속 기다리고, 행에는 바뀐 이름을 찍는다.
- `--timeout`은 `20m`, `90s`, `2h`, `500ms`, 큰 단위부터 이어 적은 시간(`9m30s`), 또는 초를 숫자만으로 받는다. 주지 않으면 끝없이 기다린다.
- 데몬의 목록 구독을 쓴다. 세션에 붙지 않는다. 연결이 끊기면 다시 잇는다(핫 리스타트를 지난다).
- 짐작한 상태도 센다. 시각으로 바뀌는 짐작은 명령이 1초마다 다시 본다.
- `wait`는 [짐작](#짐작한-상태)의 첫 규칙(셸이 앞에 있으면 idle)을 쓰지 않는다. 무엇이 앞에 있든 나머지 규칙으로 짐작한다: 3초 안에 출력이 있었으면 busy, 없었으면 idle이다.
  - 데몬은 앞의 프로그램을 출력이 올 때 본다. 셸에 친 명령은 셸이 그 글을 다시 출력한(echo) 뒤에 뜨므로, 그때 본 앞은 아직 셸이다. 첫 규칙대로면 `send` 뒤의 `wait --since`가 명령이 뜨기 전에 idle로 끝난다.
  - 막 띄운 셸은 프롬프트를 출력하기 전에도 앞에 있다. 첫 규칙대로면 글을 받을 준비가 되기 전에 idle이다.
  - 그래서 셸이 앞에 있는 세션은 `status --of`와 `ls --json`이 idle이라고 해도 `wait --for idle`이 출력이 3초 동안 없을 때까지 기다릴 수 있다.
  - 프로그램으로 띄운 세션은 첫 규칙에 해당하지 않으므로 `wait`, `status --of`, `ls --json`, 사이드바의 짐작이 같다.

### 모두를 기다리기

`--all`은 이름을 준 세션이 모두 끝나기를 기다린다. 모두의 결과가 있어야 다음 일을 할 수 있을 때 쓴다.

- 모두 동시에 `done`이나 `idle`(`--for`가 있으면 그 상태들)이면 끝난다.
- 하나라도 `waiting`, `error`, `ended`가 되면 나머지를 기다리지 않고 끝난다. 손을 써야 하는 세션을 나머지가 끝날 때까지 두지 않으려는 것이다. 그 상태를 `--for`에 적었으면 그 세션도 다른 세션처럼 기다린다: `--all --for ended`는 모두 끝나야 끝난다.
- 두 경우 모두 0으로 끝난다. 이름을 준 세션마다 지금의 상태로 한 행을 찍는다. 시간이 다 되어 124로 끝날 때도 찍는다.
- `--since`와 `--next`는 세션마다 따진다. 그 시점보다 앞선 `waiting`과 `error`는 기다림을 끝내지 않고, `ended`는 언제나 끝낸다.

### 어느 시점 뒤의 상태만 세기

- `--since MARK`는 MARK 뒤에 이른 상태만 센다. MARK는 `send --mark`가 찍은 것으로, 글을 치기 직전의 시각이다(Unix epoch부터의 밀리초).

  | 상태 | 세는 때 |
  | --- | --- |
  | 알린 상태 | 알린 시각이 MARK 이후일 때 |
  | 짐작한 상태 | MARK 이후에 출력이나 벨·알림이 있었을 때 |
  | `ended` | 늘 |

- `send` 뒤에 부른 `wait`는 이것 없이는 일을 받기 전부터 있던 상태(쉬던 idle, 지난 일의 done)에 곧바로 끝날 수 있다.
- 상태가 바뀌는 것을 지켜보는 방식으로는 이를 막지 못한다. 일을 빨리 끝낸 세션은 `wait`가 처음 보기 전에 busy를 지나 다시 done에 있다. 시각으로 견주면 `wait`를 언제 부르든 결과가 같고, 시간이 다 되어 다시 불러도 같다.
- MARK는 데몬이 아니라 명령이 가지고 다닌다. 데몬은 `send`를 기억하지 않고, `wait`는 목록을 읽기만 한다.
- MARK를 받을 때 그 세션은 쉬고 있어야 한다. 일하는 중인 세션에 치면 하던 일의 done이 MARK 뒤에 온다.
- 여러 세션에 차례로 보낼 때는 모두 쉬는 것을 확인한 뒤에 보내고, 첫 `send`의 MARK 하나를 쓴다.
- 짐작한 상태는 프로그램이 받은 글을 다시 출력해야(echo) 센다. 아무것도 출력하지 않는 프로그램은 세지 않는다. 짐작한 idle은 그 뒤 3초 동안 출력이 없을 때다.
- `--next`는 `wait`를 부른 시각을 MARK로 삼는다. 다른 쪽이 일을 주는 세션의 다음 done을 기다릴 때 쓴다.

## 상태가 왜 그런지

`subline-terminal status --of NAME... --why [--since MARK]`는 각 세션의 행 아래에 그 상태가 어떻게 정해졌는지 찍는다. `wait`가 끝나지 않는 까닭을 에이전트가 스스로 찾는 데 쓴다.

- 알린 상태면 알린 길(`status` 명령, OSC 7501, hook), 알린 때, 상태가 지금 것이 된 때(다시 알려도 상태가 같으면 그대로다), 묶인 프로세스 그룹을 찍는다.
- 짐작한 상태면 쓰인 [규칙](#짐작한-상태)을 찍는다.
- `wait`는 셸이 앞에 있어도 출력으로 짐작한다([상태를 기다리는 명령](#상태를-기다리는-명령)). 그래서 규칙이 다르면 `wait`가 보는 상태와 규칙을 한 행 더 찍는다.
- `--since MARK`를 주면 그 상태가 `wait --since MARK`에서 MARK 뒤의 것으로 세어지는지 찍는다.
- hook이 있는 에이전트(`claude`, `codex`, `gemini`, `opencode`)가 앞에 있는데 알린 상태가 없고 hook이 한 번도 알리지 않았으면, 그 에이전트의 `hook NAME --check`를 해 보라고 찍는다.
- 알린 길, 그룹, 상태가 지금 것이 된 시각은 데몬이 세션의 목록에 함께 보낸다(`SessionInfo::told`). 상태가 바뀐 시각은 [마지막 줄들](#마지막-줄들을-알리기)을 흐리게 그릴지 정하는 데에도 쓴다.

## 보낸 글을 프로그램이 받았는지

`send`가 0으로 끝난 것은 글을 쳤다는 뜻이고, 프로그램이 받았다는 뜻은 아니다. `wait NAME --taken --since MARK [--timeout 1m]`은 프로그램이 MARK 뒤에 프롬프트를 받을 때까지 기다린다.

- 근거는 에이전트의 hook이다. 프롬프트를 받았다는 이벤트(Claude Code와 Codex의 UserPromptSubmit, Gemini CLI의 BeforeAgent, OpenCode의 `session.inbox.enqueued`)와, 대화를 새로 시작했다는 이벤트(SessionStart의 `clear`)가 온 시각을 세션에 둔다. `ls --json`의 `taken_ms`다.
- 받았으면 `NAME<탭>taken<탭>`을 찍고 0으로, 시간이 지나면 124로 끝난다. 그 전에 세션이 끝나면 1이다.
- **앞에 있는 프로그램에 대해 hook이 알린 적이 없으면 `cannot be confirmed`라고 적고 1로 끝난다.** 상태나 출력으로 짐작하지 않는다. `taken_ms`는 이때 `null`이고, hook이 알렸지만 아직 받은 것이 없으면 0이다. 다른 프로그램이 앞에 오면 다시 `null`이 된다.
- hook이 첫 프롬프트에서야 처음 알리는 에이전트가 있어서, 알린 적이 없다고 끝내기 전에 5초(`--timeout`이 더 짧으면 그만큼) 기다린다.
- 받은 것이 보낸 그 글인지는 알 수 없다. 그 사이에 사용자가 친 프롬프트도 받은 것으로 센다.
- **슬래시 명령은 대개 확인되지 않는다.** Claude Code 2.1.355에서 직접 돌려 본 것:

  | 명령 | UserPromptSubmit |
  | --- | --- |
  | 사용자가 만든 명령(`/hello`), `/goal TEXT` | 온다 |
  | `/clear` | 오지 않는다. SessionStart(`clear`)로 확인된다 |
  | `/compact`, `/cost`, `/goal clear` | 오지 않는다. 압축은 저절로도 일어나므로 그 이벤트를 근거로 쓰지 않는다 |

  Codex 0.179.0은 `/init`에 오고 `/compact`, `/new`에 오지 않는다. Gemini CLI 0.47.0은 `/stats`, `/clear`, `/compress`에 오지 않는다(`/clear`는 SessionStart로 확인된다). 그래서 `send --enter --mark`는 `/`로 시작하는 글을 보낼 때 이것을 stderr에 알린다.
- 바쁜 Claude Code에 보낸 글은 대기열에 들어갈 때 받은 것으로 센다. 그 뒤의 `wait --since MARK`는 하던 턴의 done에 먼저 끝날 수 있다. `send`가 `typed-busy`를 알렸으면 받은 done이 보낸 일의 것인지 확인한다.

## Claude Code hook

`subline-terminal hook claude`는 Claude Code의 hook 이벤트를 표준 입력으로 받아 `status`, `say`, `peers`가 하는 일로 옮긴다. 설정하는 방법은 [사용 안내](../guide.ko.md)에 있다.

- 상태:

  | 이벤트 | 상태 |
  | --- | --- |
  | SessionStart | idle, 메모를 비운다 |
  | UserPromptSubmit | busy, 메모를 비운다 |
  | PostToolUse | busy. Edit·MultiEdit·Write·NotebookEdit가 받은 파일은 메모에 둔다(최근 셋) |
  | PreToolUse(AskUserQuestion·ExitPlanMode) | waiting |
  | PermissionRequest | waiting. 도구와 하려는 일, 또는 질문을 마지막 줄로 보인다 |
  | Notification(`permission_prompt`, `elicitation_dialog`, `elicitation_url_dialog`, `worker_permission_prompt`, 종류 없음) | waiting |
  | Notification(`idle_prompt`) | idle |
  | 그 밖의 Notification | 바꾸지 않는다 |
  | PostToolUseFailure | busy. 사용자가 멈춘 것이면 idle |
  | Stop | done. hook이나 명령, OSC 7501로 이미 error를 알렸으면 뒤늦게 온 Stop은 그 상태를 바꾸지 않는다 |
  | StopFailure | error |
  | SessionEnd | 알린 상태를 지운다 |

- 마지막 줄들:
  - 프롬프트를 보내면 프롬프트의 마지막 줄들에 `› `를 붙인 것.
  - 턴이 끝나면 마지막 답변(`last_assistant_message`)의 끝.
  - 권한·질문을 기다리면 그 알림 글.
  - 세션이 시작하거나 끝나면 지운다.
- SessionStart에서는 `peers`를, UserPromptSubmit에서는 `peers --changed`를 찍는다.
- 상태를 바꾸는 이벤트는 hook 입력의 `cwd`를 [일하는 폴더](#일하는-폴더)로, `transcript_path`와 `claude --resume <session_id>`를 [에이전트 대화](#에이전트-대화)로 함께 알린다.
- hook이 상태를 알린 마지막 시각을 세션에 둔다(`self`와 `ls --json`의 `hook_ms`, 알린 적이 없으면 `null`). 에이전트는 이것이 `null`이면 hook이 없다고 보고 상태를 직접 알린다.
- `hook claude --check`는 Claude Code의 사용자 설정(`$CLAUDE_CONFIG_DIR/settings.json`, 없으면 `~/.claude/settings.json`)을 읽고, [사용 안내](../guide.ko.md)의 이벤트 가운데 `subline-terminal hook claude`를 부르지 않는 것을 찍는다. 모두 부르면 0, 아니면 1로 끝난다. PermissionRequest는 [요청을 맡길](permissions.ko.md) 때만 꼭 있어야 하므로 설정 `agents.hold_permissions`가 켜져 있을 때만 본다. 프로젝트의 설정 파일은 읽지 않는다.
- 세션의 터미널에 있는 Claude Code만 알린다(환경의 `CLAUDE_CODE_ENTRYPOINT`가 없거나 `cli`). 그 안에서 돈 `claude -p`나 편집기가 띄운 Claude Code는 알리지 않는다.
- hook이 알린 상태와 마지막 줄들도 [앞의 프로세스 그룹](#알린-상태가-지워질-때)과 함께 적힌다. Claude Code가 끝나 셸이 앞에 오면 SessionEnd가 오지 않았어도 지워진다.
- 세션 밖이거나 데몬이 없으면 아무것도 하지 않는다. 실패하지 않는다(실패하면 에이전트가 멈춘다).

## Codex, Gemini CLI, OpenCode의 hook

`subline-terminal hook codex|gemini|opencode`는 [Claude Code hook](#claude-code-hook)과 같은 일을 각 에이전트의 이벤트로 한다. 이벤트 이름과 입력은 다음 버전에서 읽었고, 실제 프로그램을 네트워크 없이 돌려 확인했다.

| 에이전트 | 읽은 것 | 돌려 본 버전 |
| --- | --- | --- |
| Codex | 소스 `codex-rs/hooks`, 0.179.0 | 0.179.0 |
| Gemini CLI | `docs/hooks/reference.md`와 소스, 0.74.1 | 0.47.0 |
| OpenCode | `@opencode/plugin` 2.6.6의 타입 | 2.5.1 |

| 상태 | Codex | Gemini CLI | OpenCode |
| --- | --- | --- | --- |
| idle, 메모를 비운다 | SessionStart | SessionStart | 창이 시작할 때 |
| busy, 메모를 비우고 프롬프트를 보인다 | UserPromptSubmit | BeforeAgent | `session.inbox.enqueued` |
| waiting, 무엇을 묻는지 보인다 | PermissionRequest | Notification(`ToolPermission`) | `permission.asked`, `form.created` |
| busy, 쓴 파일을 메모에 둔다 | PostToolUse(`apply_patch`의 파일) | AfterTool(`write_file`, `replace`) | `session.tool.success`(`edit`, `write`, `patch`) |
| busy | | | `session.execution.started`, 권한과 질문에 답했을 때 |
| done, 마지막 답변을 보인다 | Stop | AfterAgent | `session.execution.succeeded` |
| idle | Interrupt | | `session.execution.interrupted` |
| error | | | `session.execution.failed` |
| 알린 상태를 지운다 | SessionEnd | SessionEnd | 창이 끝날 때 |

- 대화를 다시 여는 명령은 `codex resume ID`, `gemini --resume ID`, `opencode --session ID`다.
- 다른 에이전트의 도구가 실행한 에이전트는 세션의 상태를 알리지 않는다. 에이전트들은 도구가 실행하는 명령의 환경에 표시를 둔다(`CLAUDECODE`, `CODEX_THREAD_ID`, `GEMINI_CLI`, `OPENCODE_TERMINAL`). 새 세션은 이 변수를 물려받지 않으므로, 에이전트가 세션을 만들어 띄운 에이전트는 알린다.
- **Codex**는 여러 창이 백그라운드 서버 하나를 함께 쓴다. hook은 그 서버가 실행하므로, 환경의 세션 번호는 서버를 처음 띄운 창의 것이고 이벤트가 난 창의 것이 아니다. 그래서 서버가 실행한 hook(부모 프로세스의 명령이 `codex app-server`)은 아무것도 알리지 않는다. `config.toml`에 `[features] daemon_auto_start = false`를 두면 창마다 제 서버를 써서 알린다. Windows에서는 부모의 명령을 읽지 않으므로 이 설정이 꼭 필요하다.
- Codex의 압축(SessionStart, `source`가 `compact`)은 일하는 도중에 오므로 상태를 바꾸지 않고 `peers`만 다시 찍는다. 서브에이전트의 이벤트는 권한 요청만 알린다.
- **Gemini CLI**는 hook의 출력을 JSON으로만 받으므로 `peers`를 `additionalContext`에 넣어 찍는다. 권한 창을 Esc로 닫으면 아무 이벤트도 오지 않아, 다음 프롬프트까지 `waiting`으로 남는다. API 오류로 끝난 턴도 따로 알려 오지 않는다.
- **OpenCode**에는 명령 hook이 없고 플러그인이 있다. 서버의 플러그인은 여러 창이 함께 쓰는 서버에서 돌아 어느 세션의 일인지 모르므로, 창에서 도는 플러그인(`./tui`)을 쓴다. 창이 보이는 대화와 그 서브에이전트의 이벤트만 알린다. OpenCode 1에는 이 플러그인이 없어 상태를 알리지 않는다. 플러그인의 출력은 맥락에 들어가지 않으므로 `peers`를 찍지 않는다.
- Codex와 OpenCode는 상태를 OSC 7501로도 직접 알린다. hook은 대화, 프롬프트와 답변, 고친 파일을 더한다.
- `hook NAME --config`는 설정에 더할 것을 표준 출력에, 둘 곳과 되돌리는 법을 표준 오류에 찍는다. `hook NAME --check`는 그것이 있는지 찍고 0이나 1로 끝난다. 둘 다 파일을 고치지 않는다. 에이전트의 설정은 사용자의 것이고 다른 hook이 함께 있기 때문이다.
