package io.github.jlai403.lapcraft.community.api

import io.github.jlai403.lapcraft.community.publish.PublishLap
import io.github.jlai403.lapcraft.community.publish.PublishReport
import io.github.jlai403.lapcraft.community.support.ConformanceHarness
import io.github.jlai403.lapcraft.core.model.Sample
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapRecord
import io.github.jlai403.lapcraft.core.session.LapStore
import io.github.jlai403.lapcraft.core.session.LapTelemetryCodec
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.condition.EnabledIfEnvironmentVariable
import org.junit.jupiter.api.io.TempDir
import java.io.File
import java.nio.file.Path
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

@EnabledIfEnvironmentVariable(named = "LAPCRAFT_TEST_API_URL", matches = ".+")
class CommunityApiIntegrationTest {
    private val baseUrl: String get() = System.getenv("LAPCRAFT_TEST_API_URL")

    @Test
    fun `publishes a local lap through the real api`(@TempDir root: Path) = runBlocking {
        val fixtures = ConformanceHarness(baseUrl)
        fixtures.reset()
        val owner = fixtures.createAccount(
            buildJsonObject {
                put("id", "acct-publisher")
                put("email", "publisher@example.com")
                put("psn", "Publisher")
                put("sessionToken", "token-publisher")
                put("lastLoginAt", "2026-12-19T12:15:00.000Z")
            },
        )
        val store = LapStore(root.toFile())
        val id = LapId("lap-published")
        val record = LapRecord(
            capturedAt = "2026-12-11T20:00:00Z",
            lapTimeMs = 10_000,
            trackId = "6e378b",
            trackLabel = "Suzuka Circuit",
            carCode = 3529,
            carName = "Dallara SF23",
            startTickNanos = 0,
            endTickNanos = 10_000_000_000,
            sampleRateHz = 60,
            driverPsnId = "Publisher",
            driverCountry = "CA",
        )
        store.save(id, record)
        val samples = (0..600).map { index ->
            val seconds = index / 60.0
            val angle = 2 * PI * seconds / 10
            Sample(
                timeNanos = (seconds * 1_000_000_000).toLong(),
                speedMps = (2 * PI * 100 / 10).toFloat(),
                throttle = 200,
                brake = 0,
                gear = 3,
                rpm = 6000f,
                positionX = (100 * cos(angle)).toFloat(),
                positionY = 0f,
                positionZ = (100 * sin(angle)).toFloat(),
                lapCount = 1,
                bestLapTimeMs = 0,
                lastLapTimeMs = 10_000,
                flags = 1,
                carCode = 3529,
                fuel = 10f,
                tyreTempFL = 80f,
                tyreTempFR = 80f,
                tyreTempRL = 80f,
                tyreTempRR = 80f,
                packetId = 0,
                steering = 0f,
                currentLapTimeMs = ((seconds * 1000).toInt()).coerceAtMost(10_000),
            )
        }
        File(root.toFile(), "laps/lap-published").mkdirs()
        File(root.toFile(), "laps/lap-published/lap.gt7lap").writeBytes(LapTelemetryCodec.encode(samples))
        val api = HttpCommunityApi(baseUrl) { owner.token }

        val result = PublishLap(store, api, owner.id).publish(id)

        assertTrue(result is CommunityOutcome.Ok<*>, "publish failed: $result")
        val report = (result as CommunityOutcome.Ok<PublishReport>).value
        val statusOutcome = api.publishStatus(report.id)
        assertTrue(statusOutcome is CommunityOutcome.Ok, "status failed: $statusOutcome")
        val status = (statusOutcome as CommunityOutcome.Ok).value
        assertEquals("published", status.state)
        assertEquals(report.id, store.load(id)?.published?.id)
        assertEquals(owner.id, store.load(id)?.published?.accountId)
    }
}
