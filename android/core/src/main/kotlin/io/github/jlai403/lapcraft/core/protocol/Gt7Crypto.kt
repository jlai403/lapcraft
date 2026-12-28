package io.github.jlai403.lapcraft.core.protocol

object Gt7Crypto {
    fun decrypt(datagram: ByteArray): ByteArray? = BloodTelemetry.nativeDecrypt(datagram)
}
