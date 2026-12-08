# 세션의 상태

[← 설계](../design.ko.md) · [English](status.md)

세션이 지금 무엇을 하는지는 두 가지로 안다. 세션 안의 프로그램이 스스로 알린 것(상태와 메모), 알리지 않으면 터미널이 본 것(출력, 벨, 알림)으로 짐작한 것이다. 사이드바가 이것을 보이고([사이드바](sidebar.ko.md)), 다른 프로그램은 `ls --json`과 `peers`로 읽는다.

특정 에이전트에 의존하지 않는다. 알리는 길은 범용 명령(`status`, `say`)과 OSC 7501이고, 에이전트마다의 것은 그 에이전트의 hook을 범용 명령으로 옮기는 변환기뿐이다.

## 알린 상태

- 상태는 `busy`, `idle`, `waiting`, `done`, `error`다(`Activity`).
  - `waiting`은 사용자를 기다리는 것이다(권한, 질문).
  - `done`은 끝났고 사용자가 아직 보지 않은 것, `error`는 오류로 멈췄고 아직 보지 않은 것이다.
- 상태에는 메모가 붙는다.
- 알리는 길은 `status` 명령과 OSC 7501 둘이고, 같은 자리에 쓴다. 나중에 온 것이 이긴다. idle만은 done과 error를 덮지 않는다([done과 error](#done과-error)).
- 알린 상태는 [알린 프로그램이 앞에서 물러나면](#알린-상태가-지워질-때) 지워진다.
- 알린 상태와 메모(적어 둔 프로세스 그룹과 함께), 벨·알림의 시각(짐작에 쓰는 것)은 핫 리스타트에 넘긴다. 진행률은 넘기지 않는다([세션과 데몬](sessions.ko.md)).

### status 명령

- `subline-terminal status busy|idle|waiting|done|error [NOTE | --edited FILE]`은 이 명령이 도는 세션의 상태를 알린다.
- 메모를 주지 않으면 있던 메모가 남는다.
- `--edited FILE`은 메모를 고친 파일의 목록으로 둔다(`edited 파일, 파일, 파일`, 최근 셋이고 새 것이 앞). 있던 메모가 이 꼴이 아니면 버린다. 파일이 명령을 부른 폴더의 git 작업 트리 안에 있으면 그 안의 경로로 적는다. 경로는 그 플랫폼이 쓰는 대로 적는다(Windows에서는 `src\db.rs`).
- `status clear`는 알린 상태를 지운다.
- 세션은 환경의 `SUBLINE_TERMINAL_ID`(세션의 번호)로 안다. 없으면 `SUBLINE_TERMINAL_SESSION`의 이름으로 찾는다.
- 세션 밖에서 부르거나 그 세션의 프로그램이 끝났으면 오류를 찍고 1로 끝난다.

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

## 짐작한 상태

프로그램이 알리지 않으면 터미널이 본 것으로 짐작한다. 순서는 다음과 같다.

1. 셸이 앞이면 idle.
2. 벨·알림이 마지막 출력보다 늦거나 그 1.5초 전 안이면 waiting. 프로그램은 질문을 그린 뒤 벨을 울린다.
3. 3초 안에 출력했으면 busy.
4. 그 밖은 idle.

- 짐작은 읽는 쪽(창과 CLI)이 목록의 시각들로 한다.
- 끝난 세션에는 알린 상태도 짐작한 상태도 없다.
- Windows는 앞의 프로그램을 알지 못하므로([프로그램이 기대하는 것](programs.ko.md)) 짐작은 늘 idle이다.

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
- 보고는 메모를 통째로 바꾼다. `msg`가 없으면 비운다.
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
- 메모와는 따로다: `peers`가 찍는 글에는 메모가 들고 마지막 줄들은 들지 않는다. JSON(`ls --json`, `peers --json`)에는 둘 다 든다(`status.note`, `tail`).

## 다른 세션을 읽기

- 다른 프로그램은 `ls --json`과 `peers`로 세션들을 읽는다.
- `peers`는 같은 git 작업 트리에서 일하는 다른 세션과, 같은 레포의 다른 작업 트리에서 일하는 세션을 알린다.
- 일하는 세션은 상태를 알렸거나 스스로 일하는 프로그램(`claude`, `codex`, `gemini`, `aider`, `opencode`)이 앞에 있는 세션이다.
- git 작업 트리(tree), 레포의 git 폴더(repo), 브랜치는 CLI가 세션의 폴더에서 위로 올라가며 찾는다. 데몬은 git을 모른다.
- 끝난 세션과 이 명령이 도는 세션은 뺀다. 명령을 부른 폴더가 git 작업 트리 안이 아니면 아무것도 찍지 않는다.
- `peers --changed`는 쉬지 않는(idle이 아닌) 세션만, 지난번에 알린 것과 달라졌을 때만 알린다. 견주는 것은 세션의 번호, 상태, 메모다. 지난번에 알린 것은 소켓 폴더의 `told-ID`에 둔다(`peers`를 부를 때마다 쓴다).
- `peers --json`은 `tree`, `same_tree`, `other_trees`를 JSON으로 찍는다. 세션 하나의 꼴은 `ls --json`과 같다.

## 상태를 기다리는 명령

```
subline-terminal wait NAME --for STATE[,STATE…] [--next] [--timeout 20m]
```

- STATE는 `busy`, `idle`, `waiting`, `done`, `error`, `ended`다.
- 세션이 그 상태가 되면 상태를 찍고 0으로 끝난다.
- 시간이 다 되면 2, 데몬이나 세션이 없으면 1로 끝난다.
- 기다리던 세션이 목록에서 사라지면 `ended`로 센다.
- `--timeout`은 `20m`, `90s`, `2h`, `500ms`, 또는 초를 숫자만으로 받는다. 주지 않으면 끝없이 기다린다.
- `--next`는 지금 상태를 떠난 뒤에만 센다. 이미 done인 세션에 일을 보내고 다음 done을 기다릴 때 쓴다.
- 데몬의 목록 구독을 쓴다. 세션에 붙지 않는다. 연결이 끊기면 다시 잇는다(핫 리스타트를 지난다).
- 짐작한 상태도 센다. 시각으로 바뀌는 짐작은 명령이 1초마다 다시 본다.

## Claude Code hook

`subline-terminal hook claude`는 Claude Code의 hook 이벤트를 표준 입력으로 받아 `status`, `say`, `peers`가 하는 일로 옮긴다. 설정하는 방법은 [사용 안내](../guide.ko.md)에 있다.

- 상태:

  | 이벤트 | 상태 |
  | --- | --- |
  | SessionStart | idle, 메모를 비운다 |
  | UserPromptSubmit | busy |
  | PostToolUse | busy. Edit·MultiEdit·Write·NotebookEdit가 받은 파일은 메모에 둔다(최근 셋) |
  | PreToolUse(AskUserQuestion·ExitPlanMode) | waiting |
  | Notification(`permission_prompt`, `elicitation_dialog`, `elicitation_url_dialog`, `worker_permission_prompt`, 종류 없음) | waiting |
  | Notification(`idle_prompt`), Stop | idle |
  | 그 밖의 Notification | 바꾸지 않는다 |
  | PostToolUseFailure | busy. 사용자가 멈춘 것이면 idle |
  | StopFailure | error |
  | SessionEnd | 알린 상태를 지운다 |

- 마지막 줄들:
  - 프롬프트를 보내면 프롬프트의 마지막 줄들에 `› `를 붙인 것.
  - 턴이 끝나면 마지막 답변(`last_assistant_message`)의 끝.
  - 권한·질문을 기다리면 그 알림 글.
  - 세션이 시작하거나 끝나면 지운다.
- SessionStart에서는 `peers`를, UserPromptSubmit에서는 `peers --changed`를 찍는다.
- 세션의 터미널에 있는 Claude Code만 알린다(환경의 `CLAUDE_CODE_ENTRYPOINT`가 없거나 `cli`). 그 안에서 돈 `claude -p`나 편집기가 띄운 Claude Code는 알리지 않는다.
- hook이 알린 상태와 마지막 줄들도 [앞의 프로세스 그룹](#알린-상태가-지워질-때)과 함께 적힌다. Claude Code가 끝나 셸이 앞에 오면 SessionEnd가 오지 않았어도 지워진다.
- 세션 밖이거나 데몬이 없으면 아무것도 하지 않는다. 실패하지 않는다(실패하면 에이전트가 멈춘다).
