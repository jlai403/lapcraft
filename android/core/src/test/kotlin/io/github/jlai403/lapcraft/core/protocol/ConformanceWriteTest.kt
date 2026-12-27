package io.github.jlai403.lapcraft.core.protocol

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNotNull
import org.junit.jupiter.api.Test
import java.nio.file.Files
import java.nio.file.Path

class ConformanceWriteTest {
    @Test
    fun `canonical packet A fixture matches the shared corpus`() {
        val canonical = canonicalFixtureJson()
        val target = System.getenv("LAPCRAFT_WRITE_CONFORMANCE")
        if (target != null) {
            val file = Path.of(target, "protocol", "packet-a-basic.json")
            Files.createDirectories(file.parent)
            Files.writeString(file, canonical)
            return
        }

        val existing = javaClass.getResourceAsStream(FIXTURE_RESOURCE)?.use { it.readBytes().decodeToString() }
        assertNotNull(existing, "no stable expected values: missing $FIXTURE_RESOURCE")
        assertEquals(Json.parseToJsonElement(canonical), Json.parseToJsonElement(existing!!))
    }

    private fun canonicalFixtureJson(): String {
        val datagram = TestPacketFactory.packetA()
        val decoded = Gt7Decoder().decode(datagram, RECEIVED_AT_NANOS)
        check(decoded is DecodeResult.Success) { "packet A fixture failed to decode: $decoded" }
        val sample = decoded.sample
        val expected = buildJsonObject {
            put("speed_mps_bits", floatBits(sample.speedMps))
            put("throttle", sample.throttle)
            put("brake", sample.brake)
            put("gear", sample.gear)
            put("rpm_bits", floatBits(sample.rpm))
            put("position_x_bits", floatBits(sample.positionX))
            put("position_y_bits", floatBits(sample.positionY))
            put("position_z_bits", floatBits(sample.positionZ))
            put("lap_count", sample.lapCount)
            put("best_lap_time_ms", sample.bestLapTimeMs)
            put("last_lap_time_ms", sample.lastLapTimeMs)
            put("flags", sample.flags)
            put("car_code", sample.carCode)
            put("fuel_bits", floatBits(sample.fuel))
            put("tyre_temp_fl_bits", floatBits(sample.tyreTempFL))
            put("tyre_temp_fr_bits", floatBits(sample.tyreTempFR))
            put("tyre_temp_rl_bits", floatBits(sample.tyreTempRL))
            put("tyre_temp_rr_bits", floatBits(sample.tyreTempRR))
            put("packet_id", sample.packetId)
            put("steering_present", sample.steering != null)
        }
        val fixture = buildJsonObject {
            put("datagram_hex", hex(datagram))
            put("received_at_nanos", RECEIVED_AT_NANOS.toString())
            put("expected", expected)
        }
        val json = Json { prettyPrint = true }
        return json.encodeToString(JsonElement.serializer(), fixture) + "\n"
    }

    private fun floatBits(value: Float): String =
        value.toRawBits().toUInt().toString(16).padStart(8, '0')

    private fun hex(bytes: ByteArray): String = buildString(bytes.size * 2) {
        bytes.forEach { byte ->
            val value = byte.toInt() and 0xFF
            append(value.toString(16).padStart(2, '0'))
        }
    }

    private companion object {
        const val RECEIVED_AT_NANOS = 123_456_789L
        const val FIXTURE_RESOURCE = "/protocol/packet-a-basic.json"
    }
}
