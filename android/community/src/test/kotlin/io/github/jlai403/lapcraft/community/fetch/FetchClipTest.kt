package io.github.jlai403.lapcraft.community.fetch

import io.github.jlai403.lapcraft.community.api.AccountProfile
import io.github.jlai403.lapcraft.community.api.BoardPage
import io.github.jlai403.lapcraft.community.api.BoardSort
import io.github.jlai403.lapcraft.community.api.ClipPart
import io.github.jlai403.lapcraft.community.api.ClipTicket
import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.community.api.FetchedLap
import io.github.jlai403.lapcraft.community.api.PublishedLap
import io.github.jlai403.lapcraft.core.events.EventKind
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapRecord
import io.github.jlai403.lapcraft.core.session.LapStore
import io.github.jlai403.lapcraft.core.session.PublishedRef
import kotlinx.coroutines.runBlocking
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.io.File
import java.nio.file.Path

class FetchClipTest {
    @TempDir
    lateinit var root: Path

    @Test
    fun `writes the clip beside the fetched telemetry`() = runBlocking {
        val store = LapStore(root.toFile())
        val id = LapId("lap-1")
        store.writeFetched(id, record(id), byteArrayOf(0x47))
        val api = FakeApi()

        val result = FetchClip(store, api).fetch(id)

        assertEquals(CommunityOutcome.Ok(4L), result)
        assertEquals("clip", File(store.lapDir(id), "replay.mp4").readText())
        assertEquals("lap-1", api.requestedServerId)
    }

    @Test
    fun `a captured lap with no published ref is refused`() = runBlocking {
        val store = LapStore(root.toFile())
        val id = LapId("lap-2")
        store.save(id, record(id).copy(origin = LapOrigin.Captured))

        val result = FetchClip(store, FakeApi()).fetch(id, "acct-a")

        assertEquals(CommunityOutcome.Refused("forbidden"), result)
    }

    @Test
    fun `a captured lap published by the account downloads its replay`() = runBlocking {
        val store = LapStore(root.toFile())
        val id = LapId("lap-3")
        store.save(
            id,
            record(id).copy(
                origin = LapOrigin.Captured,
                published = PublishedRef("server-7", "2026-12-12T00:00:00Z", "acct-a"),
            ),
        )
        val api = FakeApi()

        val result = FetchClip(store, api).fetch(id, "acct-a")

        assertEquals(CommunityOutcome.Ok(4L), result)
        assertEquals("clip", File(store.lapDir(id), "replay.mp4").readText())
        assertEquals("server-7", api.requestedServerId)
    }

    @Test
    fun `a captured lap published by another account is refused`() = runBlocking {
        val store = LapStore(root.toFile())
        val id = LapId("lap-4")
        store.save(
            id,
            record(id).copy(
                origin = LapOrigin.Captured,
                published = PublishedRef("server-8", "2026-12-12T00:00:00Z", "acct-b"),
            ),
        )
        val api = FakeApi()

        val result = FetchClip(store, api).fetch(id, "acct-a")

        assertEquals(CommunityOutcome.Refused("forbidden"), result)
        assertEquals(null, api.requestedServerId)
    }

    @Test
    fun `a captured lap with an unbound published ref is refused`() = runBlocking {
        val store = LapStore(root.toFile())
        val id = LapId("lap-5")
        store.save(
            id,
            record(id).copy(
                origin = LapOrigin.Captured,
                published = PublishedRef("server-9", "2026-12-12T00:00:00Z"),
            ),
        )

        val result = FetchClip(store, FakeApi()).fetch(id, "acct-a")

        assertEquals(CommunityOutcome.Refused("forbidden"), result)
    }

    private fun record(id: LapId) = LapRecord(
        schemaVersion = 3,
        capturedAt = "2026-12-11T20:00:00.000Z",
        lapTimeMs = 95_842,
        trackId = "suzuka",
        trackLabel = "Suzuka Circuit",
        carCode = 3529,
        carName = "Dallara SF23",
        startTickNanos = 0,
        endTickNanos = 1_000_000,
        sampleRateHz = 60,
        leadInMs = 0,
        driverPsnId = "other_driver",
        origin = LapOrigin.Fetched,
    )

    private class FakeApi : CommunityApi {
        var requestedServerId: String? = null

        override suspend fun downloadClip(serverId: String, target: File): CommunityOutcome<Long> {
            requestedServerId = serverId
            target.writeText("clip")
            return CommunityOutcome.Ok(4L)
        }

        override suspend fun beginClip(serverId: String, bytes: Long) = CommunityOutcome.Failed("not used")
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
        ): CommunityOutcome<BoardPage> = CommunityOutcome.Ok(BoardPage(emptyList(), null))
        override suspend fun ownLaps(cursor: String?) = CommunityOutcome.Ok(BoardPage(emptyList(), null))
        override suspend fun createDraft(record: LapRecord, serverId: String) = CommunityOutcome.Ok(Unit)
        override suspend fun uploadTelemetry(record: LapRecord, serverId: String, bytes: ByteArray) =
            CommunityOutcome.Ok(Unit)
        override suspend fun publish(serverId: String) = CommunityOutcome.Ok(PublishedLap(serverId, null))
        override suspend fun fetch(serverId: String): CommunityOutcome<FetchedLap> = CommunityOutcome.Refused("not_found")
        override suspend fun unpublish(serverId: String) = CommunityOutcome.Ok(Unit)
    }
}
