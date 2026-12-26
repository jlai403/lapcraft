package io.github.jlai403.lapcraft.community.publish

import io.github.jlai403.lapcraft.community.api.AccountProfile
import io.github.jlai403.lapcraft.community.api.BoardPage
import io.github.jlai403.lapcraft.community.api.BoardSort
import io.github.jlai403.lapcraft.community.api.ClipPart
import io.github.jlai403.lapcraft.community.api.ClipTicket
import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.community.api.FetchedLap
import io.github.jlai403.lapcraft.community.api.PublishedLap
import io.github.jlai403.lapcraft.community.api.RemoteLap
import io.github.jlai403.lapcraft.core.events.EventKind
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapRecord
import io.github.jlai403.lapcraft.core.session.LapStore
import io.github.jlai403.lapcraft.core.session.PublishedRef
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

        val result = runBlocking { PublishLap(store, api, "acct-a").publish(LapId("lap-1")) }

        assertTrue(result is CommunityOutcome.Ok<*>)
        val report = (result as CommunityOutcome.Ok<PublishReport>).value
        assertEquals("2026-12-12T00:00:00Z", report.publishedAt)
        assertEquals(
            PublishedRef(report.id, "2026-12-12T00:00:00Z", "acct-a"),
            store.load(LapId("lap-1"))?.published,
        )
    }

    @Test
    fun `a gate refusal leaves the lap local`(@TempDir root: Path) {
        val store = store(root, "lap-2")
        val api = FakeApi().apply { gateRefusal = "driver_required_for_listing" }

        val result = runBlocking { PublishLap(store, api, "acct-a").publish(LapId("lap-2")) }

        assertEquals(CommunityOutcome.Refused("driver_required_for_listing"), result)
        assertNull(store.load(LapId("lap-2"))?.published)
    }

    @Test
    fun `a rejected upload leaves the lap unpublished`(@TempDir root: Path) {
        val store = store(root, "lap-3")
        val api = FakeApi().apply { uploadRefusal = "bad_magic" }

        val result = runBlocking { PublishLap(store, api, "acct-a").publish(LapId("lap-3")) }

        assertEquals(CommunityOutcome.Refused("bad_magic"), result)
        assertNull(store.load(LapId("lap-3"))?.published)
    }

    @Test
    fun `retry after a lost upload reuses the reserved id and stored lap`(@TempDir root: Path) {
        val store = store(root, "lap-5")
        val api = FakeApi().apply { uploadFailures = 1 }

        val first = runBlocking { PublishLap(store, api, "acct-a").publish(LapId("lap-5"), "lap-reserved") }
        assertTrue(first is CommunityOutcome.Failed)
        assertNull(store.load(LapId("lap-5"))?.published)

        api.createConflict = true
        api.status = RemoteLap("lap-reserved", "stored", null)
        val second = runBlocking { PublishLap(store, api, "acct-a").publish(LapId("lap-5"), "lap-reserved") }

        val report = (second as CommunityOutcome.Ok<PublishReport>).value
        assertEquals("lap-reserved", report.id)
        assertEquals("lap-reserved", store.load(LapId("lap-5"))?.published?.id)
        assertEquals(1, api.drafts)
    }

    @Test
    fun `a publish conflict recovers an already published lap`(@TempDir root: Path) {
        val store = store(root, "lap-6")
        val api = FakeApi().apply {
            publishConflict = true
            status = RemoteLap("lap-reserved", "published", "2026-12-12T00:00:00Z")
        }

        val result = runBlocking { PublishLap(store, api, "acct-a").publish(LapId("lap-6"), "lap-reserved") }

        val report = (result as CommunityOutcome.Ok<PublishReport>).value
        assertEquals("lap-reserved", report.id)
        assertEquals("lap-reserved", store.load(LapId("lap-6"))?.published?.id)
    }

    @Test
    fun `a fetched lap is not the account's to publish`(@TempDir root: Path) {
        val store = store(root, "lap-4", origin = LapOrigin.Fetched)

        val result = runBlocking { PublishLap(store, FakeApi(), "acct-a").publish(LapId("lap-4")) }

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
        var gateRefusal: String? = null
        var uploadRefusal: String? = null
        var uploadFailures = 0
        var createConflict = false
        var publishConflict = false
        var status: RemoteLap? = null
        var drafts = 0

        override suspend fun requestCode(email: String) = CommunityOutcome.Ok(Unit)
        override suspend fun signIn(email: String, code: String) = CommunityOutcome.Ok("token")
        override suspend fun me() = CommunityOutcome.Ok(AccountProfile("account-1", "driver@example.com", null))
        override suspend fun setPsn(psn: String?) =
            CommunityOutcome.Ok(AccountProfile("account-1", "driver@example.com", psn))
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
        override suspend fun ownLaps(cursor: String?) = CommunityOutcome.Ok(BoardPage(emptyList(), null))

        override suspend fun createDraft(record: LapRecord, serverId: String): CommunityOutcome<Unit> {
            if (createConflict) return CommunityOutcome.Refused("conflict")
            drafts++
            return CommunityOutcome.Ok(Unit)
        }

        override suspend fun uploadTelemetry(record: LapRecord, serverId: String, bytes: ByteArray): CommunityOutcome<Unit> {
            if (uploadFailures > 0) {
                uploadFailures--
                return CommunityOutcome.Failed("Could not reach the community.")
            }
            return uploadRefusal?.let { CommunityOutcome.Refused(it) } ?: CommunityOutcome.Ok(Unit)
        }

        override suspend fun publish(serverId: String): CommunityOutcome<PublishedLap> {
            gateRefusal?.let { return CommunityOutcome.Refused(it) }
            if (publishConflict) return CommunityOutcome.Refused("conflict")
            return CommunityOutcome.Ok(PublishedLap(serverId, "2026-12-12T00:00:00Z"))
        }

        override suspend fun publishStatus(serverId: String): CommunityOutcome<RemoteLap> =
            status?.let { CommunityOutcome.Ok(it) } ?: CommunityOutcome.Refused("not_found")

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
