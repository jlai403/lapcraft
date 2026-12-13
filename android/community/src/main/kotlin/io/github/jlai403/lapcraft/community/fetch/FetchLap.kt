package io.github.jlai403.lapcraft.community.fetch

import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.community.links.extractLapId
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapRecord
import io.github.jlai403.lapcraft.core.session.LapStore

data class FetchReport(
    val id: String,
    val alreadyPresent: Boolean,
    val record: LapRecord?,
)

/** Fetch writes an ordinary library lap: telemetry, metadata, no clip. */
class FetchLap(
    private val store: LapStore,
    private val api: CommunityApi,
) {
    suspend fun fetch(input: String): CommunityOutcome<FetchReport> {
        val id = extractLapId(input) ?: return CommunityOutcome.Refused("invalid_request")
        val lapId = LapId(id)
        if (store.hasLap(lapId)) return CommunityOutcome.Ok(FetchReport(id, alreadyPresent = true, record = null))

        return when (val fetched = api.fetch(id)) {
            is CommunityOutcome.Ok -> {
                val written = store.writeFetched(lapId, fetched.value.record, fetched.value.telemetry)
                CommunityOutcome.Ok(FetchReport(id, alreadyPresent = !written, record = fetched.value.record))
            }
            is CommunityOutcome.Refused -> fetched
            is CommunityOutcome.Failed -> fetched
        }
    }
}
