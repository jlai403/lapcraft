package io.github.jlai403.lapcraft.core.protocol

import io.github.jlai403.lapcraft.core.model.Sample
import io.github.jlai403.lapcraft.core.native.NativeBridge
import java.nio.ByteBuffer
import java.nio.ByteOrder

internal object BloodTelemetry {
    init {
        NativeBridge.load()
        check(nativeAbiVersion() == 1L) { "blood telemetry ABI mismatch" }
    }

    @JvmStatic external fun nativeAbiVersion(): Long

    @JvmStatic external fun nativeNewSession(): Long

    @JvmStatic external fun nativeFreeSession(handle: Long): Int

    @JvmStatic external fun nativeRequestCapture(handle: Long, expectedStartNanos: Long): Int

    @JvmStatic external fun nativeCancelCapture(handle: Long): Int

    @JvmStatic external fun nativeDisconnect(handle: Long): Int

    @JvmStatic external fun nativeDatagram(handle: Long, datagram: ByteArray, receivedAtNanos: Long, out: ByteArray): Int

    @JvmStatic external fun nativeHandleBoundary(
        handle: Long,
        lapNumber: Int,
        startNanos: Long,
        endNanos: Long,
        lapTimeMs: Int,
        source: Int,
        out: ByteArray,
    ): Int

    @JvmStatic external fun nativeCopySamples(handle: Long, out: ByteArray, count: Int): Int

    @JvmStatic external fun nativeLastFailure(handle: Long): ByteArray?

    @JvmStatic external fun nativePps(handle: Long, nowNanos: Long): Long

    @JvmStatic external fun nativeAccepted(handle: Long): Long

    @JvmStatic external fun nativeDecodeErrors(handle: Long): Long

    @JvmStatic external fun nativeCurrentLap(handle: Long): Int

    @JvmStatic external fun nativeCurrentLapStart(handle: Long): Long

    @JvmStatic external fun nativeDecrypt(datagram: ByteArray): ByteArray?

    @JvmStatic external fun nativeDecode(datagram: ByteArray, receivedAtNanos: Long, out: ByteArray): Int

    @JvmStatic external fun nativeParse(decrypted: ByteArray, receivedAtNanos: Long, out: ByteArray): Int

    fun unpackSample(out: ByteArray, base: Int = 0): Sample {
        val b = ByteBuffer.wrap(out).order(ByteOrder.LITTLE_ENDIAN)
        return Sample(
            timeNanos = b.getLong(base + 0),
            speedMps = b.getFloat(base + 8),
            throttle = b.getInt(base + 12),
            brake = b.getInt(base + 16),
            gear = b.getInt(base + 20),
            rpm = b.getFloat(base + 24),
            positionX = b.getFloat(base + 28),
            positionY = b.getFloat(base + 32),
            positionZ = b.getFloat(base + 36),
            lapCount = b.getInt(base + 40),
            bestLapTimeMs = b.getInt(base + 44),
            lastLapTimeMs = b.getInt(base + 48),
            flags = b.getInt(base + 52),
            carCode = b.getInt(base + 56),
            fuel = b.getFloat(base + 60),
            tyreTempFL = b.getFloat(base + 64),
            tyreTempFR = b.getFloat(base + 68),
            tyreTempRL = b.getFloat(base + 72),
            tyreTempRR = b.getFloat(base + 76),
            packetId = b.getInt(base + 80),
            steering = if (b.getInt(base + 84) != 0) b.getFloat(base + 88) else null,
            currentLapTimeMs = b.getInt(base + 92),
        )
    }
}
