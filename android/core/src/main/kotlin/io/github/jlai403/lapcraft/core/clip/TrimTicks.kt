package io.github.jlai403.lapcraft.core.clip

import kotlin.math.roundToLong

/**
 * Geometry for the sync screen's whole-clip trim strip.
 *
 * The strip maps the entire clip onto its width, so the tick interval grows with the clip: a
 * long clip stays legible instead of turning into a solid comb.
 */
object TrimTicks {
    val INTERVALS_MS = longArrayOf(500, 1_000, 2_000, 5_000, 10_000, 15_000, 30_000, 60_000)

    fun intervalMs(durationMs: Long, widthPx: Float, minSpacingPx: Float = 8f): Long {
        if (durationMs <= 0L || widthPx <= 0f) return 1_000L
        val fit = INTERVALS_MS.firstOrNull { widthPx * it / durationMs >= minSpacingPx }
        return fit ?: INTERVALS_MS.last()
    }

    fun xAt(ms: Long, durationMs: Long, widthPx: Float): Float {
        if (durationMs <= 0L || widthPx <= 0f) return 0f
        return (ms.coerceIn(0L, durationMs).toFloat() / durationMs * widthPx)
    }

    fun timeAt(x: Float, durationMs: Long, widthPx: Float): Long {
        if (durationMs <= 0L || widthPx <= 0f) return 0L
        return (x / widthPx * durationMs).roundToLong().coerceIn(0L, durationMs)
    }

    /** Same frame rounding as [TrimPlan], so a dragged start lands on the frame the clip keeps. */
    fun snapMs(ms: Long, frames: FrameTimeline?): Long =
        frames?.let { (it.frameAt(ms * 1_000) + 500) / 1_000 } ?: ms

    /** Keeps a full lap inside the clip: the start can never pass the point where it stops fitting. */
    fun clampStartMs(ms: Long, spanMs: Long, durationMs: Long): Long =
        ms.coerceIn(0L, (durationMs - spanMs).coerceAtLeast(0L))

    /** Pulls a marker away from the strip's rounded ends so a start at 0 is still visible. */
    fun insetX(x: Float, widthPx: Float, insetPx: Float): Float =
        x.coerceIn(insetPx, (widthPx - insetPx).coerceAtLeast(insetPx))
}
