package io.github.jlai403.lapcraft.community.api

import io.github.jlai403.lapcraft.core.events.EventKind
import io.github.jlai403.lapcraft.core.events.EventTag
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapRecord
import io.github.jlai403.lapcraft.core.session.PublishedRef
import io.github.jlai403.lapcraft.core.tire.TyreCompound
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import java.security.MessageDigest

class HttpCommunityApi(
    baseUrl: String,
    private val token: () -> String?,
) : CommunityApi {
    private val root = baseUrl.trim().trimEnd('/')
    private val json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = true
    }

    override suspend fun requestCode(email: String): CommunityOutcome<Unit> {
        val body = json.encodeToString(OtpBody(email))
        val response = send("POST", "/api/auth/email-otp/send-verification-otp", body.encodeToByteArray(), JSON)
        return if (response.ok) CommunityOutcome.Ok(Unit) else refused(response)
    }

    override suspend fun signIn(email: String, code: String): CommunityOutcome<String> {
        val body = json.encodeToString(SignInBody(email, code))
        val response = send("POST", "/api/auth/sign-in/email-otp", body.encodeToByteArray(), JSON)
        if (!response.ok) return refused(response)
        val token = response.authToken
            ?: return CommunityOutcome.Failed("The server signed in but returned no token.")
        return CommunityOutcome.Ok(token)
    }

    override suspend fun me(): CommunityOutcome<AccountProfile> {
        val response = send("GET", "/v1/me")
        if (!response.ok) return refused(response)
        val body = decode<AccountBody>(response)
            ?: return CommunityOutcome.Failed("The server returned an unreadable account.")
        return CommunityOutcome.Ok(AccountProfile(body.id, body.email, body.psn))
    }

    override suspend fun setPsn(psn: String?): CommunityOutcome<AccountProfile> {
        val body = json.encodeToString(PsnBody(psn))
        val response = send("PUT", "/v1/me", body.encodeToByteArray(), JSON)
        if (!response.ok) return refused(response)
        val decoded = decode<AccountBody>(response)
            ?: return CommunityOutcome.Failed("The server returned an unreadable account.")
        return CommunityOutcome.Ok(AccountProfile(decoded.id, decoded.email, decoded.psn))
    }

    override suspend fun settings(): CommunityOutcome<Map<String, String>> {
        val response = send("GET", "/v1/me/settings")
        if (!response.ok) return refused(response)
        val body = decode<SettingsResponse>(response)
            ?: return CommunityOutcome.Failed("The server returned unreadable settings.")
        return CommunityOutcome.Ok(body.settings)
    }

    override suspend fun putSettings(values: Map<String, String>): CommunityOutcome<Map<String, String>> {
        val body = json.encodeToString(SettingsBody(values))
        val response = send("PUT", "/v1/me/settings", body.encodeToByteArray(), JSON)
        if (!response.ok) return refused(response)
        val decoded = decode<SettingsResponse>(response)
            ?: return CommunityOutcome.Failed("The server returned unreadable settings.")
        return CommunityOutcome.Ok(decoded.settings)
    }

    override suspend fun browse(
        q: String,
        kind: EventKind?,
        trackId: String?,
        carName: String?,
        sort: BoardSort,
        cursor: String?,
    ): CommunityOutcome<BoardPage> {
        val params = buildList {
            if (q.isNotBlank()) add("q=" + encode(q))
            kind?.let { add("kind=" + it.wire) }
            trackId?.let { add("track=" + encode(it)) }
            carName?.let { add("car=" + encode(it)) }
            add("sort=" + sort.wire)
            cursor?.let { add("cursor=" + encode(it)) }
        }
        val response = send("GET", "/v1/community/laps?" + params.joinToString("&"))
        return boardPage(response)
    }

    override suspend fun ownLaps(cursor: String?): CommunityOutcome<BoardPage> {
        val path = buildString {
            append("/v1/me/laps")
            cursor?.let { append("?cursor=").append(encode(it)) }
        }
        val response = send("GET", path)
        return boardPage(response)
    }

    private fun boardPage(response: Response): CommunityOutcome<BoardPage> {
        if (!response.ok) return refused(response)
        val body = decode<BoardResponse>(response)
            ?: return CommunityOutcome.Failed("The server returned an unreadable board.")
        return CommunityOutcome.Ok(
            BoardPage(
                laps = body.laps.map { lap ->
                    BoardLap(
                        id = lap.id,
                        lapTimeMs = lap.lapTimeMs,
                        trackId = lap.trackId,
                        trackLabel = lap.trackLabel,
                        carName = lap.carName,
                        driverPsnId = lap.driverPsnId,
                        driverCountry = lap.driverCountry,
                        capturedAt = lap.capturedAt,
                        publishedAt = lap.publishedAt,
                        event = lap.event?.let {
                            EventTag(
                                id = it.id,
                                kind = EventKind.fromWire(it.kind),
                                label = it.label,
                                startMs = it.startMs,
                                endMs = it.endMs,
                            )
                        },
                        hasClip = lap.hasClip,
                    )
                },
                next = body.next,
            ),
        )
    }

    override suspend fun createDraft(record: LapRecord, serverId: String): CommunityOutcome<Unit> {        val body = json.encodeToString(draftOf(record, serverId))
        val response = send("POST", "/v1/laps", body.encodeToByteArray(), JSON)
        if (response.ok || response.status == 409) return CommunityOutcome.Ok(Unit)
        return refused(response)
    }

    override suspend fun uploadTelemetry(record: LapRecord, serverId: String, bytes: ByteArray): CommunityOutcome<Unit> {
        val query = buildString {
            append("/v1/laps/").append(serverId).append("/telemetry")
            if (record.endTickNanos > record.startTickNanos) {
                append("?startTickNanos=").append(record.startTickNanos)
                append("&endTickNanos=").append(record.endTickNanos)
            }
        }
        val response = send("PUT", query, bytes, OCTETS)
        return if (response.ok) CommunityOutcome.Ok(Unit) else refused(response)
    }

    override suspend fun publish(serverId: String): CommunityOutcome<PublishedLap> {
        val response = send("POST", "/v1/laps/$serverId/publish", "{}".encodeToByteArray(), JSON)
        if (!response.ok) return refused(response)
        val lap = decode<LapBody>(response) ?: return CommunityOutcome.Failed("The server returned an unreadable lap.")
        return CommunityOutcome.Ok(PublishedLap(lap.id, lap.publishedAt))
    }

    override suspend fun publishStatus(serverId: String): CommunityOutcome<RemoteLap> {
        val response = send("GET", "/v1/laps/$serverId")
        if (!response.ok) return refused(response)
        val lap = decode<LapBody>(response) ?: return CommunityOutcome.Failed("The server returned an unreadable lap.")
        return CommunityOutcome.Ok(RemoteLap(lap.id, lap.state, lap.publishedAt, lap.hasClip))
    }

    override suspend fun beginClip(serverId: String, bytes: Long): CommunityOutcome<ClipTicket> {
        val body = json.encodeToString(ClipStartBody(bytes))
        val response = send("POST", "/v1/laps/$serverId/clip", body.encodeToByteArray(), JSON)
        if (!response.ok) return refused(response)
        val ticket = decode<ClipTicketBody>(response)
            ?: return CommunityOutcome.Failed("The server returned an unreadable upload.")
        return CommunityOutcome.Ok(ClipTicket(ticket.uploadId, ticket.partBytes, ticket.maxBytes))
    }

    override suspend fun putClipPart(
        serverId: String,
        uploadId: String,
        partNumber: Int,
        bytes: ByteArray,
    ): CommunityOutcome<ClipPart> {
        val path = "/v1/laps/$serverId/clip/parts/$partNumber?uploadId=" + encode(uploadId)
        val response = send("PUT", path, bytes, OCTETS)
        if (!response.ok) return refused(response)
        val part = decode<ClipPartBody>(response)
            ?: return CommunityOutcome.Failed("The server returned an unreadable upload part.")
        return CommunityOutcome.Ok(ClipPart(part.partNumber, part.etag))
    }

    override suspend fun completeClip(
        serverId: String,
        uploadId: String,
        parts: List<ClipPart>,
        bytes: Long,
    ): CommunityOutcome<Long> {
        val body = json.encodeToString(
            ClipCompleteBody(uploadId, bytes, parts.map { ClipPartBody(it.partNumber, it.etag) }),
        )
        val response = send("POST", "/v1/laps/$serverId/clip/complete", body.encodeToByteArray(), JSON)
        if (!response.ok) return refused(response)
        val receipt = decode<ClipReceiptBody>(response)
            ?: return CommunityOutcome.Failed("The server returned an unreadable clip.")
        return CommunityOutcome.Ok(receipt.bytes)
    }

    override suspend fun downloadClip(serverId: String, target: File): CommunityOutcome<Long> =
        withContext(Dispatchers.IO) {
            val connection = (URL(root + "/v1/laps/$serverId/clip").openConnection() as HttpURLConnection).apply {
                requestMethod = "GET"
                connectTimeout = 15_000
                readTimeout = 120_000
                setRequestProperty("Accept", "video/mp4")
                token()?.let { setRequestProperty("Authorization", "Bearer $it") }
            }

            try {
                val status = connection.responseCode
                if (status !in 200..299) {
                    val errorBytes = connection.errorStream?.use { it.readBytes() } ?: ByteArray(0)
                    return@withContext refused(Response(status, errorBytes, null))
                }

                target.parentFile?.mkdirs()
                val temp = File(target.parentFile, "${target.name}.tmp")
                connection.inputStream.use { input ->
                    temp.outputStream().use { output -> input.copyTo(output) }
                }
                if (target.exists() && !target.delete()) {
                    return@withContext CommunityOutcome.Failed("The replay could not be replaced.")
                }
                if (!temp.renameTo(target)) {
                    temp.delete()
                    return@withContext CommunityOutcome.Failed("The replay could not be saved.")
                }
                CommunityOutcome.Ok(target.length())
            } catch (error: Exception) {
                CommunityOutcome.Failed(error.message ?: "network error")
            } finally {
                connection.disconnect()
            }
        }

    override suspend fun fetch(serverId: String): CommunityOutcome<FetchedLap> {        val metadata = send("GET", "/v1/laps/$serverId")
        if (!metadata.ok) return refused(metadata)
        val lap = decode<LapBody>(metadata) ?: return CommunityOutcome.Failed("The server returned an unreadable lap.")
        val reference = lap.telemetry ?: return CommunityOutcome.Failed("This lap has no telemetry.")

        val telemetry = send("GET", "/v1/laps/$serverId/telemetry")
        if (!telemetry.ok) return refused(telemetry)
        if (telemetry.body.size != reference.bytes) {
            return CommunityOutcome.Failed("The telemetry size does not match the server's record.")
        }
        if (sha256(telemetry.body) != reference.sha256) {
            return CommunityOutcome.Failed("The telemetry did not match its checksum.")
        }

        return CommunityOutcome.Ok(FetchedLap(lap.id, recordOf(lap), telemetry.body))
    }

    override suspend fun unpublish(serverId: String): CommunityOutcome<Unit> {
        val response = send("DELETE", "/v1/laps/$serverId")
        if (response.ok || response.status == 404) return CommunityOutcome.Ok(Unit)
        return refused(response)
    }

    private fun draftOf(record: LapRecord, serverId: String): DraftBody = DraftBody(
        id = serverId,
        capturedAt = record.capturedAt,
        lapTimeMs = record.lapTimeMs,
        sampleRateHz = record.sampleRateHz,
        trackId = record.trackId,
        trackLabel = record.trackLabel,
        carCode = record.carCode,
        carName = record.carName,
        driverPsnId = record.driverPsnId,
        driverCountry = record.driverCountry,
        tyre = record.tyre?.code,
        tcs = record.tcs,
        brakeBalance = record.brakeBalance,
        event = record.event?.let {
            EventBody(it.id, it.kind.wire, it.label, it.startMs, it.endMs)
        },
    )

    private fun recordOf(lap: LapBody): LapRecord = LapRecord(
        schemaVersion = 3,
        capturedAt = lap.capturedAt,
        lapTimeMs = lap.lapTimeMs,
        trackId = lap.trackId,
        trackLabel = lap.trackLabel,
        carCode = lap.carCode,
        carName = lap.carName,
        startTickNanos = 0,
        endTickNanos = lap.spanMs.toLong() * 1_000_000L,
        sampleRateHz = lap.sampleRateHz,
        leadInMs = 0,
        driverPsnId = lap.driverPsnId,
        driverCountry = lap.driverCountry,
        event = lap.event?.let {
            EventTag(
                id = it.id,
                kind = EventKind.fromWire(it.kind),
                label = it.label,
                startMs = it.startMs,
                endMs = it.endMs,
            )
        },
        tyre = lap.tyre?.let(TyreCompound::fromCode),
        tcs = lap.tcs,
        brakeBalance = lap.brakeBalance,
        origin = LapOrigin.Fetched,
        published = PublishedRef(lap.id, lap.publishedAt),
    )

    private inline fun <reified T> decode(response: Response): T? =
        runCatching { json.decodeFromString<T>(response.body.decodeToString()) }.getOrNull()

    private fun refused(response: Response): CommunityOutcome<Nothing> {
        if (response.status == 0) {
            return CommunityOutcome.Failed(
                response.failure ?: "Could not reach the community. Check the server address.",
            )
        }
        val problem = runCatching {
            json.decodeFromString<ProblemBody>(response.body.decodeToString())
        }.getOrNull()
        return CommunityOutcome.Refused(problem?.code ?: if (response.status == 401) "unauthorized" else "internal", problem?.reason)
    }

    private suspend fun send(
        method: String,
        path: String,
        body: ByteArray? = null,
        contentType: String? = null,
    ): Response = withContext(Dispatchers.IO) {
        val connection = (URL(root + path).openConnection() as HttpURLConnection).apply {
            requestMethod = method
            connectTimeout = 15_000
            readTimeout = 45_000
            setRequestProperty("Accept", "application/json")
            contentType?.let { setRequestProperty("Content-Type", it) }
            token()?.let { setRequestProperty("Authorization", "Bearer $it") }
            if (body != null) {
                doOutput = true
                setFixedLengthStreamingMode(body.size)
            }
        }

        try {
            if (body != null) connection.outputStream.use { it.write(body) }
            val status = connection.responseCode
            val stream = if (status in 200..299) connection.inputStream else connection.errorStream
            val bytes = stream?.use { it.readBytes() } ?: ByteArray(0)
            Response(status, bytes, connection.getHeaderField("set-auth-token"))
        } catch (error: Exception) {
            Response(0, ByteArray(0), null, error.message ?: "network error")
        } finally {
            connection.disconnect()
        }
    }

    private fun encode(value: String): String = URLEncoder.encode(value, "UTF-8").replace("%7E", "~")

    private fun sha256(bytes: ByteArray): String =
        MessageDigest.getInstance("SHA-256").digest(bytes)
            .joinToString("") { "%02x".format(it.toInt() and 0xFF) }

    private class Response(
        val status: Int,
        val body: ByteArray,
        val authToken: String?,
        val failure: String? = null,
    ) {
        val ok: Boolean get() = status in 200..299
    }

    private companion object {
        const val JSON = "application/json"
        const val OCTETS = "application/octet-stream"
    }
}
