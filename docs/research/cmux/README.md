# cmux 자세히 (2026-11-28)

[../cmux.md](../cmux.md)는 기능 비교표이고, 이 폴더는 같은 커밋(`dd9d6548`)을 영역별로 코드 수준까지 읽은 것이다. 근거는 `external/cmux/...` 경로와 행 번호로 적는다. 라이선스가 GPL-3.0-or-later라 코드를 옮기지 않고 방식만 참고한다(cmux-tui의 `Cargo.toml`은 MIT라고 적지만 루트 `LICENSE`를 따라 GPL로 본다). 빌드하거나 띄우지 않고 읽기만 했다. `ghostty/` submodule이 비어 있어 Ghostty 포크의 Zig 코드는 문서와 Swift 쪽 호출로만 보았다.

## 문서

| 문서 | 영역 |
| --- | --- |
| [terminal-core.md](terminal-core.md) | macOS 앱이 libghostty를 붙이는 법: 포크의 패치 약 40개, surface의 생애, 렌더링(IOSurface, 포커스 없는 surface의 프레임 간격, 숨은 렌더러 해제), 키 입력의 층과 IME, OSC가 Swift까지 오는 길, 클립보드, 메모리 압력, crash |
| [workspace-ui.md](workspace-ui.md) | window → workspace → pane → surface 모델, group, 사이드바 행과 compact 상태, 안 읽음, 자동 재정렬 gate, 포커스 이력, 닫은 것 다시 열기, command palette의 퍼지 매칭(nucleo)과 점수, 키·설정의 저장과 검증 |
| [control-plane.md](control-plane.md) | 제어 소켓(v1 텍스트 줄과 v2 JSON 줄), deadline과 `retryable`, 소켓 찾기, CLI와 앱의 버전 차이 진단, 인증 모드, 포커스 정책, draft guard, `wait_text_change`, events의 `seq`·`boot_id`·cursor, idempotent 생성, tmux shim |
| [agents.md](agents.md) | 에이전트 hook 설치(에이전트마다), hook을 터미널에 묶기, 13가지 공통 이벤트, 순서 지키기, 상태 기계, 알림 pipeline, OSC 7501의 규칙, hook 없는 감지, inbox, Feed, hibernation, resume |
| [persistence-remote.md](persistence-remote.md) | 앱을 끄면 무엇이 남는가, snapshot 형식과 쓰는 때, scrollback 저장과 되살리기, resume과 신뢰 규칙, `cmux ssh`와 원격 Go 데몬, 재접속 때 질의 답 거르기, 원격 tmux, 여러 기기의 크기 |
| [cmux-tui.md](cmux-tui.md) | 저장소 안의 Rust 멀티플렉서: PTY마다 `__terminal-host` 프로세스, 데몬 교체와 넘겨받기, snapshot + 원시 바이트로 따라잡기, 프로토콜과 capability, PTY 처리, 테스트. subline-terminal의 데몬·proto와 견준 표 |
| [shell-ports-misc.md](shell-ports-misc.md) | bash·zsh·fish·nushell 연동을 넣는 법과 hook, 포트 감지(일정, 지우는 규칙), git 브랜치·dirty·PR, 브라우저, sudo broker, OSC 52 신뢰, 텔레메트리, 레포의 개발 관례 |

## 구조에서 본 것

- **macOS 앱은 GUI 프로세스가 PTY를 갖는다.** 데몬도 helper도 없어서 앱이 crash하거나 업데이트되거나 두 번째로 뜨면 셸이 모두 끝난다(`external/cmux/Sources/SingleInstanceConflictPolicy.swift` 5~11행의 사고 기록). 끌 때 scrollback을 파일로 남기고 새 셸이 그것을 `cat`해서 보여 줄 뿐, 프로세스는 되살리지 않는다. 로컬에서 세션을 살리는 길은 opt-in `local-tmux`/`local-zellij`뿐이다. 포크의 패치 상당수(teardown의 use-after-free, mailbox starvation, 렌더러 멈춤)도 한 프로세스에 모든 것이 있어서 생긴 문제다. subline-terminal은 데몬이 PTY를 가져서 이 부류를 처음부터 피한다([terminal-core.md](terminal-core.md), [persistence-remote.md](persistence-remote.md)).
- **Cloud와 cmux-tui는 subline-terminal과 같은 쪽으로 왔다.** PTY마다 `setsid`한 host 프로세스가 PTY와 해석기를 갖고, 데몬만 바꾸면 새 데몬이 host를 넘겨받는다. 데몬이 crash해도 셸이 살고, 옛 빌드의 host가 그 셸이 끝날 때까지 돈다. subline-terminal의 핫 리스타트(같은 PID로 exec, PTY fd와 해석한 상태를 dump로 넘김)는 해석기까지 새 코드로 바꾸고 프로토콜이 하나지만, 데몬이 panic하면 세션을 모두 잃는다. 그쪽의 crash 대비에 드는 최소한(기록을 Ready 전에 쓰기, flock으로 살아 있음 증명, fsync한 exit sidecar, sequence 경계가 정확한 snapshot)은 [cmux-tui.md](cmux-tui.md)에 있다.
- **원시 바이트 replay에서 snapshot으로 옮기는 중이다.** 원격 Go 데몬의 1MiB 원시 바이트 ring은 escape sequence 한가운데에서 시작할 수 있어 화면을 깨뜨린다고 스스로 적고(`external/cmux/docs/cloud-cmux-tui-daemon.md` 10~34행), cmux-tui는 해석기 상태를 VT로 다시 써서 보낸 뒤 그 지점부터 원시 바이트를 잇는다. subline-terminal의 dump 방식과 같은 방향이다.
- **에이전트마다의 코드가 많다.** Claude Code, Codex 등 13종의 hook 형식, 입력 줄을 화면에서 읽는 draft guard, transcript를 읽는 resume, Feed가 각 에이전트에 묶인다. 에이전트에 묶이지 않는 부분(공통 이벤트 13가지, hook이 시작한 시각으로 순서 지키기, 출처별 우선순위와 오래된 값의 패배, OSC 7501의 지우는 규칙)은 [agents.md](agents.md)에 따로 모았다.

## subline-terminal에서 확인한 것

조사가 짚은 것 중 이 레포의 코드를 읽거나 돌려서 확인한 것이다. 2026-11-30에 모두 고쳤다. 고친 뒤의 동작은 design.md의 [사는 자리](../../design.md#사는-자리)(핫 리스타트), [세션](../../design.md#세션)(끝내기)과 guide.md의 [셸 연동](../../guide.md#셸-연동-bash)(bash 5 미만, `PROMPT_COMMAND`)에 있다.

| 무엇 | 확인한 것 | 근거 문서 |
| --- | --- | --- |
| 핫 리스타트가 해석 중인 바이트를 잃는다 | 이벤트 루프의 해석기 상태(반쯤 읽은 CSI·OSC·UTF-8)와 synchronized update(모드 2026)로 붙잡아 둔 바이트가 `Saved`에 들지 않는다(`crates/daemon/src/event_loop.rs` 115~141행). 업그레이드 지점에서 sequence를 쪼개는 테스트로 재현할 수 있다 | [cmux-tui.md](cmux-tui.md) |
| dump가 나르지 않는 모드 | `crates/daemon/src/dump.rs`는 커서 모양, 1·1000·1002·1003·1006·1004·2004, keypad, kitty 플래그, DECTCEM, 제목만 다시 쓴다. scroll region, origin·autowrap·insert, tab stop, charset, 저장한 커서, 1005·1015 마우스 형식, 프로그램이 정한 OSC 4·10·11·12 색은 없다 | [cmux-tui.md](cmux-tui.md), [persistence-remote.md](persistence-remote.md) |
| 세션 끝내기가 SIGHUP 한 번 | `pty::hang_up`은 pid에만 SIGHUP을 보내고 `WNOHANG`으로 거둔다(`crates/daemon/src/pty.rs` 326~333행). SIGHUP을 무시하는 프로그램이나 slave를 쥔 background job이 있으면 세션이 끝나지 않는다. cmux-tui는 세션 그룹과 foreground 그룹에 SIGHUP, 250ms 뒤 SIGKILL | [cmux-tui.md](cmux-tui.md) |
| macOS `/bin/bash` 3.2 | `crates/proto/src/integration.rs`를 3.2.57로 source하면 133 C/D와 걸린 시간이 나가지 않고, 프롬프트 다시 그리기가 `${__st_set@P}`에서 `bad substitution`으로 실패한다. 133 A/B와 OSC 7은 나간다. `$SHELL`이 `/bin/bash`일 때만 해당한다 | [shell-ports-misc.md](shell-ports-misc.md) |
| 배열인 `PROMPT_COMMAND` | bash 5.3에서 `PROMPT_COMMAND=(a b)`에 연동의 문자열 대입을 하면 0번 원소만 바뀌어 `b`가 `__st_prompt` 뒤에 돈다(`integration.rs` 14행) | [shell-ports-misc.md](shell-ports-misc.md) |

## 확인할 것

조사가 짚었지만 확인하지 않은 것이다. 근거는 각 문서의 "subline-terminal에 쓸 것"에 있다.

- macOS에서 죽은 PTY가 읽을 수 있는 채로 남아 `Ok(0)`이 되풀이되면 reader가 계속 도는지(`event_loop.rs` 93행). Ghostty 포크가 같은 문제를 고쳤다. [terminal-core.md](terminal-core.md)
- 다른 Claude 안에서 띄운 `claude -p`의 hook이 부모 세션의 상태와 메모를 지우는지, hook 프로세스가 늦게 도착해 `idle` 뒤에 `busy`를 쓰는지, `StopFailure`와 bypass 모드의 `AskUserQuestion`·`ExitPlanMode`를 놓치는지. hook의 `Stop → idle`과 Claude가 보내는 OSC 7501이 한 칸에서 순서 없이 겹치는 것. [agents.md](agents.md)
- 셸이 다른 세션의 PTY master를 물려받는지(CLOEXEC를 끄는 업그레이드 중이나 CLOEXEC 없이 연 fd). [cmux-tui.md](cmux-tui.md)
- macOS에서 로그아웃 뒤에도 데몬이 사는지. cmux 문서는 사용자 소유 tmux 서버가 로그아웃에 끝난다고 적는다. [persistence-remote.md](persistence-remote.md)
- 끝난 세션의 화면에서 마우스 보고·bracketed paste 모드가 남아 글을 고를 수 없는지. [terminal-core.md](terminal-core.md)
- macOS 입력기: `setMarkedText`가 `replacementRange`를, `firstRect`가 range를 무시하는 것(일본어 변환, 받아쓰기). [terminal-core.md](terminal-core.md)
- 가려진 창이나 포커스 없는 창도 매번 그리는지. [terminal-core.md](terminal-core.md)
- OSC 52 읽기 요청(`?`)에 무엇을 하는지. [shell-ports-misc.md](shell-ports-misc.md)

## 더할 만한 것

| 크기 | 무엇 | 문서 |
| --- | --- | --- |
| 작다 | 창마다 직전 세션으로 오가는 키(Alt-Tab처럼) | [workspace-ui.md](workspace-ui.md) |
| 작다 | palette 퍼지 찾기: 낱말마다 맞추고 점수를 더하기, 보이는 제목의 일치를 숨은 필드보다 위로, 짧은 정확 일치 | [workspace-ui.md](workspace-ui.md) |
| 작다 | `next-waiting`에 "지금은 말고": 지금 세션을 맨 뒤로 돌리기 | [workspace-ui.md](workspace-ui.md) |
| 작다 | 제목의 spinner 글리프를 데몬에서 걸러 `ls --watch`와 사이드바의 갱신 줄이기 | [terminal-core.md](terminal-core.md) |
| 작다 | 프롬프트(133 A)에서 죽은 프로그램이 남긴 모드를 데몬이 직접 되돌리기 | [shell-ports-misc.md](shell-ports-misc.md) |
| 작다 | 데몬 incarnation id를 `Notice::Hello`에(핫 리스타트로는 그대로, cold start에 바뀜): "같은 세션"과 "세션이 사라짐"을 가른다 | [control-plane.md](control-plane.md), [cmux-tui.md](cmux-tui.md) |
| 작다 | 접속마다 `SO_PEERCRED`/`getpeereid`로 같은 사용자인지 보기 | [control-plane.md](control-plane.md) |
| 작다 | `new -d`·`run -d`의 idempotency 토큰(다시 보내면 같은 세션) | [control-plane.md](control-plane.md) |
| 작다 | `send --paste`(프로그램이 2004를 켰을 때만 감싸기)와, 알린 상태가 `waiting`이면 거절하는 guard를 데몬 안에서 한 번에 | [control-plane.md](control-plane.md) |
| 작다 | 쉬는 데몬의 wakeup 테스트(10초에 context switch 5번 이하) | [cmux-tui.md](cmux-tui.md) |
| 중간 | 이벤트에 `seq`를 붙이고 최근 것을 dump에 넣어 `Subscribe`가 `after_seq`로 이어 받기: 핫 리스타트가 구독자에게 빈틈이 되지 않는다 | [control-plane.md](control-plane.md) |
| 중간 | 화면이 바뀌기를 기다리는 요청(출력을 적용한 순간을 데몬이 안다) | [control-plane.md](control-plane.md) |
| 중간 | 세션이 연 포트: 셸의 도움 없이 데몬이 tty로 프로세스를 고르고 LISTEN 소켓을 찾는다. 재는 일정과 지우는 규칙 | [shell-ports-misc.md](shell-ports-misc.md) |
| 중간 | 사이드바의 브랜치·dirty: `.git/index`를 읽고 FS watch로 갱신 | [shell-ports-misc.md](shell-ports-misc.md) |
| 중간 | tmux shim(Claude Code의 teammate 모드): tmux 명령과 `#{...}` 형식을 `new`(split은 새 창)·`send`·`capture`로 옮기는 표 | [control-plane.md](control-plane.md) |
| 중간 | 끝남(재부팅): 끝난 세션의 이름·폴더·프로그램·scrollback을 남기는 작은 버전. 저장 비용, 색 OSC 지우기, 비밀 같은 환경 변수 버리기, incarnation id | [persistence-remote.md](persistence-remote.md) |

design.md와 부딪히는 것(pane, 브라우저, group, 재부팅 뒤 되살리기, 다른 기계)과 맞지 않는 것은 [../cmux.md](../cmux.md)와 각 문서에 있다.
