package io.github.jlai403.lapcraft.community.publish

import io.github.jlai403.lapcraft.community.api.ClipPart
import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import java.io.File
import java.io.InputStream

/**
 * Uploads the lap's own replay in parts. The lap is already published, so a failure
 * here costs the video, never the lap.
 */
class UploadClip(private val api: CommunityApi) {
    suspend fun upload(
        serverId: String,
        file: File,
        onProgress: (sent: Long, total: Long) -> Unit = { _, _ -> },
    ): CommunityOutcome<Long> {
        if (!file.isFile) return CommunityOutcome.Failed("This lap has no replay to upload.")

        val total = file.length()
        if (total <= 0) return CommunityOutcome.Failed("This lap has no replay to upload.")

        val ticket = when (val begun = api.beginClip(serverId, total)) {
            is CommunityOutcome.Ok -> begun.value
            is CommunityOutcome.Refused -> return begun
            is CommunityOutcome.Failed -> return begun
        }

        val parts = mutableListOf<ClipPart>()
        var partNumber = 1
        var sent = 0L

        file.inputStream().use { stream ->
            while (true) {
                val chunk = readPart(stream, ticket.partBytes)
                if (chunk.isEmpty()) break

                val part = when (val put = api.putClipPart(serverId, ticket.uploadId, partNumber, chunk)) {
                    is CommunityOutcome.Ok -> put.value
                    is CommunityOutcome.Refused -> return put
                    is CommunityOutcome.Failed -> return put
                }
                parts += part
                sent += chunk.size
                onProgress(sent, total)

                if (chunk.size < ticket.partBytes) break
                partNumber++
            }
        }

        if (parts.isEmpty()) return CommunityOutcome.Failed("This lap has no replay to upload.")

        return when (val done = api.completeClip(serverId, ticket.uploadId, parts, total)) {
            is CommunityOutcome.Ok -> CommunityOutcome.Ok(done.value)
            is CommunityOutcome.Refused -> done
            is CommunityOutcome.Failed -> done
        }
    }

    /** Read up to [size] bytes, so a part is always the size the server expects. */
    private fun readPart(stream: InputStream, size: Int): ByteArray {
        val buffer = ByteArray(size)
        var read = 0
        while (read < size) {
            val count = stream.read(buffer, read, size - read)
            if (count < 0) break
            read += count
        }
        return if (read == size) buffer else buffer.copyOf(read)
    }
}
