# 15: Shared Blood core

**Status:** Accepted for Phase 1; telemetry implemented, HUD pending

## Decision

LapCraft gets one shared Blood workspace at `blood/` for pure logic duplicated
between Android and desktop. It starts with the HUD timer reader and the pure
telemetry pipeline. The Rust desktop shell and the Kotlin Android shell remain,
along with each platform's UDP socket loop, lifecycle code, UI and media stack.

**Implementation note (2026-12-28):** The Blood packages, their tests and the
telemetry session ABI are shared. Desktop Linux x86-64 and Android `arm64-v8a`
delegate protocol, crypto, packet parsing, lap detection, sample buffering,
capture coordination, failure logging and telemetry stats to Blood. Android
packages `arm64-v8a` only and checks the ABI version at load. HUD reader/sync
remains platform-owned pending a wider ABI. The UDP collector loop, heartbeat,
lifecycle and notifications also remain platform-owned. macOS and Windows
desktop keep the native Rust telemetry implementations until the Blood build is
available on those packaging paths.

Blood is pinned per workspace. The initial pin is `0.0.25`, the version used by
the HUD spike.

## Why

The HUD spike showed one Blood package matching Rust output bit for bit on the
conformance corpus, running at 1.01x Rust speed, while cutting the HUD test loop
from 61.5 s (Gradle) and 30.6 s (Cargo) to 6.5 s for the full Blood suite and
20 to 34 ms for check, lint and build. The cost is a pre-alpha compiler and
toolchain, so the pin and an upgrade gate are required.

## Consequences

- Android ships `arm64-v8a` only when it adopts the shared core, because Blood
  currently targets `android-arm64` only. Supporting another ABI needs a Blood
  target or a temporary platform fallback, decided in that change.
- Although direct `pkg/jni` use is blocked by the checker today, each platform
  keeps a thin C boundary. Blood C exports return a nonzero success status, and
  every wrapper treats an unexpected zero or a missing handle as a trap.
- Desktop Linux x86-64 links a static library through a Rust wrapper crate.
  macOS and Windows stay on their existing Rust implementation until the Blood
  build and packaging path supports them.
- The UDP collector loop stays in Kotlin and Rust during Phase 1. Moving it to
  Blood is a separate spike with an on-device Android gate covering
  `SO_REUSEADDR`, stop and restart, and poll latency.
- The API stays TypeScript on Workers. UI and media stay in Compose and GPUI.
- Blood's MIT license and standard library notices enter the desktop and
  Android acknowledgements when the first binary ships with it.
