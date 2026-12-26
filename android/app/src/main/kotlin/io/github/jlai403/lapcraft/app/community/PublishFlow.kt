package io.github.jlai403.lapcraft.app.community

import io.github.jlai403.lapcraft.app.publish.PublishStage
import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.community.api.displayMessage
import io.github.jlai403.lapcraft.community.publish.PublishLap
import io.github.jlai403.lapcraft.community.publish.UploadClip
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapStore
import kotlinx.coroutines.CancellationException
import java.io.File

class PublishFlow(
    private val store: LapStore,
    private val api: CommunityApi,
    private val accountId: String,
    private val driverCountryFor: (String?) -> String? = { null },
) {
    data class Outcome(
        val message: String,
        val published: Boolean,
        val publishedId: String? = null,
        val retryable: Boolean = false,
    )

    suspend fun publish(
        lapId: LapId,
        serverId: String? = null,
        replayOnly: Boolean = false,
        onStage: (PublishStage) -> Unit = {},
        onProgress: (Int) -> Unit = {},
        onMessage: (String) -> Unit = {},
    ): Outcome {
        val record = store.load(lapId) ?: return Outcome("This lap is no longer on the device.", published = false)
        if (record.origin == LapOrigin.Fetched) return Outcome("This lap is not yours to publish.", published = false)
        if (replayOnly && record.published == null) {
            return Outcome("Publish the lap before uploading its replay.", published = false)
        }
        if (!replayOnly && record.published == null) {
            onStage(PublishStage.PublishingLap)
            onMessage("Publishing…")
            if (record.driverCountry == null) {
                val country = driverCountryFor(record.driverPsnId)?.trim()?.uppercase()?.takeIf { it.length == 2 }
                if (country != null) store.save(lapId, record.copy(driverCountry = country))
            }
            val result = try {
                PublishLap(store, api, accountId).publish(lapId, serverId)
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                return Outcome(error.message ?: "Publishing did not finish.", published = false, retryable = true)
            }
            if (result !is CommunityOutcome.Ok) {
                return Outcome(
                    result.displayMessage.ifBlank { "Publishing did not finish." },
                    published = false,
                    retryable = result is CommunityOutcome.Failed,
                )
            }
            val report = result.value
            val replay = File(store.lapDir(lapId), "replay.mp4")
            if (!replay.isFile) return Outcome("Published.", published = true, publishedId = report.id)
            return uploadReplay(lapId, report.id, replay, onStage, onProgress)
        }

        val publishedId = record.published?.id
            ?: return Outcome("Publish the lap before uploading its replay.", published = false)
        val replay = File(store.lapDir(lapId), "replay.mp4")
        if (!replay.isFile) {
            return if (replayOnly) {
                Outcome("This lap has no replay to upload.", published = true, publishedId = publishedId)
            } else {
                Outcome("Published.", published = true, publishedId = publishedId)
            }
        }
        return uploadReplay(lapId, publishedId, replay, onStage, onProgress)
    }

    private suspend fun uploadReplay(
        lapId: LapId,
        publishedId: String,
        replay: File,
        onStage: (PublishStage) -> Unit,
        onProgress: (Int) -> Unit,
    ): Outcome {
        onStage(PublishStage.UploadingReplay)
        val uploaded = try {
            UploadClip(api).upload(publishedId, replay) { sent, total ->
                val percent = if (total > 0) (sent * 100 / total).toInt() else 0
                onProgress(percent)
            }
        } catch (error: CancellationException) {
            throw error
        } catch (error: Exception) {
            return Outcome(
                "${error.message ?: "The replay did not finish uploading."} The lap is published without a replay.",
                published = true,
                publishedId = publishedId,
                retryable = true,
            )
        }
        return when (uploaded) {
            is CommunityOutcome.Ok -> Outcome("Published with its replay.", published = true, publishedId = publishedId)
            is CommunityOutcome.Failed -> Outcome(
                "${uploaded.message.ifBlank { "The replay did not finish uploading." }} The lap is published without a replay.",
                published = true,
                publishedId = publishedId,
                retryable = true,
            )
            is CommunityOutcome.Refused -> Outcome(
                "${uploaded.displayMessage} The lap is published without a replay.",
                published = true,
                publishedId = publishedId,
            )
        }
    }
}
