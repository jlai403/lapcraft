# LapCraft desktop M0 foundation implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Remove the platform, media and contract unknowns before building the LapCraft desktop app, leaving a CI-covered Rust workspace, shared conformance harness, verified real-clip corpus and recorded decisions.

**Architecture:** A new Cargo workspace under `desktop/` holds a composition-root binary and focused crates. M0 adds only the foundation and spike code those crates need. A top-level `conformance/` directory supplies language-neutral fixtures to both Android and Rust tests. A local, ignored 1080p corpus supplies real replays to spike and later acceptance tests.

**Tech stack:** Rust 2024 edition, GPUI 0.3.0 with `gpui_platform` 0.3.0, bundled FFmpeg libraries, platform APIs behind `lapcraft-platform`, Gradle tests for Android conformance.

**Spec:** `docs/specs/2026-12-23-lapcraft-desktop.md`

**Parity matrix:** `docs/specs/2026-12-23-lapcraft-desktop-parity.md`

This plan covers M0 only. M1 and later receive their own task plans after
the M0 gate, using the recorded decisions and measured budgets. Do not start
production feature work from the roadmap while M0 is open.

## Global constraints

- All app code lives under `desktop/`; shared fixtures live under `conformance/`.
- Rust edition 2024. Pin the installed stable toolchain in `desktop/rust-toolchain.toml` and commit `desktop/Cargo.lock`.
- Pin GPUI and `gpui_platform` to `=0.3.0` in M0. No dependency on Zed or a GPUI git branch.
- The product is GPLv3. New crates use `license = "GPL-3.0-only"` unless the repository's license metadata requires otherwise.
- macOS reference is Apple Silicon M5 Pro, 24 GB. Linux reference is the T2 Intel Mac, 16 GB, Omarchy, AMD GPU disabled.
- Do not edit Android app behavior. Android changes in this plan are limited to test fixtures and test configuration.
- No secrets in source, logs, fixtures, archives or commit messages. No real account email, PSN id or token enters the repository.
- Analytics stays off unless consent is enabled later. M0 code makes no PostHog call.
- Real clips stay in ignored local storage. Only public-safe, small derived fixtures may be committed.
- Real acceptance clips must be 1080p; 720p seed clips do not prove HUD sync.
- All application code must use the repository `coding-preferences` and `no-comments` skills.
- All work commits in small steps. Do not use Android strings, commit messages or docs with em dashes or curly quotes.

## Review focus

These are the M0 failure modes most likely to look fine in a demo and fail a
real user:

1. Wayland, especially Hyprland on Omarchy, routes shortcuts or modifiers differently from macOS, or IME composition triggers global shortcuts. Task 3 must type through an IME-range test field and exercise shortcuts on both machines.
2. Two 1080p60 streams plus audio stutter, desynchronize or fall back silently on the T2 Intel machine with the AMD GPU disabled. Task 5 must measure both streams and audio for at least 60 seconds and record the result, not just open a window.
3. A non-notarized macOS app loses Keychain access or cannot update itself after a rebuild. Task 6 must test access and update across distinct builds and record whether Sparkle is viable.
4. A path with spaces or non-ASCII characters breaks picker, media or corpus loading. Task 5 loads a clip through such a path and Task 7 opens a file from a portal result.
5. An update or platform action blocks the UI thread or hides failure. Tasks 3, 5, 6 and 7 must keep the test responsive and report errors visibly.

## File map for M0

```text
conformance/
  README.md
  manifest.json
  protocol/packet-a-basic.json

desktop/
  Cargo.toml
  Cargo.lock
  rust-toolchain.toml
  .test-corpus/                    ignored
  acceptance/README.md
  acceptance/corpus.toml
  crates/
    lapcraft/                      composition-root binary
    lapcraft-conformance/          manifest loader and hash checks for tests
    lapcraft-ui/                   GPUI shell and media example
    lapcraft-media/                FFmpeg decode/audio spike
    lapcraft-platform/             macOS and Linux integration spikes

android/core/
  build.gradle.kts                 adds conformance test resources
  src/test/kotlin/.../ConformanceManifestTest.kt
  src/test/kotlin/.../ProtocolConformanceTest.kt
  src/test/kotlin/.../ConformanceWriteTest.kt

.github/workflows/desktop.yml
docs/adr/                          decisions added at the M0 gate
docs/dev/desktop-spikes.md         measurements and manual results
```

Keep each crate small. The spike examples and probe modules may change after
the gate; production APIs are not frozen until the ADRs are accepted.

---

### Task 1: Bootstrap the desktop workspace and CI

**Files:**
- Create: `desktop/Cargo.toml`
- Create: `desktop/rust-toolchain.toml`
- Create: `desktop/crates/lapcraft/Cargo.toml`
- Create: `desktop/crates/lapcraft/src/main.rs`
- Create: `.github/workflows/desktop.yml`
- Modify: `.gitignore`

**Interfaces:**
- Consumes: none.
- Produces: a workspace with one binary package named `lapcraft`; subsequent tasks add workspace members and root dependencies.

- [ ] **Step 1: Write the workspace skeleton**

  Use workspace resolver 3, shared package fields (`edition = "2024"`, `license = "GPL-3.0-only"`), and member `crates/lapcraft`. Make the binary print a one-line build banner and exit 0 for now. Pin the toolchain to the installed stable release; do not put `nightly`.

- [ ] **Step 2: Ignore build and private corpus output**

  Add `/desktop/target/` and `/desktop/.test-corpus/` to `.gitignore`. Do not ignore `desktop/acceptance/corpus.toml`.

- [ ] **Step 3: Add the three-OS workflow**

  `desktop.yml` runs on pull requests and pushes that touch `desktop/**`, `conformance/**` or itself. Jobs:

  - Format and lint on Ubuntu 24.04: `cargo fmt --all --check` and `cargo clippy --workspace --all-targets --all-features -- -D warnings`.
  - Test on Ubuntu 24.04 and macOS: `cargo test --workspace`. The macOS runner must be Apple Silicon; check `uname -m` is `arm64` in a step so an Intel runner cannot pass silently.
  - Compile on Windows: `cargo check --workspace --all-targets`.

  Cache Cargo artifacts with the normal Rust cache action. Do not add secrets to this workflow.

- [ ] **Step 4: Run the local checks**

  Run:
  ```sh
  cd desktop
  cargo fmt --all --check
  cargo clippy --workspace --all-targets --all-features -- -D warnings
  cargo test --workspace
  cargo run -p lapcraft
  ```
  Expected: all commands exit 0 and the binary prints its banner.

- [ ] **Step 5: Commit**

  ```sh
  git add .gitignore .github/workflows/desktop.yml desktop
  git commit -m "add desktop Rust workspace"
  ```

---

### Task 2: Add the shared conformance manifest and first Android-checked fixture

**Files:**
- Create: `conformance/README.md`
- Create: `conformance/manifest.json`
- Create: `conformance/protocol/packet-a-basic.json`
- Create: `desktop/crates/lapcraft-conformance/Cargo.toml`
- Create: `desktop/crates/lapcraft-conformance/src/lib.rs`
- Modify: `desktop/Cargo.toml`
- Modify: `android/core/build.gradle.kts`
- Create: `android/core/src/test/kotlin/io/github/jlai403/lapcraft/core/ConformanceManifestTest.kt`
- Create: `android/core/src/test/kotlin/io/github/jlai403/lapcraft/core/protocol/ProtocolConformanceTest.kt`
- Create: `android/core/src/test/kotlin/io/github/jlai403/lapcraft/core/protocol/ConformanceWriteTest.kt`

**Interfaces:**
- Produces:
  ```rust
  // lapcraft-conformance
  pub struct Manifest { pub schema_version: u32, pub fixtures: Vec<FixtureRef> }
  pub struct FixtureRef { pub id: String, pub area: String, pub path: String, pub sha256: String }
  pub fn manifest() -> Result<Manifest, ConformanceError>;
  pub fn fixture_bytes(id: &str) -> Result<Vec<u8>, ConformanceError>;
  pub fn conformance_root() -> &'static std::path::Path;
  ```
- The JSON manifest uses `schema_version`, then `fixtures` entries with `id`, `area`, `path` (relative to `conformance/`) and lowercase hex `sha256`.

- [ ] **Step 1: Add the fixture JSON contract and manifest**

  The first fixture, `protocol/packet-a-basic.json`, is an encrypted packet A with deterministic payload bytes and this shape:
  ```json
  {
    "datagram_hex": "<encrypted packet bytes>",
    "received_at_nanos": "123456789",
    "expected": {
      "speed_mps_bits": "<8 hex digits>",
      "throttle": 0,
      "brake": 0,
      "gear": 0,
      "rpm_bits": "<8 hex digits>",
      "position_x_bits": "<8 hex digits>",
      "position_y_bits": "<8 hex digits>",
      "position_z_bits": "<8 hex digits>",
      "lap_count": 0,
      "best_lap_time_ms": 0,
      "last_lap_time_ms": 0,
      "flags": 0,
      "car_code": 0,
      "fuel_bits": "<8 hex digits>",
      "tyre_temp_fl_bits": "<8 hex digits>",
      "tyre_temp_fr_bits": "<8 hex digits>",
      "tyre_temp_rl_bits": "<8 hex digits>",
      "tyre_temp_rr_bits": "<8 hex digits>",
      "packet_id": 0,
      "steering_present": false
    }
  }
  ```
  Floats are compared as IEEE754 bits so both languages must reproduce the same value. Author the file through the opt-in Android writer in Step 4, not by hand. Record its hash in `manifest.json`; do not hand-edit the hash independently of the file.

- [ ] **Step 2: Add the Rust manifest loader and hash test**

  Implement `lapcraft-conformance` as a test-support crate. Resolve `conformance_root()` from `CARGO_MANIFEST_DIR/../../../conformance`. Return an error for missing files, malformed JSON, unknown or duplicate ids, uppercase or malformed hashes, or a hash mismatch. Write the test `every_manifest_entry_hashes_to_its_recorded_value`; assert `fixture_bytes(entry.id)` is `Ok` for every entry and that all returned bytes match the lower-case SHA-256 in the manifest.

  Run:
  ```sh
  cd desktop
  cargo test -p lapcraft-conformance
  ```
  Expected: the hash test passes with the one committed fixture.

- [ ] **Step 3: Make the Android test source set include the shared corpus**

  In `android/core/build.gradle.kts`, add `rootProject.file("../conformance")` as a test resources directory. Test resources may be read by JVM tests only; the app artifact must not include them. Add `ConformanceManifestTest` that reads `/manifest.json` from test resources and asserts every listed resource exists and its SHA-256 matches. Use Java's `MessageDigest`, not an external command.

  Run:
  ```sh
  cd android
  ANDROID_HOME=/opt/android-sdk ./gradlew :core:test --tests '*ConformanceManifestTest'
  ```
  Expected: PASS.

- [ ] **Step 4: Author and verify the packet fixture**

  Add `ConformanceWriteTest` in `android/core` using the existing `TestPacketFactory` and `Gt7Decoder`. When the environment variable `LAPCRAFT_WRITE_CONFORMANCE` is set to the repository `conformance` directory, it writes the canonical `protocol/packet-a-basic.json`. Without the variable, skip writing and fail if no stable expected values are present. Run it once to create the JSON, then add its SHA-256 to `manifest.json`.

  Then add `ProtocolConformanceTest` in the default test task: it reads the resource, calls `Gt7Decoder.decode` with those bytes and timestamp, and asserts every field including float bit patterns and `steering == null` for packet A.

  Run both the writer once and the normal conformance tests:
  ```sh
  cd android
  LAPCRAFT_WRITE_CONFORMANCE="$PWD/../conformance" ANDROID_HOME=/opt/android-sdk ./gradlew :core:test --tests '*ConformanceWriteTest'
  ANDROID_HOME=/opt/android-sdk ./gradlew :core:test --tests '*ConformanceManifestTest' --tests '*ProtocolConformanceTest'
  ```
  Expected: the second command passes without the environment variable and does not modify files.

  Run `cd desktop && cargo test -p lapcraft-conformance` again after updating the manifest. Expected: PASS.

- [ ] **Step 5: Document the corpus rules**

  `conformance/README.md` describes the directory, the manifest fields, the rule that fixtures are generated from Android or the reference tools, and that behavior changes update the shared fixture with both implementations. It also states no private data or real account identifiers may enter fixtures.

- [ ] **Step 6: Commit**

  ```sh
  git add conformance desktop/Cargo.toml desktop/Cargo.lock desktop/crates/lapcraft-conformance \
    android/core/build.gradle.kts \
    android/core/src/test/kotlin/io/github/jlai403/lapcraft/core/ConformanceManifestTest.kt \
    android/core/src/test/kotlin/io/github/jlai403/lapcraft/core/protocol
  git commit -m "add shared conformance corpus scaffold"
  ```

---

### Task 3: Build the GPUI shell spike and prove keyboard operation

**Files:**
- Create: `desktop/crates/lapcraft-ui/Cargo.toml`
- Create: `desktop/crates/lapcraft-ui/src/lib.rs`
- Create: `desktop/crates/lapcraft-ui/src/shell.rs`
- Modify: `desktop/crates/lapcraft/Cargo.toml`
- Modify: `desktop/crates/lapcraft/src/main.rs`
- Modify: `.github/workflows/desktop.yml`

**Interfaces:**
- `lapcraft-ui` exposes `pub fn run_shell() -> gpui::Result<()>` (or the GPUI 0.3 equivalent entry point) that starts the one-window placeholder application.
- The placeholder has sidebar sections `Library`, `Community`, `Record`, `Settings`; a focusable content control; a command palette; a shortcut help overlay; and a single-line text field used to test IME.

- [ ] **Step 1: Add and pin GPUI**

  Use `gpui = "=0.3.0"` and `gpui_platform = "=0.3.0"` with `gpui_platform` features `font-kit`, `wayland` and `x11` (Linux enables the windowing features; macOS needs glyph support; Windows keeps the native backend). Add the Linux build packages required by the GPUI 0.3 installation docs to the Ubuntu CI job, including the Wayland/X11, xkbcommon, fontconfig and FreeType development packages. The `wayland` and `x11` features may be target-specific dependencies if enabling both on every OS causes warnings.

- [ ] **Step 2: Implement the placeholder shell**

  Show one main window with the sidebar and a placeholder workspace. Use native-feeling modifier bindings: Command on macOS, Control elsewhere.

  Required keyboard behavior:
  - Modifier+1 through Modifier+4 selects Library, Community, Record, Settings.
  - Modifier+K opens the command palette. Typing filters its commands; Up/Down moves; Enter runs; Escape closes and returns focus to the previous owner.
  - F1 opens shortcut help; Escape closes it. A `?` shortcut may open help only when focus is not in a text field.
  - Tab and Shift-Tab move through all focusable items with a clearly visible focus ring. Enter and Space activate buttons.
  - The placeholder text field accepts typing, Backspace, arrow-key editing and IME composition. No global shortcut fires without its modifier while this field has focus.
  - Escape closes the topmost overlay only.

  Keep the placeholder model tiny. Do not build final visual design or production screens here.

- [ ] **Step 3: Add compile coverage and verify on macOS**

  Run locally on the M5 Pro:
  ```sh
  cd desktop
  cargo run -p lapcraft
  ```
  Complete this checklist with the pointer unused:
  - Select each section by modifier shortcut.
  - Open the palette and run every placeholder command by keyboard.
  - Tab forward and backward through every focusable control.
  - Type normal text, a dead-key character if the active layout supports one, and composed text if an input method is installed. Confirm no modifier-less shortcut fires.
  - Dismiss the palette and help, then confirm focus returns where it was.

  Record the date, macOS version and result in `docs/dev/desktop-spikes.md`.

- [ ] **Step 4: Verify on Omarchy and Windows compile**

  On the T2 Mac running Omarchy, run the same command both in a Hyprland Wayland session and, if X11 is available, in an X11 session. Resize the tiled window, repeat the keyboard checklist, and test the text field with any installed IME.

  In CI confirm the Ubuntu and Windows jobs compile the shell. Windows does not launch the app in M0.

  Record Wayland, X11, compositor and GPU details and any issues in the spike notes. If GPUI cannot satisfy a keyboard requirement, record the failing case and a proposed fix or alternative before claiming the gate passed.

- [ ] **Step 5: Commit**

  ```sh
  git add .github/workflows/desktop.yml desktop/Cargo.toml desktop/Cargo.lock \
    desktop/crates/lapcraft desktop/crates/lapcraft-ui docs/dev/desktop-spikes.md
  git commit -m "add GPUI shell spike"
  ```

---

### Task 4: Prepare the real 1080p acceptance corpus

**Files:**
- Create: `desktop/acceptance/README.md`
- Create: `desktop/acceptance/corpus.toml`
- Create: `desktop/.test-corpus/` (ignored, local only)

**Interfaces:**
- The local corpus is unpacked under `desktop/.test-corpus/seed-laps-1080p/`.
- `corpus.toml` records `source`, `archive_sha256`, `unpacked_under`, and one `[[clips]]` entry per replay with `lap_id`, `path`, `width`, `height`, `frame_rate`, `codec`, `duration_ms` and `sha256`.

- [ ] **Step 1: Download and verify the public-safe zip**

  The owner uploads the 1080p seed zip to the agreed public GitHub issue. Download it to `desktop/.test-corpus/seed-laps-1080p.zip`. Compute SHA-256 with the platform tool. Confirm the zip was supplied by the owner and contains no real account credentials or non-public personal data.

  If the zip is not yet available, this task is blocked; do not substitute 720p clips.

- [ ] **Step 2: Inspect and record each clip**

  Unpack into `desktop/.test-corpus/seed-laps-1080p/`. Run `ffprobe -v error -show_streams -show_format -of json` on every replay. Confirm at least one clip is 1920x1080, approximately 60 fps and includes a video stream; record actual values rather than assuming 60.000. Record the codec, pixel format, audio presence, duration, frame count if available and the file hash.

  Fill `desktop/acceptance/corpus.toml` with the source location, archive hash and clip rows. Never commit the zip or unpacked clips.

- [ ] **Step 3: Make the missing-corpus state explicit**

  In `desktop/acceptance/README.md`, list what is required, how to restore the corpus, and the rule that later acceptance tests skip with a message naming the missing path when `desktop/.test-corpus` is absent. Do not make ordinary CI depend on the corpus.

- [ ] **Step 4: Verify a path with spaces and non-ASCII characters**

  Copy or link one clip to a path such as `desktop/.test-corpus/lap craft ü 日本語/clip.mp4` and probe it with ffprobe. This copy is for the Task 5 path test and stays ignored.

- [ ] **Step 5: Commit**

  ```sh
  git add desktop/acceptance
  git commit -m "document desktop acceptance corpus"
  ```

---

### Task 5: Prove two-stream 1080p60 playback and audio through GPUI and FFmpeg

**Files:**
- Create: `desktop/crates/lapcraft-media/Cargo.toml`
- Create: `desktop/crates/lapcraft-media/src/lib.rs`
- Create: `desktop/crates/lapcraft-media/src/probe.rs`
- Create: `desktop/crates/lapcraft-media/src/video.rs`
- Create: `desktop/crates/lapcraft-media/src/audio.rs`
- Create: `desktop/crates/lapcraft-ui/examples/media_spike.rs`
- Modify: `desktop/Cargo.toml`
- Modify: `desktop/crates/lapcraft-ui/Cargo.toml`
- Modify: `.github/workflows/desktop.yml` if FFmpeg build dependencies are needed for `cargo check`.

**Interfaces:**
- `lapcraft-media` owns all FFmpeg types and calls. Its public spike surface exposes at least a probe result, a decoder producing timestamped packed frames, and an audio output session. Exact type names may change after this spike; no other crate may import FFmpeg types directly.
- `lapcraft-ui/examples/media_spike.rs` is the only UI code that consumes these types in M0.

- [ ] **Step 1: Choose and record the FFmpeg binding and source**

  Add FFmpeg development libraries to the development machines. Select one maintained Rust FFmpeg binding supported by the FFmpeg releases on macOS and Omarchy. Put all linking and wrapper code in `lapcraft-media`. Record the chosen FFmpeg version, the Rust binding, the license implications and the intended bundled distribution method in the media ADR.

  Do not expose `ffmpeg` or binding types from crate public interfaces consumed by the UI.

- [ ] **Step 2: Implement the probe and path case**

  `probe(path)` returns duration, video dimensions, frame rate if reported, pixel format, codec and optional audio details. It returns a typed error for missing files, unsupported streams and FFmpeg failures.

  Add a Rust test that probes the corpus clip and the non-ASCII path copy when the corpus exists. If the corpus is missing, the test prints `acceptance corpus missing: <path>` and returns. Assert the primary clip is 1920x1080 with a video stream.

- [ ] **Step 3: Build the playback spike**

  `media_spike --primary <path> --reference <path> [--seconds N]` opens the GPUI shell, shows both decoded videos side by side, plays primary audio and keeps the two views on their own media clocks. It supports:
  - Space toggles primary playback.
  - Left and Right seek primary by one second.
  - Comma and Period step primary one frame.
  - R toggles the reference playback.
  - Escape closes.

  Decoding and audio run off the UI thread through bounded channels. Seeks are latest-wins; superseded seek replies are discarded. Use the primary video presentation timestamp as clock and adapt audio output to it rather than starting an independent audio clock.

  Use buffered video presentation through GPUI images for this spike unless another path is required. No native video surface dependency may leak outside `lapcraft-ui` and `lapcraft-platform`.

- [ ] **Step 4: Instrument and measure**

  Print a concise summary to stdout every second and on exit: primary frames presented, reference frames presented, dropped/late frames, decode time p50/p95, frame-upload time p50/p95, seek request-to-frame time, audio underruns, audio buffer depth and estimated audio drift.

  On the M5 Pro and on Omarchy, run with the 1080p corpus clip as primary and reference for at least 60 seconds:
  ```sh
  cargo run -p lapcraft-ui --example media_spike -- \
    --primary ../.test-corpus/seed-laps-1080p/<clip-a> \
    --reference ../.test-corpus/seed-laps-1080p/<clip-a> \
    --seconds 60
  ```
  While it plays, exercise pause, ten rapid seek presses, single-frame stepping and resume. Record all numbers from both machines in `docs/dev/desktop-spikes.md`.

  Pass condition: both views stay real time over the run, rapid seeks leave only the latest target pending, and primary audio remains continuous and audibly aligned. Investigate and record any failure. If software decode misses the pass condition on the T2 machine, test hardware decode and record whether it fixes it without changing timing. A blocked pass condition stops the M0 gate; do not lower it silently.

- [ ] **Step 5: Measure encoding cost**

  On both machines, measure an encode of a representative corpus clip to the default desktop replay preset (1080p HEVC, about 5 Mbps, 0.1 s keyframes, stereo AAC) using the chosen FFmpeg path. Record wall time and whether hardware acceleration was used. This is baseline measurement, not a preset change.

- [ ] **Step 6: Run automated checks**

  ```sh
  cd desktop
  cargo test -p lapcraft-media
  cargo clippy --workspace --all-targets --all-features -- -D warnings
  ```
  Expected: tests pass, or the corpus-dependent test prints the explicit missing-corpus message; clippy passes.

- [ ] **Step 7: Commit**

  ```sh
  git add desktop/Cargo.toml desktop/Cargo.lock desktop/crates/lapcraft-media \
    desktop/crates/lapcraft-ui .github/workflows/desktop.yml docs/dev/desktop-spikes.md
  git commit -m "spike FFmpeg playback in GPUI"
  ```
  Do not force-add ignored corpus files.

---

### Task 6: Prove macOS menu bar, Dock policy, Keychain and non-notarized updates

**Files:**
- Create: `desktop/crates/lapcraft-platform/Cargo.toml`
- Create: `desktop/crates/lapcraft-platform/src/lib.rs`
- Create: `desktop/crates/lapcraft-platform/src/macos.rs`
- Create: `desktop/crates/lapcraft-ui/examples/platform_macos_spike.rs`
- Modify: `desktop/Cargo.toml`

**Interfaces:**
- `lapcraft-platform` exposes macOS functions used by the spike for status-item setup, activation policy, Keychain read/write and update preparation. Signatures are local to the spike and may be refined after this task; the UI must call them instead of AppKit directly.
- The spike app uses the future stable bundle id `io.github.jlai403.lapcraft.preview` with a display name identifying it as a preview or test app.

- [ ] **Step 1: Implement the macOS menu bar and activation policy spike**

  Create a tiny app that installs a menu bar status item showing a state string and menu actions to change state, open the window and quit. Make closing the window keep the process alive while the status item remains. Add a setting toggle that switches between regular and accessory activation policy immediately. Verify the Dock icon and Command-Tab behavior change without restarting.

- [ ] **Step 2: Verify the menu bar and Dock checklist on the M5 Pro**

  With the pointer unused:
  - Set the status to each spike state; confirm the item reflects it.
  - Trigger each menu action by keyboard.
  - Close the window; confirm the item remains and can reopen the window.
  - Toggle Hide from Dock off and on; confirm Dock and Command-Tab membership and that the menu bar item remains.
  - Quit and confirm the process exits.

  Record results and macOS version.

- [ ] **Step 3: Verify Keychain across distinct signed builds**

  In the spike, store and read a dummy credential with the platform credential API, not a plaintext file. Build two app bundles with the same bundle id, using the intended non-notarized signing approach (ad-hoc or a self-signed certificate; test both if needed). Install build A, store the item, quit, install build B over it and read the same item.

  Record whether macOS prompts, denies access or silently allows it. Test after moving the bundle and after deleting and reinstalling it. Do not record the dummy secret itself. If access breaks, record the exact behavior and candidate fixes (stable self-signed identity, user reapproval, or another secure design) for the ADR.

- [ ] **Step 4: Verify a non-notarized update path**

  Evaluate Sparkle 2 with a pinned EdDSA public key and an appcast for a test preview build. Try updating build A to build B without a Developer ID certificate. Also test rejection of a wrong key, wrong channel and older version. If Sparkle cannot update this signing setup, prototype our own verifier and atomic bundle swap: download on a worker, verify channel/version/EdDSA signature and bundle files, keep the old bundle until replacement succeeds, then relaunch. Never leave two partially valid bundles.

  Record the chosen mechanism and reasons. The pass condition is that a signed dummy update can be installed and relaunched from an ad-hoc or self-signed local build, and invalid updates are refused. A test update must be local; no public release is needed in M0.

- [ ] **Step 5: Verify first launch and file dialog**

  Export/archive the test build, move it to `~/Applications`, attach the quarantine attribute to mimic a download and confirm the documented System Settings approval path. Open a native save or open dialog from the app and complete it with the keyboard. Record the exact macOS wording and approval steps for future documentation. Do not disable Gatekeeper globally.

- [ ] **Step 6: Record results and commit**

  Add results to `docs/dev/desktop-spikes.md`; put durable choices in the next free ADR.

  ```sh
  git add desktop/Cargo.toml desktop/Cargo.lock desktop/crates/lapcraft-platform \
    desktop/crates/lapcraft-ui/examples/platform_macos_spike.rs \
    docs/dev/desktop-spikes.md docs/adr
  git commit -m "spike macOS desktop integrations"
  ```

---

### Task 7: Prove Omarchy Wayland integration and Linux self-update

**Files:**
- Create: `desktop/crates/lapcraft-platform/src/linux.rs`
- Create: `desktop/crates/lapcraft-ui/examples/platform_linux_spike.rs`
- Modify: `desktop/crates/lapcraft-platform/src/lib.rs`
- Modify: `.github/workflows/desktop.yml` if extra Linux build packages are needed.

**Interfaces:**
- `lapcraft-platform` exposes the Linux spike operations for a portal file dialog, Secret Service credential read/write, clipboard text and a self-update check/install from a local signed test manifest. UI code calls these functions, not D-Bus or shell commands.
- The build has an explicit update ownership value: self-managed AppImage or external package manager. Only the self-managed path may replace the running application.

- [ ] **Step 1: Test Wayland windowing from the spike**

  Run the GPUI spike on Omarchy under Hyprland. Verify window create/resize/tile, focus, modifier keys, pointer input, menu or popup behavior, frame pacing and clean exit. Confirm `WAYLAND_DISPLAY` selects Wayland and note whether XWayland is involved. If Wayland fails, test X11 and record the limitation as a gate issue.

- [ ] **Step 2: Test portal dialogs, clipboard and credentials**

  Open an XDG desktop portal file chooser from the spike and choose the non-ASCII test file using the keyboard. Confirm the returned path/URI opens a corpus clip. Copy and read back a known test string through the clipboard (and GPUI clipboard if used).

  Store and read a dummy credential through Secret Service on Omarchy. Test a locked or unavailable keyring state if reproducible. Record whether it works and what message the app can show when no service is available. Never fall back to a plaintext file.

- [ ] **Step 3: Test audio output**

  Play a short sine or the primary clip audio through the selected audio output library on Omarchy's PipeWire or PulseAudio setup. Pause, resume, change rate and seek. Confirm no device-selection crash, no stuck stream after pause and audibly aligned output. Record the audio stack and buffer sizes that worked.

- [ ] **Step 4: Test AppImage self-replacement**

  Build a minimal AppImage for the spike. Run it from a writable directory. Serve a local test manifest and a signed dummy update for the same channel. Verify in-app prompt, EdDSA check, wrong-channel refusal, older-version refusal, bad-signature refusal and atomic file replacement with relaunch. Verify an interrupted download leaves the running AppImage untouched. Mark an external-package build and verify it refuses to replace itself and names the package manager.

  Record the exact AppImage runtime and update approach. Do not require a distribution package manager to modify a user-run AppImage.

- [ ] **Step 5: Record results and commit**

  Add results to `docs/dev/desktop-spikes.md`; record durable choices in ADRs.

  ```sh
  git add .github/workflows/desktop.yml desktop/Cargo.toml desktop/Cargo.lock \
    desktop/crates/lapcraft-platform desktop/crates/lapcraft-ui/examples/platform_linux_spike.rs \
    docs/dev/desktop-spikes.md docs/adr
  git commit -m "spike Omarchy desktop integrations"
  ```

---

### Task 8: Close the M0 gate and set measured budgets

**Files:**
- Modify: `/root/.opencode/plan/2026-12-23-lapcraft-desktop-spec.md` (working copy; later promoted to repo docs)
- Modify: `docs/dev/desktop-spikes.md`
- Create/modify: ADRs in `docs/adr/` for GPUI shell, media, platform and conformance decisions
- Create: `desktop/AGENTS.md` or update root `AGENTS.md` with desktop build and test commands once they are stable

**Interfaces:**
- Produces: accepted decisions and measured budgets consumed by every later milestone plan.

- [ ] **Step 1: Review every Review Focus item**

  Check the recorded evidence for all five items at the top of this plan. For each, cite the test or manual run that proves it, or leave the gate open with an explicit blocker.

- [ ] **Step 2: Write the decision records**

  For each unresolved choice from spec section 9, add an ADR with the choice, alternatives, measured evidence and consequences. At minimum record:
  - GPUI version and the decoded-frame presentation path.
  - FFmpeg binding, bundle method, decode/encode baseline and whether hardware acceleration is enabled for M1.
  - macOS status item/activation policy mechanism, credential storage result and update mechanism.
  - Linux portal, credential, audio and AppImage update mechanisms.
  - Numeric responsiveness budgets for both reference machines, taken from the measured runs, not guessed before them.

- [ ] **Step 3: Update the spec from measurements**

  If a spike disproved an assumption, correct the spec before starting M1. Record the exact macOS floor, minimum Linux system assumptions beyond the current baseline, the GPUI feature set, and the budgets. Keep the parity matrix unchanged in M0 except for discovered platform constraints.

- [ ] **Step 4: Run the full M0 automated check**

  ```sh
  cd desktop
  cargo fmt --all --check
  cargo clippy --workspace --all-targets --all-features -- -D warnings
  cargo test --workspace
  cd ../android
  ANDROID_HOME=/opt/android-sdk ./gradlew :core:test --tests '*ConformanceManifestTest' --tests '*ProtocolConformanceTest'
  ```
  Expected: all pass; Windows compile job is green; real-corpus tests either pass or print the documented missing-corpus path.

- [ ] **Step 5: Commit**

  ```sh
  git add docs/adr docs/dev/desktop-spikes.md AGENTS.md desktop/AGENTS.md
  git commit -m "record desktop foundation decisions"
  ```

---

## After the M0 gate

M1 is implemented from a new task plan covering the portable layer:
GT7 protocol and capture state, telemetry and lap record formats, archive
and CSV, clocks, trim plans, track progress and alignment, track
identification, HUD reader and sync, events, profiles and the remaining
conformance suites. M2 through M6 then receive their own plans in the order
in the spec. Each plan starts by reading the current spec, ADRs, parity
matrix and measured budgets.

Do not start M1 until every M0 gate item has evidence and the owner has
reviewed the decision records.
