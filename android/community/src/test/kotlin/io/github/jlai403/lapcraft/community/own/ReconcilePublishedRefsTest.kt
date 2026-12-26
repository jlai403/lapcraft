package io.github.jlai403.lapcraft.community.own

import io.github.jlai403.lapcraft.community.api.BoardLap
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapRecord
import io.github.jlai403.lapcraft.core.session.LapStore
import io.github.jlai403.lapcraft.core.session.PublishedRef
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.nio.file.Path

class ReconcilePublishedRefsTest {
    @TempDir
    lateinit var root: Path

    @Test
    fun `an active ref matching a server row updates its published time`() {
        val store = store("lap-1", PublishedRef("server-1", "2026-12-11T20:00:00Z", "acct-a"))

        ReconcilePublishedRefs(store).reconcile("acct-a", listOf(boardLap("server-1", "2026-12-11T21:00:00Z")))

        assertEquals(
            PublishedRef("server-1", "2026-12-11T21:00:00Z", "acct-a"),
            store.load(LapId("lap-1"))?.published,
        )
    }

    @Test
    fun `an active ref absent from the own list is retained`() {
        val ref = PublishedRef("server-1", "2026-12-11T20:00:00Z", "acct-a")
        val store = store("lap-1", ref)

        ReconcilePublishedRefs(store).reconcile("acct-a", emptyList())

        assertEquals(ref, store.load(LapId("lap-1"))?.published)
    }

    @Test
    fun `a legacy ref binds to the account when its id is in the own list`() {
        val store = store("lap-1", PublishedRef("server-1", "2026-12-11T20:00:00Z"))

        ReconcilePublishedRefs(store).reconcile("acct-a", listOf(boardLap("server-1", "2026-12-11T21:00:00Z")))

        assertEquals(
            PublishedRef("server-1", "2026-12-11T21:00:00Z", "acct-a"),
            store.load(LapId("lap-1"))?.published,
        )
    }

    @Test
    fun `a legacy ref absent from the own list stays unbound`() {
        val ref = PublishedRef("server-1", "2026-12-11T20:00:00Z")
        val store = store("lap-1", ref)

        ReconcilePublishedRefs(store).reconcile("acct-a", emptyList())

        assertEquals(ref, store.load(LapId("lap-1"))?.published)
    }

    @Test
    fun `a ref owned by another account is untouched`() {
        val ref = PublishedRef("server-1", "2026-12-11T20:00:00Z", "acct-b")
        val store = store("lap-1", ref)

        ReconcilePublishedRefs(store).reconcile("acct-a", listOf(boardLap("server-1", "2026-12-11T21:00:00Z")))

        assertEquals(ref, store.load(LapId("lap-1"))?.published)
    }

    @Test
    fun `a fetched lap's ref is untouched`() {
        val ref = PublishedRef("server-1", "2026-12-11T20:00:00Z")
        val store = store("lap-1", ref, origin = LapOrigin.Fetched)

        ReconcilePublishedRefs(store).reconcile("acct-a", listOf(boardLap("server-1", "2026-12-11T21:00:00Z")))

        assertEquals(ref, store.load(LapId("lap-1"))?.published)
    }

    private fun store(id: String, published: PublishedRef?, origin: LapOrigin = LapOrigin.Captured): LapStore {
        val store = LapStore(root.toFile())
        store.save(
            LapId(id),
            LapRecord(
                capturedAt = "2026-12-11T20:00:00Z",
                lapTimeMs = 95_842,
                trackId = "suzuka",
                trackLabel = "Suzuka Circuit",
                carName = "Dallara SF23",
                origin = origin,
                published = published,
            ),
        )
        return store
    }

    private fun boardLap(id: String, publishedAt: String) = BoardLap(
        id = id,
        lapTimeMs = 95_842,
        trackId = "suzuka",
        trackLabel = "Suzuka Circuit",
        carName = "Dallara SF23",
        driverPsnId = "driver_one",
        driverCountry = "CA",
        capturedAt = "2026-12-11T20:00:00Z",
        publishedAt = publishedAt,
        event = null,
        hasClip = true,
    )
}
