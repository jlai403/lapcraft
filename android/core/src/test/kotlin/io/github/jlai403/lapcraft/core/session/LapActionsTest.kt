package io.github.jlai403.lapcraft.core.session

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.io.ByteArrayOutputStream
import java.nio.file.Path
import java.util.zip.ZipInputStream

class LapActionsTest {
    @Test
    fun `a fetched lap offers no publish and no edit`() {
        assertEquals(emptySet<LapAction>(), lapActions(LapOrigin.Fetched, null))
        assertEquals(emptySet<LapAction>(), lapActions(LapOrigin.Fetched, PublishedRef("lap-1")))
        assertEquals(emptySet<LapAction>(), lapActions(LapOrigin.Fetched, PublishedRef("lap-1", accountId = "acct-a"), "acct-a"))
    }

    @Test
    fun `an own lap publishes until it is published`() {
        assertEquals(setOf(LapAction.Publish, LapAction.Edit), lapActions(LapOrigin.Captured, null))
        assertEquals(setOf(LapAction.Unpublish, LapAction.Edit), lapActions(LapOrigin.Captured, PublishedRef("lap-1", accountId = "acct-a"), "acct-a"))
        assertEquals(setOf(LapAction.Edit), lapActions(LapOrigin.Captured, PublishedRef("lap-1", accountId = "acct-a"), "acct-b"))
        assertEquals(setOf(LapAction.Edit), lapActions(LapOrigin.Captured, PublishedRef("lap-1", accountId = "acct-a"), null))
    }

    @Test
    fun `a published ref is active only for its account`() {
        val ref = PublishedRef("lap-1", accountId = "acct-a")
        assertTrue(ref.isActiveFor("acct-a"))
        assertFalse(ref.isActiveFor("acct-b"))
        assertFalse(ref.isActiveFor(null))
        assertFalse(PublishedRef("lap-1").isActiveFor("acct-a"))
    }

    @Test
    fun `a fetched lap is written without a clip and is never exported`(@TempDir root: Path) {
        val store = LapStore(root.toFile())
        val telemetry = byteArrayOf(0x47, 0x37, 0x4C, 0x50)
        val record = record("2026-12-11T20:00:00Z")

        assertTrue(store.writeFetched(LapId("lap-fetched"), record, telemetry))
        assertFalse(store.writeFetched(LapId("lap-fetched"), record, telemetry))
        assertFalse(store.hasLap(LapId("lap-clip")))

        val summary = store.summaries().single { it.lapId == LapId("lap-fetched") }
        assertEquals(LapOrigin.Fetched, summary.origin)
        assertEquals(emptySet<LapAction>(), summary.actions)

        store.save(LapId("lap-own"), record("2026-12-11T19:00:00Z"))
        val archive = ByteArrayOutputStream()
        LibraryArchive.export(root.toFile(), listOf(LapId("lap-own"), LapId("lap-fetched")), emptyList(), archive)

        val entries = mutableListOf<String>()
        ZipInputStream(archive.toByteArray().inputStream()).use { zip ->
            while (true) {
                val entry = zip.nextEntry ?: break
                entries += entry.name
                zip.closeEntry()
            }
        }
        assertTrue(entries.any { it.startsWith("library/lap-own/") })
        assertFalse(entries.any { it.startsWith("library/lap-fetched/") })
    }

    private fun record(capturedAt: String) = LapRecord(
        capturedAt = capturedAt,
        lapTimeMs = 95_842,
        trackId = "6e378b",
        trackLabel = "Suzuka Circuit",
        carCode = 3529,
        carName = "Dallara SF23",
        startTickNanos = 0,
        endTickNanos = 95_842_000_000,
        driverPsnId = "driver_one",
        origin = LapOrigin.Captured,
    )
}
