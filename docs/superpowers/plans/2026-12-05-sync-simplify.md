# Sync Screen Simplification Implementation Plan

**Status:** Shipped in #90, #91 and #92. The checkboxes below are the planning record and were not ticked task by task.

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Reduce the sync screen to three states: a probe grid while auto-sync runs, a start/end frame pair with one frame-stepping ruler when it finishes, and a one-line failure with retry.

**Architecture:** The screen stops using ExoPlayer. Two `MediaMetadataRetriever` stills (start and end) replace the video and the whole playback layer, so the only inputs are the trim strip, one compact frame ruler, and ±1 frame buttons, all of which move the lap start. `HudTimerReader` emits each probe frame as it decodes so the reading state can show a grid, and the result keeps the reads for a review sheet.

**Tech Stack:** Kotlin, Compose, Media3 removed from this screen, MediaMetadataRetriever stills, JUnit 5 in `:core`, Robolectric Compose in `:app`.

**Spec:** `docs/specs/2026-11-10-lapcraft.md` (sync algorithm and sync screen), `DESIGN.md` (sync screen paragraph), `AGENTS.md` (Sync sets the lap start).

## Global Constraints

- The trim end is derived from `lapSpanMs`; only the start is a decision.
- The typed HUD offset is removed everywhere: `SyncOffset`, `parseTimer`, `flipLabel`, `flipTargetMs` and their tests.
- Copy is sentence case, plain words, no em dashes, no curly quotes.
- Telemetry-only. No new dependency.
- Full check before merge: `:core:test :app:testDebugUnitTest :app:lintDebug :app:assembleDebug`.

## Review Focus

- A clip shorter than one lap: the start clamp holds, stills and Save stay valid.
- A failed read: no start, Save disabled, retry reachable, ruler still usable.
- A retry while a probe grid is showing: the old grid clears and the reader restarts without re-copying the source.
- A start at 0 or at the last fitting frame: both stills decode and the strip markers stay visible.
- A 0.5 s keyframe clip: stepping feels acceptable with the 70 ms debounce.

---

### Task 1: Delete the typed offset

**Files:** delete `core/clip/SyncOffset.kt`, `core/src/test/.../SyncOffsetTest.kt`, `app/ui/ImportSyncHelpers.kt`, `app/src/test/.../ImportSyncHelpersTest.kt`; modify `ImportSyncScreen.kt`, `SyncDragStartTest.kt`.

- [ ] Remove the offset state and `resolvedStart`; `draggedLapStartMs` keeps only the clamp.
- [ ] Delete the files and the offset test case.
- [ ] `:core:test :app:testDebugUnitTest` green.

### Task 2: Implied start in core

**Files:** `core/clip/HudSync.kt`, `core/src/test/.../HudSyncTest.kt`.

- [ ] Failing test: a read at 30 000 ms showing 10 000 ms on a 90 s lap with a 91 s span implies the value `clipMs - timerMs * span / lapTime`.
- [ ] Add `HudSync.impliedStartMs(read, lapTimeMs, spanMs): Long` and use it in `vote`.
- [ ] Test green.

### Task 3: Probe frames from the reader

**Files:** `app/replay/HudTimerReader.kt`.

- [ ] Add `data class HudProbe(clipMs: Long, timerMs: Int?, thumb: Bitmap?)`.
- [ ] `sync(...)` gains `onProbe: suspend (HudProbe) -> Unit = {}`.
- [ ] `frameGray` also builds a 192x108 scaled copy when asked; probe loop emits every attempt including null reads.
- [ ] Compile and the existing reader tests stay green.

### Task 4: Still frames

**Files:** create `app/replay/ClipStills.kt`.

- [ ] `ClipStills(file)` with one retriever, `suspend fun frame(ms, width, height): Bitmap?` on a single IO lane, `OPTION_CLOSEST`, `close()`.
- [ ] Compile.

### Task 5: Strip and ruler row

**Files:** `app/ui/ReplayControls.kt`, `app/src/test/.../TrimStripTest.kt`.

- [ ] `TrimStrip` drops `cursorMs` and `onCursorSeek`; tap and drag both set the start.
- [ ] Tests updated; add "a tap sets the start".
- [ ] New `RulerRow`: `−1`, compact `FrameRuler`, `+1`, with the drag base captured on `onScrubStart`.

### Task 6: Rewrite the screen

**Files:** `app/ui/ImportSyncScreen.kt`.

- [ ] Split the source-resolution effect from the auto-sync effect; `Retry auto-sync` bumps `retry`.
- [ ] Remove ExoPlayer, `ScrubSeeker`, playback state, brake jumps, speed, loop.
- [ ] States: `Reading` (loader + `ProbeGrid`), `Hud` (frame pair, result line, `Review probes`, strip, ruler, compression line, Save, override, retry), `Manual`, `Failed`.
- [ ] `FramePair` stills decode behind a 70 ms debounce; `ProbeReviewSheet` lists reads with implied starts.
- [ ] Compression stays one line with inline `Change`.
- [ ] `:app:assembleDebug` green.

### Task 7: Tests

**Files:** `ImportSyncScreenTest.kt`, new `ProbeGridTest.kt`, `SyncDragStartTest.kt`.

- [ ] Rewrite screen tests for the failed state and the compression line; assert the old transport is gone.
- [ ] `ProbeGridTest` renders four probes and asserts four clip-time labels.
- [ ] Focused runs green.

### Task 8: Docs and full check

**Files:** `AGENTS.md`, `DESIGN.md`, `docs/specs/2026-11-10-lapcraft.md`.

- [ ] Rewrite the sync bullets and screen paragraph; drop `SyncOffset` from the file list.
- [ ] Add `FramePair` / `ProbeGrid` component rows and update the `TrimStrip` row.
- [ ] Full check green.
