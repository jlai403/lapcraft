package io.github.jlai403.lapcraft.core.session

import io.github.jlai403.lapcraft.core.events.EventKind
import io.github.jlai403.lapcraft.core.events.EventTag
import io.github.jlai403.lapcraft.core.lap.LapTimeSource
import io.github.jlai403.lapcraft.core.model.Sample
import io.github.jlai403.lapcraft.core.tire.TyreCompound
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNotNull
import org.junit.jupiter.api.Test
import java.io.ByteArrayOutputStream
import java.nio.file.Files
import java.nio.file.Path
import java.time.Instant

class SessionConformanceWriteTest {
    private val json = Json { encodeDefaults = true; prettyPrint = true; ignoreUnknownKeys = true }

    @Test
    fun `lap record fixture matches shared corpus`() {
        val canonical = record().let { json.encodeToString(it) }
        verifyFixture("records/lap-record-v3.json", canonical, "/records/lap-record-v3.json")
    }

    @Test
    fun `lap record v4 fixture matches shared corpus`() {
        val canonical = record().copy(
            schemaVersion = 4,
            published = PublishedRef(
                id = "lap-public-1",
                publishedAt = "2026-11-22T11:00:00Z",
                accountId = "account-1",
            ),
        ).let { json.encodeToString(it) }
        verifyFixture("records/lap-record-v4.json", canonical, "/records/lap-record-v4.json")
    }

    @Test
    fun `telemetry fixture matches shared corpus`() {
        val samples = listOf(
            sample(
                timeNanos = 1_000_000_000L,
                speedMps = 42.5f,
                throttle = 200,
                brake = 10,
                gear = 4,
                rpm = 7000f,
                positionX = 1.5f,
                positionY = -2.25f,
                positionZ = 3.75f,
                lastLapTimeMs = 90_000,
                bestLapTimeMs = 88_000,
                flags = 0x8001,
                carCode = 3474,
                fuel = 45.5f,
                tyreTempFL = 80f,
                tyreTempFR = 81f,
                tyreTempRL = 82f,
                tyreTempRR = 83f,
                steering = 0.25f,
                currentLapTimeMs = 1234,
            ),
            sample(
                timeNanos = 2_000_000_000L,
                speedMps = 10.0f,
                throttle = 0,
                brake = 255,
                gear = 1,
                rpm = 1200f,
                positionX = -1.5f,
                positionY = 0.5f,
                positionZ = -3.75f,
                lastLapTimeMs = 0,
                bestLapTimeMs = 0,
                flags = 1,
                carCode = 0,
                fuel = 0f,
                tyreTempFL = 0f,
                tyreTempFR = 0f,
                tyreTempRL = 0f,
                tyreTempRR = 0f,
                steering = null,
                currentLapTimeMs = 0,
            ),
        )
        val encoded = LapTelemetryCodec.encode(samples)
        val decoded = LapTelemetryCodec.decode(encoded)
        assertEquals(2, decoded.size)
        val canonical = buildJsonObject {
            put("telemetry_hex", hex(encoded))
            put("expected_samples", buildJsonArray {
                decoded.forEach { sample ->
                    add(buildJsonObject {
                        put("time_nanos", sample.timeNanos.toString())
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
                        put("steering_bits", floatBits(sample.steering ?: 0f))
                        put("current_lap_time_ms", sample.currentLapTimeMs)
                    })
                }
            })
        }
        val text = json.encodeToString(JsonElement.serializer(), canonical) + "\n"
        verifyFixture("telemetry/lap-telemetry-v2.json", text, "/telemetry/lap-telemetry-v2.json")
    }


    @Test
    fun `library archive fixture matches shared corpus`() {
        val root = Files.createTempDirectory("lapcraft-archive-fixture").toFile()
        try {
            val store = LapStore(root)
            val id = LapId("lap-archive-1")
            val record = LapRecord(
                capturedAt = "2026-11-22T10:00:00Z",
                lapTimeMs = 90_000,
                trackId = "suzuka",
                trackLabel = "Suzuka Circuit",
                carCode = 3474,
                carName = "Honda NSX",
                startTickNanos = 1_000_000_000L,
                endTickNanos = 91_000_000_000L,
                driverPsnId = "driver_1",
                tyre = TyreCompound.RACING_SOFT,
                tcs = 2,
                brakeBalance = -1,
                lapCount = 1,
            )
            store.save(id, record)
            store.writeSamples(
                id,
                listOf(
                    sample(
                        timeNanos = 1_000_000_000L,
                        speedMps = 42.5f,
                        throttle = 200,
                        brake = 10,
                        gear = 4,
                        rpm = 7000f,
                        positionX = 1.5f,
                        positionY = -2.25f,
                        positionZ = 3.75f,
                        lastLapTimeMs = 90_000,
                        bestLapTimeMs = 88_000,
                        flags = 1,
                        carCode = 3474,
                        fuel = 45.5f,
                        tyreTempFL = 80f,
                        tyreTempFR = 81f,
                        tyreTempRL = 82f,
                        tyreTempRR = 83f,
                        steering = 0.25f,
                        currentLapTimeMs = 1234,
                    ),
                ),
            )
            val lapDir = store.lapDir(id)
            java.io.File(lapDir, "replay.mp4").writeBytes(byteArrayOf(1, 2, 3, 4, 5))
            val bytes = ByteArrayOutputStream().use { out ->
                LibraryArchive.export(
                    rootDir = root,
                    laps = listOf(id),
                    profiles = emptyList(),
                    out = out,
                    now = Instant.parse("2026-11-22T11:00:00Z"),
                )
                out.toByteArray()
            }
            val target = System.getenv("LAPCRAFT_WRITE_CONFORMANCE")
            if (target != null) {
                val file = Path.of(target, "archive", "library-format2.zip")
                Files.createDirectories(file.parent)
                Files.write(file, bytes)
            } else {
                val existing = javaClass.getResourceAsStream("/archive/library-format2.zip")?.use { it.readBytes() }
                assertNotNull(existing, "missing conformance resource /archive/library-format2.zip")
                assert(bytes.contentEquals(existing!!)) { "library archive fixture differs from canonical bytes" }
            }
        } finally {
            root.deleteRecursively()
        }
    }

    private fun verifyFixture(relative: String, canonical: String, resource: String) {
        val target = System.getenv("LAPCRAFT_WRITE_CONFORMANCE")
        if (target != null) {
            val file = Path.of(target, relative)
            Files.createDirectories(file.parent)
            Files.writeString(file, canonical)
            return
        }
        val existing = javaClass.getResourceAsStream(resource)?.use { it.readBytes().decodeToString() }
        assertNotNull(existing, "missing conformance resource $resource")
        assertEquals(Json.parseToJsonElement(canonical), Json.parseToJsonElement(existing!!))
    }

    private fun record() = LapRecord(
        schemaVersion = 3,
        capturedAt = "2026-11-22T10:00:00Z",
        lapTimeMs = 90_000,
        lapTimeSource = LapTimeSource.Reported,
        trackId = "suzuka",
        trackLabel = "Suzuka Circuit",
        carCode = 3474,
        carName = "Honda NSX",
        startTickNanos = 1_000_000_000L,
        endTickNanos = 91_000_000_000L,
        sampleRateHz = 60,
        leadInMs = 120,
        driverPsnId = "driver_1",
        driverCountry = "JP",
        event = EventTag(
            id = "daily-1",
            kind = EventKind.Daily,
            label = "Daily Race A",
            series = "Daily",
            round = 2,
            carClass = "Gr.3",
            auto = true,
            startMs = 1_700_000_000_000L,
            endMs = 1_700_003_600_000L,
        ),
        tyre = TyreCompound.RACING_SOFT,
        tcs = 2,
        brakeBalance = -1,
        lapCount = 3,
        origin = LapOrigin.Captured,
        published = PublishedRef(id = "lap-public-1", publishedAt = "2026-11-22T11:00:00Z"),
    )

    private fun sample(
        timeNanos: Long,
        speedMps: Float,
        throttle: Int,
        brake: Int,
        gear: Int,
        rpm: Float,
        positionX: Float,
        positionY: Float,
        positionZ: Float,
        lastLapTimeMs: Int,
        bestLapTimeMs: Int,
        flags: Int,
        carCode: Int,
        fuel: Float,
        tyreTempFL: Float,
        tyreTempFR: Float,
        tyreTempRL: Float,
        tyreTempRR: Float,
        steering: Float?,
        currentLapTimeMs: Int,
    ) = Sample(
        timeNanos = timeNanos,
        speedMps = speedMps,
        throttle = throttle,
        brake = brake,
        gear = gear,
        rpm = rpm,
        positionX = positionX,
        positionY = positionY,
        positionZ = positionZ,
        lapCount = 2,
        bestLapTimeMs = bestLapTimeMs,
        lastLapTimeMs = lastLapTimeMs,
        flags = flags,
        carCode = carCode,
        fuel = fuel,
        tyreTempFL = tyreTempFL,
        tyreTempFR = tyreTempFR,
        tyreTempRL = tyreTempRL,
        tyreTempRR = tyreTempRR,
        packetId = 7,
        steering = steering,
        currentLapTimeMs = currentLapTimeMs,
    )

    private fun floatBits(value: Float): String =
        value.toRawBits().toUInt().toString(16).padStart(8, '0')

    private fun hex(bytes: ByteArray): String = buildString(bytes.size * 2) {
        bytes.forEach { byte ->
            val value = byte.toInt() and 0xFF
            append(value.toString(16).padStart(2, '0'))
        }
    }
}
