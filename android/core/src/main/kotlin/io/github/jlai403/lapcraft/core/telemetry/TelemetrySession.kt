package io.github.jlai403.lapcraft.core.telemetry

import io.github.jlai403.lapcraft.core.capture.CaptureState
import io.github.jlai403.lapcraft.core.capture.LapSink
import io.github.jlai403.lapcraft.core.lap.CurrentLap
import io.github.jlai403.lapcraft.core.lap.LapBoundary
import io.github.jlai403.lapcraft.core.lap.LapTimeSource
import io.github.jlai403.lapcraft.core.model.Sample
import io.github.jlai403.lapcraft.core.protocol.BloodTelemetry
import io.github.jlai403.lapcraft.core.session.LapId
import kotlinx.coroutines.flow.MutableStateFlow
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.Callable
import java.util.concurrent.Executors

sealed interface TelemetryFeedResult {
    data class Success(val sample: Sample, val boundary: LapBoundary?) : TelemetryFeedResult
    data class Invalid(val reason: String) : TelemetryFeedResult
}

class TelemetrySession(private val sink: LapSink) : AutoCloseable {
    private val executor = Executors.newSingleThreadExecutor { Thread(it, "blood-telemetry") }
    private var handle: Long = onSession { BloodTelemetry.nativeNewSession() }
    val capture = MutableStateFlow<CaptureState>(CaptureState.Idle)

    init {
        check(handle != 0L) { "blood telemetry session allocation failed" }
    }

    fun feed(datagram: ByteArray, receivedAtNanos: Long): TelemetryFeedResult = onSession {
        val out = ByteArray(192)
        when (val status = BloodTelemetry.nativeDatagram(handle, datagram, receivedAtNanos, out)) {
            1 -> TelemetryFeedResult.Success(
                sample = BloodTelemetry.unpackSample(out, 0),
                boundary = readBoundary(out),
            )
            2 -> TelemetryFeedResult.Invalid(readText(out, 128, 64))
            else -> error("blood telemetry datagram failed with status $status")
        }
    }

    fun requestCapture(expectedStartNanos: Long) {
        onSession {
            val status = BloodTelemetry.nativeRequestCapture(handle, expectedStartNanos)
            check(status == 1) { "blood request capture failed with status $status" }
            capture.value = CaptureState.Capturing
        }
    }

    fun cancelCapture() {
        onSession {
            val status = BloodTelemetry.nativeCancelCapture(handle)
            check(status == 1) { "blood cancel capture failed with status $status" }
            capture.value = CaptureState.Idle
        }
    }

    fun onBoundary(boundary: LapBoundary) {
        onSession {
            val out = ByteArray(80)
            val source = if (boundary.lapTimeSource == LapTimeSource.Measured) 1 else 0
            val status = BloodTelemetry.nativeHandleBoundary(
                handle,
                boundary.lapNumber,
                boundary.startNanos,
                boundary.endNanos,
                boundary.lapTimeMs,
                source,
                out,
            )
            when (status) {
                1 -> {}
                2 -> {
                    val count = ByteBuffer.wrap(out).order(ByteOrder.LITTLE_ENDIAN).getLong(8).toInt()
                    val samples = readSamples(count)
                    val lapId = sink.save(boundary, samples)
                    capture.value = CaptureState.Saved(LapId(lapId), boundary.lapTimeMs)
                }
                4 -> capture.value = CaptureState.Rejected(readText(out, 16, 64))
                else -> error("blood handle boundary failed with status $status")
            }
        }
    }

    fun onDisconnect() {
        onSession {
            val status = BloodTelemetry.nativeDisconnect(handle)
            check(status == 1) { "blood disconnect failed with status $status" }
            if (capture.value is CaptureState.Capturing) {
                capture.value = CaptureState.Idle
            }
        }
    }

    val currentLap: CurrentLap
        get() = onSession {
            when (BloodTelemetry.nativeCurrentLap(handle)) {
                1 -> CurrentLap.FromLine(BloodTelemetry.nativeCurrentLapStart(handle))
                2 -> CurrentLap.MidLap(BloodTelemetry.nativeCurrentLapStart(handle))
                else -> CurrentLap.None
            }
        }

    fun packetsPerSecond(nowNanos: Long): Double = onSession {
        BloodTelemetry.nativePps(handle, nowNanos).toDouble()
    }

    val acceptedPackets: Long
        get() = onSession { BloodTelemetry.nativeAccepted(handle) }

    val decodeErrors: Long
        get() = onSession { BloodTelemetry.nativeDecodeErrors(handle) }

    fun lastFailure(): String? = onSession {
        BloodTelemetry.nativeLastFailure(handle)?.takeIf { it.isNotEmpty() }?.decodeToString()
    }

    override fun close() {
        onSession {
            if (handle != 0L) {
                BloodTelemetry.nativeFreeSession(handle)
                handle = 0L
            }
        }
        executor.shutdown()
    }

    private fun <T> onSession(block: () -> T): T =
        executor.submit(Callable { block() }).get()

    private fun readBoundary(out: ByteArray): LapBoundary? {
        val b = ByteBuffer.wrap(out).order(ByteOrder.LITTLE_ENDIAN)
        if (b.getInt(96) == 0) return null
        return LapBoundary(
            lapNumber = b.getInt(100),
            startNanos = b.getLong(104),
            endNanos = b.getLong(112),
            lapTimeMs = b.getInt(120),
            lapTimeSource = if (b.getInt(124) == 1) LapTimeSource.Measured else LapTimeSource.Reported,
        )
    }

    private fun readSamples(count: Int): List<Sample> {
        if (count <= 0) return emptyList()
        val out = ByteArray(count * 96)
        val copied = BloodTelemetry.nativeCopySamples(handle, out, count)
        check(copied >= 0) { "blood copy samples failed with status $copied" }
        return List(copied) { BloodTelemetry.unpackSample(out, it * 96) }
    }

    private fun readText(out: ByteArray, offset: Int, length: Int): String {
        var end = offset
        while (end < offset + length && out[end].toInt() != 0) end++
        return out.decodeToString(offset, end)
    }
}
