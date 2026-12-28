package io.github.jlai403.lapcraft.community.api

import com.sun.net.httpserver.HttpServer
import io.github.jlai403.lapcraft.core.events.EventKind
import kotlinx.coroutines.runBlocking
import org.junit.jupiter.api.AfterEach
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import java.net.InetSocketAddress
import java.io.File
import java.nio.file.Path
import org.junit.jupiter.api.io.TempDir

class HttpCommunityApiTest {
    @TempDir
    lateinit var root: Path

    private val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
    private var body = ""
    private var method = ""
    private var path = ""
    private var query = ""
    private var authorization = ""

    @AfterEach
    fun stop() {
        server.stop(0)
    }

    private fun start(response: String): String {
        server.createContext("/") { exchange ->
            method = exchange.requestMethod
            path = exchange.requestURI.path
            query = exchange.requestURI.rawQuery.orEmpty()
            authorization = exchange.requestHeaders.getFirst("Authorization").orEmpty()
            body = exchange.requestBody.readBytes().decodeToString()
            val bytes = response.encodeToByteArray()
            exchange.responseHeaders.add("Content-Type", "application/json")
            exchange.sendResponseHeaders(200, bytes.size.toLong())
            exchange.responseBody.use { it.write(bytes) }
        }
        server.start()
        return "http://127.0.0.1:${server.address.port}"
    }

    @Test
    fun `me reads the account profile`() = runBlocking {
        val api = HttpCommunityApi(start("""{"id":"a","email":"driver@example.com","psn":"Skino"}""")) { "token" }

        val result = api.me()

        assertEquals(CommunityOutcome.Ok(AccountProfile("a", "driver@example.com", "Skino")), result)
        assertEquals("GET", method)
        assertEquals("/v1/me", path)
        assertEquals("Bearer token", authorization)
    }

    @Test
    fun `setPsn sends the value and an empty value clears it`() = runBlocking {
        val api = HttpCommunityApi(start("""{"id":"a","email":"driver@example.com","psn":null}""")) { "token" }

        val updated = api.setPsn("Skino2024")
        assertEquals(CommunityOutcome.Ok(AccountProfile("a", "driver@example.com", null)), updated)
        assertEquals("PUT", method)
        assertEquals("/v1/me", path)
        assertTrue(body.contains("\"psn\":\"Skino2024\""))

        api.setPsn(null)
        assertTrue(body.contains("\"psn\":null"))
    }

    @Test
    fun `settings round-trips a map`() = runBlocking {
        val api = HttpCommunityApi(
            start("""{"settings":{"imperial_units":"true","chart_window_seconds":"5"}}"""),
        ) { "token" }

        assertEquals(
            CommunityOutcome.Ok(mapOf("imperial_units" to "true", "chart_window_seconds" to "5")),
            api.settings(),
        )
        assertEquals("GET", method)
        assertEquals("/v1/me/settings", path)

        api.putSettings(mapOf("imperial_units" to "false"))
        assertEquals("PUT", method)
        assertEquals("/v1/me/settings", path)
        assertTrue(body.contains("\"imperial_units\":\"false\""))
    }

    @Test
    fun `beginClip sends the size and reads the ticket`() = runBlocking {
        val api = HttpCommunityApi(
            start("""{"uploadId":"u1","partBytes":8388608,"maxBytes":524288000}"""),
        ) { "token" }

        val result = api.beginClip("lap-1", 1234)

        assertEquals(CommunityOutcome.Ok(ClipTicket("u1", 8_388_608, 524_288_000L)), result)
        assertEquals("POST", method)
        assertEquals("/v1/laps/lap-1/clip", path)
        assertTrue(body.contains("\"bytes\":1234"))
    }

    @Test
    fun `publishStatus reads clip availability`() = runBlocking {
        val api = HttpCommunityApi(
            start(
                """{"id":"lap-1","state":"published","check":{"status":"ok"},"lapTimeMs":95842,""" +
                    """"spanMs":95842,"sampleRateHz":60,"trackId":"suzuka","trackLabel":"Suzuka Circuit",""" +
                    """"carCode":3529,"carName":"Dallara SF23","driverPsnId":"Skino","capturedAt":"2026-12-11T20:00:00.000Z",""" +
                    """"tyre":null,"tcs":null,"brakeBalance":null,"event":null,"telemetry":null,""" +
                    """"hasClip":true,"publishedAt":"2026-12-11T20:00:10.000Z"}""",
            ),
        ) { "token" }

        val result = api.publishStatus("lap-1")

        assertEquals(
            CommunityOutcome.Ok(RemoteLap("lap-1", "published", "2026-12-11T20:00:10.000Z", hasClip = true)),
            result,
        )
        assertEquals("GET", method)
        assertEquals("/v1/laps/lap-1", path)
    }

    @Test
    fun `downloadClip writes the body to the target`() = runBlocking {
        val api = HttpCommunityApi(start("clip-bytes")) { "token" }
        val target = File(root.toFile(), "replay.mp4")

        val result = api.downloadClip("lap-1", target)

        assertEquals(CommunityOutcome.Ok(10L), result)
        assertEquals("clip-bytes", target.readText())
        assertEquals("/v1/laps/lap-1/clip", path)
    }

    @Test
    fun `browse sends the search and reads a page`() = runBlocking {
        val api = HttpCommunityApi(
            start(
                """{"laps":[{"id":"l1","lapTimeMs":95842,"trackId":"suzuka",""" +
                    """"trackLabel":"Suzuka Circuit","carName":"Dallara SF23","driverPsnId":"Skino","driverCountry":"GB",""" +
                    """"capturedAt":"2026-12-11T20:00:00.000Z","publishedAt":"2026-12-11T20:00:10.000Z",""" +
                    """"event":null,"hasClip":false}],"next":"fastest~95842~l1"}""",
            ),
        ) { "token" }

        val result = api.browse("suzuka circuit", EventKind.Daily, null, null, BoardSort.Fastest, null)

        val page = (result as CommunityOutcome.Ok).value
        assertEquals(1, page.laps.size)
        assertEquals("Suzuka Circuit", page.laps[0].trackLabel)
        assertEquals("GB", page.laps[0].driverCountry)
        assertEquals("fastest~95842~l1", page.next)
        assertEquals("GET", method)
        assertEquals("/v1/community/laps", path)
        assertTrue(query.contains("q=suzuka"))
        assertTrue(query.contains("kind=daily"))
        assertTrue(query.contains("sort=fastest"))
    }

    @Test
    fun `ownLaps reads a page without a cursor`() = runBlocking {
        val api = HttpCommunityApi(start(BOARD_RESPONSE)) { "token" }

        val result = api.ownLaps()

        val page = (result as CommunityOutcome.Ok).value
        assertEquals(1, page.laps.size)
        assertEquals("l1", page.laps[0].id)
        assertEquals("Suzuka Circuit", page.laps[0].trackLabel)
        assertEquals("2026-12-11T20:00:10.000Z", page.laps[0].publishedAt)
        assertEquals(null, page.next)
        assertEquals("GET", method)
        assertEquals("/v1/me/laps", path)
        assertEquals("", query)
        assertEquals("Bearer token", authorization)
    }

    @Test
    fun `ownLaps sends the cursor and returns next`() = runBlocking {
        val next = "2026-12-11T20:00:10.000Z~l1"
        val api = HttpCommunityApi(
            start(BOARD_RESPONSE.replace("""],"next":null}""", """],"next":"$next"}""")),
        ) { "token" }

        val result = api.ownLaps(next)

        val page = (result as CommunityOutcome.Ok).value
        assertEquals(next, page.next)
        assertEquals("GET", method)
        assertEquals("/v1/me/laps", path)
        assertEquals("cursor=2026-12-11T20%3A00%3A10.000Z~l1", query)
        assertEquals("Bearer token", authorization)
    }

    private companion object {
        const val BOARD_RESPONSE =
            """{"laps":[{"id":"l1","lapTimeMs":95842,"trackId":"suzuka",""" +
                """"trackLabel":"Suzuka Circuit","carName":"Dallara SF23","driverPsnId":"Skino","driverCountry":"GB",""" +
                """"capturedAt":"2026-12-11T20:00:00.000Z","publishedAt":"2026-12-11T20:00:10.000Z",""" +
                """"event":null,"hasClip":false}],"next":null}"""
    }
}
