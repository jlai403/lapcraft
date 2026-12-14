package io.github.jlai403.lapcraft.community.fetch

import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapStore
import java.io.File

/** Downloads a published lap's replay beside its telemetry. It never streams. */
class FetchClip(
    private val store: LapStore,
    private val api: CommunityApi,
) {
    suspend fun fetch(lapId: LapId): CommunityOutcome<Long> {
        val record = store.load(lapId) ?: return CommunityOutcome.Failed("This lap is not on the device.")
        if (record.origin != LapOrigin.Fetched) return CommunityOutcome.Refused("forbidden")

        val target = File(store.lapDir(lapId), "replay.mp4")
        return api.downloadClip(lapId.value, target)
    }
}
