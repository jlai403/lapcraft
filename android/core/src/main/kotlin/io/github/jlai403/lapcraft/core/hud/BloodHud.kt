package io.github.jlai403.lapcraft.core.hud

import io.github.jlai403.lapcraft.core.native.NativeBridge
import java.util.concurrent.Callable
import java.util.concurrent.Executors

internal object BloodHud {
    private val executor = Executors.newSingleThreadExecutor { thread ->
        Thread(thread, "blood-hud").apply { isDaemon = true }
    }

    init {
        NativeBridge.load()
        check(nativeAbiVersion() == 1L) { "blood hud ABI mismatch" }
    }

    fun <T> call(block: () -> T): T = executor.submit(Callable { block() }).get()

    @JvmStatic external fun nativeAbiVersion(): Long

    @JvmStatic external fun nativeNew(atlas: ByteArray): Long

    @JvmStatic external fun nativeFree(handle: Long): Int

    @JvmStatic external fun nativeCellWidth(handle: Long): Int

    @JvmStatic external fun nativeCellHeight(handle: Long): Int

    @JvmStatic external fun nativeClassCount(handle: Long): Long

    @JvmStatic external fun nativeIndexOf(handle: Long, char: Char): Int

    @JvmStatic external fun nativeFormatTimer(ms: Int): String?

    @JvmStatic external fun nativePrepare(gray: IntArray, width: Int, height: Int, out: ByteArray): Int

    @JvmStatic external fun nativePrepareBounds(
        gray: IntArray,
        width: Int,
        height: Int,
        x0: Int,
        y0: Int,
        x1: Int,
        y1: Int,
        out: ByteArray,
    ): Int

    @JvmStatic external fun nativePrepareWith(
        gray: IntArray,
        width: Int,
        height: Int,
        x0: Int,
        y0: Int,
        x1: Int,
        y1: Int,
        slots: IntArray,
        out: ByteArray,
    ): Int

    @JvmStatic external fun nativePreparedFree(handle: Long): Int

    @JvmStatic external fun nativeReadPrepared(
        engine: Long,
        prepared: Long,
        lapTimeMs: Int,
        spanMs: Int,
        clipMs: Long,
        startMaxMs: Long,
        slackMs: Long,
        out: ByteArray,
    ): Int

    @JvmStatic external fun nativeReadNearPrepared(
        engine: Long,
        prepared: Long,
        centerMs: Int,
        slackMs: Int,
        out: ByteArray,
    ): Int

    @JvmStatic external fun nativeCalibrate(
        gray: IntArray,
        width: Int,
        height: Int,
        out: IntArray,
    ): Int

    @JvmStatic external fun nativeFrameRect(
        x0: Int,
        y0: Int,
        x1: Int,
        y1: Int,
        width: Int,
        height: Int,
        out: IntArray,
    ): Int

    @JvmStatic external fun nativeImpliedStartMs(
        clipMs: Long,
        timerMs: Int,
        lapTimeMs: Int,
        spanMs: Int,
    ): Long

    @JvmStatic external fun nativeProbePositions(
        clipDurationMs: Long,
        spanMs: Int,
        count: Long,
    ): LongArray?

    @JvmStatic external fun nativeKeyframeProbes(
        positions: LongArray,
        keyframes: LongArray,
        lapStartMs: Long,
        lapEndMs: Long,
        minProbes: Long,
    ): LongArray?

    @JvmStatic external fun nativeFit(
        clipMs: LongArray,
        timerMs: IntArray,
        margin: FloatArray,
        score: FloatArray,
        lapTimeMs: Int,
        spanMs: Int,
        frameMs: Double,
        out: ByteArray,
    ): Int

    @JvmStatic external fun nativeVote(
        clipMs: LongArray,
        timerMs: IntArray,
        margin: FloatArray,
        score: FloatArray,
        lapTimeMs: Int,
        spanMs: Int,
        toleranceMs: Double,
        stepMs: Double,
        startMinMs: Double,
        hasStartMax: Int,
        startMaxMs: Double,
        hasMinMargin: Int,
        minMargin: Float,
        dropStalled: Int,
        out: ByteArray,
    ): Int
}
