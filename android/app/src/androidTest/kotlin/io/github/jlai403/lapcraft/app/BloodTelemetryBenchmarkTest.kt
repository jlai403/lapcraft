package io.github.jlai403.lapcraft.app

import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import io.github.jlai403.lapcraft.core.capture.CaptureState
import io.github.jlai403.lapcraft.core.clip.HudRead
import io.github.jlai403.lapcraft.core.clip.HudSync
import io.github.jlai403.lapcraft.core.hud.HudGlyphReader
import io.github.jlai403.lapcraft.core.capture.LapSink
import io.github.jlai403.lapcraft.core.lap.CurrentLap
import io.github.jlai403.lapcraft.core.lap.LapBoundary
import io.github.jlai403.lapcraft.core.model.Sample
import io.github.jlai403.lapcraft.core.protocol.DecodeResult
import io.github.jlai403.lapcraft.core.protocol.Gt7Crypto
import io.github.jlai403.lapcraft.core.protocol.Gt7Decoder
import io.github.jlai403.lapcraft.core.protocol.Gt7PacketFormat
import io.github.jlai403.lapcraft.core.protocol.Gt7Protocol
import io.github.jlai403.lapcraft.core.protocol.PacketAParser
import io.github.jlai403.lapcraft.core.protocol.TelemetryDecoder
import io.github.jlai403.lapcraft.core.telemetry.TelemetryFeedResult
import io.github.jlai403.lapcraft.core.telemetry.TelemetrySession
import org.bouncycastle.crypto.engines.Salsa20Engine
import org.bouncycastle.crypto.params.KeyParameter
import org.bouncycastle.crypto.params.ParametersWithIV
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.Locale

@RunWith(AndroidJUnit4::class)
class BloodTelemetryBenchmarkTest {
    @Test
    fun decodesFixtureThroughPackagedBloodLibraries() {
        val packet = fixturePacket()
        val result = Gt7Decoder().decode(packet, FIXTURE_RECEIVED_AT_NANOS)
        assertTrue(result is DecodeResult.Success)
        val sample = (result as DecodeResult.Success).sample
        assertEquals(42.5f, sample.speedMps, 0f)
        assertEquals(2, sample.lapCount)
        assertEquals(90_000, sample.lastLapTimeMs)
        assertEquals(7, sample.packetId)
        assertEquals(FIXTURE_RECEIVED_AT_NANOS, sample.timeNanos)
        assertNull(sample.steering)
        assertEquals(LegacyTelemetryDecoder.decode(packet, FIXTURE_RECEIVED_AT_NANOS) as DecodeResult.Success, result)

        val decrypted = Gt7Crypto.decrypt(packet)
        assertNotNull(decrypted)
        assertEquals(0x47375330, ByteBuffer.wrap(decrypted!!).order(ByteOrder.LITTLE_ENDIAN).getInt(0))
        assertEquals(sample, PacketAParser.parse(decrypted, FIXTURE_RECEIVED_AT_NANOS))
        assertEquals(DecodeResult.Invalid("unsupported-size:123"), Gt7Decoder().decode(ByteArray(123), FIXTURE_RECEIVED_AT_NANOS))
    }

    @Test
    fun telemetrySessionWorksThroughPackagedLibraries() {
        val session = TelemetrySession(LapSink { _, _ -> "s1" })
        val decoded = session.feed(fixturePacket(), FIXTURE_RECEIVED_AT_NANOS)
        assertTrue(decoded is TelemetryFeedResult.Success)
        val sample = (decoded as TelemetryFeedResult.Success).sample
        assertEquals(7, sample.packetId)
        val current = session.currentLap
        assertTrue(current is CurrentLap.MidLap)
        val start = (current as CurrentLap.MidLap).startNanos
        assertEquals(FIXTURE_RECEIVED_AT_NANOS, start)
        session.requestCapture(start)
        assertEquals(CaptureState.Capturing, session.capture.value)
        session.onBoundary(LapBoundary(2, start, start + 90_000_000_000L, 90_000))
        assertEquals(CaptureState.Rejected("Lap started before the app connected"), session.capture.value)
        assertTrue(session.feed(ByteArray(123), 1L) is TelemetryFeedResult.Invalid)
        assertEquals(1L, session.decodeErrors)
        assertEquals(1L, session.acceptedPackets)
        assertEquals("123 unsupported-size:123", session.lastFailure())
        session.cancelCapture()
        assertEquals(CaptureState.Idle, session.capture.value)
        session.close()
    }

    @Test
    fun hudHelpersWorkThroughPackagedLibraries() {
        assertEquals(
            19_889L,
            HudSync.impliedStartMs(HudRead(clipMs = 30_000, timerMs = 10_000), 90_000, 91_000),
        )
        assertEquals("1:35.842", HudGlyphReader.formatTimer(95_842))
        assertEquals(
            listOf(10_000L, 34_000L, 52_000L, 88_000L),
            HudSync.keyframeProbes(
                listOf(10_100L, 33_400L, 52_900L, 88_800L),
                (0..60).map { it * 2_000L },
                10_000L,
                110_000L,
            ),
        )
    }

    @Test
    fun benchmarksBloodAgainstLegacyKotlinDecoder() {
        val packet = fixturePacket()
        val blood = Gt7Decoder()
        val legacy = LegacyTelemetryDecoder
        val bloodMedian = measure("blood-decode") { i ->
            val result = blood.decode(packet, i.toLong()) as DecodeResult.Success
            result.sample.packetId.toLong()
        }
        val legacyMedian = measure("legacy-kotlin-decode") { i ->
            val result = legacy.decode(packet, i.toLong()) as DecodeResult.Success
            result.sample.packetId.toLong()
        }
        Log.i(TAG, "summary bloodMedianNs=${format(bloodMedian)} legacyMedianNs=${format(legacyMedian)} speedup=${format(legacyMedian / bloodMedian)}")
    }

    @Test
    fun benchmarksBloodDecryptAndParseSeparately() {
        val packet = fixturePacket()
        val bloodDecrypted = Gt7Crypto.decrypt(packet)
        assertNotNull(bloodDecrypted)
        val decrypted = bloodDecrypted!!
        val decryptMedian = measure("blood-decrypt") { Gt7Crypto.decrypt(packet)!!.size.toLong() }
        val parseMedian = measure("blood-parse") { i -> PacketAParser.parse(decrypted, i.toLong()).packetId.toLong() }
        Log.i(TAG, "summary decryptMedianNs=${format(decryptMedian)} parseMedianNs=${format(parseMedian)}")
    }

    private fun measure(label: String, operation: (Int) -> Long): Double {
        var checksum = 0L
        repeat(WARMUP) { i ->
            checksum += operation(i)
        }
        val samples = DoubleArray(ROUNDS)
        for (round in 0 until ROUNDS) {
            val start = System.nanoTime()
            repeat(ITERATIONS) { i ->
                checksum += operation(i)
            }
            samples[round] = (System.nanoTime() - start).toDouble() / ITERATIONS
        }
        assertTrue(checksum != 0L)
        val sorted = samples.sorted()
        val median = sorted[sorted.size / 2]
        Log.i(TAG, "$label iterations=$ITERATIONS rounds=$ROUNDS medianNs=${format(median)} samplesNs=${samples.joinToString(",") { format(it) }}")
        return median
    }

    private fun fixturePacket(): ByteArray {
        val assets = InstrumentationRegistry.getInstrumentation().context.assets
        val text = assets.open("packet-a-basic.json").bufferedReader().use { it.readText() }
        val hex = JSONObject(text).getString("datagram_hex")
        return ByteArray(hex.length / 2) { index ->
            hex.substring(index * 2, index * 2 + 2).toInt(16).toByte()
        }
    }

    private fun format(value: Double): String = String.format(Locale.US, "%.1f", value)

    private object LegacyTelemetryDecoder : TelemetryDecoder {
        override fun decode(datagram: ByteArray, receivedAtNanos: Long): DecodeResult {
            if (datagram.size !in Gt7Protocol.PACKET_SIZES) {
                return DecodeResult.Invalid("unsupported-size:${datagram.size}")
            }
            val decrypted = decrypt(datagram) ?: return DecodeResult.Invalid("decrypt-or-magic")
            return DecodeResult.Success(parse(decrypted, receivedAtNanos))
        }

        private fun decrypt(datagram: ByteArray): ByteArray? {
            if (datagram.size < 68) return null
            val preferred = Gt7PacketFormat.forSize(datagram.size)
            val candidates = if (preferred == null) {
                Gt7PacketFormat.entries
            } else {
                listOf(preferred) + Gt7PacketFormat.entries.filter { it != preferred }
            }
            for (format in candidates) {
                val decrypted = decryptWith(datagram, format.xor)
                if (decrypted != null) return decrypted
            }
            return null
        }

        private fun decryptWith(datagram: ByteArray, xor: Int): ByteArray? {
            val buffer = ByteBuffer.wrap(datagram).order(ByteOrder.LITTLE_ENDIAN)
            val iv1 = buffer.getInt(0x40)
            val iv2 = iv1 xor xor
            val nonce = ByteBuffer.allocate(8)
                .order(ByteOrder.LITTLE_ENDIAN)
                .putInt(iv2)
                .putInt(iv1)
                .array()
            val engine = Salsa20Engine()
            engine.init(false, ParametersWithIV(KeyParameter(Gt7Protocol.KEY), nonce))
            val decrypted = ByteArray(datagram.size)
            engine.processBytes(datagram, 0, datagram.size, decrypted, 0)
            val magic = ByteBuffer.wrap(decrypted).order(ByteOrder.LITTLE_ENDIAN).getInt(0)
            return if (magic == Gt7Protocol.MAGIC) decrypted else null
        }

        private fun parse(decrypted: ByteArray, receivedAtNanos: Long): Sample {
            val b = ByteBuffer.wrap(decrypted).order(ByteOrder.LITTLE_ENDIAN)
            return Sample(
                timeNanos = receivedAtNanos,
                speedMps = b.getFloat(0x4C),
                throttle = decrypted[0x91].toInt() and 0xFF,
                brake = decrypted[0x92].toInt() and 0xFF,
                gear = decrypted[0x90].toInt() and 0x0F,
                rpm = b.getFloat(0x3C),
                positionX = b.getFloat(0x04),
                positionY = b.getFloat(0x08),
                positionZ = b.getFloat(0x0C),
                lapCount = b.getShort(0x74).toInt(),
                bestLapTimeMs = b.getInt(0x78),
                lastLapTimeMs = b.getInt(0x7C),
                flags = b.getShort(0x8E).toInt() and 0xFFFF,
                carCode = b.getInt(0x124),
                fuel = b.getFloat(0x44),
                tyreTempFL = b.getFloat(0x60),
                tyreTempFR = b.getFloat(0x64),
                tyreTempRL = b.getFloat(0x68),
                tyreTempRR = b.getFloat(0x6C),
                packetId = b.getInt(0x70),
                steering = steering(decrypted.size, b),
                currentLapTimeMs = 0,
            )
        }

        private fun steering(packetSize: Int, b: ByteBuffer): Float? {
            if (packetSize < 0x128 + 4) return null
            val radians = b.getFloat(0x128)
            if (!radians.isFinite()) return null
            return (radians / Math.PI.toFloat()).coerceIn(-1f, 1f)
        }
    }

    private companion object {
        const val TAG = "BloodBench"
        const val FIXTURE_RECEIVED_AT_NANOS = 123_456_789L
        const val WARMUP = 50_000
        const val ROUNDS = 9
        const val ITERATIONS = 20_000
    }
}
