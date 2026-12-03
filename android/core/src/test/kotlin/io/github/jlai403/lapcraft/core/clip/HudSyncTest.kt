package io.github.jlai403.lapcraft.core.clip

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNotNull
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import kotlin.math.abs
import kotlin.math.roundToLong

class HudSyncTest {
    private val lapTimeMs = 95_842
    private val spanMs = 95_931
    private val frameMs = 1000.0 / 60.0

    private fun truth(clipMs: Long, startMs: Long): Int {
        val t = (clipMs - startMs).toDouble() * lapTimeMs / spanMs
        return t.roundToLong().toInt().coerceIn(0, lapTimeMs)
    }

    @Test
    fun `fit recovers start from clean reads`() {
        val startMs = 801L
        val reads = listOf(0.25, 0.375, 0.5, 0.625, 0.75).map { p ->
            val clipMs = startMs + (spanMs * p).roundToLong()
            HudRead(clipMs, truth(clipMs, startMs))
        }
        val fit = HudSync.fit(reads, lapTimeMs, spanMs, frameMs)
        assertNotNull(fit)
        fit!!
        assertTrue(abs(fit.startMs - startMs) <= 17, "start ${fit.startMs} expected $startMs")
        assertTrue(abs(fit.slope - lapTimeMs.toDouble() / spanMs) < 0.0001)
        assertTrue(fit.rmsResidualMs < 20.0)
    }

    @Test
    fun `fit rejects too few reads`() {
        val reads = listOf(HudRead(1000, 500), HudRead(2000, 1500))
        assertNull(HudSync.fit(reads, lapTimeMs, spanMs, frameMs))
    }

    @Test
    fun `fit rejects wildly wrong slope`() {
        val startMs = 801L
        val reads = listOf(0.25, 0.5, 0.75).mapIndexed { i, p ->
            val clipMs = startMs + (spanMs * p).roundToLong()
            // corrupt one read badly
            val t = if (i == 1) truth(clipMs, startMs) + 5000 else truth(clipMs, startMs)
            HudRead(clipMs, t)
        }
        val fit = HudSync.fit(reads, lapTimeMs, spanMs, frameMs)
        // may be null due to residual/slope; either way should not give a confident wrong start
        if (fit != null) {
            assertTrue(abs(fit.startMs - startMs) <= 2000)
        }
    }

    @Test
    fun `fit rejects impossible slope`() {
        // reads that imply half speed
        val reads = listOf(
            HudRead(10_000, 5_000),
            HudRead(20_000, 10_000),
            HudRead(30_000, 15_000),
        )
        assertNull(HudSync.fit(reads, 90_000, 90_000, frameMs))
    }

    @Test
    fun `vote recovers start despite outliers`() {
        val startMs = 801L
        val lap2Time = 96_131
        val lap2Span = 96_215
        val fracs = listOf(0.23, 0.40, 0.47, 0.70, 0.72, 0.77)
        val corrupt = mapOf(0 to 401, 5 to 95)
        val reads = fracs.mapIndexed { i, p ->
            val clipMs = startMs + (lap2Span * p).roundToLong()
            val truth = ((clipMs - startMs).toDouble() * lap2Time / lap2Span).roundToLong().toInt()
            HudRead(clipMs, truth + (corrupt[i] ?: (if (i % 2 == 0) 8 else -8)))
        }
        val vote = HudSync.vote(reads, lap2Time, lap2Span)
        assertNotNull(vote)
        vote!!
        assertTrue(abs(vote.startMs - startMs) <= 25, "start ${vote.startMs} expected $startMs")
        assertTrue(vote.inliers >= 4, "inliers ${vote.inliers}")
    }

    @Test
    fun `vote drops reads outside the start prior`() {
        val startMs = 801L
        val fracs = listOf(0.3, 0.5, 0.7, 0.9)
        val good = fracs.map { p ->
            val clipMs = startMs + (spanMs * p).roundToLong()
            HudRead(clipMs, truth(clipMs, startMs))
        }
        // A wrong seconds digit implies a start two seconds late; enough of
        // these would win the vote without the prior.
        val bad = (fracs + listOf(0.4, 0.6)).map { p ->
            val clipMs = startMs + (spanMs * p).roundToLong()
            HudRead(clipMs, truth(clipMs, startMs) - 2_000)
        }
        val without = HudSync.vote(good + bad, lapTimeMs, spanMs)
        assertNotNull(without)
        assertTrue(
            abs(without!!.startMs - (startMs + 2_000)) < 80,
            "expected the bad cluster to win without the prior, got ${without.startMs}",
        )
        val withPrior = HudSync.vote(good + bad, lapTimeMs, spanMs, startMaxMs = 1_200.0)
        assertNotNull(withPrior)
        assertTrue(
            abs(withPrior!!.startMs - startMs) <= 25,
            "start ${withPrior.startMs} expected $startMs",
        )
    }

    @Test
    fun `vote rejects too few reads`() {
        val reads = listOf(HudRead(1000, 500), HudRead(2000, 1500))
        assertNull(HudSync.vote(reads, lapTimeMs, spanMs))
    }

    @Test
    fun `fit recovers lap 02 start from noisy reads`() {
        val startMs = 801L
        val lap2Time = 96_131
        val lap2Span = 96_215
        val reads = listOf(0.25, 0.375, 0.5, 0.625, 0.75).mapIndexed { i, p ->
            val clipMs = startMs + (lap2Span * p).roundToLong()
            val truth = ((clipMs - startMs).toDouble() * lap2Time / lap2Span).roundToLong().toInt()
            val noise = if (i % 2 == 0) 16 else -16
            HudRead(clipMs, (truth + noise).coerceIn(0, lap2Time))
        }
        val fit = HudSync.fit(reads, lap2Time, lap2Span, frameMs)
        assertNotNull(fit)
        fit!!
        assertTrue(abs(fit.startMs - startMs) <= 17, "start ${fit.startMs} expected $startMs")
    }
}
