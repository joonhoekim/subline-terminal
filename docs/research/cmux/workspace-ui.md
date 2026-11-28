# cmux: workspace와 UI

cmux에서 터미널을 둘러싼 데이터 모델(창, workspace, pane, surface)과 그 위의 UI(사이드바 행, 상태 글리프, 안 읽음, 자동 정렬, focus history, 닫은 것 다시 열기, command palette, 단축키, 설정)를 다룬다. 확인한 커밋: `dd9d6548`. [../cmux.md](../cmux.md)의 자세한 짝이다. 그 문서에 있는 compact 상태의 우선순위 표, 알림 레코드와 패널 단축키(Cmd+Shift+U, Ctrl+Cmd+U), `reorderOnNotification`, groups가 설계와 부딪힌다는 점, custom sidebar를 다루지 않는다는 점은 여기서 되풀이하지 않고, 그것들이 어떻게 동작하는지를 적는다. 앱은 GPL이므로 방식만 참고한다.

## 1. 창 → workspace → pane → surface

창마다 `TabManager` 하나가 `WorkspacesModel`(workspace 목록, groups, 고른 id)을 가진다. `Workspace`마다 `PaneTreeModel`(panel 등록부)이 있고, split 트리는 `BonsplitController`(vendored `external/cmux/vendor/bonsplit`)에 있다. bonsplit에서 "tab"은 surface(`TabID`)이고, cmux는 그 뒤의 것을 **panel**(터미널, 브라우저, markdown 등)이라 부른다. 정리하면: 창 → workspace(사이드바의 한 행) → pane(split의 leaf) → surface/tab(bonsplit) ↔ panel(cmux 객체, PTY를 가진다).

- `external/cmux/Packages/macOS/CmuxWorkspaces/Sources/CmuxWorkspaces/Model/WorkspacesModel.swift` 23~120행: `tabs: [Tab]`(사이드바 순서는 배열 순서), `tabsById`, `workspaceGroups: [WorkspaceGroup]`(group 순서 = 섹션 순서), `selectedTabId`. group 소속은 group이 아니라 **workspace에** 둔다(`tab.groupId`). observation은 `@Observable` 대신 손으로 쓴 것(`WorkspacesModelObservation`)이다. 매크로의 generic key path가 읽을 때마다 비싸서다(#15439, 15~21행 주석).
- `external/cmux/Packages/macOS/CmuxPanes/Sources/CmuxPanes/Model/PaneTreeModel.swift` 17~60행: `panels: [UUID: Panel]`, `surfaceIdToPanelId: [TabID: UUID]`와 역색인. panel은 surface 하나 아래에만 붙는다("focus와 입력이 두 tab을 살아 있는 PTY 하나로 풀지 않도록", 38~41행). bonsplit 자체의 상태는 observe하지 않으므로 순서만 바뀔 때 `paneLayoutVersion`을 올린다.
- `external/cmux/Packages/macOS/CmuxWorkspaces/Sources/CmuxWorkspaces/SurfaceList/WorkspaceSurfaceListModel.swift` 1~30행: split 트리에서 `orderedPanelIds`(공간 순서, 왼쪽→오른쪽, 위→아래), `focusedPanelId`, `representativePanelIdForWorkspaceManualUnread()`를 끌어낸다.
- 저장하는 배치는 단순한 재귀 enum이다: `external/cmux/Packages/macOS/CmuxPanes/Sources/CmuxPanes/Values/SessionWorkspaceLayoutSnapshot.swift`(`pane{panelIds, selectedPanelId}` | `split{orientation, dividerPosition, first, second}`).
- pane 돌기는 안정된 시각 순서 하나를 쓴다(`Model/PaneCycleNavigator.swift`).
- 확인 필요: 이 clone에서 `external/cmux/vendor/bonsplit`이 비어 있어(submodule을 받지 않음) 트리 코드 자체는 읽지 못했다.

주석에 따르면 이 패키지들 대부분은 예전의 `TabManager`/`Workspace` god object에서 "하나씩 그대로 옮긴" 것이고, observer 타이밍이 예전 `@Published` 타이밍과 같아야 한다는 말이 거듭 나온다. 모델의 모양은 설계보다 리팩터링의 이력에서 왔다.

## 2. workspace groups

데이터: `external/cmux/Packages/macOS/CmuxWorkspaces/Sources/CmuxWorkspaces/Values/WorkspaceGroup.swift` 15~108행. `id`, `name`, `isCollapsed`, `isPinned`, `anchor: WorkspaceGroupAnchor`(`.workspace(id)` 또는 `.empty(placeholder)`), `customColor`, `iconSymbol`, `externalID`(idempotency key), `anchorWorkspaceProvenance`(`generated`/`user`/`unknown`).

불변식(`Model/WorkspacesModel+GroupInvariants.swift`):

- 멤버는 `tabs[]` 안에서 **이어진 한 덩어리**다. `normalizeWorkspaceGroupRunsPreservingOrder`(27행부터)는 원하는 순서를 따라가며 각 group을 첫 멤버 자리에 한 덩어리로 내놓아 `tabs`를 다시 만든다. 복원이나 가져오기가 `groupId`를 바로 넣은 뒤의 anchor도 고친다.
- anchor가 먼저, 다음에 pinned 멤버, 다음에 unpinned(`anchorFirst`, `WorkspacesModel+Ordering.swift` 300~310행).
- 빈 group에 처음 넣은 workspace가 살아 있는 anchor가 되고 provenance는 `.user`다(`assignGroup`, 9~23행).

최상위 행의 순서(`Model/WorkspacesModel+Ordering.swift`):

- `sidebarTopLevelWorkspaceIds`(40행): `tabs`를 따라가며 group에 든 tab은 그 group의 anchor id를 한 번 내놓고, group 없는 tab은 자기를 내놓는다.
- 빈 pinned group은 머리 행을 유지한다. `sidebarTopLevelWorkspaceIdsIncludingEmptyGroups`(90~170행)가 그것을 pin 층 안의 저장된 자리에 되돌린다.
- pin 층: `clampedReorderIndex`(312행)가 놓는 자리를 옮기는 것의 층 안으로 제한한다. group 멤버는 그 group 안, anchor 뒤, 자기 pinned/unpinned 하위 층 안으로 제한한다(`clampedGroupedMemberReorderIndex`, 335행). group anchor는 자기 pin이 아니라 group의 pin을 따른다(#13417).

접힌 group의 머리 행은 멤버의 상태를 모아 보인다(4절).

있지만 연결하지 않은 것: iMessage 모드의 group 설정(`sortInsideGroups`, `floatGroups`)은 저장만 한다. `external/cmux/Sources/WorkspacePromptSubmit.swift` 17~63행은 "정렬 경로는 지금 build에서 그대로 통과시킨다"고 적는다.

## 3. 사이드바 행에 보이는 것

흐름: workspace 상태 → `SidebarWorkspaceSnapshotBuilder.Snapshot`(바뀌지 않는 Equatable 값, `external/cmux/Sources/SidebarWorkspaceSnapshotBuilder.swift` 47~130행) → `SidebarWorkspaceRowSnapshot`(`external/cmux/Sources/SidebarWorkspaceRowSnapshot.swift` 10~39행. 행에만 있는 상태를 더한다: 활성, 여럿 고름, hover, 드래그 표시, 단축키 숫자, 안 읽은 수, 마지막 알림 글) → `TabItemView`(`external/cmux/Sources/ContentView.swift` 16179행, `==`가 snapshot만 비교하는 `Equatable` view). 행 snapshot의 doc 주석이 규칙을 적는다: "observable 모델의 참조는 lazy list의 경계를 넘지 않는다". 다시 그리기가 끝없이 도는 문제(#2586, 여러 곳에서 인용)에서 왔다. 기본 사이드바는 이제 `NSTableView`다(`external/cmux/Sources/Sidebar/AppKitList/SidebarWorkspaceTableController.swift`, 3094행). `heightOfRow` 안에서 재지 않는 행 높이 캐시(`SidebarWorkspaceTableRowHeightCache.swift`)와, 지금의 layout 콜백이 돌아온 뒤로 테이블 변경을 미루는 스케줄러(`SidebarWorkspaceTableMutationScheduler.swift`)를 둔다.

행의 배치, 위에서 아래로(`external/cmux/Sources/ContentView.swift` 16507~16900행):

1. 제목 줄: [앞 칸: 안 읽은 수 배지 또는 spinner] [pin] [음소거한 bell-slash] [미디어 audio/mic/camera] [손으로 둔 todo 상태] [compact 글리프] [cloud/기기 배지] **제목**(12.5pt, 길이 제한, 한 줄. `wrapWorkspaceTitles`이고 compact가 아니면 N줄) [뒤 칸: 배지/spinner/닫기 버튼]. 배지와 spinner를 앞에 둘지 뒤에 둘지는 설정이다(`notificationBadgePosition`, `loadingSpinnerPosition`).
2. 사용자가 쓴 설명(markdown, 색은 선택).
3. 부제: **마지막 알림 글**. markdown으로 렌더링한 뒤 평문으로 바꾸고 `notificationMessageLineLimit`의 줄 수로 자른다. 알림이 없고 iMessage 모드가 켜져 있으면 마지막 대화 메시지(프롬프트나 assistant의 마지막 답, 240자)가 그 자리에 온다(16525~16540행). compact 모드에서는 글리프의 tooltip으로 들어간다.
4. 원격 workspace 부분(연결 상태, Reconnect).
5. 메타데이터 행: 우선순위로 정렬한 `set-status` 항목, 메타데이터 markdown 블록, 마지막 로그 한 줄.
6. 진행률 막대(capsule, 라벨은 선택).
7. 브랜치와 폴더: 세 가지 배치(panel마다 세로 줄, 쌓기, 한 줄). 폴더 글은 긴 것부터 짧은 것까지 "후보"를 만들고 view가 들어가는 것을 고른다(`SidebarDirectoryText`, `VerticalBranchDirectoryLine.directoryCandidates`).
8. PR 행(상태 아이콘, `label #N`, 상태 낱말. 오래된 것은 흐리게, 누를 수 있게 하는 것은 선택).
9. 포트(`:3000` 꼴, 밑줄 친 버튼).
10. 체크리스트(beta todo).

보조 줄마다 켜고 끄는 설정이 있고 `hideAllDetails`가 모두 숨긴다(`external/cmux/Sources/SidebarTabItemSettingsSnapshot.swift` 7~120행, `external/cmux/Packages/macOS/CmuxSidebar/Sources/CmuxSidebar/Detail/SidebarWorkspaceAuxiliaryDetailVisibility.swift`). spinner만 예외로 "살아 있는 상태 신호라서 hideAllDetails가 켜져도 보인다"(`external/cmux/docs/configuration.md` 186~204행). spinner는 Core Animation transform이라 프레임마다 CPU를 쓰지 않고 창이 가려지면 멈춘다.

뒤의 상태 저장소(`external/cmux/Packages/macOS/CmuxSidebar/Sources/CmuxSidebar/WorkspaceModel/WorkspaceSidebarMetadataModel.swift`):

- `statusEntries: [key: SidebarStatusEntry]`: 키마다 마지막 값이 이긴다. 항목은 value, icon, color, url, priority, format, timestamp, helpText, `workState`(`Status/SidebarStatusEntry.swift`).
- `metadataBlocks`, `logEntries`(개수 제한), `progress`.
- `gitBranch`와 `panelGitBranches[panelId]`, `panelPrompts[panelId]`.
- `pullRequest`, `manualPullRequest`(CLI가 붙인 것. 브랜치를 새로 읽어도 지워지지 않는다).

## 4. compact 상태 글리프를 정하는 법

우선순위 표는 [../cmux.md](../cmux.md)에 있다. 여기는 그 둘레의 규칙이다(`external/cmux/Sources/Sidebar/SidebarCompactStatusGlyph+Resolve.swift` 40~90행, `external/cmux/Sources/Sidebar/SidebarCompactStatusGlyph.swift`).

- 입력(`Input`, Resolve.swift 10~32행): 에이전트가 가진 상태 항목(`claude_code`, `codex` 같은 허용 목록의 키), panel마다의 lifecycle 상태(`running`, `needsInput`, `idle`, `backgroundWorkPending`, `unknown`), `hasActiveAgent`, PR(`isStale` 포함), 브랜치, 폴더, profile.
- error는 아이콘에서 읽는다. 에이전트 항목의 아이콘에 `exclamationmark.triangle`이 들어 있으면 error로 센다(`reportsError`, 92행 부근). hook은 자기가 넣는 아이콘으로 error를 알린다.
- waiting은 모두가 그래야 한다. 상태 항목은 workspace마다, lifecycle 상태는 panel마다 키가 있다. Claude pane이 둘이어도 `claude_code` 항목은 하나다. 그래서 모래시계는 모든 에이전트 항목이 `.waiting`이고 running인 lifecycle의 수가 waiting 보고의 수 이하일 때만 보인다. 주석이 적은 대가: 키 하나 아래의 두 pane이 둘 다 기다리면 running으로 보인다(44~56행).
- 오래된 PR은 글리프에 색을 주지 않는다. tooltip에는 나온다.
- 안 읽음은 resolver가 아니라 행이 붙인다. `applyingUnread`(Glyph.swift 204행)는 `.pullRequest/.idle/.branch/.terminal/.pending`을 `.unseen`으로 바꾼다. 더 센 상태는 종류를 유지하고 tooltip 맨 위에 알림 글을 얻는다. "Starting"은 "아무것도 요구하지 않으므로" 안 읽음보다 아래다.
- group 머리 행의 모으기(`rollUp` 245행, `groupHeader` 266행): 주의를 끄는 상태만 `groupRank`가 있다(error 0 … unseen 5). pending, PR, idle, 브랜치, terminal은 머리 행에 나오지 않는다. 펼친 group은 anchor만 모은다(멤버는 자기 행이 있다). 접힌 group은 모든 멤버를 모은다. 정렬은 stable이라 같은 순위 안에서는 사이드바 순서를 유지하고, tooltip은 "멤버: 그 tooltip의 첫 줄"을 센 것부터 나열한다.
- tooltip은 사실마다 한 줄이다(에이전트 상태, profile, PR, 브랜치, 폴더). 상태 항목이 아직 없으면 lifecycle 상태를 적어 VoiceOver가 빈 라벨을 읽지 않게 한다.
- 나누기(Resolve.swift 150행 부근): compact가 켜지면 에이전트 키의 항목은 메타데이터 행에서 빠지고 나머지는 남는다. Glyph.swift 1~21행의 doc 주석이 적은 기준: compact 모드는 "cmux가 대신 만든 줄"만 접는다. 사용자가 요청한 줄(설명, 자기 `set-status` 키, 로그, 진행률, 포트)은 남는다.
- 점과 기호: 무언가를 요구하는 세 상태(입력 필요, 안 읽음, 돌아감)만 점이고 0.6배로 그린다. 끝난 상태는 무엇인지 말하는 기호를 쓴다. 돌아감과 하위 에이전트는 깜박이고 waiting은 깜박이지 않는다("깜박이는 모래시계는 다른 뜻을 주장하게 된다").

## 5. 안 읽음과 주의

저장소의 모양(`external/cmux/Sources/TerminalNotificationStore.swift`, 3099행):

- `notifications`는 **최신 것이 앞**이다. **(workspace, surface)마다 레코드 하나**다: 같은 surface의 새 알림은 앞의 것을 지운다. 둘 다 `correlationKey`가 있으면 같은 키만 바꾼다(`recordNotification`, 1643~1656행). 그래서 로그가 아니라 "출처마다의 마지막 말"이다. 긴 기록은 따로 `notificationFeedHistory`가 둔다.
- `unreadCount(forTabId:)`(1049행) = 그 workspace의 안 읽은 레코드 수 + workspace 수준 표시가 하나라도 있으면 **1**. 표시는 네 가지다: `manualUnreadWorkspaceIds`, surface마다의 손으로 둔 안 읽음, `panelDerivedUnreadWorkspaceIds`, `restoredUnreadWorkspaceIds`(세션 복원 뒤에도 남은 안 읽음). 주석은 그래서 workspace별 합이 전체 안 읽은 수보다 클 수 있다고 적는다.
- focus는 pane마다 읽음으로 한다: `markRead(forTabId:surfaceId:)`(1949행). surface가 없는 알림은 workspace의 것이고 그 workspace를 고르면 읽음이 된다(`external/cmux/docs/notifications.md` 119행).
- focus된 곳의 읽음 표시(`focusedReadIndicatorByTabId`, 1121행, 2075~2091행): 보고 있는 surface에 온 알림은 읽음 처리 뒤에도 남는 표시를 둔다. 명시적으로 지우거나 focus가 바뀌어야 사라진다. 안 읽은 것이 없어도 "이 pane이 방금 말했다"를 보이려는 것으로 보인다. focus된 곳에 온 알림을 읽음으로 저장하는지는 정책의 `markUnread` effect에 달려 있어 확인 필요(1592행 부근 `isRead: !effects.markUnread`).

가장 최근의 안 읽음으로 가기(`external/cmux/Packages/macOS/CmuxNotifications/Sources/CmuxNotifications/NotificationNavigationCoordinator.swift` 117~180행):

1. `orderedNotifications`(최신 것이 앞)를 따라가며, 자기 클릭 동작이 없고 제외되지 않은 첫 안 읽음을 연다(`NotificationNavSnapshot.swift` 83행).
2. 없으면 가장 최근의 window-dock 안 읽음.
3. 없으면 표시만 있는 첫 workspace를 창 순서, 다음에 사이드바 순서로.

가장 오래된 안 읽음으로 돌리고 다음으로 가기(Ctrl+Cmd+U, `TerminalNotificationStore.swift` 2031~2062행): focus된 surface의 마지막 알림을 빼서 `isRead = false`로 하고 **마지막 안 읽은 레코드 바로 뒤에** 다시 넣는다. 그러면 가장 오래된 안 읽음이 되어 "최근으로 가기"가 그것을 마지막에 만난다. 그다음 그 id를 빼고 간다. 알림이 없으면 workspace에 손으로 안 읽음을 둔다. 따로 상태를 두지 않고 목록의 자리로 만든 round-robin이다.

안 읽음 뒤집기(Option+Cmd+U, `FocusedNotificationMarker.swift` 57~115행)는 작은 상태 기계다:

1. workspace에 보이는 표시가 하나라도 있으면 workspace 전체를 읽음으로 한다.
2. 아니면 focus된 panel이 안 읽음(손으로, 복원된 것, 알림)이면 그 panel을 읽음으로 한다.
3. 아니면 그 panel을 안 읽음으로 한다.

알림 패널 UI(`external/cmux/Sources/Update/NotificationsPopoverView.swift`, `external/cmux/Sources/Update/NotificationPopoverRow.swift`): titlebar에 붙은 NSPopover다. 머리에 개수 capsule, 단축키 칩이 붙은 "Jump to Latest", "Clear All". 행은 56pt로 workspace 제목, 알림 제목, 시각, 본문. hover하면 지우기(×) 버튼, 읽음 뒤집기 동작이 있다. popover가 떠 있는 동안 Cmd+1…8이 행을 열고 **9는 늘 마지막 행**이다. workspace와 같은 번호 매기기다(`CmuxNotifications/NotificationListShortcutDigit.swift`). 숫자는 살아 있는 저장소가 아니라 popover가 마지막으로 *그린* id에 대해 푼다. 그래서 라벨을 붙이지 않은 행을 여는 일이 없다(`NotificationsPopoverView.swift` 12~38행). 크기 조절 손잡이는 마우스를 뗄 때만 UserDefaults에 쓴다. 사이드바에서 고를 수 있는 전체 페이지도 있다(`external/cmux/Sources/NotificationsPage.swift`, `SidebarSelection.notifications`).

## 6. 자동 정렬

세 가지가 있다.

1. `WorkspaceAutoReorderMode`(`external/cmux/Packages/macOS/CmuxSettings/Sources/CmuxSettings/Values/WorkspaceAutoReorderMode.swift`): `off` / `notifications`(예전의 `true`) / `agentActivity`.
2. gate(`external/cmux/Packages/macOS/CmuxWorkspaces/Sources/CmuxWorkspaces/Reorder/WorkspaceActivityReorderGate.swift`). 순수한 값 타입이고 시계와 맥락은 부르는 쪽이 준다.
   - pinned, 고른 것, 이미 자기 층의 첫 행은 옮기지 않고, 그것들의 미뤄 둔 요청도 버린다. "행을 더 새로운 활동이나 손으로 끈 것 위로 다시 올리는 두 번째, 뒤늦은 이동"을 막는다(13~17행).
   - 포인터가 사이드바 위에 있거나 드래그 중이면 이동을 **미루고 버리지 않는다**. 커서 아래에서 행이 뛰지 않게 한다.
   - workspace마다 cooldown 10초(70행). cooldown 안의 에이전트 이벤트는 미룬다. cooldown 안의 알림은 이미 행을 옮긴 활동을 다시 말하는 것이라 버린다(120~125행).
   - `drain`은 미룬 이동을 **오래된 것부터** 푼다. 차례로 맨 위로 옮기면 가장 새것이 위에 남는다(152행).
3. iMessage 모드(`app.iMessageMode`, `external/cmux/Sources/WorkspacePromptSubmit.swift` 229~273행, `external/cmux/Sources/TerminalController.swift` 6832행): 에이전트 hook의 `UserPromptSubmit`(늘), 또는 assistant의 마지막 메시지가 있는 `Stop`에서 그 메시지를 행의 부제로 적고 `moveTabToTop`한다. 사이드바가 채팅 목록처럼 움직인다.

## 7. focus history, 마지막 것으로, 마지막 프롬프트로

focus history(`external/cmux/Packages/macOS/CmuxWorkspaces/Sources/CmuxWorkspaces/Navigation/FocusHistoryModel.swift`), 창마다:

- `(workspaceId, panelId?)` 항목의 back/forward 스택, 50개까지(53행). 브라우저처럼 뒤로 간 뒤 새 항목이 오면 앞쪽 가지를 자른다. 명시적인 `preservingForwardBranch` 넣기도 있다.
- 범위 설정: `panesAndTabs` 또는 `workspacesOnly`. `workspacesOnly`에서는 지금 workspace 안의 focus 변경이 새 항목을 쌓지 않고 지금 항목을 **고쳐 쓴다**(101~113행).
- 스택과 따로 "마지막" 칸 셋: `lastLeftFocusEntry`, `lastLeftSurfaceEntry`, `lastLeftWorkspaceEntry`. `navigateToLastFocused`(647행)는 그 칸으로 가고 그 이동을 기록한다. 그래서 **다시 누르면 가장 최근의 두 자리 사이를 오간다**(Alt-Tab). 뒤로 걷지 않는다. "마지막 surface"와 "마지막 workspace" 변형이 따로 있다(673, 688행).
- 프로그램이 이동할 때는 기록을 끌 수 있다(`withFocusHistoryRecordingSuppressed`). 뒤로 가기가 자기를 기록하지 않게 한다.
- History 메뉴는 최근 순으로 보인다(`recentlyFocusedFocusHistoryMenuItems`, 440행).
- Go to Workspace 전환기의 순서는 `WorkspaceSwitcherOrder` `sidebar` | `recent`다. `recent`에서는 **고른 workspace가 맨 뒤**라 맨 위 행이 앞의 workspace다(`external/cmux/Packages/macOS/CmuxCommandPalette/Sources/CmuxCommandPalette/Orchestration/CommandPaletteWorkspaceOrdering.swift`). `sidebar`에서는 고른 것이 맨 앞이다.

마지막 프롬프트로 가기(Cmd+Shift+B, `external/cmux/Sources/AppDelegate+JumpToLastPrompt.swift`): workspace마다 `panelPrompts[panelId] = {메시지 미리보기, submittedAt}`를 두고, 에이전트 hook `UserPromptSubmit`이 찍는다(`Workspace.recordSubmittedMessage`, `external/cmux/Sources/Workspace.swift` 7120행). 동작은 모든 창의 살아 있는 panel을 모아 `submittedAt`으로 정렬하고(같으면 workspace id, 다음에 panel id로. 결과가 늘 같다), focus를 받는 첫 것에 focus를 준다. 창이 떨어져 있으면 다음 것을 시도한다. 없으면 beep. panel을 닫으면 그 항목을 지우고, panel을 옮기면 함께 옮긴다. **셸의 표시가 아니라 에이전트 hook에 기댄다.**

## 8. 닫은 것 기록(다시 열기)

`external/cmux/Sources/ClosedItemHistory.swift`, `external/cmux/Sources/AppDelegate+ClosedItemHistory.swift`, `external/cmux/Sources/ClosedItemHistoryCapacityPolicy.swift`:

- 프로세스 전체에 저장소 하나, 레코드는 `ClosedItemHistoryRecord {id, closedAt, entry}`. entry는 `.panel`(workspace, pane, tab 자리, panel snapshot, pane이 없어졌을 때의 대신 쓸 split 자리, 배치), `.workspace`(창, 자리, workspace 전체 snapshot), `.window`.
- 터미널의 panel snapshot(`external/cmux/Sources/SessionPersistence.swift` 1550행)은 cwd, 글꼴 크기, **스크롤백 글**, 에이전트 resume 정보, tmux 시작 명령, 입력 상자의 초안, `wasAgentRunning`을 가진다. 다시 열면 그 cwd에서 새 셸을 띄우고 예전 스크롤백을 보이며 에이전트를 resume할 수 있다. 프로세스는 돌아오지 않는다.
- 용량: 모두 500개, workspace 레코드 100개를 따로 지킨다. 지우는 순서는 `closedAt`(155~160행). 저장소는 `~/Library/Application Support/cmux/closed-item-history-<bundle>.json`에 남기고 main actor 밖에서 읽는다. 읽는 동안의 변경은 줄에 두었다가 읽은 뒤 합친다.
- 다시 열기는 최신 것부터 따라가며 복원에 실패하는 레코드를 건너뛴다(`restoreFirstRestorable`, 실패한 id 제외). 예전의 브라우저 전용 스택은 `closedAt`으로 섞는다.
- 기본 키: `reopenClosedBrowserPanel` = Cmd+Shift+T, `reopenClosedWorkspace`는 기본 키가 없다(`external/cmux/Packages/macOS/CmuxSettings/Sources/CmuxSettings/Values/ShortcutAction+Defaults.swift` 132~133행).

## 9. command palette

모드: VS Code 같은 overlay 하나다. `>`로 시작하는 query는 **명령** 목록이고, 그 밖은 **전환기**(모든 창의 workspace와 surface)다(`external/cmux/Sources/ContentView.swift` 1170, 5189, 10303행). "명령"으로 열면 query에 `>`를 넣어 둔다. `>`를 지우면 바로 전환기로 바뀌고, focus를 다시 줄 때 caret을 `>` 뒤에 두어 다음 키가 query 전체를 바꿔 모드를 바꾸지 않게 한다(`ContentView.swift` 500~516행). 같은 overlay를 쓰는 다른 요청: 에이전트 inbox, tab 이름 바꾸기, workspace 이름 바꾸기, 설명 고치기(`external/cmux/Packages/macOS/CmuxCommandPalette/Sources/CmuxCommandPalette/Request/CommandPaletteRequestKind.swift`).

찾는 대상: `CommandPaletteCommand {id, rank, title, subtitle, shortcutHint, kindLabel, keywords, dismissOnRun, action}`(`Values/CommandPaletteCommand.swift`). 찾는 글은 title + subtitle + keywords다. 전환기 항목은 `CommandPaletteSwitcherSearchMetadata`(폴더, 브랜치, 포트, 설명)에서 keywords를 얻는다. workspace는 값 전체를 색인하고, surface는 경로와 브랜치의 *조각*도 색인한다(`Search/CommandPaletteSwitcherSearchIndexer.swift`). 명령이 보일지는 boolean 키의 맥락 snapshot으로 정한다(`Context/CommandPaletteContextKeys.swift`: `workspace.hasSplits`, `workspace.canMarkRead` 등).

matcher는 FFI로 부르는 Rust nucleo다(`external/cmux/Native/CommandPaletteNucleoFFI/src/lib.rs`, `nucleo = "0.5"`):

- 색인은 byte blob 하나와 후보마다의 span(title, search_title = 낱말 구분자를 공백으로 바꾼 title, 찾는 줄, rank)으로 한 번 만든다. 후보마다 128비트 ASCII mask가 있어 **bitmask 사전 걸러내기**를 한다: query의 글자가 하나라도 없는 후보는 건너뛴다(307~316행, 718~748행).
- query는 공백을 정리해 token으로 나누고 각각 nucleo `Pattern`(fuzzy, 대소문자 무시, `Normalization::Smart`)으로 만든다.
- token마다의 점수(`weighted_score`, 498행): `max(search_line_score, title_score + 2000, exact_line_bonus, initialism_score)`. title에서 맞으면 숨은 keyword에서 맞을 때보다 2000을 더 받는다.
- token이 여럿이면 token마다의 점수를 **더하고**, 모든 token이 맞아야 한다(444~462행).
- 줄이 query와 똑같으면(`exact_search_text_line_score`, 529행): 그 줄이 title이거나 query가 3자 이하면 30 000 + 10·길이, 아니면 1800 + 10·길이. `ls`, `pr` 같은 짧은 별칭이 이기게 한다.
- title 글자 그대로의 층(558~620행): query 전체가 title과 같으면 (30 030 + 4000)·token 수, title의 앞부분이면 (30 030 + 2000)·token 수. token 수를 곱해 keyword가 모든 token에 맞는 숨은 행을 이긴다. 앞부분 맞음은 모두 같은 점수를 일부러 준다. "가장 짧은 title이 이긴다"가 나오지 않게 한다. 같으면 (rank, index)로 정해 전환기의 본래 순서를 유지한다.
- 머리글자(initialism, 623행): 2~8자의 영숫자 token을 낱말의 첫 글자들에 맞춘다(경계: 공백 - _ / \ . :). 점수는 14 000 + 420·길이(낱말을 모두 쓰면 +1200)에서 앞·사이·뒤에 건너뛴 낱말의 벌점과 2·title 길이를 뺀다.
- 순서: 점수 내림차순, rank 오름차순, index 오름차순(711행). 크기를 정한 binary heap이 위의 N개를 남긴다.
- query가 비면 점수는 boost뿐이라 기록 순서가 된다.

Swift 쪽(`external/cmux/Packages/macOS/CmuxCommandPalette/Sources/CmuxCommandPalette/`):

- `Search/CommandPaletteFuzzyMatcher.swift`(1087행)는 순수 Swift의 기준 matcher다: exact, prefix, contains, initialism, "이은 prefix", 그리고 4자 이상 token에 대한 **한 글자 오타 대체**. orchestrator는 nucleo를 먼저 돌리고 nucleo의 결과가 약해 보일 때만 Swift의 한 글자 오타 결과를 합친다(`Orchestration/CommandPaletteSearchOrchestrator.swift` 99~127행). 찾기는 취소할 수 있다(16개마다 확인).
- 기록 boost(`CommandPaletteSearchOrchestrator.swift` 342~356행): 명령 id마다 `recency = max(0, 320 − 20·지난 날수)`, `count = min(180, 12·쓴 횟수)`. query가 비면 전부, 아니면 3분의 1을 쓴다. 사용 기록은 UserDefaults `commandPalette.commandUsage.v1`에 둔다(`external/cmux/Sources/ContentView.swift` 1169행, 10907~10936행).

## 10. 단축키

- 동작은 190개쯤이다(`external/cmux/Packages/macOS/CmuxSettings/Sources/CmuxSettings/Values/ShortcutAction.swift`). 기본값은 `ShortcutAction+Defaults.swift`에 있다(예: `goToWorkspace` Cmd+P, `jumpToUnread` Cmd+Shift+U, `nextSidebarTab` Cmd+Ctrl+], `selectWorkspaceByNumber` Cmd+1. 숫자 9는 늘 마지막 workspace다: `external/cmux/Sources/App/TerminalDirectoryOpenSupport.swift` 924~936행).
- 바인딩 = `StoredShortcut {first: ShortcutStroke, second: ShortcutStroke?}`. 둘째 stroke가 있으면 tmux 같은 chord다. `unbound`는 물려받은 기본값을 막는 명시적인 "키 없음"이다(`Values/StoredShortcut.swift`). JSON에서 바인딩은 문자열 `"cmd+shift+p"`, chord면 stroke의 배열, unbound면 `null`이다.
- VS Code를 본뜬 `when` 절(`Values/ShortcutWhenClause.swift`): `!`, `&&`, `||`, 괄호, `== != =~ < <= > >= in [..]`. 의미도 VS Code와 같다(모르는 키만 쓰면 false, `key == false`는 정하지 않은 키에도 맞는다). focus 원자는 `sidebarFocus`, `browserFocus`, `markdownFocus`, `filePreviewTextEditorFocus`, `simulatorFocus`, `terminalFocus`(= 나머지가 모두 아님)다(`Values/ShortcutFocusAtom.swift`). 동작마다 `shortcuts.when: { "<actionId>": "<predicate>" }`로 정한다(`external/cmux/Sources/KeyboardShortcutSettingsFileStore.swift` 1073~1077행). 한 키가 focus에 따라 다른 일을 하게 한다. 예: Ctrl+1은 오른쪽 사이드바에 focus가 없으면 workspace를 고른다.
- 우선 라우팅: 몇 가지 동작은 맥락이 맞으면 일반 매칭 전에 키를 가져간다(오른쪽 사이드바의 모드 바꾸기, palette의 다음/앞). 충돌 검사는 그 쌍들을 허용한다(`Values/ShortcutAction+PriorityRouting.swift`).
- keymap 프리셋(`Values/ShortcutKeymapPreset.swift`): `cmux`, `iterm2`, `terminal`, `tmux`(Ctrl+B prefix chord: `c` 새 tab, `n`/`p` 다음/앞 workspace, `,` 이름 바꾸기, `w` workspace로 가기). 프리셋은 `shortcuts.bindings` override의 묶음일 뿐이고, `cmux`를 고르면 그것들을 지운다.
- 검사는 몇 동작에 대해 미디어 키를, 전역 보이기/숨기기에 대해 Cmd+.(시스템의 취소)를 거부한다(`Values/ShortcutAction+Validation.swift`).

## 11. 설정: 저장, 검사, 다시 읽기

- 저장소가 둘이다. UI 설정 대부분은 **UserDefaults**에 있다. `~/.config/cmux/cmux.json`(JSONC. 대신 `~/.config/cmux/settings.json`, App Support의 `settings.json`. schema는 `external/cmux/web/data/cmux.schema.json`)이 사용자가 고치는 파일이다(`external/cmux/Sources/KeyboardShortcutSettingsFileStore.swift` 9~40행).
- 파일이 UserDefaults를 관리한다(`applyManagedSettings`, 1214~1290행): cmux.json에 있는 키마다 UserDefaults에 "managed default"로 쓴다. **처음 덮어쓰기 전에 사용자의 이전 값을 백업한다**(`cmux.settingsFile.backups.v1`). 파일에서 키를 지우면 백업을 되돌린다. MDM이 강제한 키는 쓰지도 백업하지도 않는다. 다시 읽을 때 단축키, when 절, managed 묶음, 원본 경로가 실제로 바뀌었을 때만 `didChangeNotification`을 보낸다(195~205행). 잘못된 항목은 로그에 남기고 건너뛴다. 같은 편집의 올바른 형제 항목은 적용되고, 잘못된 managed default는 마지막으로 올바랐던 값을 유지한다(1943~1944행).
- 타입이 있는 키(`external/cmux/Packages/macOS/CmuxSettings/Sources/CmuxSettings/Keys/AnySettingKey.swift`): 키마다 `userDefaults(key, legacyKeys)`, `jsonConfig`, `secretFile`(0600의 전용 파일, cmux.json에는 두지 않는다) 중 하나다. 예전 키를 옮길 때 타입을 먼저 확인한다.
- `JSONConfigStore`(`Stores/JSONConfigStore.swift`): actor다. 읽을 때 JSONC를 받아 준다. **쓸 때는 원래 글에서 객체 경로의 자리만 고친다**. 주석, 순서, 형식이 남는다(`JSONCPathEditor.swift`). 경로를 감시하고, symlink면 가리키는 대상도 감시한다. 구독자마다 자기 타입의 값으로 중복을 거른다.
- 조건부 undo(`external/cmux/docs/config-transactions.md`): `setWithReceipt`가 {path, before, installed, target}을 돌려준다. `undo`는 옆 lock 파일 `<file>.cmux-write.lock`을 잡고 다시 읽은 뒤, **그 경로가 아직 넣은 값을 가질 때만** 되돌린다. 아니면 충돌이고 파일은 byte 하나 바뀌지 않는다. 검사는 *그 변경이 더한* 문제만 거부한다. 원래 있던 문제(더 새 build의 모르는 키)는 상관없는 쓰기를 막지 않는다. CLI 도우미는 revision digest가 붙은 `--preview`와 `--expect-revision`을 준다. 적어 둔 한계: ABA는 알아채지 못한다. 성공은 변경이 디스크에 닿았다는 뜻이지 앱이 적용했다는 뜻이 아니다.
- Ghostty 설정은 따로 감시하고 마지막 쓰기 300ms쯤 뒤에 다시 읽는다. atomic 저장, vim식 저장, 새 include를 다룬다. 자기가 일으킨 다시 읽기는 다시 일어나지 않는다. 오류 알림은 처음 세 오류를 보이고 그 줄에서 파일을 열며, 서로 다른 오류 묶음마다 한 번만 뜬다(`external/cmux/docs/configuration.md` 16~38행).

## 12. 사이드바 조작: 키보드, 드래그 앤 드롭, 여럿 고르기

- 키보드: "Focus Sidebar"가 테이블을 first responder로 만든다. 수식키 없는 Down/Up은 다음/앞 workspace를 고르고 그 workspace의 panel focus도 되돌리므로, 매번 테이블이 키보드를 다시 가져간다. Return, 키패드 Enter, Esc는 키보드를 고른 workspace의 panel에 돌려준다(`external/cmux/Sources/AppDelegate+SidebarKeyboardFocus.swift` 20~45행). 그것이 전부다. workspace 목록에 쳐서 거르기는 없다(`SidebarSearchField`는 Find와 Vault용이다).
- 드래그(`external/cmux/Packages/macOS/CmuxSidebar/Sources/CmuxSidebar/Drag/SidebarDragState.swift`): `draggedTabId`와 `dropIndicator`를 가진 `@Observable` 드래그 상태. 끄는 행과 표시 overlay만 그것을 읽으므로 드래그가 목록 본체를 무효로 하지 않는다(역시 #2586). 드래그마다 세션 token이 있어, 오래된 "지우기"가 같은 workspace의 더 새 드래그를 끝내지 못한다. 프로세스 전체의 등록부로 창 사이 드래그가 되고, 다른 창 행의 pin 상태는 드래그마다 한 번 푼다. 놓기는 `WorkspaceReorderCoordinator`(`external/cmux/Packages/macOS/CmuxWorkspaces/Sources/CmuxWorkspaces/Coordinators/WorkspaceReorderCoordinator.swift`, 948행)를 거치고, 놓은 자리에서 group 소속을 짐작하고 pin 층으로 제한한다. pane의 tab을 사이드바 행에 놓으면 그 workspace로 옮기고(`external/cmux/Sources/Sidebar/SidebarBonsplitTabWorkspaceDropView.swift`), workspace끼리 합칠 수 있다(`WorkspaceMergeDragRegistry.swift`).
- 여럿 고르기(`external/cmux/Packages/macOS/CmuxSidebar/Sources/CmuxSidebar/MultiSelection/SidebarMultiSelectionModel.swift`)가 "고른 것으로 group 만들기"와 한꺼번에 읽음/안 읽음을 쓴다. Cmd+Shift+G는 두 행 이상을 골랐을 때만 chord를 가져가 다른 곳에서 React Grab의 키를 빼앗지 않는다(`external/cmux/docs/workspace-groups.md`).
- 행 안에서 이름 바꾸기(`external/cmux/Sources/Sidebar/SidebarInlineRename*.swift`). `SidebarInlineRenameCommit.titleToCommit`은 초안이 기준과 다를 때만 확정한다. 이름 바꾸기를 열고 닫기만 해도 자동 제목이 사용자 제목으로 바뀌는 일이 없다.

## 13. Dock과 canvas

- Dock(`external/cmux/docs/dock.md`): 오른쪽 사이드바를 둘째 bonsplit 트리로 쓴다. 창마다, workspace마다 있고 터미널과 브라우저를 담는다. 만들기와 split 단축키는 focus가 있는 트리에 작용한다. `dock.json`은 첫 배치만 *정한다*. 그 뒤로는 저장한 snapshot이 이기고, 일부러 비운 Dock은 빈 채로 있다. Dock 명령은 비대화형 login 셸에서 돌고 끝나면 대화형 셸로 들어간다. CLI는 `--placement dock`을 쓰고 id는 `[dock:workspace|global]`로 보인다.
- canvas(`external/cmux/docs/canvas-layout-design.md`): workspace마다 고를 수 있는 자유 2D 배치. 순수 모델은 별도 패키지(`CmuxCanvas`, Foundation만)다. 터미널 view를 창의 "portal"에서 빼내 다른 곳에 붙이므로, 일부가 스크롤로 밖에 나가도 보이는 사각형으로 줄지 않고 전체 크기를 유지한다. 되돌리면 split 트리를 복원한다. pane 없는 설계와는 상관없다.

## 14. custom sidebar(설계에 걸리는 것만)

`external/cmux/docs/data-driven-sidebar-plan.md`, `external/cmux/docs/custom-sidebars.md`: 해석해서 그리는 사이드바(`.js` 반응형 scene graph, `.swift` 해석하는 SwiftUI 부분집합, `.json`)는 CLI가 쓰는 **같은 v2 소켓 dispatcher**(메서드 248개)에서 비춘 데이터 트리를 읽고, 같은 `CmuxEventBus` 이벤트(`seq`, `boot_id`, 분류, id)에 반응한다. 남길 점: **사이드바의 데이터는 별도 모델이 아니라 소켓 API의 query 결과**다. plan에 남은 미결: 믿을 수 없는 사이드바 파일의 권한 범위(허용 목록이냐 manifest냐). autofocus 입력 칸은 사용자가 그 사이드바를 눌렀을 때만 focus를 가져가므로, 데이터 갱신이 터미널의 키 입력을 빼앗지 못한다.

## 확인 필요로 남은 것

- bonsplit 내부(submodule이 없다).
- focus된 곳에 온 알림을 읽음으로 저장하는지(정책에 달려 있다).
- `activeCodingAgentCount`와 lifecycle 상태를 만드는 법(에이전트 PID와 hook. 따라가지 않았다).
- Claude Code가 프롬프트마다 터미널 표시를 내는지(아래 8번).

## subline-terminal에 쓸 것

각 항목에 근거를 단다. 크기는 대략이다. subline-terminal 코드의 행 번호는 조사할 때 본 것이다.

1. **다음/앞과 따로 "마지막 세션" 오가기.** cmux는 history 스택과 따로 `lastLeft*` 칸을 두고, 다시 누르면 오간다(7절, `FocusHistoryModel.swift` 641~700행). subline-terminal에는 목록 순서의 `next-session`/`previous-session`과 `next-waiting`이 있지만 가장 최근의 두 세션 사이를 오가는 것(Alt-Tab)은 없다(`crates/terminal/src/bindings.rs` 171~191행). 창의 core(`view/`)만: 지금 세션 앞에 보인 세션을 기억한다. 창마다 다른 세션을 보일 수 있으니 cmux처럼 창마다 칸을 둔다. 작다.
2. **palette 전환기: 최근 순에서 지금 세션을 맨 뒤로.** `CommandPaletteWorkspaceOrdering`(7절): query가 비면 Enter가 앞의 세션으로 간다. subline-terminal의 picker는 빈 query를 "돌고 있는 것이 끝난 것보다 앞, 만든 순"으로 정렬한다(`crates/terminal/src/picker.rs` 218~235행). 최근 순의 키에는 창이 세션을 보인 순서가 필요하고, 창 안의 일이라 프로토콜은 그대로다. 작다.
3. **`tui::fuzzy`(`crates/terminal/src/tui.rs` 73행)에 옮길 만한 순위 규칙.** 지금은 이웃함과 낱말 시작만 센다.
   - 보이는 title의 글자 그대로 prefix/exact가 숨은 칸에서 맞은 것을 이기고, token 수를 곱한다(9절, lib.rs 558~620행).
   - token이 여럿인 query에서 모든 token이 맞아야 하고 점수를 더한다(lib.rs 444~462행). subline-terminal은 query 전체를 글자 하나의 열로 다루므로 "web 3000"이 title과 cwd에 따로 맞을 수 없다.
   - 짧은 exact 별칭(3자 이하)이 이긴다.
   - ASCII bitmask 사전 걸러내기는 싸고 후보 수를 상관없게 만든다.
   - 기록 boost `max(0, 320−20·날수) + min(180, 12·횟수)`, 칠 때는 3분의 1(9절). 명령에는 작은 사용 기록 파일이 필요하고, 세션에는 데몬에 이미 시각이 있다(확인 필요).

   `nucleo` crate(MPL-2.0, Rust crate. 넣기 전에 라이선스가 맞는지 확인한다)를 쓰면 Smart Unicode 정규화를 얻는다. token, 층, 머리글자 로직은 직접 써도 될 만큼 작다. 작거나 중간.
4. **목록 순서 바꾸기가 설정이 된다면 미룬 정렬.** design.md는 목록 순서를 정해 둔다(돌고 있는 것 먼저, 만든 순). "활동하면 맨 위로"를 더한다면 `WorkspaceActivityReorderGate`의 규칙을 통째로 쓴다(6절): 보이는 세션은 옮기지 않는다, 포인터가 사이드바 위에 있거나 드래그 중이면 미루고 버리지 않는다, 세션마다 cooldown 10초, cooldown 안의 알림은 버린다, 오래된 것부터 푼다. 순수 struct라 `view/`에서 단위 테스트하기 쉽다. 주의: "이미 맨 위 → 미룬 요청을 버린다" 규칙이 없으면 cooldown 뒤에 행이 더 새로운 활동 위로 다시 뛴다(13~17행 주석).
5. **목록 자리만으로 하는 round-robin "이건 나중에".** `markLatestNotificationAsOldestUnread`(5절)는 줄을 따로 두지 않고 항목을 마지막 안 읽음 뒤로 옮긴다. subline-terminal의 `next-waiting`(`picker.rs` 593~606행)은 waiting > done/error > 벨 > 안 본 출력으로 순위를 매기고 지금 세션에서부터 돈다. cmux에서 더할 것은 "지금 말고" 키다: 지금 세션을 마지막에 볼 것으로 표시해 다른 것을 처리할 때까지 `next-waiting`이 건너뛰게 한다. 데몬에서는 세션마다 시각 하나(`deferred_ms`)이고 출력이나 알림이 오면 지운다. 프로토콜과 창, 작다.
6. **출처마다 알림 하나, 바꿔 넣기.** cmux는 (workspace, surface)마다 마지막 레코드를 두고 바꾼다(5절, `TerminalNotificationStore.swift` 1643~1656행). [../cmux.md](../cmux.md)의 "마지막 알림을 `SessionInfo`에 둔다"는 안과 맞는다: 목록도, 상한도, 늘어남도 없다. 기록 로그는 cmux의 `notificationFeedHistory`처럼 나중에 따로 둘 수 있다.
7. **안 읽은 수는 알림 수 + "표시가 있으면" 1.** cmux는 손으로, 복원된, 끌어낸 안 읽음을 +1 하나로 접는다(5절, 1049행). subline-terminal이 손으로 "안 읽음 표시"를 더한다면 수가 아니라 있는 `unseen` 표시에 접으면 된다. 주의: cmux의 workspace별 합은 전체 수보다 커지고 주석도 그것을 인정한다. 수와 표시를 배지 하나에 섞지 않는다.
8. **에이전트 hook 없이 마지막 프롬프트로 가기.** cmux는 `UserPromptSubmit` hook이 필요하다(7절). subline-terminal은 이미 OSC 133을 읽는다(`previous-command`, `history`). 데몬이 OSC 133 C에서 세션마다 `last_command_ms`를 찍고, `last-prompt` 동작이 가장 새 시각의 세션으로 가면 된다. cmux보다 "특정 에이전트에 의존하지 않는다"에 맞는다. 다만 셸 명령과 에이전트 프롬프트는 다른 사건이다. Claude Code의 프롬프트는 OSC 133 명령이 아니다(Claude Code가 프롬프트마다 표시를 내는지는 확인 필요). 내지 않으면 있는 `hook claude` 경로로 찍는다. 작거나 중간.
9. **닫은 세션 다시 열기 = cwd에서 새 셸, 예전 스크롤백을 보이기.** cmux는 닫은 panel마다 cwd, 스크롤백 글, 에이전트 resume 정보를 남긴다. 상한은 모두 500개 / workspace 100개이고 파일은 main thread 밖에서 읽는다(8절). subline-terminal은 끝난 세션을 지울 때까지 목록에 둔다. 가장 가까운 꼴: 끝난 세션을 지울 때 데몬이 {이름, cwd, 프로그램, 마지막 N행}을 상한 있는 작은 파일에 남긴다. `reopen` 동작이 그 cwd에서 새 세션을 띄우고 예전 행을 머리에 보인다. [../cmux.md](../cmux.md)의 "끝남(재부팅)" 안과 이어진다. 중간. design.md "사는 자리"를 건드린다.
10. **compact 상태 줄은 행의 둘째 줄의 좋은 본보기다.** 남길 규칙(4절): (a) 사용자가 둔 상태는 보이고 자동 상태만 접는다, (b) 오래된 값은 글리프에 색을 주지 않는다, (c) 안 읽음은 "끝난" 상태만 이긴다, (d) "너를 부른다"는 점, 끝난 것은 기호. subline-terminal의 행에는 상태 점과 배지가 있다(`picker.rs`의 사이드바 행). (c)는 그대로 옮겨진다: 벨/안 본 출력이 waiting/error를 가리면 안 되고, idle은 이겨야 한다. 창만, 작다.
11. **`when` 절은 subline-terminal에 필요한 것보다 많다.** subline-terminal의 `bindings.rs`는 이미 `Place`(List, Settings, History, Find)로 키의 범위를 정한다(확인 필요). cmux는 창 하나에 focus 대상이 많아서(브라우저, markdown, simulator, 오른쪽 사이드바) VS Code식 식 언어가 필요했다. pane이 없으면 정해진 place로 충분하다. 주의: cmux는 그 위에 "우선 라우팅"이라는 둘째 장치가 또 필요했다(10절). 식 언어만으로 충돌이 풀리지 않았다.
12. **chord와 프리셋.** tmux 프리셋은 Ctrl+B prefix를 가진 override 바인딩의 묶음일 뿐이다(10절). subline-terminal이 chord를 더한다면 `{first, second?}`와 명시적인 `unbound` 표시가 가장 작은 모양이다. `[keys]`에는 기본값을 푸는 법이 이미 필요하다(빈 목록이 그 뜻인지 `config.rs`에서 확인 필요).
13. **설정: 저장소 하나, 그 자리에서 고치기.** cmux의 UserDefaults와 cmux.json 나누기는 백업, 되돌리기, MDM 예외, "managed default" 관리가 필요하다(11절). subline-terminal은 TOML 파일 하나를 설정 페이지가 그 자리에서 고친다. 남길 cmux의 두 가지: (a) 쓰기는 *새로 생긴* 검사 문제만 거부한다. 더 새 build의 모르는 키 하나가 모든 토글을 막지 않는다. (b) 다시 읽을 때 서로 다른 오류 묶음마다 한 번 알리고, 되풀이되는 동안은 조용하다(`external/cmux/docs/configuration.md` 34~38행). 주의: cmux는 CLI 도우미와 앱이 둘 다 파일을 쓰므로 옆 lock 파일과 원본 snapshot 확인이 필요했다. subline-terminal의 CLI가 설정을 쓰게 되면 쓰기 전에 원본을 확인한다.
14. **사이드바 그리기의 위생.** cmux는 살아 있는 모델의 참조로 다시 그리는 행 때문에 이슈를 많이 썼다(#2586, #5794, #6612, #9690). 해결은 행마다 같음을 비교하는 바뀌지 않는 snapshot과, layout 콜백 밖에서 한 번 재는 높이다(3절). subline-terminal의 core는 이미 `SessionInfo` 값으로 canvas에 그리므로 설계상 이것에 가깝다(확인 필요). 남길 점: 둘째 줄에 알림 글과 상태가 들어가면 shaping 전에 글 길이를 제한한다(cmux는 4096자와 N줄로 자른다, `external/cmux/Sources/ContentView.swift` 16533행).
15. **가져오지 않을 것:** workspace → pane → surface 중첩, Dock(둘째 split 트리), canvas는 pane 없음 \[확정\]과 부딪힌다. 숨은 anchor가 있는 group은 이어짐 고치기, anchor 올리기, provenance, 빈 pinned group의 placeholder identity가 필요하다(2절). 불변식이 많다. subline-terminal이 세션을 묶는다면 group을 끌어내면(`ls --json`의 `repo`로) 아무것도 저장하지 않으므로 그것들이 모두 필요 없다.
