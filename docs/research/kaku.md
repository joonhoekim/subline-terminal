# kaku

WezTerm을 포크해 글꼴·테마·셸 연동·맥 단축키를 미리 맞추고, AI 어시스턴트와 원격 접속을 더한 macOS 전용 터미널이다(tw93/Kaku). 확인한 커밋: `2a416f2`, MIT.

pane·탭·Lua 설정 같은 뼈대는 WezTerm의 것이고 subline-terminal의 설계와 방향이 다르다. 볼 것은 그 위에 더한 작은 기능들이다.

## 볼 만한 것

| 기능 | 그쪽에서 하는 법 | subline-terminal 지금 | 가져온다면 |
| --- | --- | --- | --- |
| 프로그램 상태(OSC 7501) | 프로그램이 `OSC 7501 ; state=working:id=…:app=…:kind=…:progress=…:title=<base64>:msg=…`로 `idle`·`working`·`done`·`blocked`·`error`·`clear`를 알린다. `7501;?`는 질의이고 터미널은 같은 글로 답한다. 받은 상태는 탭의 주의 점, 알림, `list --format json`의 `program_status`가 된다(`external/kaku/crates/wezterm-escape-parser/src/osc.rs`, `external/kaku/term/src/terminalstate/mod.rs`). 문서는 Claude Code 2.1.295 이상과 Codex 0.163 이상이 이것을 낸다고 적는다(확인 필요) | 없다(`crates`에 7501이 없다). 상태는 `status` 명령과 `hook claude`로 받고, 없으면 출력·벨·알림으로 짐작한다 | 데몬(`notes.rs`가 출력에서 알아보고 `asks.rs`가 질의에 답한다)에서 받아 `activity`의 알린 상태로 넣는다. `working`→busy, `blocked`→waiting, `done`·`idle`→idle, `error`는 지금 상태에 없어 정해야 한다. hook 설정 없이 상태가 오고, 에이전트마다의 변환기가 필요 없다. 작다. 프로토콜은 `activity`가 이미 있어 그대로일 수 있다 |
| 상태를 기다리는 명령 | `kaku cli wait --pane-id N --for done,blocked --next --timeout 20m`은 그 상태가 될 때까지 기다리고 끝낸 상태를 찍는다(시간이 다 되면 2). `--next`는 지금 상태를 떠난 뒤에만 센다(앞 차례의 `done`에 바로 끝나지 않게). `events [--for …] [--once] [--json]`은 바뀔 때마다 한 줄(`external/kaku/kaku/src/cli/wait.rs`, `events.rs`) | `ls --watch`가 목록 전체를 바뀔 때마다 JSON으로 찍고, `exec`가 명령 하나의 끝을 기다린다. 한 세션의 상태를 기다리는 명령은 없다 | CLI만: `subline-terminal wait NAME --for idle,waiting [--next] [--timeout]`. 데몬의 구독을 그대로 쓴다. 작다. 미결인 세션 사이의 메시지(plan의 4단계) 없이도 한 에이전트가 다른 세션에 일을 보내고 끝나기를 기다릴 수 있다 |
| 글 속의 파일 경로 링크 | Cmd+클릭이 URL 말고도 파일 경로(`src/main.rs:12:5`, `index.ts(12,5)`, Python traceback, 공백·CJK가 든 경로는 그 파일이 있을 때만), 다음 행으로 접힌 URL과 경로, scheme 없는 도메인, `git@host:owner/repo.git`을 연다. `df.info()` 같은 코드는 링크로 보지 않는다. 경로에 줄·열이 있으면 편집기에 `path:line:column`으로 넘긴다(`external/kaku/kaku-gui/src/termwindow/link_corpus.rs`, 설정 `file_link_editor`) | `links.rs`는 scheme 다섯 가지(`https://`, `http://`, `file://`, `ftp://`, `mailto:`)만, 한 행 안에서 찾는다. `open.file`은 전체 경로와 `file:` 링크만 받는다 | 창(`links.rs`, `opener.rs`)과 설정. 세션의 폴더(OSC 7)를 알므로 상대 경로를 풀 수 있다. 접힌 행을 잇는 것은 화면의 접힘 표시가 필요하다(확인 필요). 중간. 컴파일러와 에이전트의 출력에서 편집기로 바로 간다 |
| 기다리는 세션으로 가기 | `Cmd+J`: 주의 점이 켜진 다음 탭으로 | 사이드바에 배지와 `waiting`이 있지만 그리로 가는 키는 없다 | 창: `[keys]`에 이름 하나(`next-waiting` 같은 것). 작다 |
| ssh 너머로 그림 붙여넣기 | pane의 foreground 프로그램이 `ssh`이고 클립보드에 그림이 있으면, 붙여넣기가 그림을 `scp`로 원격의 `/tmp`에 올리고 그 경로를 붙인다. `ssh`를 띄운 인자와 `~/.ssh/config`를 다시 쓰고, 암호를 물을 수 없어 키 로그인이나 `ControlMaster`가 있어야 한다. 실패하면 알리고 Ctrl+V를 보낸다. 첫 `ssh`만 안다(그 안에서 다시 `ssh`·`docker exec`하면 틀린 호스트에 올린다)(`external/kaku/kaku-gui/src/ssh_image_paste.rs`) | 없다. 클립보드는 글만 다룬다 | 창(클립보드에서 그림 읽기가 플랫폼마다)과 데몬(foreground 프로그램의 인자). 중간. 다른 기계의 에이전트에 그림을 주는 쓰임에만 값이 있다 |
| 클릭으로 프롬프트의 커서 옮기기 | Option+클릭이 지금 입력 줄 안에서 커서를 그 칸으로 옮긴다. 접힌 행은 넘고, 줄바꿈은 넘지 않으며, 스크롤백을 누르면 아무것도 하지 않는다(`external/kaku/kaku-gui/src/termwindow/mouseevent.rs`) | 없다 | 창: OSC 133으로 입력 줄의 범위를 알므로 방향키를 그만큼 보낸다. 작다 |
| 복사와 선택 | 여러 줄을 복사할 때 공통 들여쓰기를 뺀다(`copy_strip_leading_whitespace`, 기본 끔). 끌어 고르는 동안 휠을 굴리면 스크롤하며 선택이 따라 늘어난다(`selection_wheel_scroll_behavior`)(`external/kaku/kaku-gui/src/termwindow/clipboard.rs`, `mouseevent.rs`) | 확인 필요 | 창. 작다 |
| Dock의 배지와 바운스 | 안 읽은 벨이 있는 pane의 수를 Dock 아이콘에, 뒤에 있을 때 벨이 오면 아이콘을 튀긴다(`bell_dock_badge`, `bell_dock_bounce`, 기본 끔)(`external/kaku/kaku-gui/src/frontend.rs`) | 알림 배너와 사이드바의 배지 | 창(macOS). 작다 |
| zsh·fish 연동 | `external/kaku/assets/shell-integration/setup_zsh.sh`, `setup_fish.sh` | bash와 PowerShell만 | 이미 "나중"에 있는 일이다. 스크립트는 kitty·ghostty의 것이 더 작다([kitty-ghostty.md](kitty-ghostty.md)) |

## 설계와 부딪히는 것

- 재부팅 뒤 되살리기: 창·탭·pane의 배치와 폴더를 닫을 때 저장하고 다시 열 때 되살린다(`restore_previous_session`, `external/kaku/kaku-gui/src/session_restore.rs`). design.md의 "재부팅은 끝이다"와 다르다. 세션의 이름과 폴더만 되살리는 것은 가능하다.
- 다른 기기에서 쓰기: `kaku remote`가 릴레이 서버를 거쳐 브라우저에 탭을 보인다. 여섯 자리 코드로 페어링하고 브라우저와 터미널 사이를 암호화한다(`external/kaku/crates/kaku-remote`, `kaku-relay`). design.md는 "다른 기계에서 붙기는 필수가 아니다 \[확정\]"이고, 필요해지면 passthrough attach를 더하기로 했다. 릴레이를 운영해야 한다.
- 키에 프로그램 묶기: lazygit·yazi를 지금 pane의 폴더에서 띄우는 키가 있고, 다른 프로그램이 돌고 있으면 새 탭에 띄운다. 특정 도구에 묶인 것은 맞지 않지만, `[keys]`로 "지금 세션의 폴더에서 `run PROGRAM`"을 거는 것은 `run`의 연장이다. 설정의 모양을 정해야 한다.

## 맞지 않는 것

- AI 어시스턴트(실패한 명령의 수정 제안, `# 설명`으로 명령 만들기, 채팅 패널): 에이전트는 세션 안에서 돈다.
- pane, 탭, Lua 설정, AppleScript: pane과 탭은 두지 않기로 확정했다.
- 전역 핫키로 내려오는 창: 창을 놓는 것은 창 관리자의 일이다.
- 셸 플러그인 묶음(z, autosuggestions, syntax highlighting, Smart Tab): 터미널이 사용자의 셸 설정을 바꾸지 않는다.
- 닫은 탭 다시 열기: 세션이 데몬에 남으므로 필요 없다.

## 참고할 코드

- `external/kaku/crates/wezterm-escape-parser/src/osc.rs`: OSC 7501의 해석과 한계(키는 소문자, 길이 제한, `title`은 base64).
- `external/kaku/kaku/src/cli/wait.rs`: `--next`의 판정(`Waiter`)과 테스트.
- `external/kaku/kaku-gui/src/termwindow/link_corpus.rs`: 링크로 볼 것과 보지 않을 것의 사례.
- `external/kaku/kaku-gui/src/ssh_image_paste.rs`: `ssh` 인자를 다시 쓰는 법과 실패의 갈래.
- `external/kaku/docs/agent-skill.md`: 에이전트에게 CLI를 가르치는 글의 예.
