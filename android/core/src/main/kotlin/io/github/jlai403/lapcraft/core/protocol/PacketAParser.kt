package io.github.jlai403.lapcraft.core.protocol

import io.github.jlai403.lapcraft.core.model.Sample

object PacketAParser {
    fun parse(decrypted: ByteArray, receivedAtNanos: Long): Sample {
        val out = ByteArray(96)
        check(BloodTelemetry.nativeParse(decrypted, receivedAtNanos, out) == 1) { "packet too short" }
        return BloodTelemetry.unpackSample(out)
    }
}
