package io.github.jlai403.lapcraft.community.publish

import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapStore
import io.github.jlai403.lapcraft.core.session.PublishedRef
import java.util.UUID

data class PublishReport(
    val id: String,
    val publishedAt: String?,
)

/**
 * Publish is three calls: draft metadata, telemetry bytes, then publish. The server
 * refuses without a track, a driver or checked telemetry, and the lap stays local.
 */
class PublishLap(
    private val store: LapStore,
    private val api: CommunityApi,
) {
    suspend fun publish(lapId: LapId): CommunityOutcome<PublishReport> {
        val record = store.load(lapId) ?: return CommunityOutcome.Failed("This lap is no longer on the device.")
        if (record.origin == LapOrigin.Fetched) return CommunityOutcome.Refused("forbidden")
        if (record.published != null) return CommunityOutcome.Refused("conflict")

        val bytes = store.readTelemetryBytes(lapId)
            ?: return CommunityOutcome.Failed("This lap has no telemetry to publish.")
        val serverId = record.published?.id ?: "lap-${UUID.randomUUID()}"

        when (val created = api.createDraft(record, serverId)) {
            is CommunityOutcome.Ok -> Unit
            is CommunityOutcome.Refused -> return created
            is CommunityOutcome.Failed -> return created
        }

        when (val uploaded = api.uploadTelemetry(record, serverId, bytes)) {
            is CommunityOutcome.Ok -> Unit
            is CommunityOutcome.Refused -> return uploaded
            is CommunityOutcome.Failed -> return uploaded
        }

        return when (val result = api.publish(serverId)) {
            is CommunityOutcome.Ok -> {
                val published = result.value
                store.markPublished(lapId, PublishedRef(published.id, published.publishedAt))
                CommunityOutcome.Ok(PublishReport(id = published.id, publishedAt = published.publishedAt))
            }
            is CommunityOutcome.Refused -> result
            is CommunityOutcome.Failed -> result
        }
    }
}
