package io.github.jlai403.lapcraft.app.replay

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
}
