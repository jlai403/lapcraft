package io.github.jlai403.lapcraft.community.links

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Test

class PublishLinkTest {
    @Test
    fun `takes the id out of a link or a raw id`() {
        assertEquals("lap-1234abcd-0000", extractLapId("https://lapcraft.jlai.ca/l/lap-1234abcd-0000"))
        assertEquals("lap-1234abcd-0000", extractLapId("  lap-1234abcd-0000  "))
    }

    @Test
    fun `refuses traversal and blank input`() {
        assertNull(extractLapId(""))
        assertNull(extractLapId("../lap-1234abcd-0000"))
        assertNull(extractLapId("https://example.com/../etc"))
    }
}
