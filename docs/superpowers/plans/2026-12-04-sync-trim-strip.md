# Sync Trim Strip Implementation Plan

**Status:** Shipped in #89. The checkboxes below are the planning record and were not ticked task by task.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a whole-clip tick strip above the sync footer so the lap start can be dragged on a frame-exact marker instead of typed or stepped to.

**Architecture:** Three pieces. Pure math in `core/clip/TrimTicks.kt` (tick interval, ms to x, frame snapping, start clamping) so the arithmetic is unit-testable. A `TrimStrip` Canvas composable in `ui/ReplayControls.kt` that draws the clip as ticks with one draggable start marker and a derived, read-only out marker. Wiring in `ImportSyncScreen` that gates the strip on a finished auto-sync and routes a drag through the existing `ScrubSeeker`.

**Tech Stack:** Kotlin, Jetpack Compose Canvas plus `pointerInput`, JUnit 5 in `:core`, Robolectric plus `createComposeRule` in `:app`.

**Spec:** `docs/specs/2026-11-10-lapcraft.md` (sync screen, lines 71 to 74 and 193 to 198), `DESIGN.md` (frame ruler row, sync footer paragraph at line 198), `AGENTS.md` (Sync sets the lap start).

## Global Constraints

- The trim end is derived, never edited: `LapClock.forLapStart(start, lapTimeMs, lapSpanMs)` owns `trimOutMs`, and `SyncValidator` rejects a save whose end is not on the line. The out marker is drawn muted and installs no grab zone.
- The strip is dead until auto-sync finishes: `Reading` and `Idle` keep it dimmed and install no pointer input.
- Frame-exactness comes from `FrameTimeline` and `TrimPlan`'s rounding, `(frameAt(ms * 1_000) + 500) / 1_000`. No new snapping rule.
- Copy is sentence case, plain words, no em dashes, no curly quotes.
- Telemetry-only. No new dependency, no thumbnail cache, no `LapStore` change.
- Seeks keep at most one in flight and go through `ScrubSeeker`.

## Review Focus

- A clip shorter than one lap after the start: the start must stop at `durationMs - spanMs`; the drag can never ask for a lap that does not fit.
- A start at 0 ms or at the last frame: the marker must stay grabbable inside the strip and never draw at a negative or overflowing width.
- A drag that begins on the out marker: it must scrub the cursor, never move the start.
- Auto-sync still reading, or failed with no start: the strip must not accept a start change at all.
- A 5 s clip and a 10 minute clip: tick spacing stays legible and the start marker stays reachable at both widths.

---

### Task 1: Trim tick math in core

**Files:**
- Create: `android/core/src/main/kotlin/io/github/jlai403/lapcraft/core/clip/TrimTicks.kt`
- Test: `android/core/src/test/kotlin/io/github/jlai403/lapcraft/core/clip/TrimTicksTest.kt`

**Interfaces:**
- Consumes: `FrameTimeline.frameAt(us: Long): Long` from `core/clip/FrameTimeline.kt`.
- Produces:
  - `object TrimTicks`
  - `fun intervalMs(durationMs: Long, widthPx: Float, minSpacingPx: Float = 8f): Long`
  - `fun xAt(ms: Long, durationMs: Long, widthPx: Float): Float`
  - `fun timeAt(x: Float, durationMs: Long, widthPx: Float): Long`
  - `fun snapMs(ms: Long, frames: FrameTimeline?): Long`
  - `fun clampStartMs(ms: Long, spanMs: Long, durationMs: Long): Long`
  - `val INTERVALS_MS: LongArray`

- [ ] **Step 1: Create the branch**

```bash
git switch -c feat/sync-trim-strip
```

- [ ] **Step 2: Write the failing tests**

```kotlin
package io.github.jlai403.lapcraft.core.clip

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test

class TrimTicksTest {
    @Test
    fun `interval grows with clip length`() {
        assertEquals(500L, TrimTicks.intervalMs(20_000, 360f))
        assertEquals(2_000L, TrimTicks.intervalMs(90_000, 360f))
        assertEquals(15_000L, TrimTicks.intervalMs(600_000, 360f))
    }

    @Test
    fun `a zero width or duration still yields a usable interval`() {
        assertEquals(1_000L, TrimTicks.intervalMs(0, 360f))
        assertEquals(1_000L, TrimTicks.intervalMs(90_000, 0f))
    }

    @Test
    fun `time and x round trip and clamp`() {
        assertEquals(180f, TrimTicks.xAt(45_000, 90_000, 360f))
        assertEquals(45_000L, TrimTicks.timeAt(180f, 90_000, 360f))
        assertEquals(0f, TrimTicks.xAt(-5_000, 90_000, 360f))
        assertEquals(360f, TrimTicks.xAt(200_000, 90_000, 360f))
        assertEquals(0L, TrimTicks.timeAt(-40f, 90_000, 360f))
        assertEquals(90_000L, TrimTicks.timeAt(500f, 90_000, 360f))
    }

    @Test
    fun `snapping lands on a real frame`() {
        val frames = FrameTimeline.of(longArrayOf(0, 16_683, 33_366))!!
        assertEquals(17L, TrimTicks.snapMs(16_500, frames))
        assertEquals(0L, TrimTicks.snapMs(0, frames))
        assertEquals(16_500L, TrimTicks.snapMs(16_500, null))
    }

    @Test
    fun `a full lap must fit after the start`() {
        assertEquals(85_000L, TrimTicks.clampStartMs(95_000, 15_000, 100_000))
        assertEquals(0L, TrimTicks.clampStartMs(-500, 15_000, 100_000))
        assertEquals(0L, TrimTicks.clampStartMs(5_000, 15_000, 10_000))
    }
}
```

- [ ] **Step 3: Run the tests to verify they fail**

```sh
cd android && ANDROID_HOME=/opt/android-sdk ./gradlew :core:test --tests '*TrimTicksTest'
```

Expected: compilation failure, `TrimTicks` unresolved.

- [ ] **Step 4: Implement `TrimTicks`**

`intervalMs` walks `INTERVALS_MS = longArrayOf(500, 1_000, 2_000, 5_000, 10_000, 15_000, 30_000, 60_000)` and returns the first interval whose `widthPx * interval / durationMs` reaches `minSpacingPx`, falling back to the last entry. `durationMs <= 0` or `widthPx <= 0` returns `1_000`. `xAt` and `timeAt` scale linearly and clamp to `0..durationMs` / `0..widthPx`. `snapMs` is `frames?.let { (it.frameAt(ms * 1_000) + 500) / 1_000 } ?: ms`. `clampStartMs` is `ms.coerceIn(0L, (durationMs - spanMs).coerceAtLeast(0L))`.

- [ ] **Step 5: Run the tests to verify they pass**

```sh
cd android && ANDROID_HOME=/opt/android-sdk ./gradlew :core:test --tests '*TrimTicksTest'
```

Expected: PASS, five tests.

- [ ] **Step 6: Commit**

```bash
git add android/core/src/main/kotlin/io/github/jlai403/lapcraft/core/clip/TrimTicks.kt \
        android/core/src/test/kotlin/io/github/jlai403/lapcraft/core/clip/TrimTicksTest.kt
git commit -m "feat(trim): add tick strip math"
```

---

### Task 2: TrimStrip composable

**Files:**
- Modify: `android/app/src/main/kotlin/io/github/jlai403/lapcraft/app/ui/ReplayControls.kt` (add below `FrameRuler`, which ends at line 795)
- Test: `android/app/src/test/kotlin/io/github/jlai403/lapcraft/app/ui/TrimStripTest.kt`

**Interfaces:**
- Consumes: `TrimTicks` from Task 1, `FrameTimeline`, `LapCraftTheme`, `Hairline`, `MaterialTheme.colorScheme`.
- Produces:

```kotlin
@Composable
internal fun TrimStrip(
    durationMs: Long,
    startMs: Long?,
    endMs: Long?,
    cursorMs: Long,
    frames: FrameTimeline?,
    enabled: Boolean,
    hapticsEnabled: Boolean,
    onCursorSeek: (Long) -> Unit,
    onStartChange: (Long) -> Unit,
    modifier: Modifier = Modifier,
)
```

- [ ] **Step 1: Write the failing tests**

```kotlin
package io.github.jlai403.lapcraft.app.ui

import androidx.compose.foundation.layout.width
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeRight
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import android.app.Application
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class TrimStripTest {
    @get:Rule
    val compose = createComposeRule()

    private fun strip(
        enabled: Boolean = true,
        startMs: Long? = 10_000,
        onCursorSeek: (Long) -> Unit = {},
        onStartChange: (Long) -> Unit = {},
    ) {
        compose.setContent {
            LapCraftTheme {
                TrimStrip(
                    durationMs = 60_000,
                    startMs = startMs,
                    endMs = startMs?.plus(20_000),
                    cursorMs = 12_000,
                    frames = null,
                    enabled = enabled,
                    hapticsEnabled = false,
                    onCursorSeek = onCursorSeek,
                    onStartChange = onStartChange,
                    modifier = Modifier.width(320.dp),
                )
            }
        }
    }

    @Test
    fun `strip names itself for accessibility`() {
        strip()
        compose.onNodeWithTag("trim-strip").assertExists()
        compose.onNodeWithContentDescription("Clip trim").assertExists()
    }

    @Test
    fun `a drag away from the start marker moves the cursor`() {
        var seeks = 0
        strip(onCursorSeek = { seeks++ })
        compose.onNodeWithTag("trim-strip").performTouchInput { swipeRight() }
        assertTrue(seeks > 0)
    }

    @Test
    fun `a disabled strip ignores touches`() {
        var seeks = 0
        var starts = 0
        strip(enabled = false, onCursorSeek = { seeks++ }, onStartChange = { starts++ })
        compose.onNodeWithTag("trim-strip").performTouchInput { swipeRight() }
        assertEquals(0, seeks)
        assertEquals(0, starts)
    }

    @Test
    fun `a strip with no start reports no start change`() {
        var starts = 0
        strip(startMs = null, onStartChange = { starts++ })
        compose.onNodeWithTag("trim-strip").performTouchInput { swipeRight() }
        assertEquals(0, starts)
    }
}
```

- [ ] **Step 2: Run the tests to verify they fail**

```sh
cd android && ANDROID_HOME=/opt/android-sdk ./gradlew :app:testDebugUnitTest --tests '*TrimStripTest'
```

Expected: compilation failure, `TrimStrip` unresolved.

- [ ] **Step 3: Implement `TrimStrip`**

Drawing, 36 dp tall, `Modifier.fillMaxWidth().height(36.dp).clip(RoundedCornerShape(12.dp)).background(surfaceVariant.copy(alpha = 0.35f))`, alpha 0.5 when disabled:

- Baseline hairline across the middle in `tickColor.copy(alpha = 0.5f)`.
- Ticks from `TrimTicks.intervalMs(durationMs, size.width)` at `TrimTicks.xAt`; major every fifth tick, height 12 dp minor and 18 dp major, 1 dp wide. Label a major with `formatRulerLabel` only when the major spacing is at least 28 dp.
- Selection when `startMs != null && endMs != null`: 3 dp accent bar from start x to out x at the baseline, start marker 2 dp wide and the full strip height, out marker 2 dp and 14 dp tall in `onSurfaceVariant.copy(alpha = 0.7f)`.
- Cursor: 1 dp tick at `cursorMs`, muted.

Gestures, one `pointerInput(enabled, durationMs, startMs)` using `awaitEachGesture` and `awaitFirstDown(requireUnconsumed = false)`:

- Grab the start marker when `startMs != null` and the down x is within 12 dp of its x. The out marker has no grab zone.
- Track the gesture manually: on movement past `viewConfiguration.touchSlop` mark it a drag; on release before that, call `onCursorSeek(TrimTicks.snapMs(TrimTicks.timeAt(upX, durationMs, width), frames))`.
- Start drag: `onStartChange(TrimTicks.clampStartMs(TrimTicks.snapMs(TrimTicks.timeAt(x, durationMs, width), frames), endMs - startMs, durationMs))` on every frame the x maps to a new value.
- Cursor drag: same snap and `onCursorSeek`.
- Haptic `HapticFeedbackType.TextHandleMove` per snapped frame change when `hapticsEnabled`.
- When `!enabled`, return from `pointerInput` before `awaitEachGesture`.

Semantics: `contentDescription = "Clip trim"`, `testTag("trim-strip")`, `progressBarRangeInfo` from the cursor, and `setProgress` calling `onCursorSeek`.

- [ ] **Step 4: Run the tests to verify they pass**

```sh
cd android && ANDROID_HOME=/opt/android-sdk ./gradlew :app:testDebugUnitTest --tests '*TrimStripTest'
```

Expected: PASS, four tests.

- [ ] **Step 5: Commit**

```bash
git add android/app/src/main/kotlin/io/github/jlai403/lapcraft/app/ui/ReplayControls.kt \
        android/app/src/test/kotlin/io/github/jlai403/lapcraft/app/ui/TrimStripTest.kt
git commit -m "feat(trim): add the clip tick strip"
```

---

### Task 3: Wire the strip into the sync screen

**Files:**
- Modify: `android/app/src/main/kotlin/io/github/jlai403/lapcraft/app/ui/ImportSyncScreen.kt` (strip above `PlaybackFooter` at line 488; `AutoSync` at line 911)
- Test: `android/app/src/test/kotlin/io/github/jlai403/lapcraft/app/ui/TrimStripGateTest.kt`, `android/app/src/test/kotlin/io/github/jlai403/lapcraft/app/ui/ImportSyncScreenTest.kt`

**Interfaces:**
- Consumes: `TrimStrip` from Task 2; `AutoSync` states `Idle`, `Reading`, `Hud(HudSyncResult)`, `Failed`, `Manual`; `HudSyncResult(startMs: Long, inliers: Int, total: Int, rmsMs: Double = 0.0, reads: List<HudRead> = emptyList(), keyframes: Boolean = false)`.
- Produces:
  - `AutoSync` changes from `private sealed interface` to `internal sealed interface` (same file, line 911).
  - `internal fun trimStripEnabled(state: AutoSync): Boolean` in `ImportSyncScreen.kt`.

- [ ] **Step 1: Write the failing gate test**

```kotlin
package io.github.jlai403.lapcraft.app.ui

import io.github.jlai403.lapcraft.app.replay.HudSyncResult
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TrimStripGateTest {
    @Test
    fun `only a finished auto-sync unlocks the strip`() {
        assertFalse(trimStripEnabled(AutoSync.Idle))
        assertFalse(trimStripEnabled(AutoSync.Reading))
        assertTrue(trimStripEnabled(AutoSync.Failed))
        assertTrue(trimStripEnabled(AutoSync.Manual))
        assertTrue(trimStripEnabled(AutoSync.Hud(HudSyncResult(startMs = 0L, inliers = 3, total = 3))))
    }
}
```

- [ ] **Step 2: Run it to verify it fails**

```sh
cd android && ANDROID_HOME=/opt/android-sdk ./gradlew :app:testDebugUnitTest --tests '*TrimStripGateTest'
```

Expected: compilation failure, `trimStripEnabled` and `AutoSync` unresolved.

- [ ] **Step 3: Implement the gate and the wiring**

```kotlin
internal fun trimStripEnabled(state: AutoSync): Boolean =
    state is AutoSync.Hud || state is AutoSync.Manual || state is AutoSync.Failed
```

Change `AutoSync` to `internal sealed interface`.

Insert above `PlaybackFooter` inside the `if (durationMs > 0)` block:

```kotlin
TrimStrip(
    durationMs = durationMs,
    startMs = range?.startMs,
    endMs = range?.endMs,
    cursorMs = displayedMs,
    frames = frameTimeline,
    enabled = trimStripEnabled(autoSync),
    hapticsEnabled = hapticsEnabled,
    onCursorSeek = { target ->
        scrubTargetMs = target
        scrubSeeker.submit(target)
    },
    onStartChange = { target ->
        if (autoSync !is AutoSync.Manual) autoSync = AutoSync.Manual
        lapStartMs = target
        scrubTargetMs = target
        scrubSeeker.submit(target)
    },
    modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp),
)
```

- [ ] **Step 4: Extend the screen test**

In `ImportSyncScreenTest`, inside `attached replay hides the attach card`, after the wait on `Saving replaces the current replay. Discard keeps it.`, add:

```kotlin
compose.onNodeWithTag("trim-strip").assertExists()
```

- [ ] **Step 5: Run the tests to verify they pass**

```sh
cd android && ANDROID_HOME=/opt/android-sdk ./gradlew :app:testDebugUnitTest --tests '*TrimStripGateTest' --tests '*ImportSyncScreenTest'
```

Expected: PASS.

- [ ] **Step 6: Check the sync screen still builds and the layout is not clipped**

```sh
cd android && ANDROID_HOME=/opt/android-sdk ./gradlew :app:assembleDebug
```

Install on the smallest available device and open a lap's `Sync clip` screen. The transport row at the bottom of the footer must be fully visible, and the strip must sit between the copy and the footer with no overlap. If it clips, drop the strip to 28 dp and remove the vertical padding before touching anything else.

- [ ] **Step 7: Commit**

```bash
git add android/app/src/main/kotlin/io/github/jlai403/lapcraft/app/ui/ImportSyncScreen.kt \
        android/app/src/test/kotlin/io/github/jlai403/lapcraft/app/ui/TrimStripGateTest.kt \
        android/app/src/test/kotlin/io/github/jlai403/lapcraft/app/ui/ImportSyncScreenTest.kt
git commit -m "feat(sync): drag the lap start on the clip strip"
```

---

### Task 4: Docs and full verification

**Files:**
- Modify: `AGENTS.md` (Sync sets the lap start paragraph)
- Modify: `DESIGN.md` (component table and the sync footer paragraph at line 198)
- Modify: `docs/specs/2026-11-10-lapcraft.md` (line 195)

**Interfaces:**
- Consumes: behaviour from Tasks 1 to 3.
- Produces: documentation only.

- [ ] **Step 1: Update `AGENTS.md`**

Add to the Sync paragraph: the sync screen carries a whole-clip tick strip above the footer. Dragging its start marker snaps to frames, seeks the player, and switches auto-sync to manual. The out marker is derived from the lap span and never draggable, and the strip is inert while auto-sync reads or has not started.

- [ ] **Step 2: Update `DESIGN.md`**

Add a `TrimStrip` row to the component table: 36 dp surface strip above the sync footer, one tick per interval chosen from the clip length, accent selection bar, draggable start marker, muted derived out marker, tap to seek, drag to scrub. Extend the sync footer sentence at line 198 with one sentence naming the strip.

- [ ] **Step 3: Update the spec**

Rewrite line 195 to name the trim strip: the sync screen's frame ruler spans the whole clip, and a trim strip above the footer shows the whole clip with a draggable start marker and a derived out marker.

- [ ] **Step 4: Run the full check**

```sh
cd android && ANDROID_HOME=/opt/android-sdk ./gradlew :core:test :app:testDebugUnitTest :app:lintDebug :app:assembleDebug
```

Expected: BUILD SUCCESSFUL, no lint errors.

- [ ] **Step 5: Commit**

```bash
git add AGENTS.md DESIGN.md docs/specs/2026-11-10-lapcraft.md
git commit -m "docs: document the sync trim strip"
```
