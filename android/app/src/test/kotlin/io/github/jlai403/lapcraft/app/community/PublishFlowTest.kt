package io.github.jlai403.lapcraft.app.community

import io.github.jlai403.lapcraft.app.publish.PublishStage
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
import io.github.jlai403.lapcraft.core.session.LapRecord
import io.github.jlai403.lapcraft.core.session.LapStore
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.nio.file.Path

class PublishFlowTest {
    @get:Rule
    val tmp = TemporaryFolder()

    @Test
    fun `publishes a lap without a replay and marks it published`() {
        val store = store(tmp.newFolder().toPath(), "lap-1")
        val stages = mutableListOf<PublishStage>()

        val outcome = runBlocking {
            PublishFlow(store, FakeApi(), "acct-a").publish(LapId("lap-1"), "lap-reserved", onStage = { stages += it })
        }

        assertTrue(outcome.published)
        assertEquals("Published.", outcome.message)
        assertEquals("lap-reserved", store.load(LapId("lap-1"))?.published?.id)
        assertEquals(listOf(PublishStage.PublishingLap), stages)
    }

    @Test
    fun `replay upload failure keeps the lap published and reports no replay`() {
        val store = store(tmp.newFolder().toPath(), "lap-2")
        File(store.lapDir(LapId("lap-2")), "replay.mp4").writeBytes(byteArrayOf(1, 2, 3))
        val api = FakeApi().apply { clipRefusal = "quota_exceeded" }

        val outcome = runBlocking { PublishFlow(store, api, "acct-a").publish(LapId("lap-2"), "lap-reserved") }

        assertTrue(outcome.published)
        assertTrue(outcome.message.startsWith("This account has no room for another replay."))
        assertEquals("lap-reserved", store.load(LapId("lap-2"))?.published?.id)
    }

    @Test
    fun `replay only requires a published lap`() {
        val store = store(tmp.newFolder().toPath(), "lap-3")

        val outcome = runBlocking {
            PublishFlow(store, FakeApi(), "acct-a").publish(LapId("lap-3"), replayOnly = true)
        }

        assertFalse(outcome.published)
        assertNull(store.load(LapId("lap-3"))?.published)
    }

    private fun store(root: Path, id: String): LapStore {
        val store = LapStore(root.toFile())
        store.save(
            LapId(id),
            LapRecord(
                capturedAt = "2026-12-25T10:00:00Z",
                lapTimeMs = 95_842,
                trackId = "6e378b",
                trackLabel = "Suzuka Circuit",
                carCode = 3529,
                carName = "Dallara SF23",
                startTickNanos = 1_000,
                endTickNanos = 95_843_000_000,
                driverPsnId = "driver_one",
            ),
        )
        File(root.toFile(), "laps/$id").mkdirs()
        File(root.toFile(), "laps/$id/lap.gt7lap").writeBytes(byteArrayOf(1, 2, 3))
        return store
    }

    private class FakeApi : CommunityApi {
        var clipRefusal: String? = null

        override suspend fun requestCode(email: String) = CommunityOutcome.Ok(Unit)
        override suspend fun signIn(email: String, code: String) = CommunityOutcome.Ok("token")
        override suspend fun me() = CommunityOutcome.Ok(AccountProfile("acct-a", "driver@example.com", null))
        override suspend fun setPsn(psn: String?) = CommunityOutcome.Ok(AccountProfile("acct-a", "driver@example.com", psn))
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
        override suspend fun ownLaps(cursor: String?): CommunityOutcome<BoardPage> = CommunityOutcome.Failed("not used")
        override suspend fun createDraft(record: LapRecord, serverId: String) = CommunityOutcome.Ok(Unit)
        override suspend fun uploadTelemetry(record: LapRecord, serverId: String, bytes: ByteArray) = CommunityOutcome.Ok(Unit)
        override suspend fun publish(serverId: String) = CommunityOutcome.Ok(PublishedLap(serverId, "2026-12-25T10:00:01Z"))
        override suspend fun beginClip(serverId: String, bytes: Long): CommunityOutcome<ClipTicket> =
            clipRefusal?.let { CommunityOutcome.Refused(it) } ?: CommunityOutcome.Failed("not used")
        override suspend fun putClipPart(serverId: String, uploadId: String, partNumber: Int, bytes: ByteArray): CommunityOutcome<ClipPart> =
            CommunityOutcome.Failed("not used")
        override suspend fun completeClip(serverId: String, uploadId: String, parts: List<ClipPart>, bytes: Long): CommunityOutcome<Long> =
            CommunityOutcome.Failed("not used")
        override suspend fun downloadClip(serverId: String, target: File): CommunityOutcome<Long> = CommunityOutcome.Failed("not used")
        override suspend fun fetch(serverId: String): CommunityOutcome<FetchedLap> = CommunityOutcome.Refused("not_found")
        override suspend fun unpublish(serverId: String) = CommunityOutcome.Ok(Unit)
    }
}
