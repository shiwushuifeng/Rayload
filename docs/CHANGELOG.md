# Changelog

All notable changes to the independent Rayload Android port are documented in
this file.

## v1.0.5 - 2026-12-19

正式版。合并 v1.0.4.1 以来的全部改动：局域网连接向导、Web 文件互传、AI 下载、首次下载悬浮球引导、IPC 增量事件与触控热区优化。本版 AI 服务商支持 Anthropic、Azure OpenAI、阿里云 DashScope 与 OpenAI，并修复 beta.7 反馈的界面与 Android 文件访问问题。

### Added

- Added the LAN connection wizard (`LanConnectWizard.vue`) with local readiness checks, LAN discovery / QR / manual address tabs, pre-pair fingerprint verification, a 90-second remote confirmation wait, retry and diagnostic states, and an optional test task on completion.
- Added Web File Transfer: an in-app `WebTransferView` workbench, browser-to-device chunked uploads (2 MiB chunks, pause/resume/retry), device-to-browser streaming downloads with `Range`, an 8-digit one-time pairing code, memory-only `HttpOnly` sessions, and shared server binding on port 6767 with the LAN API. The Web Transfer navigation entry can be toggled in navigation settings and is included in the onboarding preview.
- Added the AI download workflow: exact and description-based search, confirmation card, local detection, HTTPS JSON and GitHub Releases resource sources with Bearer auth, a preset Rayload GitHub source, Android Keystore + AES-GCM encrypted API keys, and 27-locale copy. AI providers now include Anthropic, Azure OpenAI, Alibaba Cloud (DashScope) and OpenAI; the old Claude option is renamed to Anthropic and legacy `claude` configurations keep their saved keys.
- Added the first-download floating orb guide and the split task IPC events `tasks:snapshot`, `tasks:delta` and `task:detail`.

### Changed

- Task snapshot and delta events replace full task-list payloads: idle task-list pushes shrink from about 682 KB to 147 B, and the 20-active-task case from about 696 KB to about 7 KB; BT detail events use a dedicated detail payload.
- Compact task action buttons now meet the 44 px minimum touch target.
- The onboarding Android permission welcome shows the AI download switch (off by default) and the "我要下载 Rayload" example.
- The onboarding navigation preview shows the Web Transfer entry with localized hints in all 27 locales.

### Fixed

- Fixed the AI settings checkbox being stretched to the 44 px row height; checkboxes now stay 20 px inside 44 px rows.
- Fixed the About panel staying blank when mounted while already visible by making the entrance animation watch immediate.
- Fixed the Android "open containing folder" action to open the containing directory in a file manager instead of trying to preview the directory as a file.
- Fixed Web Transfer "send file" and local import failing with `No such file or directory` for Android `content://` picker URIs by staging the picked stream into the app cache and cleaning the temporary file after use.
- Fixed the AI download prompt presets to describe the three-field `method param:type` format and stopped AI description generation from overwriting an entered title or moving focus.
- Fixed the AI search candidate download click handler so Vite parses the generated build, and fixed the Web transfer route compilation and task file-list borrow issues.
- Fixed the optional LAN client address extraction on Axum 0.8 and the Windows test binary resource import so the workspace test suite can start and run.

## v1.0.5-beta.7 - 2026-12-19

预发布。合并 beta.5 之后的全部改动：局域网连接向导、Web 文件互传、IPC 增量事件与首次下载悬浮球引导、AI 下载，以及触控热区与非用户可见修复。

### Added

- Added the LAN connection wizard (`LanConnectWizard.vue`) with local readiness checks, LAN discovery / QR / manual address tabs, pre-pair fingerprint verification, a 90-second remote confirmation wait, retry and diagnostic states, and an optional test task on completion.
- Added Web File Transfer: an in-app `WebTransferView` workbench, browser-to-device chunked uploads (2 MiB chunks, pause/resume/retry), device-to-browser streaming downloads with `Range`, an 8-digit one-time pairing code, memory-only `HttpOnly` sessions, and shared server binding on port 6767 with the LAN API.
- Added the AI download workflow: exact and description-based search, confirmation card, local detection, OpenAI-compatible and Claude Messages providers, HTTPS JSON and GitHub Releases resource sources with Bearer auth, a preset Rayload GitHub source, Android Keystore + AES-GCM encrypted API keys, and 27-locale copy.
- Added the first-download floating orb guide and the split task IPC events `tasks:snapshot`, `tasks:delta` and `task:detail`.

### Changed

- Task snapshot and delta events replace full task-list payloads: idle task-list pushes shrink from about 682 KB to 147 B, and the 20-active-task case from about 696 KB to about 7 KB; BT detail events use a dedicated detail payload.
- Compact task action buttons now meet the 44 px minimum touch target.
- The onboarding Android permission welcome shows the AI download switch (off by default) and the "我要下载 Rayload" example.

### Fixed

- Fixed the AI download prompt presets to describe the three-field `method param:type` format and stopped AI description generation from overwriting an entered title or moving focus.
- Fixed the AI search candidate download click handler so Vite parses the generated build, and fixed the Web transfer route compilation and task file-list borrow issues.
- Fixed the optional LAN client address extraction on Axum 0.8 and the Windows test binary resource import so the workspace test suite can start and run.

## v1.0.5-beta.5 - 2026-12-16

预发布。修复手势取消、Android 返回键、虚拟列表拖拽和跨弹窗并发交互中的边界问题，并统一继续任务的反馈。

### Added

- Added the `task.resume-result` locale key across all 27 locales to report resumed, skipped (awaiting selection) and failed task counts.

### Changed

- Remote task deletion from the task card now opens a confirmation dialog before the task is removed.
- Drag reordering in a virtualized task list freezes the visible window and resolves moves by stable GID against the full task order; drag is disabled while batch selection is active.

### Fixed

- An interrupted swipe (`touchcancel`) now cancels the gesture and suppresses the follow-up click instead of deleting a remote task or toggling pause/resume.
- Android Back now dismisses the topmost confirmation dialog or BT/media selection dialog first, keeps overlays above batch selection, and only then clears selection or handles navigation.
- Resume-all, batch resume, `Speedometer` and tray-menu resume now share `showResumeResult`, so a blocked-only or failed run no longer reports success, and engine query failures surface as errors instead of empty queues.
- The automatic BT/media selection host now stays queued while Add Task is open or leaving, and the LAN `lan:unpaired` listener is disposed when the view unmounts during registration.

## v1.0.5-beta.4 - 2026-12-10

预发布。聚焦前端冷启动与列表渲染性能优化，并将应用内 `Speedometer` 全功能对齐到 Android 应用外悬浮窗，修复边缘滑出与全屏透明层偶发脱节问题。

### Added

- Full `Speedometer` feature parity in the Android floating overlay: online/connection quality 4-bar assessment, online LAN peer stats, collapsible speed-limit presets (`∞`, `500K`, `1M`, `2M`, `5M`, `10M`) and schedule switch, shutdown-on-complete toggle, engine restart action, and active limit badges on the floating capsule.
- Independent `float-orb-show-connection-quality` and `float-orb-show-engine-actions` switches across Settings, `Speedometer`, Kotlin overlay prefs, and all 27 locales (now 10 unified panel toggles).
- Cold-start performance marks (`rayload:bootstrap-start`, `rayload:mounted`, `rayload:cold-start`) in `main-app.ts`.

### Changed

- **Frontend runtime & startup optimization**:
  - Switched `TaskStore.taskList`, `currentTaskItem`, `currentTaskFiles`, and `currentTaskPeers` to `shallowRef` + `markRaw`, cached reconstructed history tasks/indexes across 500ms pump ticks, added single-pass snapshot aggregation with `isSameTaskSnapshot` structural sharing, and exposed `O(1)` `checkedGidSet` / `resubmittingGidSet` lookups.
  - Optimized `AnimatedNumber` to update Vue state only when the formatted string changes and snap cleanly when hidden.
  - Lazy-loaded `sortablejs`, added `content-visibility: auto`, and enabled windowed virtual scrolling in `TaskList` when queues exceed 80 items.
  - Dynamically loaded desktop-only secondary windows (`AddWindow`, `FloatWindow`, `FloatPanel`) in `main-app.ts`, converted startup-hidden dialogs/panels in `MainLayout` to `defineAsyncComponent` with latched/platform gating, removed the monolithic `naive-ui` manualChunk in `vite.config.ts`, and eliminated all Rollup dual-import warnings.

### Fixed

- Enlarged the edge pull-tab touch zone (`36dp × 64dp` with matching `systemGestureExclusionRects`) and added native inward swipe (`≥ 8dp`) + vertical edge drag support for faster slide-out.
- Preserved active drag state in `overlay.js` when expanding the `100dp` docked speed chip inward so dragging out into the full oval pill no longer breaks mid-gesture.
- Fixed a full-screen overlay desync where delayed `__rayloadSetCollapsed` / `__rayloadReset` or `onPageFinished` callbacks cleared JS expanded state while Kotlin kept a full-screen window and stretched `.capsule.is-collapsed` to `100%` width.

## v1.0.5-beta.3 - 2026-12-07

预发布。任务详情页「传输信息」分片网格的渲染路径整体重写，解决万级分片下载时的
界面卡顿。

### Added

- Piece maps are collapsed by default behind a 44 px toggle row that still shows
  the piece count, so opening a large task no longer mounts a grid at all.
- Animated expand/collapse, progress reveal and completion animations respect
  `prefers-reduced-motion`.
- Five new locale keys (`task.piece-map`, `piece-map-show`, `piece-map-hide`,
  `piece-map-empty`, `piece-map-count`) in all supported languages, written by
  `scripts/update-v105-piece-map-locales.mjs`.

### Changed

- The piece grid is a virtual-scrolled canvas: a fixed-height viewport, a spacer
  that carries the full scroll height, and a sticky viewport-sized canvas that
  only paints the visible rows, scaled by the device pixel ratio.
- Piece state lives in a `Uint8Array` with a dirty flag instead of a reactive
  array, and the canvas repaints on a 100 ms `requestAnimationFrame` tick while
  the panel is open and the task is transferring only.
- Piece levels now come from 4-bit popcount, so the fully downloaded colour is
  reachable; the unused fifth level mapping is gone.
- Every task card progress bar animates reveal, indeterminate fetching and a
  completion gleam through the shared `LinearProgress` component.

### Fixed

- Scrolling a task with tens of thousands of pieces no longer lays out thousands
  of DOM nodes per progress update.
- The old grid sized its canvas to the entire piece map, which exceeds the
  Android WebView canvas limit and left large maps blank.
- The render loop stops when the panel is collapsed, the task pauses, or the
  transfer finishes (after one final frame), so an idle detail page burns no CPU.

## v1.0.4.1 - 2026-11-18

正式版。版本号从 1.0.4 改为 1.0.4.1：早期的 `v1.0.4` 已被 GitHub 更名为
“Rayload v1.0.4 Beta” 并标记为预发布（承担 `beta1` 角色），新正式版若继续用
`1.0.4` 会与它撞名，因此第四位加一表示修复后的正式版。

### Added

- Added a standalone `SPONSOR.md` page, a minimal README sponsor link, and a
  Star History chart.
- Added GPL-3.0 licensing, a `NOTICE` file with Rayburst and aria2-next
  attributions, issue templates, and a contribution guide.
- Added a tag-driven GitHub Actions workflow that builds the ARM64 APK and
  publishes it to GitHub Releases.
- 平板修复：设置项标签列随视口收缩（96 / 150 / 200 / 260px），不再把右侧控件
  挤出屏幕；安卓桌面图标选择框宽屏上限 320px；校验摘要按字符换行。
- `ray` CLI 可脚本化：`add` 支持多 URL 与 `--json`，新增 `watch` 跟随进度，
  失败分类（连接 / 超时 / 认证）分别退出。

### Changed

- Converted the sponsor QR image to `docs/assets/sponsor.webp` and removed the
  original JPEG.
- Normalized license and sponsor links across all translated README editions.
- Documented the v0.9.0-beta through v1.0.1 milestones in `ROADMAP.md`.
- Completion toasts now offer only "Show in folder"; the duplicate "Open file"
  action and its unused helper were removed.
- Android 版本号来源：`RAYLOAD_VERSION_NAME` 可覆盖 `versionName`，让四段式版本
  在不破坏 Cargo / Tauri semver 要求的前提下显示在安装器与系统设置里。
- 发布工作流改为以 tag 作为版本来源（`v1.0.4.1` → `1.0.4.1`），不再只读
  `Cargo.toml`。

### Fixed

- Plain HTTP/HTTPS tasks no longer render empty "Peers" and "Trackers" cards in
  the task detail page.

## v1.0.4-beta4 to beta6 (test builds)

### Added

- Bottom navigation limited to All, Keep awake, Settings and About by default,
  with a navigation customization page that can restore every destination.
- Per-device accent rail and gradient on task cards, plus a compact card mode.
- Swipe actions on task cards: left deletes, right pauses/resumes local tasks
  and pushes completed remote tasks back to this device.
- Two-tab task detail page (file details, checksums) with a card-based flow and
  a single icon row of six actions.
- Vertical settings groups with hint subtitles and a right-aligned chevron.
- Plugin management under Advanced & extensions, plus plugin import from
  `.sh` (`# @name:` metadata) and `.zip` (`plugin.json` + `main.sh`).
- Algorithm-agnostic checksum panel groundwork and a plugin switch in the
  navigation customization list.

### Changed

- Android default download directory is
  `/storage/emulated/0/Download/Rayload`; finishing onboarding without the
  permission page still requests all-files access.
- Version bumps: `1.0.4-beta4`, `1.0.4-beta5`, `1.0.4-beta6`.

### Fixed

- Local tasks were dropped when remote tasks merged during polling.
- LAN and plugin entries disappeared because builds omitted the
  `plugin_engine` feature.
- Settings retained the legacy footer form and floating apply/discard bar.
- Navigation icons did not refresh after enabling a destination.
- Swipe gestures lost pointer capture on Android WebView.
- Aria2 failed to start when `useLegacyPackaging` was disabled; the flag is now
  documented as required to stay enabled.

### Verified

- beta6 passed an x86_64 API 33 emulator smoke test: engine process, onboarding,
  settings, plugin page, navigation toggle, swipe delete/pause/resume, and no
  fatal or ANR log entries.

## v1.0.4 - 2026-11-14

### Added

- Mutual LAN device pairing: both sides confirm the peer and fingerprint, store
  each other, and can push tasks or read statistics in either direction.
- QR-code pairing, subnet scanning and manual IP/password pairing, plus device
  names, per-device notes and an explicit incoming pairing-request dialog.
- Saved host credentials, a dedicated device-management page and online/offline
  state for every paired peer.
- Download handoff to any paired online device from the new-task dialog.
- Remote task list showing paired-device downloads alongside local tasks, with
  pause, resume and remove actions.
- This-device and all-devices tabs on the statistics page, including per-peer
  live speed and active-task counts.
- Separate `lite`, `full` and `fdroid` build variants.
- An `x86_64` release APK that always ships the `full` feature set.
- Declarative JSON plugin sandbox with scoped permissions (`network`, `cookies`,
  `modify_headers`, `read_clipboard`), risk-graded import review, per-request
  domain allow-list checks, runtime header stripping, a public
  `plugin.schema.json` and a bilingual development guide.
- Templated plugin variables (`{{password}}` and other caller-supplied values)
  with scoped cookie injection and no credential logging.
- First-run User Agreement and Privacy Policy consent, About and README
  disclaimers, and differentiated third-party plugin import warnings.
- Historical all-device statistics, sparklines, merged Downloader settings and
  in-wizard navigation customization with per-item descriptions.
- Rebuilt `ray`/`rayload` CLI: YAML configuration, interactive `ray init`,
  foreground and daemon startup, systemd installation, tree status, task
  control (`add`, `list`, `pause`, `resume`, `rm`), log tailing, plugin listing,
  device approval and `--json` automation output.
- `rayload-cli security-check`, a startup credential fail-safe, download-root
  containment for handoff requests, source-IP/URL handoff audit logging and a
  non-root Docker image.

### Changed

- The F-Droid variant uses the `com.shiwushuifeng.rayload.fdroid` application ID
  and its own launcher shortcuts.
- Version bumped to `1.0.4`.
- Release artifacts renamed to `Rayload-v1.0.4-{lite,full}-arm64.apk`,
  `Rayload-v1.0.4-full-x86_64.apk`, `Rayload-v1.0.4-fdroid-arm64.apk` and
  `rayload-cli-v1.0.4-linux-x86_64.tar.gz`.
- README restructured into a documentation hub with bilingual navigation;
  `QUICK_START.md`, `LAN_GUIDE.md` and `FAQ.md` were added and the plugin guide
  moved under `docs/`.

### Fixed

- F-Droid builds no longer execute GitHub self-update checks or ship the updater
  plugin; updates are left to the F-Droid client.
- The headless CLI host now removes completed remote tasks instead of
  returning an "active download not found" error.
- LAN host credentials and the device name survive restarts again, and saving
  the host form with an empty password no longer clears the account.
- Unpairing revokes the peer on both sides, and cancelling a pairing request
  invalidates its one-time ticket, so a rejected device can no longer push
  tasks.
- Sending a download to another device hides the advanced options instead of
  dropping them silently, and pairing or polling failures now report an error.
- Completed remote tasks can be removed by the CLI host without an
  "active download not found" error.

### Security

- Pairing uses a one-time ticket and exchanges reverse public keys instead of
  transmitting the admin password; cancelling or rejecting invalidates the ticket.
- The receiver always shows the initiator name and key fingerprint before trust.
- Plugin requests are checked against the declared/granted permission
  intersection and `allowedDomains`; `Cookie`, `Host`, `Content-Length`,
  `Connection`, `Transfer-Encoding` and `Proxy-Authorization` are stripped.
- LAN handoff rejects paths outside the download root and records source IP,
  URL and task metadata in the audit log.

## v1.0.3 - 2026-11-12

### Added

- One-tap paste/clear, multi-line task splitting and advanced anti-leech
  `Cookie`, `User-Agent` and `Referer` handling in the new-task dialog.
- Long-press multi-select with select-all and batch pause, resume and permanent
  delete, plus swipe gestures and native haptic feedback.
- Duplicate-link filtering, storage-space warnings and asynchronous
  `MD5`/`SHA1`/`SHA256` file verification.
- Skippable onboarding, centralized permissions, notification controls,
  launcher shortcut, GitHub update checks, JSON config transfer and LAN panel.
- Statistics dashboard with home overview cards, 7-day trends, live-speed
  sampling, category totals and Aria2 session data.
- Animated numbers, multi-select title transitions, damped swipe-out cards,
  Material ripples and SVG empty states.
- ARM64 release/debug and x86_64 emulator build artifacts with SHA256SUMS.

### Changed

- Auto-archive folder names are customizable.
- The settings footer no longer contains the overflow menu or engine restart.
- The floating speedometer moved to a lower-left initial position, hides on
  statistics/settings pages, and can be disabled in Appearance settings.
- The About page combines version/platform badges and adds update checks.
- Notification settings moved from General into the permission center.

### Fixed

- Duplicate-task dialog layering, onboarding safe areas, auto-archive icons and
  detail-page error-banner overlap.
- Friendly update-check and notification errors, statistics chart labels,
  live-trend sampling and activity-based average speed.
- LAN IP detection excluding virtual interfaces, settings tab-strip jumping,
  dark-mode contrast and undersized touch targets.

See `RELEASE_NOTES.md` for the complete bilingual release notes and artifact
checksums.

## v1.0.2 - 2026-11-11

### Changed

- Replaced the paged task list with seamless infinite scrolling and split task
  card metadata from the action row.
- Rebuilt the floating speedometer around a centered live-status panel with
  bulk pause/resume, collapsible limits, engine restart, and edge docking.
- Added the keep-awake dashboard with theme-aware colors, light/dark switching,
  reduced-motion support, and native screen-on.
- Added keep-awake to the customizable bottom navigation and localized the
  foreground notification with pause/resume actions.
- Simplified the torrent upload dialog, added select-all, and made the file
  list scroll independently.
- Removed the unsupported post-download program setting and wired Android
  shutdown and wake-lock behavior to native APIs.
- Restored static gold launcher icons and reduced the release APK size with
  Rust stripping and frontend minification.

### Fixed

- Prevented task card metadata from overlapping the action bar.
- Fixed dialog and toast placement above the page header, exposed settings
  scrollbars, and input fill gaps on mobile.
- Clamped the expanded speedometer capsule inside the viewport after restoring
  its saved position.
- Reported the generated BT listen port after randomization.

## v1.0.1-beta2 - 2026-11-09

### Changed

- Removed the obsolete open-location button from task cards.
- Replaced the visible task drag rail with long-press reordering on touch
  screens and centered task-scope navigation labels.
- Added an Android Trash panel with restore and permanent-delete actions.
- Rebuilt the Android task toolbar around the page title, sort, and a bottom
  action sheet; task creation now uses a right-side floating action button.

### Fixed

- Kept long task names readable in cards and preserved mobile page headings
  when the task toolbar wraps.

## v1.0.1-beta1 - 2026-11-09

### Fixed

- Replaced the first-launch language dropdown with a WebView-safe native
  selector.
- Restored the empty-state logo artwork.
- Expanded the Android task-detail drawer and prevented task names and path text
  from collapsing into unreadable vertical columns.
- Kept mobile task-page headings visible when the action toolbar wraps.
- Routed Android file sharing through readable task-file candidates and
  FileProvider content URIs without a premature Rust path check.
- Persisted permission-guide completion in localStorage so dismissed battery
  guidance does not reappear after a cold start.
- Switched SAF folder selection to the Activity Result API so DocumentsUI
  selections return reliably to the WebView bridge.

## v1.0.1 - 2026-11-09

### Changed

- Replaced the application icon and in-app brand artwork with the final 35-degree
  counterclockwise double-arrow logo.
- Regenerated Android, Windows, macOS, iOS, and Tauri icon assets from the
  1024×1024 source artwork.
- Updated the application version to `1.0.1`.
- Updated release notes in Simplified Chinese and English.
- Added selectable README editions for all 27 supported interface languages.

### Added

- Added interface language selection to the first-launch setup flow.

## v1.0.0 - 2026-11-09

### Added

- Rebranded the Android application as Rayload with package name
  `com.shiwushuifeng.rayload`, version `1.0.0`, and a dedicated signing
  identity.
- Rebuilt the About page with Rayload attribution, developer links, and MIT
  attribution to AnInsomniacy.
- Added a first-launch permission flow for storage, notifications, and battery
  optimization exemption.
- Added native directory selection and typed Android WebView bridge access.
- Added DocumentsUI folder navigation, FileProvider sharing, and file opening.
- Added foreground download service, completion notifications, haptics, share
  target support, and partial wake-lock handling.
- Added localized Rayload Android guidance across all 27 supported locales.

### Changed

- Moved add-task type tabs below the modal header with icon-over-label controls.
- Locked the Android JSON-RPC port to `6800`.
- Changed “shut down after downloads” to exit Rayload and stop its engine.
- Changed deletion to move files and metadata into a hidden `.trash` folder.
- Removed the desktop-only post-download executable option on Android.
- Enabled R8, resource shrinking, Rust symbol stripping, LTO, and size-focused
  release optimization.

### Fixed

- Fixed intermittent false “file deleted” errors from sharing downloaded files.
- Fixed the public-download folder actions and native file-path handling.
- Removed desktop-only integrations from the Android runtime and preferences.
- Corrected mobile modal masking, tab overlap, stacking, and touch layouts.

### Verified

- Frontend: 90 test files and 1,174 tests passed.
- Rust: 339 tests passed with 5 intentionally ignored.
- Native Messaging: 8 tests passed.
- Debug and Release APKs were built and verified for API 24/37, ARM64, package
  identity, version, signatures, and release shrinking.
