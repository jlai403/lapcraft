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
