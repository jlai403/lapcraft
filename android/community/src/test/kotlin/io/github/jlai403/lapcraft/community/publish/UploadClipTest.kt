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
import io.github.jlai403.lapcraft.core.events.EventKind
import io.github.jlai403.lapcraft.core.session.LapRecord
import kotlinx.coroutines.runBlocking
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.io.File
import java.nio.file.Path

class UploadClipTest {
    @TempDir
    lateinit var root: Path

    @Test
    fun `uploads the file in parts and reports progress`() = runBlocking {
        val file = File(root.toFile(), "replay.mp4").apply { writeBytes(ByteArray(20) { it.toByte() }) }
        val api = FakeApi(partBytes = 8)

        val result = UploadClip(api).upload("lap-1", file) { sent, _ -> api.progress += sent }

        assertEquals(CommunityOutcome.Ok(20L), result)
        assertEquals(listOf(8, 8, 4), api.parts)
        assertEquals(20L, api.completedBytes)
        assertEquals(20L, api.progress.last())
    }

    @Test
    fun `a refused part stops before complete`() = runBlocking {
        val file = File(root.toFile(), "replay.mp4").apply { writeBytes(ByteArray(20)) }
        val api = FakeApi(partBytes = 8).apply { refuseAt = 2 }

        val result = UploadClip(api).upload("lap-1", file)

        assertEquals(CommunityOutcome.Refused("quota_exceeded"), result)
        assertEquals(null, api.completedBytes)
        assertEquals(1, api.parts.size)
    }

    @Test
    fun `a lap with no file is reported, not thrown`() = runBlocking {
        val api = FakeApi(partBytes = 8)

        val result = UploadClip(api).upload("lap-1", File(root.toFile(), "missing.mp4"))

        assertTrue(result is CommunityOutcome.Failed)
        assertEquals(0, api.parts.size)
    }

    private class FakeApi(private val partBytes: Int) : CommunityApi {
        val parts = mutableListOf<Int>()
        val progress = mutableListOf<Long>()
        var completedBytes: Long? = null
        var refuseAt: Int? = null

        override suspend fun beginClip(serverId: String, bytes: Long) =
            CommunityOutcome.Ok(ClipTicket("upload-1", partBytes, 500L * 1024 * 1024))

        override suspend fun putClipPart(
            serverId: String,
            uploadId: String,
            partNumber: Int,
            bytes: ByteArray,
        ): CommunityOutcome<ClipPart> {
            if (refuseAt == partNumber) return CommunityOutcome.Refused("quota_exceeded")
            parts += bytes.size
            return CommunityOutcome.Ok(ClipPart(partNumber, "etag-$partNumber"))
        }

        override suspend fun completeClip(
            serverId: String,
            uploadId: String,
            parts: List<ClipPart>,
            bytes: Long,
        ): CommunityOutcome<Long> {
            completedBytes = bytes
            return CommunityOutcome.Ok(bytes)
        }

        override suspend fun downloadClip(serverId: String, target: File) = CommunityOutcome.Failed("not used")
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
        override suspend fun publish(serverId: String) =
            CommunityOutcome.Ok(PublishedLap(serverId, null))
        override suspend fun fetch(serverId: String): CommunityOutcome<FetchedLap> = CommunityOutcome.Refused("not_found")
        override suspend fun unpublish(serverId: String) = CommunityOutcome.Ok(Unit)
    }
}
