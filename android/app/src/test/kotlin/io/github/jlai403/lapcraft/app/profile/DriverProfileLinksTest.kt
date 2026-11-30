package io.github.jlai403.lapcraft.app.profile

import org.junit.Assert.assertEquals
import org.junit.Test

class DriverProfileLinksTest {
    @Test
    fun `grid stats home link`() {
        assertEquals("https://gt-gridstats.com", DriverProfileLinks.gridStatsHome)
    }

    @Test
    fun `gran turismo home link`() {
        assertEquals("https://www.gran-turismo.com", DriverProfileLinks.granTurismoHome)
    }
    @Test
    fun `grid stats link uses the player path`() {
        assertEquals(
            "https://gt-gridstats.com/player/skino2024",
            DriverProfileLinks.gridStats("skino2024"),
        )
    }

    @Test
    fun `ids are encoded for a url`() {
        assertEquals(
            "https://gt-gridstats.com/player/a%20b%2Bc",
            DriverProfileLinks.gridStats("a b+c"),
        )
    }
}
