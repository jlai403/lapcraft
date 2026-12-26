package io.github.jlai403.lapcraft.community.fetch

import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapStore
import io.github.jlai403.lapcraft.core.session.isActiveFor
import java.io.File

class FetchClip(
    private val store: LapStore,
    private val api: CommunityApi,
) {
    suspend fun fetch(lapId: LapId, accountId: String? = null): CommunityOutcome<Long> {
        val record = store.load(lapId) ?: return CommunityOutcome.Failed("This lap is not on the device.")
        val allowed = record.origin == LapOrigin.Fetched ||
            (record.origin == LapOrigin.Captured && record.published?.isActiveFor(accountId) == true)
        if (!allowed) return CommunityOutcome.Refused("forbidden")

        val target = File(store.lapDir(lapId), "replay.mp4")
        return api.downloadClip(record.published?.id ?: lapId.value, target)
    }
}
