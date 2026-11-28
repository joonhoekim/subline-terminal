# cmux: 제어 소켓과 CLI

cmux의 control plane은 앱이 여는 Unix 소켓 하나와 그 위의 `cmux` CLI다. 창·workspace·pane·surface 조작, 입력 보내기, 화면 읽기, 알림, 이벤트 흐름, tmux 호환 shim이 모두 이 소켓을 거친다. 확인한 커밋: `dd9d6548`. 이 문서는 [../cmux.md](../cmux.md)의 자세한 짝이다. 앱과 CLI는 GPL-3.0-or-later라 방식만 참고한다. 경로는 모두 subline-terminal 레포 기준(`external/cmux/...`)이고 행 번호는 그 커밋의 것이다.

[../cmux.md](../cmux.md)는 draft guard, `wait_text_change`, 이벤트의 `seq`·`boot_id`·커서, `claude-teams`의 tmux shim, 소켓 접근 모드를 한 줄씩만 다룬다. 여기서는 각각이 실제로 어떻게 돌고 어디서 깨지는지, postcard를 쓰고 핫 리스타트하는 데몬에 무엇을 뜻하는지를 적는다.

이름 주의: `external/cmux/schemas/control-plane/*.schema.json`(`CtlHello`, `hello_ack`, `haveRev`, `minimumSupportedVersion`)은 로컬 제어 소켓이 아니다. iOS·클라우드 릴레이와 디렉터리 프로토콜이다(`external/cmux/docs/cloud-agent-primitives.md`, `external/cmux/workers/presence`). 로컬 소켓에는 JSON schema 파일이 없고, 계약은 `external/cmux/docs/cli-contract.md`, `external/cmux/docs/events.md`, Python v2 클라이언트 `external/cmux/tests_v2/cmux.py`다.

## 명령의 범위

크기: `external/cmux/docs/cli-command-tree.txt`에 `command` 항목이 476개다(하위 명령을 따로 센다). `system.capabilities`는 v2 메서드 495개를 알린다(`external/cmux/Sources/TerminalController+Capabilities.swift` 28~520행). namespace별로 browser 102, vm 73, workspace 66, mobile 42, surface 38, auth 17, terminal 14, notification 14, window 13, agent 13, canvas 12, chief 11, coderouter 10, remote 9, pane 9, automation 7, system 6, feed 6, vault·session·layout 각 5. `events.stream`은 dispatch 전에 처리되고 capabilities 목록에 없다(그 파일에서 grep 0건).

CLI 묶음(`external/cmux/docs/cli-contract.md` 60~268행과 `cmux help <topic>`: start, agents, navigate, inspect, customize, automation, browser, remote, diagnostics):

| 영역 | CLI 명령 | 뒤의 소켓 메서드 |
| --- | --- | --- |
| 소켓 없는 메타 | `help`, `--help`, `version`, `guide`/`--skill`, `docs`, `completion`, `welcome`, `settings path`, `config get/set/doctor`, `socket-status`, `sessions list`, `review`, `chief home/memory`, `local-tmux list/status/...` | 없다. 앱이 떠 있지 않아도 돌아야 한다(`cli-contract.md` 15~26행, 1003행 "No-Socket Help Probes") |
| 알아보기 | `ping`, `capabilities`, `identify`, `rpc <method> [json]`, `tree`, `top`, `memory` | `system.ping/capabilities/identify/tree/top/memory` |
| 창 | `list-windows`, `current-window`, `new/focus/close/resize-window`, `window displays/display` | `window.*`(`window.screenshot`, `window.record.*` 포함) |
| workspace(세션에 가깝다) | `list-workspaces`, `new-workspace [--cwd --command --env --env-file --layout]`, `select/close/rename/current-workspace`, `reorder-workspace(s)`, `workspace-action`, `workspace env/status/...`, `workspace-group ...`, `todo ...`, `layout save/open` | `workspace.*`(create는 idempotency용 `operation_id`를 받는다, 아래 "idempotent 생성") |
| pane·surface | `new-split`, `new-pane`, `new-surface`, `close-surface`, `move-surface`, `split-off`, `reorder-surface`, `drag-surface-to-split`, `focus-pane`, `list-panes`, `list-pane-surfaces`, `tab-action`, `rename-tab`, `canvas ...` | `pane.*`, `surface.*`, `canvas.*` |
| 입력 | `send [--paste] [--force]`, `send-key`, `paste [--submit] [--force]`, `send-panel`, `send-key-panel` | `surface.send_text`, `surface.send_key`, `terminal.paste`. `surface.input_state`가 막는다 |
| 읽기 | `read-screen [--scrollback --lines N --selection]`, `read-selection`, `shot`, `record` | `surface.read_text`, `surface.read_selection`, `surface.wait_text_change`(RPC만, CLI 명령은 없다), `window.screenshot` |
| 알림·사이드바 | `notify`, `list/dismiss/mark-notification-read`, `open-notification`, `jump-to-unread`, `jump-to-last-prompt`, `set/clear/list-status`, `set/clear-progress`, `log/clear-log/list-log`, `sidebar-state`, `pr` | `notification.*`, v1 `set_status` 따위 |
| 셸 연동(내부) | `report_pwd`, `report_git_branch`, `report_pr_action` | `surface.report_pwd/report_git_branch/report_shell_state/report_tty/ports_kick` |
| 에이전트 | `hooks <agent> <event>`, `claude-hook`, `agent message/inbox/messages`, `agent-hibernation`, `surface-resume`, `session restore/move`, `restore`, `fork`, `claude-teams`, `codex-teams`, `omo/omx/omc`, `chief ...` | `agent.*`, `feed.*`, `surface.resume.*`, `session.*` |
| 이벤트·automation | `events [--after --cursor-file --reconnect --name --category --limit --timeout --snapshot]`, `automation list/show/test/enable/disable/logs/reload` | `events.stream`, `automation.*` |
| tmux 호환 | 숨은 `__tmux-compat`와 최상위 `capture-pane`, `resize-pane`, `pipe-pane`, `wait-for`, `swap/break/join-pane`, `next/previous/last-window`, `last-pane`, `find-window`, `clear-history`, `set-hook`, `set/paste/list-buffers`, `respawn-pane`, `display-message`(`cli-contract.md` 699~722행) | 보통의 v2 메서드 |
| 로컬 유지 | `local-tmux start/attach/list/status/detach/close/cleanup`, `tmux attach`, `local-zellij ...` | 거의 없다(tmux·zellij와 직접 말한다) |
| 원격·클라우드 | `ssh`, `mosh`, `ssh-tmux`, `mosh-tmux`, `ssh-session-*`, `vm ...`, `cloud ...`, `remotes`, `vpn` | `workspace.remote.*`, `vm.*` |
| 브라우저 | `browser <60개 넘는 동사>`, 예전의 `open-browser`, `navigate`, ... | `browser.*` |
| 디버그·테스트 | `set-app-focus`, `simulate-app-active`, `simulate-sidebar-drag`, `__sigpipe-*`, `__debug-tmux-compat-env` | `debug.*`, `app.*` |

CLI의 범위는 snapshot 테스트로 고정한다: `cmux __dump-command-tree`의 출력이 `external/cmux/docs/cli-command-tree.txt`와 같아야 한다(`external/cmux/tests/test_cli_command_tree_snapshot.py` 1~6행: "The snapshot is how CLI surface changes stay reviewable"). 테스트는 `CMUX_*`·`CMUXD_*` 환경 변수를 모두 지우고 임시 `HOME`으로 바이너리를 돌려 주변 상태가 섞이지 않게 한다.

## wire 형식: 한 소켓에 v1과 v2

Unix stream 소켓 하나, 줄 단위, 요청과 응답. 두 프로토콜이 같이 쓴다.

- v1: `cmd args...` 글 한 줄, 답도 글(`OK ...`, `ERROR: ...`, 여러 줄 목록).
- v2: 한 줄에 JSON 객체 하나 `{"id":..,"method":"..","params":{..}}`, 답은 `{"id":..,"ok":true,"result":{..}}` 또는 `{"id":..,"ok":false,"error":{"code":..,"message":..,"data":..}}`(`external/cmux/docs/v2-api-migration.md` 37~60행).

가르는 법: 공백이 아닌 첫 바이트가 `{`이면 v2다(`external/cmux/Sources/TerminalController.swift` 3016행, `processCommandUsingSocketExecutionPolicy`). 나머지는 첫 공백에서 잘라 소문자로 바꾼 v1 명령이 된다(3080~3107행). v1 명령은 main actor의 `processCommand` switch에 아직 있다(3114행. `ping auth list_windows ... send send_key read_screen notify ... help` 따위).

이유: v2는 에이전트가 쓰도록 만든 것이고, handle(`window_id`, `workspace_id`, `pane_id`, `surface_id`)로 대상을 가리킨다. v1은 출력을 바꾸지 않고 계속 돌아야 한다(`v2-api-migration.md` 3~16행). CLI는 거의 모두 v2를 쓰고, v1은 셸 연동처럼 자주 부르는 경로와 예전 스크립트를 위해 남았다. 문서의 "Open Questions"(포커스된 대상을 기본으로 할지, id를 꼭 받을지)는 아직 열려 있다(146~149행). 실제로는 모든 메서드가 명시한 id를 받고, CLI 쪽에서 `CMUX_WORKSPACE_ID`·`CMUX_SURFACE_ID`로 채운다.

파서에서 방식으로 참고할 것(`external/cmux/Packages/macOS/CmuxControlSocket/Sources/CmuxControlSocket/Wire/ControlRequestParser.swift`):

- 파싱 오류를 나눈다: `invalidUTF8`, `invalidJSON`, `notAnObject`, `missingMethod(id)`, `unsupportedTargetAlias(id, supplied, canonical)`.
- `unsupportedTargetAlias`는 모든 param 키를 정규화하고(`_`를 빼고 소문자로) 그것이 정식 selector(`workspace_id`, `surface_id`, ...)와 같은데 철자가 다르면(`workspaceId`, `surfaceID`) 정식 이름을 담아 요청을 실패시킨다. "틀린 키를 조용히 무시하고 포커스된 surface에 동작하는" 버그를 막는다.
- CLI는 `method`를 JSON의 첫 키로 쓴다(`Wire/ControlRequestLine.swift`). "so the app can route a request of any size (#21222)". 서버의 줄 읽기는 디코드 없이 최상위 `method` 키를 찾는다(`Server/ControlClientLineReader.swift` 224~290행). 인증 전 읽기는 4 MiB·2초로 제한하지만(`external/cmux/Sources/TerminalController+SocketClientCapability.swift` 53~58행) 보통의 메서드가 앞에 보이면 제한을 푼다. 두 번째 `method` 키는 escape돼 있어도 거부한다.

handle: 응답에는 UUID와 짧은 ref `kind:N`이 같이 온다(`window:1`, `workspace:2`, `surface:7`, `tab:N`은 `surface:N`의 별칭)(`Wire/ControlHandleRegistry.swift`). `--id-format refs|uuids|both`로 출력을 고른다. 겪고 고친 문제: ref가 띄울 때마다 1부터 다시 시작해서, 앱 재시작을 넘어 들고 있던 `surface:7`이 다른 surface를 가리켰다. 고친 법: `ControlHandleOrdinalDefaultsStore`가 kind마다 겹치지 않는 10,000개 묶음을 UserDefaults에 먼저 잡아 두고 발급한다. 업그레이드한 설치는 1,000,000,000부터 시작한다(`external/cmux/Sources/TerminalController+ControlReadSnapshots.swift` 67~150행). "UUID ids remain the durable cross-process identity; short refs now fail closed when carried across app restarts." ref는 성공 경로에서만, payload 순서대로 발급한다. 오류 경로에서 발급하면 뒤의 번호가 모두 밀린다(`external/cmux/Sources/TerminalController.swift` 6455~6470행).

요청 id: CLI는 요청마다 UUID를 만들고 검사한 뒤(128바이트 이하, 제어·서식 문자 없음) 답의 `id`가 다르면 거부한다("Mismatched v2 response id")(`external/cmux/CLI/SocketClient+V2.swift` 118~131행, 200행 근처).

## 실행 lane, 기한, 받아들이기

앱은 AppKit이라 명령 대부분이 main actor의 상태를 건드린다. main thread가 modal이나 긴 작업에 있어도 소켓이 클라이언트를 붙잡아 두면 안 된다.

- 메서드마다 `ControlCommandExecutionPolicy`가 있다(`Wire/ControlCommandExecutionPolicy.swift`, `+ReadPlane.swift`): `.mainActor` 또는 `.socketWorker(mainThreadCallable:)`(`external/cmux/Sources/TerminalController.swift` 1361행). worker lane의 메서드는 파싱과 인코딩을 main 밖에서 하고 꼭 필요한 부분만 main으로 넘긴다. 일부는 답이 효과 뒤에 오도록 일부러 동기로 넘긴다: `surface.report_tty`는 답 전에 적용돼야 다음 `ports_kick`이 surface를 찾는다(1365~1402행). 주석은 notification hook이 설정돼 있으면 `notification.create`가 read-your-write가 아니라고 적는다.
- main actor로 넘기는 일에는 10초 기한이 있다(`external/cmux/Sources/TerminalController+SocketBoundedLanes.swift` 158행). hang 감지기의 8초 샘플보다 길고 CLI의 15초 응답 timeout보다 짧게 골랐다. 결과는 `timeout`이고, 일이 돌기 전에 빠졌으면 `data.retryable` = true, 이미 시작했으면(결과를 모름) false다(207~232행, 300~350행).
- 연결 pool: 동시에 도는 일 32개, 대기 64개, "parked"(사람의 결정을 기다리며 막혀 있는 `feed.push`) 16개, 인증 전 읽기 32개. 15초보다 오래 기다린 일은 버린다. 클라이언트가 이미 포기했고 "running it would only apply stale side effects"이기 때문이다(160~190행). 거절하면 `overloaded`와 `retry_after_ms`, `reason`(`pool_saturated`, `pending_expired`, `preauthorization_saturated`, `accept_buffer_full`, `server_stopping`)을 답한다(`external/cmux/docs/cli-contract.md` 930~950행, `external/cmux/Sources/TerminalController+SocketOverload.swift`).
- 폴링 읽기에만 연결별 token bucket을 둔다(burst 9, 100ms마다 token 하나). 넘으면 `rate_limited`와 `retry_after_ms`(`Server/ControlClientRateLimiter.swift` 20~90행. 대상은 `Wire/ControlCommandExecutionPolicy+ReadPlane.swift` 25행의 `pollingMethods`: `system.top/tree/identify`, `window.list`, `workspace.list`, `surface.list`, `surface.read_text`, ...).
- 읽기 snapshot 캐시: `surface.read_text`의 답은 100ms까지 지난 불변 snapshot에서, `system.top`은 500ms, `system.memory`는 2초까지 줄 수 있다(`external/cmux/Sources/TerminalController+ControlSocketAsync.swift` 683~697행. 저장소는 `Server/ControlReadSnapshotStore.swift`, C11 atomic pointer라 socket worker가 actor로 넘기지 않고 읽는다).

클라이언트 쪽: `sendV2`는 "받아들이기 거절"만 다시 시도한다(`overloaded`는 모든 메서드, `rate_limited`는 폴링 메서드만). `retry_after_ms`를 따르고 전체 기한 하나 안에서 한다. 릴레이를 거친 요청과 이미 돌았을 수 있는 변경 요청은 다시 시도하지 않는다(`external/cmux/CLI/SocketClient+V2.swift` 7~104행). 기본 응답 timeout은 15초, `CMUXTERM_CLI_RESPONSE_TIMEOUT_SEC`로 바꾼다(`external/cmux/CLI/cmux.swift` 3176~3194행). 연결은 0.35초 동안 25ms 간격으로 다시 시도한다(3178~3179행).

이유: issue #13369. main thread가 멈추면 연결이 걸려 있거나 `EPIPE`로 끝났다. "Every accepted connection gets a real reply"(`cli-contract.md` 932~935행).

## 소켓 자리, 찾기, 남은 소켓 파일

서버: 기본 경로는 `~/.local/state/cmux/cmux.sock`이다. 에이전트 hook이 TCC로 보호된 데이터에 닿지 않도록 `~/Library/Application Support`에서 옮겼다(issue #5146, `external/cmux/CLI/CLISocketPathResolver.swift` 526~535행). bundle id마다 다른 경로가 있다: `/tmp/cmux-nightly.sock`, `-rc`, `-staging`, `-debug`, 태그를 단 개발 build는 따로(134~139행). listener(`external/cmux/Packages/macOS/CmuxControlSocket/Sources/CmuxControlSocket/Server/SocketControlServer*.swift`):

- 옆의 lock 파일(일반 파일, 링크 하나, 우리 소유, `O_NOFOLLOW`)에 advisory `flock`을 걸어 주인을 정한다. lock이 비어 있고 liveness probe가 실패하면 남은 소켓을 바꿔도 된다(`Transport/SocketTransport+PathLock.swift` 13~23행, 116~120행).
- 정해진 경로에 bind가 실패하면 사용자별 경로 `cmux-<uid>.sock`으로 간다(`Policy/SocketListenerPolicy.swift`, README).
- 부모 폴더를 감시해서 소켓 파일이 지워지면 listener를 다시 띄운다(`Server/SocketControlServer+PathMonitor.swift` 5~14행).
- accept 실패는 5초까지 backoff한 뒤 telemetry 이벤트와 함께 다시 건다(README "Accept-source recovery").
- 소켓 파일 모드: `allowAll`일 때만 `0o666`, 아니면 `0o600`(`external/cmux/Packages/macOS/CmuxSettings/Sources/CmuxSettings/SocketControl/SocketControlMode+SocketControl.swift` 5~12행). 모드를 바꿀 때는 비공개 임시 폴더에 hard link를 만들어 chmod한다. Darwin은 listen 중인 descriptor에 `fchmod`를 거부한다(`Transport/SocketPathPermissions.swift`).
- bind 뒤에 "마지막 소켓 경로" 표시 파일을 쓴다(state 폴더와 예전의 `/tmp` 사본).

CLI의 찾기(`external/cmux/CLI/CLISocketPathResolver.swift`):

- 우선순위: `--socket` > `CMUX_SOCKET_PATH` > `CMUX_SOCKET`(deprecated. 두 환경 변수가 다 있고 값이 다르면 실패한다, `cli-contract.md` 51~55행) > 암묵 경로.
- 명시한 경로는 그대로 쓰고 probe하거나 다른 데로 돌리지 않는다(241~257행).
- 암묵 경로: 후보 목록(자기 variant의 기본, 안정 build의 기본, 자기와 안정 bundle의 표시 파일, 예전 `/tmp`와 uid별 별칭) 중 `canConnect`를 통과한 첫 것을 쓴다(271~313행). `canConnect` = `lstat`이 우리 uid 소유의 소켓이라 하고 **그리고** non-blocking connect가 성공한다(373~403행). "A stale socket file is never handed to the client."
- 표시 파일은 일반 파일, 우리 소유, `st_nlink == 1`, 크기 제한 안일 때만 읽는다(406~427행).
- 디버그 build 전용 `CMUX_TEST_ISOLATED_SOCKET_DISCOVERY`는 찾기를 state 폴더로 제한한다. 임시 `HOME`의 테스트가 `/tmp` 별칭으로 진짜 앱에 붙지 않게 한다(149~154행).
- 앱을 띄울 수 있는 명령은 앱이 bind할 때까지 기다린다(`external/cmux/CLI/SocketClient+StartupWait.swift`): 시도마다 경로를 다시 풀고, vnode 알림으로 깨고, backoff하고, 영구적인 충돌은 바로 알린다. 오류 글은 "cmux app did not start in time (socket not found at …)".

## CLI와 앱의 버전 차이

제어 소켓에는 **버전 handshake가 없다**. 앱은 `system.identify`에 `app`(`cmux`/`cmux-next`), `version`, `build`, `app_cli_path`, `app_bundle_path`, `socket_path`를 답한다(`external/cmux/Sources/TerminalController.swift` 3751~3855행, 3829행 주석: "Lets a CLI from another build explain an unknown method").

차이는 나중에 안다: 잡지 않은 `method_not_found`를 찍기 직전에 `CLIVersionSkew.diagnose`가 `system.identify`를 부르고(2초 timeout) 오류를 바꿔 쓴다(`external/cmux/CLI/CLIVersionSkew+Diagnose.swift`, `external/cmux/CLI/CLIVersionSkew.swift`):

- identify가 그 메서드를 나열하면 원래 오류 그대로.
- 소켓에 다른 제품이 있으면 "This socket belongs to cmux-next, which has its own CLI. Run <its cli>…".
- 앱이 더 새것이면 "This CLI is older than the app. Run the app's CLI, <path>, or remove the older cmux from PATH."
- 앱이 더 오래됐으면(또는 identify에 `version`이 없으면) "Quit and reopen cmux to finish an installed update".
- 모르면 "Compare in About cmux".
- 순서는 short version으로 비교하고, 두 build가 모두 점으로 이은 숫자일 때만 build 번호로 비교한다(`versionOrder`, 229~252행). "an unknown build never invents a skew".

있을 수도 없을 수도 있는 메서드를 쓰는 쪽은 `method_not_found`를 먼저 잡는다(기능 감지). 예: `surface.input_state`가 없으면 draft guard가 조용히 건너뛴다(아래 "입력"). `system.capabilities`는 메서드 목록이다. 릴레이로 온 호출에는 릴레이가 허락한 부분만 주고 소켓 경로는 주지 않는다("A capability name is discovery, never a grant", `external/cmux/Sources/TerminalController+Capabilities.swift` 7~17행).

이유: 앱 bundle은 디스크에서 갱신되는데 예전 프로세스는 계속 돈다. PATH 앞쪽에 예전 `cmux`가 있을 수 있다. 한 기계에 제품이 여럿 있다.

## 인증과 접근 모드

모드(`external/cmux/Packages/macOS/CmuxSettings/Sources/CmuxSettings/Values/SocketControlMode.swift`): `off`, `cmuxOnly`(앱의 기본), `automation`, `password`, `allowAll`.

각 모드를 지키는 법(`external/cmux/Packages/macOS/CmuxControlSocket/Sources/CmuxControlSocket/Transport/SocketClientAuthorization.swift`, `external/cmux/Sources/TerminalController+SocketClientCapability.swift` 91~260행에서 부른다):

- 연결마다 상대를 안다: `LOCAL_PEERPID`, `LOCAL_PEERTOKEN`(audit token), 같은 UID인지(`Transport/SocketTransport+Peer.swift` 16~80행). 같은 UID는 파일 권한을 믿지 않고 **명령마다** 확인한다. "so restrictive modes fail closed if a permission change cannot be applied to the filesystem entry of an already running listener".
- `cmuxOnly`: 상대 PID가 앱 프로세스의 자손이어야 한다(`isDescendant`, `external/cmux/Sources/TerminalController.swift` 1134행). **또는** 같은 UID의 상대가 줄을 `_cmux_capability_v1 <cap> <command>`로 감싸고 그 capability가 맞아야 한다. capability는 cmux가 만든 모든 터미널에 `CMUX_SOCKET_CAPABILITY`로 넣고, CLI가 모든 명령을 그것으로 감싼다(`external/cmux/CLI/CMUXCLI+SocketClientCapability.swift`). capability = `v1.<nonce>.<HMAC-SHA256(key, "cmux.socket-capability.token.v1\0"+nonce)>`. key는 bundle id별 Keychain 비밀에서 얻는다(debug·staging은 그때그때)(`Transport/SocketClientCapabilityAuthority.swift`). 전달용 `v2.<expiry>.…`는 4시간 5분 뒤 만료된다. doc comment의 이유: capability는 "the runtime seam for terminals whose process trees are later reparented by a multiplexer"다. tmux·nohup·launchd가 부모를 바꾸면 조상 확인이 깨진다.
- `cmuxOnly`에서 자손이 아닌 상대는 인증 전 제한(4 MiB, 2초)으로 읽고 동시에 32개까지(81~89행).
- `automation`·`password`: 같은 UID가 필요하다. `password`는 다른 명령 전에 `auth`(v1)나 `auth.login` 같은 v2 호출이 더 필요하다(`authResponseIfNeeded`, 904~928행). 연결은 인증에 쓴 비밀번호의 fingerprint를 갖고 명령마다 다시 확인한다. 비밀번호 파일을 바꾸면 이벤트 흐름을 포함해 살아 있는 연결이 끊긴다(`Model/SocketPasswordAuthorization.swift`, 테스트 `SocketPasswordAuthorizationTests.swift` 8~60행).
- `allowAll`: 누구나, 소켓 `0o666`. 그래도 `browser.repl.*`는 모든 모드에서 같은 UID만(`admitsMethod`, `sameUserOnlyMethods`).
- 정책이 바뀌면 인증 *generation*을 올린다. 읽기 루프는 줄마다 받아들이기 전과 후에 `isConnectionAuthorizationCurrent(generation)`을 확인하고, 이벤트 흐름은 그것을 폴링한다. 모드를 바꾸면 있던 연결이 끊긴다(`external/cmux/Sources/TerminalController.swift` 2510~2575행).
- automation envelope: 명령 앞에 base64 `{rule_id, chain}` origin을 붙일 수 있지만 자손만 붙일 수 있다("Same-UID clients are authorized for ordinary automation RPCs, but cannot forge a rule chain", 2577~2585행. 파서는 `external/cmux/Sources/TerminalController+Automation.swift` 22~48행).
- `cmux socket-status`는 연결하지 않고 실제 모드를 알리며, `live_enforcement: not_observed`라고 사실대로 적는다(`cli-contract.md` 77행).

CodeRouter handoff(`coderouter.handoff.arm/begin/complete`)는 audit token과 코드 서명을 확인하는 별도의 challenge-response다. 여기 범위 밖이고, bearer 권한을 만드는 유일한 경로이며 정확한 바이트의 frame(trim 없음)을 요구한다는 것만 적는다(2525~2540행).

## 포커스를 뺏지 않기

소켓·CLI 명령은 목적이 포커스가 아니면 앱을 앞으로 올리거나 앱 안의 포커스를 옮기지 않는다(`external/cmux/docs/socket-focus-steal-audit.todo.md`).

- 포커스가 목적인 명령의 허용 목록: v1 `focus_window select_workspace focus_surface focus_pane ...`, v2 `window.focus workspace.select workspace.next/previous/last surface.focus pane.focus pane.last browser.focus* ...`(`socket-focus-steal-audit.todo.md` 22~50행). 그리고 `focus: true` param을 명시한 메서드(`commandHasFocusIntent`, `external/cmux/Sources/TerminalController.swift` 434~445행).
- `withSocketCommandPolicy`가 명령이 도는 동안 thread-local 포커스 허용 stack에 bool을 하나 쌓는다(848~880행). async lane은 그것을 `@TaskLocal`로 들고 worker·main thread에서 다시 건다(`external/cmux/Sources/TerminalController+SocketBoundedLanes.swift` 16~28행). 모델 코드는 `v2FocusAllowed()`·`v2MaybeSelectWorkspace`를 부르고, stack 맨 위가 false면 아무것도 하지 않는다(788~805행). `AppDelegate.focusMainWindow/createMainWindow`는 소켓 명령이 stack에 있으면 `NSApp.activate`를 하지 않는다(`shouldSuppressSocketCommandActivation`, 772행).
- automation은 기본으로 포커스를 건드리지 않는다. automation이 포커스 메서드를 부르면 `focus_suppressed`를 받는다(`focusSuppressionResponse`, 448~470행). action에 `allow_focus: true`가 있으면 예외.
- 무언가를 여는 CLI 명령: `--focus/--no-focus`, 환경 변수 `CMUX_FOCUS_NEW=1/0`, 둘 다 없으면 stdin과 stdout이 TTY이고 **그리고** 코딩 에이전트의 환경이 아닐 때만 포커스한다(`CMUX_AGENT_LAUNCH_KIND`가 에이전트 13종 중 하나, 또는 `CODEX_CI`, `CODEX_THREAD_ID`, ...가 있으면 에이전트)(`external/cmux/CLI/cmux.swift` 5256~5310행). 도움말: "focus when run interactively, stay in the background when run by an agent or script."

이유: 에이전트가 CLI를 쉴 새 없이 부른다. 부수 효과로 포커스가 바뀌면 사람이 치던 키보드를 가져간다.

## 입력: send, paste, draft guard

send와 paste:

- `cmux send TEXT` → `surface.send_text`, 키 입력으로 친다. CLI가 escape `\n`→CR, `\r`→CR, `\t`→TAB을 바꾼다(`external/cmux/CLI/cmux.swift` 23902~23907행). 줄바꿈이 든 4096 UTF-8 바이트 넘는 글이면 stderr에 `--paste`를 쓰라는 안내를 찍는다(`external/cmux/CLI/CMUXCLI+Paste.swift` 385~400행).
- `cmux paste` / `send --paste` → `terminal.paste`, Cmd+V와 같은 경로다. 글은 그대로 가고, 모드 2004가 켜져 있으면 Ghostty가 bracketed paste로 감싸고, 아니면 줄바꿈이 CR이 된다. 위험한 제어 문자(ESC, NUL, BS, DEL, ^C, ^U, ^W, ^Z, ...)는 공백이 된다(`CMUXCLI+Paste.swift` 63~75행). `--submit`은 `submit_key: "return"`을 보내고, 앱이 에이전트에 맞는 제출 키를 고른다(예: 여러 줄 Claude Code 프롬프트에는 Ctrl+Enter). 제출이 안 됐으면 경고만 한다: "a caller that retried would paste it twice".
- 인자 정리: 모르는 `-x` 플래그는 붙이지 않고 오류로 한다("Everything here lands in an agent prompt"). `-`로 시작하는 글은 `--` 뒤에 둔다. `--force`·`--paste`는 글 앞에 있을 때만 플래그다(16~60행, 300~385행). stdin은 소켓에 연결하기 전에 다 읽는다.

draft guard(`external/cmux/Sources/TerminalController+SurfaceInputState.swift`, `external/cmux/Packages/macOS/CMUXAgentLaunch/Sources/CMUXAgentLaunch/AgentPromptInputState.swift`, `external/cmux/CLI/CMUXCLI+Paste.swift` 325~380행):

- `surface.input_state`는 스크롤한 viewport가 아니라 활성 화면을 읽는다("a human scrolled up in the pane still has their draft at the bottom"). render grid export로 span마다 faint 표시를 받는다.
- 판별: Claude Code의 입력 행은 `❯` + U+00A0(no-break space)다. transcript의 지난 프롬프트는 보통 공백을 써서 이것으로 지금의 행을 가른다. Codex는 `›` + 공백과 faint placeholder다. 글리프 뒤에 faint가 아닌 글이 있으면 draft다. 대화창은 "Esc to cancel"·"Press enter to continue" 같은 키 안내가 비어 있지 않은 아래쪽 6행 안에 있을 때이고, 입력 행이 화면에 있으면 그 아래에 있을 때만이다(`AgentPromptInputState.swift` 42~69행).
- 답: `state`(`empty|draft|dialog|unknown`), `draft_length`(글 자체는 주지 않는다), `agent`, `lifecycle`, `waiting_on_human`, `blocks_typing`. surface에서 에이전트가 도는 것을 알 때만(hook이 lifecycle을 알렸을 때) 막는다. 같은 글리프가 다른 프로그램의 출력에도 나오기 때문이다. `waiting_on_human`은 참고용이다. "can stay set after an interrupt or an API error, when typing is how to recover".
- CLI: 글 쓰기는 `blocks_typing`이면 거절한다. 키 쓰기(그리고 CR/LF만 든 `send`)는 대화창이 열려 있을 때만 거절해서, `send "text"` 다음 `send-key enter`가 된다(`terminalInputWriteKind`, 300~303행). 거절하면 아무것도 쓰지 않고 0이 아닌 값으로 끝나며, 다시 하거나 `--force`를 쓰라고 알린다.
- **실패하면 통과시킨다**: `surface.input_state`가 오류면(예전 앱, `cmux ssh` 릴레이) 쓰기를 그대로 한다(333~339행).
- 경합: 확인과 쓰기는 같은 연결의 다른 요청 둘이라, 그 사이에 사람이 친 키는 잡지 못한다. 그 틈을 막는 코드는 없다(코드를 읽고 판단한 것, 확인 필요).

## 읽기: read_text, read_selection, wait_text_change

`surface.read_text`(`external/cmux/Sources/TerminalController.swift` 6286~6515행):

- param: selector, `scrollback`(bool), `lines`(scrollback을 뜻한다, 0보다 커야 한다). 답은 `text`, `base64`(같은 글, 바이트 그대로 옮기기용), id와 ref.
- scrollback 없이는 viewport. scrollback이 있으면 후보가 둘이다(Ghostty의 "screen" dump, history와 활성 화면을 합친 것). 각각을 `lines`만큼 끝에서 자르고 행이 더 많은 것(같으면 바이트가 더 많은 것)을 쓴다(`terminalTextPayload`, 6122~6170행). 글만, 속성은 없다.
- 한 번도 보이지 않은 workspace의 터미널에는 libghostty surface가 없다. 읽기가 그것을 띄우고 2초까지 기다린다(`readTextSurfaceStartWait`, 6207~6230행). hibernation 중인 터미널은 `data`에 `wake_command`를 담아 `surface_unavailable`로 답한다.
- main actor 부분은 날 snapshot만 잡고, 서식은 main 밖에서 만든다.

`surface.read_selection`: 터미널·파일 미리보기·markdown·브라우저가 한 모양이다(`has_selection, kind, text, base64, file_path?, line_range?, url?`). 1 MiB 제한, 비밀번호 칸은 주지 않는다, 선택이 없으면 `has_selection: false`로 성공(`external/cmux/docs/cli-contract.md` 345~410행).

`surface.wait_text_change`(`external/cmux/Sources/TerminalController+SurfaceWaitTextChange.swift`, `external/cmux/Packages/macOS/CmuxControlSocket/Sources/CmuxControlSocket/Wire/SurfaceTextChangeWaitRequest.swift`):

- `read_text`의 param과 `after_revision`, `timeout_ms`(0~600000, 기본 30000)를 받는다.
- `revision` = 읽은 글의 SHA-256 앞 16바이트, hex. 그래서 **세는 값이 아니라 내용의 hash다**: 글을 그대로 두는 출력(두 읽기 사이에 spinner가 같은 frame으로 돌아옴)은 바뀜이 아니고, 두 읽기 사이의 A→B→A도 보이지 않는다.
- `after_revision`이 없으면 바로 답한다(처음 revision을 얻는 법).
- 루프: surface의 PTY 바이트 tee를 먼저 구독하고 *그다음* 다시 읽는다(마지막 읽기와 구독 사이의 출력도 센다). 출력 chunk마다 다음 Ghostty tick을 기다리고(tee는 Ghostty가 파싱하기 전에 바이트를 본다) 다시 읽는다. task group에서 기한과 경합시킨다. 흐름이 끝나면(surface가 닫혔거나 reader가 뒤처짐) 다시 구독한다. "Nothing polls on a timer; the only clock is the caller's deadline."
- `wake_command` 없는 `surface_unavailable`(터미널이 아직 안 뜸)이면 계속 기다리고, 다른 오류면 끝낸다. timeout의 마지막 답은 `changed: false`.
- `cmux ssh` 릴레이 허용 목록에 없다. CLI 명령은 없다. `cmux rpc`로 쓰고, 안에서는 `chief dispatch --wait-working`이 `timeout_ms = 남은 시간`, 클라이언트 응답 timeout은 남은 시간 + 10초로 돌린다("Leave the app room to answer at its own deadline", `external/cmux/CLI/CMUXCLI+ChiefDispatch.swift` 172~215행).

다른 기다리기:

- `wait-for NAME [-S]`(tmux 호환): 사용자별 비공개 폴더에 channel마다 표시 파일 하나. `-S`가 만들고 기다리는 쪽이 지운다. 그래서 기다리기 전에 보낸 신호도 깨운다. 이름은 base64url로 바꿔 다른 이름이 같은 파일이 되지 않게 한다. `openat` + `O_NOFOLLOW` + 소유자 확인. `-L/-U` lock 파일이 옆에 있다(`external/cmux/CLI/TmuxWaitForSignal.swift`). 소켓을 쓰지 않는다.
- `vm terminal wait --pattern REGEX`(클라우드만)와 `browser wait`(selector/text/url/load/JS).
- `events --name X --limit 1 --timeout S`가 "이벤트 하나 기다리기"가 된다.

chief dispatch의 띄우기(관련, `external/cmux/docs/cli-contract.md` 91행): 할 일의 글을 새 비공개 임시 폴더의 0600 파일에 쓴다. 새 터미널에는 ` /bin/sh '<dir>/launch.sh'`만 친다. 그 스크립트가 글을 읽고 폴더를 지운 뒤 글을 argv 한 개로 해서 에이전트를 `exec`한다. "so quotes, `$` and newlines are never shell-parsed". 앞의 공백은 셸 history에 남지 않게 한다.

## idempotent 생성

`workspace.create`는 선택 `operation_id`(UUID)를 받는다. 만들기 전에 찾는다: 그 id의 살아 있는 workspace가 있으면 그것을 돌려준다. 끝난(닫힌) 것이면 `already_completed`. 없으면 workspace가 시작하기 *전에* 받아들였다는 기록을 디스크에 남기고, 그다음에 workspace를 만든다(`external/cmux/Sources/TerminalController+WorkspaceCreatePreparation.swift` 22~60행, 170~190행. 캐시와 파일 저장소는 `TerminalController+WorkspaceCreateIdempotency*.swift`, 약 730행). 시작 전에 실패하면 기록을 지워 클라이언트가 다시 할 수 있다. 예전 build에서 되살린 workspace는 디스크 업그레이드가 실패하면 메모리에 tombstone을 두어 프로세스가 여전히 fail closed한다. 이유: 모바일·릴레이 클라이언트는 불안정한 연결에서 다시 시도한다. 다시 시도해도 workspace가 둘이 되면 안 된다.

## 이벤트 흐름

프로토콜(`external/cmux/docs/events.md`): `{"method":"events.stream","params":{"after_seq":N,"names":[..],"categories":[..],"include_heartbeats":true}}`가 연결을 가져간다(그 뒤로 명령을 받지 않는다). frame: `ack`(`boot_id`, `subscription_id`, `heartbeat_interval_seconds: 15`, `replay_count`, `resume{after_seq, requested_after_seq, oldest_seq, latest_seq, next_seq, gap, gap_reason?, restore_gap, restore_pending?}`, 되돌려 보낸 필터), 다시 보내는 이벤트, 그다음 새 이벤트와 `heartbeat` frame(`seq` 없음, `latest_seq`를 담는다). 이벤트 envelope: `type, protocol:"cmux-events", version:1, boot_id, seq, id = "<boot_id>-<seq>", name, category, source, occurred_at, workspace_id, surface_id, pane_id, window_id, payload, automation_origin?`.

제한(`external/cmux/Sources/CmuxEventBus.swift` 257~267행): 메모리에 이벤트 4,096개. 인코드한 이벤트 하나에 16 KiB(넘으면 payload를 바꾸고 `payload_truncated: true`). 구독자마다 대기 1,024개, 넘으면 `slow_consumer`로 구독을 닫는다. payload 정리기는 문자열 8 KiB, 배열·객체 256개, 깊이 12로 자른다. 디스크 기록 `~/.cmuxterm/events.jsonl`은 16 MiB, rotation 한 번(`.1`). 쓰기는 1,024줄 queue 뒤에서 모아 하고, back pressure가 걸리면 디스크에만 갈 가장 오래된 줄을 버린다(`external/cmux/Sources/CmuxEventLogWriter.swift`).

이벤트의 출처는 둘이다. 모델 lifecycle 이벤트(`source: "window.lifecycle"` 따위)는 모델에서 내므로 UI, CLI, 단축키, 복원, AppKit 키 변화를 모두 덮는다. 소켓에서 나온 이벤트는 성공한 답 *뒤에* 요청과 응답을 이벤트로 옮겨 만들고(`CmuxSocketEventMapper.publish`, `external/cmux/Sources/TerminalController.swift` 2682행에서 부른다), 모델 이벤트가 없는 효과에만 쓴다. `events.stream`과 CodeRouter handoff는 이벤트를 내지 않는다.

유지: 문서와 코드가 다르다. `events.md`는 `seq`가 "process-local"이고 재시작하면 `boot_id`가 바뀌어 예전 커서는 빈틈이라고 적는다. 코드는 더 나간다(읽은 것이고 돌려 보지는 않았다, 확인 필요):

- `seq`는 파일에 남긴 최고값 `events.jsonl.seq`에서 `flock` 아래 256개 묶음으로 잡아 나눈다(`external/cmux/Sources/CmuxEventSequenceStore.swift`). 그래서 `seq`는 앱 재시작을 넘어 계속 커진다.
- 띄울 때 bus가 `events.jsonl.1` + `events.jsonl`에서 보관 범위를 되살린다(`loadPersistedEvents`, `CmuxEventBus.swift` 717~815행). 깨진 줄은 `restore_gap`. 겹치는 seq(예전 build의 것)는 새로 잡은 범위로 다시 번호를 매기고 `legacy_seq`를 남기며 파일을 다시 쓴다. `nextSequence = max(highest, 파일의 최고값) + 1`.
- 되살리는 동안 publish는 queue에 쌓이고, 구독자는 `gap: true, gap_reason: "durable event restore is still in progress", restore_pending: true`인 ack를 받는다. 끝나면 요청한 replay를 받는다(471~512행, 575~636행).
- 되살린 뒤의 빈틈 규칙(528~537행): 커서가 보관한 가장 오래된 것보다 앞이면 빈틈("older than the retained in-memory event log"). 커서가 마지막보다 뒤면 빈틈("newer than this cmux process; cmux probably restarted", 곧 seq 파일을 잃은 경우). 재시작 뒤에도 범위 안의 커서는 빈틈 없이 다시 받는다. 다시 보낸 이벤트는 쓸 때의 `boot_id`를 가지므로 이벤트의 `boot_id`가 ack의 것과 다를 수 있다.
- 결과: `boot_id`는 지금 쓴 프로세스를 가리키고, 이어짐은 `seq`와 gap 표시가 맡는다. `boot_id`가 바뀐 것만으로 빈틈으로 보는 클라이언트가 아직 있는지는 확인 필요. 배포된 CLI는 `boot_id`를 보지 않는다.

CLI(`external/cmux/CLI/CMUXCLI+Events.swift` 23~180행): 새 연결을 열어 인증하고 `after_seq = lastSeq`로 `events.stream`을 보낸다. frame을 NDJSON으로 찍는다. `--cursor-file`은 시작할 때 읽고 **이벤트를 찍을 때마다** atomic하게 다시 쓴다(`writeEventCursor`, 286~293행). `--reconnect`는 일시적 실패(`EventStreamFailure.isTransient`로 가른다)를 1초 이하로 쉬며 다시 시도한다. `--timeout`은 monotonic clock을 써서 NTP 조정이 기한을 당기거나 늘리지 않는다. `--snapshot`은 ack(지금의 `latest_seq`)만 찍고 끝낸다.

- 스스로의 계약과 어긋나는 점: `events.md`는 "Persist each event's `seq` only after your side effect succeeds"라고 적지만, CLI는 찍을 때, 곧 pipe 뒤의 소비자가 처리하기 전에 커서를 쓴다. CLI가 찍은 뒤 소비자가 죽으면 이어 받을 때 그 이벤트를 잃는다. 조심하는 소비자는 자기 커서를 따로 둬야 한다.

개인정보: `surface.input_sent`, `browser.input`, 알림 글, 프롬프트 글은 길이만 남긴다(`redacted_fields`, `*_length`). `program_status.changed`는 프로토콜의 안전한 필드만 담는다. 소비자에게 동의 없이 흐름을 밖으로 넘기지 말라고 적는다(`events.md` "Privacy"). 큰 snapshot(`program_status.changed`)은 `snapshot_id/index/count`로 나눠 보내고, 빈틈이나 `slow_consumer`가 오면 덜 받은 조각을 버린다.

extension sidebar의 방식(`events.md`): `extension.sidebar.snapshot`으로 시작하고, `events --category workspace --category notification --category sidebar --reconnect`를 돌려 받은 `seq`부터 상태를 줄여 간다. `gap: true`일 때 일반적으로 권하는 "snapshot 다음 tail" 계약이 이것이다.

## automation

`~/.cmuxterm/automations.json`, `version: 1`. 규칙은 `{id, when{event|category, * 접두·접미}, where{payload 조건: equals/contains/prefix/suffix/in/not}, rate_limit(기본 초당 1), then[actions]}`(`external/cmux/docs/automations.md`). action: `notify`, `rpc`(보통의 dispatcher로 아무 v2 메서드, `allow_focus`가 없으면 포커스 막음), `run`(소유한 process group에서 `/bin/sh -c`, 기본 60초, 300초까지, 이벤트는 `CMUX_AUTOMATION_EVENT_JSON`, 규칙 id와 chain은 환경 변수), `webhook`(인증 header는 HTTPS에서만, 다른 origin으로 redirect하면 뺀다). 루프 막기: action이 도는 동안 난 이벤트는 `automation_origin{rule_id, chain, depth}`를 갖고, 이미 chain에 든 규칙은 건너뛴다. CLI를 부르는 `run` action은 `CMUX_AUTOMATION_RULE_ID`를 받고 CLI가 그것을 `automation_origin`으로 넘긴다(`external/cmux/CLI/SocketClient+V2.swift` 150~153행). 서버는 자손에게서 온 것만 받는다(위 "인증과 접근 모드"). `automation test`는 rate limit의 부수 효과가 없는 dry run이다. `show`·`test`는 인증 정보처럼 보이는 필드를 가린다. 엔진은 `external/cmux/Sources/AutomationEngine.swift`, `AutomationRule.swift`, `AutomationWebhookPolicy.swift`.

## tmux 호환 shim

띄우기(`claude-teams`, `external/cmux/CLI/cmux.swift` 27269~27355행. 환경은 `configureTmuxCompatEnvironment`, 27038~27100행):

- cmux 터미널 안에서 돌아야 한다(소켓에서 받은 workspace·surface·pane id로 검사한 `TmuxCompatLaunchContext`. `external/cmux/CLI/CMUXCLI+TmuxCompatLaunchContext.swift` 180~212행이 그것으로 `CMUX_*` id를 정리하고 물려받은 별칭을 버린다).
- surface마다 shim 폴더를 만들어 `tmux` bash 스크립트를 두고 `PATH` 앞에 넣는다. 스크립트는 `$CMUX_CLAUDE_TEAMS_CMUX_BIN`이 있으면 `__tmux-compat "$@"`로 `exec`한다. 없으면 `PATH`에서 자기 폴더를 빼고(모든 철자, `cd -P`로 푼 것까지) 진짜 tmux를 exec한다. 그래서 띄운 범위 밖에서는 shim이 없는 것과 같다(215~240행). `tmux -V`는 소켓 없이 그 자리에서 답한다(`external/cmux/CLI/cmux.swift` 28979~28989행).
- `TMUX=/tmp/cmux-claude-teams/<workspace>,<window>,<paneToken>`, `TMUX_PANE=%<hash>`, `TERM=screen-256color`(`CMUX_CLAUDE_TEAMS_TERM`로 바꾼다)를 꾸미고, `TERM_PROGRAM`을 지우고, `CMUX_SOCKET_PATH`(명시했으면 비밀번호도)를 둔다. 그다음 `claude`(설정의 경로나 PATH에서 찾는다, 번들한 사본은 쓰지 않는다)를 teammate 인자로 `execv`한다.
- `omo`·`omx`·`omc`(oh-my-* wrapper)도 같은 방식이고, `codex-teams`는 app-server를 쓰는 별도 경로다.

옮기기(`runClaudeTeamsTmuxCompat`, `external/cmux/CLI/cmux.swift` 29884~30460행. 일반 `runTmuxCompatCommand`는 30872행):

| tmux | cmux |
| --- | --- |
| `new-session [-A -s name] [-c dir] [-d] [-P -F fmt] [cmd]` | `-A`는 이름으로 있는 workspace를 찾는다(찾기가 *실패*하면 오류, "없음"일 때만 넘어간다). 아니면 `workspace.create {focus:false, cwd}`, `workspace.rename`, 그다음 셸 명령을 `surface.send_text` |
| `new-window` | 같다, `-t`는 거부 |
| `split-window [-h -v -l -b -d -P -F -c -t]` | `surface.split` 다음 `send_text`. `TmuxCompatStore.mainVerticalLayouts`로 "main-vertical" 배치(leader는 왼쪽, teammate는 오른쪽에 쌓기)를 유지하고 `workspace.equalize_splits` |
| `select-window`/`switch-client` | `workspace.select` |
| `select-pane` | `pane.focus` |
| `kill-window`/`kill-session` / `kill-pane` | `workspace.close` / `surface.close` |
| `respawn-pane` | `surface.respawn` |
| `send-keys` | `surface.send_text`(키 이름을 옮긴다) |
| `capture-pane [-p] [-S -N] [-t]` | `surface.read_text {scrollback:true, lines:N}`. `-p`가 없으면 buffer `default`에 둔다 |
| `display-message -p -F fmt` | `pane.list`의 geometry 따위로 format을 채운다 |
| `list-windows`, `list-panes` | `workspace.list`, `pane.list`를 `-F`로 찍는다 |
| `rename-window`, `resize-pane`, `wait-for`, `last-pane`, `show-buffer`, `if-shell` | 처리한다. `popup`, `bind-key`, `copy-mode`는 자리만 있다 |

- format 문자열: `#{...}`와 짧은 `#D #F #I #P ...` 키(`external/cmux/CLI/CMUXCLI+TmuxCompatSupport.swift` 36~60행). 값은 `tmuxFormatContext`(`external/cmux/CLI/cmux.swift` 26851~26910행): `session_name: "cmux"`, `session_id: $<hash>`, `window_id: @<hash>`, 기본 `80x24`는 아는 곳에서 실제 크기로 바꾸고, `socket_path`와 `pid`도 둔다. "oh-my-claude-sisyphus >= 5.6 requires both at team startup ... and aborts with tmux_server_identity_unavailable when they render empty".
- id: `tmuxStableNumericId`는 UUID 문자열의 FNV-1a 64를 63비트로 자른 것이다(26351~26361행). 표 없이도 한 workspace·pane의 `%N`·`@N`이 호출마다 같다.
- tmux가 서버에 두는 상태(buffer, hook, 배치 기록)는 `~/.cmuxterm/tmux-compat-store.json`에 lock과 함께 둔다. 폴더는 `O_NOFOLLOW` 폴더 fd에 `fchmod`로 0700, 예전 파일도 읽는 너그러운 decoder(`external/cmux/CLI/CMUXCLI+TmuxCompatStore.swift`).

옮기는 범위는 특정 에이전트 orchestrator(Claude Code teammate 모드, OMC, OMX)가 부르는 것에 맞춰져 있고, 부르는 쪽마다 주석이 있다. Claude Code 자신이 부르는 정확한 명령의 집합은 확인 필요. oh-my-* wrapper 때문에 Claude Code가 쓰는 것보다 많이 처리한다.

## local-tmux, local-zellij(다른 프로그램에 맡겨 유지하기)

cmux의 터미널은 앱과 함께 끝난다. `cmux local-tmux`는 켜서 쓰는 profile로, `~/.cmux/local-tmux` 아래의 사용자 소유 tmux 서버가 프로세스를 갖고 cmux는 클라이언트 surface일 뿐이다(`external/cmux/docs/local-tmux.md`). 데몬 설계에 관련된 점:

- incarnation 묶기: registry는 논리 세션 UUID를 그 tmux 서버의 메모리에만 있는 무작위 *서버 incarnation 표시*, 바뀌지 않는 tmux `$N` id, 만든 시각과 묶는다. attach·detach·close는 그 동작을 하는 같은 tmux 요청 안에서 표시를 확인하고, 다르면 fail closed한다. 다시 뜬 서버가 `$N`을 다시 써도 예전 기록을 이어받지 못한다.
- tmux 쪽에서 이름을 바꾸면 묶음은 그대로이고 registry의 이름이 바뀐다.
- 다시 붙을 때 살아 있는 control plane으로 workspace id를 확인한다. 제목·cwd는 참고일 뿐이다.
- 세션 복원은 `TMUX= CMUX_LOCAL_TMUX=1` 표시가 있는 attach 명령만 다시 돌린다.
- 앱 종료·crash·갱신과 잠자기를 넘는다. 재부팅은 아니다("Recreating the commands after login would be a separate resurrection feature").
- zellij: 클라이언트는 `--on-force-close detach`로 붙는다(클라이언트 쪽, 사용자 설정을 덮는다). 세션 직렬화는 끈다. 직렬화한 세션은 새 서버에서 터미널의 인증 정보를 물려받은 채 되살아나기 때문이다. 서버는 CLI만 띄운다(CLI는 환경에서 cmux 소켓 인증 정보를 뺀다)(`external/cmux/docs/local-zellij.md`).

## 작은 장치들

- 호출자 맥락: cmux의 모든 터미널은 `CMUX_WORKSPACE_ID`, `CMUX_SURFACE_ID`, `CMUX_TAB_ID`, `CMUX_SOCKET_PATH`, `CMUX_SOCKET_CAPABILITY`를 받는다. 명령은 대상을 기본으로 여기서 정하지만, `--window`를 명시하면 환경의 workspace로 채우지 않는다("don't fall back to env workspace from a different window", `external/cmux/CLI/cmux.swift` 23909~23914행). `system.identify`는 `caller{workspace_id, surface_id}`나 `caller_tty`를 받아 호출자가 어디 있는지 확인한다.
- 셸 연동의 빠른 경로: 셸 hook의 `report_*`는 surface마다 중복을 지워(`Server/SocketFastPathState.swift`) 프롬프트마다 오는 보고가 main actor를 채우지 않게 한다.
- 원격 릴레이: `cmux ssh` workspace는 reverse relay를 돌린다. 릴레이로 온 요청은 `RemoteRelayCommandPolicy`를 거친다(`external/cmux/Packages/macOS/CmuxRemoteWorkspace/Sources/CmuxRemoteWorkspace/Relay/RemoteRelayCommandPolicy.swift`): 메서드는 정확한 허용 목록, param 계약, 모든 selector UUID가 릴레이의 별칭 표에 있어야 한다. 바꿔 쓴 뒤 앱이 소유 확인을 다시 한다. `wait_text_change`, `input_state`, `window.screenshot`, `window.record.*`는 릴레이하지 않는다.
- 영수증이 붙는 설정 변경(`external/cmux/docs/config-transactions.md`): `setWithReceipt`는 영수증(경로, 정규화한 전후 JSON, 대상 파일)을 돌려준다. `undo`는 파일이 영수증의 값을 더는 갖고 있지 않으면 거절한다. CLI의 `--receipt` 파일은 배타적으로 0600으로 만들고 반영한 뒤에 쓴다. `--expect-revision`이 동시 편집을 막는다.
- "verification receipts"(`external/cmux/docs/verification-receipts.md`, `external/cmux/docs/contributor-verification.md`)는 control plane이 아니라 기여자 도구다: `scripts/verify-local.py --receipt -`가 고른 검사, 건너뛴 검사(`executed: false`), 바뀜을 잡기 위한 전후 파일 hash, 파서 버전과 argv를 JSON으로 낸다. 원칙: 건너뛴 검사는 "has no cached passing result", 빈 선택은 "never claims parsing passed". `AppHostProcessReceipt.swift`는 프로세스 incarnation 증명 파일이다(fd를 열어 두어 다시 쓰인 PID가 권한을 물려받지 못한다). 테스트 격리에 쓴다.
- Python 참고 클라이언트 `external/cmux/tests_v2/cmux.py`와 v1 글 형식을 쓰지 않는 v2 테스트 묶음 `external/cmux/tests_v2/`(`external/cmux/docs/v2-api-migration.md` 126~138행).

## subline-terminal에 쓸 것

비교할 지금의 모양: `crates/proto`는 postcard, length-prefixed, `proto::VERSION = 25`(확인 필요), `Request::Hello`/`Notice::Hello`가 첫 variant이고 바꾸지 않는다, 새 클라이언트가 이전 데몬을 핫 리스타트시킨다, 소켓은 0700 폴더에 있다. CLI: `ls --json/--watch`, `status`, `wait`(`Subscribe`로 activity 상태를 기다린다, `crates/terminal/src/status.rs` 296~336행), `send`, `exec`, `capture [-n]`, `history`, `new -d`, `run -d`, `kill`, `upgrade`.

1. 버전 처리는 이쪽이 낫다. 그대로 두고 그쪽의 좋은 점 하나를 더한다. cmux는 handshake가 없고 `method_not_found`가 사용자에게 닿을 때에야 차이를 안다("CLI와 앱의 버전 차이"). 이쪽은 `Hello`로 일찍 실패하고 핫 리스타트로 고친다. 없는 것: 핫 리스타트를 할 수 없을 때의 *진단*(설치한 바이너리가 클라이언트보다 오래됨, PATH에 다른 설치가 있음). `Hello`의 버전이 다르고 `Upgrade`가 거절되거나 불가능하면, `CLIVersionSkew.details`처럼 두 바이너리의 경로와 버전, 어느 것을 돌려야 하는지를 찍는다. CLI만, 작다.

2. 요청에 correlation id가 없다. cmux는 클라이언트 id를 되돌려 받고 다르면 거부한다("wire 형식"). 이쪽 `send`는 `Send` 다음 `List`를 쓰고 `Sessions`를 경계로 기다리고(`crates/terminal/src/main.rs` 127~139행), `ask()`는 맞는 것이 올 때까지 notice를 훑는다. CLI 연결 하나가 한 가지 일만 할 때는 되지만, 상관없는 `Notice::Error`나 (구독 중이면) `Sessions` push를 답으로 받을 수 있다. 요청을 pipeline하거나 한 연결에서 `Subscribe`와 질의를 섞게 되면 요청 id를 더한다(enum 끝의 새 variant, `VERSION` 올림). 급하지 않다.

3. 이어지는 sequence가 있는 이벤트로 핫 리스타트를 구독자에게 보이지 않게 하기. cmux는 `seq` 최고값을 파일에 남기고 JSONL 기록에서 replay 범위를 되살려, 커서가 앱 재시작을 넘어 빈틈 없이 이어진다("이벤트 흐름", 문서가 아니라 코드). 이쪽은 더 나은 데서 시작한다: 데몬이 이미 상태를 넘기며 핫 리스타트를 넘는다(`upgrade.rs`, `dump.rs`). `next_seq`와 최근 세션 이벤트의 제한된 ring을 dump에 넣고 `Subscribe`에 `after_seq`를 준다. 그러면 `ls --watch`·`wait`·hook 소비자가 `upgrade`를 넘어 빈틈 없이, 목록 전체를 비교하지 않고 다시 붙는다. 실제 재부팅은 `boot_id`를 바꾼다. 빈틈 = 커서가 ring 밖이거나 `boot_id`가 다름으로 정할 수 있다. 프로토콜(새 request variant), 데몬, CLI. 중간 크기. ack 필드(`oldest_seq`, `latest_seq`, `gap`, `gap_reason`), `latest_seq`를 담은 heartbeat, slow consumer 닫기를 가져오고, JSONL 디스크 기록은 감사(audit)가 필요해질 때까지 두지 않는다.
   - 피할 것: 그쪽 CLI는 `--cursor-file`을 소비자가 처리하기 전, 찍을 때 써서 "효과 뒤에 남기라"는 자기 규칙과 어긋난다. 커서 파일을 더한다면 "처리함"이 아니라 "전달함"이라고 문서에 적거나, 소비자가 커서를 갖게 한다.

4. activity만이 아니라 출력을 기다리는 `wait`. 이쪽 `wait`는 `SessionInfo`의 busy/idle/waiting/ended를 기다린다. cmux의 `wait_text_change`는 *화면*이 revision과 달라지기를 PTY 출력으로 깨어 파싱 뒤에 다시 읽어 기다린다("읽기"). 데몬이 `Term`을 가지므로 이쪽이 더 간단하다: 다음 출력 묶음이 적용될 때까지(그 순간을 정확히 안다) 요청을 잡고, 요청한 행의 hash를 비교해 답한다. 그쪽에서 얻을 것 둘: (a) 다시 읽기 전에 구독해야 그 사이 출력을 잃지 않는다. (b) 내용 hash는 A→B→A와 spinner frame을 놓친다. "무엇이든 일어남"을 원하면 hash 대신 또는 함께 세션별 출력 counter를 쓴다. CLI 명령으로도 낸다(`capture --wait-change REV --timeout`). cmux는 하지 않았다. 데몬 + proto + CLI, 작거나 중간.

5. 에이전트 화면을 읽지 않는 `send`의 보호. 그쪽 draft guard는 Claude Code·Codex의 입력 행(`❯`+NBSP, faint span)을 읽어서 "특정 에이전트에 의존하지 않는다"와 부딪힌다. 범용인 두 가지는 가져올 만하다: (a) `send --paste`: 세션의 프로그램이 모드 2004를 켰을 때만(데몬이 안다) bracketed paste로 감싸고, 아니면 줄바꿈을 CR로, ESC/NUL/^C/^U/^W/^Z는 Ghostty의 paste 경로처럼 공백으로. (b) 세션의 알린 `status`가 `waiting`이면 `--force` 없이는 거절하고, 데몬이 모르면 통과시킨다. 그쪽 guard는 두 요청으로 확인 후 쓰기라 틈이 있지만, 이쪽은 데몬이 `Send` 안에서 확인하면(요청에 `guard` 표시) atomic하게 할 수 있다. CLI 인자 정리도 가져온다: 모르는 `-x` 플래그는 오류, `-`로 시작하는 글은 `--` 뒤, 플래그는 글 앞에서만.

6. 할 일의 글을 셸이 파싱하지 않게. 그쪽 `chief dispatch`는 내용을 새 비공개 폴더의 0600 파일에 쓰고 `/bin/sh '<dir>/launch.sh'`만 친다(앞의 공백으로 history에 남지 않는다). 그 스크립트가 글을 argv 하나로 프로그램을 `exec`한다("읽기"). 이쪽 `run -d`는 이미 argv를 데몬에 넘겨(셸 없이) 더 낫다(확인 필요). 하지만 `exec NAME -- line`은 살아 있는 셸에 친다. `exec`가 임의의 글(따옴표, 줄바꿈, `$`)을 실어야 하면 이 파일 넘기기가 안전한 방식이다.

7. idempotent `new -d`/`run -d`. cmux의 `workspace.create`는 `operation_id`를 받아 시작 전에 받아들임을 남기고, 다시 오면 있는 것을, 끝났으면 `already_completed`를 돌려준다("idempotent 생성"). 이쪽: `New`/`Run`에 선택 클라이언트 token을 두고, 데몬이 token → 세션 id의 작은 표를 갖는다(핫 리스타트 dump에 넣는다). timeout 뒤 다시 시도하는 hook과 스크립트에 쓸모 있다. 작다. 지금 이름은 어느 정도 중복을 막지만(쓰인 이름이면 새 이름을 받는다), 다시 시도할 때는 그것이 정확히 틀린 동작이다(확인 필요).

8. 에이전트가 부르면 기본은 뒤에서. cmux는 `isatty(stdin) && isatty(stdout) && !에이전트 환경`으로 포커스를 정하고 `--focus/--no-focus`와 환경 변수로 바꾼다("포커스를 뺏지 않기"). 이쪽 `new`/`attach`는 창을 연다. `new -d`가 있지만 부르는 쪽이 알아야 한다. 대화형이 아니게 돌 때 창을 열거나 올리는 명령에 같은 기본을 둘 만하다. "소켓 명령은 목적이 포커스가 아니면 올리거나 포커스하지 않는다"는 규칙은 CLI 명령이 늘기 전에 `docs/design.md`에 적을 만하다. 지금 명령 중 부수 효과로 창을 올리는 것이 있는지는 확인 필요.

9. 바뀌지 않는 짧은 handle. cmux의 `surface:7` ref는 겹치지 않는 번호 묶음을 잡아 두기 전까지 재시작을 넘어 깨졌다("wire 형식"). 짧은 세션 번호(`ls`의 순번, `@3`)를 보이게 되면 데몬 수명을 넘어 다시 쓰지 않게 하거나(최고값을 dump와 디스크에 남긴다), 스크립트에서는 이름·id만 받는다. `SessionInfo`의 세션 `id`가 핫 리스타트와 데몬 cold start를 넘어 이 성질을 갖는지는 확인 필요.

10. 비슷하게 틀린 필드 이름 거부. 그쪽 파서는 `workspaceId`를 무시하지 않고 "use workspace_id"로 거절한다. postcard는 위치로 읽으므로 wire에는 해당하지 않지만, `ls --json` 소비자와 이쪽이 받는 JSON 입력(hook, `status` 메모)에는 해당한다. JSON을 다루는 CLI의 작은 정리다.

11. 남은 소켓을 내주지 않는 찾기. cmux는 암묵 경로를 쓰기 전에 `lstat`(소켓, 우리 uid)과 non-blocking connect로 확인하고, 명시한 경로는 probe하거나 돌리지 않는다("소켓 자리"). `proto::connect`/`connect_or_start`가 데몬이 죽고 소켓 파일만 남은 경우를 어떻게 다루는지 확인 필요: 자기 소켓의 ECONNREFUSED는 "하나 띄운다"로 봐야 하고, 명시한 경로(`SUBLINE_TERMINAL_SOCKET` 같은 것이 있거나 더한다면)는 다른 데 데몬을 띄우지 말고 오류여야 한다. 그쪽의 테스트 격리 환경 변수(`CMUX_TEST_ISOLATED_SOCKET_DISCOVERY`)는 `crates/daemon/tests`와 창 rig의 필요와 같다.

12. 파일 모드만이 아니라 명령마다 상대 확인. 이쪽은 0700 폴더에 기댄다. cmux는 명령마다 상대 UID도 확인해서 권한 실수가 fail closed하게 한다("인증과 접근 모드"). Linux는 `SO_PEERCRED`, macOS는 `getpeereid`/`LOCAL_PEERCRED`. 데몬의 accept 경로에 싸게 더할 수 있고 프로토콜은 바뀌지 않는다. 그 밖의 인증(자손 확인, 부모가 바뀐 프로세스용 HMAC capability 환경 변수, password 모드)은 이쪽에 없는 문제를 푼다. capability 환경 변수는 소켓을 다른 사용자나 컨테이너에 열게 될 때만 의미가 있다.

13. 데몬 쪽 모든 것에 한계. 그쪽의 구체적인 숫자는 `subline-terminald`의 점검 목록이 된다: 연결별 인증 전 읽기 제한과 timeout, 최대 동시 연결과 가득 찼을 때의 답(조용히 닫지 않기), 구독자별 대기 제한과 명시한 닫는 이유, 이벤트 크기 제한, 폴링 읽기에만 `retry_after`가 있는 rate limit, 다른 thread를 기다리는 모든 것의 기한과 효과가 일어났을 수 있는지 알리는 `retryable`("실행 lane"). 이쪽에는 멈출 main thread가 없지만, 막힌 세션(읽지 않는 프로그램으로의 PTY 쓰기)이 `Send`를 같은 식으로 멈출 수 있다.

14. 이쪽의 tmux shim 대응([../cmux.md](../cmux.md)의 표 행을 넓힌다). 그쪽의 옮기기("tmux 호환 shim")에서 구체적으로: `split-window`와 `new-window` → `new`(새 창을 열고 배치는 창 관리자가 한다. cmux의 split에 해당하는 것이 이쪽의 새 창이다), `-d`가 붙은 것과 `new-session -d` → `new -d`(창 없이 사이드바에만). 명령이 있으면 `run`/`run -d`(그쪽은 `send_text`로 치지만 이쪽은 argv로 넘길 수 있다), `send-keys` → 키 이름을 옮긴 `send`, `capture-pane -p [-S -N]` → `capture -n N`, `display-message -p -F`와 `list-panes -F`는 `session_id/window_id/pane_id`(`$N @N %N`. 세션 id의 고정 hash면 표가 필요 없다), `pane_width/height`(크기는 안다), `socket_path`와 `pid`(OMC는 없으면 중단한다)가 있는 `#{...}` 렌더러가 필요하다. `kill-pane` → `kill`, `wait-for [-S]` → 0700 runtime 폴더의 표시 파일 channel(데몬이 필요 없다). shim은 이쪽이 띄운 것이 아니면 진짜 tmux를 exec하고(PATH에서 자기 폴더를 뺀다), `-V`를 그 자리에서 답하고, `TMUX`/`TMUX_PANE`/`TERM=screen-256color`를 꾸며야 한다. buffer와 hook에는 작은 저장소가 필요하다. pane geometry 동작(`resize-pane`, `select-layout`)은 아무것도 하지 않는다(창의 크기와 배치는 창 관리자의 일이다).

15. local-tmux의 incarnation 표시는 핫 리스타트 뒤에 원하는 확인이다. 그쪽 규칙: 논리 세션을 주인 서버의 메모리에만 있는 무작위 표시와 묶고 같은 동작 안에서 확인해서, id를 다시 쓰는 새 서버가 예전 기록을 이어받지 못하게 한다("local-tmux"). 이쪽: 클라이언트가 `upgrade` 뒤나 데몬 cold start 뒤에 다시 붙을 때, 데몬이 cold로 다시 떴다면 세션 이름·id만으로는 다른 세션과 맞을 수 있다. 데몬 incarnation id(핫 리스타트에서는 dump로 이어 가고, cold start에서는 새것)를 `Notice::Hello`와 `SessionInfo`에 두면 클라이언트와 스크립트가 알아챈다. 이것이 3번의 `boot_id`도 된다.

16. CLI 범위 snapshot 테스트. `cmux __dump-command-tree`를 넣어 둔 글 파일과 비교하고, 지운 환경과 임시 HOME으로 돌린다("명령의 범위"). 이쪽 CLI는 손으로 쓴 `match`다(`crates/terminal/src/main.rs` 318~360행). `--help` 같은 dump와 snapshot 테스트가 있으면 실수로 바뀐 명령을 잡는다. 작고, 해도 안 해도 된다.

일부러 가져오지 않는 것: v1/v2 이중 프로토콜(이행 과정의 흔적), JSON wire(postcard + `VERSION` + 핫 리스타트로 충분하다), 같은 사용자 너머의 접근 모드, 495개 메서드의 폭, 에이전트 화면 판별기, automation 엔진(이벤트에 거는 `run` hook은 3번 뒤에 작은 소비자 스크립트로 할 수 있다), CodeRouter handoff.
