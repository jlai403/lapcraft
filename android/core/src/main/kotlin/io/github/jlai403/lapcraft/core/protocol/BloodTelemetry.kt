package io.github.jlai403.lapcraft.core.protocol

import io.github.jlai403.lapcraft.core.model.Sample
import java.nio.ByteBuffer
import java.nio.ByteOrder

internal object BloodTelemetry {
    init {
        System.loadLibrary("lapcraft_blood_jni")
    }

    @JvmStatic external fun nativeDecrypt(datagram: ByteArray): ByteArray?

    @JvmStatic external fun nativeDecode(datagram: ByteArray, receivedAtNanos: Long, out: ByteArray): Int

    @JvmStatic external fun nativeParse(decrypted: ByteArray, receivedAtNanos: Long, out: ByteArray): Int

    fun unpackSample(out: ByteArray): Sample {
        val b = ByteBuffer.wrap(out).order(ByteOrder.LITTLE_ENDIAN)
        return Sample(
            timeNanos = b.getLong(0),
            speedMps = b.getFloat(8),
            throttle = b.getInt(12),
            brake = b.getInt(16),
            gear = b.getInt(20),
            rpm = b.getFloat(24),
            positionX = b.getFloat(28),
            positionY = b.getFloat(32),
            positionZ = b.getFloat(36),
            lapCount = b.getInt(40),
            bestLapTimeMs = b.getInt(44),
            lastLapTimeMs = b.getInt(48),
            flags = b.getInt(52),
            carCode = b.getInt(56),
            fuel = b.getFloat(60),
            tyreTempFL = b.getFloat(64),
            tyreTempFR = b.getFloat(68),
            tyreTempRL = b.getFloat(72),
            tyreTempRR = b.getFloat(76),
            packetId = b.getInt(80),
            steering = if (b.getInt(84) != 0) b.getFloat(88) else null,
            currentLapTimeMs = b.getInt(92),
        )
    }
}
