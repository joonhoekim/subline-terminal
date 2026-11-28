# cmux: 터미널 core

cmux의 macOS 앱이 libghostty를 어떻게 넣어 쓰는지 정리한다: Ghostty 포크의 패치, surface의 수명, 렌더링, 입력과 IME, 스크롤백과 resize, Ghostty가 앱에 보내는 이벤트, 클립보드, 메모리 압박과 크래시. 확인한 커밋: `dd9d6548`(shallow clone). [../cmux.md](../cmux.md)의 자세한 짝이다. 앱은 GPL-3.0-or-later라 방식만 참고한다.

`external/cmux/ghostty/` submodule은 체크아웃되어 있지 않아(빈 폴더) 포크의 Zig 코드와 `ghostty/include/ghostty.h`는 읽지 않았다. 포크의 동작은 `external/cmux/docs/ghostty-fork.md`(2469행, 패치마다 한 절)와 Swift 쪽이 C API를 부르는 방식에서 읽었다. 레포 루트의 `external/cmux/ghostty.h`는 `ghostty/include/ghostty.h`를 include하는 8행짜리 shim이다.

## 전체 모양

앱 프로세스 하나에 `ghostty_app_t` 하나(`GhosttyApp.shared`, `external/cmux/Sources/GhosttyTerminalView.swift:231`), 터미널 pane 하나에 `ghostty_surface_t` 하나(`TerminalSurface`, `external/cmux/Packages/macOS/CmuxTerminal/Sources/CmuxTerminal/Surface/TerminalSurface.swift`)다. 보통의 로컬 터미널은 Ghostty가 셸을 fork하고 PTY를 cmux GUI 프로세스 안에서 가진다(IO 모드 `exec`). 로컬 PTY를 위한 데몬이나 helper는 없다. 로컬에서 세션을 남기는 길은 켜야 쓰는 `cmux local-tmux` 프로필 하나로, 셸 앞에 tmux 서버를 둔다.

Ghostty의 Metal 렌더러는 자기 렌더러 스레드에서 `IOSurfaceLayer`에 그리고, 이 layer는 `ghostty_surface_new`가 호스트 `NSView`에 붙인다. `NSView`(`GhosttyNSView`)가 키와 IME를 `NSTextInputClient`로 받아 `ghostty_surface_key`·`ghostty_surface_preedit`로 넘긴다. Ghostty가 호스트에 바라는 것(제목, cwd, 알림, 벨, 스크롤바, 클립보드, 자식 종료, 프로그램 상태)은 C `action_cb` 하나와 클립보드·닫기 콜백 몇 개로 온다.

포크 패치 40개쯤 가운데 많은 수가 "모두 한 프로세스에" 구조에서 생기는 문제를 다룬다: teardown 경쟁과 use-after-free, 렌더러 멈춤, mailbox가 굶는 것, 숨은 탭이 쥔 GPU 메모리, SIGWINCH 소음.

## Ghostty 포크(`manaflow-ai/ghostty`)

출처는 `external/cmux/docs/ghostty-fork.md`다. 절차: submodule을 패치하고 포크에 push하고, 변경마다 요약, 회귀 테스트, 다음 upstream merge를 위한 충돌 노트를 적는다. 그다음 미리 build한 `GhosttyKit.xcframework`를 고정하고 그 SHA-256을 `external/cmux/scripts/ghosttykit-checksums.txt`에 적는다(문서 7~12행). 항목마다 실패하는 테스트를 먼저 넣은 커밋과 고친 커밋을 적는다.

넣어 쓰는 쪽에 중요한 변경을 주제별로 묶는다. 대괄호는 그 문서에서 절이 시작하는 행이다.

### cmux가 더한 C API

- **수동 embedded IO** \[2144\], 뒤에 **수동 mirror IO** \[1387\]: `GHOSTTY_SURFACE_IO_MANUAL`, `io_write_cb`, `ghostty_surface_process_output`, `ghostty_surface_text_input`, `ghostty_surface_render_now`. 수동 모드에서 Ghostty는 프로세스를 띄우지 않는다. 출력을 밀어 넣고, 친 바이트와 파서의 답은 콜백으로 나간다. `manualMirror` 모드에서는 넣어 쓰는 쪽이 PTY와 프로토콜을 모두 가진다. Ghostty는 그리기와 사용자 입력 인코딩만 하고 파서의 답은 내보내지 않는다. iOS, 원격 tmux pane, Cloud VM에 쓴다(`TerminalSurfaceIOMode.swift:3-30`).
- **PTY tee** `ghostty_surface_set_pty_tee_cb`: 읽기 스레드가 받은 모든 바이트를 VT 파서가 돌기 전에 넘긴다(`TerminalSurface+RuntimeLifecycle.swift:874-881`). 짝지은 iPhone에 바이트를 흘려 그쪽 libghostty가 같은 격자를 만들게 하고, "마지막 스크롤백 checkpoint 뒤에 출력이 있었다" 표시를 켜는 데 쓴다(`external/cmux/Sources/SessionScrollbackCheckpoint.swift:132-200`).
- **문자열에서 설정 읽기** `ghostty_config_load_string` \[2133\]: 만든 설정(관리 기본값, CJK fallback, 테마 덮어쓰기)을 임시 파일 없이 겹친다(`GhosttyTerminalView.swift:1140-1470`).
- **링크 필터** `ghostty_surface_set_link_filter` \[99\]: 넣어 쓰는 쪽이 정규식 링크를 hover·밑줄·클릭 전에 거절할 수 있다. 콜백은 렌더러 스레드에서, 또는 터미널 lock을 쥔 채 돌기 때문에 이미 가진 데이터로만 답해야 한다. cmux는 Cmd-hover에서 없는 파일을 가리키는 "경로"를 버리는 데 쓴다.
- **메뉴가 가진 키 트랜잭션** `ghostty_surface_key_consume_if_menu_action` \[1323\]: binding을 풀고 키를 먹는 일을 한 호출에서 한다. 짝인 key-up은 지금의 modifier가 아니라 물리 키로 먹는다. 전에는 C보다 Cmd를 먼저 떼면 C의 key-up이 프로그램으로 샜다.
- 그 밖에: 글꼴 크기 action 콜백 \[1009\], 키보드 copy mode 선택 API \[2049\], 토큰이 붙은 render-presented/failed 콜백, `ghostty_surface_rebuild_renderer`·`set_renderer_realized` \[881\], `read_screen_tail_vt`, `foreground_pid`·`tty_name`, `scroll_to_row_if_revision`. Swift 쪽은 서로 다른 `ghostty_*` 심볼을 110개쯤 쓴다(`Sources`와 `Packages/macOS`를 grep한 수).

### OSC와 프로토콜 패치

- **OSC 99(kitty 알림) 파서** \[1999\]. upstream에는 OSC 9/777만 있었다. `GHOSTTY_ACTION_DESKTOP_NOTIFICATION`으로 온다.
- **OSC 7501 프로그램 상태** \[125\]: 파서, 질의에 같은 글로 답하기, 프롬프트 시작과 RIS에 지우는 이벤트, terminfo의 `Pst`. `GHOSTTY_ACTION_PROGRAM_STATUS`로 온다(아래 "Ghostty에서 Swift로 오는 이벤트").
- **모드 2031 / `CSI ? 996 n`** \[60, 2037\]: 답은 읽은 설정이 아니라 호스트가 정하는 런타임 `Termio.color_scheme`을 읽는다. 모드 2031이 켜지는 즉시 첫 DSR 997을 보낸다.
- **OSC 110/111/112의 reset은 "덮어쓰기 없음"** \[1464\]: 그래서 뒤에 기본 색을 바꾸면 이미 그려진 화면에도 보인다.
- **OSC 133;A는 자기 논리 행을 시작한다**, 133;P 처리, `cursor-click-to-move`가 133을 따른다 \[2298-2358\].
- **DECSET 1004를 켜도 부작용이 없다**(바로 `CSI I/O`를 보내지 않고 실제 포커스가 바뀔 때만 보낸다)(merge 노트, 2450행 근처).
- **bracketed paste를 한 번에** \[816\]: 여는 울타리, 다듬은 내용, 닫는 울타리를 termio mailbox에 한 번에 쓴다. 그래서 파서가 만든 모드·장치·포커스 답이 bracketed paste 안에 끼어 foreground 프로그램의 입력 파서를 헷갈리게 하는 일이 없다.
- **Kitty graphics APC를 termio가 아닌 흐름으로** \[2124\]. **Kitty graphics 상태에 상한** \[1503\].

### 수명과 스레드 패치(비용이 큰 쪽)

- **동기 teardown** \[1290\]: `ghostty_surface_free`가 돌아오기 전에 렌더러와 IO 콜백을 멈추고, 다른 스레드에서 오는 app action과 순서를 맞춘다. 넣어 쓰는 쪽은 `free`가 돌아올 때까지 콜백 userdata를 살려 두고, 그 뒤 정확히 한 번 놓아야 한다.
- **teardown 뒤 layer display** \[203\]: 렌더러를 놓은 뒤에도 `IOSurfaceLayer -display`가 `display_cb/display_ctx` ivar로 `drawFrame`을 불렀다(use-after-free, #17483). 포크가 Zig에서 고쳤고, cmux도 free 전에 ObjC 런타임의 ivar 조회로 그 ivar를 직접 지운다(`external/cmux/Packages/macOS/CmuxTerminal/Sources/CmuxTerminal/Lifecycle/TerminalSurfaceRuntimeDisplayLayer.swift:1-67`).
- **embedded surface 목록 mutex** \[2278\]: main 스레드가 `new`를 하는 동안 main 밖의 `free`가 `App.surfaces`와 `focused_surface`를 바꿨다.
- **PTY 읽기의 EOF** \[1213\]: 0바이트 읽기를 EOF로 본다. 전에는 Darwin에서 죽은 descriptor가 `POLLHUP` 없이 계속 읽을 수 있는 상태로 남아 `io-gather` 스레드가 헛돌았다. `POLLHUP/ERR/NVAL`은 남은 것을 다 읽은 뒤 끝으로 본다. teardown은 nonblocking `waitpid`로 물러선다. Darwin의 `getpgid`는 이미 끝난 자식을 보이지 않기 때문이다.
- **app·렌더러 mailbox의 한 차례에 상한** \[1180, 1233\]: 한 차례는 시작할 때 쌓여 있던 수만큼만 처리한다. 그래서 계속 채우는 생산자(터미널 출력)가 main 스레드를 `App.drainMailbox` 안에 붙잡아 두지 못한다. 상한까지 처리한 뒤에는 밀린 렌더가 늘 돈다.
- **막히지 않는 렌더러 수명 상태** \[1360\]: visibility, 포커스, display ID를 상한 있는 렌더러 mailbox가 아니라 "마지막 값" atomic 칸에 둔다. UI 호출이 멈춘 렌더러를 기다리는 일이 없다.
- **순서 있는 쓰기가 `WouldBlock`을 견딘다** \[1053\](libxev): 일시적인 back pressure에서는 맨 앞 쓰기 요청이 맨 앞에 남는다. 다 썼거나 되돌릴 수 없는 오류일 때만 뺀다.
- **`os/open`의 stderr 읽기가 헛돌고 좀비가 샌다** \[1083\]: URL을 여는 helper의 stderr 루프가 `takeDelimiterExclusive`에서 100%로 돌았다. 잰 값: 하루 뒤 좀비 11개, 스레드 11개가 각각 12%쯤의 CPU. 로그 양 때문에 `os_log`가 프로세스 전체를 throttle했다.

### 렌더링과 성능 패치

- **포커스 없는 surface의 프레임 간격** \[304\]: 포커스 없는 surface는 display link를 멈추고, 전에는 wakeup마다 그렸다. 이제 렌더 사이를 최소 **33ms** 둔다(one-shot 타이머. 미뤄진 렌더가 그사이의 변경을 모두 그린다). 든 이유: 여러 에이전트가 뒤의 pane에 출력을 흘릴 때 WindowServer가 다시 합성하는 부담. 주사율이 높은 화면과 유리·반투명 창 뒤에서 가장 심하다.
- **숨은 렌더러 회수** \[881\]: 커밋 60개쯤. 선택에서 빠진 탭의 렌더러(Metal swap chain / IOSurface, `external/cmux/Sources/App/RendererRealizationController.swift:23-29`에 따르면 "하나에 40MB쯤")를 놓고 PTY, 터미널 상태, 스크롤백은 남긴다. 다시 보일 때 강제 rebuild 트랜잭션 한 번으로 다시 만든다. shader 파이프라인은 장치와 픽셀 형식마다 공유한다. 재시도는 generation 태그로 구분한다.
- **직렬 frame lease 돌리기** \[1421\]: 직렬 생산자는 프레임마다 Core Animation에 다른 IOSurface를 줘야 한다. 그러지 않으면 CA가 "같은 IOSurface를 다시 줬다"를 중복으로 보고 버려서, 느린 echo가 관계없는 layer 활동이 생길 때까지 묶인다.
- **display ID가 바뀌면 display link 다시 시작** \[1971\]: 그러지 않으면 vsync는 "돌고" 있는데 콜백이 오지 않아 터미널이 멈춘 것처럼 보인다.
- **resize 때 좌상단 기준으로 지난 프레임 다시 보이기** \[1980\], **`macos-background-from-layer`** \[2107\]: 렌더러가 배경 칠하기를 건너뛰고, resize 동안 새로 생긴 자리를 호스트의 `CALayer.backgroundColor`가 바로 덮는다(alpha가 두 번 겹치지 않는다). 뒤의 수정 \[32\]이 이 설정 아래에서도 minimum-contrast를 맞게 한다.
- **CJK fallback**: 없는 글리프마다 글꼴 모음을 훑지 않고 CoreText `CTFontCreateForString`을 쓴다 \[145\]. 문장 부호는 resolver의 글꼴을 유지한다 \[175\]. 한글 NFC/NFD 풀기와 shaping \[624, 667\].
- **Metal preedit 행 rebuild 보호** \[2171\]: IME preedit가 한 행의 유일한 shaped 글리프를 덮을 때 panic이 났다(#3369).

## Surface의 수명

### 모델과 view 나누기

- `TerminalSurface`(패키지 `CmuxTerminal`)가 모델이다. `ghostty_surface_t?`, IO 모드, 환경, 포커스 의도, 수명 generation을 가진다. `GhosttyNSView`(`external/cmux/Sources/GhosttyTerminalView.swift:3840`, 6800행쯤)가 입력과 렌더의 호스트다. `GhosttySurfaceScrollView`(`:10746`)가 이것을 `NSScrollView`와 overlay(포커스 테두리, flash, drop zone, 검색, cloud 재연결)로 감싼다.
- view는 SwiftUI 트리에 없다. `GhosttyTerminalView: NSViewRepresentable`(`:15072`)은 SwiftUI에 자리 표시만 둔다. "실제 터미널 surface는 SwiftUI 위의 AppKit portal layer에 있다"(`external/cmux/Sources/GhosttyTerminalView+Representable.swift:52`). `WindowTerminalPortal`·`TerminalWindowPortalRegistry`(`external/cmux/Sources/TerminalWindowPortal.swift:803, 2982`)는 창마다 있는 AppKit 호스트 view다. 터미널 view를 SwiftUI의 anchor 위에 놓으므로 SwiftUI가 다시 그려도 Metal view의 부모가 바뀌지 않는다. `external/cmux/docs/remote-tmux-reconcile-design.md`의 "The second geometry writer" 절(940행 근처)은 이 view들의 autoresizing mask 때문에 frame과 Auto Layout 제약이 서로 되돌리던 문제와, portal이 view를 받을 때 mask를 지우는 법을 적는다.

### 만들기

`TerminalSurface+RuntimeLifecycle.swift`:

- `attachToView`(`:590`)는 view가 창 안에 있을 때만 런타임 surface를 만든다. 아니면 만들기를 미룬다(`:657-668`).
- headless 시작: 보이기 전에 돌아야 하는 터미널(뒤의 workspace, 복원, 숨은 pane에 보낸 입력)은 테두리 없고 alpha 0이고 마우스를 무시하는 bootstrap `NSWindow`를 받는다(`ensureHeadlessStartupWindowIfNeeded`, `:40-87`). Ghostty가 surface를 만들려면 창 안의 `NSView`가 있어야 하기 때문이다. `:52-58`의 주석은 pane 호스트가 창 없이 남아 PTY를 끝내 띄우지 못한 버그(#9769)를 적는다.
- `createSurface(for:source:)`(`:759`)는 설정 다시 읽기(`deferRuntimeSurfaceCreationForConfigurationReload`), 에이전트 shim 준비, 복원 간격을 기다린다. `TerminalSurfaceRestoreSpawnScheduler`는 네이티브 만들기 사이를 **125ms**, 에이전트 resume 뒤에는 **750ms** 둔다. "macOS가 모든 로그인 셸의 PAM과 Launch Services 일을 한꺼번에 하지 않도록"(`Lifecycle/TerminalSurfaceRestoreSpawnScheduler.swift:3-15`).
- `createNativeRuntimeSurface`(`Surface/TerminalSurface+RuntimeSurfaceCreation.swift:16-355`)가 `ghostty_surface_config_s`를 채운다: 플랫폼 `nsview` 포인터(`:31-34`), scale, 글꼴 크기, `context`(split/tab/window), `io_mode`, `userdata`로 retain한 `GhosttySurfaceCallbackContext`(`:36-62`), `renderer_event_cb`, strdup한 C 문자열의 환경 변수(`:86-282`), 명령, cwd, `initial_input`. 시작 입력이 프롬프트를 기다려야 하면 `initial_input`은 `""`이고, 실제 입력은 셸 연동이 프롬프트를 알릴 때까지 쥐고 있는다(`:310-340`). `ghostty_surface_new` 뒤에 render presented/failed 콜백을 단다(`:341-352`).
- 만든 뒤(`RuntimeLifecycle.swift:836-958`): 네이티브 포인터를 등록하고, 제어 TTY를 캐시하고, PTY tee를 달고, `ghostty_surface_set_display_id`를 부른다(주석: 이것이 없으면 "렌더러가 vsync가 돈다고 믿으면서 프레임을 내지 않을 수 있다"). 그다음 `set_content_scale`, 첫 `set_size`, 밀린 원격 출력 보내기, `set_focus(desiredFocusState)`, 쌓인 소켓 입력 보내기, 끝으로 `forceRefreshSurface()`와 `ghostty_surface_refresh`("Ghostty가 첫 vsync 콜백을 놓치고 빈 프레임에 머물 수 있다").
- surface가 생기기 전의 입력은 버리지 않는다. `keyDown`이 이벤트를 쌓고(`queueExplicitKeyDownForInputDemand`, `GhosttyTerminalView.swift:5052`) 만들기를 시작시킨다. 붙여넣기는 surface가 준비될 때까지 기다린다(`queuePasteAfterSurfaceReady`, `:5090`). 둘 다 순서대로 다시 보낸다(`replayPendingInputIfReady`, `:5225`). 런타임이 없어도 키는 먹는다. `NSView`로 넘기면 AppKit이 삑 소리를 내고 Escape 글자를 넣기 때문이다(`:7425-7432`).

### 콜백 userdata

`GhosttySurfaceCallbackContext`(`external/cmux/Packages/macOS/CmuxTerminalCore/Sources/CmuxTerminalCore/SurfaceCallbacks/GhosttySurfaceCallbackContext.swift:1-15`): 모델이 아니라 런타임마다 하나, `Unmanaged.passRetained`, 모델과 view는 weak 참조, 바뀌지 않는 surface id와 터미널 수명 generation. main 스레드로 넘어가는 비동기 호출마다 `terminalSurface.isActiveRuntimeCallbackContext(callbackContext)`를 다시 본다. 모델이 런타임보다 오래 살고(hibernation, 다시 띄우기) "allocator가 그 네이티브 포인터를 새 런타임에 다시 쓸 수 있기" 때문이다(`GhosttyTerminalView.swift:3474-3480`).

### 없애기

- `TerminalSurface.deinit`·`teardownSurface()`(`TerminalSurface.swift` 880~960행쯤, `RuntimeLifecycle.swift:313`)는 네이티브 포인터를 소유자 상태에서 모두 빼고 `TerminalSurfaceRuntimeTeardownCoordinator.enqueueRuntimeTeardown`을 부른다.
- coordinator(`Lifecycle/TerminalSurfaceRuntimeTeardownCoordinator.swift:9-60`)는 actor이고, `ghostty_surface_free`를 main 밖의 utility queue **2개**에서 돌린다. **5초** deadline 관찰자는 멈춘 free를 "알리기만 하고 기다리지 않는다". 이유: "네이티브 join 하나가 멈춰도 뒤의 닫기가 묶이지 않게". 에이전트 hibernation은 따로 2칸을 쓴다.
- 순서(`TerminalSurface.swift:930-937`의 주석): 콜백 context, 수동 IO 상자, tee lease는 네이티브 free가 돌아올 때까지 살아 있다. "ghostty의 io-reader 스레드가 ghostty_surface_free가 그 스레드들을 join할 때까지 PTY tee 콜백을 계속 부르기" 때문이다. free 전에 main에서 display layer의 `display_cb/ctx` ivar를 0으로 만든다(`TerminalSurfaceRuntimeDisplayLayer.detachRendererDisplayCallback`).
- 자식 종료: `GHOSTTY_ACTION_SHOW_CHILD_EXITED` → `external/cmux/Sources/GhosttyApp+ChildExitPolicy.swift`. 명령이 `abnormalCommandExitRuntimeMilliseconds`(기본 **250ms**, `:83-90`)보다 짧게 돌았으면 오류를 읽을 수 있게 pane을 남긴다. 아니면 닫는다. 남길 때는 `dropExitedChildModes`가 죽은 자식이 남긴 마우스 보고, 포커스 보고, bracketed paste, DECCKM을 끈다. "남은 pane이 선택 대신 마우스를 계속 가져가지 않게"(`:71-74`).

### PTY는 누가 가지나

- `exec`(기본): GUI 프로세스 안의 Ghostty(`termio/Exec.zig`). `TerminalSurfaceIOMode.swift:5`: "Ghostty가 자식 프로세스, PTY, 터미널 프로토콜을 가진다."
- `manual`·`manualMirror`: cmux가 바이트를 넣는다. 원격 tmux pane(`external/cmux/Sources/Workspace.swift:9968-10030`, `-CC` control mode의 `%output`), Rust `cmux-tui` 데몬을 거치는 Cloud VM, iOS 앱이 쓴다.
- 로컬에서 남기기: `cmux local-tmux`뿐이다(`external/cmux/docs/local-tmux.md`). "기본 cmux 터미널 프로필은 여전히 보통의 Ghostty PTY를 띄운다", "tmux 서버가 셸을 가지고 … cmux는 클라이언트 surface만 가진다. 그래서 cmux를 닫거나 갱신하면 클라이언트가 떨어진다."
- 이 선택의 대가가 `external/cmux/Packages/macOS/CmuxWindowing/Sources/CmuxWindowing/SingleInstance/SingleInstanceConflictPolicy.swift:3-11`에 보인다: 같은 bundle id로 두 번째로 띄우면 돌던 앱을 끝냈고, 이것이 "사용자가 돌리던 앱과 살아 있는 에이전트 세션을 마지막 세션 저장 없이 죽였다(2026-09-26 사고)".
- Cloud는 다르다. `external/cmux/docs/cloud-guest-upgrades.md:52-60`: cloud 터미널마다 자기 `__terminal-host` 프로세스에서 돌고, 갱신할 때 새 데몬이 살아 있는 host를 넘겨받는다. SIGTERM은 host를 살려 둬야 하고, host 프로토콜은 아직 돌고 있는 모든 host build와 호환되어야 한다. subline-terminal의 핫 리스타트에 가깝지만, cmux는 이것을 VM 쪽에만 만들었다.

## 렌더링

- `GhosttyNSView.makeBackingLayer`(`GhosttyTerminalView.swift:4421-4438`)는 `GhosttyMetalLayer: CAMetalLayer`(`external/cmux/Packages/macOS/CmuxTerminal/Sources/CmuxTerminal/Engine/Rendering/GhosttyMetalLayer.swift`)를 돌려준다. `bgra8Unorm`, `isOpaque=false`, `framebufferOnly=false`("반투명·흐림 창 layer를 섞을 때 macOS compositor가 drawable을 읽을 수 있게"). 이 subclass는 `nextDrawable()` 호출 수를 세어 스크린샷 없이 "다시 포커스할 때까지 멈춤"을 알아본다("스크린샷은 window server flush를 강제해 다시 그리기 문제를 가릴 수 있다", `:6-9`).
- 그런데 `TerminalSurfaceRuntimeDisplayLayer.swift:7-9`는 "`ghostty_surface_new`가 호스트 view를 Ghostty의 `IOSurfaceLayer`를 가진 layer-hosting으로 만든다"고 적는다. 그래서 surface가 생긴 뒤 보이는 것은 Ghostty의 layer이고, 렌더러는 그 layer에 IOSurface를 낸다. 그 뒤에도 `GhosttyMetalLayer`의 drawable 수 세기가 도는지는 확인 필요(submodule 코드가 없었다).
- 프레임 간격: 포커스가 있으면 Ghostty 렌더러 스레드가 CVDisplayLink로, 없으면 33ms 간격 조절로 그린다(포크의 렌더링 패치). `GHOSTTY_ACTION_RENDER`는 `false`를 돌려주므로(`:3451`) 호스트가 프레임을 몰지 않는다. 앱의 wakeup은 `wakeup_cb` → `scheduleTick()`으로, 모아서 하는 `DispatchQueue.main.async { ghostty_app_tick }`이다(`:1869-1897`).
- visibility: `ghostty_surface_set_occlusion`(`TerminalSurface+Renderer.swift:63-67`). 숨어 있고 쉬는 surface는 렌더러를 잃는다. `RendererRealizationController`(`external/cmux/Sources/App/RendererRealizationController.swift`)가 `ghostty_surface_set_renderer_realized(false)`를 부르고(`TerminalSurface+Renderer.swift:277`), 보일 때 `ensureRendererPresented()`가 다시 만든다(`:346`). 기본값: 켬, **쉰 지 5초**, 따뜻하게 둔 숨은 렌더러는 **최대 1개**(`external/cmux/Packages/macOS/CmuxSettings/Tests/CmuxSettingsTests/RendererRealizationDefaultsTests.swift:11-12`). 메모리 압박에도 반응한다(아래 "메모리 압박"). 실제 창에 보이는 surface는 놓기를 거절한다. "화면에 있는 터미널을 비우지 않기 위한 마지막 안전장치".
- 렌더 건강과 고치기: 토큰이 붙은 `rendererFramePresented/Failed` 콜백, `rendererMailboxDidDrain` → `scheduleRendererPresentationRepair`(`RuntimeSurfaceCreation.swift:42-56`), 그리고 보인 뒤 새 프레임이 정말 왔는지 보는 "presentation probe".
- 배경: `macos-background-from-layer`를 켜면 cmux가 터미널 배경을 호스트 layer에 칠하고 Ghostty는 칠하지 않는다. resize 동안 새 자리가 이미 맞는 색이다.

## 입력

### 누가 키를 먼저 보나

1. **앱의 local monitor** `NSEvent.addLocalMonitorForEvents([.keyDown, .keyUp, .flagsChanged, .systemDefined])`(`external/cmux/Sources/AppDelegate.swift:14694-14760`): 단축키 녹음기, 찾기의 Escape, 그다음 `handleCustomShortcut`(`:15085`), 즉 cmux의 설정 가능한 단축키. `external/cmux/docs/ghostty-keybindings.md`: "cmux 단축키가 가져간 키나 sequence leader는 Ghostty에 닿지 않는다." cmux는 사용자 설정을 읽기 전에 Ghostty에 들어 있는 workspace·창 binding을 지운다(Cmd+1–9는 cmux가 가진다).
2. **`performKeyEquivalent`**(`GhosttyTerminalView.swift:7171-7380`): IME 글이 marked인 동안은 `false`를 돌려준다(Cmd를 누르고 있으면 예외). Cmd·Ctrl 없는 인쇄 가능한 글은 바로 `keyDown`으로 간다. 여기서 binding을 물으면 QWERTZ의 Shift+7 같은 자판 문장 부호를 잘못 읽기 때문이다(`:7207-7217`). 그 밖에는 `ghostty_surface_key_is_binding`을 묻는다. 먹힌, `all:`이 아닌 root binding은 **main 메뉴를 먼저** 시도한다. 그래서 Cmd+V를 Edit > Paste가 가지고 두 번 불리지 않는다(`:7240-7252`). 붙여넣기는 `ghostty_surface_key_consume_if_menu_action("paste_from_clipboard")`로 가져간다.
3. **`keyDown`**(`:7382-7975`). 순서:
   1. 클립보드 읽기 gating
   2. surface가 있는지(없으면 쌓기)
   3. 오른쪽 사이드바 단축키
   4. 찾기의 Escape
   5. 키보드 copy mode
   6. 셸 행 편집기의 undo(프롬프트에서 Cmd+Z는 `Ctrl+_`를, 전체 화면 프로그램에서는 원래 키를 보낸다. `external/cmux/docs/ghostty-keybindings.md`의 "Cmd+Z in the terminal")
   7. 글 편집 제스처
   8. **Ctrl 빠른 길**: Cmd·Option 없는 Ctrl이고 marked 글이 없으면 `charactersIgnoringModifiers`로 바로 `ghostty_surface_key`에 보내고, Ghostty가 처리하지 않았을 때만 IME로 넘긴다(`:7502-7570`)
   9. `ghostty_surface_key_translation_mods`(`macos-option-as-alt`용)와, 바뀐 modifier로 다시 만든 `NSEvent`(`:7572-7598`)
   10. `keyTextAccumulator`를 둔 `interpretKeyEvents`(`:7604-7631`)
   11. IME가 키를 먹었는지 판단
   12. `ghostty_input_key_s`(keycode, mods, `consumed_mods`, `unshifted_codepoint`, `composing`, text)를 만들어 `sendGhosttyKey`
4. Ghostty 자체의 binding, sequence(`ctrl+b>c`), key table은 `ghostty_surface_key` 안에서 판단한다. 대응이 없는 Ghostty 호스트 action은 false를 돌려주고 `ghostty.actions`로 로그에 남는다(`external/cmux/docs/ghostty-keybindings.md`).

key-up 장부: 누름이 Ghostty에 닿지 않았으므로 key-up도 삼켜야 하는 keycode 집합들(`imeConsumedKeyUps`, `keyboardCopyModeConsumedKeyUps`, `textEditingGestureConsumedKeyUps`, `manualNamedKeyConsumedKeyUps`). 포커스가 바뀌면 모두 비운다(`:6981-6984`, `:7095-7098`). `:7487-7493`의 주석: AppKit은 Cmd가 붙은 key-up을 responder chain에 보내지 않으므로, 그것을 기록하면 "그 코드가 남아 … 뗌을 읽는 앱에서 방향키가 눌린 채로 남는다".

### IME

`NSTextInputClient`는 `GhosttyTerminalView.swift:14480`, `14727-15055`, helper는 `external/cmux/Sources/GhosttyNSView+IMEComposition.swift`, `external/cmux/Sources/GhosttyTextInputSupport.swift`.

- marked 글은 view가 쥐고(`markedText: NSMutableAttributedString`, `markedSelectedRange`) `ghostty_surface_preedit(ptr, len)`으로 Ghostty에 넘긴다. preedit는 Ghostty가 그린다. `syncPreedit`는 `interpretKeyEvents` 뒤에 돌고, `setMarkedText`가 keyDown 밖에서 오면(예: 조합 중 자판 바꾸기) 바로 돈다(`:14805-14812`).
- `setMarkedText`는 `replacementRange`를 지금 marked 글에 대한 상대 위치로 따른다. "일본어 IME는 변환 상태를 고칠 때 부분 범위 교체를 쓰고, Backspace에는 빈 교체를 쓴다"(`:14765-14781`). `selectedRange`도 marked 글의 좌표로 옮긴다.
- keyDown 중의 `insertText`는 accumulator에 붙이기만 한다. 글은 `interpretKeyEvents`가 돌아온 뒤 `composing=false`인 키 이벤트로 보낸다. keyDown 밖(후보 클릭, 이모지 선택기, 받아쓰기)에서는 바로 surface로 간다. 밖에서 확정된 글(AX·받아쓰기, `withExternalCommittedText`)은 제어 문자를 지운다(`sanitizeExternalCommittedText`). 프로그램이 부르는 NSTextInputClient 호출은 ESC 바이트를 유지한다(`:15006-15020`).
- IME가 키를 먹었는지(`shouldSuppressGhosttyKeyForwardingAfterIMEHandling`, `IMEComposition.swift`): marked 글이나 그 선택이 바뀌었으면 보내지 않는다. 입력기 source(source id에 `.inputmethod.`)가 marked 글을 가지고 있으면 방향키, Page, Home/End, Space, Return, Esc, Tab, Delete는 바뀐 것이 없어도 IME에 남긴다. **한국어 2벌식 예외**: marked 글이 있을 때 modifier 없는 Left/Right는 터미널로 보낸다(#4093, 허용 목록에는 `com.apple.inputmethod.Korean.2SetKorean` 하나만 있다).
- `interpretKeyEvents` 동안 자판 ID가 바뀌면 입력기가 이벤트를 가져간 것이므로(예: Shift+Space로 source 바꾸기) 키를 보내지 않는다(`:7640-7653`).
- 이 키 전에 preedit가 있었으면 `composing`도 true다. "조합 중의 Backspace가 앞의 터미널 입력을 지우지 않고 조합만 취소하도록"(`:7689-7691`).
- 특수한 경우: 베트남어 Telex는 Backspace에서 확정하고 `deleteBackward:`를 요청한다. 확정은 글로 보내고 Backspace는 따로 다시 보낸다. "Ghostty는 Backspace 키에 붙은 UTF-8을 버리기" 때문이다(`:7693-7706`). 주음(Bopomofo)의 넣은 preedit 버퍼(`insertBopomofoPreeditText`). 숫자 패드 IME의 두 번 확정 걸러내기(`NumpadIMECommitDeduplicator`, `GhosttyTextInputSupport.swift:29`). `doCommand(by:)`를 비워 `interpretKeyEvents`가 삑 소리를 내지 않게 하고, `deleteBackward:`를 기록한다(`:7155-7160`). responder chain action을 쓰는 음성 입력 앱을 위한 인자 하나짜리 `insertText:`(`:7165-7169`).
- `firstRect(forCharacterRange:)`는 `ghostty_surface_ime_point`를 쓰고(좌상단 기준을 좌하단 기준으로 뒤집는다), 빈 범위에는 **폭 0**을 준다. "받아쓰기는 삽입 위치에 상자가 아니라 caret 사각형을 기대한다"(`:14889-14937`). marked 글이 없으면 `attributedSubstring`·`selectedRange`가 터미널의 선택을 내주므로 서비스와 받아쓰기가 그것을 읽을 수 있다. macOS 14의 `unionRectInVisibleSelectedRange`·`documentVisibleRect`도 구현한다.

### 포커스

`becomeFirstResponder`(`:6978-7090`)는 런타임이 생기기 전에 원하는 포커스를 기록해 `createSurface`가 뒤에 적용하게 한다. split 중 SwiftUI가 부모를 바꾸는 동안("이전 view가 포커스를 가져감")과 view가 숨었거나 아주 작을 때는 포커스를 받지 않는다. 포커스 coordinator가 막을 수 있다(`allowsTerminalKeyboardFocus`). 실제로 포커스를 받으면 `ghostty_surface_set_focus(true)`를 부르고 **display ID를 다시 정한다**. "Ghostty는 포커스가 있을 때만 display id가 바뀌면 vsync display link를 다시 시작하기" 때문이다(`:7063-7068`). 그다음 강제로 새로 그린다. `resignFirstResponder`는 추적하던 마우스 버튼을 (미뤄서) 놓고, copy mode를 취소하고, `set_focus(false)`를 부른다.

## 스크롤백, resize, 스크롤

- **스크롤백은 Ghostty에 있다.** 호스트는 실제 `NSScrollView`로 그것을 비춘다. 문서 높이는 `GHOSTTY_ACTION_SCROLLBAR {total, offset, len}`에서 온다. `enqueueScrollbarUpdate`(`GhosttyTerminalView.swift:4051-4084`)는 lock 아래 가장 새 값만 두고 main으로 한 번 넘어간다. 처리할 때 `ghostty_surface_scrollbar`로 스크롤바를 다시 읽는다. "콜백 값은 모아진 것이라 main 스레드 입력보다 오래되었을 수 있다." `synchronizeScrollView`(`:14225`)는 사용자가 스크롤하는 중이거나 스크롤백을 보고 있지 않으면 clip view를 `rowsBelowViewport * cellHeight`로 옮긴다(`TerminalScrollbackViewportIntent`, `CmuxTerminalCore/Scrollbar/`). 사용자의 스크롤은 `performBindingAction("scroll_to_row:N")`이 된다(`:14315-14342`). 수동 mirror는 그것을 원본으로 되돌려 보내지 않는다("원본 터미널을 reflow시킬 수 있다").
- **resize**: 크기는 "pane geometry commit"(`synchronizeCoreSurface`, `:14160`, interactive 또는 settled 단계)을 거쳐 `TerminalSurface+Sizing.swift`로 간다. backing 픽셀은 upstream과 맞추어 **버리고, 올리지 않는다**(`:8-10`). `TerminalSurfaceResizeCoalescingPolicy`(`Surface/TerminalSurfaceResizeCoalescingPolicy.swift`): 프로세스를 가진 surface에서 **칸 격자를 바꿀 수 없는 픽셀만의 변화는 보내지 않는다**. "Ghostty의 렌더러·PTY 합친 resize API가 해 없는 픽셀 흔들림을 SIGWINCH로 바꾸고", tmux 클라이언트가 그것을 알아채기 때문이다. 판단은 `shouldApplySurfacePixelSizeChange`(`TerminalSurface+Sizing.swift:57`).
- **크기 공유**(`external/cmux/docs/shared-terminal-sizing.md`, `external/cmux/Packages/macOS/CmuxTerminalSharing`): 여러 기기가 PTY 하나를 볼 때 "PTY를 가진 프로세스가 크기를 정한다". 정책은 `smallest`(기본, "Fit everyone"), `latest`(tmux 3.1의 `window-size latest`. 활동 = attach, 포커스 클릭, 키, 붙여넣기, 마우스. hover와 뒤의 탭은 **세지 않는다**), `largest`, `priority`, `fixed`. 같은 사용자의 Mac이 셀 때는 폰을 세지 않는다. viewport가 격자와 다른 viewer는 빈 쪽을 향한 변에 1pt 테두리, 격자 밖에 옅은 빗금, 그리고 `118×38 · Maya's Mac`(+ `· 12 cols hidden`) 같은 칩을 그린다. reducer 하나를 두 번(Swift와 Rust) 썼고 `external/cmux/schemas/terminal-sizing/fixtures.json`로 맞춘다.
- **앱 재시작을 넘는 스크롤백**(프로세스는 되살리지 않는다): `SessionScrollbackCheckpoint.swift:37-48`. 60초마다 checkpoint, 친 지 5초가 지난 뒤에만, checkpoint 한 번에 VT export 최대 3개, main 스레드 예산 50ms, 느린 터미널은 10분 backoff. PTY tee가 "지난 저장 뒤 출력 있음"을 표시한다. 복원할 때 VT 글을 0700 임시 파일에 쓰고 `CMUX_RESTORE_SCROLLBACK_FILE`을 환경으로 넘기면, **셸 연동이 그 파일을 새 PTY에 `cat`한다**. 앞뒤에 가짜 `OSC 1337;CurrentDir=kitty-shell-cwd://HOST/.cmux/session-scrollback-replay/TOKEN/start|end` 표시를 둔다. 앱은 PWD action에서 이 표시를 알아보고 다시 보이기와 실제 출력을 가른다(`external/cmux/Resources/shell-integration/cmux-bash-integration.bash:245-260`, `external/cmux/Sources/SessionPersistence.swift:2020-2025`). 다시 보이기는 한 번만 쓴다. 만든 뒤 환경 키를 지운다(`RuntimeLifecycle.swift:885-887`).

## Ghostty에서 Swift로 오는 이벤트

`action_cb` 하나 → `GhosttyApp.handleAction(target:action:)`(`GhosttyTerminalView.swift:3224`). 콜백은 Ghostty 스레드에서 돈다(main의 `ghostty_app_tick` 안의 app 스레드, 또는 어떤 action은 IO·렌더러 스레드). 그래서 case마다 C 문자열을 바로 복사하고, 살아 있는지 확인하며 `DispatchQueue.main.async`로 넘긴다. 호스트 수준 action(새 탭, goto_tab, quit 따위)은 `performOnMain`으로 `GhosttyHostActionHandler`에 간다. "C ABI가 돌아가기 전에 수행 가능 여부를 요구하기" 때문이다(`:3225-3230`).

| Action | PTY 흐름에서의 출처 | cmux가 하는 일 |
| --- | --- | --- |
| `SET_TITLE`(`:3544`) | OSC 0/2 | `titleUpdateIngress.submit(...)` → `GhosttyTitleUpdateDispatcher`: main 밖에서 surface마다 모으고, 간격마다 최대 한 번 내보내며, 마지막 제목은 늘 남긴다(`external/cmux/Sources/GhosttyTitleUpdateDispatcher.swift:4-8`). `TerminalTitleChurnFilter`는 제목 어디에 있든 홀로 선 spinner 글리프를 지워 움직이는 제목이 같게 비교되게 하고, 2개 이상 이어진 점자 문자(실제 점자 글)는 남긴다(`CmuxTerminalCore/TitleChurn/TerminalTitleChurnFilter.swift:1-11`) |
| `PWD`(`:3559`) | OSC 7 / OSC 1337 CurrentDir | pwd와 함께 믿을 수 있는 스크롤바와 행 공간 revision을 싣는다(포크: "Notification replay viewport authority"). `GhosttyCurrentDirectoryActionDispatcher`가 처리한다("Ghostty의 직렬 PTY 콜백에서 main actor로 막히지 않고 순서 있게 넘기기"). 스크롤백 다시 보이기의 경계 표시도 싣는다 |
| `DESKTOP_NOTIFICATION`(`:3573`) | OSC 9, 777, **99**(포크) | 탭, surface, 제목, 본문, 그리고 흐름의 그 시점의 cwd snapshot(알림 hook용)을 `GhosttyDesktopNotificationIngress`로. 앱을 대상으로 한 알림은 아무 일도 하지 않는다 |
| `PROGRAM_STATUS`(`:3341`) | **OSC 7501**(포크) | state(working/done/blocked/error/clear/idle), kind(permission/question/auth), progress, id, app, title, msg, 이벤트 `promptStart`인지 보고인지 → `workspace.applyProgramStatus` |
| `SECURE_INPUT` ON/OFF(`:3464`) | OSC가 아니다. Ghostty의 **termios 폴링**이 foreground 프로그램이 echo를 끈 canonical 모드에 들어가는 것을 본다 | pane에 암호 배지(`setPasswordInputActive`). TOGGLE(키 binding)은 무시한다 |
| `RING_BELL` | BEL | `ringBell`(소리 파일·음량 설정) |
| `MOUSE_SHAPE`, `MOUSE_OVER_LINK` | OSC 22, hover | NSCursor, 링크 hover의 URL overlay |
| `SCROLLBAR`, `CELL_SIZE` | — | 위의 스크롤백. `cellSize`는 IME 사각형과 스크롤 계산에 쓴다 |
| `COLOR_CHANGE` | OSC 10/11/12/4 | surface마다의 배경 덮어쓰기 → 호스트 layer 배경(`:3589-3600`) |
| `START/END_SEARCH`, `SEARCH_TOTAL/SELECTED`, `KEY_SEQUENCE`, `KEY_TABLE`, `OPEN_URL`, `SHOW_CHILD_EXITED`, `SELECTION_CHANGED`, `RELOAD_CONFIG`, `CONFIG_CHANGE`, split | — | 검색 UI, key table 표시, 링크 보내기(`TerminalLinkRouter`), 자식 종료, 선택이 바뀔 때 접근성 알림 |

cmux의 셸 연동은 자기 데이터(cwd, 브랜치, 포트, 셸 상태)에 OSC를 쓰지 **않는다**. cmux 제어 소켓에 쓴다(환경 `CMUX_SOCKET_PATH`, `RuntimeSurfaceCreation.swift:123-134`). cmux가 더한 OSC는 포크의 99와 7501, 그리고 다시 보이기 경계에 빌려 쓰는 1337 CurrentDir 표시뿐이다.

## 클립보드

- **쓰기**(OSC 52와 복사) `write_clipboard_cb`(`GhosttyTerminalView.swift:897-937`): MIME 표현 여럿(`TerminalClipboardRepresentationDecoder`), text/plain을 fallback으로 더한다. 신뢰는 `permitsClipboardWrite`(`TerminalSurface.swift:250-310`). 로컬 exec PTY는 저절로 쓸 수 있다. 수동 mirror와 원격 PTY는 **같은 call stack 위의** 사용자 제스처나, 남아 있는 포인터 선택 허락(세 번 클릭에 최대 3번 쓰기, 15초 deadline)이 있어야 한다. "그쪽의 OSC 52는 원격에서 온 입력이라 사용자 제스처 없이 이 Mac의 클립보드를 덮어써서는 안 된다." SSH 호스트는 자기 신뢰 저장소가 있다(`CmuxSSHClipboardTrust`).
- **읽기** `read_clipboard_cb` → `GhosttyApp+RuntimeClipboardRead.swift`. 붙여넣기 키를 처리하는 동안 thread-local(`pthread_key_t`)에 네이티브 붙여넣기 의도를 동기로 표시해, Cmd+V에서 시작한 읽기와 순서 없이 온 OSC 52 읽기를 가른다(`GhosttySurfaceCallbackContext.swift`, TLS 주석). 수동 mirror는 `clipboard-read = allow`여도 OSC 52 읽기를 받지 못한다. `confirm_read_clipboard_cb` → `TerminalUnsafePasteConfirmationPolicy`: `terminal.confirmUnsafePaste`를 켜지 않으면 Ghostty의 위험한 붙여넣기 보호를 묻지 않고 허락한다. `clipboard-read = ask`에서 OSC 52 읽기는 늘 sheet를 띄운다.
- **pasteboard 읽기는 따로 끝낼 수 있는 프로세스에서 한다**: `TerminalPastePreparationWorkerClient`(`external/cmux/Sources/TerminalPastePreparationWorkerClient.swift`). 글은 미리 띄워 둔 작은 helper `bin/cmux-paste-text-worker`가, 그림과 파일은 앱 바이너리를 `--cmux-paste-preparation-worker`로 다시 실행해서 다룬다(`external/cmux/Sources/CmuxWorkerEntrypoint.swift`). 요청·응답 JSON은 비공개 임시 폴더에 두고, 크기 제한과 symlink 검사를 한다(`:120-240`). 주석의 이유: "provider(글만 주는 것도)는 끝낼 수 있어야 하고 … provider 읽기는 앱 안에 들어오지 않는다. … 멈추거나 죽은 provider는 그 자리에서 실패해야 하고 두 번 돌아서는 안 된다." 다른 앱의 lazy pasteboard provider는 오래 막을 수 있다.
- 복사 기능: Ghostty의 행 wrap 표시로 soft wrap을 잇고, 폭을 다 채운 행에 대한 hard wrap 짐작은 켜야 쓴다(`CmuxTerminalCore/Clipboard/TerminalSoftWrapCopy.swift`). "Paste as One Line"(`TerminalPasteLineJoin.swift`: 끝의 `\`를 빼고, 다듬고, 빈 행을 버리고, 공백으로 잇는다). HTML을 평문으로 바꾸기(`Pasteboard/HTMLPlainTextParser.swift`).

## 예측 로컬 echo(원격 셸만)

`external/cmux/Packages/macOS/CmuxTerminal/Sources/CmuxTerminal/Prediction/TerminalPredictionCenter.swift`와 `TerminalPredictionOverlayView.swift`: mosh 방식의 예측 echo를 overlay로 그린다. **셸이 다른 기계에서 도는 surface에만** 쓴다. 입력은 키 입력(main 스레드), PTY 출력(IO 스레드, tee에서), 보인 프레임(렌더러 콜백)이다. 기능이 꺼져 있으면 읽기 경로의 비용은 덩어리마다 relaxed atomic load 하나다. `sendGhosttyKey`(`GhosttyTerminalView.swift:7881-7905`)는 `ghostty_surface_key` **전에** `ghostty_surface_key_is_binding`을 묻는다. 그 뒤에는 "binding이 먹은 키(`ctrl+a>c`의 `c`)가 더는 binding으로 나오지 않기" 때문이다. Ghostty의 `PREDICTION_LOCAL_ONLY` binding 표시는 PTY에 쓰지 않는 binding을 가리킨다.

## 성능 작업, 층별

- 포크: 포커스 없는 surface 33ms 간격, mailbox 한 차례의 상한, 막히지 않는 수명 칸, 숨은 렌더러 회수와 공유 파이프라인, frame lease 돌리기, 글꼴 모음 훑기 없는 CJK fallback, `os/open` 헛돎 수정.
- 앱: 픽셀만의 resize 모으기, 스크롤바의 마지막 값 모으기, 제목 모으기와 spinner 필터, `_tickScheduled`로 tick 모으기(`:1869`), 스크롤하는 동안의 지연 표본(`:1879-1897`, `markScrollActivity`), 복원 때 띄우기 간격, 필요할 때만 내는 렌더 프레임·tick 알림(`RenderDemandCounter`: 필요한 쪽이 있을 때만 프레임 알림을 낸다).
- 계측: debug에서만 도는 `CmuxTypingTiming`이 keyDown마다 단계별 시간을 나눈다(`ensureSurfaceMs`, `interpretMs`, `syncPreeditMs`, `ghosttySendMs`, 1ms를 넘으면 로그. `:7390-7414`). 테스트용으로 `TerminalChildExitProbe`의 키·닫기 probe 파일.
- `external/cmux/docs/performance/`에는 관계없는 글 두 개(이벤트 로그 묶기 #12984, bash PR poller 없애기 #15067)만 있다. 터미널 core에 관한 것은 없다.

## 메모리 압박

`external/cmux/Packages/macOS/CmuxMemoryPressure`, `external/cmux/Sources/App/MemoryPressureMonitor.swift`, `external/cmux/Sources/AppDelegate+PaneMemoryGuardrail.swift`.

- 입력: `DispatchSource.makeMemoryPressureSource`(`MemoryPressureMonitor.swift:208`), 앱 자신의 `task_vm_info` footprint, 그리고 앱과 자식 프로세스(셸, 에이전트, 개발 서버)를 합친 "coalition" footprint. 이것은 비공개 `coalition_info_resource_usage`를 `dlsym`으로 읽는다. 구조체 배치를 확인한 macOS 14/15/26에서만 읽는다. macOS 27은 "macOS 27 호스트에서 커널 버퍼를 확인할 때까지 끔"(`DarwinMemoryPressureCoalitionSampler.swift:11-21`).
- 정책(`MemoryPressureAggregatePolicy.swift`): coalition이 RAM의 50% 이상이면 warning, 70% 이상이면 critical. 남은 메모리가 20% 이하 / 10% 이하일 때 확정한다.
- 대응은 목록에 등록한다(`AppDelegate+PaneMemoryGuardrail.swift:27-72`): 렌더러 회수(숨은 렌더러 놓기), 숨은 브라우저 webview, **에이전트 hibernation**(합친 압박이 오면 쉬는 에이전트를 끝내고 뒤에 resume 명령으로 되살린다), 알림 캐시. 제어 tty로 pane마다 프로세스 트리의 메모리를 재는 일(`PaneMemoryGuardrail.swift`)은 아직 돌지만 UI는 없앴다(#6614).

## 크래시

- GhosttyKit은 Sentry envelope를 `.ghosttycrash` 파일로 cmux 전용 폴더에 쓰는 crash reporter와 함께 build한다(release 태그 `...-crashsubdir-cmux-crash-sentry-off...`). `GhosttyCrashBreadcrumb`(`external/cmux/Sources/GhosttyCrashBreadcrumb.swift`)는 binary image 경로가 지금 실행 파일과 맞고, 마지막 정상 종료와 마지막으로 보인 크래시보다 새로운 가장 최근 크래시 파일을 찾아 알림을 띄운다. `GhosttyCrashReportMetadata.swift:90-110`은 예외 종류, 이유, mechanism을 읽어 PostHog로 보낸다.
- 정상 종료 표시: 띄울 때 bundle마다 `lifecycle/running.sentinel`을 쓰고 정상 종료 일을 모두 끝낸 뒤 지운다. 그래서 "teardown 중의 크래시도 … 비정상으로 남는다"(`GhosttyCrashBreadcrumb.swift:110-205`). 비정상 종료 뒤 주 세션 snapshot이 없으면 `-previous` generation에서 되찾는다(`AppDelegate+CrashSessionSnapshotRemoval.swift:6-16`). 셸과 에이전트는 앱 크래시를 넘지 **못한다**(Ghostty가 가진 자식이다). 돌아오는 것은 배치, 스크롤백 글, 에이전트 resume id뿐이다.

## 작은 패키지

- `CmuxTerminalImport`: iTerm2, Terminal.app, Alacritty, Kitty, WezTerm(정적 Lua 읽기), Warp, Ghostty의 설정을 읽어 Ghostty 설정 키와 만든 테마 파일로 옮긴다(`Mapping/GhosttyImportMapper.swift`). 적용 전에 diff·계획 단계가 있다.
- `CmuxWindowing`: 여러 창으로 보내기, 여러 화면에 걸친 visible frame 맞추기, 한 인스턴스 정책.
- `CmuxTerminalSharing`: 크기 공유 호스트와 릴레이, 원격 Mac viewer.
- `CmuxTerminalCore`: 순수한 정책들(copy mode, GitHub ref를 포함한 링크 보내기, 프롬프트·암호 알아보기, 설정 찾기와 live reload, 단축키 풀기).

## subline-terminal에 쓸 것

1. **데몬 분리가 cmux의 가장 비싼 문제 부류를 이미 푼다.** cmux는 PTY를 GUI 프로세스에 두므로 앱 크래시, 갱신, 두 번째 실행이 모든 셸을 죽인다(`SingleInstanceConflictPolicy.swift:5-11`의 사고, 위 "크래시"). 로컬 터미널에 대한 답은 켜야 쓰는 tmux다(`external/cmux/docs/local-tmux.md`). Cloud에서는 subline-terminal의 모델을 다시 만들었다: 터미널마다 host 프로세스, 갱신할 때 데몬이 넘겨받기, 넘겨주는 SIGTERM, 앞으로 호환되는 host 프로토콜(`external/cmux/docs/cloud-guest-upgrades.md:52-60`). 그쪽 규칙은 `upgrade.rs`·`proto::VERSION`의 점검 목록으로 쓸 만하다: 새 플래그나 환경 변수를 이전 supervisor에 필수로 요구하지 않는다. journal 마이그레이션은 한 방향이라 롤백은 새 데몬이 돌기 전에만 안전하다. "시작 시간은 데이터에 달렸다"(12GB journal ≈ 3분). 새 데몬이 몇 초 안에 답한다고 가정하지 않는다.

2. **읽기 스레드와 콜백 사이의 teardown 순서.** cmux는 IO reader가 아직 tee 콜백을 부르는데 userdata를 놓아 use-after-free가 났고(`TerminalSurface.swift:930-937`), free를 deadline 관찰자와 함께 main 밖으로 옮겨야 했다(`TerminalSurfaceRuntimeTeardownCoordinator.swift:9-25`). subline-terminal에서는 같은 순서가 macOS 클라이언트의 창 닫기에 해당한다: 렌더·display 콜백이 더는 돌 수 없을 때까지 Metal layer의 소유자를 살려 둔다. 데몬에서는 PTY 읽기 스레드가 join할 때까지 세션의 `Term`·tap을 살려 둔다. 지금 코드가 이 순서를 지키는지는 확인 필요.

3. **Darwin의 PTY EOF.** 포크 수정 \[1213\]: 죽은 descriptor가 `POLLHUP` 없이 읽을 수 있는 상태로 남아 reader가 헛돌 수 있으므로 0바이트 읽기를 확실한 EOF로 봐야 한다. `getpgid`가 자식을 더는 보이지 않으면 nonblocking `waitpid`로 거둔다. subline-terminal의 `crates/daemon/src/event_loop.rs:93`은 `Ok(0)`을 "더 읽을 것 없음"으로 보고 level-triggered poll로 돌아간다. macOS에서 자식 종료를 늘 따로 알아내는지는 확인 필요(PTY가 죽었는데 fd가 계속 읽을 수 있으면 헛돈다). 맥에서 데몬 테스트로 볼 만하다.

4. **bracketed paste는 한 번에 써야 한다.** cmux는 파서의 답이 `ESC[200~…ESC[201~` 안에 끼지 않게 하려고 포크 패치가 필요했다 \[816\]. subline-terminal은 이미 울타리를 친 붙여넣기 전체를 한 문자열로 만든다(`crates/terminal/src/view/input.rs:361`). 데몬도 `Event::PtyWrite` 답을 같은 queue로 쓴다(`crates/daemon/src/daemon/mod.rs:652`). 붙여넣기를 queue의 항목 하나로 유지하고, `event_loop.rs:150-175`의 `WouldBlock` 때 맨 앞 유지도 그대로 둔다. cmux의 libxev 수정 \[1053\]과 같다.

5. **픽셀만의 resize와 SIGWINCH.** cmux는 격자를 바꿀 수 없는 크기 변화가 tmux 클라이언트에 SIGWINCH 소음을 일으켜 걸러 낸다(`TerminalSurfaceResizeCoalescingPolicy.swift`). subline-terminal의 `Session::resize`는 `cell_width/height`를 포함한 `Size`를 비교하므로(`crates/daemon/src/session.rs:188-202`) 창의 픽셀 흔들림은 PTY에 닿지 않는다. 격자가 같은 글꼴 크기 변화는 여전히 SIGWINCH와 tap에 대한 전체 다시 보내기를 일으킨다. `ws_xpixel`이 바뀌므로 아마 괜찮지만, resize 때의 dump 때문에 글꼴 확대 한 단계마다 붙은 클라이언트가 전체를 다시 그린다는 점은 적어 둔다.

6. **포커스 없는·가려진 창의 렌더링.** cmux는 포커스 없는 surface를 프레임당 33ms 이상으로 두고 숨은 것의 GPU 상태를 놓는다. 동기는 여러 에이전트가 출력을 흘릴 때의 WindowServer 부담이었다 \[304, 881\]. subline-terminal의 macOS 클라이언트는 `Effect::Redraw`마다 동기로 그리고(`crates/terminal/src/macos/mod.rs:160-176, 408-412`) 가려짐 검사가 없다(grep에 없었다). 창이 여럿이고 각각 출력이 흐를 때 싼 방법: `NSWindow.occlusionState`에 `.visible`이 없는 동안 그리지 않고, 돌아오면 한 번 그린다. 포커스 없는 창은 one-shot 타이머로 30fps쯤에 묶고 그사이 바뀐 것을 한 번에 그린다(cmux의 간격 조절 노트: 그리기 전에 간격 조절을 풀어야 미뤄진 프레임을 잃지 않는다). subline-terminal에서 가려져 있을 때 `nextDrawable()`이 막는지는 확인 필요.

7. **display ID·vsync 멈춤은 알려진 문제 부류다.** cmux는 display ID가 바뀌면 display link를 다시 시작하고 포커스 때 다시 정한다. 다시 포커스할 때까지 멈춘 surface가 계속 나왔기 때문이다(`RuntimeLifecycle.swift:888-899`, `GhosttyTerminalView.swift:7063-7068`, 포크 \[1971\]). subline-terminal은 지금 display link를 쓰지 않으므로(필요할 때 그리기, 애니메이션에 8ms 타이머, `mod.rs:181-190`) 지금은 해당하지 않는다. CVDisplayLink·CADisplayLink를 더한다면 처음부터 `NSWindow`의 화면 변경에 묶는다. cmux의 drawable 수 세기(`GhosttyMetalLayer.swift:107-113`)는 "창이 실제로 내고 있나"를 보는 싼 probe 신호이고 `$SUBLINE_TERMINAL_PROBE`로 내보일 수 있다.

8. **subline-terminal의 `NSTextInputClient`가 지금 건너뛰는 IME 세부**(`crates/terminal/src/macos/view.rs:262-345`):
   - `setMarkedText`가 `selectedRange`와 `replacementRange`를 무시한다(`view.rs:286-299`). cmux는 일본어 IME가 변환 중 부분 범위를 고치고(Backspace에는 빈 교체) 하므로 `replacementRange`를 marked 글에 대한 상대 위치로 적용한다(`GhosttyTerminalView.swift:14765-14781`). `selectedRange`가 marked 글의 끝을 돌려주는 것(`view.rs:310-313`)도 preedit 안의 IME caret을 잃는다.
   - `firstRect`가 범위를 무시하고 커서 상자를 돌려준다. cmux는 받아쓰기를 위해 빈 범위에 폭 0을, marked가 아닌 비지 않은 범위에는 선택 사각형을 돌려준다(`:14889-14937`).
   - 조합 중의 Backspace: 키 전에 preedit가 있었으면 그 키를 composing으로 본다. 그래야 preedit를 비우는 Backspace가 셸 행의 글자까지 지우지 않는다(`:7689-7691`). `view/`에 한국어와 일본어 core 테스트로 둘 만하다.
   - 한국어 2벌식: marked 글이 있을 때 Left/Right를 터미널로 보낸다(확정 + 이동)(`IMEComposition.swift`, #4093). 다른 입력기는 조합 중 이동 키를 IME에 남긴다.
   - `interpretKeyEvents` 동안 자판 ID가 바뀌면 IME가 키를 가져간 것이다(Shift+Space로 source 바꾸기)(`:7640-7653`).
   - 음성 입력 앱을 위한 인자 하나짜리 `insertText:`(`:7165-7169`), 밖에서 확정된 글의 제어 문자 지우기.
   - 경로마다의 key-up 삼키기 집합, 포커스가 바뀌면 비우기, Cmd key-up은 기록하지 않기(`:7487-7493`). 마지막 것은 kitty keyboard protocol의 뗌 이벤트에 중요하다.

9. **키 binding의 우선순위를 계약으로 적기.** `external/cmux/docs/ghostty-keybindings.md`는 이렇게 적는다: 앱 단축키가 키나 leader를 터미널보다 먼저 가져간다. 터미널 binding은 터미널에 포커스가 있을 때만 적용된다. 프롬프트에서 Cmd+Z는 `Ctrl+_`(셸 undo)가 되지만 전체 화면 프로그램에서는 원래 키로 간다. subline-terminal도 `[keys]`와 프로그램의 바이트 사이의 같은 층을 문서로 적을 수 있다. Cmd+Z→`Ctrl+_`는 core가 아는 "alternate screen인가 아닌가"와 맞는다.

10. **끝난 세션을 남길 때의 모양.** cmux는 250ms 안에 자식이 끝난 pane을 남기고(오류를 보이려고), 마우스 보고, 포커스 보고, bracketed paste, DECCKM을 지워 죽은 pane이 마우스를 삼키지 않고 글을 고르게 한다(`GhosttyApp+ChildExitPolicy.swift:71-90`). subline-terminal은 끝난 세션을 목록에 남긴다("끝남"). 자식이 끝날 때 데몬의 `Term`에서 그 모드들을 되돌리는 것은 작은 데몬 변경이고, 끝난 세션의 화면을 마우스로 훑을 수 있게 한다.

11. **pasteboard 읽기는 다른 앱의 lazy provider에 막힐 수 있다.** cmux는 pasteboard 읽기를 deadline이 있는, 끝낼 수 있는 helper 프로세스로 옮겼다(`TerminalPastePreparationWorkerClient.swift:120-260`). subline-terminal은 `NSPasteboard`를 main 스레드에서 읽는다(`mod.rs`의 `Effect::Paste` 경로. 모든 경로가 그런지는 확인 필요). worker 전체는 과하다. 싼 단계: `public.utf8-plain-text`만 읽고, 큰 붙여넣기나 그림에서 멈춘 적이 생기면 background 스레드에 timeout을 둔다. cmux의 OSC 52 신뢰 나누기(로컬 쓰기는 저절로, 원격에서 온 쓰기는 제스처가 있어야)도 적어 둘 정책이다. subline-terminal의 세션은 ssh일 수 있고 데몬은 그것을 구별하지 못한다.

12. **제목 흔들림.** 에이전트는 OSC 제목의 spinner 글리프를 움직인다. cmux는 surface마다 모으고 비교 전에 홀로 선 spinner 글리프를 지운다(`TerminalTitleChurnFilter.swift:1-11`). subline-terminal의 사이드바와 `ls --watch`는 spinner 프레임마다 다시 보낼 것이다(확인 필요). 제목이 `SessionInfo`에 닿기 전에 데몬에서 이것을 하면 `ls --watch`의 행과 사이드바 다시 그리기가 줄어든다.

13. **크기 공유 계약.** 여러 창(또는 CLI `attach`)이 subline-terminal 세션 하나를 볼 수 있게 된다면 `external/cmux/docs/shared-terminal-sizing.md`가 바로 쓸 수 있는 계약이다: PTY를 가진 쪽이 정한다. 정책은 `smallest`(기본) / `latest`(활동 = 키, 붙여넣기, 마우스, 포커스 클릭. hover는 아니다) / `largest` / `fixed`. 격자보다 큰 viewer는 테두리, 빗금, `cols×rows · device` 칩을 그린다. 격자보다 작은 viewer는 잘린 가장자리를 fade로 보인다. 두 구현이 공유하는 fixture 기반 테스트. 여러 attach가 생긴 뒤에만 해당한다. 그 전에는 "마지막으로 활동한 클라이언트가 이긴다"가 가장 단순하다.

14. **복원 때 띄우기 간격.** subline-terminal이 세션을 한꺼번에 많이 다시 만들게 된다면(plan의 "끝남(재부팅)" 복원 안), cmux는 로그인 셸 여럿이 PAM과 Launch Services를 동시에 돌리지 않도록 띄우기 사이를 125ms(에이전트 resume 뒤 750ms) 둔다(`TerminalSurfaceRestoreSpawnScheduler.swift:3-15`).

15. **표시를 둔 셸 경유 스크롤백 복원.** cmux는 새 셸이 VT 파일을 `cat`하게 해 저장한 스크롤백을 다시 보이고, 앞뒤를 터미널이 알아보는 OSC 표시로 감싼다(위 "스크롤백, resize, 스크롤"). subline-terminal의 데몬은 `Term`을 가지므로 자식이 시작하기 전에 저장한 바이트를 파서에 바로 넣을 수 있다. 더 단순하고 셸 연동이 필요 없다. 가져올 것은 checkpoint 정책이다: N초 쉰 뒤에만, checkpoint마다 시간 예산, 느린 세션은 backoff, 읽기 스레드가 켜는 "지난 checkpoint 뒤 출력 있음" 표시.

16. **포크 관리를 vendored crate의 본보기로.** `external/cmux/docs/ghostty-fork.md`는 로컬 패치마다 요약, 실패하는 테스트 다음 수정의 커밋, 다음 merge가 지켜야 할 불변식을 적은 "충돌 노트"를 둔다. subline-terminal이 `alacritty_terminal`을 패치하게 되면 같은 형식(`docs/`에)이 싸고 갱신을 안전하게 한다.

해당하지 않거나 옮길 가치가 없는 것: IOSurface frame lease 돌리기 \[1421\](IOSurface layer에만 해당한다. subline-terminal은 `CAMetalLayer` drawable을 쓴다), 창 portal(SwiftUI와 split 때문에만 필요하다), 예측 echo(원격 셸 기능), coalition 메모리 표본(비공개 ABI, macOS 버전마다 막힌다), `display_cb` ivar 지우기(Ghostty의 layer에 특유하다).
