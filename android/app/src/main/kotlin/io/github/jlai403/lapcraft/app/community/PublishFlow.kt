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
    /** The driver's country from the cached GridStats profile, carried on the server row. */
    private val driverCountryFor: (String?) -> String? = { null },
) {
    data class Outcome(
        val message: String,
        val published: Boolean,
        val publishedId: String? = null,
    )

    suspend fun publish(lapId: LapId, onProgress: (String) -> Unit = {}): Outcome {
        onProgress("Publishing…")
        val record = store.load(lapId) ?: return Outcome("This lap is no longer on the device.", published = false)
        if (record.driverCountry == null) {
            val country = driverCountryFor(record.driverPsnId)?.trim()?.uppercase()?.takeIf { it.length == 2 }
            if (country != null) store.save(lapId, record.copy(driverCountry = country))
        }

        val result = runCatching { PublishLap(store, api).publish(lapId) }.getOrNull()
            ?: return Outcome("Publishing did not finish.", published = false)
        if (result !is CommunityOutcome.Ok) return Outcome(result.displayMessage, published = false)

        val report = result.value

        val replay = File(store.lapDir(lapId), "replay.mp4")
        if (!replay.isFile) return Outcome("Published.", published = true, publishedId = report.id)

        onProgress("Uploading replay…")
        val uploaded = UploadClip(api).upload(report.id, replay) { sent, total ->
            val percent = if (total > 0) (sent * 100 / total).toInt() else 0
            onProgress("Uploading replay $percent%")
        }

        return when (uploaded) {
            is CommunityOutcome.Ok -> Outcome("Published with its replay.", published = true, publishedId = report.id)
            else -> Outcome(
                "${uploaded.displayMessage} The lap is published without a replay.",
                published = true,
                publishedId = report.id,
            )
        }
    }
}
