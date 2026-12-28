package io.github.jlai403.lapcraft.core.clip

import io.github.jlai403.lapcraft.core.hud.BloodHud
import java.nio.ByteBuffer
import java.nio.ByteOrder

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
    fun impliedStartMs(read: HudRead, lapTimeMs: Int, spanMs: Int): Long =
        BloodHud.call {
            BloodHud.nativeImpliedStartMs(read.clipMs, read.timerMs, lapTimeMs, spanMs)
        }

    fun keyframeProbes(
        positionsMs: List<Long>,
        keyframesMs: List<Long>,
        lapStartMs: Long,
        lapEndMs: Long,
        minProbes: Int = 3,
    ): List<Long> {
        if (positionsMs.isEmpty() || keyframesMs.isEmpty() || lapStartMs > lapEndMs) return emptyList()
        val result = BloodHud.call {
            BloodHud.nativeKeyframeProbes(
                positionsMs.toLongArray(),
                keyframesMs.toLongArray(),
                lapStartMs,
                lapEndMs,
                minProbes.toLong(),
            )
        } ?: return emptyList()
        return result.toList()
    }

    fun fit(
        reads: List<HudRead>,
        lapTimeMs: Int,
        spanMs: Int,
        frameMs: Double,
    ): HudFit? {
        if (reads.size < 3) return null
        val packed = packReads(reads)
        val out = ByteArray(24)
        val status = BloodHud.call {
            BloodHud.nativeFit(
                packed.clipMs,
                packed.timerMs,
                packed.margin,
                packed.score,
                lapTimeMs,
                spanMs,
                frameMs,
                out,
            )
        }
        if (status == 2) return null
        check(status == 1) { "blood hud fit failed with status $status" }
        val buffer = ByteBuffer.wrap(out).order(ByteOrder.LITTLE_ENDIAN)
        return HudFit(
            startMs = buffer.getLong(0),
            slope = buffer.getDouble(8),
            rmsResidualMs = buffer.getDouble(16),
            reads = reads,
        )
    }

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
        if (lapTimeMs <= 0 || spanMs <= 0 || reads.size < 3) return null
        val packed = packReads(reads)
        val out = ByteArray(40)
        val status = BloodHud.call {
            BloodHud.nativeVote(
                packed.clipMs,
                packed.timerMs,
                packed.margin,
                packed.score,
                lapTimeMs,
                spanMs,
                toleranceMs,
                stepMs,
                startMinMs,
                if (startMaxMs != null) 1 else 0,
                startMaxMs ?: 0.0,
                if (minMargin != null) 1 else 0,
                minMargin ?: 0f,
                if (dropStalled) 1 else 0,
                out,
            )
        }
        if (status == 2) return null
        check(status == 1) { "blood hud vote failed with status $status" }
        val buffer = ByteBuffer.wrap(out).order(ByteOrder.LITTLE_ENDIAN)
        return HudVote(
            startMs = buffer.getLong(0),
            inliers = buffer.getLong(8).toInt(),
            total = buffer.getLong(16).toInt(),
            rmsMs = buffer.getDouble(24),
            slope = buffer.getDouble(32),
        )
    }

    fun probePositions(clipDurationMs: Long, spanMs: Int, count: Int): List<Long> {
        if (count <= 0 || clipDurationMs <= 0) return emptyList()
        val result = BloodHud.call {
            BloodHud.nativeProbePositions(clipDurationMs, spanMs, count.toLong())
        } ?: return emptyList()
        return result.toList()
    }

    private class PackedReads(
        val clipMs: LongArray,
        val timerMs: IntArray,
        val margin: FloatArray,
        val score: FloatArray,
    )

    private fun packReads(reads: List<HudRead>): PackedReads = PackedReads(
        clipMs = LongArray(reads.size) { reads[it].clipMs },
        timerMs = IntArray(reads.size) { reads[it].timerMs },
        margin = FloatArray(reads.size) { reads[it].margin },
        score = FloatArray(reads.size) { reads[it].score },
    )
}
