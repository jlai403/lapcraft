package io.github.jlai403.lapcraft.core.clip

import kotlin.math.abs
import kotlin.math.max
import kotlin.math.sqrt

data class HudRead(val clipMs: Long, val timerMs: Int)

data class HudFit(
    val startMs: Long,
    val slope: Double,
    val rmsResidualMs: Double,
    val reads: List<HudRead>,
)

data class HudVote(
    val startMs: Long,
    val inliers: Int,
    val total: Int,
    val rmsMs: Double,
    val slope: Double,
)

object HudSync {
    /**
     * Fit timer reads to a line: timer = a + b * clipMs.
     * Start is -a/b. Slope b should be lapTimeMs/spanMs (~0.999).
     */
    fun fit(
        reads: List<HudRead>,
        lapTimeMs: Int,
        spanMs: Int,
        frameMs: Double,
    ): HudFit? {
        if (reads.size < 3) return null
        val xs = DoubleArray(reads.size) { reads[it].clipMs.toDouble() }
        val ys = DoubleArray(reads.size) { reads[it].timerMs.toDouble() }
        val n = xs.size.toDouble()
        val xMean = xs.average()
        val yMean = ys.average()
        var sxx = 0.0
        var sxy = 0.0
        for (i in xs.indices) {
            val dx = xs[i] - xMean
            sxx += dx * dx
            sxy += dx * (ys[i] - yMean)
        }
        if (sxx <= 1e-9) return null
        val b = sxy / sxx
        val a = yMean - b * xMean

        if (b < 0.995 || b > 1.005) return null
        val expectedSlope = lapTimeMs.toDouble() / spanMs.toDouble()
        if (abs(b - expectedSlope) > 0.0005) return null

        var sse = 0.0
        for (i in xs.indices) {
            val pred = a + b * xs[i]
            val err = ys[i] - pred
            sse += err * err
        }
        val rms = sqrt(sse / n)
        val maxRms = 1.5 * frameMs * b
        if (rms > maxRms) return null

        val startMs = (-a / b).toLong()
        return HudFit(startMs, b, rms, reads)
    }

    /**
     * Consensus on the lap start. The slope is known (lapTimeMs / spanMs), so
     * each read implies a start. Pick the densest cluster and average its
     * middle 80% so a few bad reads cannot drag the answer.
     */
    fun vote(
        reads: List<HudRead>,
        lapTimeMs: Int,
        spanMs: Int,
        toleranceMs: Double = 40.0,
        stepMs: Double = 5.0,
    ): HudVote? {
        if (reads.size < 3 || lapTimeMs <= 0 || spanMs <= 0) return null
        val ratio = lapTimeMs.toDouble() / spanMs.toDouble()
        val starts = DoubleArray(reads.size) {
            reads[it].clipMs - reads[it].timerMs * spanMs.toDouble() / lapTimeMs
        }
        val lo = starts.min()
        val hi = starts.max()
        var bestMask: BooleanArray? = null
        var bestCount = -1
        var bestSpread = Double.MAX_VALUE
        var center = lo
        while (center <= hi) {
            val mask = BooleanArray(reads.size) { abs(starts[it] - center) <= toleranceMs }
            val count = mask.count { it }
            var spread = Double.MAX_VALUE
            if (count > 0) {
                var minS = Double.MAX_VALUE
                var maxS = -Double.MAX_VALUE
                for (i in starts.indices) {
                    if (mask[i]) {
                        if (starts[i] < minS) minS = starts[i]
                        if (starts[i] > maxS) maxS = starts[i]
                    }
                }
                spread = maxS - minS
            }
            if (count > bestCount || (count == bestCount && spread < bestSpread)) {
                bestCount = count
                bestSpread = spread
                bestMask = mask
            }
            center += stepMs
        }
        val mask = bestMask ?: return null
        if (bestCount < 3) return null

        val inStarts = starts.filterIndexed { i, _ -> mask[i] }.sorted()
        val k = if (inStarts.size >= 5) max(1, inStarts.size / 10) else 0
        val trimmed = inStarts.subList(k, inStarts.size - k)
        val start = trimmed.average()

        var sse = 0.0
        var n = 0
        for (i in reads.indices) {
            if (!mask[i]) continue
            val pred = (reads[i].clipMs - start) * ratio
            val err = reads[i].timerMs - pred
            sse += err * err
            n++
        }
        val rms = if (n > 0) sqrt(sse / n) else Double.MAX_VALUE
        return HudVote(kotlin.math.round(start).toLong(), bestCount, reads.size, rms, ratio)
    }
}
