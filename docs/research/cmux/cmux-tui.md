# cmux: cmux-tui

cmux-tui는 cmux 저장소 안의 Rust 터미널 멀티플렉서다(`external/cmux/cmux-tui`). headless 데몬(mux)이 workspace 트리와 SQLite 기록을 갖고, PTY마다 따로 된 오래 사는 `__terminal-host` 프로세스가 PTY와 ghostty-vt 해석기를 갖는다. 데몬이 크래시하거나 바뀌어도 셸이 살아 있고 다음 데몬이 그것을 넘겨받는다. 클라이언트는 TUI, 웹, macOS 앱이다. subline-terminal의 데몬과 가장 가까운 부분이라 프로세스 모델, 핫 리스타트에 해당하는 것, 화면 보내기, 크기, PTY 처리, 테스트를 본다. 확인한 커밋: `dd9d6548`. [../cmux.md](../cmux.md)의 자세한 짝이다. 라이선스: workspace의 `Cargo.toml`은 모든 crate에 `license = "MIT"`를 적지만, 저장소 루트의 `external/cmux/LICENSE`는 "파일이나 따로 붙은 고지가 달리 말하지 않으면" GPL-3.0-or-later라고 하고, Cargo의 필드가 그 고지에 드는지는 분명하지 않다. 그래서 GPL로 보고 코드를 옮기지 않으며 방식만 참고한다. 빌드하거나 돌리지 않고 읽기만 했다. 경로는 subline-terminal 루트에서 본 것이고, 행 번호는 이 커밋의 것이다. "근처"는 몇 행 차이가 날 수 있다는 뜻이다.

## 라이선스

- workspace manifest가 모든 crate에 `license = "MIT"`를 둔다(`external/cmux/cmux-tui/Cargo.toml` 62행, `[workspace.package]`). crate마다 `license.workspace = true`다.
- 저장소 루트 `external/cmux/LICENSE`(1~30행): GPL-3.0-or-later이고 "except where a file or accompanying notice states otherwise". BUSL-1.1은 `web/`, 일부 `workers/`, `services/iroh-relay-minter/`, 그리고 `cmux-tui/relays/cloudflare-do/`만 덮는다. cmux-tui는 "under the license that this file or their own notices state"로 남는다고 적는다.
- `cmux-tui/` 안에는 `LICENSE` 파일이 없다. vendor한 코드(`vendor/crossterm`, `vendor/terminput-crossterm`, MIT/Apache)와 `bindings/examples/rust-agent-screen-detection`(Apache-2.0, herdr에서 온 것, `ATTRIBUTIONS.md`)에만 있다.
- Cargo의 `license` 필드가 루트의 GPL을 덮는 "accompanying notice"인지는 확인 필요다. 안전하게 GPL-3.0-or-later로 보고 방식만 본다. `relays/cloudflare-do`는 BUSL이라 쓰지 않는다.

## 시스템의 모양

```
cmux-tui (바이너리 하나, 모드 여럿, crates/cmux-tui/src/main.rs)
  ├─ "cmux-tui"            → 대화형 클라이언트. 떨어진 headless owner를 띄우거나 다시 쓴다
  ├─ "server start"        → headless owner 데몬(Mux), Unix 소켓(+ 선택적 WS)
  ├─ "attach [--terminal]" → 이미 있는 owner의 클라이언트
  ├─ "__terminal-host"     → 내부용: PTY마다 프로세스 하나(오래 살고, 데몬보다 오래 산다)
  ├─ "relay"               → stdio <-> 세션 소켓 바이트 복사(`ssh -T`용)
  ├─ "machine-agent"       → cmux.cloud로 밖으로 거는 SSH 등록
  └─ CLI 명사(`cmux workspace …`) → cmux.protocol/2 resource API 클라이언트
```

터미널 하나에 프로세스 역할 셋:

| 역할 | 프로세스 | 가진 것 |
| --- | --- | --- |
| terminal host | `cmux-tui __terminal-host --bootstrap-stdio`(PTY마다 하나) | PTY master, 자식, 기준이 되는 ghostty-vt 해석기, replay 보존, 보는 쪽 크기 정하기, exit sidecar |
| mux 데몬("owner") | `cmux-tui server start` | workspace 트리, SQLite registry와 journal, surface마다 ghostty-vt Terminal **미러**, JSON control 소켓, 클라이언트로 fan-out |
| frontend | `cmux-tui` / `attach`, 웹(xterm.js), macOS 앱 | 자기 미러 Terminal(byte mode)이나 서버가 그린 행(render mode). 로컬 포커스, 선택, 스크롤 |

그래서 PTY 바이트 하나를 최대 세 번 해석한다(host, 데몬 미러, 클라이언트 미러). 데몬이 크래시해도 안전하고 frontend가 서로 독립이게 하려고 이 비용을 받아들인다.

crate(workspace 멤버, `external/cmux/cmux-tui/Cargo.toml` 17~37행):

| crate | 하는 일 |
| --- | --- |
| `cmux-pty` | PTY 열기·띄우기. Unix 백엔드는 직접 쓴 것, Windows는 `portable-pty` |
| `ghostty-vt-sys` | `ghostty` submodule에서 Zig로 `libghostty-vt.a`를 빌드, bindgen |
| `ghostty-vt` | 안전한 wrapper: `Terminal`, VT replay(formatter), render frame, 키·마우스 인코더, Kitty graphics |
| `cmux-tui-core` | Mux, 서버(control 프로토콜), terminal host runtime과 프로토콜, surface, registry/journal(SQLite), 크기 정책, 에이전트 hook |
| `cmux-tui` | 바이너리: TUI(ratatui + vendor한 crossterm), CLI, remote/machine runtime, 에이전트 wrapper |
| `cmux-terminal-client` | iOS 앱과 macOS 데모를 위한 `cmux-remote` 위의 C ABI |
| `cmux-remote`, `cmux-remote-protocol` | 암호화한 원격 세션(`CMXR` frame, 프로토콜 5), provider(WS, relay, Iroh) |
| `cmux-relay`, `chatmux-relay` | 릴레이 서버 |
| `cmux-tui-machine-*protocol` | machine agent / provider 프로토콜 |
| `cmux-tui-cdp` | 브라우저 pane을 위한 Chrome DevTools Protocol 클라이언트 |
| `cmux-test-exec` | 테스트 도우미: ETXTBSY 없이 스크립트 쓰고 exec |
| `cmux-wg` | user-space WireGuard hub |

크기: Rust 약 494k행(`find crates -name '*.rs' | xargs wc -l`). `mux.rs` 35k, `server.rs` 26k, `app.rs` 47k, `terminal_host_runtime.rs` 11k, `surface.rs` 11k행.

아래에서 자주 나오는 파일의 전체 경로:

- `external/cmux/cmux-tui/crates/cmux-tui/src/main.rs`
- `external/cmux/cmux-tui/crates/cmux-tui-core/src/{mux.rs, server.rs, surface.rs, platform.rs, terminal_host_runtime.rs, sizing_policy.rs, shell_integration.rs}`
- `external/cmux/cmux-tui/crates/ghostty-vt/src/terminal.rs`
- `external/cmux/cmux-tui/crates/cmux-pty/src/{lib.rs, macos.rs}`
- `external/cmux/cmux-tui/spec/{terminal-host.md, transports.md, render.md, resource-api-v2.md, session-journal.md}`, `external/cmux/cmux-tui/docs/{protocol.md, concepts.md, agent-hooks.md}`

## 서버의 수명: 띄우기, attach, detach, 끝내기

### 떨어진 owner(tmux 모델)

- 평범한 대화형 `cmux-tui`는 세션을 자기 프로세스에 두지 않는다. `run_server`(`main.rs` 2162행)가 먼저 있는 소켓에 붙어 보고(2191~2202행), 없고 `detached_owner_launch_applicable`(2788~2802행)이 맞으면(대화형 TTY, ephemeral 아님, 설정 `server.detached_owner`가 true) `start_detached_owner_session`(2804~2855행)을 부른다.
- 그 함수는 owner를 띄우기 **전에** raw mode에서 바깥 터미널의 기본 색을 묻고(OSC 질의), `TERM`을 클라이언트의 환경에서 정한다. 이 클라이언트보다 오래 사는 owner가 다른 실행 환경을 물려받지 않게(2810~2826행). 그다음 `local_owner::ensure_owner`가 owner를 띄우거나 다시 쓰고, 클라이언트는 `Session::Remote`로 붙는다.
- 이유(주석 2204~2209행): "every `cmux` for the same session is an equal client and the session survives any client detaching".
- `Session`은 `Local(Arc<Mux>)`이나 `Remote(Arc<RemoteSession>)`다(`external/cmux/cmux-tui/crates/cmux-tui/src/session/mod.rs` 93행). ephemeral, provider, WS 서빙 모드에서는 아직 프로세스 안에 둔다.

### 소켓과 상태

- 소켓: `$XDG_RUNTIME_DIR | $TMPDIR | /tmp` + `cmux-tui-<uid>/<session>.sock`. `sockaddr_un`에 너무 길면 `/tmp/...`로, 그래도 길면 `cmux-tui-hashed-<uid>/<sha256>.sock`으로(`spec/transports.md` 33~60행, `platform.rs` 278~303행).
- 마지막 부모 폴더를 확인한다: symlink가 아니고, euid 소유이고, mode를 0700으로 좁힌다. 소켓은 0600. 살아 있는 소켓은 덮지 않고, 죽은 것은 지운다(`spec/transports.md` 128~150행). 시작 lock 파일이 bind를 차례로 하게 한다(`server.rs` 5604~5805행, `SocketStartLock`, 10초 기한).
- 자식은 `CMUX_TUI_SOCKET`(과 이전 이름 `CMUX_MUX_SOCKET`)을 받는다(`main.rs` 2250행 근처). spec은 이것이 세션 전체에 대한 권한이라고 경고한다(`spec/transports.md` 152행).
- 오래 가는 상태는 플랫폼의 state 폴더 아래 SQLite다(macOS `~/Library/Application Support/cmux-tui/sessions`). WAL, `synchronous=FULL`, `fullfsync`, 세션 DB마다 배타적인 writer lease 하나. 둘째 데몬은 시작에 실패한다(`spec/transports.md` 76~84행).
- terminal host 기록은 `<state>/terminal-hosts-<token(session)>/` 아래에 있다(`terminal_host_runtime.rs` 2069행). host 소켓은 `/tmp/cmux-th-<uid>/<terminal_hex>.sock`으로 짧게 둔다. macOS의 `TMPDIR`가 이미 sun_path 한도에 가깝기 때문이다(2155~2160행).

### 끝내기와 handoff

- `cmux server stop`은 `identify`에서 받은 `pid`와 `generation`을 붙여 `shutdown-daemon`을 보낸다(`external/cmux/cmux-tui/crates/cmux-tui/src/cli/lifecycle.rs` 262~330행). 서버는 그 신원으로 막는다(`DaemonHandoffRequest::fenced`, `mux.rs` 257~270행; `begin_daemon_handoff` `mux.rs` 12480~12496행). 오래된 CLI가 바뀐 데몬을 끝내지 못한다.
- handoff를 예약하고, 응답을 인정받고, 그다음 종료한다(`commit_daemon_handoff_after_ack`, `server.rs` 6862~6893행 근처). 예약 중에는 새 control 클라이언트를 거절한다.
- `request_daemon_shutdown`(`mux.rs` 12518행): "Durable terminal hosts are disconnected by `shutdown` and remain available for the replacement daemon to adopt." host 소켓을 닫기 전에 데몬은 `Detach`를 보내고 `DetachAck`를 기다린다. host는 그것을 앞선 모든 live frame 뒤에 넣으므로, 데몬은 받은 것까지의 frame을 모두 journal에 남긴다(`spec/terminal-host.md` 342~345행).
- 소켓이 닫힌 뒤 CLI는 시작 lock을 지운다. PID를 기다리지 않는다. zombie도 `kill(pid,0)`에 답하기 때문이다(`lifecycle.rs` 316~320행 근처).

### 시그널

- 데몬은 SIGTERM/SIGINT/SIGHUP handler를 달아 self-pipe에 쓴다. `sa_flags = 0`(SA_RESTART 없음)은 일부러다. 시작과 정리 중의 막히는 syscall(`/dev/tty` 다시 열기)이 끊기게(`main.rs` 160~200행).
- `__terminal-host`로 가는 분기는 시그널 handler를 달기 **전에** 한다. host가 "mux 종료를 요청하라"는 의미를 물려받지 않게(`main.rs` 1752~1764행).
- `external/cmux/docs/cloud-guest-upgrades.md`(Rules for changes): SIGTERM은 host를 살려 두고 넘겨받을 수 있게 해야 한다. systemd의 `KillMode=control-group` 재시작은 모든 host를 죽이므로 `systemctl restart`에 기대지 않는다.

## terminal host: 오래 살게 하는 방식(그쪽의 핫 리스타트)

이쪽의 `upgrade.rs` + `dump.rs`와 견줄 가장 중요한 부분이다.

### 무엇인가

PTY마다 오래 사는 자기 프로세스 `__terminal-host`에서 돈다. 파일 머리 `terminal_host_runtime.rs` 1~6행:

> A terminal host owns the PTY master, child, authoritative Ghostty parser, replay snapshot, and viewer-size arbitration. The mux process only keeps an authenticated mirror connection. Host records contain no daemon-local ids, so a replacement mux can adopt the same shell after a crash.

그래서 데몬 **크래시**(계획한 업그레이드만이 아니라)에도 모든 셸이 산다. 그 뒤의 어느 빌드의 새 데몬이든 host를 넘겨받고, host는 자기를 띄운 빌드를 "possibly for weeks" 계속 돌린다(`external/cmux/docs/cloud-guest-upgrades.md`, "A new daemon adopts every live terminal host").

### 띄우기(`launch_terminal_host_with_identity`, `terminal_host_runtime.rs` 2143~2286행)

1. 기록 폴더에 publication lock을 잡는다. 무작위 32바이트 owner 토큰. 터미널 UUID는 프로세스가 생기기 **전에** registry가 예약한다. 이것이 "eliminat[es] the launch-window orphan race"(2140~2142행).
2. **지금 돌고 있는 자기 바이너리**를 exec한다: `platform::self_exe_for_spawn()`이 Linux에서 `/proc/self/exe`를 돌려준다(`platform.rs` 266~275행). 주석 2189~2196행: 바이너리를 제자리에서 업그레이드한 뒤에는 경로가 "`<path> (deleted)`"로 풀려 exec가 실패했고 "which broke every new tab/split on a long-lived daemon". 데몬과 새 host가 서로 다른 빌드로 돌지 않는 것도 이것으로 보장한다.
3. `pre_exec(setsid)`(2214~2222행): host는 데몬의 제어 터미널, 세션, 프로세스 그룹을 함께 쓰면 안 된다. 그래야 데몬을 향한 hangup이 모든 PTY를 죽이지 않는다(테스트 `terminal_host_survives_daemon_process_group_hangup`, `external/cmux/cmux-tui/crates/cmux-tui/tests/terminal_host_recovery.rs` 1196행). stderr는 `/dev/null`이다. host는 데몬보다 오래 살고, EOF가 무슨 뜻을 갖는 데몬 로그 pipe를 쥐고 있으면 안 되기 때문이다(2206~2209행).
4. 자식의 stdin/stdout pipe로 하는 내부 bootstrap, 바이너리 frame: `Bootstrap(min/max version, terminal_id, owner_token)` → `Ready(version, terminal_id, incarnation)` → `Launch(endpoint, record_path, TERM, cols, rows, scrollback, cwd, argv, env, 기본 색, 칸 px, kitty 한도)` → `Ready`나 `LaunchFailed{kind: PTY 용량 | 그 밖}`(`spec/terminal-host.md` 49~65행, 인코딩은 `terminal_host_runtime.rs` 656~700행 근처).
5. host 안에서(`serve_terminal_host_stdio`, 5277~5458행): 먼저 `isolate_terminal_host_process_fds`가 0/1/2 말고 물려받은 fd를 모두 닫는다. 아직 스레드가 하나일 때 `/proc/self/fd`나 `/dev/fd`로 센다(2079~2120행). PTY를 띄우고, 자기 Unix 소켓(0600)을 bind하고, Ready에 답하기 **전에** 발견 기록 `<terminal>.json`을 쓴다(5352~5356행): "a daemon killed immediately after launch acknowledgement can never leave behind an undiscoverable terminal process". Ready를 쓰다 실패(EPIPE)하는 것은 일부러 무시한다(5370~5376행).
6. **launch activation barrier**(프로토콜 v4): PTY를 읽는 스레드는 owner가 `Activate`를 보낼 때까지 기다린다. 띄운 쪽은 terminal/tab/pane/screen/workspace projection이 오래 가게 기록된 뒤에만 그것을 보낸다. 그동안 자식은 커널의 PTY 버퍼를 채울 수 있다(자연스러운 back pressure, 한없는 userspace 큐 없음). 띄운 쪽이 사라졌으면 5초의 launch-owner 시간 초과가 풀어 준다(`spec/terminal-host.md` 87~95행, `terminal_host_runtime.rs`의 `HOST_LAUNCH_OWNER_TIMEOUT` 472행, accept 루프 5378~5395행).
7. accept 루프는 listener와 eventfd 같은 waker에 대해 `poll()`에서 막힌다. 주석은 그것이 "used to wake every 20 ms for the whole life of every terminal"이었다고 적는다(5420~5428행). 이것을 지키는 idle wakeup 테스트가 있다(아래 "테스트").

### 기록, 살아 있음, PID 재사용

- `TerminalHostRecord`(124~169행): `record_version`(4), 터미널 UUID, incarnation UUID, endpoint, owner 토큰(Debug에서 가림), `host_pid`, `host_start_nonce`, `#[serde(default)]`인 더해 가는 `supports_*` boolean들. 그래서 옛 host의 기록은 "지원하지 않음"으로 읽힌다. 새 데몬은 이것으로 옛 host가 어느 메시지를 받는지 안다(spec의 기록 형식은 `spec/terminal-host.md` 412~433행).
- PID를 믿지 않는 살아 있음: host는 `<record>.<incarnation>-<nonce>.live`를 `O_CREAT|O_EXCL|O_NOFOLLOW`로 만들고 `flock(LOCK_EX|LOCK_NB)`를 잡아 평생 쥔다(`HostLivenessLease`, 5038~5075행). 확인하는 쪽이 같은 flock을 해 본다: 잡히면 **죽음**(확실한 증거), EWOULDBLOCK이면 **살아 있음**, 이상한 것(소유자가 다름, nlink≠1, mode 비트)은 **알 수 없음**이고 거둬도 된다는 뜻이 결코 아니다(`terminal_host_record_liveness`, 2442~2519행; enum 256~267행). Drop은 명시적으로 lock을 푼다. fork한 자식이 dup을 쥐고 있으면 lock이 남기 때문이다(5063~5073행).
- exit sidecar `<terminal>.exit`(196~225행; spec 358~389행): PTY를 다 비운 뒤 host가 JSON {terminal, incarnation, outcome, time}을 쓰고, fsync하고, 원자적으로 rename하고, 폴더를 fsync하고, **그다음에야** `Exit` frame을 알린다. 데몬은 같은 결과를 SQLite에 commit한 뒤에만 sidecar를 지운다. 그래서 종료 상태는 데몬이 어느 순간에 크래시해도 남는다. 시작할 때 데몬은 살아 있는 기록보다 sidecar를 **먼저** 맞춘다(`mux.rs` 3572~3600행).

### host 안: 스레드와 순서(`spawn_host_runtime`, 5471~5793행)

- `terminal-host-pty` 읽기 스레드: PTY fd에 `poll()`, 64 KiB `read`, `source_order_lock`을 잡고, **원시 바이트를 먼저 "smart" 구독자에게 알리고**, 그다음 한도 있는 `sync_channel(256)`(16 MiB 바이트 예산)으로 해석기에 넣는다(5703~5748행). 주석: "Publication deliberately precedes parser enqueue. The bounded queue limits memory while letting a fast renderer consume source bytes independently of parser throughput."
- `terminal-host-parser` 스레드: `term.vt_write_with_normalized(bytes)`(C1 제어 문자를 정리해서 모든 미러가 같은 바이트를 보게), 색·커서·pwd·제목·벨의 diff, legacy frame 알리기, 그다음 term lock을 쥔 채 `smart.mark_applied(source_cursor)`("The parser lock is also the snapshot lock")(5600~5650행). Ghostty의 질의 답(DA, DSR, …)은 `on_pty_write` callback이 모으고, 출력 뒤만이 아니라 **모든** 해석기 명령 뒤에 PTY로 쓴다. 답이 나중의 프로그램 쓰기 뒤로 밀리지 않게(5588~5598행).
- `terminal-host-child` 스레드: **거두지 않고** 종료를 기다린다(`WNOWAIT`인 `waitid`, `wait_for_child_exit_without_reaping` 5013행). 프로세스 그룹에 보내는 시그널이 아직 유효한 pgid를 겨눌 수 있게. PTY를 다 비우거나 kill 단계가 끝난 뒤에만 거둔다(5749~5790행). `Exit`는 마지막 `Output` 뒤에만 알린다(`spec/terminal-host.md` 358~359행).
- 끝내기(`terminate_and_wait`, 4896~4933행 근처): 세션 그룹 **과** 지금 foreground 그룹(`tcgetpgrp`)에 SIGHUP, 250ms 기다림(`HOST_TERMINATE_GRACE` 459행), 그다음 두 그룹에 SIGKILL, 최대 2초 기다림, 그래도 세션을 벗어난 자손이 slave를 쥐고 있으면 한도 있는 강제 비우기. PTY guard `SpawnedPtyChild`는 설정이 중간에 실패하면 drop에서 두 그룹에 SIGKILL을 보내고(551~633행), host 자기 그룹에는 보내지 않는다(`validated_process_groups`).

### snapshot = 정확한 경계에서의 VT replay

- 클라이언트가 붙으면 host는 term lock 아래에서(보는 쪽 크기, 크기, 칸 픽셀은 lock 순서 deadlock을 피하려고 try-lock, 5880~5947행 근처) `term.vt_replay_bounded_theme_portable_with_aliases(8 MiB)`를 만들고 클라이언트 tap을 **적용한** 커서에서 구독시킨다. 모두 해석기 lock을 놓기 전에 한다(5948~6005행). snapshot과 live 흐름 사이에 빈틈도 중복도 없다.
- smart 보존(`SmartStreamState` 3313~3400행, `SmartRetention` 3402~3433행): 마지막 원시 frame 4096개 / 8 MiB의 링. 새 smart 클라이언트는 `applied_cursor`에서의 snapshot과 그 뒤의 보존한 frame(알렸지만 아직 해석하지 않은 frame)을 받는다. 커서가 링 밖으로 밀렸거나 클라이언트 큐가 넘치면 `ResyncRequired{requested_after, retained_after, reason}`을 받고 다시 붙어야 한다(`spec/terminal-host.md` 350~354행).
- live frame마다 이어지는 `sequence`가 있다. 빈틈이나 중복은 미러에게 되돌릴 수 없는 오류다 → 끊고 새 `Snapshot`(`spec/terminal-host.md` 338행). 오류를 "땜질"하지 않는다.

### VT replay 자체(ghostty-vt)

`external/cmux/cmux-tui/crates/ghostty-vt/src/terminal.rs`:

- `vt_replay` 문서(3470~3480행): 그 바이트를 같은 크기의 새 터미널에 넣으면 "reproduces the screen contents, styles, cursor, modes, palette, keyboard state, charsets, tabstops, and title". Ghostty의 formatter를 쓴다(`ghostty_formatter_terminal_new` / `format_buf`, 4096~4115행 근처).
- formatter가 내지 않는 것은 뒤에 붙인다: OSC 2 제목(`title_replay_suffix`, 3564~3575행)과 **지금 쓰는** 마우스 좌표 형식의 바로잡기. 1005/1006/1015/1016 플래그를 번호 순으로 내면 "마지막에 정한 것이 이긴다"와 다른 형식이 남을 수 있기 때문이다(`mouse_format_replay_suffix`, 3577~3613행).
- **반쯤 받은 sequence**: `VtReplay { bytes, kitty_image_aliases, kitty_state, pending_sequence }`(168~196행). snapshot 때 해석기가 escape sequence / OSC / Kitty APC / UTF-8 code point 한가운데에 있으면 그 부분 바이트를 따로 돌려주고, replay 뒤, 그것을 마저 채울 live 흐름 바로 앞에 써야 한다. `vt_stream_is_ground` / `vt_replay_resumes_stream`(2200~2215행). 끝나지 않는 제어 문자열이 예산을 넘으면 `discard_unreplayable_replay`가 CAN을 보낸다(2217~2224행).
- **한도**: `vt_replay_bounded`(3519~3531행)는 바이트 예산 안에서 가장 새 완전한 행을 남긴다. 행 창을 기하급수로 키워 전체 기록까지 간다. 활성 화면도 들어가지 않으면 reset으로 돌아가서, attach가 넘침에 갇혀 되풀이하지 않게 한다.
- **테마에 묶이지 않는** replay(3533~3555행): palette와 기본 색 OSC 상태를 빼고, 앱이 정한 것만 담은 성긴 `TerminalColorOverrides`를 옆에 보낸다. 그래서 renderer마다 자기 테마를 지킨다.
- 빌드: `external/cmux/cmux-tui/crates/ghostty-vt-sys/build.rs` 1~80행이 cargo profile과 상관없이 `ghostty` submodule에서 `zig build -Demit-lib-vt=true -Doptimize=ReleaseFast`를 돌리고("the VT parser is on the PTY hot path") bindgen한다.

### host를 쓰는 surface의 데몬 쪽

- `Surface::adopt_hosted*`(`surface.rs` 4098~4180행) → `adopt_terminal_host_with_kitty_limits`(`terminal_host_runtime.rs` 2306~2343행): owner 토큰으로 붙고, `HostHello` + `Snapshot` + `Colors`를 받고, replay를 데몬의 **미러** `Terminal`에 넣고, `Output` frame을 따라간다. 지금 버전의 기록은 버전 probe를 건너뛰어 시작을 한도 있는 handshake 한 번으로 끝낸다(2316~2320행). 넘겨받기의 진입점은 `adopt_terminal_host`(2288행)다.
- `external/cmux/cmux-tui/crates/cmux-tui-core/src/surface/host_frames.rs` 1~37행: 읽기 스레드가 host 흐름을 나눈다. ack(`InputAck`, `TerminateAck`, `Capability`)는 바로 풀고, 순서가 있는 것은 모두 8 MiB 한도의 큐로 surface reader에 보낸다. 큐가 차면 스레드가 읽기를 멈춰 back pressure가 host까지 간다. 출력이 쌓인 뒤에서 ack가 시간 초과되던 것을 이것으로 고쳤다(issue #39510).
- 데몬이 host와의 연결을 잃으면 다시 붙고 `terminal.output.gap{reason: host_reconnect}` journal 기록을 쓴다. tap이 없는 동안 나온 바이트는 snapshot으로 화면은 되살리지만 정확한 기록으로는 되살리지 못하기 때문이다(`spec/terminal-host.md` 435~452행). 한계를 그대로 적는다: "Consumers must not claim byte-exact output history across an unplanned no-tap interval until a durable host spool exists." 다시 붙은 터미널을 덮는 checkpoint는 많아야 30초마다 하나, 다시 붙기가 1초 잠잠해진 뒤에 commit한다(같은 절).

### host 소켓의 권한과 capability

- 역할: 데몬 미러(READ), renderer(READ|INPUT|RESIZE), admin(TERMINATE, MINT_CAPABILITY를 포함한 모두)(`spec/terminal-host.md` 21~45행).
- 데몬은 **한 번 쓰는, 60초 이하의** renderer 토큰을 만들 수 있다(`mint-terminal-renderer`). 그래서 renderer(예: macOS 앱)가 오래 가는 owner 토큰을 알지 못한 채 **host에 바로** 붙어 바이트 흐름에서 데몬을 거치지 않는다(`RendererGrant` 270~279행 근처, spec 391~393행, 407행). 토큰은 상수 시간으로 비교하고, 확인 전에 소모해서 실패한 시도를 다시 할 수 없다. host마다 만료되지 않은 토큰은 최대 64개다(spec 42~45행).

### 호환의 규율

- terminal host 프로토콜은 JSON control 프로토콜(v12)과 따로 자기 버전(v4)을 둔다(`spec/terminal-host.md` 395행: "Terminal-host protocol changes use their own version and do not change `identify.protocol`").
- 확장은 협상한 hello 플래그(`FLAG_VIEWER_SIZE_ACKS`, `FLAG_SMART_RENDERER`, `FLAG_TERMINAL_METADATA`, `FLAG_VIEWER_SIZE_PRIORITY`)와 기록의 `supports_*` boolean으로 한다. v4 snapshot은 플래그를 협상했을 때만 뒤에 필드가 붙고, 디코더는 협상하지 않은 뒤 바이트를 거절한다(`spec/terminal-host.md` 78~84행, 211~216행, 290~320행).
- `external/cmux/docs/cloud-guest-upgrades.md`: "Extend it only through negotiated flags; a version bump that refuses older hosts ends every running terminal on upgrade." journal/registry 마이그레이션은 앞으로만 간다. 롤백은 새 데몬이 돌기 전에만 안전하다. 시작 시간은 데이터에 따라 다르다: "a 12 GB journal took about 3 minutes".
- 업그레이드: 데몬은 바꿀 수 있고 발견 기록으로 host를 다시 넘겨받는다(`adopt_terminal_host`, `terminal_host_runtime.rs` 2288행). 옛 host는 "until the old terminal exits" 호환 모드에서 옛 코드를 돌린다(`spec/session-journal.md` 615~618행). 도는 host를 업그레이드하는 방법은 host 경로에서 찾지 못했다(fd 넘기기나 re-exec가 없다. 확인 필요).
- 문서는 다른 언어의 renderer가 v1~v3만 말해서 새 v4 host에 renderer가 붙는 것은 "future work"라고 인정한다(`spec/terminal-host.md` 454~473행).

## 클라이언트가 화면을 받는 법

JSON-lines control 소켓 위에 두 모드가 있다(`docs/protocol.md` 130~195행, `spec/render.md`).

### byte mode(기본, "mirror")

`attach-surface {surface, cols, rows}` →

1. `{"event":"vt-state","data":"<base64 VT replay>"}`(+ 성긴 색 sidecar, + 클라이언트가 `terminal-pending-sequence-v1`을 알렸으면 `pending`, `spec/transports.md` 17~26행)
2. `{"event":"output","data":"<base64 원시 PTY 바이트>"}` …
3. `{"event":"resized","cols","rows","replay":"<새 크기에서 만든 VT replay>"}`, 같은 순서 있는 흐름 안에서. 클라이언트는 로컬 터미널을 초기화하고, replay를 적용하고, 이어 간다.
4. `{"event":"detached","reason":…}`. `disconnected-by` 뒤에는 저절로 다시 붙지 않는다.

구현: `Surface::attach_stream_with_lifecycle`(`surface.rs` 6165~6218행)이 replay를 만들고 tap을 **같은 term lock 아래에서** 넣는다("the reader thread cannot apply bytes between the two"). frame: `AttachFrame::{Output, OutputWithColors, Resized{replay,…,pending_sequence}, ResizedWithColors, ColorsChanged}`(`surface.rs` 384~413행). tap 용량은 256 frame / 16 MiB(`surface.rs` 617~618행).

`cmux-tui` 클라이언트(`external/cmux/cmux-tui/crates/cmux-tui/src/session/remote.rs`, 머리 2행: "mirrored surface terminals (VT replay + live stream)")는 surface마다 로컬 ghostty `Terminal`을 두고(730~732행, 3457행) 그것을 그린다.

크기가 바뀔 때 replay 전체를 보내는 이유: Ghostty는 크기가 바뀌면 reflow하므로 옛 행 번호가 모두 무효가 된다(`spec/render.md` "render-delta").

### render mode(프로토콜 7 이상, "서버가 그림")

`attach-surface {mode:"render"}` → `render-state`(viewport 전체 행을 스타일 run으로, 풀어 놓은 RGB, 커서, `scrollback_rows`, `history_epoch`), 그다음 `render-delta`(바뀐 행만, 또는 `full:true`. 크기가 바뀌면 늘 full)와 `scroll-changed`(`spec/render.md` 40~150행). run은 스타일이 같은 가장 긴 구간이고 평범한 UTF-8 글과 넓은 grapheme을 위한 선택적인 `width_hint`를 담는다.

구현에서 볼 것(`spec/render.md` 51행): ghostty-vt의 damage는 **한 번 읽으면 사라진다**(`walk_rows`가 dirty 표시를 지운다). 그래서 서버가 frame을 **한 번** 만들어 모두에게 보낸다. "damage computation is shared, not repeated per consumer". `attach_render_stream`(`surface.rs` 6221~6265행)이 `build_frame_locked`와 공유 `RenderTap`을 쓴다.

`read-scrollback`은 index로 스타일 붙은 행과 `epoch`를 돌려준다. 오래된 행이 밀려나면 index가 바뀌므로 epoch가 같을 때만 페이지를 합칠 수 있다.

### 이벤트 구독

`subscribe`는 굵은 이벤트를 준다: `surface-output`("무언가 바뀌었다"뿐), `surface-resized`, `title-changed`(느린 구독자에게는 가장 새 것으로 합친다), `bell`, `tree-changed`, `empty`(`docs/protocol.md` 101~128행).

### back pressure의 수(`server.rs` 1873~1932행)

연결마다 메시지 256개 / 16 MiB의 보통 큐와 따로 256 / 16 MiB의 control 예비분, 2초 쓰기 기한(`STREAM_WRITE_TIMEOUT`), 연결 최대 64개. 이벤트 broadcaster는 구독자마다 4096 이벤트. 넘치면 그 흐름의 큐를 버리고 `overflow`를 한 번 낸다. control 예비분을 다 쓰거나 쓰기 기한을 넘기면 연결을 닫는다(`spec/transports.md` 298~306행). 브라우저 frame은 느린 클라이언트가 오래된 frame을 건너뛴다.

## resource 트리와 프로토콜

### 트리

`docs/concepts.md`: `session → workspaces → screens → split-tree panes → tabs`. 공개 v2 모델(`spec/resource-api-v2.md` 5~25행): `Machine → Session → {Terminal, Workspace → Screen → Pane → Tab → (terminal view | browser), Client, Notification, Agent, Projection, SidebarView}`.

볼 만한 결정:

- **terminal은 session이 가진 내용**이고, tab은 놓는 자리(view)다. 여러 tab이 터미널 하나를 보일 수 있다. tab/pane/screen/workspace를 닫으면 view를 떼어 낼 뿐 프로세스를 죽이지 않는다. `terminal.close`만 죽인다(`spec/resource-api-v2.md` 27~36행).
- 선택적인 거두기: `--terminal-reap-grace-seconds n`은 놓인 자리가 하나도 없는 터미널을 n초 뒤에 끝낸다. "자리 없이 처음 본" 시각을 저장해서 크래시를 되풀이해도 닫은 터미널이 계속 살지 않는다. 기다리는 것은 최대 16개. attach 흐름이 있는 터미널은 건너뛴다(`docs/concepts.md`, "Collapse Behavior"). 터미널마다 `set-terminal-idle-policy`는 N초 동안 attach가 없으면 닫는다. idle 시계는 owner를 다시 띄우면 다시 시작한다. "so a restart can delay a close but never make it early"(`docs/protocol.md` 150~158행).
- 포커스와 active 상태는 **클라이언트의 것**이다. 서버는 호환을 위한 기본값만 둔다(`docs/concepts.md`, "Active and Focus State").
- ID: 타입이 있는 불투명 문자열 `term_<128비트 hex>` 등. 다시 쓰지 않고, 데몬을 다시 띄워도 되살린다. 안의 index는 전송에 나타나지 않는다(`spec/resource-api-v2.md` 38~66행).
- selector는 ID, `current`, 정확한 이름을 받는다. 겹치면 후보와 함께 `selector.ambiguous`를 돌려준다. `name:` 접두어는 이름으로 강제한다(70~104행).

### 프로토콜 두 영역

- **원시 control 프로토콜 v12**(`docs/protocol.md`): Unix 소켓(또는 WS text frame) 위의 JSON Lines, `{"id","cmd",…}` → `{"id","ok","data"|"error","error_code","error_delivery"}`. `identify`가 `protocol:12`와 **capability 문자열** 목록을 돌려준다(`docs/protocol.md` 35~40행, 상수 `server.rs` 88~162행). 상수에 적힌 버전 역사: v8 안정된 split id, v9 stack 배치, v10 surface마다의 크기, v11 터미널 lifecycle, v12 lifecycle 준비됨(`server.rs` 164~171행). 더하는 기능은 버전을 올리지 않고 capability로 한다.
- **`cmux.protocol/2` resource API**(`spec/resource-api-v2.md` 106~160행): `{"protocol":"cmux.protocol/2","type":"request","id","operation":"workspace.list","params":{machine,session,…}}`. **바꾸는 요청은 모두 `idempotency_key`가 있어야 한다.** 같은 키와 파라미터를 되풀이하면 commit한 결과를 돌려주고, 다른 파라미터로 다시 쓰면 `idempotency.conflict`, 서버는 가장 새 영수증 4096개를 둔다. 대화형 입력 payload는 상태 루트마다의 pepper로 만든 HMAC digest로만 저장한다(162~190행). SDK는 바꾸는 요청을 저절로 다시 보내지 않는다.
- 입력 같은 실패에는 `error_delivery: known-not-delivered | ambiguous`. 없으면 ambiguous로 본다(`docs/protocol.md` 59~63행). host 프로토콜도 같다: 요청 id가 있고 host 기록이 `supports_input_ack`일 때만 `InputAck`.
- 재접속 = 새 "transport generation". id와 흐름은 세대를 넘지 않는다. snapshot 전에 구독한다(`spec/transports.md` 306~310행).

### 원격

- `cmux relay --session s`는 stdio와 소켓 사이를 바이트 그대로 복사한다(stdin이 TTY면 raw mode). `ssh -T host cmux relay`로 쓴다(`main.rs` 1992~2030행). 자기 인증은 없다.
- `cmux-remote` 프로토콜 5: `CMXR` 바이너리 frame(`external/cmux/cmux-tui/crates/cmux-remote-protocol/src/frame.rs` 8행), provider(WS, Rust 릴레이, Cloudflare DO 릴레이 [BUSL], Iroh) 위의 종단 간 암호화 세션. frame은 **lane**을 나른다: `interactive`(키, resize, ack), `control`, `bulk`(replay, 브라우저 frame), `tunnel`(`spec/remote-daemon.md`, "Lanes and latency"). 깊이 읽지 않았다(확인 필요).

## PTY 처리(cmux-pty)

`external/cmux/cmux-tui/crates/cmux-pty/src/lib.rs`와 `macos.rs`(macOS와 Linux 둘 다의 Unix 백엔드. Windows는 portable-pty).

- 열기: `posix_openpt(O_RDWR|O_NOCTTY|O_CLOEXEC)`, CLOEXEC 확인, EINTR이면 다시 하는 `grantpt`/`unlockpt`, `ptsname_r`, slave를 CLOEXEC로 열기, 픽셀 크기와 함께 `TIOCSWINSZ`(`macos.rs` 39~160행).
- 타입이 있는 열기 오류: ENXIO/ENOSPC/EMFILE/ENFILE/EAGAIN → `CapacityExhausted`와 할 일을 알리는 메시지("close unused terminals or tmux sessions")(`lib.rs` 23~90행). 클라이언트에는 `LaunchFailed.kind=1`로 간다.
- 띄울 때 `pre_exec`(`macos.rs` 166~237행): SIGCHLD/HUP/INT/QUIT/TERM/ALRM을 기본으로, 시그널 mask를 비우고, `setsid`, `TIOCSCTTY`, 선택적으로 **descriptor로 고정한 cwd**로 `fchdir`(`PtyCommand::cwd_descriptor`, 경로의 TOCTOU를 피한다), 그다음 3 이상의 fd를 모두 CLOEXEC로 표시.
- 닫지 않고 CLOEXEC로 표시한다(`macos.rs` 239~290행): 닫으면 Rust의 내부 exec 오류 pipe까지 닫혀 "make a failed exec look successful". Linux: `close_range(3, MAX, CLOSE_RANGE_CLOEXEC)`. ENOSYS/EINVAL/EPERM(seccomp)이면 raw `getdents64`로 `/proc/self/fd`를 훑는다(fork한 자식에서 allocator를 쓰지 않는다). 아주 큰 `getdtablesize`를 도느니 거절한다(EOVERFLOW). `close_range`를 막는 seccomp 필터를 다는 테스트가 그 대체 경로를 덮는다(`lib.rs` 327~406행).
- `try_clone_reader_descriptor`는 `F_DUPFD_CLOEXEC`를 써서, 읽는 쪽이 다른 스레드가 닫을 수 없는 자기 fd를 poll하게 한다(`lib.rs` 156~182행).
- 읽기는 EIO를 EOF로 본다(Linux는 slave가 닫히면 EIO를 돌려준다)(`macos.rs` 485~494행 근처).
- writer의 `Drop`은 master에 `"\n" + VEOF`(`tcgetattr`에서 얻은 것)를 쓴다(`macos.rs` 511~521행). writer가 사라지면 자식에게 EOF를 알린다. 이 동작은 따로 문서에 없다.
- `SHELL`: 설정한 값이 실행 가능하면 그것, 아니면 `getpwuid_r`의 셸, 아니면 `/bin/sh`. 늘 export한다(`macos.rs` 524~600행). `TERM` 기본은 `xterm-256color`, `COLORTERM=truecolor`(`terminal_host_runtime.rs` 5480~5484행).
- foreground 프로세스: `MasterPty::process_group_leader()` = `tcgetpgrp(master)`(`macos.rs` 468행 근처). `platform::foreground_cwd(pid)` / `foreground_process_name(pid)`는 맨 위 자식의 foreground pgid를 읽고(Linux `/proc/<pid>/stat`의 `tpgid` 필드, macOS `proc_pidinfo(PROC_PIDTBSDINFO)`) 요청 때 그 leader의 cwd를 읽는다(`/proc/<pgid>/cwd`, macOS `PROC_PIDVNODEPATHINFO`)(`platform.rs` 1103~1123행, 1299~1360행). 화면 읽기에 `foreground_cwd`로 나온다(`server.rs` 13414행).
- cwd는 해석기의 OSC 7(`term.pwd()`)로도 오고 `Pwd` host frame으로 보낸다. snapshot에도 cwd가 있다(`snapshot_cwd`, `terminal_host_runtime.rs` 3863행).
- 셸 연동: submodule에 있는 **Ghostty 자신의** zsh/bash/fish 연동 스크립트(ZDOTDIR, `--posix`+ENV, XDG_DATA_DIRS)와 자기 에이전트 shim을 넣는다. ghostty-vt는 크기가 바뀌면 primary screen을 reflow하고, OSC 133 프롬프트 표시가 있어야 조각을 남기지 않고 프롬프트를 지우고 다시 그리기 때문이다(`shell_integration.rs` 1~60행).

## 여러 클라이언트의 크기

층이 넷이다.

1. **host의 보는 쪽 크기 정하기**(`spec/terminal-host.md` 324~334행): RESIZE가 있는 renderer는 저마다 크기를 쥔다(붙을 때 snapshot grid로 잡아 둔다). 기준 grid = 축마다 **min**. `FLAG_VIEWER_SIZE_PRIORITY` 연결이 크기를 쥐고 있으면 그것들에 대해서만 min을 잡고 나머지는 자르거나 옮겨 본다. admin/미러 연결은 붙는 것만으로 크기를 쥐지 않는다.
2. **데몬의 크기 reducer** `shared-sizing-v1`(`external/cmux/docs/shared-terminal-sizing.md`, Rust `sizing_policy.rs`, Swift 쌍둥이, 둘 다 replay하는 공유 적합성 모음 `external/cmux/schemas/terminal-sizing/fixtures.json`). 참여자는 `user_id`, `device_kind`, `device_name`, `device_id`, `via`(릴레이), viewport, `counts_override`를 담는다. 모드: `smallest`(기본, "Fit everyone"), `latest`(tmux `window-size latest`. 활동 = attach, 포커스 클릭, 키·붙여넣기·마우스 입력, hover는 **아님**), `largest`, `priority`(순서 있는 키 `user/device_kind/device_id`), `fixed`. `latest`/`priority`에서는 같은 사용자의 맥/TUI가 세어지는 동안 휴대폰을 세지 않는다. 세어지는 참여자가 없으면 grid를 둔다. 크기 상태는 `generation`이 붙은 JSON으로 알린다. 자세한 것은 [persistence-remote.md](persistence-remote.md)의 "기기 사이의 크기 맞추기".
3. 원시 프로토콜의 geometry 주장(`docs/protocol.md` 226~238행, `spec/render.md` "Sizing"): 알리는 크기는 한 클라이언트/view가 `set-client-sizing`으로 geometry를 **주장**할 때까지 수동적인 힌트다. 그 소유자만 크기를 바꾼다. 포커스를 잃어도 소유가 옮겨 가지 않는다. 소유자가 놓거나 끊기면 grid가 멈춘다. "the core server does not elect a survivor across sockets because the wire contract has no generation token for that hand-off". 숨겨진 view는 `release-surface-size`를 보내지만 흐름은 열어 둔다.
4. frontend는 "남의 viewport" 빗금과 소유자를 적은 크기 칩을 보인다(`external/cmux/cmux-tui/crates/cmux-tui/src/ui/terminal_grid.rs` 239~355행, `draw_foreign_viewport`, `draw_foreign_size_hint`).

## 바깥 터미널로의 입력과 그리기(TUI frontend)

- 스택: ratatui + vendor한 crossterm fork(`vendor/crossterm`, workspace에서 뺐다) + `terminput-crossterm`(`external/cmux/cmux-tui/crates/cmux-tui/Cargo.toml` 31~49행).
- 키: crossterm 이벤트(kitty 확장 플래그와 함께) → 정리한 `KeyboardInput`(shift한 키, 기본 배열의 키, 딸린 글, alt가 만든 글, 조합 중) → **기준 터미널의** 키보드 모드를 쓰는 ghostty `KeyEncoder`(`external/cmux/cmux-tui/crates/cmux-tui/src/keys.rs` 1~30행). 전송에서는 `send-key`(이름 붙은, 모드를 아는, 서버에서 인코딩)와 `send`(원시 바이트, `paste:true`는 DEC 2004가 켜졌을 때만 감싼다)(`spec/render.md` "Input").
- `external/cmux/cmux-tui/crates/cmux-tui/src/pty_input.rs` 1~8행: PTY 바이트와 바꾸기를 위한 한도 있는 UI 밖 스케줄러 하나. surface마다 순서 장벽이 있어서 느린 pane 하나가 다른 것을 막지 않는다. 이어지는 쓰기는 묶고, 마우스 움직임은 합친다. 받아들인 누름마다 **떼기를 위한 용량을 잡아 둔다**(64바이트, 원격 시도 최대 3번). 그래서 누름이 떼기 없이 남지 않는다(20~25행).
- 그리기: `ui/terminal_grid.rs`가 ghostty `SurfaceRenderFrame`을 ratatui `Buffer`로 복사하고(palette 풀기: 앱이 바꾸지 않은 항목은 바깥 터미널의 palette, 770행 이후의 테스트), 가로 viewport 스크롤을 위해 자르고, 가장자리에서 잘린 넓은 칸을 다루고(`partial_wide_cell` 217행), ratatui diff 전에 제어 문자를 뺀다(508행). 바깥 터미널로의 칸 diff는 ratatui가 한다. Kitty graphics 배치는 ratatui frame마다 그 뒤에 쓴다(`ui/graphics_writer.rs`).
- 브라우저 pane은 CDP screencast PNG를 Kitty graphics로 그린다. 포인터 입력은 바깥 터미널이 배치 뒤에 순서 잡힌 graphics 질의에 답할 때까지 막아 둔다. 바깥 터미널이 아직 보이지 않은 그림에 클릭이 떨어지지 않게(`docs/browser-panes.md` "Rendering", `browser-pointer-frame-guard-v1`).
- 알려진 성능 빚: 사이드바 projection 행을 그릴 때마다 다시 만든다. 캐시는 합친 revision이 먼저 있어야 한다(`docs/projection-performance.md`).

## 저장: registry와 journal

- SQLite registry: workspace 신원과 순서, tombstone, 바꾸기 영수증, frontend projection, 터미널 lifecycle, 터미널마다의 정책(`spec/transports.md` 69행).
- 세션 journal(`spec/session-journal.md` 1~60행): 세션마다 덧붙이기만 하는 sequence 하나. 상태를 바꿀 때마다 그 기록을 projection, idempotency 영수증과 **같은 SQLite transaction** 안에서 덧붙인다. 기록은 바꿀 수 없고(SQLite trigger), checksum이 붙은 segment로 봉인한다. commit 경로는 프로세스 띄우기, hook 기다리기, 네트워크 I/O를 하지 않는다. dispatcher가 commit 뒤에 따라 읽는다. 터미널 **출력은** journal 기록이 **아니고** journal이 가리키는 따로 된 내용 흐름이다(`output_store`). checkpoint + 꼬리로 되살리는 것은 "preview"일 뿐이고, 되살린 모델을 실제로 적용하는 것은 아직이다.
- 이것은 데몬 재시작을 넘는 **배치와 메타데이터**의 저장이다. 살아 있는 터미널 내용은 SQLite가 아니라 host 프로세스에 남는다(위 "terminal host").

## 에이전트 hook(짧게)

`docs/agent-hooks.md`: `cmux agent hook install claude|codex|…`가 에이전트마다의 설정에 hook 항목을 쓴다. 터미널마다 `CMUX_TUI_SOCKET`과 `CMUX_TUI_HOOK`을 export한다. 데몬은 빌드마다의 폴더(`~/.local/share/cmux-tui/builds/<실행 파일 경로의 해시>/shims`)에 `claude`/`codex` shim을 쓰고 `PATH` 맨 앞에 둔다. 그래서 에이전트가 자기 `--settings`로 떠도 hook을 받는다. 이벤트 순서: hook 이벤트마다 `boot_id` + `CLOCK_MONOTONIC` ns(macOS `mach_continuous_time`) + 벽시계를 담는다. hook 연결마다 자기 스레드에서 받으므로 에이전트 상태는 도착 순서가 아니라 가장 늦게 **시작한** 이벤트를 따른다. hook 보고는 30초 동안 화면 감지 플러그인보다 앞선다. 단 화면이 권한 대화가 사라졌음을 증명할 수 있으면 예외다(Claude는 Esc에 hook을 보내지 않는다). 바깥 tmux 안의 에이전트는 그 pane의 tmux 클라이언트를 찾아 그 환경을 읽어서 잇는다. 화면 감지 플러그인은 사용자 영역에 있다(`external/cmux/cmux-tui/bindings/examples/rust-agent-screen-detection`, Apache-2.0, herdr에서 옮긴 것).

## 테스트

- `external/cmux/cmux-tui/crates/cmux-tui/tests/terminal_host_recovery.rs`(5.5k행)는 진짜 데몬과 host를 프로세스로 돌린다. 이름이 무엇을 지키는지 보인다(그 파일의 행 번호):

  | 테스트 | 행 |
  | --- | --- |
  | `terminal_host_survives_sigkill_and_is_adopted_with_io_and_size` | 2157 |
  | `daemon_crash_after_record_before_ready_adopts_same_live_host`(환경 변수 `CMUX_TUI_TEST_HOST_READY_DELAY_MS`를 쓴다, `terminal_host_runtime.rs` 5358~5368행) | 3799 |
  | `fenced_daemon_shutdown_acks_then_preserves_and_re_adopts_terminal_host` | 1239 |
  | `terminal_host_survives_daemon_process_group_hangup` | 1196 |
  | `explicit_terminate_escalates_past_a_sighup_ignoring_child` | 1398 |
  | `explicit_terminate_reaps_descendants_in_the_pty_group` | 1429 |
  | `exit_follows_all_final_pty_bytes_on_the_live_stream` | 1486 |
  | `c1_output_is_normalized_once_before_host_and_frontend_mirrors_observe_it` | 1539 |
  | `stalled_renderer_is_disconnected_without_freezing_the_host` | 2729 |
  | `host_dropped_daemon_recovers_while_output_continues` | 2925 |
  | `viewer_size_priority_renderer_wins_until_it_releases_or_disconnects` | 3687 |
  | `daemon_restart_prunes_every_dead_host_behind_one_pane` | 4245 |

- 전송 형식의 golden 바이트: `snapshot_payload_matches_the_cross_language_current_golden_bytes`(`terminal_host_runtime.rs` 7552행). 다른 언어의 renderer를 위해 바이너리 배치를 고정한다.
- `external/cmux/cmux-tui/crates/cmux-tui/tests/idle_wakeups.rs` 1~28행: 쉬는 데몬과 `cat`을 돌리는 host 하나가 이벤트 구독과 attach를 연 채로 **10초 동안 프로세스마다 context switch 5번 이하, CPU 50ms 이하**여야 한다. "no polling loops, no periodic ticks, no timed waits that only re-check a flag."
- `CMUX_TEST_TIMEOUT_SCALE`이 느린 CI를 위해 시간 한도를 1~16배로 늘린다(`terminal_host_recovery.rs` 33~40행).
- `cmux-test-exec`(`external/cmux/cmux-tui/crates/cmux-test-exec/src/lib.rs` 1~20행): 스크립트를 쓰고 exec하면, 쓰기 fd가 열린 동안 다른 테스트 스레드가 fork해서 ETXTBSY로 실패할 수 있다(CLOEXEC도 rename도 소용없다). 그래서 짧게 사는 `/bin/sh` 자식이 파일을 써서 테스트 프로세스가 쓰기 fd를 쥐지 않게 한다.
- 크기 적합성 모음을 Swift와 Rust가 함께 쓴다(위 "여러 클라이언트의 크기").
- `TMUX_CORPUS.md`는 `external/cmux/daemon/remote/TMUX_CORPUS.md`에 있고, upstream tmux `regress/` 스크립트를 cmux-tui가 아니라 **Go** 원격 데몬과 macOS renderer에 맞춘다(lane `pr`/`nightly`). 볼 만한 tmux 회귀 목록으로 쓸 수 있다. 예: `control-client-size`, `session-group-resize`, `new-session-size`, `decrqm-sync`, `capture-pane-sgr0`, `cursor-test1..4`.
- 관리자는 로컬에서 빌드하지 않고 Linux와 macOS의 호스팅 CI를 쓴다(`AGENTS.md`).

## frontend와 binding(짧게)

- `frontends/web`: Vite + React + xterm.js(`@xterm/xterm` 6, webgl addon), 프로토콜 v12 WebSocket 위, TUI에서 허락하는 여섯 자리 짝짓기 코드, byte mode attach(`external/cmux/cmux-tui/frontends/web/README.md`).
- `bindings/`: 손으로 쓴 SDK(TypeScript, Python, Go, Java, C++, Rust, Zig)와 `spec/sdk-schema.json`에서 만든 코드, 모든 SDK가 바이트까지 똑같이 구현해야 하는 소켓 발견 계약(`bindings/SOCKET-DISCOVERY-CONTRACT.md`), 적합성 테스트.
- `cmux-terminal-client`: iOS 앱을 위한 C ABI. 0700 state 폴더의 기기 X25519 신원, 초대로 하는 등록(`external/cmux/cmux-tui/crates/cmux-terminal-client/README.md`).

## cmux-tui와 subline-terminal 나란히

subline-terminal 쪽 칸은 적힌 행을 읽은 것이고, 그 밖은 확인 필요로 적었다.

| 항목 | cmux-tui | subline-terminal |
| --- | --- | --- |
| 프로세스 모델 | 데몬 + **PTY마다 `__terminal-host` 프로세스 하나**(setsid, 자기 소켓) | 데몬 `subline-terminald` 하나가 모든 PTY를 소유(`crates/daemon/src/pty.rs`) |
| 누가 해석하나 | host(기준 ghostty-vt) + 데몬 미러 + 클라이언트 미러 | 데몬만(`alacritty_terminal::Term`). 클라이언트는 칸을 받는다 |
| 데몬 **크래시**에 남나 | 남는다. 다음 데몬이 host를 넘겨받는다 | 남지 않는다(크래시면 세션을 잃는다. 확인 필요) |
| 계획한 업그레이드 | SIGTERM → host마다 `Detach`/`DetachAck` → 새 바이너리가 host를 넘겨받음. host는 옛 빌드 | `Request::Upgrade{program}`: 상태를 memfd에 dump, PTY fd와 listener의 CLOEXEC를 끄고 `execv(program, --resume STATE LISTENER)`. PID는 같다(`crates/daemon/src/upgrade.rs` 1~3행, 144~170행) |
| 넘기는 터미널 상태 | 살아 있다: host가 갖고 있고, 데몬은 Ghostty formatter VT replay로 snapshot을 다시 받는다 | `dump.rs`가 `Term`을 VT 바이트(칸, 색, 커서, 일부 모드, kitty 키보드 플래그, 제목)로 다시 써서 새 `Term`에 넣는다 |
| snapshot 때 sequence 한가운데 | replay와 함께 `pending_sequence`를 따로 돌려준다 | 다루지 않는다. 이벤트 루프의 해석기 상태와 synchronized update(모드 2026)로 붙잡아 둔 바이트는 `Saved`에 들지 않는다(`crates/daemon/src/event_loop.rs` 115~141행, `upgrade.rs`의 `SavedSession`) |
| 넘기기의 버전 호환 | host 프로토콜 v4 + 협상 플래그 + 기록의 `supports_*` boolean. 옛 host를 거절하지 않는다 | 뒤에 필드를 붙이는 `Saved`와 이전 배치를 위한 대체 struct(`upgrade.rs` 22~56행, `parse` 205~218행 근처) |
| control framing | JSON Lines(Unix) / WS text. host 쪽: 32바이트 바이너리 머리 `CMTH`, v4 | u32 LE 길이 + postcard(`crates/proto/src/frame.rs`), 64 MiB 상한 |
| 버전 | `identify.protocol`(12) + capability 문자열. 더하는 기능은 버전을 올리지 않는다 | `proto::VERSION`(25), `Request::Hello`/`Notice::Hello`는 고정한 첫 variant, 새 variant는 끝에 붙인다 |
| 화면 보내기 | byte mode(VT replay + 원시 PTY 바이트, 클라이언트가 emulate) 또는 render mode(스타일 run, 바뀐 행 delta) | 서버가 칸을 자른다: `Notice::Screen`(전체)이나 `Rows`(바뀐 행, `Screen::rows_to`)(`crates/proto/src/msg.rs` 252~275행, 456~475행). `AttachBytes` byte mode도 있다 |
| 바이트 모드에서의 크기 바꾸기 | 순서 있는 `resized` frame과 새 replay | `Resize(Size)` 요청(byte mode에서 크기 바꾸기를 어떻게 다루는지는 확인 필요) |
| 여러 클라이언트의 크기 | 크기 reducer(smallest/latest/largest/priority/fixed) + 명시적 geometry 주장. 나머지는 자르거나 옮겨 본다 | `Focus(bool)`: 포커스한 클라이언트의 크기가 이긴다(`msg.rs`의 `Request::Focus`) |
| 세션 모델 | 트리 session→workspace→screen→pane→tab. 터미널은 view가 N개인 내용 | 이름 붙은 평평한 세션. 창마다 세션 하나에 attach |
| ID | 타입이 있는 불투명 128비트 문자열, 다시 쓰지 않음, 오래 감 | 세션 이름 + `u64` id |
| 저장 | SQLite registry + 덧붙이기만 하는 journal. 배치가 재시작을 넘는다 | 데몬이 죽으면 없다(상태는 프로세스 안에 있고, memfd는 업그레이드 동안만) |
| 종료 상태 | host가 `Exit` 전에 fsync한 `.exit` sidecar를 쓰고, 데몬이 SQLite commit 뒤에 지워 인정한다 | 메모리의 `ended: Option<Option<i32>>` |
| 살아 있음의 증거 | incarnation마다의 nonce 파일에 flock | 해당 없음(데몬의 자식) |
| kill | 세션 pgid + foreground pgid에 SIGHUP, 250ms, 둘에 SIGKILL, 한도 있는 강제 비우기 | `kill(pid, SIGHUP)` 한 번과 `WNOHANG` 거두기뿐이다. 그룹에 보내지 않고 SIGKILL로 올리지 않는다(`crates/daemon/src/pty.rs` 326~333행) |
| 자식의 fd 위생 | `close_range`/`/proc/self/fd`로 3 이상의 fd를 모두 CLOEXEC, seccomp 대체 경로를 테스트 | SIGPIPE를 포함한 시그널 초기화, setsid, TIOCSCTTY(`pty.rs` 146~160행). 한꺼번에 CLOEXEC하는 것은 보지 못했다(확인 필요) |
| foreground와 cwd | `tcgetpgrp` / `/proc/pid/stat`의 tpgid → leader의 cwd. OSC 7 `Pwd` frame | `tcgetpgrp`(`pty.rs` 283행, 312행), `/proc/pid/cwd`로 `cwd_of(pid)`(`pty.rs` 260행) |
| back pressure | 어디나 한도 있는 큐, 바이트 예산, 넘치면 다시 맞추기, 2초 쓰기 기한 | 자세히 견주지 않았다(확인 필요) |
| 쉴 때의 비용 | 테스트로 지킨다(10초에 switch 5번 이하) | 그런 테스트가 없다 |

## subline-terminal에 쓸 것

1. **dump를 넘는 반쯤 받은 escape sequence.** cmux는 `pending_sequence`를 replay와 따로 돌려주고 live 흐름 바로 앞에 쓴다(`ghostty-vt/src/terminal.rs` 168~196행, 2200~2224행). 이쪽 `dump.rs`는 칸·모드·제목만 쓴다. `Upgrade`가 돌 때 데몬이 PTY에서 CSI/OSC/UTF-8 sequence의 절반을 이미 읽었다면, 나머지는 exec 뒤 지켜 둔 fd로 오고 새 vte 해석기는 깨진 것을 본다. 이쪽 이벤트 루프에는 ground 상태를 기다리거나 남은 바이트를 넘기는 코드가 없다(`event_loop.rs` 115~141행). synchronized update 중이면 해석기가 붙잡아 둔 바이트(`sync_bytes_count`)도 함께 사라진다. 고치는 법: 마지막 읽기의 해석하지 않은 꼬리(마지막 ground 상태 뒤의 바이트)를 `SavedSession`에 두고 dump 뒤에 넣거나, vte가 ground에 올 때까지 기다린다. OSC 8 / SGR / 여러 바이트 문자를 업그레이드 지점에서 쪼개는 테스트를 더한다.
2. **dump가 나르지 않는 상태.** Ghostty의 formatter는 "charsets, tabstops"와 키보드 상태를 덮고, cmux는 제목과 지금 쓰는 마우스 **형식**을 손으로 더해야 했다(`terminal.rs` 3564~3613행). 이쪽 `dump.rs` 156~190행은 커서 모양, 1/1000/1002/1003/1006/1004/2004, keypad, kitty 플래그, DECTCEM, 제목을 낸다. 보지 못한 것: scroll region(DECSTBM), origin/autowrap/insert 모드, tab stop, G0/G1 charset, 1005/1015 마우스 형식, 저장한 커서(DECSC), 앱이 정한 OSC 4/10/11/12 색, OSC 7 cwd. `dump.rs` 전체에서 이 모드들을 쓰는 코드를 찾지 못했다. 각각이 dump 왕복 테스트(dump → 새 Term → 견주기)의 후보다. 마우스 형식에 대한 그쪽의 메모는 구체적인 함정이다: 1006 다음 1015를 번호 순으로 replay하면 틀린 것이 남는다.
3. **바이너리가 바뀐 뒤의 자기 exec.** cmux는 제자리 설치 뒤 `current_exe()`가 "`<path> (deleted)`"를 주기 때문에 host를 `/proc/self/exe`로 띄운다(`platform.rs` 266~275행, `terminal_host_runtime.rs` 2189~2196행). 이쪽 `Upgrade`는 새 경로를 명시적으로 넘기고, 업그레이드에는 그것이 맞다. 데몬(이나 GUI)이 도우미를 위해 **자기 자신**을 띄우는 곳이 있으면 Linux에서는 `/proc/self/exe`를 써야 한다. macOS에서는 바꾼 뒤에도 `current_exe()`가 유효하다(설치 스크립트가 옮긴 앱 번들에 대해서는 확인 필요).
4. **크래시에 남기는 핫 리스타트와 다른 목표다.** cmux는 데몬 크래시를 넘기고 옛 빌드의 host를 몇 주씩 돌리려고 PTY마다 프로세스, 해석기 셋, 바이너리 프로토콜을 치른다(`external/cmux/docs/cloud-guest-upgrades.md`). 이쪽의 제자리 exec는 PID를 지키고(셸은 자식으로 남고 cgroup도 그대로) 훨씬 단순하지만, panic이면 세션을 모두 잃는다. 그것이 문제가 되면 cmux의 설계가 최소한의 조각을 보인다: setsid한 host, Ready 전에 쓰는 기록, flock 살아 있음, exit sidecar, 정확한 sequence 경계가 있는 snapshot. 이쪽에 더 싼 중간 단계: 같은 바이너리로 `upgrade::exec`을 시도하는 panic hook(panic 뒤의 상태가 일관되지 않을 수 있어 되는지는 확인 필요).
5. **snapshot과 구독을 한 lock 아래에서.** cmux는 term lock을 쥔 채 replay를 만들고 tap을 등록한다(`surface.rs` 6185~6206행, host 5948~6005행). 이쪽 `Attach`/`AttachBytes` 경로도 그런지, 곧 첫 `Screen`/`Bytes`를 만드는 것과 흐름을 시작하는 것 사이에 PTY 바이트가 적용될 수 없는지 본다(확인 필요).
6. **고치기 대신 sequence 번호와 다시 맞추기.** live host frame마다 이어지는 sequence가 있고, 빈틈은 되돌릴 수 없는 오류여서 클라이언트가 snapshot을 다시 받는다(`spec/terminal-host.md` 338행). 큐가 넘치면 `ResyncRequired`(350~354행). 이쪽 `AttachBytes` byte mode(클라이언트가 자기 emulator를 돌린다)에서 frame 하나를 잃으면 미러가 말없이 깨진다. 넘칠 때 sequence나 "전체 다시 보냄" 알림이 있으면 안전해진다. `Screen`/`Rows` 모드에서는 전체 `Screen`이 이미 다시 맞추기 노릇을 한다.
7. **byte mode의 크기 바꾸기에는 새 replay가 필요하다.** reflow가 행 번호를 무효로 하므로 cmux는 새 replay와 함께 `resized`를 보낸다(`docs/protocol.md` 175~182행, `spec/render.md` render-delta). alacritty도 reflow한다. 이쪽 `AttachBytes` 클라이언트가 `Resize` 뒤에 무엇을 받는지 본다(확인 필요).
8. **damage는 한 번 읽으면 사라진다.** cmux는 render frame을 하나 만들어 모든 소비자에게 보낸다(`spec/render.md` 51행). 이쪽이 alacritty damage로 클라이언트마다 `Rows`를 계산하게 되면, 세션마다 한 번 계산해 나눠야 한다. 지금의 `Screen::rows_to`는 클라이언트마다 이전 화면과 비교하므로 이 문제가 없고, 대신 이전 화면을 들고 있어야 한다.
9. **해석기 단계마다 질의 답을 내보낸다.** Ghostty는 DA/DSR에 callback으로 답하고, cmux는 출력 뒤만이 아니라 resize를 포함한 해석기 명령마다 그 답을 내보낸다. "so lifecycle operations … cannot leave replies queued in memory and deliver them to a later TUI write"(`terminal_host_runtime.rs` 5588~5598행). 이쪽 alacritty `PtyWrite` 이벤트가 모든 경로(resize, 색 바꾸기, 업그레이드 뒤 되살리기)에서 바로 쓰이는지 본다(확인 필요).
10. **kill 단계 올리기.** cmux: 세션 그룹 **과** foreground 그룹에 SIGHUP, 250ms, 둘에 SIGKILL, pgid가 유효하게 거두지 않고 기다리기, 자손이 slave를 열어 두면 한도 있는 강제 비우기(4896~4933행 근처, 551~633행). 이쪽 `Kill`은 pid에만 SIGHUP을 한 번 보낸다(`crates/daemon/src/pty.rs` 326~333행, `daemon/mod.rs` 513행). SIGHUP을 무시하는 프로그램이나 slave를 쥔 background job이 있으면 "죽인" 세션이 살아 남는다. 생각을 빌릴 테스트: `explicit_terminate_escalates_past_a_sighup_ignoring_child`, `explicit_terminate_reaps_descendants_in_the_pty_group`.
11. **셸로 새는 fd.** cmux는 `pre_exec`에서 3 이상의 fd를 모두 CLOEXEC로 표시하고(seccomp에 대비한 `close_range` → `/proc/self/fd` 대체 경로), 닫는 것이 왜 틀린지(exec 오류를 숨긴다) 적는다(`cmux-pty/src/macos.rs` 239~290행). 이쪽 업그레이드는 `execv` 전에 PTY fd와 listener의 CLOEXEC를 일부러 끈다. 그 플래그가 꺼진 동안 셸을 띄우거나, 다른 곳에서 CLOEXEC 없이 연 fd가 있으면, 셸이 다른 세션의 PTY master를 물려받는다(확인 필요). 그쪽 같은 테스트(`successful_exec_does_not_inherit_unmarked_parent_descriptors`, `lib.rs` 303~325행)는 싸다.
12. **테스트의 ETXTBSY.** 이쪽 테스트가 스크립트를 쓰고 exec하는 동안 다른 테스트 스레드가 프로세스를 띄우면 "text file busy"로 가끔 실패할 수 있다(`cmux-test-exec/src/lib.rs` 1~20행). `crates/terminal/tests/window.rs`와 도우미 스크립트를 쓰는 데몬 테스트에 해당한다.
13. **idle wakeup 테스트.** cmux는 attach를 연 쉬는 데몬에 대해 10초 동안 프로세스마다 context switch 5번 이하, CPU 50ms 이하를 지킨다(`tests/idle_wakeups.rs` 20~28행). 배터리로 도는 태블릿에서는 싸고 값이 큰 데몬 테스트다(`/proc/<pid>/status`의 `voluntary_ctxt_switches`와 `/proc/<pid>/stat`의 utime+stime을 읽는다).
14. **테마에 묶이지 않는 replay와 성긴 색 덮어쓰기.** cmux는 palette 상태 없이 replay를 보내고 프로그램이 정한 색만 따로 보내서, 보는 쪽마다 자기 테마를 지킨다(`terminal.rs` 3533~3555행, `surface.rs` 300~360행). 이쪽 `Request::Colors`는 질의에 답하려고 창의 색을 데몬에 보낸다. 자기 emulator를 가진 `AttachBytes` 클라이언트에게는 같은 나눔(palette 없는 칸 + 앱이 정한 덮어쓰기)이 한 창의 테마를 다른 창에 강요하지 않게 한다.
15. **VERSION 옆에 더하는 capability 협상.** cmux는 깨지는 변경에만 프로토콜 번호를 쓰고, 더하는 것은 capability 문자열 / hello 플래그 / 기록의 `supports_*` 필드로 해서 옛 상대가 계속 돈다(`server.rs` 88~171행, `spec/terminal-host.md` 78~84행, 211~216행). 이쪽 규칙 "새 variant는 끝에 + VERSION 올리기 + 이전 버전에서의 핫 리스타트 테스트"가 업그레이드 경로를 덮는다. `Notice::Hello`에 capability 목록이 있으면 새 클라이언트가 옛 데몬을 먼저 업그레이드시키지 않고도 말할 수 있다(이미 `Request::Hello`로 옛 데몬을 핫 리스타트시키므로 선택이다).
16. **막는 끝내기.** cmux의 `shutdown-daemon`은 `identify`의 pid와 generation을 담아서 오래된 명령이 바뀐 데몬을 끝내지 못한다(`mux.rs` 257~270행, 12480~12496행). 이쪽 `Upgrade`는 아는 데몬과의 연결로 보내므로 경쟁의 폭이 작다. 스크립트가 다시 붙은 뒤에 `Upgrade`/`Kill`을 보낼 수 있을 때만 값이 있다.
17. **여러 클라이언트의 크기.** cmux의 `latest` 모드(활동 = attach, 포커스 클릭, 치기. hover는 아님)와 "세어지는 것이 없으면 grid를 둔다"는 tmux 3.1의 동작과 같고 이쪽 `Focus(bool)` 규칙과 가깝다(`external/cmux/docs/shared-terminal-sizing.md`). 그쪽의 geometry 주장 규칙 "포커스를 잃어도 소유가 옮겨 가지 않는다"는 이쪽과 반대다. 이쪽 것이 한 사람이 창 여럿을 쓰는 데 더 단순하다. 자르기/옮겨 보기 빗금과 소유자 칩(`ui/terminal_grid.rs` 239~355행)은 작은 창이 더 큰 grid를 보이게 될 때의 UI 생각이다.
18. **emulator 자신의 스크립트로 하는 셸 연동.** cmux는 OSC 133 표시를 얻으려고 Ghostty의 zsh/bash/fish 스크립트를 넣는다(ZDOTDIR / `--posix`+ENV / XDG_DATA_DIRS). 프롬프트 표시 없이 reflow하면 SIGWINCH 뒤에 프롬프트 조각이 남기 때문이다(`shell_integration.rs` 1~13행). 이쪽은 이미 OSC 133에 기댄다(`Request::Prompts`, `RedrawPrompts`). 사용자에게 셸 설정을 부탁하지 않고 표시를 얻고 싶을 때 그쪽의 넣는 법이 참고가 된다(`crates/daemon/src/shell.rs`, `crates/proto/src/integration.rs`가 이미 비슷한 일을 할 것이다. 견주지 않았다. 확인 필요. 셸 연동은 [shell-ports-misc.md](shell-ports-misc.md)에 자세히 있다).
19. **systemd의 함정.** `subline-terminald`를 systemd user unit에서 띄우게 되면, 기본 `KillMode=control-group`인 `systemctl restart`는 모든 셸을 죽인다. cmux는 이것을 지켜야 할 규칙으로 적는다(`external/cmux/docs/cloud-guest-upgrades.md`). 이쪽 제자리 exec 업그레이드는 아무것도 unit을 다시 시작하지 않을 때만 그것을 피한다.
20. **코드를 옮기지 않는다.** 라이선스는 잘해야 분명하지 않다(Cargo 메타데이터의 MIT와 루트 LICENSE의 GPL-3.0-or-later, 위 "라이선스"). 위의 것은 설계 참고로만 쓴다.

### 확인 필요로 남은 것

- cmux-tui가 실제로 MIT인지 GPL-3.0-or-later인지(위 "라이선스").
- 이쪽 데몬이 `upgrade::exec` 전에 vte ground 상태를 보장하는지(1번), 이쪽 dump가 DECSTBM / tab stop / charset을 빠뜨리는지(`dump.rs`는 88~190행만 읽었다).
- 데몬 panic 때의 이쪽 동작, 이쪽 kill의 단계 올리기, 적힌 행 밖의 자식 fd 위생.
- cmux 원격 스택(`cmux-remote`, 릴레이, machine agent)은 spec만 읽고 코드는 읽지 않았다.
