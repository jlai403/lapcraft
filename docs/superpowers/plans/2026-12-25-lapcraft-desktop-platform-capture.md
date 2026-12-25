# LapCraft Desktop Platform and Capture Lifetime Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Finish desktop parity rows `CAP-6`, `CAP-7`, `SET-10` and the remaining `RS-1` open-with and drag-drop paths: capture survives window close on macOS, menu bar state and actions, close and quit warnings, Hide from Dock, single-instance ownership, and file and link routing.

**Architecture:** Keep capture in a process-owned `CaptureRuntime` shared by the app shell, windows and the status controller, independent of any window view. Add a platform `StatusItem` abstraction with a macOS `NSStatusBar` implementation and a no-op Linux implementation. Route menu bar, close, quit, drop and open-with events through one `ShellCommand` channel consumed on the app foreground executor. The window can close and reopen while runtime state persists.

**Tech Stack:** Rust 2024, GPUI 0.3.0, objc2 0.6, objc2-app-kit 0.3, objc2-foundation 0.3, libc on Unix.

**Spec:** `docs/specs/2026-12-23-lapcraft-desktop.md`, `docs/specs/2026-12-23-lapcraft-desktop-parity.md`, `docs/superpowers/plans/2026-12-24-lapcraft-desktop-identity-events-settings.md`

## Global Constraints

- No comments in new code. Copy and docs use sentence case, plain words, no em dashes and no curly quotes.
- No Android production behavior changes.
- Capture runs while the process runs. Closing the macOS window keeps capture and the process alive. Closing the last Linux window quits after a warning when capture is connected. Quitting disconnects and cancels a pending capture.
- The menu bar item shows disconnected, connecting, connected and capturing states. Its actions are Connect or Disconnect, Capture this lap when eligible or Cancel capture while capturing, Open LapCraft and Quit. When the PS5 address is unset it directs the user to the app.
- Hide from Dock is off by default, applies immediately, persists, and only affects macOS.
- One instance owns the library and capture port. A second launch focuses the running instance and forwards file arguments; it does not start a second capture listener.
- Every action has a keyboard path. Single-key shortcuts do not fire in text fields.
- Rust gate: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --offline -- -D warnings`, `cargo test --workspace --offline`.
- Android gate after any test changes: `:core:test` and `:app:testDebugUnitTest`.

## Review Focus

1. Window close with active capture: dropping the window view must not stop the capture runtime, lose a pending capture request or discard a saved lap event before the next window drains it. Pinned by Task 3 and Task 4 tests.
2. Quit and close with connected capture: cancel returns to the app with capture and pending request intact; confirm disconnects and clears the pending request. Pinned by Task 6 tests.
3. PS5 address missing from menu bar: Connect must not start a socket listener and must guide the user to Settings. Pinned by Task 5 tests.
4. Second instance: it must not bind UDP 33740, must forward file arguments to the first instance and must focus the running window when no arguments are given. Pinned by Task 7 tests.
5. Open-with and drop: unsupported or unsafe paths are ignored with a clear notice, archives go to archive import and videos go to replay import, and dropping onto the app never panics on unreadable paths. Pinned by Task 7 tests.
6. Hide from Dock toggle: switching back to Regular makes the window activatable and the menu bar item stays available. Pinned by Task 1 and Task 5 tests.

---

### Task 1: Hide from Dock setting and platform activation policy

**Files:**
- Modify: `desktop/crates/lapcraft-storage/src/settings.rs`
- Modify: `desktop/crates/lapcraft-platform/src/lib.rs`, `desktop/crates/lapcraft-platform/Cargo.toml`
- Modify: `desktop/crates/lapcraft-ui/src/app.rs`
- Test: `desktop/crates/lapcraft-storage/tests/store.rs`, `desktop/crates/lapcraft-ui/src/app.rs`

**Interfaces:**
- Consumes: existing `Settings`, `settings_panel` and palette pattern.
- Produces:
  - `Settings.hide_from_dock: bool` with serde default false.
  - In `lapcraft_platform`: `pub trait ActivationPolicy { fn set(&self, hide_from_dock: bool); }` and `pub struct SystemActivationPolicy` with a `noop` usable on Linux/Windows.
  - App setting row `Settings > Desktop > Hide from Dock` with palette command `ToggleHideFromDock`, enabled only on macOS. On toggle save settings and call the activation policy port; on startup apply saved setting after window creation.

- [x] **Step 1: Write failing tests**

Storage test: old settings JSON loads `hide_from_dock == false`, round-trip true, sanitize preserves it. UI test: toggling `ToggleHideFromDock` persists and calls a recording fake activation policy; on non-macOS the row is disabled/hidden and palette reports unavailable.

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-storage -p lapcraft-ui --offline hide_from_dock`
Expected: FAIL for missing field and port.

- [x] **Step 2: Implement**

Add the persisted field. In platform, macOS calls `NSApplication.sharedApplication().setActivationPolicy(NSApplicationActivationPolicyAccessory/Regular)` through objc2-app-kit under `cfg(target_os = "macos")`; other targets no-op. Add `activation: Arc<dyn ActivationPolicy>` to `AppState` construction with a recording fake in tests.

- [x] **Step 3: Verify and commit**

Run fmt, clippy and focused tests. Commit `feat(desktop): add hide from dock setting`.

---

### Task 2: Single-instance lock and command forwarding

**Files:**
- Create: `desktop/crates/lapcraft-platform/src/instance.rs`
- Modify: `desktop/crates/lapcraft-platform/src/lib.rs`, `desktop/crates/lapcraft-platform/Cargo.toml`
- Test: `desktop/crates/lapcraft-platform/tests/instance.rs`

**Interfaces:**
- Consumes: `AppPaths.cache_dir`.
- Produces:
  - `SingleInstance::acquire(lock_dir: &Path, instance_id: &str) -> Result<SingleInstance, InstanceError>` acquiring an exclusive non-blocking advisory lock at `<lock_dir>/<instance_id>.lock`. Unix uses `libc::flock`; Windows compiles with a file-create fallback under cfg. Drop releases the lock.
  - `InstanceCommand` enum `{ OpenFiles(Vec<PathBuf>), Focus }` and `InstanceBridge { bind(path) -> io::Result<Self>, send(path, command) -> io::Result<()>, try_recv(&self) -> Option<InstanceCommand> }` using a Unix domain socket or localhost TCP port file under cfg Unix, with tests using a temp directory. A second `acquire` returns `InstanceError::AlreadyRunning` and the caller sends `OpenFiles` or `Focus` then exits.

- [x] **Step 1: Write failing tests**

Test lock exclusivity in one process via second open, lock release after drop, forwarding `OpenFiles(vec![...])` and `Focus` between a bound bridge and a client, and no panic on a stale socket/path file.

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-platform --offline instance`
Expected: FAIL.

- [x] **Step 2: Implement**

Use safe thin wrappers with explicit cleanup on Drop. The lock file is separate from the socket path. Never bind UDP or touch laps from the second process.

- [x] **Step 3: Verify and commit**

Run fmt, clippy and focused tests. Commit `feat(desktop): enforce single instance and forward commands`.

---

### Task 3: Process-owned capture runtime

**Files:**
- Create: `desktop/crates/lapcraft-app/src/capture_runtime.rs`
- Modify: `desktop/crates/lapcraft-app/src/lib.rs`
- Modify: `desktop/crates/lapcraft-ui/src/app.rs`
- Test: `desktop/crates/lapcraft-app/tests/capture_runtime.rs`, `desktop/crates/lapcraft-ui/src/app.rs`

**Interfaces:**
- Consumes: `CaptureConfig`, `CaptureHandle`, `CaptureEvent`, `TelemetryUiState`, `CaptureState`.
- Produces:
  - `CaptureRuntime` with interior `Mutex<RuntimeInner>` holding `Option<CaptureHandle>`, `TelemetryUiState` and a flag for pending stop. Methods:
    - `start(&self, config: CaptureConfig) -> Result<(), String>`
    - `stop(&self)`
    - `is_running(&self) -> bool`
    - `snapshot(&self) -> TelemetryUiState`
    - `request_capture(&self) -> Result<(), String>`
    - `cancel_capture(&self) -> Result<(), String>`
    - `poll_events(&self) -> Vec<CaptureEvent>`
  - `CaptureRuntime` is `Clone + Send + Sync` via `Arc`; dropping the last clone stops and joins capture. Dropping `AppState` does not stop capture if the shell holds a clone.
  - `AppState` replaces its `capture: Option<CaptureHandle>` field with `capture: Arc<CaptureRuntime>` and drains events through `poll_events` in tick.

- [x] **Step 1: Write failing runtime tests**

Use an injectable capture factory or a UDP test sender (existing capture tests show the pattern): start runtime, verify snapshot running, request/cancel capture, stop resets state. Prove two runtime clones share state and dropping one clone keeps running; dropping the last clone stops the listener (binding UDP 33740 again succeeds). Add an app test that a `LapSaved` event queued while no UI tick is present is drained after a new AppState attaches to the same runtime.

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-app -p lapcraft-ui --offline capture_runtime`
Expected: FAIL.

- [x] **Step 2: Implement runtime and refactor AppState**

Move connection start/stop, capture request/cancel and capture event polling to the runtime. Keep existing notices and `TelemetryUiState` behavior. `connection` still requires a valid PS5 IP. Never hold the runtime mutex while joining a thread if that blocks command calls; stop outside the lock.

- [x] **Step 3: Verify and commit**

Run fmt, clippy and workspace tests. Commit `refactor(desktop): own capture in a process runtime`.

---

### Task 4: App shell service ownership, window close and reopen

**Files:**
- Create: `desktop/crates/lapcraft-ui/src/shell.rs`
- Modify: `desktop/crates/lapcraft-ui/src/app.rs`, `desktop/crates/lapcraft-ui/src/lib.rs`, `desktop/crates/lapcraft/src/main.rs`
- Test: `desktop/crates/lapcraft-ui/src/app.rs`, `desktop/crates/lapcraft-ui/src/shell.rs`

**Interfaces:**
- Consumes: Task 2 `SingleInstance`, `InstanceBridge`, Task 3 `CaptureRuntime`.
- Produces:
  - `AppServices { paths, catalog, runtime: Arc<CaptureRuntime>, secrets, activation, status: Arc<dyn StatusItem>, commands: Sender<ShellCommand>, command_rx: Mutex<Receiver<ShellCommand>> }` held by the run loop, not by a window view.
  - `run_app` acquires the single-instance lock and bridge; when already running it sends `OpenFiles` or `Focus` and exits without opening a window. Otherwise it creates services, sets QuitMode::Default (macOS keeps running after window close, Linux quits on last close), opens the window, and spawns an app-level foreground task polled every 100 ms for `ShellCommand` and `InstanceCommand`. `OpenWindow` and `FocusWindow` focus the existing main window with the same services or open one only when none exists, so the app keeps a single window.
  - Closing the window on macOS removes only the window; capture runtime and status item stay alive. On Linux closing the last window with capture connected triggers the close warning instead of quitting immediately.
  - A menu bar Open LapCraft command and Cmd+N focus the existing main window or open one when none exists.

- [x] **Step 1: Write failing tests**

Test with fake runtime/status/instance: open window, close window, runtime still running; send OpenWindow, existing window is reused and focused with the same runtime and library, and a closed window is reopened on demand; second instance `OpenFiles` delivers to command channel; Linux close policy with disconnected capture allows quit, with connected capture routes warning. Use existing GPUI test patterns and injected fakes.

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-ui --offline shell`
Expected: FAIL.

- [x] **Step 2: Implement shell wiring**

Keep `AppState::new` usable in existing tests by defaulting to a fake/new runtime and status no-op; add `AppState::new_with_services`. Move capture runtime ownership out of window creation. `run_app` stays the binary entry and receives platform adapters from `lapcraft/src/main.rs` where needed.

- [x] **Step 3: Verify and commit**

Run fmt, clippy and workspace tests. Commit `feat(desktop): keep capture alive across window close`.

---

### Task 5: Status item abstraction and macOS menu bar

**Files:**
- Create: `desktop/crates/lapcraft-platform/src/status_item.rs`
- Modify: `desktop/crates/lapcraft-platform/src/lib.rs`, `desktop/crates/lapcraft-platform/Cargo.toml`
- Modify: `desktop/crates/lapcraft-ui/src/shell.rs`
- Test: `desktop/crates/lapcraft-platform/src/status_item.rs`, `desktop/crates/lapcraft-ui/src/shell.rs`

**Interfaces:**
- Consumes: `CaptureRuntime` snapshot, `TelemetryUiState`, settings PS5 address, `ShellCommand`.
- Produces:
  - `MenuState { ps5_configured: bool, connection: ConnectionMenuState { Disconnected, Connecting, Connected, Capturing }, capture_eligible: bool, pending_capture: bool }` and labels: `LapCraft disconnected`, `LapCraft connecting`, `LapCraft connected`, `LapCraft capturing`; menu actions `Connect`/`Disconnect`, `Capture this lap`/`Cancel capture`, `Open LapCraft`, `Quit`; when address unset show `Set the PS5 address in LapCraft` disabled plus `Open LapCraft` and `Quit`, and while a connection or pending capture is active also keep `Disconnect` and `Cancel capture`.
  - `trait StatusItem: Send + Sync { fn update(&self, state: &MenuState); fn set_handler(&self, handler: Arc<dyn Fn(MenuAction) + Send + Sync>); }`.
  - `SystemStatusItem` macOS implementation using objc2-app-kit `NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength)`, `NSMenu`, `NSMenuItem`, and a defined Objective-C target class holding the callback. macOS-only code under `cfg(target_os = "macos")`; other platforms expose `UnavailableStatusItem` no-op.
  - Shell mapping from telemetry state to `MenuState` and `MenuAction` to `ShellCommand` (`Connect`, `Disconnect`, `CaptureLap`, `CancelCapture`, `OpenWindow`, `Quit`). Missing PS5 address maps Connect to `OpenWindow` plus a notice path, never to socket start.

- [x] **Step 1: Write failing tests**

Pure mapping tests cover all four states, eligible and pending capture, unset PS5, action mapping including missing address, and no socket start when address unset. A fake `StatusItem` records updates as capture state changes and menu callbacks enqueue commands. Platform test constructs `UnavailableStatusItem` and updates without panic.

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-platform -p lapcraft-ui --offline status`
Expected: FAIL.

- [x] **Step 2: Implement status item**

Use objc2 0.6, objc2-app-kit 0.3 and objc2-foundation 0.3 under macos target dependencies. Keep the Objective-C target object retained for the item lifetime. Implement Linux/Windows no-op. Update the item on every runtime snapshot change and on PS5 setting changes; install callback dispatching to `ShellCommand` sender.

- [x] **Step 3: Verify and commit**

Run fmt, clippy and focused tests. Note macOS compile verification happens in CI macOS check. Commit `feat(desktop): add macOS menu bar status item`.

---

### Task 6: Close and quit warnings

**Files:**
- Modify: `desktop/crates/lapcraft-ui/src/shell.rs`, `desktop/crates/lapcraft-ui/src/app.rs`
- Test: `desktop/crates/lapcraft-ui/src/app.rs`, `desktop/crates/lapcraft-ui/src/shell.rs`

**Interfaces:**
- Consumes: capture runtime snapshot, shell command channel, existing overlay pattern.
- Produces:
  - Quit request command `QuitRequested` checks `runtime.snapshot().connected || pending_capture || running with active connection`. On macOS if connected, show confirmation overlay `Quit while connected?` with copy `Quitting disconnects from the PS5 and cancels any pending capture.` actions `Quit` and `Cancel`. Confirm calls runtime.stop then quits; cancel leaves runtime untouched.
  - Linux window close connected: `on_window_should_close` returns false, opens the same quit warning (copy `Closing LapCraft disconnects from the PS5 and cancels any pending capture.`) with `Close` and `Cancel`; confirm sets allowed close flag and calls `window.remove_window`/close. Disconnected close proceeds without warning. macOS window close never warns and never quits.
  - App quit observers stop runtime as safety cleanup. System Quit menu command routes through the same guard where GPUI permits.

- [x] **Step 1: Write failing tests**

Simulate connected, disconnected, pending capture, confirm, cancel for quit and Linux close; assert cancel preserves running capture and pending request, confirm calls stop and clears pending, disconnected quit/close does not show overlay. Assert macOS close keeps process shell services alive.

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-ui --offline quit_warning close_warning`
Expected: FAIL.

- [x] **Step 2: Implement guards**

Centralize the guard in shell/app so menu bar Quit, palette Quit and Linux close share behavior. Avoid intercepting after confirmation (guard flag).

- [x] **Step 3: Verify and commit**

Run fmt, clippy and workspace tests. Commit `feat(desktop): warn before quitting during capture`.

---

### Task 7: Drag and drop, open-with and argument forwarding

**Files:**
- Create: `desktop/crates/lapcraft-app/src/file_route.rs`
- Modify: `desktop/crates/lapcraft-app/src/lib.rs`
- Modify: `desktop/crates/lapcraft-ui/src/app.rs`, `desktop/crates/lapcraft-ui/src/shell.rs`
- Test: `desktop/crates/lapcraft-app/tests/file_route.rs`, `desktop/crates/lapcraft-ui/src/app.rs`

**Interfaces:**
- Consumes: existing archive import flow, replay pending import flow, `SingleInstance`/`InstanceBridge` from Task 2, `AppState::open_overlay` and replay import actions.
- Produces:
  - `FileRoute { Archive(PathBuf), ReplayVideo(PathBuf), Unsupported(PathBuf), Missing(PathBuf) }`; `classify_path(path: &Path) -> FileRoute` by extension: `.zip` archive; `.mp4`, `.mov`, `.m4v` replay video; existing files required; other extension unsupported.
  - `classify_urls(urls: &[String]) -> Vec<FileRoute>` decoding `file://` URLs with percent decoding and ignoring non-file URLs. Open-with on macOS arrives through `cx.on_open_urls`; drag and drop arrives through GPUI `ExternalPaths`/`FileDropEvent` on the root view. Both feed `ShellCommand::OpenFiles` or AppState route handling.
  - Archive route opens existing archive import overlay with the chosen path prefilled or starts import directly after confirmation; replay video route routes to the existing replay import for selected lap or prompts to pick a lap. Unsupported/missing paths leave state unchanged and show a notice naming the path and reason. Dropping outside a lap never starts capture or changes settings.
  - Single instance second launch with path args sends `OpenFiles`; without args sends `Focus`. Primary shell receives and processes. CLI parsing in binary skips the executable path and treats remaining args as file paths.

- [x] **Step 1: Write failing tests**

Classifier tests for uppercase/lowercase `.zip`/`.mp4`, missing files, directories, archives with misleading names, unsupported `.txt`, percent-encoded and non-file URLs. App tests route an archive path to import, a video path to replay import (with selected lap), unsupported path notice, and shell `OpenFiles`/`Focus` commands; assert dropping multiple paths processes supported ones without panic. Single instance forwarding test sends file path and receives command.

Run: `cd desktop && CARGO_INCREMENTAL=0 cargo test -p lapcraft-app -p lapcraft-ui -p lapcraft-platform --offline file_route`
Expected: FAIL.

- [x] **Step 2: Implement routing and wire GPUI hooks**

Add root `.on_drop` handling `ExternalPaths` and file drop events; call `cx.on_open_urls` in `run_app`; parse CLI args and forward via instance bridge. Keep all UI mutations on foreground. Reading/import work runs on existing background tasks. No network.

- [x] **Step 3: Verify and commit**

Run fmt, clippy and workspace tests. Commit `feat(desktop): route dropped and opened files`.

---

### Task 8: Docs, acceptance and release notes

**Files:**
- Modify: `docs/dev/implementation-notes.md`
- Modify: `docs/superpowers/plans/2026-12-25-lapcraft-desktop-platform-capture.md`
- Test: full gates.

**Interfaces:**
- Consumes: all prior tasks.

- [x] **Step 1: Document shell, capture runtime, status item, single-instance, file routing and settings**

Add a `Desktop capture lifetime, menu bar and file routes` section with runtime ownership, command channel, status item states/actions, Hide from Dock, single-instance lock and bridge paths, file classification, and limitations (Linux no tray in v1; Windows compile-only). Add the unchecked acceptance checklist below.

- [x] **Step 2: Run gates**

Run Rust fmt/clippy/workspace tests and Android `:core:test :app:testDebugUnitTest`. CI macOS check is the macOS compile gate. Commit `docs(desktop): document capture lifetime and platform behavior`.

**Acceptance checklist (reference machines, unchecked until run):**

- [ ] M5 Pro: connect, capture a lap, close window, confirm capture continues and the lap saves; reopen from the menu bar and see the lap.
- [ ] M5 Pro: menu bar states and every action, missing PS5 guidance, Quit warning cancel and confirm.
- [ ] M5 Pro: Hide from Dock immediate switch, persists after relaunch, menu bar reopens the window.
- [ ] M5 Pro: open-with archive and video, drag and drop, second launch focus and file forwarding.
- [ ] Linux T2: close connected warning, close disconnected quits, second launch focus, portal dialogs.
- [ ] Windows: compile-only check.

---

## Later plans

`SET-9` updater verification and install, community and accounts `COM-1` to `COM-9` plus `SET-7` and `SET-8`, then release `DESK-1` to `DESK-7` remain after this branch.
