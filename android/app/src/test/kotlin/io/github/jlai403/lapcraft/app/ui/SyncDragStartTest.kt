package io.github.jlai403.lapcraft.app.ui

import org.junit.Assert.assertEquals
import org.junit.Test

class SyncDragStartTest {
    @Test
    fun `a typed offset moves the saved start with the drag`() {
        assertEquals(400L, draggedLapStartMs(0, 400, 20_000, 60_000))
    }

    @Test
    fun `the drag cannot ask for more than the clip holds`() {
        assertEquals(40_400L, draggedLapStartMs(50_000, 400, 20_000, 60_000))
    }

    @Test
    fun `a clipping start without a range still carries the offset`() {
        assertEquals(1_400L, draggedLapStartMs(1_000, 400, null, 60_000))
    }
}
