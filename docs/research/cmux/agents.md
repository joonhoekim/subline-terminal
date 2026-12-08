# cmux: 코딩 에이전트 연동

cmux가 Claude Code·Codex 같은 코딩 에이전트의 hook을 설치하고, hook이 보낸 이벤트를 터미널에 잇고, 그것으로 사이드바의 상태·알림·세션 사이 메시지·되살리기를 만드는 부분이다. 확인한 커밋: `dd9d6548`. [../cmux.md](../cmux.md)의 자세한 짝이다. GPL이라 아래는 방식만 참고한다.

cmux에는 에이전트 모델의 구현이 둘 있다.

- macOS 앱(Swift): `external/cmux/CLI/`(`cmux` CLI의 hook 처리), `external/cmux/Packages/macOS/CmuxAgentJournal`(순수 reducer, SQLite journal), `external/cmux/Sources/`(앱 쪽 연결).
- `external/cmux/cmux-tui/`: PTY와 세션을 소유하는 Rust 데몬이다. 구조가 subline-terminal에 가장 가깝다. 에이전트 코드는 `external/cmux/cmux-tui/crates/cmux-tui-core/src/agent_hooks.rs`, `agent_status.rs`, `journal_reducers.rs`다. Swift journal은 이 어휘를 옮긴 것이라고 적는다(`external/cmux/Packages/macOS/CmuxAgentJournal/Sources/CmuxAgentJournal/AgentJournalEventKind.swift:1-7`).

쓸 만한 범용 생각은 대부분 Rust 쪽에 있다. 더 작고 AppKit·iOS에 묶인 부분이 없다.

## 1. 데이터 흐름

```
에이전트 프로세스 (claude/codex/…)
  └─ native hook / plugin / extension  ──(stdin JSON)──▶ `cmux hooks <agent> <subcommand>`  (CLI 프로세스)
        │   또는: zsh spool 조각이 레코드 파일을 쓴다 ──▶ 세션마다의 spool forwarder (오래 사는 CLI 자식 하나)
        ▼
  대상 surface 찾기: --surface 플래그 > env CMUX_SURFACE_ID > pid→제어 터미널 tty > surface의 프로세스 트리 안의 pid
        ▼
  소켓: `agent_journal_append <draft JSON>` (의미 이벤트)  +  예전의 `set_status`/`notify_target_async`
        ▼
  앱: AgentHookDeliveryQueue (크기 제한 lane, 순서, 합치기)
        ▼
  AgentJournalLifecycleCenter: SQLite journal에 commit (단조 증가 sequence) → FIFO consumer 하나
        ├─ AgentLifecycleReducer  → surface마다의 phase → 사이드바 행 / 글리프 / hibernation 대상 여부
        ├─ AgentNotificationReconciler → accepted/delayed/stale → AgentNotificationDelivery gate
        │      → TerminalMutationBus → TerminalNotificationStore (정책 hook, 기록, 안 읽음, 배너, 소리)
        ├─ AgentAutoResumeTracker (다시 시도할 만한 오류 → "continue"를 친다)
        └─ Feed (WorkstreamStore), 이벤트 흐름, 에이전트 채팅 레지스트리 (iOS)
PTY의 OSC 9/99/777 ─▶ GhosttyDesktopNotificationIngress ─▶ TerminalNotificationStore (에이전트 맥락 없음)
PTY의 OSC 7501 ─▶ pane마다의 ProgramStatusRecordStore ─▶ 사이드바 `program_status` 행 (따로 된 키)
```

파일: `external/cmux/Sources/AgentJournalLifecycleCenter.swift:1-60`(쓰는 쪽 하나, 순서 있는 consumer, 시작 때 replay), `external/cmux/Sources/AgentHookDeliveryQueue.swift:9-100`, `external/cmux/CLI/CMUXCLI+SemanticNotifications.swift:6-47`(CLI가 `agent_journal_append`를 만든다), `external/cmux/Sources/GhosttyDesktopNotificationIngress.swift:1-80`, `external/cmux/Sources/Workspace+ProgramStatus.swift:8-26`.

## 2. 에이전트마다의 hook 설치

설치 방식은 둘이다(`external/cmux/docs/agent-hooks.md:5-51`, `external/cmux/CLI/CMUXCLI+AgentHookDefinitions.swift:11-80`).

1. PATH shim wrapper. 실행할 때마다 붙고 사용자 설정에는 아무것도 쓰지 않는다. cmux는 자기 터미널의 `PATH` 앞에 shim 폴더를 둔다. `external/cmux/Resources/bin/cmux-claude-wrapper`(bash 2483행), `cmux-codex-wrapper`, `cmux-pi-wrapper`, `cmux-amp-wrapper`, `cmux-hermes-agent-wrapper`(+ `cmux-hermes-sitecustomize.py`), `grok`, `muse`, `agy`. cmux 터미널 밖(`CMUX_SURFACE_ID`가 없음)에서는 진짜 바이너리를 그대로 exec한다.
2. `cmux hooks setup [agent]`가 에이전트의 설정에 쓴다(바이너리가 `PATH`에 있는 에이전트만). 정의 struct에는 다음이 있다: 설정 폴더와 그것을 바꾸는 환경 변수(`CODEX_HOME`, `KIRO_HOME`…), 파일 형식(`flat`, `nested(timeoutMs)`, `kiroAgentJSON`, `antigravityJSON`, `copilotHooksJSON`, `rovoDevYAML`, `hermesAgentYAML`, Kimi용 `tomlArrayTable`), 지울 때 자기 항목을 찾는 표시 문자열, 에이전트마다 끄는 환경 변수(`CMUX_<AGENT>_HOOKS_DISABLED=1`), 그리고 `dispatch`:
   - `.ambient`: hook이 물려받은 환경 변수(`CMUX_SURFACE_ID`, `CMUX_SOCKET_PATH`)에 기댄다.
   - `.pinned(marker)`: 설치한 명령에 설치한 CLI의 경로와 소켓을 넣는다. hook의 환경을 비우는 에이전트용이다(Muse는 환경을 비운 login shell로 hook을 돌린다. Grok). 그때 터미널은 환경 변수가 아니라 에이전트 프로세스(pid → tty)로 찾는다(`external/cmux/docs/agent-hooks.md:229`).

### Claude Code (wrapper, `--settings`)

`external/cmux/Resources/bin/cmux-claude-wrapper:2077-2100`이 넣을 settings를 만들고, 이유는 `2174-2206`행의 주석에 있다.

| 이벤트 | hook | 동기/비동기 | 하는 일 |
| --- | --- | --- | --- |
| SessionStart | `hooks enqueue claude session-start`(5s) + `inbox-wait`(async, `asyncRewake`, 86400s) | 비동기 lifecycle | 세션 id·pid를 surface에 묶는다 |
| UserPromptSubmit | `session prompt-submit` + `inbox-drain` | 동기 5s | Running, needs-input을 지운다, 쌓인 메시지를 `additionalContext`로 붙인다 |
| PreToolUse | `cron-create-guard`(matcher `CronCreate`, 동기) + `pre-tool-use` | 비동기 | Running. `AskUserQuestion`·`ExitPlanMode` → needs input. `bypassPermissions`에서는 Claude가 이 둘에 PermissionRequest·Notification을 내지 않기 때문이다(cmux issue #6606) |
| PermissionRequest | `hooks feed --source claude` | 동기, 125s | Feed의 승인 카드. 결정이 날 때까지 막는다 |
| PostToolUse(matcher `PushNotification`) | bridge | 비동기 | Claude의 모델이 부르는 push 도구 → cmux 알림 |
| Notification | `notification` | 비동기 | needs input / idle 재알림 |
| Stop | `stop` + feed telemetry + `auto-name`(async, 120s) + `inbox-wait` | | 차례 끝 |
| StopFailure | `stop` + `inbox-wait` | | API 오류로 끝난 차례 → Running에 머물지 않고 error |
| SubagentStop | feed만 | | 보이는 Stop 경로를 타면 안 된다(하위 에이전트가 끝난 것을 부모처럼 알리지 않는다) |
| SessionEnd | `session-end` | | 정리(Stop이 오지 않는 Ctrl+C도 여기서) |

눈여겨볼 것:

- `"preferredNotifChannel": "notifications_disabled"`를 넣는다(`cmux-claude-wrapper:2100`, `external/cmux/CLI/CMUXCLI+ClaudeHookSettings.swift:93`). cmux 안에서는 Claude Code 자신의 OSC·터미널 알림을 끄고 "hook만 알림을 낸다". OSC 9와 hook이 겹쳐 배너가 두 번 뜨는 것을 이렇게 막는다.
- 사용자의 `--settings` 값은 settings 문서 하나로 합친다. `--settings`를 두 번 주면 Claude Code가 하나를 버리기 때문이다(`2214-2229`).
- 띄울 때 `--allow-dangerously-skip-permissions`를 더한다. 나중에 PermissionRequest의 답으로 세션을 bypass 모드로 바꿀 수 있게 하려는 것이다(`external/cmux/docs/feed.md:120`).
- `exec claude` 전에 `CMUX_CLAUDE_PID=$$`를 export한다. hook이 에이전트 pid를 알아 오래된 세션을 가려낼 수 있다(`1880-1883`).
- 안에서 띄운 headless 막기(`1757-1772`, cmux issue #23401): cmux의 Claude 세션이 도구 호출로 띄운 `claude -p`가 surface의 환경 변수를 물려받았고, 그 SessionStart가 surface에서 부모를 밀어냈다. 그 뒤로 부모의 차례 끝은 모두 오래된 것으로 판정되어 알림이 영영 오지 않았다. 고친 법: `CLAUDECODE`가 있고(Claude가 도구 셸에 붙인다), `CMUX_CLAUDE_PID`가 자기 아닌 살아 있는 프로세스를 가리키고, 인자가 headless를 요청하면 `CMUX_CLAUDE_HOOKS_DISABLED=1`. 손으로 친 `claude -p`는 hook을 유지한다. headless 실행은 `CMUX_CLAUDE_HEADLESS=1`도 export해 inbox hook이 건너뛴다.
- 줄어든 모드: 소켓 ping이 실패하면 wrapper는 hook 없이 Claude를 exec한다(`external/cmux/docs/agent-session-tracking-spec.md:76-79`). 다음 hook이 상태를 맞춘다.

hook의 비용과 spool: 넣은 settings의 hook은 모두 `/bin/zsh -fc` 조각이다(`cmux-claude-wrapper:2073`). stdin을 읽고(256 KiB까지), 레코드 `cmux-agent-hook-v1\n"claude"\n"<sub>"\n<env keys>\0<payload>`를 0700 spool 폴더에 원자적으로(tmp + `mv`) 쓴다. forwarder가 `forwarder.lock`을 쥐고 있으면 `{}`만 찍고 끝난다. hook마다 CLI 프로세스를 띄우지 않는다. 살아 있는 forwarder가 없으면 레코드를 지우고 `CMUXTERM_CLI_RESPONSE_TIMEOUT_SEC=0.5`로 `cmux hooks enqueue claude <sub>`를 돌린다. forwarder는 Claude 세션마다 하나, `exec claude` 바로 전에 띄운다(`2448-2464`). HUP·INT·TERM을 무시해 Claude의 프로세스 그룹 시그널에 끝나지 않고, 레코드를 쓴 순서대로 소켓 연결 하나로 넘긴다(`external/cmux/CLI/CMUXCLI+AgentHookSpoolForwarder.swift:52-80`). 직접(결정) hook은 먼저 spool을 비워 앞선 이벤트가 뒤의 이벤트보다 늦게 처리되지 않게 한다(`:6-50`).

### Codex

- wrapper가 실행할 때마다 `--enable hooks --dangerously-bypass-hook-trust -c hooks.<event>=...`를 더한다. `hooks.json`의 영구 handler가 이미 맡은 이벤트는 빼고 cmux의 이벤트마다다(`external/cmux/docs/agent-hooks.md:171-204`). Codex는 hook을 사용자 → 프로젝트 → 세션 플래그 순으로 겹치고 한 이벤트의 handler를 모두 함께 돌리므로 사용자 파일의 것은 바뀌지 않는다. cmux는 사용자 handler를 복사하지 않는다(복사하면 Codex가 두 번 돌린다). codex-cli 0.146.0과 0.153.4에서 손으로 확인했다고 적는다. 대가: bypass-hook-trust는 프로세스 전체에서 Codex의 hook 검토를 끈다.
- Codex에는 예전 `notify` 자리가 하나 있고 흔히 다른 것(Computer Use)이 쓴다. 알아보기 계획은 그것에 기대지 않는다(`external/cmux/docs/codex-agent-detection-plan.md:81-94`).
- wrapper가 exec 전에 자기 session-start(surface + 자식 pid + cwd)를 낸다. 알아보기가 에이전트의 hook이 아니라 cmux가 다루는 것에만 기대게 하려는 것이다(`external/cmux/docs/codex-agent-detection-plan.md:51-79`). 다만 구현은 나중에 wrapper가 빈 stdin으로 내던 시작 신호를 뺐다. 유령 중복을 만들었기 때문이다(`:9-13`).
- Codex의 PreToolUse·PermissionRequest는 막지 않는 telemetry일 뿐이다. Codex는 PermissionRequest hook을 자기 "Approve for me" 자동 검토보다 먼저 돌리므로, 거기서 막으면 Codex의 검토자가 정하기 전에 사람에게 묻게 된다(`external/cmux/docs/feed.md:135`). 진짜 승인을 잇는 것은 Codex의 app-server 연결을 가진 `cmux codex-teams`뿐이다.

### 그 밖의 에이전트

출처: `external/cmux/docs/agent-hooks.md:31-51, 229-245`, `external/cmux/docs/feed.md:75-93`.

- Pi / OMP / Campfire: `<agentdir>/extensions/`에서 찾아 읽는 TypeScript extension(`external/cmux/CLI/CMUXCLI+PiExtension.swift`, `CMUXCLI+OmpExtension.swift`). OMP가 Pi의 것을 읽지 않게 파일 이름을 달리한다. Campfire는 자체 bridge가 있어서 cmux extension은 그쪽에 맡기고 host 역할만 기록한다(참여자의 argv에는 초대 토큰이 있고, 저장하지 않는다).
- Amp: plugin `~/.config/amp/plugins/cmux-session.ts`가 idle/thinking/running/needs input/done/error/interrupted를 비공개 상태 토큰으로 알리고 CLI가 문구로 바꾼다(`external/cmux/CLI/CMUXCLI+AmpExtension.swift:10-39`).
- Kiro: hook이 agent 설정(`~/.kiro/agents/cmux.json`) 안에 있어 `kiro-cli --agent cmux`일 때만 돈다. V3의 `--global`은 `~/.kiro/hooks/cmux.json`에 쓴다. Kiro는 prompt-submit의 stdout을 모델 맥락에 넣고 Stop hook의 stdout은 에이전트를 계속 일하게 할 수 있어서, lifecycle hook은 출력을 버리고 모든 hook이 0으로 끝난다. V3에 둘 다 설치하면 이벤트가 두 번 온다.
- Kimi: 설정 배치가 둘이다. 바이너리가 어느 파일을 읽는지 `kimi doctor`에 묻고, 안 되면 처음 있는 파일을 쓴다. 다른 쪽을 비우지 않는다.
- Hermes: launcher 프로세스에 등록한 hook은 Node가 새 Python gateway를 띄우면서 사라진다. 그래서 wrapper가 그 자식들에게만 비공개 `PYTHONPATH`로 `sitecustomize.py`를 넣는다(`external/cmux/Resources/bin/cmux-hermes-sitecustomize.py:1-7`).
- Rovo Dev: `~/.rovodev/config.yml`, lifecycle만.
- 차례마다 오는 "session end": grok, antigravity, hermes-agent는 차례가 끝날 때마다 session-end hook을 다시 낸다. `sessionEndIsTurnBoundary`면 handler가 그것을 차례 경계로 보고 되살리기 레코드를 지우지 않는다(cmux issue #5000, `external/cmux/CLI/CMUXCLI+AgentHookDefinitions.swift:36-52`). Hermes의 진짜 끝은 `on_session_finalize`다.
- Copilot/CodeBuddy/Factory는 `Notification`만이 믿을 만한 차례 끝 callback이다(`agent_hooks.rs:503-505`).

### ssh·tmux 너머의 hook

원격의 `claude` shim은 `--settings`로 hook을 더한다. cmux가 붙기 전에 시작한 세션(이미 있던 tmux)은 사용자가 `cmux claude-hook install`을 한 번 돌린다(사용자 `settings.json`에 쓴다). ssh-tmux control mode 안에서는 `external/cmux/Resources/bin/cmux-tmux-agent.py`가 Claude·Codex 이벤트를 `working/blocked/idle/clear`로 옮겨 tmux pane 옵션(`@cmux_agent`, `@cmux_agent_owner`로 보호)에 두고, 맥이 control 흐름에서 읽는다(`:15-23, 92-119`).

## 3. hook을 터미널에 묶기

출처: `external/cmux/docs/agent-session-tracking-spec.md:53-64`, `external/cmux/CLI/CMUXCLI+AgentHookProcessBinding.swift:6-120`.

순서: (1) 명시한 `--workspace/--surface`, (2) 물려받은 `CMUX_SURFACE_ID`/`CMUX_WORKSPACE_ID`(띄울 때 보호된 환경 변수로 넣는다), (3) 에이전트 pid의 제어 터미널 tty를 앱의 tty→surface 표와 맞추기(`agent.resolve_delivery_target`에 `pid_resolution: controllingTTY`), (4) surface의 프로세스 트리에서 에이전트 pid를 찾기.

규칙:

- "물려받은 surface id는 올려 주지 않는다"(`:6-7`): 결정을 보낼 곳을 정할 때는 살아 있는 pid/tty 묶음이 물려받은 환경 변수의 id를 이긴다. 환경 변수는 지금 다른 곳에 있을 수 있는 자식에게도 물려지기 때문이다(pane A에서 띄운 tmux 서버에 pane B에서 붙는 경우. Kiro 쪽 주석: "The surface id is inherited by child processes, so it is not sufficient on its own", `external/cmux/CLI/CMUXCLI+AgentInboxHooks.swift:96-98`).
- relay(ssh) hook의 pid/tty는 원격 기계의 것이라 로컬에서 찾지 않는다(`:44-47`).
- 명세의 원칙: 만들 때부터 정해지는 방법으로 묶는다. 터미널 제목 맞추기나 mtime이 가장 새로운 transcript 고르기로는 절대 묶지 않는다. 그런 짐작은 있었다가 엉뚱한 대화를 보여서 지웠다(`agent-session-tracking-spec.md:14-39, 268-280`).
- surface id는 앱을 다시 띄워도 같아야 한다(이것만 그대로 다시 쓰도록 따로 처리했다. workspace id는 되살릴 때 새로 만들고 키로 쓰지 않는다)(`:108-147`).

## 4. native 이벤트 정규화 (에이전트에 의존하지 않는 core)

출처: `external/cmux/cmux-tui/crates/cmux-tui-core/src/agent_hooks.rs`.

- 봉투 하나 `cmux.agent-hook.v1`: `{format, adapter:{id,version}, native_event, normalized, native}`(`:41-93`). adapter id는 `[a-z0-9][a-z0-9_-]*`에 64바이트 이하, native 이벤트는 128바이트 이하에 제어 문자 없음(`:445-467`).
- `semantic_key` = ASCII 영숫자만 남기고 소문자로(`:1029-1035`). 그래서 `UserPromptSubmit`, `user_prompt_submit`, `userPromptSubmit`가 한 키다.
- `semantic_kind`(`:475-545`)가 어느 에이전트의 native 이름이든 이름 계열로 13가지 종류에 넣는다.
  - 도구 `AskUserQuestion` → `question.requested`, 도구 `ExitPlanMode` → `plan_review.requested`(이벤트 이름보다 먼저 본다)
  - `sessionstart|onsessionstart|onsessionreset` → `session.started`
  - `userpromptsubmit|beforesubmitprompt|beforeagent|prellmcall|preinvocation|agentstart|turnstart|beforeagentstart` → `turn.started`
  - `stop|afteragent|afteragentresponse|postllmcall|oncomplete|turncompletion|agentend|taskcompleted|turnend|agentsettled` → `turn.completed`
  - `permissionrequest|permissionasked|preapprovalrequest|ontoolpermission` → `approval.requested`
  - `stopfailure|onerror|error|posttoolusefailure` → `error.reported`
  - `sessionend|onsessionend|onsessionfinalize|sessionshutdown` → `session.ended`
  - `subagentstart…` / `subagentstop…` → `child.spawned/completed`, `subagentfailed` → `child.failed`
  - 출처별 예외: OpenCode(`sessionidle` → completed, `sessiondeleted` → ended. `reason: shutdown`으로 끊긴 실행은 OpenCode가 이어 가므로 아직 running), antigravity/hermes의 `sessionend` → 차례 끝, copilot/codebuddy/factory의 `notification` → 차례 끝
  - 나머지 → `state.changed`(관찰. phase를 명시할 때만 상태를 바꾼다)
- `normalized_fields`(`:571-`)는 `agent_session_id`를 JSON 경로 20개쯤(`session_id`, `sessionId`, `conversation_id`, `thread_id`, `properties.info.id`, …)에서 꺼낸다. `turn_id`, `tool_use_id`도 같은 식이다.
- 저장 전 가리기: 날 입력 이벤트는 `{"redacted":true}`로, 민감해 보이는 필드는 `[redacted]`로 바꾼다(`:317-400`).

Swift CLI에서 알림의 정체를 정하는 같은 일: `external/cmux/CLI/CMUXCLI+SemanticNotifications.swift:49-66`. `eventIdentity`는 `event_id|message_id|uuid`, `turnIdentity`는 `turn_id`, `requestIdentity`는 `tool_use_id|tool_call_id|request_id`에서. 주석: "Identical prompts and responses can be different real turns. Only native IDs identify replays; identity-less hooks use lifecycle generations."

## 5. 순서와 전달

hook은 따로 된 프로세스라 도착한 순서가 일어난 순서가 아니다. cmux는 이것을 세 층에서 다룬다.

1. hook이 시작할 때의 단조 시각(`agent_hooks.rs:137-315`). hook이 시작할 때 `boot_id`와 `CLOCK_MONOTONIC` ns를 기록한다(macOS는 `kern.bootsessionuuid`와 `mach_continuous_time`, Linux는 `/proc/sys/kernel/random/boot_id`). `hook_event_is_reordered`(`:210-230`): 같은 boot에서 그 세션에 마지막으로 적용한 것보다 엄격히 이른 시각의 이벤트는 상태에 쓰지 않는다(journal에는 남는다). 시각이 같으면 journal 순서. boot가 다르면 적용한다. 한쪽에라도 시각이 없으면 journal 순서("the wall clock can step, so it decides nothing"). 절대 건너뛰지 않는 것: 세션 시작·끝과 대화를 여는 이벤트(approval/question/plan). 한 세션의 하위 에이전트들이 병렬로 하나씩 열 수 있기 때문이다.
2. 전달 큐의 lane(`external/cmux/Sources/AgentHookDeliveryQueue.swift:9-100`, `external/cmux/Sources/AgentHookDeliveryEvent.swift:162-179`): 머무는 항목은 최대 25개다(lifecycle 8, 일반 ingress 8(양이 많은 도구 telemetry용 바꿔 끼우는 자리 하나 포함), terminal-lifecycle 4 + session-end 몫 1, barrier 4). 새 터미널 상태는 같은 에이전트·세션·lane에서 버퍼에 있는 밀려난 상태를 바꿀 수 있다. 단 `stop`은 예외다(journal 경계, 되살리기 레코드, 알림 같은 부수 효과가 있다). 결정 hook은 lane의 앞 항목을 기다리는 barrier다. 크기 제한 ingress에 들어가면 바로 받았다고 답하고, 넘치면 그냥 통과시킨다(hook이 `{}`를 낸다).
3. journal sequence(SQLite AUTOINCREMENT)가 reducer의 순서다. reducer는 이벤트 집합의 순수 함수다(`AgentLifecycleReducer.swift:1-14`).

hook은 늘 실패해도 통과시킨다. 소켓 오류가 나면 에이전트의 아무것도 안 하는 답(`{}`, Kiro는 빈 출력)을 찍고 0으로 끝난다(`external/cmux/CLI/CMUXCLI+AgentInboxHooks.swift:7-11`).

## 6. lifecycle 상태 기계

### 6a. Swift journal reducer (사이드바가 믿는 것)

출처: `external/cmux/Packages/macOS/CmuxAgentJournal/Sources/CmuxAgentJournal/AgentLifecycleReducer.swift`, `AgentLifecyclePhase.swift`.

phase: `unknown`, `running`, `backgroundWorkPending`, `needsInput`, `idle`, `error`(+ 세션마다 `ended` 표시).

전이(`transition(for:previous:)`, `:179-209`):

| 이벤트 종류 | → phase |
| --- | --- |
| sessionStarted | unknown(detail이 `compact-session-start`인 compact SessionStart는 앞의 phase로 돌아간다, `:224-234`) |
| turnStarted | running |
| turnCompleted, idleObserved | `pendingWork ? backgroundWorkPending : idle` |
| attentionResolved | 명시한 phase, 없으면 pendingWork ? backgroundWorkPending : idle |
| approval/question/planReview requested | needsInput |
| errorReported | error |
| sessionEnded | 앞의 phase, `ended = true` |
| stateChanged | phase를 명시할 때만 |
| child*, messagePublished | 그대로 |

적용 전의 거르기(`:32-120`): surface가 없는 것 → 진단에만. 하위 에이전트 이벤트는 pane을 움직이지 않는다(`:43-46`). surface의 지금 경계 주인이 아닌 세션은 더 새 SessionStart가 아니면 무시한다. 은퇴한 세션 무시. 중복·더 오래된 sequence 무시. `occurredAtMs`가 그 세션에 적용한 가장 새것보다 오래된 날 lifecycle 이벤트 무시(명시적 `stateChanged`는 예외라서, 시계가 어긋난 producer가 세션을 묶어 두지 못한다).

주인: `source == "claude"`이면 SessionStart가 pane을 차지하고 거기의 다른 세션을 모두 은퇴시킨다("Claude Code runs one root session per pane, so a new SessionStart is a recovery boundary"). 다른 adapter는 pane에 살아 있는 세션이 여럿일 수 있다(`:121-147, 212-222`). 새 pane에서 알리는 세션은 예전 pane의 투영을 은퇴시킨다(`:148-161`).

한 surface의 여러 세션 합치기(`AgentLifecyclePhase.swift:21-35`): running 5 > backgroundWorkPending 4 > needsInput 3 > error 2 > unknown 1 > idle 0("show the most demanding live session").

Claude의 `pendingWork`(뒤에서 하는 일)는 transcript에서 온다: 끝나지 않은 `run_in_background` 명령, Monitor, 비동기 하위 에이전트(`external/cmux/docs/agent-hooks.md:92`). 사이드바의 work state가 Running을 더 나눈다: `running`, `subagents`, `waiting`("parked on a deterministic external event": `Monitor`, 막는 `TaskOutput`, 실행 파일 자리가 `sleep N`, `watch`, `gh run watch`, `gh pr checks --watch`인 Bash 명령). `external/cmux/Packages/macOS/CmuxSidebar/Sources/CmuxSidebar/Status/SidebarAgentWorkState.swift`, `external/cmux/CLI/CMUXCLI+AgentHookStopStatus.swift:12-30`. waiting인 pane도 running으로 알려 hibernation 대상으로 보이지 않게 한다.

사이드바 순서 바꾸기를 위한 활동 분류(`AgentLifecycleActivity.swift:43-128`): 뜻 있는 전이만 workspace를 옮긴다. `promptSubmitted`(nil/unknown/idle/backgroundWork/error에서 turnStarted), `turnFinished`(running → idle), `needsInput`, `error`. 세지 않는 것: 같은 phase에 머묾(도구 단계), needsInput → running(승인 뒤 이어 감), 세션 끝, stateChanged·세션 기록, 하위 작업이 idle 세션을 깨움.

시작 때 replay 정책(`AgentJournalReplayPolicy.swift`): 앱을 다시 띄운 뒤에는 `needsInput`과 `error`만 다시 그린다. `running`은 버린다(PTY가 죽었고, 다음 살아 있는 이벤트가 되돌린다). `idle/unknown`도 버린다(idle이면 죽은 pane이 hibernation 대상이 된다).

### 6b. Rust roster (cmux-tui 데몬)

출처: `external/cmux/cmux-tui/crates/cmux-tui-core/src/journal_reducers.rs:40-140, 420-660`, `agent_status.rs`.

- `AgentState`: working, blocked, idle, done(= 세션 끝), unknown. `state_for_hook_kind`(`:84-96`): session.started / turn.completed → idle, turn.started → working, approval/question/plan_review/error → blocked, session.ended → done(항목을 지운다).
- 터미널마다 출처 고르기(`:515-650`): hook > plugin(화면 감지기) > detected(예전 화면 감지) > socket(`cmux set-status` 같은 보고). `STALE_HOOK_MS = 30_000`보다 젊은 hook 항목은 화면의 증거가 덮어쓰지 못한다. 30초 동안 조용한 hook(죽은 helper, 지운 hook)은 화면 감지로 넘어간다. hook이 오래됐다는 것만으로 더 오래된 관찰이 행을 되찾지는 못한다.
- 화면이 hook의 막힘을 지운다(`journal_reducers_screen_evidence.rs:13-60`): "Claude Code fires no hook when the person dismisses a permission dialog with Esc". 그래서 hook이 놓은 `blocked`는, `blocked`를 본 그 화면 감지기 자식이 나중에 `working`/`idle`을 보거나 에이전트 자신의 쉬는 프롬프트 상자(`native.visible.idle`)를 보면 끝난다. 화면 감지기는 core가 아니라 사용자 영역 plugin이다(`external/cmux/cmux-tui/bindings/examples/rust-agent-screen-detection/`).
- 사용자에게 보이는 상태(`agent_status.rs:1-118`): `blocked`, `done`, `working`, `idle`, `unknown`. `done`은 저장하지 않고 늘 끌어낸다: roster의 `idle` + 터미널의 안 읽음 표시(hook의 "끝났다" 알림이 켠다). 표시는 명시적으로 확인할 때만 꺼진다(프론트엔드가 그 탭을 보이거나 키를 침). CLI·소켓으로 읽는 것으로는 꺼지지 않고, 데몬을 다시 띄워도 남는다. 주의 순위: blocked 4 > done 3 > working 2 > idle 1 > unknown 0. 묶음은 최댓값으로 모은다. 예전 CLI 낱말도 받는다: `busy` = working, `waiting`/`waiting-for-input`/`input`/`attention` = blocked.

두 순서가 다른 것은 일부러다. Swift의 합치기 순서는 "이 pane에서 어느 세션이 살아 있는 것인가"(running이 먼저), Rust의 순위는 "무엇이 사람을 필요로 하는가"(blocked가 먼저)에 답한다.

### 6c. 예전 iOS 채팅 레지스트리

출처: `external/cmux/docs/agent-session-tracking-spec.md:179-188`.

sessionStart → idle. userPromptSubmit/preToolUse/postToolUse/todoWrite → working. permissionRequest/askUserQuestion/exitPlanMode/notification → needsInput. stop → idle. subagentStop → 그대로. sessionEnd → ended(지우지 않고 남긴다). 적용한 이벤트마다 `version`을 올린다. push는 힌트이고 pull이 기준이다. hook에 기대지 않는 받침: 기록한 에이전트 pid에 `DispatchSource.makeProcessSource(pid, .exit)`(그 pid가 아직 레코드의 지금 pid일 때만 ended로 바꿔서, 새 pid의 `claude --resume`이 앞의 것 때문에 끝나지 않게), transcript 꼬리로 맞춰 보기("used only to correct, never to invent presence").

### 6d. 사이드바 compact 글리프의 우선순위

`external/cmux/Sources/Sidebar/SidebarCompactStatusGlyph.swift:22-48`: error > needs input > 하위 에이전트로 running > 정해진 깨어남을 기다림(workspace의 running 에이전트가 모두 waiting 보고에 덮일 때만) > running > 시작 중(에이전트는 있고 상태가 아직 없음) > 안 봄(안 읽은 알림) > PR(merged/open/closed. CI는 일부러 없다, #12807) > idle(끝났고 봄) > 브랜치 > 없음. compact 모드는 cmux가 만든 줄만 접는다. 사용자 `set-status` 키, 로그, 진행률, 포트는 남는다.

## 7. 알림

### 출처

1. 에이전트 hook → `attention.notification`(title/subtitle/body/category/correlationKey)이 붙은 의미 journal 이벤트.
2. `cmux notify`(CLI). 그냥, 또는 meta 조각을 붙여서.
3. OSC 9/99/777 → `GHOSTTY_ACTION_DESKTOP_NOTIFICATION`(`external/cmux/Sources/GhosttyTerminalView.swift:3573-3587`) → `GhosttyDesktopNotificationIngress`: 순서 있는 consumer 하나, `AsyncStream` `.bufferingNewest(256)`. 몰리면 task 큐를 늘리지 않고 가장 오래된 것을 버린다(`external/cmux/Sources/GhosttyDesktopNotificationIngress.swift:3-27`). 에이전트 맥락은 없다.
4. PTY 프롬프트 행으로 차례 알아보기(설정, 9절).
5. 원격(ssh relay, cloud VM, 다른 맥): 믿지 않는 글이다. escape·제어·bidi·보이지 않는 문자를 지우고, 제목 128 B·본문 1 KiB까지, 5개 몰아 받은 뒤 초당 1개씩 채운다. 5초 안의 같은 글은 하나로 합친다(`external/cmux/docs/notifications.md:93-96`).

### reconciler: 어느 에이전트 이벤트가 알림이 되는가

`AgentNotificationReconciler.swift`(652행). 세션마다의 상태: `turn`, `nativeTurn`, `seenTurns`, `children`, `attentionIdentities`, `resolvedRequests`, `delivered[identity → correlationKey]`, `completionIdentity`, `pendingCompletion`, `rootStopped`, `reopenedSinceCompletion`. 판정: `accepted`, `delayed`, `stale`, `unattributed`, `subagent`, `observation`(`AgentNotificationDecision.swift:4-17`).

규칙(`:200-577`):

- 정체 = 세션 키 + 경계: `completion:<turn>`, `attention:<requestId or turn:attentionEpoch>`, `error:<eventId or turn>`(`:545-560`). 한 차례의 Stop이 여러 번 와도 정체가 같아 한 번만 알린다. 막는 요청은 정체가 따로라 "duplicate stops cannot swallow a later real approval".
- 하위 에이전트가 살아 있는 채로 차례가 끝나면 completion을 `pendingCompletion`으로 두고 `delayed`로 답한다. 마지막 하위 에이전트가 끝나거나 실패하고 root가 멈췄을 때 내보낸다(`:485-500, 290-305`).
- turnStarted나 sessionEnded는 그 세션이 앞서 낸 알림을 모두 무효로 한다(correlation key를 돌려주어 앱이 거둬들인다)(`:446-461`). 남은 일 없는 turnCompleted는 completion 자신만 빼고 낸 것을 모두 무효로 한다.
- 요청 하나가 걸려 있는 동안 오는 일반 권한 재알림(요청 id 없음)은 그 요청의 정체를 다시 쓴다(새 알림 없음, watermark를 올리지 않음)(`:313-330`).
- 요청 id 없는 답은 자기 차례에 걸린 요청이 정확히 하나일 때만 그것을 푼다(`:274-281`).
- idle 재알림(Claude의 idle Notification)은 자리 잡은 차례마다 한 번 받는다. 앱은 그것이 되풀이하는 completion이 기록된 적 없거나 아직 안 읽음일 때만 낸다(`AgentNotificationDecision.swift:32-53`, reconciler `:376-440`).
- 이미 본 더 오래된 차례의 늦은 주의 요청 → stale.

### gate (사용자 설정)

`external/cmux/Sources/AgentNotificationGate.swift:111-136`: `needsPermission` → 설정, `turnComplete` → `always | never | whenIdle`(기본, `!pending`일 때만 낸다), `idleReminder` → 설정 && !pending, `other` → 늘. 본문 뒤에 붙는 전송 meta: `c=<category>;p=<0|1>[;a=<agent>][;n=<0|1>][;s=<alert>][;k=<uuid>]`. 정확히 이 순서일 때만 받고, 아니면 본문 글로 남는다(`:10-97`).

### store

`external/cmux/Sources/TerminalNotificationStore.swift`(3099행), `applyNotification` `:1543`, `recordNotification` `:1635`.

- 들이는 조건: 진행 중인 정책 요청의 claim, 아직 surface의 살아 있는 주인, `AgentJournalLifecycleCenter.notificationRequestIsCurrent`(오래된 에이전트 알림은 늦게라도 버린다), workspace 음소거는 모든 것을 막는다(기록, 안 읽음, 소리, 순서 바꾸기, 휴대폰).
- (workspace, surface)마다 활성 항목 하나: correlation 없는 새 알림은 같은 surface의 앞 것을 바꾸고, correlation이 있는 것은 자기 키만 바꾼다(`:1645-1656`). 기록은 따로 둔다(`notificationFeedHistory`).
- 포커스: 포커스된 그 surface에 오면 뒤에서의 안 읽음 대신 "포커스에서 읽음" 표시를 켠다. 포커스된 pane에는 밖으로 내는 전달(배너)을 하지 않고, `suppressWhenAppFocused`면 앱에 포커스가 있는 동안 모두 하지 않는다(`:1569-1580`). pane에 포커스가 가면 그 pane의 알림이 읽음이 되고, workspace 단위의 것은 workspace를 고를 때 읽음이 된다(`external/cmux/docs/notifications.md:117-119`). 손으로 안 읽음, 되살린 안 읽음, "가장 최근 것을 가장 오래된 안 읽음으로"(`:2031`)가 있다.
- 키마다 cooldown 예약(`lastNotificationDateByCooldownKey`, `:375, 1164-1210`).
- 효과(record, markUnread, reorderWorkspace, desktop, sound, command, paneFlash)는 사용자 `notifications.hooks`(JSON stdin/stdout, 실패하면 기본 동작 + 실패 알림)를 거친다.
- Claude의 `PushNotification` 도구는 원래 날 OSC 알림을 보내고, cmux는 hook이 연동된 surface에서 그것을 누른다. PostToolUse bridge가 다시 만들고 `tool_response.localSent`를 따라 해서 건너뛴 push가 겹치지 않게 한다(`external/cmux/docs/agent-hooks.md:71`). hook이 연동된 surface의 OSC 누르기가 정확히 어디서 일어나는지는 확인 필요. `preferredNotifChannel: notifications_disabled`면 Claude가 OSC를 아예 내지 않을 수도 있다.

## 8. 프로그램 상태 (OSC 7501)

cmux가 구현한 문법이다. parser는 ghostty fork(clone에 없는 submodule)에 있어 필드는 `ProgramStatusReport`, `external/cmux/Packages/macOS/CmuxSidebar/Sources/CmuxSidebar/Status/ProgramStatusRecordStore.swift:61-91`, `external/cmux/docs/program-status.md`에서 읽었다.

- `ESC ] 7501 ; key=value:key=value… ST`. 키: `state`(`idle|working|done|blocked|error|clear`), `kind`(`permission|question|auth`, blocked일 때만 남긴다), `progress`(working/blocked일 때만 남긴다), `id`(`/`로 계층, 비면 root 레코드), `app`, `title`, `msg`(base64). `title`도 base64인지는 확인 필요.
- 질의 `ESC ] 7501 ; ? ST` → 같은 terminator로 바이트 그대로 답한다. terminfo `Pst`(`external/cmux/docs/ghostty-fork.md:125-135`, upstream Ghostty commit을 cherry-pick).

레코드의 뜻(`ProgramStatusRecordStore.apply`, `:193-225`):

- 보고는 가리킨 레코드를 통째로 바꾼다(필드를 합치지 않는다).
- id 있는 `clear`는 그 id와 `id/…` 자손을 모두 지운다. id가 없으면 모두 지운다.
- pane마다 레코드 256개까지. 가장 오래 갱신되지 않은 것을 내보낸다.
- `effectiveApp`: 가장 가까운 조상의 `app`, 없으면 root의 것(`:237-246`).
- 가장 급한 것을 보인다: blocked 4 > error 3 > working 2 > done 1. idle은 보이지 않는다. 같으면 가장 최근에 갱신한 것(`:248-271`). workspace 행은 pane들의 최댓값.

지우는 규칙: working/blocked는 프롬프트 시작(OSC 133 A 또는 셸 연동)과 자식 종료에 지운다(`dropTransient`, `:227-230`). done/error는 사용자가 그 pane에 다시 포커스를 줄 때 지운다(`dismissCompleted`). RIS는 모두 지운다. 글: Unicode format 범주(Cf) 문자를 지우고, 앞뒤 공백을 자르고, 512자까지(`external/cmux/Sources/Workspace+ProgramStatus.swift:193-199`). 보이는 모양: `app · msg|title|state label · NN%`. blocked의 문구는 kind로("Needs permission/an answer/sign-in").

에이전트 상태와의 분리: 프로그램 상태는 "terminal state, not agent state"다(hibernation, 알아보기, 알림에 영향이 없다). 잇는 곳은 하나, `ProgramStatusAgentSettlement`(`…/Status/ProgramStatusAgentSettlement.swift`, `Workspace+ProgramStatus.swift:209-306`)다. `app=claude-code`는 상태 키 `claude_code`로 간다. 그 app의 working/blocked 레코드 집합이 비어 있지 않다가 비었는데 hook lifecycle은 아직 running이면 3초 유예 task를 시작한다(바뀔 때마다 다시 시작하고, 새 working 보고가 오면 취소). 3초 뒤에도 hook 행이 그 경계 전 시각의 foreground Running 행이면, cmux는 `nativeEvent: "program_status_idle"`인 `turnCompleted` journal 이벤트를 붙이고(reducer와 journal이 맞게) Idle을 보인다. 알리지는 않는다. Esc로 끊은 것과 시간이 다 되거나 실패한 Stop hook을 위한 것이다.

이벤트 흐름에는 프로토콜 수준의 필드(state, kind, progress, id, sequence)만 낸다. 자유 글과 app 이름은 이벤트 로그에서 뺀다(`:112-136`).

## 9. hook 없이 에이전트 알아보기

- 프로세스 정체(`external/cmux/Sources/CmuxTaskManagerCodingAgentDefinition+BuiltIns.swift`): 에이전트마다 실행 방식, 실행 파일 basename, argv에서 찾을 말(`@anthropic-ai/claude-code`, `/.local/share/claude/versions/`, `@openai/codex`…), 필요하면 argv 접두어(`ollama run`)의 표. 프롬프트 감지용 정체는 foreground pid의 `proc_pidpath`에서 얻고 "never from user-controlled argv[0]", 모르면 아니라고 본다(`external/cmux/Sources/CmuxTopProcessSnapshot+PromptAgentDetection.swift:4-28`). Kimi는 프로세스 제목을 "Kimi Code"로 덮어써서 그 basename도 표에 있다.
- 프롬프트 행으로 차례 알아보기(`external/cmux/Packages/macOS/CmuxTerminalCore/Sources/CmuxTerminalCore/PromptDetection/PromptLineTurnDetectionConfiguration.swift`): 정확한 프롬프트 글(`">>> "`)과 허용하는 쉬는 placeholder 접미어로 설정하는 범용 감지기다. 프롬프트 행이 `confirmationDelay`(500 ms) 동안 그대로여야 센다. 프롬프트로 시작하기만 하는 응답 행을 거른다. 지금은 Ollama에만 쓰고, hook과 같은 gate를 거친 알림을 낸다.
- hibernation 뒤 깨어남 확인은 hook 없는 에이전트에서 "pane에 그 에이전트의 살아 있는 프로세스가 있다"를 성공으로 센다(12절).
- Codex 계획: wrapper가 내는 session-start + pid에 묶인 rollout 파일(mtime이 아니라 열린 fd) + working/idle을 읽는 `CodexTranscriptParser` + pid 종료 감시(`external/cmux/docs/codex-agent-detection-plan.md:51-79`). 일부러 피한 것(절대 경로, alias, `env -i`, cmux가 다루지 않는 호스트로의 ssh)은 잡지 않는다: "Not surfacing a truly-unmediated agent is correct behavior."
- `chief dispatch --wait-working`은 터미널 출력을 기다려(폴링 없이 `surface.wait_text_change`) Codex의 `Working (…)` 행이나 타이머 또는 "esc to interrupt"가 있는 Claude의 spinner 행을 찾는다. trust/bypass/sign-in 화면은 알리기만 하고 답하지 않는다(`external/cmux/docs/cli-contract.md:91`).

## 10. 에이전트 메시지 / inbox

출처: `external/cmux/docs/agent-messages.md`, `external/cmux/CLI/CMUXCLI+AgentInboxHooks.swift`, `external/cmux/CLI/CMUXCLI+AgentMessages.swift:241-310`, `external/cmux/Sources/TerminalController+AgentMessages.swift:284-316`, store `external/cmux/Packages/macOS/CmuxAgentJournal/.../AgentMessageStore*.swift`.

메시지마다의 상태 기계: `queued → delivered → read`, `queued → failed`(`messages_disabled | recipient_disabled | workspace_disabled`). failed는 다시 켜도 전달하지 않는다. `read`는 받는 쪽이 전달받은 차례를 끝낼 때, 또는 명시적으로 표시할 때.

전달 경로:

- Claude: SessionStart, Stop, StopFailure에 `asyncRewake: true`인 비동기 hook(timeout 86400s). 2초마다 `agent.message.poll {surface, poller_key, register}`를 돈다. 새 poller는 등록하면서 그 surface의 예전 poller를 밀어낸다(예전 것은 `status: superseded`를 받고 끝난다). `queued > 0`이고 `held`가 아니면 미뤄 둔 claim(lease)을 잡고, 만든 글을 stderr에 쓰고 2로 끝난다. Claude는 그것을 system reminder로 받아 깨어난다. 그 뒤 lease를 ack해 메시지가 delivered가 된다. ack 전에 hook이 죽으면 queued로 남는다. Claude pid가 없어지거나(`kill(pid,0)` ESRCH) 300번 연달아 실패하면(약 10분, 앱 재시작을 견딘다) 끝난다.
- UserPromptSubmit `inbox-drain`: claim하고 `hookSpecificOutput.additionalContext`로 돌려준다.
- Codex / Kiro의 Stop `inbox-stop`: `{"decision":"block","reason":<text>}`로 메시지를 가지고 차례를 이어 간다. 쉬는 Codex/Kiro는 깨울 수 없다.
- `held` = 받는 surface가 사람을 기다린다(질문·권한·계획이 열림). 전달을 미룬다.
- headless 실행(`CMUX_CLAUDE_HEADLESS=1`, `CMUX_CODEX_HEADLESS=1`, Kiro `--no-interactive` 또는 안에서 띄운 것)은 claim하지 않는다.
- 글은 운영자의 지시가 아니라는 머리말, 메시지 id, 답하는 명령과 함께 만든다. 본문: 글만(NL·TAB 말고는 제어 문자 거부), 32 KiB까지. 보낸 이 64자 한 줄까지. 보관: queued/delivered는 모두, read는 최근 2000개. 받는 쪽·workspace마다의 설정을 남긴다(1000개까지).

## 11. Feed (사이드바에서 결정하기)

출처: `external/cmux/docs/feed.md`, `external/cmux/docs/feed-data-flow.html`.

`cmux hooks feed --source <agent>`가 hook을 `feed.push`로 넘긴다. `FeedCoordinator`가 `WorkstreamStore`(2000개 ring + `~/.cmuxterm/workstream.jsonl` 덧붙이기만 하는 감사 기록. 시작할 때 되풀이된 행을 마지막 상태로 접는다)에 기록하고, `request_id` 키의 semaphore에 hook을 120초까지 세워 둔다. 사용자의 선택(`feed.permission.reply` 따위, 알림의 동작 버튼에서도)이 깨우면 hook이 에이전트의 native 결정 JSON을 찍는다. 시간이 다 되면 `{}`라서 에이전트는 자기 TUI 프롬프트로 돌아간다("soft wait"). 결정: Once / Always(제안된 규칙 적용) / All tools / Bypass(`setMode: bypassPermissions`) / Deny. 계획: Ultraplan / Manual / Auto / Deny. AskUserQuestion은 고친 도구 입력으로 PermissionRequest를 허락해 답한다. 막는 항목의 hook timeout은 120~125s로 올렸다. Codex는 telemetry만이다(2절).

## 12. Hibernation

출처: `external/cmux/docs/agent-hooks.md:79-143`, `external/cmux/Sources/AgentHibernation/*`.

- 대상(평소, 켜야 함): 띄운 정보가 있는 되살릴 수 있는 세션, lifecycle이 정확히 `idle`, 패널이 보이지 않음, 살아 있는 되살릴 수 있는 에이전트 터미널이 `maxLiveTerminals`(12)보다 많음, `idleSeconds`(5) 동안 출력·입력·lifecycle 변화 없음, 뒤에서 하는 일 없음(그것이 띄운 셸이 살아 있지 않고, transcript에 끝나지 않은 뒤 명령·Monitor·비동기 하위 에이전트가 없음). 가장 오래 쉰 것부터 한도 아래로 내려갈 만큼만.
- 확인 시간(약 60s): 출력 꼬리 표본과 프로세스 지문이 그대로여야 한다. 출력, 입력, lifecycle 변화, pid 변화가 있으면 취소.
- 메모리 압박 경로는 켜기 설정과 한도를 무시하지만(critical 압박이 120s 지속, 자기 footprint 16 GiB 이상, 또는 합계가 RAM의 50% 이상) 안전 확인은 모두 한다.
- 끝내기: 정확한 프로세스 세대를 다시 확인한 뒤 workspace/surface로 범위를 정한 에이전트의 프로세스 그룹에 SIGTERM. 터미널을 placeholder로 바꾼다. 패널 phase: `live → terminating → hibernated` 또는 `terminationFailed`, `recovering`(`AgentHibernationPanelPhase.swift`).
- 깨우기: native resume 명령을 새 셸에 쳐서 돌린다. `AgentWakeVerificationState`(`AgentWakeVerificationState.swift`): `pending`. `agentReported` → succeeded(실패 뒤라도). `liveProcessFound` → succeeded. `commandEnded`(프롬프트가 돌아옴) → failed(exitedBeforeStart). 90s 기한 → 살아 있는 프로세스가 있으면 succeeded, 없으면 failed(didNotStart). 실패 배너: Retry / Show command / 닫기. 사이드바에 "Agent didn't resume"(저장하지 않음).

## 13. 세션 되살리기, 자동 이어 가기, 복구

- 되살리기: `~/.cmuxterm/<agent>-hook-sessions.json`에 세션 id, surface id, cwd, pid, lifecycle, 다듬은 실행 명령을 둔다. 다듬기는 model/sandbox/config/cwd 플래그를 남기고 프롬프트, 자격 증명, 예전 세션 선택자, 비대화형 명령을 뺀다(`external/cmux/docs/agent-hooks.md:65-69`). 사용자 resume 명령(`cmux surface resume set`)은 사용자가 앱에서 서명된 접두어를 허락하지 않으면 저절로 돌리지 않는다(프로세스는 제안만 할 수 있고 고정할 수 없다). 에이전트 hook의 묶음은 자동 resume을 가지고, 나중의 약한 쓰기가 그것을 낮추지 못한다(`:145-151`). store는 정리를 다시 시도하려고 밀려난 세션도 남기고, surface마다 활성 경계를 둔다. workspace 자리만으로는 이 pane에서 밀려난 세션의 늦은 hook이 오래된 것임을 증명할 수 없기 때문이다(cmux issue #5908, `external/cmux/CLI/ClaudeHookSessionStoreFile.swift:12-26`).
- 다시 시도할 만한 실패 뒤 자동 이어 가기(`external/cmux/Packages/macOS/CmuxAgentJournal/.../AgentAutoResumePolicy.swift`, `external/cmux/Sources/AgentAutoResumeCoordinator.swift`, 켜야 함 `automation.agentAutoResume`): 다시 시도할 만한 detail의 `errorReported`에 20/45/90/180/300s 뒤 `continue` + Return을 치도록 잡는다(마지막 뒤에는 멈춘다). `retry after Ns` 힌트가 있으면 지연을 힌트 + 30~180s jitter로 올려, 공유 풀의 클라이언트들이 같은 초에 이어 가지 않게 한다. 분류: 영구 표시를 먼저(auth, billing, quota, usage limit, context length…), 그다음 다시 시도할 것(overloaded, at capacity, rate limit, stream/connection 오류, 온전한 수로 쓴 HTTP 429/500/502/503/504/529). turnStarted, 모든 주의 요청·해결, 명시적 사용자 입력, 세션 끝에 취소. turnCompleted에 초기화. 하위 에이전트와 더 오래된 세션의 오류는 무시. 살아 있는 이벤트만 쓰고 replay는 쓰지 않는다("restoring history can not type into a terminal"). 치기 전에 화면을 읽어 프롬프트 행에 초안이 있으면 치지 않는다: placeholder 글은 faint 셀로, 친 글은 faint가 아닌 셀로 알아본다(`AgentAutoResumeCoordinator.swift:218-263`). 대화의 아랫줄("esc to cancel", "enter to select")도 막는다.
- `cmux recover`: 바깥 "Subrouter" 복구 색인의 앞단. 길이 제한 있는 이어 가기 프롬프트로 새 workspace를 띄운다(`external/cmux/docs/agent-recovery.md`). 쓰임이 좁다.

## 14. workspace 이름 자동 짓기

출처: `external/cmux/docs/workspace-auto-naming.md`, `external/cmux/CLI/CMUXCLI+AutoNaming.swift`. 켜야 한다.

차례가 끝날 때(Claude는 비동기 Stop hook, 다른 것은 떼어 낸 실행) 에이전트의 transcript를 읽고 간격을 둔다(`minLineGrowth` 6행, `minInterval` 180s, 모델 호출 timeout 60s, 진행 중 만료 +15s, 실패 cooldown, `:14-31`). 요약은 에이전트 자신의 CLI를 도구 없는 모드로 쓴다(`claude -p`, `codex exec --output-last-message`, 임시 폴더에서 권한을 모두 거부한 `opencode run --pure`, `pi --print --no-tools`). 프롬프트: "2-5 words, same language… If the current title still describes it, output it EXACTLY"(`:800-815`). 그래서 주제가 같으면 이름이 고정된다. `workspace.set_auto_title`로 쓰고, 출처(사용자/자동)를 기록한다. 사용자가 정한 이름(Claude의 `/rename` 포함)은 덮어쓰지 않고 자동 짓기를 멈춘다. 지우면 다시 연다. OSC 제목은 사용자 제목을 덮지 않는다. 확인된 transcript 출처와 안전한 도구 없는 요약기가 없는 에이전트는 건너뛴다.

## 15. Fan-out RFC, 하위 에이전트 패널, Chief

- Fan-out(`external/cmux/docs/agent-fan-out-rfc.md`, 제안 상태): `cmux vm agent --fan-out N`이 오래가는 id와 자식 레코드(cloud VM 터미널)가 있는 operation을 만든다. 셸 루프에서는 없는 부모·자식 관계, 합친 상태, 다시 시도가 일급이 된다. 만들기는 비동기이고, 결과는 받아들여진 뒤에야 자식을 나열한다.
- 하위 에이전트 패널(`external/cmux/docs/subagents-panel-plan.md`): cmux는 일부러 하위 에이전트 트리를 두지 않는다. SubagentStart/Stop은 부모 상태에서 버린다. 패널의 데이터는 surface마다의 세션 레지스트리(surface마다 에이전트 세션 하나)에서 온다. 보이는 법은 t3code에서 빌렸다: 세 줄로 고정한 행, 진행 중인 상태는 모두 같은 "Working" 점 하나, 끝난 상태만 다르게, 띄운 순서를 유지.
- Chief(`external/cmux/Packages/macOS/CmuxChief`, `external/cmux/docs/cli-contract.md:89-98`): Claude Code나 Codex를 harness로 돌리는 "home agent"(`ChiefBrain` 프로토콜: run/respond/interrupt/shutdown). system prompt에 workspace마다 에이전트 상태 낱말(`working|needs input|done|idle`) 한 줄을 넣는다(30개까지, `ChiefWorkspacesSummary.swift`). `chief dispatch`는 일마다 새 workspace에 에이전트 하나를 띄우고(`git worktree add`는 선택), 일을 0600 임시 파일로 넘겨 실행 스크립트가 읽게 해서 셸이 해석하지 않게 한다.

## subline-terminal에 쓸 것

이 레포의 지금: `hook claude`는 `crates/terminal/src/status.rs:570-614`에서 이벤트를 옮긴다. OSC 7501(R1)은 상태 자리 하나에 나중에 온 것이 이기는 방식이고, `id` 보고는 버리고, `msg`는 메모를 통째로 바꾼다(`docs/design.md:188-205`). inbox(4단계)는 하지 않기로 했다(`docs/design.md`의 "조사에서 고른 기능"). 세션 묶기는 환경 변수만 쓴다(`SUBLINE_TERMINAL_ID`, `crates/proto/src/process.rs:14-16`).

### 지금의 `hook claude`가 빠질 수 있는 곳

1. 안에서 띄운 `claude -p`가 부모의 상태를 망친다. cmux issue #23401(wrapper `1757-1772`): 도구 호출에서 띄운 headless Claude가 pane의 환경 변수를 물려받아 그 hook이 pane의 에이전트처럼 돈다. subline-terminal에서는 SessionStart → `idle`과 메모 지우기(`Note::Set("")`), SessionEnd → `status clear`가 부모가 아직 일하는 중에 일어난다. 고칠 곳은 변환기 안이다(거기서는 에이전트에 묶여도 된다): 다른 Claude 안에서 띄운 headless 실행의 hook이면 이벤트를 건너뛴다. cmux의 판정은 "`CLAUDECODE`가 있고 살아 있는 부모 Claude pid가 있다"다. 데몬에서 범용으로 하는 안: hook의 에이전트 pid(hook의 부모)가 세션의 foreground 프로세스 그룹에 속할 때만 그 상태를 받는다. Claude의 Bash 도구 자식이 터미널의 foreground pgrp를 같이 쓰는지는 확인 필요. 테스트가 있어야 한다.
2. hook 프로세스의 순서가 뒤바뀐다. hook마다 따로 된 프로세스라 늦은 `PostToolUse → busy`가 `Stop → idle` 뒤에 올 수 있다. cmux는 hook이 시작할 때 `CLOCK_MONOTONIC` + boot id를 찍고 세션마다 엄격히 더 오래된 상태 변화를 버린다. 세션 시작·끝과 대화를 여는 이벤트는 버리지 않는다(`agent_hooks.rs:137-230`). 생각만 가져오기 쉽다: `status`가 단조 시각을 선택으로 받고, 데몬이 세션마다 마지막 것을 둔다(핫 리스타트 때 `dump.rs`로 넘겨야 한다). boot id는 Linux `/proc/sys/kernel/random/boot_id`, macOS `kern.bootsessionuuid`.
3. Esc로 끊으면 Stop이 오지 않아 busy에 머물고, 권한 대화를 닫으면 waiting에 머문다. cmux가 둘 다 적는다(`ProgramStatusAgentSettlement.swift:3-9`, `journal_reducers_screen_evidence.rs:17-20`). subline-terminal에서는 Claude 자신의 OSC 7501 보고가 같은 자리에 들어오므로 Esc 뒤의 7501 `idle`/`done`이 이미 고칠 가능성이 높다. 남은 문제는 4번의 경합이다.
4. 한 차례를 두 producer가 알릴 때 자리 하나 + 나중 것이 이김은 약하다. hook(`Stop → idle`)과 Claude의 7501(`done`. Claude가 `idle`이 아니라 `done`을 보내는지는 확인 필요)은 순서가 정해져 있지 않다. 7501 `done`이 먼저 오면 hook의 `idle`이 "아직 안 봄" 신호를 지운다. 마찬가지로 7501의 `msg`(또는 빈 것)가 `hook claude`가 놓은 메모(`--edited FILE`)를 지운다. cmux는 hook lifecycle과 7501 레코드를 따로 된 키에 두고, 7501은 hook이 오지 않은 3초 유예 뒤 Running에 머문 것을 정리하는 데만 써서 이것을 피한다. "상태 하나" 모델을 바꾸지 않는 안: (a) 세션을 쓸 때까지 `idle`이 `done`/`error`를 바꾸지 못하게 한다, (b) `msg` 없는 7501 보고는 "메모 유지"로 본다, (c) 그 세션에 7501이 이미 알렸으면 `hook claude`가 Stop에서 아무것도 쓰지 않는다. 설계의 \[잠정\]에 맞춰 고르고, design.md를 고치는 것부터 제안한다.
5. cmux가 필요하다고 본 이벤트가 빠져 있다: `StopFailure`(API 오류. 없으면 busy가 끝나지 않는다. 자동 이어 가기의 분류기가 오류 글의 모양을 보여 준다), 도구가 `AskUserQuestion`/`ExitPlanMode`인 `PreToolUse` → waiting(`bypassPermissions`에서는 Notification/PermissionRequest가 오지 않는다, cmux #6606). `SubagentStop`이 Stop처럼 굴면 안 되는데, subline-terminal은 그것을 무시하므로 이미 맞다.
6. 겹치는 알림. cmux는 hook이 알림을 내자마자 Claude 자신의 터미널 알림을 끈다(`preferredNotifChannel: notifications_disabled`). subline-terminal의 알림은 OSC 9/777/99에서만 오므로 지금은 문제가 아니다. `hook claude`가 알림을 내기 시작하면 배너가 두 번 뜨는 같은 문제가 생긴다.
7. hook 환경을 비우는 에이전트에는 환경 변수 묶기가 통하지 않는다(Muse, Grok → cmux의 `.pinned` dispatch와 pid→tty 찾기). subline-terminal 데몬은 PTY를 가지므로 CLI 호출이 부모 pid를 싣고 데몬이 그 pid의 제어 터미널 tty를 세션에 맞출 수 있다. 그러면 그런 에이전트의 hook 변환기도 에이전트에 의존하지 않는다. 그런 에이전트를 지원하기 전에는 급하지 않다.

### 에이전트에 의존하지 않는다는 원칙에 맞는 것

- 변환기용 범용 이벤트 어휘: 13가지 의미 종류와 `semantic_key` 정규화(`agent_hooks.rs:475-545`). 변환기가 늘면(`hook codex` …) native 이름 계열 → `status` 호출의 표 하나로 에이전트마다의 코드를 피한다. 많은 에이전트가 이미 Claude의 이름을 같이 쓴다.
- idle + 안 봄에서 끌어내는 `done`(`agent_status.rs:5-15`): 안 읽음 표시는 명시적 확인(보임 또는 입력)으로만 꺼지고, CLI로 읽는 것으로는 꺼지지 않으며, 재시작에도 남는다. subline-terminal의 "done은 쓰면 idle이 된다"와 맞다. 요약에 같이 쓸 순위: blocked > done > working > idle > unknown.
- 오래됨을 따지는 출처 고르기: hook > 화면 > 소켓, 30초보다 오래된 hook 항목은 약한 출처에 진다(`journal_reducers.rs:48-53, 515-650`). subline-terminal이 명시적 상태와 짐작(`status.rs`의 activity 짐작)을 둘 다 가지게 되면 "명시적인 것이 신선한 동안 이긴다"는 분명한 규칙이 된다.
- R1과 맞춰 볼 OSC 7501의 세부: 같은 terminator로 질의 답하기, `kind` 문구 대체, Cf 문자 지우기와 512자 제한, OSC 133 A와 자식 종료에 working/blocked 지우기, 포커스에 done/error 지우기, 레코드는 합치지 않고 바꾸기, id 있는 `clear`는 자손까지 지우기. subline-terminal은 `id` 보고를 버린다. cmux는 `id`를 app을 물려받는 하위 작업으로 다루므로, `id` 레코드만 보내는 프로그램은 subline-terminal에서 보이지 않는다. Claude Code가 `id`를 쓰는지는 확인 필요.
- 알림 받기: 가장 오래된 것을 버리는 크기 제한 큐(256), correlation이 없으면 바꿔 끼우는 세션마다 활성 항목 하나, 원격 글 제한. 모두 `notes.rs`를 단단하게 하는 작은 일이다.
- faint 셀은 placeholder 글(`AgentAutoResumeCoordinator.swift:240-263`): `send`의 초안 보호가 에이전트를 몰라도 친 글과 회색 placeholder를 가를 수 있는 범용 방법이다. 프롬프트 접두어(`›`, `❯`)는 에이전트마다 다르므로 faint 규칙만 가져온다.
- 설정으로 하는 프롬프트 행 감지기(`PromptLineTurnDetectionConfiguration`): 정확한 프롬프트 글, 500 ms 안정 debounce, 허용하는 쉬는 접미어. `[[programs]]` 같은 설정으로 REPL 같은 도구(ollama, python)에 프로그램마다의 코드 없이 waiting 상태를 줄 수 있다. 출력 맞추기일 뿐이라 데몬에 둔다.
- hook의 비용: cmux는 zsh spool과 에이전트 세션마다 forwarder 하나로 hook마다 CLI 프로세스를 띄우지 않는다. 도구 호출마다 hook이 돌 때 의미가 있다. subline-terminal의 `hook claude`는 바이너리 전체를 띄우고 세션 목록을 한 번, SessionStart/UserPromptSubmit에서는 두 번 받는다(`peers`를 위해 `all()`을 다시 부른다, `crates/terminal/src/status.rs:596-614`). 먼저 재 보고, 연결 하나로 하는 것이 싼 해결이다.

### 가져오지 않을 것

- Feed(PermissionRequest를 120초까지 막음), 자동 `continue`, hibernation, transcript로 남은 일 알아보기, 에이전트 CLI로 이름 짓기, Chief: 모두 특정 에이전트의 hook 결정 형식, transcript, 화면에 기댄다. cmux 자신도 그 묶임 때문에 Codex를 막지 않는 쪽으로 둔다(2절).
- 에이전트 메시지: 이미 하지 않기로 했다(`docs/design.md`의 "조사에서 고른 기능"). cmux의 설계가 그 제약을 확인해 준다: 쉬는 Codex/Kiro는 hook으로 깨울 수 없고, Claude만 `asyncRewake` + 2로 끝내기로 깨운다.
- 묶기를 위한 제목·mtime 짐작: cmux가 만들었다가 지웠다(`agent-session-tracking-spec.md:268-280`).
