# Shared Blood core product and technical spec

**Status:** v0.1, binding for Phase 1; telemetry core implemented, HUD delegation pending

**Implementation status:** The `blood/hud` and `blood/telemetry` packages and
their tests are implemented. Desktop Linux x86-64 and Android arm64 delegate
Salsa20, protocol decode, lap detection, sample buffering, capture coordination,
the failure log and telemetry stats to Blood through thin adapters. Android uses
one Blood session per telemetry source and packages `arm64-v8a` only. HUD
reader/sync remains platform-owned because its prepare, calibrate, glyph and
sync APIs still need a wider ABI. macOS, Windows and other desktop ABIs keep the
native Rust telemetry implementations for now, and the UDP collector loop,
heartbeat, lifecycle and notifications remain platform-owned.
**Date:** 2026-12-28
**Scope:** shared Blood packages and their desktop and Android adapters
**Companions:** `docs/adr/0015-shared-blood-core.md`,
`docs/superpowers/plans/2026-12-28-shared-blood-core.md`

This spec defines the shared Blood core. The Android product spec
(`docs/specs/2026-11-10-lapcraft.md`), desktop spec
(`docs/specs/2026-12-23-lapcraft-desktop.md`), community architecture
(`docs/specs/2026-12-11-community-architecture.md`), `GLOSSARY.md`, `DESIGN.md`
and the ADRs remain authoritative for product behavior and vocabulary. If this
spec conflicts with them on shared behavior, they win. Where it defines package
boundaries, ABI rules or build integration, this spec wins.

## 1. Summary

One Blood workspace at `blood/` owns pure logic that Android and desktop
currently duplicate. Phase 1 contains two packages:

- `hud`: the timer glyph atlas, frame reader and HUD sync math ported during
  the HUD spike.
- `telemetry`: the GT7 datagram decrypt and parse pipeline, lap detection,
  capture buffer and coordinator, and packet statistics.

Desktop and Android keep thin platform adapters and their existing shells.
Desktop keeps Rust, GPUI, FFmpeg, audio and its capture thread. Android keeps
Kotlin, Compose, Media3, the foreground service, Wi-Fi and wake locks, the
notification and its capture coroutines. Both keep their existing UDP socket
loop in Phase 1.

Blood becomes the single authority for the logic it owns. The duplicate Kotlin
and Rust implementations are removed from the build once parity tests pass.

## 2. Goals and non-goals

Phase 1 goals:

- One implementation of the HUD reader and telemetry pipeline, consumed by
  Android and desktop.
- Byte-for-byte preservation of outward behavior unless a platform difference
  is documented here.
- A reproducible Blood build in local development and CI with a pinned
  toolchain.
- A measurable agent loop: `blood check`, `blood lint` and `blood test` cover
  the shared logic, and platform suites cover only adapters and shells.

Non-goals for Phase 1:

- Moving UDP socket collection, heartbeat timers, foreign-peer filtering, or
  packet-rate publication into Blood. That is a separate spike.
- UI, media, storage and file formats, library archives, track identification,
  replay sync, community, API, web or site.
- Replacing packet Salsa20 with `std.crypto`. GT7 packet obfuscation is not a
  security boundary; no secrets use it.
- Windows desktop adoption. Blood has no staticlib output for Windows today.
- Changing product behavior, copy, analytics or the community contract.

## 3. Workspace and packages

```
blood/
  workspace.blood       Workspace with toolchain pin and members
  package.lock          Locked fetched packages
  hud/                  Timer glyph atlas, reader, sync, conformance tests
  telemetry/            Protocol, lap detection, capture state, stats
  jni/                  Shared C JNI shim sources
  ci.sh                 Check, lint, test, manifest verification
```

- `blood/workspace.blood` pins `toolchain: "0.0.25"`. Compiler upgrades are
  separate changes that rerun every Blood test and both platform suites.
- Both packages declare `caps: []`. Tests get only the capabilities they need
  through `test_caps` (for example `.Fs` for conformance fixtures).
- `hud` depends on `image` only for its tests. `telemetry` has no fetched
  runtime dependencies.
- `blood/package.lock` is committed. CI runs `blood pkg lock --offline` and
  fails on drift.
- Licenses: Blood and its packages are MIT. The desktop bundle and Android
  acknowledgements gain the Blood notice and standard-library notices when the
  first binary with linked Blood code ships.

## 4. Shared behavior

### 4.1 HUD

The `hud` package is the spike package promoted without behavior change:

- Atlas parser, glyph scoring, timer formatting.
- Grayscale conversion, band preprocessing, timer box search, cell
  segmentation and normalization, hole counting, cell blocks, scoring, timer
  scan, `read`, `read_near`, `calibrate`, `frame_rect`, and HUD sync math
  (`implied_start_ms`, `keyframe_probes`, `fit`, `vote`, `probe_positions`).
- Constants stay exact: upscale 4, blur radius 12, mask threshold 30, diff
  scale 80, 8 timer cells, 40 x 48 cells, 3 px slot margin, 20 ms alternate gap.
- Conformance tests assert the same tolerances as the Kotlin and Rust suites on
  `conformance/hud`, `conformance/hud1080`, and `conformance/replay/hud-sync.json`.

### 4.2 Telemetry protocol

The `telemetry` package ports the current Kotlin and Rust protocol behavior:

- GT7 key `Simulator Interface Packet GT7 v`, magic `0x47375330`, packet sizes
  296, 316, 344 and 368 bytes, formats A, B, Tilde and C with their Salsa20
  XOR constants `0xDEADBEAF`, `0xDEADBEEF`, `0x55FABB4F` and `0xDEADBEEF`.
- Salsa20 implemented in Blood. The Rust 72-line implementation is the
  reference; BouncyCastle leaves Android when the Kotlin protocol copy is
  removed.
- Decrypt tries the format matching the datagram length first, then the others,
  and checks the decrypted magic. Failure reasons keep the current strings
  `unsupported-size:<n>` and `decrypt-or-magic`.
- The packet parser reads exactly the current offsets and types for speed,
  throttle, brake, gear, RPM, position, lap count, best and last lap time,
  flags, car code, fuel, tyre temperatures, packet id and optional steering.
  Steering is `None` when the packet is too short or the angle is non-finite;
  otherwise it is radians divided by pi, clamped to `[-1, 1]`.
- `Sample` carries `time_nanos` supplied by the caller. The shared core never
  reads a clock.

### 4.3 Lap detection, capture and statistics

- `LapDetector` keeps the current duplicate packet id rejection, non-increasing
  timestamp rejection, initial mid-lap state, lap count decrease reset, lap
  count increase boundary with reported time preferred, measured fallback, the
  2,000 ms span tolerance and the 10,000 to 1,800,000 ms plausible range.
- `SampleBuffer` keeps samples for at most 15 minutes, tracks coverage of a
  boundary, filters a boundary's sample window with the pre-roll, trims before
  a cut and clears on disconnect.
- `CaptureCoordinator` exposes request, cancel, on sample, on boundary and on
  disconnect. Saving is returned as a decision instead of calling a platform
  callback: `Keep` when not capturing, `Save { boundary, samples }` when the
  capture is complete, or `Rejected` when the lap started before connection or
  the buffer does not cover it. Callers keep the current save, reject copy
  ("Lap started before the app connected"), pre-roll and retention values.
- Packet statistics keep the one-second rolling packet count and the cumulative
  accepted packet and decode error counts used by the Android and desktop
  status displays.

## 5. Platform boundaries

### 5.1 C ABI rules

Every exported function follows these rules:

- Success is a nonzero status (`1`). `0` means a trap, missing symbol or
  unclassified failure and must never be treated as success. Other nonzero
  values name a specific refusal such as invalid argument, no timer, no
  capture or short buffer.
- Exports never trap across the boundary. Platform wrappers check the status
  value and, where available on the target, `blood_last_trap_code()` on the
  same thread after an unexpected zero.
- Structs are `@repr(C)` with fixed-width fields. Strings cross only as UTF-8
  bytes into caller-owned buffers with explicit capacity; no pointer or view
  escapes a call.
- Opaque session handles are `u64` values created by an explicit constructor
  and released by an explicit free. Zero is always invalid. Handles are thread
  confined: callers use one handle per thread and serialize calls to it. The
  core holds no global mutable state.
- Input slices are borrowed for the call only and are never retained.
- Each package exports a constant ABI version; wrappers check it at startup and
  fail closed on mismatch.

HUD exports keep the spike surface with the corrected status convention:
engine create and free, `read`, `read_near`, format timer and version.

Telemetry exports a session handle owning detector, buffer, coordinator and
stats:

- create and free, request capture, cancel capture, disconnect.
- feed datagram `(bytes, received_at_nanos)` returning a status plus parsed
  sample and decode failure reason.
- boundary handling returning `keep`, `save` or `rejected`, with a separate
  call to copy buffered samples into a caller buffer after a `save` decision.
- read status snapshot: connected age input is platform-owned; Blood returns
  packet counts, decode errors, raw and foreign counts are platform-owned, and
  the latest sample plus current lap state are returned by value.

The socket loop, address resolution, 100 ms heartbeat, 33740 bind, foreign IP
filter, 10 Hz publication and all diagnostics text remain in the platform
layer in Phase 1.

### 5.2 Desktop adapter

- New crate `desktop/crates/lapcraft-blood` owns Blood builds and FFI.
- A `build.rs` builds the pinned Blood package for the host target
  (`linux-x64` or `macos-arm64`) as a static library and links it into the
  crate. Platform scripting maps Cargo targets to Blood targets.
- Safe wrappers expose HUD and telemetry types to `lapcraft-domain`; domain
  modules (`hud`, `protocol`, `lap`, `capture`) delegate to the wrapper while
  keeping their existing public Rust API so UI, app and tests do not change.
- Linux and macOS are required adoption targets. Windows keeps the current
  Rust implementation behind `cfg` until Blood or packaging supports it.
- Desktop CI installs the pinned Blood toolchain and caches `~/.blood` and
  `~/.cache/blood`. A missing or wrong toolchain fails the build; no silent
  fallback to the old Rust logic on Linux or macOS.

### 5.3 Android adapter

- Blood builds as an `android-arm64` cdylib with the pinned NDK (28.2.13676358
  in Phase 1). A Gradle task invokes the Blood build and compiles the C JNI
  shim against it, then packages the result under `jniLibs/arm64-v8a`.
- The app restricts packaged ABIs to `arm64-v8a` when it adopts the shared
  core. The consequence is documented in release notes. Emulator-based
  instrumented tests need an arm64 image.
- The JNI shim only copies Java byte arrays and primitive arguments, calls the
  Blood C ABI and packs results. It contains no protocol, math or state rules.
- Kotlin adapters keep the existing package and class names where app code
  depends on them (`HudGlyphReader`, `Gt7Decoder`, `LapDetector`, capture
  coordinator, stats) and delegate to Blood. Kotlin models stay plain classes
  mapped at the boundary.
- JVM unit tests need native code: Gradle also builds a Linux x64 Blood cdylib
  for the unit test JVM. Instrumented tests run against the packaged arm64
  library.
- Departures from the current Android socket loop are out of scope. Android
  keeps `reuseAddress = true`, its 500 ms receive timeout and separate
  heartbeat coroutine; desktop keeps its nonblocking 4 ms loop.

## 6. Testing and acceptance

Blood package tests:

- HUD conformance and sync fixtures, plus spike unit tests, all green.
- Protocol decrypt and parse against `conformance/protocol/packet-a-basic.json`
  and ported packet format and parser tests.
- Ported LapDetector, SampleBuffer, CaptureCoordinator and TelemetryStats tests
  from the Kotlin and Rust suites.
- Manifest hash verification for every fixture used.

Desktop acceptance:

- `cargo test` for `lapcraft-domain`, `lapcraft-app` and conformance suites
  passes with the Rust copies removed or gated to Windows only.
- HUD parity remains exact on the conformance corpus and read performance stays
  within 2x the old Rust implementation on the same machine.
- A clean checkout on Linux x64 and macOS arm64 builds without a system Blood
  installation after the setup script runs.

Android acceptance:

- `:core:test`, `:app:testDebugUnitTest`, `:app:lintDebug` and
  `:app:assembleDebug` pass, with the full command from `AGENTS.md`.
- The debug APK contains the Blood arm64 library and JNI shim, loads both, and
  reads a fixture frame and decodes a fixture datagram on an arm64 device or
  emulator.
- The Kotlin logic unit tests move to Blood tests; Kotlin keeps only mapping
  and adapter tests.
- No new socket, service, permission or analytics behavior.

Rollback is a normal revert of the adoption commit for the affected platform;
the Blood package tests remain independently runnable.

## 7. Phases

1. Phase 1 (this plan): production workspace, HUD promotion, telemetry
   protocol/lap/capture/stats, desktop and Android adapters, duplicate removal,
   CI and notices.
2. Phase 2: further pure modules one package at a time with its own spec and
   plan, starting with clip trim math and record formats.
3. Separate spike: move the UDP collector loop into Blood, gated on on-device
   Android proof of bind, receive, heartbeat, stop and restart, poll latency
   and reuse-address behavior.
4. No planned change to the API, web app, site, Android UI or desktop UI.
