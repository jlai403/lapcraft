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
        assertEquals(17L, TrimTicks.snapMs(20, frames))
        assertEquals(0L, TrimTicks.snapMs(10, frames))
        assertEquals(16_500L, TrimTicks.snapMs(16_500, null))
    }

    @Test
    fun `a full lap must fit after the start`() {
        assertEquals(85_000L, TrimTicks.clampStartMs(95_000, 15_000, 100_000))
        assertEquals(0L, TrimTicks.clampStartMs(-500, 15_000, 100_000))
        assertEquals(0L, TrimTicks.clampStartMs(5_000, 15_000, 10_000))
    }

    @Test
    fun `markers stay inside the rounded ends`() {
        assertEquals(4f, TrimTicks.insetX(0f, 320f, 4f))
        assertEquals(316f, TrimTicks.insetX(320f, 320f, 4f))
        assertEquals(160f, TrimTicks.insetX(160f, 320f, 4f))
    }

    @Test
    fun `density scaled spacing keeps a long clip legible`() {
        // 8 px on a 3x screen is 2.7 dp: the px call is the bug, the dp call is the contract.
        assertEquals(5_000L, TrimTicks.intervalMs(600_000, 1080f))
        assertEquals(15_000L, TrimTicks.intervalMs(600_000, 1080f, 24f))
    }
}
