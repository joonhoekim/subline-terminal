# cmux: 세션 저장과 원격

cmux의 macOS 앱이 세션을 디스크에 남기고 되살리는 법(snapshot의 모양과 버전, 저장 시점, 스크롤백 체크포인트, 에이전트 resume, 신뢰와 환경 변수 거르기)과 원격 스택(`cmux ssh`의 `cmuxd-remote` 데몬, SSH PTY attach 다리와 재접속, 원격 tmux 미러, 기기 사이의 크기 맞추기, 클라우드·iroh·릴레이·iOS)을 다룬다. 확인한 커밋: `dd9d6548`. [../cmux.md](../cmux.md)의 자세한 짝이다. 라이선스는 GPL-3.0-or-later(`external/cmux/LICENSE`)이므로 코드를 옮기지 않고 방식만 참고한다. 경로는 subline-terminal 루트에서 본 것이고, 행 번호는 이 커밋의 것이다.

[../cmux.md](../cmux.md)는 이미 "cmux는 배치, 폴더, 스크롤백, 브라우저 상태를 버전 붙은 JSON으로 남기고, 프로세스는 되살리지 않으며, 에이전트는 id로 resume한다"고 적었다. 이 문서는 그 각각이 어떻게 돌아가는지, 무엇이 앱보다 오래 사는지, 원격 스택 전체를 적는다.

## 앱이 끝나도 남는 것

기본으로는 아무것도 남지 않는다. 로컬 터미널은 Ghostty surface이고 PTY의 자식은 앱 프로세스에 속한다. 앱을 끝낼 때 먼저 스크롤백이 든 snapshot을 쓰고, 그다음 자기가 띄운 에이전트 프로세스에 SIGTERM을 보내고 기다린다(`external/cmux/Sources/App/AgentQuitTerminationCoordinator.swift` 1~50행, 2.5초 유예, SIGKILL 뒤 1초). 남은 셸은 PTY가 닫힐 때 SIGHUP을 받는다. 앱보다 오래 사는 것은 모두 켜야 하는 것이거나 원격이다.

| 앱을 끝내도 남는 것 | 어떻게 | 어디 |
| --- | --- | --- |
| `cmux local-tmux` / `local-zellij` 세션 | `~/.cmux/local-tmux` 아래의 사용자 소유 tmux 서버. cmux surface는 클라이언트일 뿐이다 | `external/cmux/docs/local-tmux.md`, `external/cmux/docs/local-zellij.md` |
| `cmux ssh` 원격 셸 | 원격 호스트의 slot마다 도는 persistent `cmuxd-remote` 데몬 | `external/cmux/daemon/remote/README.md` "Persistent SSH PTY daemon" |
| 원격 tmux 미러(`cmux ssh-tmux`) | 원격 tmux 서버. 앱을 끝내면 detach를 보낸다(`remoteTmuxController.detachAll()`, `external/cmux/Sources/AppDelegate.swift` 2600~2601행) | `external/cmux/docs/remote-tmux-*.md` |
| Cloud VM 터미널 | VM의 cmux-tui 데몬 | 아래 "클라우드, iroh, 릴레이, iOS, VM" |

`external/cmux/docs/local-tmux.md` 66~84행이 한계를 적는다: tmux 소유자는 앱 종료, 크래시, 업데이트, 잠자기를 넘기지만 로그아웃, 재시작, 종료, 서버를 죽이는 것은 넘기지 못한다. subline-terminal의 "재부팅은 세션의 끝"과 같은 경계인데, cmux는 로그아웃도 적는다(아래 "macOS에서 주의할 것").

## 세션 snapshot: 모양, 버전, 파일

### 모양

최상위 타입은 `AppSessionSnapshot`이다(`external/cmux/Sources/SessionPersistence.swift` 1976~2018행): `version`, `createdAt`, `windows: [SessionWindowSnapshot]`, `scrollbackCapturedAt?`.

트리는 이렇다.

- window(`SessionWindowSnapshot` 1965행): frame, 디스플레이, 사이드바, 디스플레이 구성마다의 frame LRU 링, dock.
- tab manager(1959행): 고른 index, workspace들, 묶음(groups).
- workspace(`SessionWorkspaceSnapshot` 1836~1918행): id, 출처가 붙은 제목, cwd, 고정·음소거·안 읽음, 알림, split 배치나 canvas frame, panel, 상태·로그·진행률 항목, git 브랜치, `remote`(SSH 설정), `cloudVM`, `surfaceProjections`, workspace `environment`, todo 상태.
- panel(`SessionPanelSnapshot` 1757~1797행): 종류, 제목, 원격 신뢰 표시가 붙은 폴더, 안 읽음, 알림, 브랜치, `listeningPorts`, `ttyName`, panel 종류마다의 하위 snapshot 하나.
- terminal(`SessionTerminalPanelSnapshot` 1550~1616행).

terminal에서 볼 만한 필드: `workingDirectory`, `fontSize`, `scrollback: String?`, `agent`(되살릴 수 있는 에이전트 종류와 세션 id), `tmuxStartCommand`, `resumeBinding`, `managedAgentResumeBinding`, `textBoxDraft`, `isRemoteTerminal`, `remotePTYSessionID`, `wasAgentRunning`, `hasReceivedExplicitInput`, `claudeBackgroundViewer`, `restoreRecovery`(자동 재실행이 실패했을 때의 이유와 복구 입력. "다음 snapshot이 평범한 셸로 보이지 않게", 1576~1578행).

한도(`SessionPersistencePolicy`, 21~43행): 창 12개, 창마다 workspace 128개, workspace마다 panel 512개, 터미널마다 스크롤백 4000행과 400 000자.

### 버전

- `SessionSnapshotSchema.currentVersion = 1`(17~19행)이고 한 번도 올린 적이 없다. 그 뒤에 더한 필드는 모두 optional이고 기본값이 nil이다. 주석이 같은 규칙을 되풀이한다("Optional so manifests written before this field decode cleanly", 1906행; "Additive; older files decode as nil", 1981~1982행). enum case의 앞으로의 호환은 옆에 표시를 하나 더 두어 한다. 예: `customTitleWasRemote`가 있어서 `.remote`를 모르는 이전 빌드도 `.user`로 읽는다(1765~1768행, 1846~1849행).
- `version`이 다른 파일은 "unusable"이다(`external/cmux/Packages/macOS/CmuxWorkspaces/Sources/CmuxWorkspaces/Session/SessionSnapshotRepository.swift` 40~41행). repository는 디코드 전에 최상위 `version`만 먼저 본다(88~100행). 더 새 스키마의 파일은 이 빌드가 덮어쓰기 전에 `session-<id>.schema-v<N>.json`으로 복사해 둔다(같은 폴더의 `SessionSnapshotFileLocation.swift` 83~95행, repository 275~316행). 디코드가 안 되는 파일은 `.unusable.json` / `.unusable-<ms>.json`으로 옮긴다(`SessionSnapshotFileLocation.swift` 97~110행, repository 318~381행).
- 신뢰하는 디코드와 신뢰하지 않는 디코드: 앱이 쓴 파일은 `CodingUserInfoKey`로 신뢰한다고 표시한다(`external/cmux/Sources/SessionSnapshotCodingTrust.swift`). `restore-session --from <path>`로 읽는 파일은 `SessionSnapshotImportTrust`를 거친다(아래 "신뢰와 환경 변수 거르기").

### 파일

`~/Library/Application Support/cmux/session-<bundleId>.json`과 `-previous.json`("Reopen Previous Session"용 백업)을 설치 채널마다 둔다. 그래서 stable·nightly·debug가 서로의 파일을 덮지 않는다(`SessionSnapshotFileLocation.swift` 1~81행).

기록 보관은 `session-history/session-<bundle>-<unix ms>-w<workspaces>-p<panels>.json`이다. 얼마나 많이 담았는지가 파일 이름에 있어서 정리할 때 JSON을 디코드하지 않는다. 보존은 최신 N개와 함께 가장 많이 담은 것 하나를 늘 남긴다. "so a run of trivial launches cannot rotate the last full layout out of history"(`external/cmux/Packages/macOS/CmuxWorkspaces/Sources/CmuxWorkspaces/Session/SessionSnapshotHistoryEntry.swift` 1~58행). 보관은 `copyItem`으로 하고, APFS에서는 clone이 된다(repository 513~515행).

쓰기(`SessionSnapshotRepository.save`, 390~404행): 키를 정렬한 JSON을 만들고, 파일과 바이트가 같으면 쓰지 않고, 아니면 `Data.write(.atomic)`. 쓰기는 utility queue 하나에서 차례로 하고, 종료할 때는 동기로 쓴다(`external/cmux/Sources/SessionSnapshotPersistenceWriter.swift` 39~82행).

시작할 때 읽기(`loadStartupSnapshot`, repository 461~482행): 기본 파일 → 쓸 수 없으면 `-previous` 백업 → 되살릴 수 있는 가장 새 기록. "Never start empty while the backup or an archived launch can still be restored."

### 덮어쓰기 막기

`SessionSnapshotOverwriteGuard`(`external/cmux/Packages/macOS/CmuxWorkspaces/Sources/CmuxWorkspaces/Session/SessionSnapshotOverwriteGuard.swift` 1~67행): 시작할 때 읽은 것보다 적게 되살린 실행(되살리기 실패, 무언가를 열라는 인자로 띄움, 도구가 다시 띄움)은 더 많이 담은 파일을 바로 덮지 못한다. 다음 중 하나가 될 때까지 쓰기를 미룬다: 쓸 것이 시작 때의 기준만큼 담았거나, 5분이 지났거나, 첫 저장 뒤에 workspace·panel 구조의 해시가 바뀌었거나. 한 번 풀리면 계속 풀린 채로 둔다. 구조 해시는 `AppSessionSnapshot.structureSignature`다(`SessionPersistence.swift` 1996~2016행: window, workspace, panel의 id와 각 터미널의 에이전트 세션 id). 적힌 이유: "two quick restarts would otherwise leave only the trivial layout on disk."

## snapshot을 쓰는 때

| 때 | 스크롤백 | 어디 |
| --- | --- | --- |
| 8초 자동 저장 타이머(1초 여유) | 없음 | `SessionPersistencePolicy.autosaveInterval`(37행), `external/cmux/Sources/SessionAutosaveCoordinator.swift` 100~120행 |
| 앱이 active를 잃을 때 | 없음 | `external/cmux/Sources/AppDelegate.swift` 2639~2645행 |
| todo 편집(debounce) | 없음 | `SessionAutosaveCoordinator.swift` 175~191행 |
| 종료(`applicationShouldTerminate`) | 있음 | `AppDelegate.swift` 2476행부터, 저장은 2310~2315행 |
| 확인된 종료 경로를 거치지 않았을 때의 `applicationWillTerminate` | 있음 | 2577~2595행 |
| `NSWorkspace.willPowerOffNotification` | 있음 | 4636~4655행 |
| `sessionDidResignActiveNotification`(빠른 사용자 전환) | 끝나는 중이면 있음, 아니면 없음 | 4658~4671행 |
| 업데이트로 다시 띄움 | 있음 | `persistSessionForUpdateRelaunch`, 2647~2655행 |
| 크래시 | 체크포인트로만 | 아래 "크래시에도 남는 스크롤백 체크포인트" |

### 자동 저장(`SessionAutosaveCoordinator.swift`)

- 입력이 멎기를 0.65초 기다린다. 치는 동안의 tick은 건너뛰지 않고 미룬다(31행, 156~165행).
- fingerprint가 같으면 쓰지 않지만 최대 60초까지만이다. 스크롤백 저장과 종료 중에는 건너뛰지 않는다(80~98행).
- 한 번에 한 시도만. 세대 카운터가 있어서 오래된 비동기 시도가 결과를 남기지 못한다(155행, 167~173행, 197~200행).
- 시작할 때 되살리는 동안에는 저장하지 않는다(`saveSessionSnapshot`, `AppDelegate.swift` 4854~4870행). 반쯤 되살린 상태가 파일을 덮지 않게.
- 종료 경로는 프로세스 표를 새로 읽되 750ms 기한을 두고, 넘으면 캐시한 index를 쓴다(2292~2299행): "not worth holding AppKit's terminate-later run loop for a slow process table."

### 크래시에도 남는 스크롤백 체크포인트(`external/cmux/Sources/SessionScrollbackCheckpoint.swift`)

파일 머리 주석(5~35행)이 설계다.

- 8초 자동 저장은 스크롤백을 담지 않는다. 담는 것이 메인 스레드에서 동기로 도는 Ghostty VT export이기 때문이다. 그래서 크래시나 SIGKILL이면 기록이 모두 사라졌다(issue #2016, #2194).
- 체크포인트: 최대 60초마다, 키 입력이 5초 없은 뒤에만, 체크포인트마다 export 최대 3개, export가 메인 스레드 시간 50ms를 쓰면 멈춘다. 한 번의 export가 예산을 넘었거나 실패한 터미널은 10분 동안 건너뛴다(38~48행).
- "지난 체크포인트 뒤에 바뀌었나"는 Ghostty IO 스레드에서 PTY를 읽을 때마다 relaxed atomic load 두 번이다: 출력 세대 카운터와 담은 세대(132~140행).
- 메인 스레드는 임시 파일로 export만 하고, 읽기·CRLF 정리·끝 행 고르기·자르기·쓰기는 utility queue에서 한다(`external/cmux/Sources/AppDelegate+SessionScrollbackCheckpoint.swift` 270~310행).
- 터미널마다 JSON 파일 하나, 살아 있는 panel id에 맞춰 정리한다(319~330행).
- 깨끗하지 않게 끝났을 때만 합친다. 깨끗하게 끝났으면 첫 체크포인트 전에 모두 지운다(`prepareForLaunch`, 332~346행). 되살리기가 panel id를 다시 쓰므로, 지우지 않으면 오래된 체크포인트가 다음 실행의 같은 터미널에 맞아 버린다.
- 어느 스크롤백이 이기나(`SessionScrollbackCheckpointMerge.resolvedScrollback`, 373~396행): snapshot의 `scrollbackCapturedAt` 표시는 "이 저장은 일부러 스크롤백을 담았다"는 뜻이다. 그것이 체크포인트만큼 새것이면 스크롤백이 비어 있어도 snapshot이 이긴다(일부러 뺐을 수 있다). 8초 자동 저장은 이 표시를 nil로 둔다.
- 되살린 뒤에는 되살린 스크롤백을 새 panel의 체크포인트로 다시 쓴다. 두 번째 크래시에 잃지 않게(주석 30~31행).

깨끗하지 않은 종료의 판단: 시작할 때 둔 표시 파일을 `applicationWillTerminate`의 맨 끝에서만 지운다(`GhosttyCrashBreadcrumb.markSessionCleanExit()`, 2627~2631행).

## 무엇을 어떻게 되살리나

### 되살릴지 정하기

`SessionRestorePolicy.shouldAttemptRestore`(`SessionPersistence.swift` 245~262행): `CMUX_DISABLE_SESSION_RESTORE=1`이면 끈다. 테스트 하네스 아래에서도 끈다(XCTest 환경 변수의 긴 목록, 212~243행). 앱이 띄울 때 인자를 하나라도 받았으면 끈다("an explicit open intent").

### 스크롤백 담기

- 출처는 Ghostty의 `write_screen_file:copy,vt` 바인딩 동작이다. 화면과 스크롤백을 VT 글로 임시 파일에 쓴다(`AppDelegate+SessionScrollbackCheckpoint.swift` 278~288행, `external/cmux/Sources/TerminalController.swift` 6523행). 글은 행 한도에 맞춰 끝부분만 남긴다.
- 터미널을 닫을 때 확인을 묻지 않아도 되는 경우에만 남긴다(`WorkspaceSessionRestorePolicyService.shouldPersistSessionScrollback`, `external/cmux/Packages/macOS/CmuxWorkspaces/Sources/CmuxWorkspaces/Session/WorkspaceSessionRestorePolicyService.swift` 190~192행). 곧 명령이 도는 터미널의 스크롤백은 저장하지 않는다. "닫을 때의 확인"이 정확히 무엇을 덮는지는 확인 필요다. 셸 활동 상태를 따른다(`external/cmux/Sources/Workspace.swift` 1261~1271행).
- 자르기(`SessionPersistencePolicy.truncatedScrollback`, 74~209행): 앞에서 잘라 400 000자로 맞추고, 그 자리를 반쯤 남은 CSI, OSC/DCS/APC/PM/SOS, 쪼개진 ST 너머로 옮긴다. 최대 1 024자까지 훑는다. 그래서 replay가 escape 한가운데서 시작하지 않는다.

### 스크롤백 replay(`SessionScrollbackReplayStore`, `SessionPersistence.swift` 2020~2266행)

replay는 emulator API가 아니라 새 셸을 거친다.

1. 앱이 정리한 글을 `$TMPDIR/cmux-session-scrollback/<uuid>.txt`(폴더 0700, 파일 0600, 2238~2265행)에 쓰고 그 경로를 `CMUX_RESTORE_SCROLLBACK_FILE`로 새 셸에 준다. 한 시간이 지난 파일은 지운다(2045~2104행).
2. 정리(2111~2127행): 터미널 색 OSC(4, 5, 104, 105, 10~19, 110~119)를 지운다. export가 담을 때의 테마를 OSC 10/11로 넣어 두므로, 새 테마에서 그대로 replay하면 흰 바탕에 흰 글이 되었다(issue #5165, 주석 2155~2165행). 자른다. 새 줄에서 끝나게 해서 새 프롬프트가 행 중간에서 시작하지 않게 한다(zsh의 `%` 표시, 2128~2145행). 양 끝을 `ESC[0m`으로 감싼다(2146~2158행).
3. 셸 연동(`external/cmux/Resources/shell-integration/cmux-zsh-integration.zsh` 280~302행, bash 245~263행, fish 173~188행)이 변수를 지우고, OSC 1337 `CurrentDir` 표시 `kitty-shell-cwd://HOST/.cmux/session-scrollback-replay/<token>/start`를 찍고, 파일을 `cat`하고, `\r ESC[2K`로 replay된 옛 프롬프트 행을 지우고("so the fresh startup prompt does not accumulate another copy on every relaunch"), 파일을 지우고, `/end` 표시를 찍고, 가짜 경로가 제목으로 남지 않게 진짜 cwd를 알린다.
4. surface는 그 두 표시를 보고 준비한다(`external/cmux/Sources/GhosttySurfaceScrollView+NotificationScroll.swift` 305~367행). start와 end 사이는 "replaying"이고, end에서 저장해 둔 스크롤 위치(예: 알림이 있던 위치)를 geometry를 안 뒤에 되돌린다. replay 중에 사람이 입력하면 미룬 스크롤 되돌리기를 취소한다.

터미널이 에이전트 resume, tmux 시작 명령, 그 밖의 resume 시작 작업을 돌릴 것이면 replay를 건너뛴다(`shouldReplaySessionScrollback`, policy service 45~51행). 그 프로그램이 어차피 다시 그리고, 옛 글은 그 UI 위에 남을 뿐이다.

### 에이전트 resume과 resume binding

터미널마다의 `SurfaceResumeBindingSnapshot`(`SessionPersistence.swift` 353~606행)을 채우는 출처는 셋이다.

- `agent-hook`: 에이전트의 hook이 `~/.cmuxterm/<agent>-hook-sessions.json`에 세션 id, workspace/surface id, cwd, pid, 다듬은 실행 명령을 쓴다(웹 문서 `docs.sessionRestore.underHoodItemHooks`, `external/cmux/web/messages/en.json`). `RestorableAgentKind`에 19종이 있고(`external/cmux/Sources/RestorableAgentTypes.swift` 4~25행) registry에서 정의한 사용자 종류가 더해진다. 문서의 표가 에이전트마다의 resume argv를 적는다(`claude --resume <id>`, `codex resume <id>`, `opencode --session <id>`, `amp threads continue <id>`, ...).
- `process-detected`: 터미널의 tty로 프로세스 표를 훑어 foreground의 `ssh`, `tmux attach`, `herdr` 클라이언트를 찾고, 그 argv를 그대로 `autoResume: true`로 남긴다(`external/cmux/Sources/TmuxResumeParser.swift` 1~41행, `external/cmux/Sources/TerminalSSHSessionDetector.swift` 640~680행. ssh는 푼 실행 파일 경로를 남겨서 wrapper 바이너리가 맨 `ssh`로 바뀌지 않게 한다). 평범한 ssh binding은 다음 훑기가 잠깐 아무것도 보지 못해도 되살리기 동안 유지한다(`isPlainSSHProcessDetectedBinding`, 446~453행).
- `cli`: `cmux surface resume set --kind tmux --checkpoint work --shell "tmux attach -t work"`(`external/cmux/README.md` 313~330행).

되살릴 때 binding은 새 셸에 치는 시작 입력이 된다(`restoreStartupInput`, `surfaceResumeStartupLaunch` → `.input(...)`, policy service 119~126행). 에이전트 hook resume은 끌 수 있다(`terminal.autoResumeAgentSessions`).

에이전트에게는 종료 순서가 중요하다: snapshot이 먼저, 그다음 SIGTERM과 기다리기. `AgentQuitTerminationCoordinator.swift` 8~14행이 이유를 적는다: Codex는 SIGHUP을 받고 정상 종료를 마칠 때까지 thread writer lock을 쥐고 있었고, 그래서 다시 띄운 cmux가 아직 쥔 lock에 대고 `codex resume`을 돌려 thread를 읽기 전용으로 열었다(issue #12805). 시그널은 PID 세대, 프로세스 그룹, 제어 tty, cmux 범위를 확인한 뒤에만 보내고, 증명할 수 없는 대상은 그대로 둔다.

### 신뢰와 환경 변수 거르기

- binding을 저장하기 전에 민감한 환경 변수를 뺀다: 키에 `API_KEY`, `ACCESS_KEY`, `AUTH_TOKEN`, `BEARER_TOKEN`, `PRIVATE_KEY`, `PASSWORD`, `PASSWD`, `SECRET`, `TOKEN`, `CREDENTIAL`, `COOKIE`가 들어 있으면 뺀다. 값에 제어 문자가 있어도 뺀다(557~598행).
- binding마다의 허락 정책: `manual` / `prompt` / `auto`(347~351행). CLI나 소켓으로 만든 binding은 보고 손으로 `cmux restore --surface`할 수 있게 저장만 하고, 사용자가 명령 접두어를 허락했을 때만 저절로 돈다. `agent-hook` binding은 설정이 켜져 있을 때만 저절로 돈다. `allowsAutomaticResume`인 binding만 묻지 않고 돈다(policy service 139~167행).
- 허락 기록(`SurfaceResumeApprovalRecord`, 611~760행)은 토큰으로 나눈 명령 접두어, 선택적인 cwd, 정확한 env, 정해진 모양의 payload에 대한 HMAC-SHA256 서명을 담는다(`signingPayloadData`, 685~715행). 비밀 키는 Keychain에 두고, 안 되면 파일에 둔다(1016~1030행, 1277~1545행). 기록은 토큰이 그 접두어로 시작하고, cwd가 있으면 같고, env가 정확히 같고, 명령이 "shell-expansion safe"인 로컬 binding에만 맞는다(659~683행, 833~836행).
- 접두어 일반화(`generalizedApprovalPrefix`, 838~894행): 앞의 환경 변수 대입, 선택적인 `env`, 명령, 그다음 플래그와 `resume`이라는 말만. 맞지 않는 토큰이 정확히 하나(세션 id) 남아야 하고, `env -i`나 뒤에 붙은 인자가 있으면 실패 쪽으로 닫는다("`codex resume <id> --yolo` would re-authorize a different session with different options").
- 원격 binding은 허락 기록에 맞지 않는다(662~663행: 위치별 기록 설계가 먼저 필요하다). 원격 릴레이는 binding을 만들 수 없다(`external/cmux/daemon/remote/README.md`의 relay authorization: "a binding carries a command that would run on the Mac").
- 아무 파일에서 snapshot 가져오기(`external/cmux/Sources/SessionSnapshotImportTrust.swift` 24~60행): 내장 에이전트는 종류, id, cwd만으로 다시 만들고(파일의 argv는 버린다) cwd가 있는 로컬 폴더일 때만 저절로 resume한다. 다른 binding은 `session-import`가 된다(허락 기록에 맞지 않고, 허락할 수도 없다). tmux 시작 명령은 버린다. 스크롤백은 글과 SGR만 남긴다(OSC 클립보드·알림·하이퍼링크·제목·cwd, DCS, APC, PM, SOS를 지운다). 브라우저는 http(s)만 남긴다. SSH·클라우드 연결과 workspace env는 버린다("SSH options such as `ProxyCommand` and variables such as `BASH_ENV` execute locally").

### 로컬 tmux 지속 프로필(`external/cmux/docs/local-tmux.md`)

로컬에서 "프로세스가 앱보다 오래 사는" 유일한 길이다.

- registry는 바뀌지 않는 논리 UUID를 두고, 그것을 tmux 서버의 메모리에만 있는 무작위 서버 incarnation 표시, 바뀌지 않는 tmux `$N` id, 만든 시각에 묶는다. 다시 띄운 서버는 `$N`을 다시 써도 옛 기록을 이어받지 못한다. attach/detach/close는 같은 tmux 요청 안에서 표시를 다시 확인하고 실패 쪽으로 닫는다(46~55행).
- 새 세션의 history 한도는 10 000행(44행).
- cmux가 되살릴 때 attach 명령은 `TMUX= CMUX_LOCAL_TMUX=1` 표시가 있을 때만 다시 돈다(`external/cmux/Packages/macOS/CmuxWorkspaces/Sources/CmuxWorkspaces/Session/LocalTmuxRestoreCommandPolicy.swift`). 로컬 세션의 소유가 에이전트 resume 정보보다 앞선다. "the agent process is already alive ... and must not be started a second time"(policy service 176~187행).
- detach는 클라이언트가 여럿이면 `--client`/`--all` 없이 짐작하지 않는다(95~97행).
- 긴 문제 해결 절(110~196행)이 tmux 서버 안의 셸이 `~/Documents`를 읽을 때의 `Operation not permitted`를 다룬다: EPERM과 EACCES의 차이, 디스크의 서버 바이너리가 바뀐 경우, TCC가 누구의 것으로 보는지 분명하지 않음("a daemon's parent PID alone does not identify its responsible application"). 아래 "macOS에서 주의할 것".

## 원격 구조(`cmux ssh`)

원격 workspace마다 길이 둘이다(`external/cmux/docs/remote-daemon-spec.md` 33~39행).

- 관리 길, 늘 SSH(ControlMaster): `cmuxd-remote` 올리기와 bootstrap, SSH exec 채널의 stdio로 하는 데몬 RPC, 거꾸로 가는 CLI 릴레이, 브라우저 proxy, 올리기, probe.
- 터미널 길: 같은 데몬 PTY를 SSH로(기본), 또는 대화형 PTY만 Mosh로.

원격 터미널 하나의 데이터 경로는 아래 파일들을 이어 맞춘 것이다. 저장소에 이 그림이 있는 것은 아니고, 정확한 단계는 확인 필요다.

```
Ghostty surface (로컬 PTY)
  └─ 자식: `cmux ssh-pty-attach` (CLI)           external/cmux/CLI/cmux.swift 17480~17960행 근처
       └─ loopback TCP, 한 번 쓰는 토큰          external/cmux/Packages/macOS/CmuxRemoteWorkspace/Sources/CmuxRemoteWorkspace/PTYBridge/RemotePTYBridgeServer.swift
            └─ 앱: 데몬 RPC 클라이언트            CmuxRemoteDaemon/Client/RemoteDaemonRPCClient*.swift
                 └─ ssh exec: `cmuxd-remote serve --stdio --persistent --slot S`  (proxy만)
                      └─ /tmp/cmuxd-remote-<uid>/cmuxd-<hash>.sock, 토큰 인증
                           └─ persistent 데몬: wsPTYHub 세션 → PTY → 원격 셸
```

`external/cmux/daemon/remote/README.md` 3행은 아직 데몬이 "is not in the terminal keystroke hot path"라고 적지만, `data_base64`가 붙은 `pty.write`(`external/cmux/daemon/remote/cmd/cmuxd-remote/main.go` 2744행부터)가 바로 그 길이다. README의 그 행이 오래된 것으로 보인다. 어느 쪽이 지금의 것인지는 확인 필요지만, 그 코드 경로는 있고 attach 다리가 쓴다.

### bootstrap과 바이너리 신뢰

`uname -s/-m`으로 보고, 릴리스에 고정한 바이너리를 올린다. 앱의 `Info.plist`에 넣어 둔 SHA-256 digest로 확인하고 `~/.cmux/bin/cmuxd-remote/<version>/<os>-<arch>/`에 둔다(remote-daemon-spec 41~55행, 74~77행, README "Distribution"). `cmux remote-daemon-status`가 URL, digest, `gh attestation verify` 명령을 찍는다. 개발 빌드는 `CMUX_REMOTE_DAEMON_ALLOW_LOCAL_BUILD=1`일 때만 로컬에서 `go build`할 수 있다. 바이너리는 busybox 식이다: `cmux`라는 이름으로 부르면 CLI 릴레이로 돈다(`main.go` 347~357행).

### persistent 데몬 slot(`external/cmux/daemon/remote/cmd/cmuxd-remote/main.go` 581~1780행)

- CLI로 띄운 SSH workspace마다 slot 하나. slot 이름은 `[A-Za-z0-9._-]{1,128}`(684~704행).
- 파일: `~/.cmux/daemon/<version>/<slot>/auth.token`(32바이트 hex, 0600), `daemon.lock`, `daemon.log`. 소켓은 `/tmp/cmuxd-remote-<uid>/` 아래에 두고 소유자와 권한을 확인한다(706~860행). 데몬 폴더에 `<version>`이 들어 있으므로 새 버전의 데몬은 새 slot 폴더를 쓴다. 옛 버전 데몬의 PTY를 넘겨받는지는 확인 필요다. handoff 코드는 찾지 못했다([cmux-tui.md](cmux-tui.md)의 업그레이드 부분도 보라).
- `--stdio --persistent` 프로세스는 SSH stdio와 slot 소켓 사이에서 바이트를 옮기기만 하고(921~993행), 필요하면 서버를 띄운다(995~1095행, 준비됨은 물려받은 fd `CMUX_REMOTE_DAEMON_READY_FD`로 알린다).
- bridge lease: stdio 다리마다 새 `bridge_lease_id`로 인증한다. 가장 새 다리가 넘겨받고 오래된 것(반쯤 열린 SSH 연결도)은 닫는다. PTY는 건드리지 않는다(README "Persistent SSH PTY daemon", `external/cmux/daemon/remote/cmd/cmuxd-remote/persistent_bridge_lease.go`).
- 수명: 세션이 없는 데몬은 5분 뒤 끝난다(602행). detach된 PTY 세션은 `defaultWebSocketSessionIdleTTL = 24 h` 뒤에 거둔다(`external/cmux/daemon/remote/cmd/cmuxd-remote/ws_pty.go` 106행, 2135~2173행). workspace를 닫으면 인증된 slot 종료를 보낸다. `--persistent-lease-port`가 있으면 정확히 그 `~/.cmux/relay/<port>.slot` lease가 사라지고 stdio도 없어졌을 때 데몬이 끝난다(README lifecycle 6번).

### PTY hub, 스크롤백, replay(`ws_pty.go`)

- 세션마다: PTY 파일, attachment 맵, 적용한 크기와 마지막으로 안 크기, 바이트 링(`scrollback []byte`, `scrollbackStart`), idle 타이머(185~217행).
- 스크롤백은 PTY 출력 바이트 그대로이고, 1 MiB로 고정한 링이다(`defaultWebSocketScrollbackCap = 1 << 20`, 100행; `appendScrollbackLocked` 2053~2093행: "steady output only copies the new bytes"). 데몬에서 터미널 emulator는 돌지 않는다.
- attach는 링 전체를 48 KiB 조각으로 replay하고(`enqueuePTYReplay`, 2432~2443행) attach 결과에 `replay_bytes`를 알린다(`main.go` 2713~2723행).
- fan-out: attachment마다 보낼 큐에 한도가 있고(256 frame, 102행), 큐가 차면 그 attachment를 끊는다(`recordAndBroadcast`, 2033~2051행). 느린 클라이언트는 back pressure가 아니라 끊김이다.
- 입력: 16 KiB 조각, 세션마다 입력 큐 256, 조각마다 선택적인 `input_seq_ack`(103~104행, 2241~2390행).
- attach의 신원: `session_id` + `attachment_id` + `client_attachment_token`. `pty.write`, `resize`, `detach`는 토큰을 내야 한다(`main.go` 2551~2620행, 3060~3121행).
- `require_existing`: 다시 attach할 때 세션이 없으면 새로 띄우지 않고 `pty_session_not_found`로 실패한다(2733~2742행). 이것이 없으면 없는 세션이 말없이 새 셸이 되는데, `external/cmux/docs/cloud-cmux-tui-daemon.md` 15~17행이 이것을 버그로 적는다("users read as losing their session").

### 크기: 가장 작은 쪽

`external/cmux/docs/remote-daemon-spec.md` 114~139행, `recomputeSessionSize`(`main.go` 3123~3145행), `recomputeSessionSizeLocked`(`ws_pty.go` 2102~2133행).

- 적용하는 `cols = min`, `rows = min`, attach한 클라이언트들에 대해 축마다 따로.
- attach, detach, resize, 다시 attach 때 다시 계산한다.
- attachment가 없으면 마지막으로 안 크기를 둔다. "do not force 80x24 reset".
- 가장 작은 것이 detach하면 PTY는 그다음으로 작은 크기로 커진다(테스트 RZ-005).

`applyPTYSizeWithResizeLock`(2204~2239행)은 크기를 정하고 `GetsizeFull`로 다시 읽어, 맞을 때까지 최대 8번 다시 한다. 크기가 바뀐 뒤에는 `resizeConfirms = 4`이고, 다음 출력 읽기 네 번에서 크기를 다시 적용한다(1992행, 2175~2185행). 이유는 적혀 있지 않다(확인 필요. 셸이 크기를 바꾸는 것이나 막 띄운 자식과의 경쟁으로 보인다).

## SSH PTY attach 다리와 재접속

### 다시 하기 wrapper

터미널의 시작 명령은 `cmux ssh-pty-attach`를 감싼, 만들어 낸 `/bin/sh` 다시 하기 루프다(`external/cmux/Packages/macOS/CmuxFoundation/Sources/CmuxFoundation/SSHPTYAttachRetryScriptBuilder.swift`, "so retry limits, backoff, authentication phases, and exit-status handling cannot drift between entrypoints"). CLI는 종료 코드로 루프와 말한다(`external/cmux/Packages/macOS/CmuxFoundation/Sources/CmuxFoundation/SSHPTYAttachExitCode.swift`):

| 코드 | 뜻 |
| --- | --- |
| 1 | 되돌릴 수 없는 실패 |
| 246 | launch-ack 시간 초과 |
| 247 | 호스트에 닿지 않음 |
| 248 | control master가 오래됨 |
| 249 | 데몬이 준비되지 않음 |
| 250 | 앞에서 인증이 필요함(루프가 ssh를 foreground로 돌려 사용자가 비밀번호나 2FA를 친다) |
| 251 | 다시 인증하지 않고 다시 함 |
| 252 | 진척 없이 다리가 닫힘(따로 한도가 있다) |
| 254/255 | 일반 재접속 한도 |

`external/cmux/CLI/CMUXCLI+SSHPTYAttachBridge.swift` 144~215행: 다리가 닫히면 CLI는 앱에 원격 세션이 아직 있는지 묻는다(`workspace.remote.pty_sessions`). 먼저 부작용 없이 묻고, 그 답을 확인한 뒤에만 앱에게 정확히 이 lifecycle 세대를 원자적으로 다시 확인하고 인정하라고 한다. 결과: 세션이 아직 돈다 → 재접속, 일부러 닫았다 → 끝, 상태를 모른다 → "preserving the remote session for reconnection"(277~289행).

앱 쪽 재접속: 지수 backoff 3, 6, 12 ... 60초(웹 문서 `docs.ssh.reconnectDesc`). ssh_config에 없으면 기본 `ServerAliveInterval=20`, `ServerAliveCountMax=2`(`external/cmux/Packages/macOS/CmuxRemoteSession/Sources/CmuxRemoteSession/Session/RemoteSessionCoordinator+SSHArguments.swift` 43행). 닿는지 보는 probe가 연달아 3번 실패하면 루프를 멈추고 손으로 재접속하기를 기다린다(`external/cmux/Packages/macOS/CmuxRemoteSession/Sources/CmuxRemoteSession/Reachability/RemoteReconnectPolicy.swift` 1~58행, issue #5734). 정한 시간 안에 준비되지 못한 세션은 "parked"가 되고 터미널에 그렇게 적는다. parked 상태의 attach 호출은 바로 `remote_session_parked`로 실패하고, 판단은 메시지 글이 아니라 코드로 한다(remote-daemon-spec 82행, 250~254행). 잠자기·깨기 hook이 원격 세션을 멈추고 다시 준비시킨다(`external/cmux/Sources/AppDelegate+RemoteSessionPower.swift`).

### 이미 보인 것을 다시 보이지 않기

`external/cmux/CLI/SSHPTYAttachReplayState.swift`, `external/cmux/CLI/cmux.swift` 17503~17830행. attach lifecycle마다 임시 파일에 `v2\n<보낸 replay 바이트 수>\n<fingerprint>`를 남기고, 키는 `sessionID + lifecycleID`의 FNV 해시다. 관리하는 재attach(`CMUX_SSH_PTY_ATTACH_SUPPRESS_REPLAY=1`이고 `require_existing`)에서는 이미 그린 앞 N바이트를 숨긴다. 단 N이 새 `replay_bytes` 이하이고 그 앞부분의 fingerprint가 아직 맞을 때만, 곧 1 MiB 링이 한 바퀴 돌지 않았을 때만이다. 아니면 replay 전체를 보낸다. fingerprint가 없는 v1 파일이나 파일이 없을 때도 전체를 보낸다("rather than discard output the user has not seen").

replay 기한(`external/cmux/Packages/macOS/CmuxFoundation/Sources/CmuxFoundation/SSHPTYAttachReplayDeadline.swift`)이 입력 전달이 알린 replay를 기다리는 시간을 제한한다: "a peer that declares more than it sends cannot hold input forwarding off indefinitely"(cmux.swift 17880~17893행).

### replay 바이트 속 터미널 질의를 거르는 두 층

문제: replay는 옛 출력 바이트 그대로다. 그 안에 `ESC[c`, `ESC[6n`, `OSC 11 ?`, XTVERSION 따위가 있으면 로컬 Ghostty가 지금 그것에 답하고, 그 답이 살아 있는 원격 셸에 입력으로 들어간다. cmux는 두 층을 둔다.

1. 출력 쪽, `external/cmux/Packages/macOS/CmuxFoundation/Sources/CmuxFoundation/SSHPTYReplayOutputFilter.swift`(머리 3~27행, 48~124행): 알린 replay 앞부분 안에서 시작하는 질의 sequence를 Ghostty가 해석하기 전에 지운다. 경계 뒤의 살아 있는 바이트는 한 바이트도 바꾸지 않고 보낸다. replay 경계는 데몬의 1 MiB를 넘지 못하게 해서, 부풀린 알림이 살아 있는 질의를 계속 지우지 못하게 한다. 재attach가 이미 그린 앞부분을 숨기면 경계도 그만큼 줄인다(107~118행). 그러지 않으면 나중의 살아 있는 출력을 replay로 본다. `requireExisting && command == nil`일 때만 쓴다(cmux.swift 17818~17822행: "its replies can arrive after the reconnect stdin filter hands off to live input and land in the remote shell").
2. 입력 쪽, `external/cmux/Packages/macOS/CmuxFoundation/Sources/CmuxFoundation/SSHPTYReconnectInputByteFilter.swift`(1~200행)를 `external/cmux/CLI/SSHPTYAttachReconnectInputFilter.swift`가 쓴다: 재접속 뒤 최대 2초 동안, 알아본 터미널 답(CSI, OSC, XTVERSION `>|`를 포함한 DCS)이나 EOT로만 된 stdin 바이트를 버린다. 평범한 키 바이트가 처음 오면 거르기를 끝내고 그 바이트와 그 뒤를 모두 보낸다. ESC 하나는 뒤가 오는지 25ms 기다린다(Escape 키와 구별). OSC 52 클립보드 답은 따로 다룬다: 한 번 시작하면 거르기가 끝나도 끝 표시까지 버린다. 사용자의 클립보드를 담고 클 수 있기 때문이다. 기한만이 그것을 포기하게 한다.

### attach 프로세스에서 크기 바꾸기

`external/cmux/CLI/SSHPTYResizeMonitor.swift`: 로컬 PTY의 SIGWINCH → `pty.resize` RPC. 가장 새 것 하나만 담는 버퍼("bounds resize churn"). handler를 단 직후에 resize를 한 번 요청한다. handler가 생기기 전에 온 SIGWINCH는 무시되어 "lost, with no later correction"이었기 때문이다(cmux.swift 17770~17774행). `resizeBeforeInputIfNeeded`가 첫 키를 보내기 전에 미룬 resize를 먼저 보낸다.

### 앱을 다시 띄운 뒤 되살리기

snapshot은 `remotePTYSessionID`와 `isRemoteTerminal`(1567~1568행), 릴레이 포트를 담는다. 되살릴 때 데몬이 `pty.session.persistent_daemon` capability를 알릴 때만 저장한 PTY에 다시 attach하고(README "Current integration" 5번), 새 릴레이 자격을 만들되 옛 포트를 지켜서 원격 셸의 `CMUX_SOCKET_PATH=127.0.0.1:<port>`가 그대로 쓰이게 한다(remote-daemon-spec 65행). 표의 DP-005는 아직 "IN PROGRESS"다(215행). 끊긴 동안에는 자리 wrapper가 옛 스크롤백을 보인다(`external/cmux/Sources/Workspace+RemoteDisconnectPlaceholder.swift` 150~175행. 글만, "only when truncation cannot leave terminal control state open"일 때만 replay한다).

### Mosh

`external/cmux/Packages/macOS/CmuxFoundation/Sources/CmuxFoundation/MoshTerminalCommandBuilder.swift` 1~94행: 로컬에 Mosh 1.4+가 있어야 한다(`--experimental-remote-ip`). SSH 관리 길로 원격에 `mosh-server`가 설치되어 있는지 보고(127이면 정말 없음), 없으면 단계별 메시지와 함께 SSH 터미널 명령으로 돌아간다. Mosh는 PTY만 나른다. `mosh-tmux`는 이름 붙은 tmux 세션에 Mosh로 attach한다. Mosh 너머의 tmux 미러는 미뤘다. control mode는 빠짐없는 바이트 흐름이 필요한데 Mosh는 화면 상태만 맞추기 때문이다(remote-daemon-spec 39행).

### CLI 릴레이(원격 → 로컬 앱)

원격 프로세스가 `cmux ...`를 돌리면 `ssh -N -R`로 로컬 loopback 릴레이를 거쳐 맥에 닿는다(많은 서버가 `AllowStreamLocalForwarding`을 꺼 두어서 TCP다). `-S none`, `ExitOnForwardFailure=yes`인 따로 된 SSH 프로세스다(remote-daemon-spec 57~73행). 서로 HMAC-SHA256 challenge-response를 한다. 릴레이 주소는 forward가 확인을 통과한 뒤에만 `~/.cmux/socket_addr`에 쓴다. 세션마다 `CMUX_SOCKET_PATH`를 두어 함께 도는 세션이 그 공유 파일을 두고 다투지 않게 한다. 권한은 기본 거부이고 파라미터 스키마가 닫혀 있으며, 요청 HMAC은 workspace와 SSH controller 세대에 묶이고, 살아 있는 소유를 확인한다(README "Authenticated relay details", GHSA-9vmv-3hjw-j28c). 원격 알림을 다듬고 몰릴 때 막는 것은 [../cmux.md](../cmux.md)에 있다.

## 원격 tmux 미러(control mode)

`cmux ssh-tmux HOST`: 평범한 `ssh ... tmux -CC attach`와 손으로 쓴 control mode 클라이언트(`external/cmux/Sources/RemoteTmuxControlConnection*.swift`). tmux 세션 → workspace, window → 탭, pane → split. 베타이고 기본으로 꺼져 있다. tmux 3.2 이상이 필요하다(cwd 구독). 세션 되살리기에는 들지 않는다(웹 문서 `docs.remoteTmux.limitReconnect`).

### pane 채우기(바이트 replay가 아니라 화면 snapshot)

`external/cmux/Sources/RemoteTmuxControlConnection+Commands.swift` 264~330행, 409~462행.

- 이 클라이언트의 pane 출력을 멈추고(`refresh-client -A "%N:pause"`), 한 명령 큐 안에서: `#{alternate_on}`을 묻고, history와 함께 `capture-pane`, 커서와 모드 플래그를 묻고, 이어 간다. "pane PTY reads cannot interleave between the authoritative snapshot, its boundary cursor, and the continue edge."
- pane이 alternate screen에 있으면 담은 행 앞에 `ESC[?1049h`를 낸다.
- 그린 뒤, attach 전에 정해져서 살아 있는 `%output` 흐름이 다시 나르지 않을 것을 되돌린다: scroll region, 커서 보이기, insert mode, keypad 모드, wrap, origin, 마우스 추적 모드(all/button/standard, SGR, UTF-8), 커서 위치(형식 문자열 430~436행).
- pane마다의 "reflow 분류"(`#{alternate_on}` + `#{pane_current_command}`)가 크기가 바뀔 때 미러가 reflow할지 정한다. 안전한 기본은 reflow하지 않음이다(PaneSubscriptions 196~202행).
- `reseedAfterReconnect`(464~490행): 기록한 크기 주장을 다시 보내고(중복 제거 기준을 초기화), 모든 pane을 다시 채운다. 전송이 끊긴 사이를 넘을 때는 "trust a refetched snapshot, not the event stream"(sizing 설계 불변식 5).

### tmux에 맞춘 크기(`external/cmux/docs/remote-tmux-sizing-design.md`, `-timers.md`, `-reconcile-design.md`)

- tmux에 보내는 주장은 창 geometry와 고정한 chrome 상수만의 함수이고, 잰 pane frame을 쓰지 않는다. "so it cannot grow or oscillate".
- grid를 정하는 것은 tmux 하나다. 창마다 `refresh-client -C '@id:WxH'` 고정이 상한이 되고, tmux가 다른 클라이언트와 축마다 min을 잡고, 큰 쪽은 테두리를 보인다. 가장 작은 쪽을 쓰는 이유는 "the design tolerates gaps but never wrap".
- 맞는지는 멈췄을 때만 본다. 끄는 도중이나 재접속 도중의 wrap은 받아들인다.
- tmux 3.7에서 재고 tmux 소스와 다시 맞춘 사실들: 기본 `window-size latest`, `resize-window`는 더 작은 클라이언트를 무시하므로 맞지 않는 도구다, pane 사각형은 빈틈없이 맞는다.
- 빠질 수 없는 타이머 둘(`external/cmux/docs/remote-tmux-sizing-timers.md`): (1) attach 다시 그리기 밀기. attach는 보통 크기를 바꾸지 않으므로 SIGWINCH가 없고 TUI는 옛 화면을 그대로 둔다. cmux는 클라이언트를 한 행 줄였다가 350ms쯤 뒤에 되돌린다. control mode에는 ioctl이 일어났다고 알리는 이벤트가 없으므로 이 시간은 tmux 안의 250ms쯤 되는 resize 모으기보다 길어야 한다. (2) 크기 보내기의 180ms debounce. attach 때 SwiftUI 배치가 1.3초에 크기를 15개쯤 냈기 때문이다. 이것은 속도 제한이고 맞음이 기대는 것은 아니다.

## 기기 사이의 크기 맞추기(`external/cmux/docs/shared-terminal-sizing.md`)

위 "크기: 가장 작은 쪽"을 일반화한 것이다. 한 PTY를 맥의 pane, 휴대폰, iPad, 다른 맥, cmux-tui 클라이언트가 함께 볼 때.

- 역할: host는 PTY를 소유하고 정한다. relay(짝지은 휴대폰을 나르는 맥)는 끝의 참여자를 각각 따로 넘기고 정하지 않는다. view는 참여자 하나다.
- 참여자: id, 확인된 `user_id`, 표시·기기 이름, `device_kind`, `device_id`, `via`, `viewport`, `counts_override`(tmux `attach -f ignore-size`가 `false`).
- 모드: `smallest`(기본, "Fit everyone"), `latest`(가장 새 활동: attach, 포커스 클릭, 키, 붙여넣기, 마우스. hover와 뒤 탭은 아니다), `largest`, `priority`(순서 있는 키 `<user>/<device_kind>/<device_id>`, 없으면 `latest`), `fixed`.
- `latest`/`priority`/`fixed`에서는 같은 사용자의 맥이나 TUI가 attach해 세어지는 동안 휴대폰을 세지 않는다. 그래서 휴대폰을 꺼내도 데스크톱이 줄지 않는다.
- 세어지는 참여자가 없으면 마지막 크기를 둔다(`held`). 소유자가 떠나면 같은 단계에서 다음 소유자를 고른다. "the grid never freezes waiting for a departed owner".
- 알리는 상태: `{generation, cols, rows, reason, owners, policy, participants[]}`. 무엇이든 바뀌면 `generation`이 오른다. 활동만으로는 알리지 않는다.
- 보는 쪽 하나를 detach(view에 대한 tmux `detach-client`): 터미널은 계속 돌고 view는 Detached 카드를 보인다. 이유: `network`(저절로 재접속, priority 자리 유지), `disconnected-by`(저절로 재접속하지 않음. Reattach나 Reattach as viewer), `host-shutdown`, `superseded`.
- 보는 쪽이 경계를 그린다: 쓰지 않는 공간을 향한 변에 1pt 테두리, grid 밖에 옅은 빗금, `118×38 · Maya's Mac` 같은 칩(그리고 `· 12 cols hidden`), 잘린 변에 fade. viewport가 grid와 같으면 아무것도 그리지 않는다. 휴대폰은 키보드가 올라오고 내려가도 알리는 viewport를 바꾸지 않는다.
- 휴대폰의 첫 접속은 replay 요청과 함께 viewport를 보낸다. 그래서 "one connect is one grid change, straight to the fitted grid"(308~322행).
- reducer 하나, 구현 둘: Swift `external/cmux/Packages/Shared/CmuxTerminalSizing`와 Rust `external/cmux/cmux-tui/crates/cmux-tui-core/src/sizing_policy.rs`(706행. `entry_counts` 412~438행, `decide` 440~508행, `publish` 510~547행). 둘 다 `external/cmux/schemas/terminal-sizing/fixtures.json`(1443행)을 replay한다. "A behavior change starts with a new fixture."

## cmux-tui terminal host: `cmuxd-remote`의 다음 설계

저장소의 문서가 `cmuxd-remote`를 cmux-tui로 바꾸는 중이라고 적는다. subline-terminal의 데몬에 가장 가까운 부분이다.

`external/cmux/docs/cloud-cmux-tui-daemon.md` 10~40행이 `cmuxd-remote`의 문제를 적는다: 바이트 그대로의 스크롤백 replay(1 MiB)는 "can begin mid-escape-sequence and corrupt the client grid", lease 파일로 하는 인증, 데몬을 다시 띄우고 `require_existing=false`면 말없이 셸을 새로 띄움. 바꾸는 것: lane마다 replay 커서가 있는 버전 붙은 바이너리 frame, 끊긴 전송에 대한 resume lease(기본 120초), 그것을 넘으면 터미널 snapshot(ghostty-vt 상태: 스타일이 붙은 행, 커서, 색, `through_sequence`)으로 다시 맞추기, "never from raw byte replay". 데몬을 다시 띄우면 데몬 세대가 바뀌고, 새 셸을 건네는 대신 그것을 알린다.

PTY마다의 host 프로세스, `CMTH` frame, sequence 규칙, 한 번 쓰는 renderer 토큰, exit sidecar, `terminal.output.gap`, 업그레이드와 adopt의 자세한 내용은 [cmux-tui.md](cmux-tui.md)에 있다.

## 클라우드, iroh, 릴레이, iOS, VM

- Cloud VM: Freestyle이 호스팅하는 microVM(Blaxel은 뺐다)이 `cmux-tui server start`(정적 musl 빌드, 55 MB쯤)를 돌리고 사설 네트워크로 닿는다. 맥은 터미널과 앱 안 브라우저 트래픽을 user-space WireGuard hub로 보내고, 다른 앱을 위해 선택적으로 시스템 Network Extension(`cmux vpn up`)을 쓴다(`external/cmux/docs/cloud-userspace-wireguard.md`, `external/cmux/docs/cloud-cmux-tui-daemon.md`). 작업 환경(사용자·프로젝트마다의 capability 묶음)은 설계 제안이다(`external/cmux/docs/cloud-work-environment.md`). 유료 기능이다.
- Iroh: 모바일의 기본 앱 전송, "accepted for implementation, July 2026"(`external/cmux/docs/iroh-app-transport-architecture.md`). EndpointID가 신원이고, IP, 릴레이 URL, Bonjour, Tailscale 주소는 힌트일 뿐이다. 릴레이는 n0 기본값이 아니라 서명된 정책 목록에서 온다. 이미 나간 클라이언트를 위해 이전 Tailscale TCP가 남아 있다.
- 릴레이: `cmux-relay`(등록과 접속에 쓰는 slot ticket)와 Cloudflare Durable Object 릴레이가 둘 다 밖으로 거는 두 기계 사이의 세션을 나른다(`external/cmux/docs/multi-machine-sessions.md` 45~66행). 관리되는 맥의 릴레이 TLS는 시스템이 신뢰하는 기업 루트를 따른다(`external/cmux/docs/relay-tls-enterprise.md`). 기기의 접속 여부는 팀마다의 Durable Object가 heartbeat로 안다(`external/cmux/docs/presence-service.md`).
- iOS: GhosttyKit을 엔진으로 쓰는 Swift 앱. 맥 host가 경로가 붙은 attach ticket을 알리고, 전송은 바꿔 쓸 수 있게 나뉘어 있다(`external/cmux/docs/ios-swift-mobile-plan.md`). workspace 목록 동기화는 순서가 있는 delta 프로토콜로 옮기는 중이다(`external/cmux/docs/mobile-state-sync-v2.md`). 휴대폰은 공유 크기 맞추기에 참여자로 든다(위 "기기 사이의 크기 맞추기").
- 여러 기계의 세션: 어느 기계에서든 "studio-mac의 ~/src/api에서 Claude를 띄워라"를 하는 초안 설계(2026년 10월). 타입이 있는 `machine.session.request`(닫힌 에이전트 enum, cwd 허용 목록, 명령 필드 없음), 이미 있는 릴레이 연결 위의 back channel이 `SO_PEERCRED`로 확인하는 0600 Unix 소켓으로 간다, 상대마다의 신뢰 단계 None/Ask/Folders/Shell은 대상 쪽에서만 정한다(`external/cmux/docs/multi-machine-sessions.md` 190~345행).

## subline-terminal에 쓸 것

subline-terminal 쪽은 `crates/daemon/src/{dump.rs, upgrade.rs, screen.rs, session.rs, daemon/mod.rs}`와 `docs/design.md`에 맞춰 본다.

### 여러 클라이언트의 크기

1. 이쪽 규칙은 tmux의 `latest`, cmux의 기본은 `smallest`이고, 둘 다 쓰임에 맞다. design.md 41행: PTY는 마지막으로 친 창이나 포커스를 받은 창을 따른다(`own()`/`resize()`, `crates/daemon/src/daemon/mod.rs` 386~420행). cmux는 SSH에 smallest를 쓰고(위 "크기: 가장 작은 쪽") 공유 view에 다섯 모드를 준다(위 "기기 사이의 크기 맞추기"). 거기서 smallest가 맞는 것은 여러 사람이나 기기가 한꺼번에 보기 때문이다. 이쪽(한 사람, 창 둘)에는 latest가 더 맞고 테두리나 빗금 UI도 필요 없다. 바꿀 것은 없다. 가져올 것:
   - "활동"은 attach, 포커스 클릭, 키, 붙여넣기, 마우스다. hover와 뒤 탭은 활동이 아니다. 이쪽의 `own()`이 Peek에 불리지 않는지 본다(design.md 50행은 Peek가 크기를 바꾸지 않는다고 적으니 맞다).
   - 소유자가 떠나면 같은 단계에서 다음 소유자를 고르고 80×24로 돌아가지 않는다. design.md 41행은 "남은 창의 크기"라고 적는다. Go 데몬은 아무도 attach하지 않았으면 마지막으로 안 크기를 두고(remote-daemon-spec), 이쪽도 그래야 한다. 이쪽이 그러는지는 확인 필요다(`session.rs` 188행의 `resize`는 클라이언트 크기로만 불린다).
   - `counts_override=false`("보기로만 attach", tmux `-f ignore-size`)는 둘째 창이 크기를 가져가면 안 될 때(예: 지켜보기만 하는 창) 싸게 더할 수 있다.
2. 크기를 정한 뒤 다시 읽는다. `applyPTYSizeWithResizeLock`(`ws_pty.go` 2204~2239행)은 `TIOCGWINSZ`를 다시 읽어 최대 8번 다시 하고, 바뀐 뒤 출력 읽기 네 번 동안 크기를 다시 적용한다. 이유는 적혀 있지 않다. 창을 바꾼 직후 프로그램이 옛 크기로 그리는 것을 보게 되면, 이것이 싸게 할 수 있는 고침이다.
3. handler를 단 뒤 resize를 한 번 다시 보낸다. cmux는 handler가 생기기 전에 온 SIGWINCH를 잃었다(`cmux.swift` 17770~17774행). 이쪽 창은 attach할 때 크기를 보내므로 아마 해당하지 않는다. passthrough attach 클라이언트(design.md 91행)가 첫 크기 메시지 뒤에 SIGWINCH handler를 단다면 해당한다.
4. attach 다시 그리기 밀기. attach할 때 크기가 같으면 SIGWINCH가 없고 TUI가 옛 화면을 둔다(`remote-tmux-sizing-timers.md`). 이쪽 창에는 필요 없다. 데몬이 grid를 소유하고 보내기 때문이다. passthrough attach도 dump가 이쪽 grid 상태를 그리므로 필요 없다. 바깥 tmux를 비추게 될 때만 해당한다.

### 재접속과 replay

5. 바이트 그대로의 replay는 cmux가 그만두는 방식이고, 이쪽의 grid dump는 cmux가 옮겨 가는 방식이다. 근거: `external/cmux/docs/cloud-cmux-tui-daemon.md` 10~34행(바이트 replay는 "can begin mid-escape-sequence and corrupt the client grid"), tmux 미러는 `capture-pane`과 모드 플래그로 채운다(위 "pane 채우기"), cmux-tui는 ghostty-vt snapshot으로 다시 맞춘다. 이쪽 데몬은 `alacritty_terminal`로 해석하고 창에 보이는 칸을 준다(design.md 85행). passthrough attach는 상태를 VT 바이트로 바꾼다(design.md 91행). 그대로 둔다.
6. replay가 로컬 emulator로 하여금 옛 질의에 답해 살아 있는 프로그램에 넣게 해서는 안 된다. cmux는 옛 기록을 바이트 그대로 replay하므로 거르는 층이 둘 필요하다(위 "replay 바이트 속 터미널 질의를 거르는 두 층"). 이쪽 dump는 상태에서 만드므로 질의가 없다. 다만 design.md 89행과 `answers()`(`daemon/mod.rs` 378~383행)에 따르면 바이트 클라이언트(passthrough)가 붙으면 바깥 터미널이 살아 있는 질의에 답한다. passthrough 계획에서 볼 것 둘: (a) dump에 질의 sequence(DA, DSR, OSC 색 `?`, XTVERSION, DECRQSS, `CSI ? 996 n`)가 절대 없어야 한다. (b) passthrough 클라이언트가 detach하고 창이 넘겨받은 뒤, 바깥 터미널이 늦게 보낸 답이 프로그램에 가면 안 된다. (b)에 대한 cmux의 답은 재접속 뒤 짧은 시간 동안 알아본 답으로만 된 입력을 버리고 첫 평범한 키에서 끝내는 것이다(`SSHPTYReconnectInputByteFilter.swift`).
7. dump가 흐름이 다시 보내지 않을 상태를 되돌려야 할 때, 칸만이 아니라 모드도 되돌린다. cmux의 tmux 채우기 목록(위 "pane 채우기"): alternate screen 먼저, 그다음 행, 그다음 scroll region, 커서 보이기, insert mode, keypad 모드, autowrap, origin mode, 마우스 추적 모드와 인코딩, 커서 위치. `dump.rs`와 passthrough dump가 쓰는 것과 견줄 목록이다. 이쪽 dump가 이 중 무엇을 이미 하는지는 확인 필요다([cmux-tui.md](cmux-tui.md)의 dump 항목도 보라).
8. snapshot은 원자적인 경계에서 잡는다. cmux는 pane 출력을 멈추고, 담고, 상태를 묻고, 이어 가기를 tmux 명령 큐 하나 안에서 한다. 이쪽 데몬에서는 snapshot과 살아 있는 흐름의 시작이 같은 이벤트 루프 차례에서 나와야 PTY 바이트가 그 사이에 끼지 않는다. 루프 하나가 `Term`을 소유하므로 이미 그럴 것이다(확인 필요).
9. 느린 소비자 정책. Go hub는 256 frame 큐가 찬 attachment를 끊고(`ws_pty.go` 2033~2051행), cmux-tui는 `ResyncRequired`(이유: 큐 넘침)를 보내 클라이언트가 snapshot을 다시 받게 한다. 이쪽 창은 바이트 흐름이 아니라 화면 상태를 받으므로 깔끔한 대응은 "쌓인 frame을 버리고 새 화면을 보낸다"이다. 끊는 것보다 싸다.
10. sequence 번호와 세대 id. cmux-tui는 sequence의 빈틈을 되돌릴 수 없는 오류로 보고 snapshot을 다시 받으며, 말없이 새 셸을 띄우는 대신 "데몬 세대가 바뀌었다"고 알린다. [../cmux.md](../cmux.md)가 이미 이벤트에 `boot_id`를 제안한다. 같은 id가 `Notice::Hello`에도 있으면 창이 "핫 리스타트했고 세션은 그대로"와 "새 데몬이고 세션은 없다"를 구별할 수 있다. 핫 리스타트는 id를 지키고, 처음부터 띄우면 바꾼다.
11. 다시 attach할 때 말없이 새로 띄우지 않는다. `require_existing`은 없는 세션이 새 셸이 되던 일 때문에 생겼다. 이쪽의 id로 하는 `attach`는 같은 이름의 세션을 만들지 말고 실패해야 한다(창은 "세션이 끝났다"고 말한다). 그런 데몬 테스트가 없으면 더할 만하다(확인 필요).

### 핫 리스타트와 durable host 설계

12. PTY를 소유한 데몬을 업그레이드하는 두 가지 법. 이쪽은 `dump.rs`/`upgrade.rs`로 모든 것(PTY fd와 해석한 상태)을 새 바이너리로 옮긴다. cmux-tui는 터미널마다 host 프로세스 하나를 두고 mux만 바꾼다. 옛 host는 "until the old terminal exits" 옛 코드를 돌리고(`external/cmux/cmux-tui/spec/session-journal.md` 615~618행) mux에 그것을 위한 호환 모드가 있다. 이쪽은 해석기도 업그레이드한다(VT 버그를 고치면 도는 세션에 닿는다). 대신 버전을 넘어 읽혀야 하는 dump 형식이 든다. 그쪽은 그 형식이 없는 대신 프로토콜이 하나 더 들고 옛 코드가 며칠씩 산다. 바꿀 이유는 없다. 근거는 dump를 지금 `proto::VERSION`처럼 버전 붙여 두고 이전 버전에서 하는 테스트(AGENTS.md)를 유지하는 쪽을 받친다.
13. 정확함이 어디서 끝나는지 적어 둔다. cmux-tui는 재접속 동안 바이트를 잃었을 수 있으면 `terminal.output.gap`을 남긴다(`external/cmux/cmux-tui/spec/terminal-host.md` 435~452행). 이쪽: 옛 데몬이 읽기를 멈추고 새 데몬이 아직 시작하지 않은 사이에 PTY가 쓴 것은 PTY 버퍼에 남아 있으므로, fd가 옮겨 가는 한 잃는 것이 없다. 핫 리스타트 중에 출력을 쏟고 끝부분이 온전히 오는지 보는 테스트 하나가 값이 있다(그런 테스트가 있는지는 확인 필요).

### "끝남(재부팅)" 목록에 cmux가 이미 찾은 것

14. 작은 버전(데몬이 끝난 세션의 이름, cwd, 프로그램, 스크롤백을 써 두어 "끝남(재부팅)"으로 보이기, [../cmux.md](../cmux.md))을 더한다면 cmux가 이미 찾은 것:
    - 정한 비용 안에서 쓴다. 그쪽의 8초 자동 저장은 스크롤백을 담지 않는다. 기록은 종료와 전원 끄기 때, 그리고 지난 체크포인트 뒤에 출력이 있은 세션에 대해서만 60초마다 idle일 때 쓰는 체크포인트로, 세션마다 시간 예산과 backoff를 두고 쓴다(위 "크래시에도 남는 스크롤백 체크포인트"). Linux에서 이쪽 데몬은 전원 끄기 알림을 받지 못한다. 종료 때 systemd/logind가 보내는 SIGTERM이 그 자리이고, SIGKILL은 주기적인 체크포인트가 맡는다.
    - 글과 SGR만 저장한다. 색 OSC를 지우고(테마가 바뀌면 흰 바탕에 흰 글, issue #5165), escape 경계에서만 자르고, 양 끝에서 SGR을 초기화하고, 새 줄에서 끝내고, 옛 프롬프트 행을 지우고, 몇 천 행으로 제한한다.
    - 명령이 도는 세션의 스크롤백은 저장하지 않고(cmux는 닫을 때 확인이 필요 없을 때만 남긴다), 다시 그릴 프로그램(에이전트 resume, tmux attach) 위에 옛 스크롤백을 보이지 않는다.
    - 명령 다시 돌리기: cmux는 세션의 tty에서 스스로 본 argv(`ssh host`, `tmux attach -t x`)만 저절로 다시 돌리고 푼 실행 파일 경로를 지킨다. 사용자가 허락한 접두어도 돌린다. 이쪽 데몬은 foreground 프로그램의 argv를 직접 읽을 수 있으므로(Linux `/proc/PID/cmdline`, macOS `KERN_PROCARGS2`), 끝난 세션에 "`ssh host` 다시 돌리기"를 내놓는 것이 싼 경우다.
    - 디스크에 쓰기 전에 비밀처럼 보이는 env 키(`TOKEN`, `SECRET`, `PASSWORD`, `API_KEY`, `COOKIE`, ...)를 뺀다.
    - 명령을 되살리는 파일에는 incarnation id가 필요하다. cmux의 local-tmux는 기록을 살아 있는 서버의 메모리에만 있는 무작위 표시에 묶어서, id를 다시 쓰는 새 서버를 옛것으로 보지 않는다. 재부팅 전의 기록이 마침 같은 id를 가진 새 세션에 붙어서는 안 된다.
    - 버전을 넘어 파일을 지킨다: optional 필드만, 모르는 버전은 덮어쓰지 않고 옆 파일에 두기, 적게 되살린 실행이 처음 몇 분 동안 더 많이 담은 파일을 덮지 못하게 하기(위 "덮어쓰기 막기").

### macOS에서 주의할 것

15. 로그아웃. `external/cmux/docs/local-tmux.md` 76~80행은 macOS에서 로그아웃이 사용자 소유 tmux 서버와 그 자식을 끝낸다고 적는다. design.md는 이쪽 데몬이 창과 데스크톱 세션이 다시 시작해도 산다고 적는다(design.md 7행, 95행). Linux에서 `setsid`를 쓰면 logind가 `KillUserProcesses=yes`가 아닌 한 맞다. macOS에서는 로그아웃이 사용자의 프로세스를 끝내므로 "로그아웃을 넘긴다"는 그곳에서 아마 맞지 않는다. 이쪽 데몬에 대해서는 확인 필요다. 손으로 한 번 보고 plan.md의 기기에서 확인할 것에 한 줄 넣을 만하다.
16. TCC가 누구의 것으로 보는가. local-tmux의 문제 해결 절(110~196행)은 오래 사는 서버 안의 셸이 `~/Documents`에서 `Operation not permitted`를 받고 같은 명령이 직접 띄운 셸에서는 되는 일 때문에 있고, 원인은 분명하지 않다(디스크의 서버 바이너리가 바뀜, TCC의 "responsible process"). 이쪽 macOS 데몬은 앱에서 두 번 fork해 뜨므로, 다시 설치하거나 새로 서명한 바이너리로 핫 리스타트한 뒤 같은 일이 생길 수 있다. 생기면 그쪽의 점검 목록(EPERM과 EACCES 기록, 서버 pid와 시작 시각, `lsof`로 본 매핑된 `txt` 파일)부터 쓰면 된다.
17. 에이전트의 종료 순서. subline-terminal이 세션을 일부러 끝내게 되면(세션 닫기나 "모두 끝내기"), SIGHUP만으로는 에이전트의 lock이 한동안 쥐어진 채 남을 수 있다(Codex, issue #12805). cmux는 확인한 프로세스 그룹에 SIGTERM을 보내고 SIGKILL 전에 정한 시간만큼 기다린다. 이쪽에서는 세션을 끝내고 바로 새 세션에서 resume을 띄울 때만 문제가 된다.
