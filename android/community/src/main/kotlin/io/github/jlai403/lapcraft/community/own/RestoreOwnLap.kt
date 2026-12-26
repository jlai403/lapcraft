package io.github.jlai403.lapcraft.community.own

import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapStore
import io.github.jlai403.lapcraft.core.session.PublishedRef

class RestoreOwnLap(
    private val store: LapStore,
    private val api: CommunityApi,
) {
    suspend fun restore(serverId: String, accountId: String): CommunityOutcome<LapId> {
        findLocal(serverId, accountId)?.let { return CommunityOutcome.Ok(it) }

        return when (val fetched = api.fetch(serverId)) {
            is CommunityOutcome.Ok -> {
                val lap = fetched.value
                val record = lap.record.copy(
                    schemaVersion = 4,
                    origin = LapOrigin.Captured,
                    published = PublishedRef(lap.id, lap.record.published?.publishedAt, accountId),
                )
                val written = store.writeRestored(LapId(lap.id), record, lap.telemetry)
                if (written) return CommunityOutcome.Ok(LapId(lap.id))
                findLocal(serverId, accountId)
                    ?.let { CommunityOutcome.Ok(it) }
                    ?: CommunityOutcome.Failed("This lap is already on this device.")
            }
            is CommunityOutcome.Refused -> fetched
            is CommunityOutcome.Failed -> fetched
        }
    }

    private fun findLocal(serverId: String, accountId: String): LapId? =
        store.summaries(accountId).firstOrNull { summary ->
            val published = summary.published ?: return@firstOrNull false
            summary.origin == LapOrigin.Captured &&
                published.accountId == accountId &&
                published.id == serverId
        }?.lapId
}
