package io.github.jlai403.lapcraft.app.community

import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.community.api.displayMessage
import io.github.jlai403.lapcraft.community.publish.PublishLap
import io.github.jlai403.lapcraft.community.publish.UploadClip
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapStore
import java.io.File

/**
 * Publish then upload the replay, in one place so the edit sheet and the library row
 * menu cannot drift. The lap is live before the clip starts, so a clip failure never
 * costs the publish.
 */
class PublishFlow(
    private val store: LapStore,
    private val api: CommunityApi,
) {
    data class Outcome(
        val message: String,
        val published: Boolean,
        val publishedId: String? = null,
    )

    suspend fun publish(lapId: LapId, onProgress: (String) -> Unit = {}): Outcome {
        onProgress("Publishing…")
        val result = runCatching { PublishLap(store, api).publish(lapId, listed = true) }.getOrNull()
            ?: return Outcome("Publishing did not finish.", published = false)
        if (result !is CommunityOutcome.Ok) return Outcome(result.displayMessage, published = false)

        val report = result.value
        val publishedMessage = report.demotedBy
            ?.let { CommunityOutcome.Refused(it).displayMessage }
            ?: "Published."

        val replay = File(store.lapDir(lapId), "replay.mp4")
        if (!replay.isFile) return Outcome(publishedMessage, published = true, publishedId = report.id)

        onProgress("Uploading replay…")
        val uploaded = UploadClip(api).upload(report.id, replay) { sent, total ->
            val percent = if (total > 0) (sent * 100 / total).toInt() else 0
            onProgress("Uploading replay $percent%")
        }

        return when (uploaded) {
            is CommunityOutcome.Ok -> Outcome(
                if (report.demotedBy != null) "Published unlisted, with its replay." else "Published with its replay.",
                published = true,
                publishedId = report.id,
            )
            else -> Outcome(
                "${uploaded.displayMessage} The lap is published without a replay.",
                published = true,
                publishedId = report.id,
            )
        }
    }
}
