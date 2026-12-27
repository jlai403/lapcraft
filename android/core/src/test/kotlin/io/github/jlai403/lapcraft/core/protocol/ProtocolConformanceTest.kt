package io.github.jlai403.lapcraft.core.protocol

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNotNull
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Test

class ProtocolConformanceTest {
    @Test
    fun `packet A fixture decodes to the recorded sample fields`() {
        val fixture = loadFixture()
        val datagram = hexToBytes(fixture.getValue("datagram_hex").jsonPrimitive.content)
        val receivedAtNanos = fixture.getValue("received_at_nanos").jsonPrimitive.content.toLong()
        val expected = fixture.getValue("expected").jsonObject

        val decoded = Gt7Decoder().decode(datagram, receivedAtNanos)
        assertNotNull(decoded)
        val sample = (decoded as DecodeResult.Success).sample

        assertFloatBits(expected, "speed_mps_bits", sample.speedMps, "speedMps")
        assertEquals(expected.getValue("throttle").jsonPrimitive.int, sample.throttle)
        assertEquals(expected.getValue("brake").jsonPrimitive.int, sample.brake)
        assertEquals(expected.getValue("gear").jsonPrimitive.int, sample.gear)
        assertFloatBits(expected, "rpm_bits", sample.rpm, "rpm")
        assertFloatBits(expected, "position_x_bits", sample.positionX, "positionX")
        assertFloatBits(expected, "position_y_bits", sample.positionY, "positionY")
        assertFloatBits(expected, "position_z_bits", sample.positionZ, "positionZ")
        assertEquals(expected.getValue("lap_count").jsonPrimitive.int, sample.lapCount)
        assertEquals(expected.getValue("best_lap_time_ms").jsonPrimitive.int, sample.bestLapTimeMs)
        assertEquals(expected.getValue("last_lap_time_ms").jsonPrimitive.int, sample.lastLapTimeMs)
        assertEquals(expected.getValue("flags").jsonPrimitive.int, sample.flags)
        assertEquals(expected.getValue("car_code").jsonPrimitive.int, sample.carCode)
        assertFloatBits(expected, "fuel_bits", sample.fuel, "fuel")
        assertFloatBits(expected, "tyre_temp_fl_bits", sample.tyreTempFL, "tyreTempFL")
        assertFloatBits(expected, "tyre_temp_fr_bits", sample.tyreTempFR, "tyreTempFR")
        assertFloatBits(expected, "tyre_temp_rl_bits", sample.tyreTempRL, "tyreTempRL")
        assertFloatBits(expected, "tyre_temp_rr_bits", sample.tyreTempRR, "tyreTempRR")
        assertEquals(expected.getValue("packet_id").jsonPrimitive.int, sample.packetId)
        assertFalse(expected.getValue("steering_present").jsonPrimitive.boolean)
        assertNull(sample.steering)
        assertEquals(receivedAtNanos, sample.timeNanos)
        assertEquals(0, sample.currentLapTimeMs)
    }

    private fun loadFixture(): JsonObject {
        val stream = javaClass.getResourceAsStream(FIXTURE_RESOURCE)
        assertNotNull(stream, "missing resource $FIXTURE_RESOURCE")
        val text = stream!!.use { it.readBytes().decodeToString() }
        return Json.parseToJsonElement(text).jsonObject
    }

    private fun assertFloatBits(expected: JsonObject, key: String, actual: Float, label: String) {
        val expectedBits = expected.getValue(key).jsonPrimitive.content.toLong(16).toInt()
        assertEquals(expectedBits, actual.toRawBits(), label)
    }

    private fun hexToBytes(hex: String): ByteArray {
        require(hex.length % 2 == 0) { "odd-length hex" }
        return ByteArray(hex.length / 2) { index ->
            hex.substring(index * 2, index * 2 + 2).toInt(16).toByte()
        }
    }

    private companion object {
        const val FIXTURE_RESOURCE = "/protocol/packet-a-basic.json"
    }
}
