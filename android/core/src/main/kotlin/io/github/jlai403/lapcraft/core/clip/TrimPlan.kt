package io.github.jlai403.lapcraft.core.clip

data class TrimRange(val startMs: Long, val endMs: Long)

object TrimPlan {
    fun forSync(
        clock: LapClock,
        sourceDurationMs: Long,
        frames: FrameTimeline? = null,
        measuredEndMs: Long? = null,
    ): TrimRange? {
        if (clock.trimInMs < 0) return null
        val endMs = measuredEndMs ?: clock.trimOutMs
        if (endMs > sourceDurationMs) return null
        if (endMs <= clock.trimInMs) return null
        if (frames == null) return TrimRange(clock.trimInMs, endMs)
        return TrimRange(
            (frames.frameAt(clock.trimInMs * 1_000) + 500) / 1_000,
            (frames.frameAt(endMs * 1_000) + 500) / 1_000,
        )
    }
}