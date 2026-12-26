package io.github.jlai403.lapcraft.community.own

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
import io.github.jlai403.lapcraft.core.session.LapAction
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapRecord
import io.github.jlai403.lapcraft.core.session.LapStore
import io.github.jlai403.lapcraft.core.session.PublishedRef
import kotlinx.coroutines.runBlocking
import org.junit.jupiter.api.Assertions.assertArrayEquals
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.io.File
import java.nio.file.Path

class RestoreOwnLapTest {
    @TempDir
    lateinit var root: Path

    @Test
    fun `a server lap with no local copy is restored as a captured lap`() = runBlocking {
        val store = LapStore(root.toFile())
        val api = FakeApi(fetched = fetchedLap("server-1"))

        val result = RestoreOwnLap(store, api).restore("server-1", "acct-a")

        assertEquals(CommunityOutcome.Ok(LapId("server-1")), result)
        val record = store.load(LapId("server-1"))!!
        assertEquals(LapOrigin.Captured, record.origin)
        assertEquals(PublishedRef("server-1", "2026-12-12T00:00:00Z", "acct-a"), record.published)
        assertEquals(1, api.fetchCalls)
        val summary = store.summaries("acct-a").single()
        assertEquals(setOf(LapAction.Unpublish, LapAction.Edit), summary.actions)
        assertArrayEquals(byteArrayOf(0x47, 0x37, 0x4C, 0x50), store.readTelemetryBytes(LapId("server-1")))
    }

    @Test
    fun `restoring an already restored lap returns the local id without fetching again`() = runBlocking {
        val store = LapStore(root.toFile())
        val api = FakeApi(fetched = fetchedLap("server-1"))
        RestoreOwnLap(store, api).restore("server-1", "acct-a")
        store.save(LapId("server-1"), store.load(LapId("server-1"))!!.copy(trackLabel = "Edited locally"))

        val result = RestoreOwnLap(store, api).restore("server-1", "acct-a")

        assertEquals(CommunityOutcome.Ok(LapId("server-1")), result)
        assertEquals(1, api.fetchCalls)
        assertEquals("Edited locally", store.load(LapId("server-1"))?.trackLabel)
    }

    @Test
    fun `a local lap matching the published ref is returned without calling fetch`() = runBlocking {
        val store = LapStore(root.toFile())
        store.save(
            LapId("local-9"),
            LapRecord(
                capturedAt = "2026-12-11T20:00:00Z",
                lapTimeMs = 95_842,
                trackId = "suzuka",
                trackLabel = "Suzuka Circuit",
                carName = "Dallara SF23",
                origin = LapOrigin.Captured,
                published = PublishedRef("server-1", "2026-12-12T00:00:00Z", "acct-a"),
            ),
        )
        val api = FakeApi(fetched = fetchedLap("server-1"))

        val result = RestoreOwnLap(store, api).restore("server-1", "acct-a")

        assertEquals(CommunityOutcome.Ok(LapId("local-9")), result)
        assertEquals(0, api.fetchCalls)
        assertFalse(store.hasLap(LapId("server-1")))
    }

    @Test
    fun `a refused fetch writes nothing`() = runBlocking {
        val store = LapStore(root.toFile())
        val api = FakeApi(refusal = "not_found")

        val result = RestoreOwnLap(store, api).restore("server-1", "acct-a")

        assertEquals(CommunityOutcome.Refused("not_found"), result)
        assertTrue(store.list().isEmpty())
    }

    private fun fetchedLap(id: String) = FetchedLap(
        id = id,
        record = LapRecord(
            capturedAt = "2026-12-11T20:00:00Z",
            lapTimeMs = 95_842,
            trackId = "suzuka",
            trackLabel = "Suzuka Circuit",
            carName = "Dallara SF23",
            origin = LapOrigin.Fetched,
            published = PublishedRef(id, "2026-12-12T00:00:00Z"),
        ),
        telemetry = byteArrayOf(0x47, 0x37, 0x4C, 0x50),
    )

    private class FakeApi(
        private val fetched: FetchedLap? = null,
        private val refusal: String? = null,
    ) : CommunityApi {
        var fetchCalls = 0

        override suspend fun fetch(serverId: String): CommunityOutcome<FetchedLap> {
            fetchCalls++
            refusal?.let { return CommunityOutcome.Refused(it) }
            return fetched?.let { CommunityOutcome.Ok(it) } ?: CommunityOutcome.Refused("not_found")
        }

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
        override suspend fun createDraft(record: LapRecord, serverId: String) = CommunityOutcome.Ok(Unit)
        override suspend fun uploadTelemetry(record: LapRecord, serverId: String, bytes: ByteArray) =
            CommunityOutcome.Ok(Unit)
        override suspend fun publish(serverId: String) = CommunityOutcome.Ok(PublishedLap(serverId, null))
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
        override suspend fun unpublish(serverId: String) = CommunityOutcome.Ok(Unit)
    }
}
