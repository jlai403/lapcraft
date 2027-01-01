package io.github.jlai403.lapcraft.community.api

import io.github.jlai403.lapcraft.community.fetch.FetchLap
import io.github.jlai403.lapcraft.community.publish.PublishLap
import io.github.jlai403.lapcraft.community.publish.PublishReport
import io.github.jlai403.lapcraft.community.support.TestApi
import io.github.jlai403.lapcraft.core.model.Sample
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapRecord
import io.github.jlai403.lapcraft.core.session.LapStore
import io.github.jlai403.lapcraft.core.session.LapTelemetryCodec
import kotlinx.coroutines.runBlocking
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNotNull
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
    fun `profile settings board fetch and clip work against the real api`(@TempDir root: Path) = runBlocking {
        val fixtures = TestApi(baseUrl)
        fixtures.reset()
        val seeded = fixtures.seed(
            accounts = listOf(
                fixtures.account().id("acct-owner").email("owner@example.com").psn("Owner_One").token("token-owner"),
                fixtures.account().id("acct-rival").email("rival@example.com").psn("Rival_One").token("token-rival"),
            ),
            laps = listOf(
                fixtures.publishedLap()
                    .id("lap-rival")
                    .owner("acct-rival")
                    .time(95_842)
                    .track("suzuka", "Suzuka Circuit")
                    .car(3529, "Dallara SF23")
                    .driver("Rival_One", "JP")
                    .telemetry("gt7lap-telemetry", sampleCount = 12)
                    .clip("replay-bytes"),
            ),
        )
        val owner = seeded.accounts[0]
        val rival = seeded.accounts[1]
        val lap = seeded.laps.single()

        val api = HttpCommunityApi(baseUrl) { owner.token }
        assertEquals(
            CommunityOutcome.Ok(AccountProfile("acct-owner", "owner@example.com", "Owner_One")),
            api.me(),
        )
        assertEquals(
            CommunityOutcome.Ok(AccountProfile("acct-owner", "owner@example.com", "Owner_New")),
            api.setPsn("Owner_New"),
        )
        assertEquals(CommunityOutcome.Ok(mapOf("imperial_units" to "true")), api.putSettings(mapOf("imperial_units" to "true")))
        assertEquals(CommunityOutcome.Ok(mapOf("imperial_units" to "true")), api.settings())

        val board = (api.browse("suzuka", null, null, null, BoardSort.Fastest, null) as CommunityOutcome.Ok).value
        val row = board.laps.single()
        assertEquals(lap.id, row.id)
        assertEquals("Suzuka Circuit", row.trackLabel)
        assertEquals("Rival_One", row.driverPsnId)
        assertEquals("JP", row.driverCountry)
        assertTrue(row.hasClip)

        val rivalApi = HttpCommunityApi(baseUrl) { rival.token }
        val own = (rivalApi.ownLaps() as CommunityOutcome.Ok).value
        assertEquals(listOf("lap-rival"), own.laps.map { it.id })

        val fetched = (api.fetch("lap-rival") as CommunityOutcome.Ok).value
        assertEquals("lap-rival", fetched.id)
        assertEquals("Suzuka Circuit", fetched.record.trackLabel)
        assertEquals("Rival_One", fetched.record.driverPsnId)
        assertEquals(LapOrigin.Fetched, fetched.record.origin)
        assertEquals("gt7lap-telemetry", fetched.telemetry.decodeToString())

        val clipFile = File(root.toFile(), "replay.mp4")
        assertEquals(CommunityOutcome.Ok(12L), api.downloadClip("lap-rival", clipFile))
        assertEquals("replay-bytes", clipFile.readText())

        val store = LapStore(File(root.toFile(), "library"))
        val report = (FetchLap(store, api).fetch("lap-rival") as CommunityOutcome.Ok).value
        assertEquals("lap-rival", report.id)
        val summary = store.summaries().single()
        assertEquals(LapOrigin.Fetched, summary.origin)
        assertEquals("Rival_One", summary.driverPsnId)
        assertTrue(summary.actions.isEmpty())
        assertNotNull(store.readTelemetryBytes(LapId("lap-rival")))
    }

    @Test
    fun `email code sign in works against the real api`() = runBlocking {
        val fixtures = TestApi(baseUrl)
        fixtures.reset()
        fixtures.account().id("acct-otp").email("otp@example.com").psn("Otp_Driver").create()
        val anonymous = HttpCommunityApi(baseUrl) { null }

        assertEquals(CommunityOutcome.Ok(Unit), anonymous.requestCode("otp@example.com"))
        val code = fixtures.otp("otp@example.com")
        val token = (anonymous.signIn("otp@example.com", code) as CommunityOutcome.Ok).value

        val signedIn = HttpCommunityApi(baseUrl) { token }
        val profile = (signedIn.me() as CommunityOutcome.Ok).value
        assertEquals("acct-otp", profile.id)
        assertEquals("otp@example.com", profile.email)
        assertEquals("Otp_Driver", profile.psn)
    }

    @Test
    fun `publishes a local lap through the real api`(@TempDir root: Path) = runBlocking {
        val fixtures = TestApi(baseUrl)
        fixtures.reset()
        val owner = fixtures.account().id("acct-publisher").email("publisher@example.com").psn("Publisher").token("token-publisher").create()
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
