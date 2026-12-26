package io.github.jlai403.lapcraft.community.fetch

import io.github.jlai403.lapcraft.community.api.AccountProfile
import io.github.jlai403.lapcraft.community.api.BoardPage
import io.github.jlai403.lapcraft.community.api.BoardSort
import io.github.jlai403.lapcraft.community.api.ClipPart
import io.github.jlai403.lapcraft.community.api.ClipTicket
import java.io.File
import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.community.api.FetchedLap
import io.github.jlai403.lapcraft.community.api.PublishedLap
import io.github.jlai403.lapcraft.core.session.LapAction
import io.github.jlai403.lapcraft.core.events.EventKind
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapRecord
import io.github.jlai403.lapcraft.core.session.LapStore
import io.github.jlai403.lapcraft.core.session.PublishedRef
import kotlinx.coroutines.runBlocking
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.nio.file.Path

class FetchLapTest {
    @Test
    fun `a link fetches into the library as a read-only lap`(@TempDir root: Path) {
        val id = "lap-1234abcd-0000"
        val record = LapRecord(
            capturedAt = "2026-12-11T20:00:00Z",
            lapTimeMs = 94_208,
            trackId = "6e378b",
            trackLabel = "Suzuka Circuit",
            carCode = 3529,
            carName = "Dallara SF23",
            startTickNanos = 0,
            endTickNanos = 94_208_000_000,
            driverPsnId = "other_driver",
            origin = LapOrigin.Fetched,
            published = PublishedRef(id, "2026-12-12T00:00:00Z"),
        )
        val api = FakeApi(FetchedLap(id, record, byteArrayOf(0x47, 0x37, 0x4C, 0x50)))
        val store = LapStore(root.toFile())

        val result = runBlocking { FetchLap(store, api).fetch("https://lapcraft.jlai.ca/l/$id") }

        assertTrue(result is CommunityOutcome.Ok<*>)
        assertTrue(store.hasLap(LapId(id)))
        val summary = store.summaries().single()
        assertEquals(LapOrigin.Fetched, summary.origin)
        assertEquals(emptySet<LapAction>(), summary.actions)
        assertEquals("other_driver", summary.driverPsnId)

        val again = runBlocking { FetchLap(store, api).fetch(id) }
        assertEquals(true, (again as CommunityOutcome.Ok<FetchReport>).value.alreadyPresent)
    }

    @Test
    fun `an input without a safe id is refused`(@TempDir root: Path) {
        val store = LapStore(root.toFile())
        val result = runBlocking { FetchLap(store, FakeApi(null)).fetch("../../etc/passwd") }
        assertEquals(CommunityOutcome.Refused("invalid_request"), result)
    }

    private class FakeApi(private val fetched: FetchedLap?) : CommunityApi {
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
        override suspend fun uploadTelemetry(record: LapRecord, serverId: String, bytes: ByteArray) = CommunityOutcome.Ok(Unit)
        override suspend fun publish(serverId: String) =
            CommunityOutcome.Ok(PublishedLap(serverId, null))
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

        override suspend fun fetch(serverId: String): CommunityOutcome<FetchedLap> =
            fetched?.let { CommunityOutcome.Ok(it) } ?: CommunityOutcome.Refused("not_found")
        override suspend fun unpublish(serverId: String) = CommunityOutcome.Ok(Unit)
    }
}
