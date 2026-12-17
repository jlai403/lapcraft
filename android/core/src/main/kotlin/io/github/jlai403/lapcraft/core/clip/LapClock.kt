package io.github.jlai403.lapcraft.core.clip

/** GT7's timer counts 60ths while a 59.94 Hz capture runs slower, so the clip window is [spanMs]. */
data class LapClock(
    val startFrameMs: Long,
    val lapTimeMs: Int,
    val spanMs: Int = lapTimeMs,
) {
    private val span: Int get() = spanMs.coerceAtLeast(1)

    fun telemetryMs(clipMs: Long): Int =
        (clipMs - startFrameMs).toInt().coerceIn(0, span)

    fun lapMs(clipMs: Long): Int =
        (telemetryMs(clipMs).toLong() * lapTimeMs / span).toInt().coerceIn(0, lapTimeMs)

    fun clipMs(telemetryMs: Int): Long = telemetryMs + startFrameMs

    fun clipAtLapMs(lapMs: Int): Long =
        startFrameMs + lapMs.toLong() * span / lapTimeMs.coerceAtLeast(1)

    val trimInMs: Long get() = startFrameMs

    val trimOutMs: Long get() = startFrameMs + span

    val endClipMs: Long get() = trimOutMs

    companion object {
        fun forTrimmedLap(leadInMs: Int, lapTimeMs: Int, spanMs: Int = lapTimeMs): LapClock =
            LapClock(leadInMs.toLong(), lapTimeMs, spanMs)

        fun forLapStart(startMs: Long, lapTimeMs: Int, spanMs: Int = lapTimeMs): LapClock =
            LapClock(startMs, lapTimeMs, spanMs)
    }
}
