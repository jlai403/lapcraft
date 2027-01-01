package io.github.jlai403.lapcraft.community.support

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.net.HttpURLConnection
import java.net.URI

data class AccountHandle(val id: String, val email: String, val psn: String?, val token: String?)

data class LapHandle(val id: String, val ownerId: String, val state: String)

data class SeedHandle(val accounts: List<AccountHandle>, val laps: List<LapHandle>)

class TestApi(val baseUrl: String) {
    private val root = baseUrl.trim().trimEnd('/')
    private val json = Json { ignoreUnknownKeys = true }

    fun reset() {
        post("/__test/reset", buildJsonObject {})
    }

    fun account(): AccountBuilder = AccountBuilder(this)

    fun publishedLap(): LapBuilder = LapBuilder(this).state("published").checked("ok")

    fun seed(accounts: List<AccountBuilder>, laps: List<LapBuilder>): SeedHandle {
        val body = buildJsonObject {
            put("accounts", buildJsonArray { accounts.forEach { add(it.toJson()) } })
            put("laps", buildJsonArray { laps.forEach { add(it.toJson()) } })
        }
        val response = post("/__test/seed", body)
        return SeedHandle(
            accounts = response.getValue("accounts").jsonArray.map { accountHandle(it.jsonObject) },
            laps = response.getValue("laps").jsonArray.map {
                val obj = it.jsonObject
                LapHandle(
                    obj.getValue("id").jsonPrimitive.content,
                    obj.getValue("ownerId").jsonPrimitive.content,
                    obj.getValue("state").jsonPrimitive.content,
                )
            },
        )
    }

    fun otp(email: String): String {
        val response = get("/__test/otp?email=" + java.net.URLEncoder.encode(email, "UTF-8"))
        return response.getValue("otp").jsonPrimitive.content
    }

    internal fun post(path: String, body: JsonElement): JsonObject {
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

    private fun accountHandle(obj: JsonObject): AccountHandle = AccountHandle(
        id = obj.getValue("id").jsonPrimitive.content,
        email = obj.getValue("email").jsonPrimitive.content,
        psn = obj["psn"]?.takeUnless { it.toString() == "null" }?.jsonPrimitive?.content,
        token = obj["token"]?.takeUnless { it.toString() == "null" }?.jsonPrimitive?.content,
    )
}

class AccountBuilder(private val api: TestApi) {
    private var id: String? = null
    private var email: String = ""
    private var psn: String? = null
    private var token: String? = null

    fun id(value: String): AccountBuilder = apply { id = value }

    fun email(value: String): AccountBuilder = apply { email = value }

    fun psn(value: String?): AccountBuilder = apply { psn = value }

    fun token(value: String): AccountBuilder = apply { token = value }

    fun create(): AccountHandle = api.seed(listOf(this), emptyList()).accounts.single()

    internal fun toJson(): JsonObject = buildJsonObject {
        id?.let { put("id", it) }
        put("email", email)
        psn?.let { put("psn", it) }
        token?.let {
            put("sessionToken", it)
            put("lastLoginAt", "2026-12-19T12:15:00.000Z")
        }
    }
}

class LapBuilder(private val api: TestApi) {
    private var id: String = "lap-integration"
    private var ownerId: String = ""
    private var state: String = "published"
    private var checked: String = "ok"
    private var checkReason: String? = null
    private var checkDetail: String? = null
    private var lapTimeMs: Int = 95_842
    private var spanMs: Int? = null
    private var trackId: String = "suzuka"
    private var trackLabel: String = "Suzuka Circuit"
    private var carCode: Int = 3529
    private var carName: String = "Dallara SF23"
    private var driverPsnId: String? = "Driver_One"
    private var driverCountry: String? = "JP"
    private var capturedAt: String = "2026-12-11T20:00:00.000Z"
    private var publishedAt: String? = "2026-12-12T00:00:00.000Z"
    private var telemetryContent: String? = null
    private var telemetrySamples: Int = 1
    private var clipContent: String? = null

    fun id(value: String): LapBuilder = apply { id = value }

    fun owner(account: AccountHandle): LapBuilder = apply { ownerId = account.id }

    fun owner(value: String): LapBuilder = apply { ownerId = value }

    fun state(value: String): LapBuilder = apply { state = value }

    fun checked(value: String): LapBuilder = apply { checked = value }

    fun flagged(reason: String, detail: String): LapBuilder = apply {
        checked = "flagged"
        checkReason = reason
        checkDetail = detail
    }

    fun time(lapTimeMs: Int): LapBuilder = apply { this.lapTimeMs = lapTimeMs }

    fun span(spanMs: Int): LapBuilder = apply { this.spanMs = spanMs }

    fun track(id: String, label: String): LapBuilder = apply {
        trackId = id
        trackLabel = label
    }

    fun car(code: Int, name: String): LapBuilder = apply {
        carCode = code
        carName = name
    }

    fun driver(psn: String?, country: String?): LapBuilder = apply {
        driverPsnId = psn
        driverCountry = country
    }

    fun capturedAt(value: String): LapBuilder = apply { capturedAt = value }

    fun publishedAt(value: String?): LapBuilder = apply { publishedAt = value }

    fun telemetry(content: String, sampleCount: Int = 1): LapBuilder = apply {
        telemetryContent = content
        telemetrySamples = sampleCount
    }

    fun clip(content: String): LapBuilder = apply { clipContent = content }

    fun create(): LapHandle = api.seed(emptyList(), listOf(this)).laps.single()

    internal fun toJson(): JsonObject = buildJsonObject {
        put("id", id)
        put("ownerId", ownerId)
        put("state", state)
        put("checked", checked)
        checkReason?.let { put("checkReason", it) }
        checkDetail?.let { put("checkDetail", it) }
        put("lapTimeMs", lapTimeMs)
        spanMs?.let { put("spanMs", it) }
        put("trackId", trackId)
        put("trackLabel", trackLabel)
        put("carCode", carCode)
        put("carName", carName)
        driverPsnId?.let { put("driverPsnId", it) }
        driverCountry?.let { put("driverCountry", it) }
        put("capturedAt", capturedAt)
        publishedAt?.let { put("publishedAt", it) }
        telemetryContent?.let {
            put("telemetry", buildJsonObject {
                put("bytes", it)
                put("sampleCount", telemetrySamples)
            })
        }
        clipContent?.let {
            put("clip", buildJsonObject { put("bytes", it) })
        }
    }
}
