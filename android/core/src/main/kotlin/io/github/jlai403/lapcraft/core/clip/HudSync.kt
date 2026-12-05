package io.github.jlai403.lapcraft.core.clip

import kotlin.math.abs
import kotlin.math.max
import kotlin.math.roundToLong
import kotlin.math.sqrt

data class HudRead(
    val clipMs: Long,
    val timerMs: Int,
    val margin: Float = 0f,
    val score: Float = 0f,
)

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
    /** Where the clip would have to start for this read to show its timer. */
    fun impliedStartMs(read: HudRead, lapTimeMs: Int, spanMs: Int): Long {
        if (lapTimeMs <= 0 || spanMs <= 0) return read.clipMs
        return (read.clipMs - read.timerMs * spanMs.toDouble() / lapTimeMs).roundToLong()
    }

    /**
     * Picks the keyframe nearest each probe position inside the lap window.
     *
     * A keyframe decode costs one frame instead of a whole GOP, and its presentation time is
     * the same timeline the player and the trimmer use. Returns an empty list when the window
     * holds fewer than [minProbes] keyframes, so the caller can fall back to exact frames.
     */
    fun keyframeProbes(
        positionsMs: List<Long>,
        keyframesMs: List<Long>,
        lapStartMs: Long,
        lapEndMs: Long,
        minProbes: Int = 3,
    ): List<Long> {
        if (positionsMs.isEmpty() || keyframesMs.isEmpty() || lapStartMs > lapEndMs) return emptyList()
        val inLap = keyframesMs.filter { it in lapStartMs..lapEndMs }
        if (inLap.size < minProbes) return emptyList()
        val picked = positionsMs
            .mapNotNull { position -> inLap.minByOrNull { abs(it - position) } }
            .distinct()
            .sorted()
        return if (picked.size >= minProbes) picked else emptyList()
    }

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
     *
     * Reads outside `[startMinMs, startMaxMs]` are dropped first, so a frozen
     * capture segment (which implies a start seconds late) cannot win the vote.
     * A read whose timer did not advance while the clip did is treated as
     * stalled and dropped too.
     */
    fun vote(
        reads: List<HudRead>,
        lapTimeMs: Int,
        spanMs: Int,
        toleranceMs: Double = 40.0,
        stepMs: Double = 5.0,
        startMinMs: Double = -1_000.0,
        startMaxMs: Double? = null,
        minMargin: Float? = null,
        dropStalled: Boolean = true,
    ): HudVote? {
        if (lapTimeMs <= 0 || spanMs <= 0) return null
        val ratio = lapTimeMs.toDouble() / spanMs.toDouble()
        var list = reads
        if (minMargin != null) list = list.filter { it.margin >= minMargin }
        val ordered = list.sortedBy { it.clipMs }
        if (dropStalled) {
            val kept = ArrayList<HudRead>(ordered.size)
            for (r in ordered) {
                val prev = kept.lastOrNull()
                if (prev != null &&
                    (r.clipMs - prev.clipMs) * ratio > 100.0 &&
                    abs(r.timerMs - prev.timerMs) < 10
                ) {
                    continue
                }
                kept.add(r)
            }
            list = kept
        } else {
            list = ordered
        }
        if (startMaxMs != null) {
            list = list.filter {
                val s = it.clipMs - it.timerMs * spanMs.toDouble() / lapTimeMs
                s >= startMinMs && s <= startMaxMs
            }
        }
        if (list.size < 3) return null

        val starts = DoubleArray(list.size) {
            list[it].clipMs - list[it].timerMs * spanMs.toDouble() / lapTimeMs
        }
        val lo = starts.min()
        val hi = starts.max()
        var bestMask: BooleanArray? = null
        var bestCount = -1
        var bestSpread = Double.MAX_VALUE
        var center = lo
        while (center <= hi) {
            val mask = BooleanArray(starts.size) { abs(starts[it] - center) <= toleranceMs }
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
        for (i in list.indices) {
            if (!mask[i]) continue
            val pred = (list[i].clipMs - start) * ratio
            val err = list[i].timerMs - pred
            sse += err * err
            n++
        }
        val rms = if (n > 0) sqrt(sse / n) else Double.MAX_VALUE
        return HudVote(kotlin.math.round(start).toLong(), bestCount, list.size, rms, ratio)
    }
}
