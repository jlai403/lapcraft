package io.github.jlai403.lapcraft.community.publish

import io.github.jlai403.lapcraft.community.api.AccountProfile
import io.github.jlai403.lapcraft.community.api.BoardPage
import io.github.jlai403.lapcraft.community.api.BoardSort
import io.github.jlai403.lapcraft.community.api.ClipPart
import io.github.jlai403.lapcraft.community.api.ClipTicket
import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.community.api.CommunityVisibility
import io.github.jlai403.lapcraft.community.api.FetchedLap
import io.github.jlai403.lapcraft.community.api.PublishedLap
import io.github.jlai403.lapcraft.core.events.EventKind
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapRecord
import io.github.jlai403.lapcraft.core.session.LapStore
import kotlinx.coroutines.runBlocking
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.io.File
import java.nio.file.Path

class PublishLapTest {
    @Test
    fun `publishes a captured lap and stores the server reference`(@TempDir root: Path) {
        val store = store(root, "lap-1")
        val api = FakeApi()

        val result = runBlocking { PublishLap(store, api).publish(LapId("lap-1"), listed = true) }

        assertTrue(result is CommunityOutcome.Ok<*>)
        val report = (result as CommunityOutcome.Ok<PublishReport>).value
        assertEquals(CommunityVisibility.Listed, report.visibility)
        assertNull(report.demotedBy)
        assertEquals("listed", store.load(LapId("lap-1"))?.published?.visibility)
    }

    @Test
    fun `falls back to unlisted when a listed gate refuses`(@TempDir root: Path) {
        val store = store(root, "lap-2")
        val api = FakeApi().apply { listedRefusal = "driver_required_for_listing" }

        val result = runBlocking { PublishLap(store, api).publish(LapId("lap-2"), listed = true) }

        assertTrue(result is CommunityOutcome.Ok<*>)
        val report = (result as CommunityOutcome.Ok<PublishReport>).value
        assertEquals(CommunityVisibility.Unlisted, report.visibility)
        assertEquals("driver_required_for_listing", report.demotedBy)
        assertEquals("unlisted", store.load(LapId("lap-2"))?.published?.visibility)
    }

    @Test
    fun `a rejected upload leaves the lap unpublished`(@TempDir root: Path) {
        val store = store(root, "lap-3")
        val api = FakeApi().apply { uploadRefusal = "bad_magic" }

        val result = runBlocking { PublishLap(store, api).publish(LapId("lap-3"), listed = true) }

        assertEquals(CommunityOutcome.Refused("bad_magic"), result)
        assertNull(store.load(LapId("lap-3"))?.published)
    }

    @Test
    fun `a fetched lap is not the account's to publish`(@TempDir root: Path) {
        val store = store(root, "lap-4", origin = LapOrigin.Fetched)

        val result = runBlocking { PublishLap(store, FakeApi()).publish(LapId("lap-4"), listed = true) }

        assertEquals(CommunityOutcome.Refused("forbidden"), result)
    }

    private fun store(root: Path, id: String, origin: LapOrigin = LapOrigin.Captured): LapStore {
        val store = LapStore(root.toFile())
        val record = LapRecord(
            capturedAt = "2026-12-11T20:00:00Z",
            lapTimeMs = 95_842,
            trackId = "6e378b",
            trackLabel = "Suzuka Circuit",
            carCode = 3529,
            carName = "Dallara SF23",
            startTickNanos = 1_000,
            endTickNanos = 95_843_000_000,
            driverPsnId = "driver_one",
            origin = origin,
        )
        store.save(LapId(id), record)
        File(root.toFile(), "laps/$id").mkdirs()
        File(root.toFile(), "laps/$id/lap.gt7lap").writeBytes(byteArrayOf(0x47, 0x37, 0x4C, 0x50))
        return store
    }

    private class FakeApi : CommunityApi {
        var listedRefusal: String? = null
        var uploadRefusal: String? = null

        override suspend fun requestCode(email: String) = CommunityOutcome.Ok(Unit)
        override suspend fun signIn(email: String, code: String) = CommunityOutcome.Ok("token")
        override suspend fun me() = CommunityOutcome.Ok(AccountProfile("driver@example.com", null))
        override suspend fun setPsn(psn: String?) = CommunityOutcome.Ok(AccountProfile("driver@example.com", psn))
        override suspend fun settings(): CommunityOutcome<Map<String, String>> = CommunityOutcome.Ok(emptyMap())
        override suspend fun putSettings(values: Map<String, String>) = CommunityOutcome.Ok(values)
        override suspend fun browse(
            q: String,
            kind: EventKind?,
            trackId: String?,
            carName: String?,
            sort: BoardSort,
            cursor: String?,
        ): CommunityOutcome<BoardPage> = CommunityOutcome.Failed("not used")

        override suspend fun createDraft(record: LapRecord, serverId: String) = CommunityOutcome.Ok(Unit)

        override suspend fun uploadTelemetry(record: LapRecord, serverId: String, bytes: ByteArray): CommunityOutcome<Unit> =
            uploadRefusal?.let { CommunityOutcome.Refused(it) } ?: CommunityOutcome.Ok(Unit)

        override suspend fun publish(serverId: String, visibility: CommunityVisibility): CommunityOutcome<PublishedLap> {
            val refusal = listedRefusal
            if (visibility == CommunityVisibility.Listed && refusal != null) {
                listedRefusal = null
                return CommunityOutcome.Refused(refusal)
            }
            return CommunityOutcome.Ok(PublishedLap(serverId, visibility, "2026-12-12T00:00:00Z"))
        }

        override suspend fun beginClip(serverId: String, bytes: Long): CommunityOutcome<ClipTicket> =
            CommunityOutcome.Failed("not used")

        override suspend fun putClipPart(
            serverId: String,
            uploadId: String,
            partNumber: Int,
            bytes: ByteArray,
        ): CommunityOutcome<ClipPart> = CommunityOutcome.Failed("not used")

        override suspend fun completeClip(
            serverId: String,
            uploadId: String,
            parts: List<ClipPart>,
            bytes: Long,
        ): CommunityOutcome<Long> = CommunityOutcome.Failed("not used")

        override suspend fun downloadClip(serverId: String, target: File): CommunityOutcome<Long> =
            CommunityOutcome.Failed("not used")

        override suspend fun fetch(serverId: String): CommunityOutcome<FetchedLap> = CommunityOutcome.Refused("not_found")
        override suspend fun unpublish(serverId: String) = CommunityOutcome.Ok(Unit)
    }
}
