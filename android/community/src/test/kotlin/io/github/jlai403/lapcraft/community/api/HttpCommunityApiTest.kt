package io.github.jlai403.lapcraft.community.api

import com.sun.net.httpserver.HttpServer
import kotlinx.coroutines.runBlocking
import org.junit.jupiter.api.AfterEach
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import java.net.InetSocketAddress

class HttpCommunityApiTest {
    private val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
    private var body = ""
    private var method = ""
    private var path = ""
    private var authorization = ""

    @AfterEach
    fun stop() {
        server.stop(0)
    }

    private fun start(response: String): String {
        server.createContext("/") { exchange ->
            method = exchange.requestMethod
            path = exchange.requestURI.path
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

        assertEquals(CommunityOutcome.Ok(AccountProfile("driver@example.com", "Skino")), result)
        assertEquals("GET", method)
        assertEquals("/v1/me", path)
        assertEquals("Bearer token", authorization)
    }

    @Test
    fun `setPsn sends the value and an empty value clears it`() = runBlocking {
        val api = HttpCommunityApi(start("""{"id":"a","email":"driver@example.com","psn":null}""")) { "token" }

        api.setPsn("Skino2024")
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
}
