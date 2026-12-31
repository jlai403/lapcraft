package io.github.jlai403.lapcraft.app.replay

import io.github.jlai403.lapcraft.core.hud.HudGlyphReader
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs

class HudTimerReaderTest {
    @Test
    fun `probe positions stay inside the lap and cover it evenly`() {
        val clipDurationMs = 80_000L
        val spanMs = 79_000
        val positions = HudTimerReader.probePositions(clipDurationMs, spanMs, 20)

        assertEquals(20, positions.size)
        assertEquals(positions.sorted(), positions)
        assertTrue(positions.first() >= clipDurationMs - spanMs)
        assertTrue(positions.last() < clipDurationMs)

        val lapStart = clipDurationMs - spanMs
        val quarter = (spanMs / 4).toDouble()
        val counts = IntArray(4)
        for (p in positions) {
            counts[((p - lapStart) / quarter).toInt().coerceAtMost(3)]++
        }
        assertTrue(counts.contentToString(), counts.all { it == 5 })
    }

    @Test
    fun `probe positions clamp when the span exceeds the clip`() {
        val positions = HudTimerReader.probePositions(50_000L, 60_000, 8)
        assertEquals(8, positions.size)
        assertTrue(positions.all { it in 0 until 50_000 })
    }

    @Test
    fun `one probe sits at the middle of the lap`() {
        val clipDurationMs = 80_000L
        val spanMs = 79_000
        val middle = (clipDurationMs - spanMs) + spanMs / 2
        val positions = HudTimerReader.probePositions(clipDurationMs, spanMs, 1)
        assertEquals(1, positions.size)
        assertTrue(abs(positions[0] - middle) <= 1)
    }

    @Test
    fun `merged calibration crops from the union of candidate boxes`() {
        val candidates = listOf(
            calibration(10, 20, 108, 60),
            calibration(14, 18, 120, 62),
            calibration(8, 22, 112, 58),
        )
        val merged = HudTimerReader.mergeCalibration(candidates)

        assertEquals(HudGlyphReader.Box(8, 18, 120, 62), merged.cropBox)
    }

    @Test
    fun `a single calibration keeps its own crop box`() {
        val only = calibration(10, 20, 108, 60)
        val merged = HudTimerReader.mergeCalibration(listOf(only))

        assertEquals(only.box, merged.cropBox)
    }

    @Test
    fun `missing calibration falls back to the whole timer band`() {
        val box = HudTimerReader.cropBoxFor(null)
        val rect = HudGlyphReader.frameRect(box, 1920, 1080)

        assertEquals(HudGlyphReader.Box(691, 172, 1227, 344), rect)
    }

    @Test
    fun `initial probes spread across the whole lap`() {
        val indices = HudTimerReader.initialProbeIndices(20)

        assertEquals(10, indices.size)
        assertEquals(0, indices.first())
        assertEquals(19, indices.last())
        assertEquals(indices.sorted(), indices)
        assertTrue(indices.zipWithNext().all { (a, b) -> a < b })
    }

    @Test
    fun `calibration agrees when boxes and slots stay close`() {
        val candidates = listOf(
            calibration(10, 20, 108, 60),
            calibration(14, 18, 120, 62),
            calibration(8, 22, 112, 58),
        )

        assertTrue(HudTimerReader.calibrationsAgree(candidates))
    }

    @Test
    fun `calibration disagrees when a slot moves too far`() {
        val base = calibration(10, 20, 108, 60)
        val moved = base.copy(
            slots = base.slots.mapIndexed { index, slot ->
                if (index == 4) slot.copy(x1 = slot.x1 + 40) else slot
            },
        )

        assertTrue(!HudTimerReader.calibrationsAgree(listOf(base, base, moved)))
    }

    private fun calibration(x0: Int, y0: Int, x1: Int, y1: Int): HudGlyphReader.Calibration {
        val box = HudGlyphReader.Box(x0, y0, x1, y1)
        return HudGlyphReader.Calibration(box, List(HudGlyphReader.TIMER_CELLS) { box })
    }
}
