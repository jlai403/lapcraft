# Shared Blood Core Phase 1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship one pinned Blood package set for the HUD reader and pure telemetry pipeline and make desktop and Android consume it without changing product behavior.

**Architecture:** `blood/` holds pure packages `hud` and `telemetry` with a C ABI. A desktop Rust crate links the static library on Linux and macOS. Android Gradle builds an arm64 cdylib plus a C JNI shim and exposes Kotlin delegates. Socket loops, services, UI and media stay in their platform shells. The HUD implementation and its conformance suite come from the R&D spike in commit `eef1bf7` on branch `rnd/blood-hud-spike`.

**Tech Stack:** Blood 0.0.25 (pinned), Rust 2024, Kotlin 2.2.20, Android minSdk 29, NDK 28.2.13676358, Gradle 8.13.

The HUD sources referenced below live in commit `eef1bf7` on the local R&D branch `rnd/blood-hud-spike`. Push that branch or merge its HUD files with this branch before an executor starts.

**Spec:** `docs/specs/2026-12-28-shared-blood-core.md`

## Global Constraints

- Blood compiler is pinned in `blood/workspace.blood` as `toolchain: "0.0.25"`.
- Shared packages declare `caps: []`; only tests receive fixture reads through `test_caps`.
- C exports use nonzero success (`1`); `0` is never success. Handles are thread confined.
- Conformance fixtures under `conformance/` are unchanged and hashed.
- Android ships `arm64-v8a` only once it links Blood. JVM tests use a Linux x64 build of the same packages.
- Desktop Linux x64 and macOS arm64 adopt Blood. Windows keeps the existing Rust implementation behind `cfg`.
- No UDP socket loop, heartbeat, service, notification, Wi-Fi or wake lock behavior moves to Blood in this plan.
- No comments in code. Load `no-comments` and `coding-preferences` before writing code.

## Review Focus

- A Blood trap across C ABI must surface as an error in Rust and Kotlin, never as success or stale output.
- Invalid or stale handles and undersized caller buffers must fail closed and leave outputs unchanged.
- Sample timestamps, duplicate packet IDs, non-monotonic packets and lap count decreases must match the current Kotlin and Rust behavior.
- Capture rejection copy and retention windows must not drift from the existing implementations.
- The Android arm64 restriction and missing native library must fail loudly at startup or install, not degrade silently.

---

### Task 1: Production Blood workspace and HUD promotion

**Files:**
- Create: `blood/workspace.blood`
- Create: `blood/package.lock` (generated)
- Create: `blood/hud/package.blood`
- Create: `blood/hud/glyphs.blood`
- Create: `blood/hud/reader.blood`
- Create: `blood/hud/sync.blood`
- Create: `blood/hud/abi.blood`
- Create: `blood/hud/conformance_tests.blood`
- Create: `blood/ci.sh`

**Interfaces:**
- Produces: `hud` exports with ABI version `HUD_ABI_VERSION = 1`; `lc_hud_new`, `lc_hud_free`, `lc_hud_read`, `lc_hud_read_near`, `lc_hud_format_timer`. Successful calls return `1`; invalid handle or short buffer returns a distinct nonzero refusal or `0` only for unknown failure.

- [ ] **Step 1: Recover the spike sources and tests.**

Run from the repository root:

```sh
git show eef1bf7:rnd/blood-hud/hud/glyphs.blood > /dev/null
git show eef1bf7:rnd/blood-hud/hud/reader.blood > /dev/null
git show eef1bf7:rnd/blood-hud/hud/sync.blood > /dev/null
git show eef1bf7:rnd/blood-hud/hud/abi.blood > /dev/null
git show eef1bf7:rnd/blood-hud/hud/conformance_tests.blood > /dev/null
```

Copy those five files and `package.blood` into `blood/hud/`, adjust fixture paths to `../conformance/...` (from the `blood/` workspace root), and create `blood/workspace.blood`:

```blood
Workspace {
    members: ["hud"]
    toolchain: "0.0.25"
}
```

- [ ] **Step 2: Fix the ABI status convention.**

In `blood/hud/abi.blood`, change every export to return nonzero success instead of `0`. `lc_hud_new` returns `0` only on failure. `lc_hud_read` and `lc_hud_read_near` return `1` on success, `2` when no read is available, `3` for invalid handle and `4` for an internal trap fallback. `lc_hud_free` returns `1` when freed or already zero, `2` for an invalid handle. `lc_hud_format_timer` returns the byte length (at least 1) or `-1` when the buffer is too small. Add `lc_hud_abi_version() -> u64` returning `1`.

- [ ] **Step 3: Verify tests.**

Run: `cd blood && BLOOD_TOOLCHAIN_AUTO=1 ~/.blood/bin/blood pkg lock && BLOOD_TOOLCHAIN_AUTO=1 ~/.blood/bin/blood test`
Expected: 10 tests pass, including 720p conformance, calibrated 1080p reads and `hud-sync.json`.

Run: `cd blood && BLOOD_TOOLCHAIN_AUTO=1 ~/.blood/bin/blood check && BLOOD_TOOLCHAIN_AUTO=1 ~/.blood/bin/blood lint`
Expected: check passes, 0 lint findings.

- [ ] **Step 4: Add `blood/ci.sh` covering manifest hash verification, `pkg lock --offline`, check, lint and test.**

- [ ] **Step 5: Commit.**

```bash
git add blood docs/adr/0015-shared-blood-core.md docs/specs/2026-12-28-shared-blood-core.md docs/superpowers/plans/2026-12-28-shared-blood-core.md
git commit -m "feat(blood): add shared workspace and hud package"
```

### Task 2: Telemetry protocol package

**Files:**
- Modify: `blood/workspace.blood` members
- Create: `blood/telemetry/package.blood`
- Create: `blood/telemetry/model.blood`
- Create: `blood/telemetry/salsa20.blood`
- Create: `blood/telemetry/protocol.blood`
- Create: `blood/telemetry/decoder.blood`
- Create: `blood/telemetry/failure_log.blood`
- Create: `blood/telemetry/protocol_tests.blood`

**Interfaces:**
- Produces: `Sample`, `DecodeResult` (`Success(Sample)` or `Invalid(str)`), `Gt7Protocol`, `decrypt(bytes: [u8]) -> Option<Vec<u8>>`, `decode(bytes: [u8], received_at_nanos: i64) -> DecodeResult`, `DecodeFailureLog`.
- Produces: `Sample` fields matching `desktop/crates/lapcraft-domain/src/model.rs` and `android/core/.../model/Sample.kt`, including optional steering and `current_lap_time_ms = 0`.

- [ ] **Step 1: Port Salsa20 and protocol from the Rust reference.**

Keep the four packet formats, key, magic, sizes, XOR constants, preferred-size ordering, `unsupported-size:<n>` and `decrypt-or-magic` reason strings exactly.

- [ ] **Step 2: Port the packet parser.**

Read little-endian floats, ints and shorts at the same offsets. Truncate or fail exactly where the platform reference does. Preserve steering absence for short packets and non-finite angles.

- [ ] **Step 3: Add tests.**

Use `conformance/protocol/packet-a-basic.json` and assert every expected field, including float bit patterns and steering absence. Port the Kotlin `Gt7Protocol` and `Gt7Crypto` tests and the Rust `protocol.rs` tests. Include a malformed/short datagram test and a wrong-magic test.

- [ ] **Step 4: Run Blood tests and lint.**

Run: `cd blood && BLOOD_TOOLCHAIN_AUTO=1 ~/.blood/bin/blood test && BLOOD_TOOLCHAIN_AUTO=1 ~/.blood/bin/blood lint`
Expected: all tests pass, 0 lint findings.

- [ ] **Step 5: Commit.**

```bash
git add blood
git commit -m "feat(blood): add telemetry protocol package"
```

### Task 3: Lap detection, capture state and statistics

**Files:**
- Create: `blood/telemetry/lap.blood`
- Create: `blood/telemetry/capture.blood`
- Create: `blood/telemetry/stats.blood`
- Create: `blood/telemetry/lap_tests.blood`
- Create: `blood/telemetry/abi.blood`
- Modify: `blood/telemetry/package.blood` for `ffi` symbols and exports
- Modify: `blood/ci.sh`

**Interfaces:**
- Produces: `LapDetector`, `LapBoundary`, `CurrentLap`, `SampleBuffer`, `CaptureCoordinator`, `CaptureDecision` (`Keep`, `Save { boundary, samples }`, `Rejected(str)`), `TelemetryStats`.
- Produces: C exports `lc_tel_abi_version`, `lc_tel_new`, `lc_tel_free`, `lc_tel_request_capture`, `lc_tel_cancel_capture`, `lc_tel_disconnect`, `lc_tel_datagram`, `lc_tel_on_boundary`, `lc_tel_copy_samples`, `lc_tel_status`, following the ABI rules in the spec.

- [ ] **Step 1: Port lap detection and buffer.**

Match duplicate packet id rejection, non-increasing timestamp rejection, initial mid-lap state, lap count decrease, boundary calculation, reported vs measured time source, 2,000 ms tolerance and 10,000 to 1,800,000 ms range. Port retention and coverage rules from both existing implementations.

- [ ] **Step 2: Port coordinator as a decision API.**

`on_boundary` returns `Keep`, `Save` with owned samples, or `Rejected` with the current reason string. Saving and settings stay platform-owned. `on_disconnect` clears the buffer and resets a capturing state to idle.

- [ ] **Step 3: Port stats and failure log.**

One-second packet window, cumulative accepted and decode error counters, and the five-entry decode failure log behavior.

- [ ] **Step 4: Add tests and C ABI.**

Port `LapDetectorTest`, `LapCaptureCoordinatorTest`, `LapSampleBufferTest` and any stats tests. Add ABI tests for success status `1`, invalid handle refusal, undersized sample copy buffer, zero free and stale double free refusal.

- [ ] **Step 5: Run Blood checks and commit.**

Run: `cd blood && BLOOD_TOOLCHAIN_AUTO=1 ~/.blood/bin/blood check && BLOOD_TOOLCHAIN_AUTO=1 ~/.blood/bin/blood lint && BLOOD_TOOLCHAIN_AUTO=1 ~/.blood/bin/blood test`
Expected: all pass.

```bash
git add blood
git commit -m "feat(blood): add telemetry lap and capture core"
```

### Task 4: Desktop Rust adapter and adoption

**Files:**
- Create: `desktop/crates/lapcraft-blood/Cargo.toml`
- Create: `desktop/crates/lapcraft-blood/build.rs`
- Create: `desktop/crates/lapcraft-blood/src/lib.rs`
- Modify: `desktop/Cargo.toml` members and `desktop/Cargo.lock`
- Modify: `desktop/crates/lapcraft-domain/Cargo.toml`
- Modify: `desktop/crates/lapcraft-domain/src/hud/*`
- Modify: `desktop/crates/lapcraft-domain/src/protocol.rs`, `lap.rs`, `capture.rs`
- Modify: `desktop/crates/lapcraft-domain/src/lib.rs`
- Add: `desktop/scripts/install-blood.sh` if no shared setup exists

**Interfaces:**
- Produces: safe Rust wrappers preserving current `lapcraft_domain` public functions and types. `build.rs` invokes Blood with `--emit staticlib` for `linux-x64` and `macos-arm64`.
- Consumes: Blood C ABI from Tasks 1 to 3.

- [ ] **Step 1: Add the Blood wrapper crate and build script.**

The build script checks Blood availability, invokes `BLOOD_TOOLCHAIN_AUTO=1 blood build` with an explicit entry and output path under Cargo `OUT_DIR`, links the static library, and fails the build on a wrong or missing toolchain. Set `cargo:rerun-if-changed` on `blood/` sources and lockfile.

- [ ] **Step 2: Wrap HUD and telemetry APIs safely.**

Safe wrappers expose equivalent Rust types and functions, convert strings and slices, check ABI version, and map unexpected zero or trap codes into `Result`/panic with a clear message as the current API expects. Rust tests use the same public functions as before.

- [ ] **Step 3: Delegate `lapcraft-domain` on Unix targets.**

On Linux and macOS, `hud`, `protocol`, `lap` and `capture` delegate to `lapcraft-blood`. Keep Windows implementations under `cfg(windows)`. Keep `lapcraft-domain` public signatures stable so `lapcraft-app` and `lapcraft-ui` compile without changes.

- [ ] **Step 4: Verify desktop.**

Run:

```sh
cd desktop && cargo test -p lapcraft-domain -p lapcraft-app
```

Expected: all existing tests pass, including HUD conformance, protocol fixture, lap capture and app tests. Record HUD benchmark ratio against the prior commit; it must stay within 2x.

- [ ] **Step 5: Commit.**

```bash
git add desktop
git commit -m "feat(desktop): use shared blood core"
```

### Task 5: Android native build and JNI bridge

**Files:**
- Create: `blood/jni/jni_shim.c`
- Create: `android/blood.gradle.kts` or Gradle tasks in `android/app/build.gradle.kts`
- Modify: `android/app/build.gradle.kts` for `abiFilters += "arm64-v8a"` and native packaging
- Create: `android/app/src/main/cpp/` only if shim sources live with the app
- Modify: CI workflow files that build Android

**Interfaces:**
- Produces: packaged `liblapcraft_blood.so` (arm64) and `liblapcraft_blood_jni.so`, plus a host Linux x64 `liblapcraft_blood.so` for JVM unit tests.
- Produces: JNI functions for HUD engine and telemetry session C ABI.

- [ ] **Step 1: Write the C JNI shim.**

The shim copies `byte[]` inputs, calls only the Blood C ABI, packs primitive outputs and strings, and maps Blood status codes. It contains no protocol math or state. Use nonzero Blood success status consistently.

- [ ] **Step 2: Add Gradle Blood tasks.**

Compile Blood `--target android-arm64 --emit cdylib` with NDK 28.2.13676358, compile the shim for `aarch64-linux-android29`, link with `$ORIGIN` runpath, and copy both libraries into the packaged jniLibs directory. Add a host `linux-x64` cdylib task for JVM tests. Make clean builds fail if the Blood toolchain or NDK is missing.

- [ ] **Step 3: Prove packaging.**

Run:

```sh
cd android && ANDROID_HOME=/opt/android-sdk ./gradlew :core:test :community:test :app:testDebugUnitTest :app:lintDebug :app:assembleDebug
```

Expected: all green; inspect the debug APK with `unzip -l` and confirm both arm64 libraries are present and no other ABI directories are packaged.

- [ ] **Step 4: Verify on an arm64 device or emulator.**

Install the debug APK, start telemetry or load a fixture frame, and confirm the app loads both native libraries without `UnsatisfiedLinkError`. Record the device or emulator image in the commit message.

- [ ] **Step 5: Commit.**

```bash
git add blood/jni android .github
git commit -m "feat(android): build blood core for arm64"
```

### Task 6: Android Kotlin delegates and duplicate removal

**Files:**
- Modify: `android/core/src/main/kotlin/io/github/jlai403/lapcraft/core/hud/HudGlyphReader.kt`
- Modify: `android/core/src/main/kotlin/io/github/jlai403/lapcraft/core/hud/HudGlyphs.kt`
- Modify: `android/core/src/main/kotlin/io/github/jlai403/lapcraft/core/clip/HudSync.kt`
- Modify: `android/core/src/main/kotlin/io/github/jlai403/lapcraft/core/protocol/Gt7Crypto.kt`, `Gt7Decoder.kt`, `PacketAParser.kt`, `Gt7Protocol.kt`, `DecodeFailureLog.kt`
- Modify: `android/core/src/main/kotlin/io/github/jlai403/lapcraft/core/lap/LapDetector.kt`
- Modify: `android/core/src/main/kotlin/io/github/jlai403/lapcraft/core/capture/LapSampleBuffer.kt`, `LapCaptureCoordinator.kt`
- Modify: `android/app/src/main/kotlin/io/github/jlai403/lapcraft/app/service/TelemetryStats.kt`
- Modify: affected tests under `android/core/src/test` and `android/app/src/test`
- Modify: `android/app/build.gradle.kts` for host test library path

**Interfaces:**
- Consumes: JNI shim from Task 5.
- Produces: existing Kotlin class names and public functions backed by Blood; mappings between Kotlin `Sample`, `LapBoundary`, lists and C ABI structs/buffers.

- [ ] **Step 1: Add Kotlin JNI declarations and mapping helpers.**

Load the native library from the packaged arm64 directory in the app and the host Linux x64 build in JVM tests. Check ABI version at class load. Keep public Kotlin APIs unchanged for UI callers.

- [ ] **Step 2: Replace algorithm bodies with delegates.**

Keep model/data classes where app code needs them. Replace HUD reader math, sync math, crypto, parser, detector, buffer, coordinator and stats internals with Blood calls. The socket loop in `UdpTelemetrySource` remains the current Kotlin loop.

- [ ] **Step 3: Move logic tests.**

Remove or shrink Kotlin tests that only duplicate Blood package tests. Keep adapter tests that prove mapping, boundary conditions and ABI error propagation. Ensure JVM unit tests load the host library. Delete `TestPacketFactory` with the protocol tests and remove the BouncyCastle dependency from `android/core/build.gradle.kts`; packet fixtures are produced in Blood tests.

- [ ] **Step 4: Run the Android suite and commit.**

Run: `cd android && ANDROID_HOME=/opt/android-sdk ./gradlew :core:test :community:test :app:testDebugUnitTest :app:lintDebug :app:assembleDebug`
Expected: all green.

```bash
git add android
git commit -m "feat(android): delegate core logic to blood"
```

### Task 7: CI, notices and final verification

**Files:**
- Modify: `.github/workflows/*` for Blood toolchain setup, cache and Android NDK
- Modify: `THIRD_PARTY_NOTICES.md` and Android/desktop acknowledgements source
- Modify: `AGENTS.md` module list and commands
- Modify: `blood/ci.sh`

- [ ] **Step 1: Add Blood setup to CI.**

Install the pinned toolchain with checksum-verified installer, cache `~/.blood` and `~/.cache/blood`, install NDK 28.2.13676358 for Android jobs, and run `blood/ci.sh` plus both platform suites. Fail jobs if the toolchain is absent.

- [ ] **Step 2: Add license notices.**

Add the Blood MIT notice and any bundled standard-library notices to the desktop bundle notices and Android acknowledgements.

- [ ] **Step 3: Update AGENTS.md.**

Document the `blood/` workspace, pinned toolchain, commands to build and test it, Android arm64 requirement and the wrapper crates. Keep the existing module list ordering style.

- [ ] **Step 4: Run full verification from a clean state.**

Run:

```sh
cd blood && BLOOD_TOOLCHAIN_AUTO=1 ~/.blood/bin/blood check && BLOOD_TOOLCHAIN_AUTO=1 ~/.blood/bin/blood lint && BLOOD_TOOLCHAIN_AUTO=1 ~/.blood/bin/blood test
cd ../desktop && cargo test -p lapcraft-domain -p lapcraft-app
cd ../android && ANDROID_HOME=/opt/android-sdk ./gradlew :core:test :community:test :app:testDebugUnitTest :app:lintDebug :app:assembleDebug
```

Expected: all pass, manifest hashes verified, no Rust or Kotlin duplicate implementation remains on Linux or Android.

- [ ] **Step 5: Record measurements and recommendation.**

Record Blood test loop timings, HUD parity and benchmark ratio, APK size delta and build time in the pull request description. Note any deviation from the spec for review.

- [ ] **Step 6: Commit.**

```bash
git add .github THIRD_PARTY_NOTICES.md AGENTS.md blood
git commit -m "chore(ci): wire shared blood core"
```
