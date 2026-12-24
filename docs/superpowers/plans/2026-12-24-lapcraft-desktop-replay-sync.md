# LapCraft desktop replay import and HUD sync implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add local replay clip import, HUD auto-sync, trim and save to the desktop app with Android parity for RS-1 to RS-7.

**Architecture:** Extend `lapcraft-domain` with the pure clip clock, trim and HUD glyph reader rules ported from Android `:core`. Extend `lapcraft-media` with FFmpeg probing, frame extraction, trim remux and profile transcode. Extend `lapcraft-storage` for pending source and atomic replay attachment. `lapcraft-app` runs replay jobs off the UI thread, and `lapcraft-ui` adds the sync screen and replay actions.

**Tech Stack:** Rust 2024, GPUI 0.3.0, `ffmpeg-next` 9.1.0, pinned FFmpeg 7.1.x with H.264, HEVC and AAC encoders, shared `conformance/` fixtures.

**Spec:** `docs/specs/2026-12-23-lapcraft-desktop.md`

**Parity matrix:** `docs/specs/2026-12-23-lapcraft-desktop-parity.md`

## Global Constraints

- No comments in new code.
- No Android app behavior changes; Android edits are limited to tests, fixtures and shared asset checks.
- No replay playback, compare, community, accounts, updates or open-with in this slice.
- All FFmpeg access stays inside `lapcraft-media`.
- Background replay work never blocks the GPUI foreground.
- Real acceptance clips stay ignored; public-safe fixtures only.
- UI copy and docs avoid em dashes and curly quotes.

## Review Focus

- Importing an unreadable or non-video file must fail clearly and never disturb an attached replay.
- Replacing a replay must keep the old clip usable when copy, sync, trim or compaction fails.
- A pending `source.mp4` left by a crash must reopen in the sync screen.
- A clip shorter than the lap or a manual start that runs past the clip must keep Save disabled.
- Long clips and cancelling a save must leave no half-written `replay.mp4` and must clean temporary files.

---

### Task 1: Shared HUD corpus and replay conformance fixtures

**Files:**
- Move: `android/core/src/test/resources/hud/*` to `conformance/hud/`
- Move: `android/core/src/test/resources/hud1080/*` to `conformance/hud1080/`
- Create: `conformance/hud/atlas.bin` copied from `android/core/src/main/resources/hud/atlas.bin`
- Create: `conformance/replay/*.json`
- Create: `android/core/src/test/kotlin/io/github/jlai403/lapcraft/core/clip/ReplayConformanceWriteTest.kt`
- Modify: `android/core/src/test/kotlin/io/github/jlai403/lapcraft/core/hud/HudGlyphReaderTest.kt`
- Modify: `conformance/manifest.json`, `conformance/README.md`
- Test: `desktop/crates/lapcraft-conformance/src/lib.rs`

**Interfaces:**
- Fixtures load by manifest id with `lapcraft_conformance::fixture_bytes`.
- Android `:core:test` reads HUD frames from the shared resource root already configured in `android/core/build.gradle.kts`.

- [ ] Move HUD test images and JSON into `conformance/hud` and `conformance/hud1080`.
- [ ] Add a test comparing `/hud/atlas.bin` in Android main resources with `conformance/hud/atlas.bin`.
- [ ] Add `ReplayConformanceWriteTest` guarded by `LAPCRAFT_WRITE_CONFORMANCE` that writes clip-rule, HUD-sync and profile vectors from the Android implementation.
- [ ] Add manifest entries and README notes for the new fixtures.
- [ ] Run Android `:core:test` and `cargo test -p lapcraft-conformance --offline`.

### Task 2: Clip math domain port

**Files:**
- Create: `desktop/crates/lapcraft-domain/src/clip/{mod.rs,clock.rs,timeline.rs,trim.rs,progress.rs}`
- Modify: `desktop/crates/lapcraft-domain/src/lib.rs`
- Test: `desktop/crates/lapcraft-domain/tests/clip_conformance.rs`

**Interfaces:**
- `LapClock` with `for_trimmed_lap`, `for_lap_start`, `telemetry_ms`, `lap_ms`, `clip_ms`, `clip_at_lap_ms`, `trim_in_ms`, `trim_out_ms`.
- `FrameTimeline::of(&[i64])`, `index_at`, `frame_start_us`, `frame_at`, `mid_us`, `target_us`.
- `TrimRange`, `trim_plan_for_sync`, `TrimTail`, `trim_ticks::{interval_ms,x_at,time_at,snap_ms,clamp_start_ms}`, `SyncCheck`, `sync_check`.
- `TrackProgress` table and `percent_at`, `time_at_percent`.

- [ ] Write conformance tests consuming `conformance/replay/clip-rules.json`.
- [ ] Port the functions from Android `core/clip` with matching rounding and clamping.
- [ ] Run `cargo test -p lapcraft-domain --offline`.

### Task 3: HUD glyph reader and sync domain port

**Files:**
- Create: `desktop/crates/lapcraft-domain/src/hud/{mod.rs,glyphs.rs,reader.rs,sync.rs}`
- Modify: `desktop/crates/lapcraft-domain/src/lib.rs`
- Test: `desktop/crates/lapcraft-domain/tests/hud_conformance.rs`

**Interfaces:**
- `HudGlyphs::from_bytes`, `class_count`, `index_of`, `scores`.
- `HudGlyphReader::{Box, Calibration, Prepared, Read, prepare, calibrate, read, read_near, frame_rect, format_timer, cell_blocks}`.
- `HudSync::{implied_start_ms, keyframe_probes, fit, vote}` and `HudRead`, `HudFit`, `HudVote`.
- `probe_positions(clip_duration_ms, span_ms, count)`.

- [ ] Write tests over `conformance/hud` and `conformance/hud1080` matching Android tolerances.
- [ ] Port the atlas parser, band extraction, blur, segmentation, normalization and scan loop.
- [ ] Run `cargo test -p lapcraft-domain --offline`.

### Task 4: Replay profiles, settings and estimates

**Files:**
- Create: `desktop/crates/lapcraft-formats/src/replay.rs`
- Modify: `desktop/crates/lapcraft-formats/src/lib.rs`
- Modify: `desktop/crates/lapcraft-storage/src/settings.rs`
- Test: `desktop/crates/lapcraft-formats/tests/replay_profiles.rs`

**Interfaces:**
- Enums `ReplayPreset`, `ReplayKeyframes`, `ReplayAudio`, `ReplayResolution`, `ReplayCodec` with Android values and labels.
- `ReplayProfile`, `replay_profile(...)`, `preset_caption`, `estimate_replay_bytes`, `estimated_original_bytes`.
- Persisted settings fields for replay defaults with Android defaults.

- [ ] Add conformance tests for profile fields, captions and estimates.
- [ ] Add settings serialization tests and sanitization.
- [ ] Run `cargo test -p lapcraft-formats -p lapcraft-storage --offline`.

### Task 5: Media clip probing and frame extraction

**Files:**
- Create: `desktop/crates/lapcraft-media/src/frame.rs`
- Create: `desktop/crates/lapcraft-media/src/timeline.rs`
- Modify: `desktop/crates/lapcraft-media/src/lib.rs`
- Test: `desktop/crates/lapcraft-media/tests/replay_media.rs`

**Interfaces:**
- `probe_clip(path) -> ClipProbe { duration_ms, frame_duration_us }`
- `frame_times_us(path)`, `keyframe_times_ms(path)`
- `extract_frame(path, clip_ms, max_width, max_height, exact: bool) -> Option<DecodedFrame>` with RGBA bytes, dimensions and timestamp
- `extract_hud_probe(path, clip_ms, sync_only, cal_box) -> HudProbeFrame` returning gray/width/height, 320x180 RGBA thumb and timer crop

- [ ] Add tests against existing fixtures for duration, keyframes, frame timeline, exact and sync frames and crops.
- [ ] Implement with FFmpeg seek and decode, converting to the shared 1920x1080 read limit and 320x180 thumbs.
- [ ] Run `cargo test -p lapcraft-media --offline`.

### Task 6: Trim remux and profile transcode

**Files:**
- Create: `desktop/crates/lapcraft-media/src/trim.rs`
- Create: `desktop/crates/lapcraft-media/src/transcode.rs`
- Modify: `desktop/crates/lapcraft-media/src/lib.rs`
- Test: `desktop/crates/lapcraft-media/tests/replay_media.rs`

**Interfaces:**
- `trim_remux(source, output, TrimRange, cancel) -> Result<TrimOutput, MediaError>` where `TrimOutput` carries the keyframe lead-in milliseconds and B-frame guard behavior.
- `transcode(source, output, TranscodeProfile, progress: impl FnMut(f32), cancel)` with codec, resolution fit, bitrate, keyframe interval, stereo/mono/remove audio and AAC bitrate.
- Typed errors: source missing, no video, no keyframe, sample too large, muxer unsupported, no space, swap failed, cancelled.

- [ ] Test seeking to keyframes, start offset calculation, tail guard, duration and stream properties with probe.
- [ ] Test H.264, HEVC, resolution scaling, mono and removed audio outputs.
- [ ] Run `cargo test -p lapcraft-media --offline`.

### Task 7: Replay storage transitions

**Files:**
- Modify: `desktop/crates/lapcraft-storage/src/store.rs`
- Test: `desktop/crates/lapcraft-storage/tests/store.rs`

**Interfaces:**
- `copy_source(id, source: &Path) -> Result<PathBuf, LapError>` atomic copy into `source.mp4` without touching `replay.mp4`.
- `discard_source(id) -> Result<bool, LapError>`.
- `attach_trimmed_clip(id, trimmed: &Path, lead_in_ms: i32) -> Result<Option<LapRecord>, LapError>` atomic swap, reset offset, remove source, delete superseded clip and scrub artifacts.
- `recover_replay_artifacts(id)` removes stale temporary files and restores a backup when `replay.mp4` is missing.

- [ ] Port tests for replacement, interrupted swap, pending resume, discard and artifact cleanup.
- [ ] Run `cargo test -p lapcraft-storage --offline`.

### Task 8: Replay jobs and HUD sync orchestration

**Files:**
- Create: `desktop/crates/lapcraft-app/src/replay.rs`
- Modify: `desktop/crates/lapcraft-app/src/lib.rs`
- Modify: `desktop/crates/lapcraft-app/Cargo.toml`
- Test: `desktop/crates/lapcraft-app/tests/replay.rs`

**Interfaces:**
- `ReplayJobKind::{ImportSource, AutoSync, SaveClip}`, `ReplayEvent`, `ReplayHandle` with cancel.
- `start_import(lap_id, source, store, config)`, `resume_sync(lap_id, store, config)`, `save_clip(lap_id, range, profile, store)`.
- `HudSyncRunner` using `lapcraft-media` frames and domain reader returning probes, start, reads, completion.

- [ ] Test source copy rejection, pending resume, auto-sync on shared HUD frames via a fake frame provider, save success and failure preserving the old replay.
- [ ] Run `cargo test -p lapcraft-app --offline`.

### Task 9: UI sync screen and replay actions

**Files:**
- Split `desktop/crates/lapcraft-ui/src/app.rs` into a module directory before adding the screen.
- Create: `desktop/crates/lapcraft-ui/src/app/replay_view.rs`
- Modify: `desktop/crates/lapcraft-ui/src/app.rs` or module files, `input.rs`
- Test: `desktop/crates/lapcraft-ui/src/app.rs` UI tests

**Interfaces:**
- Library and Player actions: Add replay, Replace replay, Resume sync, Discard clip, Remove replay.
- Sync screen with reading progress, probe grid, start and end stills, scan summary, trim strip, Review frames, manual mode and frame ruler, quality section with live estimates, Save clip enabled only when valid, Retry, Discard confirmation.
- Native path picker and file drop routing.
- Command palette entries, shortcuts scoped out of text input.

- [ ] Add state and UI tests for valid save gating, quality estimates, manual start clamping, review overlay, confirmations and keyboard actions.
- [ ] Render decoded frames and thumbs via GPUI images.
- [ ] Run `cargo test -p lapcraft-ui --offline`.

### Task 10: FFmpeg bundling and preview packaging

**Files:**
- Modify: `desktop/crates/lapcraft-app/Cargo.toml`, `desktop/crates/lapcraft-media/Cargo.toml`, `desktop/scripts/package-macos.sh`
- Modify: `.github/workflows/desktop.yml`, `.github/workflows/desktop-package.yml`
- Modify: `docs/adr/0013-desktop-media-stack.md`, `THIRD_PARTY_NOTICES.md`, packaging notices

**Interfaces:**
- Release app links `lapcraft-media`.
- macOS package bundles pinned FFmpeg 7.1.x arm64 libraries in `Contents/Frameworks`, rewrites install names, signs and includes licenses and source offer.
- CI macOS tests install FFmpeg with x264, x265 and AAC.

- [ ] Prove arm64 package build and launch on the M5 Pro.
- [ ] Update `FIRST-RUN.txt` work and not-in-build lists.

### Task 11: Owner acceptance

- [ ] Import an Android library archive with a lap.
- [ ] Add a real PS5 replay in Original, Balanced and Compact modes.
- [ ] Verify auto-sync, manual fallback, review frames, discard, replace and remove.
- [ ] Verify a failed or short clip keeps the old replay and disables save.
