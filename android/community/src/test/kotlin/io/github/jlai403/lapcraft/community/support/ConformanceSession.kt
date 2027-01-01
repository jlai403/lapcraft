package io.github.jlai403.lapcraft.community.support

import io.github.jlai403.lapcraft.community.api.AccountProfile
import io.github.jlai403.lapcraft.community.api.BoardLap
import io.github.jlai403.lapcraft.community.api.BoardPage
import io.github.jlai403.lapcraft.community.api.BoardSort
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.community.api.FetchedLap
import io.github.jlai403.lapcraft.community.api.HttpCommunityApi
import io.github.jlai403.lapcraft.core.events.EventTag
import io.github.jlai403.lapcraft.core.session.LapOrigin
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.nio.file.Files

class ConformanceSession(
    baseUrl: String,
    private val harness: ConformanceHarness,
    private val start: ConformanceStart,
) {
    private val tokens: MutableMap<String, String?> = start.actors.mapValues { it.value.token }.toMutableMap()
    private val apis: Map<String, HttpCommunityApi> = start.actors.keys.associateWith { actor ->
        HttpCommunityApi(baseUrl) { tokens[actor] }
    }

    suspend fun execute(step: ConformanceStep): JsonElement {
        val api = apis[step.actor] ?: throw IllegalArgumentException("unknown conformance actor ${step.actor}")
        return when (step.call) {
            "me" -> settled(api.me()) { it.toJson() }
            "setPsn" -> settled(api.setPsn(step.args.stringOrNull("psn"))) { it.toJson() }
            "putSettings" -> settled(api.putSettings(step.args.settings())) { it.toJson() }
            "settings" -> settled(api.settings()) { it.toJson() }
            "browse" -> {
                val q = step.args.requiredString("q")
                val sort = boardSort(step.args.requiredString("sort"))
                settled(api.browse(q, null, null, null, sort, null)) { it.toJson() }
            }
            "ownLaps" -> settled(api.ownLaps()) { it.toJson() }
            "fetch" -> settled(api.fetch(step.args.lapId())) { it.toJson() }
            "downloadClip" -> downloadClip(api, step.args.lapId())
            "emailCodeSignIn" -> emailCodeSignIn(api, step)
            else -> throw IllegalArgumentException("unsupported conformance action ${step.call}")
        }
    }

    private suspend fun downloadClip(api: HttpCommunityApi, lapId: String): JsonElement {
        val directory = Files.createTempDirectory("lapcraft-conformance-").toFile()
        try {
            val target = directory.resolve("clip.mp4")
            return settled(api.downloadClip(lapId, target)) { JsonPrimitive(it) }
        } finally {
            directory.deleteRecursively()
        }
    }

    private suspend fun emailCodeSignIn(api: HttpCommunityApi, step: ConformanceStep): JsonElement {
        val email = step.args.requiredString("email")
        return when (val requested = api.requestCode(email)) {
            is CommunityOutcome.Ok -> when (val signedIn = api.signIn(email, harness.otp(email))) {
                is CommunityOutcome.Ok -> {
                    tokens[step.actor] = signedIn.value
                    ok(JsonPrimitive(true))
                }
                is CommunityOutcome.Refused -> refused(signedIn.code)
                is CommunityOutcome.Failed -> failed()
            }
            is CommunityOutcome.Refused -> refused(requested.code)
            is CommunityOutcome.Failed -> failed()
        }
    }

    private fun JsonObject.lapId(): String {
        val handle = requiredString("lap")
        val lap = requireNotNull(start.laps[handle]) { "unknown conformance lap $handle" }
        return lap.id
    }

    private fun JsonObject.requiredString(name: String): String {
        val element = this[name] ?: throw IllegalArgumentException("missing argument $name")
        require(element !is JsonNull) { "argument $name is null" }
        return element.jsonPrimitive.content
    }

    private fun JsonObject.stringOrNull(name: String): String? {
        val element = this[name] ?: throw IllegalArgumentException("missing argument $name")
        return if (element is JsonNull) null else element.jsonPrimitive.content
    }

    private fun JsonObject.settings(): Map<String, String> =
        getValue("settings").jsonObject.mapValues { (_, value) -> value.jsonPrimitive.content }

    private fun boardSort(wire: String): BoardSort =
        BoardSort.entries.firstOrNull { it.wire == wire }
            ?: throw IllegalArgumentException("unsupported board sort $wire")

    private fun <T> settled(result: CommunityOutcome<T>, onOk: (T) -> JsonElement): JsonElement = when (result) {
        is CommunityOutcome.Ok -> ok(onOk(result.value))
        is CommunityOutcome.Refused -> refused(result.code)
        is CommunityOutcome.Failed -> failed()
    }

    private fun ok(value: JsonElement): JsonObject = buildJsonObject { put("ok", value) }

    private fun refused(code: String): JsonObject = buildJsonObject {
        put("refused", buildJsonObject { put("code", code) })
    }

    private fun failed(): JsonObject = buildJsonObject { put("failed", true) }

    private fun nullableString(value: String?): JsonElement = value?.let(::JsonPrimitive) ?: JsonNull

    private fun AccountProfile.toJson(): JsonObject = buildJsonObject {
        put("id", id)
        put("email", email)
        put("psn", nullableString(psn))
    }

    private fun Map<String, String>.toJson(): JsonObject = buildJsonObject {
        forEach { (key, value) -> put(key, value) }
    }

    private fun BoardPage.toJson(): JsonObject = buildJsonObject {
        put("laps", JsonArray(laps.map { it.toJson() }))
        put("next", nullableString(next))
    }

    private fun BoardLap.toJson(): JsonObject = buildJsonObject {
        put("id", id)
        put("lapTimeMs", lapTimeMs)
        put("trackId", trackId)
        put("trackLabel", trackLabel)
        put("carName", carName)
        put("driverPsnId", nullableString(driverPsnId))
        put("driverCountry", nullableString(driverCountry))
        put("capturedAt", capturedAt)
        put("publishedAt", nullableString(publishedAt))
        put("event", event?.toJson() ?: JsonNull)
        put("hasClip", hasClip)
    }

    private fun EventTag.toJson(): JsonObject = buildJsonObject {
        put("id", id)
        put("kind", kind.wire)
        put("label", label)
        put("startMs", startMs?.let(::JsonPrimitive) ?: JsonNull)
        put("endMs", endMs?.let(::JsonPrimitive) ?: JsonNull)
    }

    private fun FetchedLap.toJson(): JsonObject = buildJsonObject {
        put("id", id)
        put("trackLabel", record.trackLabel)
        put("driverPsnId", nullableString(record.driverPsnId))
        put("origin", originWire(record.origin))
        put("telemetry", telemetry.decodeToString())
    }

    private fun originWire(origin: LapOrigin): String = when (origin) {
        LapOrigin.Captured -> "captured"
        LapOrigin.Fetched -> "fetched"
    }
}
