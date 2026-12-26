package io.github.jlai403.lapcraft.community.publish

import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.community.api.RemoteLap
import io.github.jlai403.lapcraft.community.api.isPublished
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapStore
import io.github.jlai403.lapcraft.core.session.PublishedRef
import java.util.UUID

data class PublishReport(
    val id: String,
    val publishedAt: String?,
)

class PublishLap(
    private val store: LapStore,
    private val api: CommunityApi,
    private val accountId: String,
) {
    suspend fun publish(lapId: LapId, reservedId: String? = null): CommunityOutcome<PublishReport> {
        val record = store.load(lapId) ?: return CommunityOutcome.Failed("This lap is no longer on the device.")
        if (record.origin == LapOrigin.Fetched) return CommunityOutcome.Refused("forbidden")
        if (record.published != null) return CommunityOutcome.Refused("conflict")

        val bytes = store.readTelemetryBytes(lapId)
            ?: return CommunityOutcome.Failed("This lap has no telemetry to publish.")
        val serverId = reservedId ?: "lap-${UUID.randomUUID()}"

        when (val created = api.createDraft(record, serverId)) {
            is CommunityOutcome.Ok -> Unit
            is CommunityOutcome.Refused -> {
                if (created.code != "conflict") return created
                val remote = when (val status = api.publishStatus(serverId)) {
                    is CommunityOutcome.Ok -> status.value
                    is CommunityOutcome.Refused -> return status
                    is CommunityOutcome.Failed -> return status
                }
                if (remote.isPublished) return recordPublished(lapId, remote)
                if (remote.state != "draft" && remote.state != "stored") return created
            }
            is CommunityOutcome.Failed -> return created
        }

        when (val uploaded = api.uploadTelemetry(record, serverId, bytes)) {
            is CommunityOutcome.Ok -> Unit
            is CommunityOutcome.Refused -> {
                if (uploaded.code != "conflict") return uploaded
                val remote = when (val status = api.publishStatus(serverId)) {
                    is CommunityOutcome.Ok -> status.value
                    is CommunityOutcome.Refused -> return status
                    is CommunityOutcome.Failed -> return status
                }
                if (remote.isPublished) return recordPublished(lapId, remote)
                if (remote.state != "stored") return uploaded
            }
            is CommunityOutcome.Failed -> return uploaded
        }

        return when (val result = api.publish(serverId)) {
            is CommunityOutcome.Ok -> recordPublished(lapId, RemoteLap(result.value.id, "published", result.value.publishedAt))
            is CommunityOutcome.Refused -> {
                if (result.code != "conflict") return result
                when (val status = api.publishStatus(serverId)) {
                    is CommunityOutcome.Ok -> if (status.value.isPublished) {
                        recordPublished(lapId, status.value)
                    } else {
                        result
                    }
                    is CommunityOutcome.Refused -> status
                    is CommunityOutcome.Failed -> status
                }
            }
            is CommunityOutcome.Failed -> result
        }
    }

    private fun recordPublished(lapId: LapId, remote: RemoteLap): CommunityOutcome<PublishReport> {
        store.markPublished(lapId, PublishedRef(remote.id, remote.publishedAt, accountId))
        return CommunityOutcome.Ok(PublishReport(id = remote.id, publishedAt = remote.publishedAt))
    }
}
