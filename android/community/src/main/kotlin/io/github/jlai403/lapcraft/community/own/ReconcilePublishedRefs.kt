package io.github.jlai403.lapcraft.community.own

import io.github.jlai403.lapcraft.community.api.BoardLap
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapStore
import io.github.jlai403.lapcraft.core.session.PublishedRef

class ReconcilePublishedRefs(
    private val store: LapStore,
) {
    fun reconcile(accountId: String, ownLaps: List<BoardLap>) {
        val rowsById = ownLaps.associateBy { it.id }
        store.summaries(accountId).forEach { summary ->
            if (summary.origin == LapOrigin.Fetched) return@forEach
            val ref = summary.published ?: return@forEach
            val row = rowsById[ref.id] ?: return@forEach
            val updated = when (ref.accountId) {
                accountId -> PublishedRef(ref.id, row.publishedAt, ref.accountId)
                null -> PublishedRef(ref.id, row.publishedAt, accountId)
                else -> return@forEach
            }
            if (updated != ref) store.markPublished(summary.lapId, updated)
        }
    }
}
