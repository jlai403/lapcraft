package io.github.jlai403.lapcraft.community.publish

import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.community.api.CommunityVisibility
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapStore
import io.github.jlai403.lapcraft.core.session.PublishedRef
import java.util.UUID

data class PublishReport(
    val id: String,
    val visibility: CommunityVisibility,
    /** Set when the lap was asked to be listed and the gate forced it unlisted. */
    val demotedBy: String? = null,
)

/**
 * Publish is three calls: draft metadata, telemetry bytes, then the visibility decision.
 * A listed lap that fails a gate is published unlisted instead of being lost.
 */
class PublishLap(
    private val store: LapStore,
    private val api: CommunityApi,
) {
    suspend fun publish(lapId: LapId, listed: Boolean): CommunityOutcome<PublishReport> {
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

        val wanted = if (listed) CommunityVisibility.Listed else CommunityVisibility.Unlisted
        val first = api.publish(serverId, wanted)
        val result = when {
            first is CommunityOutcome.Refused && listed && first.code in LISTING_REFUSALS ->
                api.publish(serverId, CommunityVisibility.Unlisted)
            else -> first
        }

        return when (result) {
            is CommunityOutcome.Ok -> {
                val published = result.value
                store.markPublished(lapId, PublishedRef(published.id, published.visibility.wire, published.publishedAt))
                CommunityOutcome.Ok(
                    PublishReport(
                        id = published.id,
                        visibility = published.visibility,
                        demotedBy = (first as? CommunityOutcome.Refused)?.code,
                    ),
                )
            }
            is CommunityOutcome.Refused -> result
            is CommunityOutcome.Failed -> result
        }
    }

    private companion object {
        val LISTING_REFUSALS = setOf(
            "track_required_for_listing",
            "driver_required_for_listing",
            "bad_telemetry",
            "not_checked",
        )
    }
}
