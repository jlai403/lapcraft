package io.github.jlai403.lapcraft.community.support

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.net.HttpURLConnection
import java.net.URI
import java.net.URLEncoder

@Serializable
data class ConformanceStep(
    @SerialName("as") val actor: String,
    val call: String,
    val args: JsonObject = JsonObject(emptyMap()),
    val expect: JsonElement,
)

@Serializable
data class ConformanceCase(val id: String, val steps: List<ConformanceStep>)

@Serializable
data class ConformanceActorHandle(
    val id: String,
    val email: String,
    val psn: String?,
    val token: String?,
)

@Serializable
data class ConformanceLapHandle(val id: String, val ownerId: String, val state: String)

@Serializable
data class ConformanceStart(
    val actors: Map<String, ConformanceActorHandle>,
    val laps: Map<String, ConformanceLapHandle>,
)

class ConformanceHarness(val baseUrl: String) {
    private val root = baseUrl.trim().trimEnd('/')
    private val json = Json { ignoreUnknownKeys = true }

    fun cases(): List<ConformanceCase> {
        val response = get("/__test/conformance")
        return json.decodeFromJsonElement(response.getValue("cases"))
    }

    fun start(caseId: String): ConformanceStart {
        val response = post("/__test/conformance/start", buildJsonObject { put("id", caseId) })
        return json.decodeFromJsonElement(response)
    }

    fun otp(email: String): String {
        val response = get("/__test/otp?email=" + URLEncoder.encode(email, "UTF-8"))
        return checkNotNull(response["otp"]?.jsonPrimitive?.contentOrNull) { "no otp for $email" }
    }

    fun reset() {
        post("/__test/reset", buildJsonObject {})
    }

    fun createAccount(input: JsonObject): ConformanceActorHandle {
        val response = post("/__test/accounts", input)
        return json.decodeFromJsonElement(response)
    }

    private fun post(path: String, body: JsonElement): JsonObject {
        val connection = open(path, "POST")
        connection.doOutput = true
        connection.setRequestProperty("Content-Type", "application/json")
        connection.outputStream.use { it.write(body.toString().toByteArray()) }
        return read(connection, path)
    }

    private fun get(path: String): JsonObject = read(open(path, "GET"), path)

    private fun open(path: String, method: String): HttpURLConnection =
        (URI(root + path).toURL().openConnection() as HttpURLConnection).apply {
            requestMethod = method
            connectTimeout = 10_000
            readTimeout = 10_000
        }

    private fun read(connection: HttpURLConnection, path: String): JsonObject {
        try {
            val status = connection.responseCode
            val text = (if (status in 200..299) connection.inputStream else connection.errorStream)
                ?.use { it.readBytes() }
                ?.decodeToString()
                .orEmpty()
            check(status in 200..299) { "$path failed: $status $text" }
            return json.parseToJsonElement(text).jsonObject
        } finally {
            connection.disconnect()
        }
    }
}
