package io.github.jlai403.lapcraft.community.api

import io.github.jlai403.lapcraft.core.events.EventKind
import io.github.jlai403.lapcraft.core.events.EventTag
import io.github.jlai403.lapcraft.core.session.LapRecord

/** What a caller gets back from the community. Expected refusals are values, never exceptions. */
sealed interface CommunityOutcome<out T> {
    data class Ok<T>(val value: T) : CommunityOutcome<T>
    data class Refused(val code: String, val detail: String? = null) : CommunityOutcome<Nothing>
    data class Failed(val message: String) : CommunityOutcome<Nothing>
}

val CommunityOutcome<*>.displayMessage: String
    get() = when (this) {
        is CommunityOutcome.Ok -> ""
        is CommunityOutcome.Failed -> message
        is CommunityOutcome.Refused -> when (code) {
            "unauthorized" -> "Sign in to the community again."
            "not_found" -> "That lap is not available."
            "track_required_for_listing" -> "Add a track to list this lap. It was published unlisted."
            "driver_required_for_listing" -> "Add a driver to list this lap. It was published unlisted."
            "bad_telemetry" -> "The telemetry did not pass the check, so the lap is unlisted."
            "bad_clip" -> "The replay was rejected. The lap is published without it."
            "quota_exceeded" -> "This account has no room for another replay. Unpublish a lap first."
            "not_checked" -> "Upload the telemetry before publishing."
            "conflict" -> "The lap changed on the server. Try again."
            "rate_limited" -> "Too many requests. Wait a minute."
            "invalid_request" -> "The lap data was rejected."
            "forbidden" -> "This account may not do that."
            else -> "The community refused the request ($code)."
        }
    }

enum class CommunityVisibility(val wire: String) {
    Listed("listed"),
    Unlisted("unlisted"),
    ;

    companion object {
        fun fromWire(value: String): CommunityVisibility = if (value == "listed") Listed else Unlisted
    }
}

data class PublishedLap(
    val id: String,
    val visibility: CommunityVisibility,
    val publishedAt: String?,
)

data class FetchedLap(
    val id: String,
    /** A library lap: origin is Fetched, no clip, telemetry already normalised. */
    val record: LapRecord,
    val telemetry: ByteArray,
)

enum class BoardSort(val wire: String) {
    Fastest("fastest"),
    Newest("newest"),
}

/**
 * A published lap as the board shows it. There is no telemetry and no record here:
 * a row becomes a library lap only when the driver fetches it.
 */
data class BoardLap(
    val id: String,
    val lapTimeMs: Int,
    val trackId: String,
    val trackLabel: String,
    val carName: String,
    val driverPsnId: String?,
    val capturedAt: String,
    val publishedAt: String?,
    val event: EventTag?,
    val hasClip: Boolean,
)

data class BoardPage(
    val laps: List<BoardLap>,
    val next: String?,
)

data class ClipTicket(
    val uploadId: String,
    val partBytes: Int,
    val maxBytes: Long,
)

data class ClipPart(
    val partNumber: Int,
    val etag: String,
)

interface CommunityApi {
    suspend fun requestCode(email: String): CommunityOutcome<Unit>
    suspend fun signIn(email: String, code: String): CommunityOutcome<String>
    suspend fun me(): CommunityOutcome<AccountProfile>
    suspend fun setPsn(psn: String?): CommunityOutcome<AccountProfile>
    suspend fun settings(): CommunityOutcome<Map<String, String>>
    suspend fun putSettings(values: Map<String, String>): CommunityOutcome<Map<String, String>>
    suspend fun browse(
        q: String,
        kind: EventKind?,
        trackId: String?,
        carName: String?,
        sort: BoardSort,
        cursor: String?,
    ): CommunityOutcome<BoardPage>
    suspend fun createDraft(record: LapRecord, serverId: String): CommunityOutcome<Unit>
    suspend fun uploadTelemetry(record: LapRecord, serverId: String, bytes: ByteArray): CommunityOutcome<Unit>
    suspend fun publish(serverId: String, visibility: CommunityVisibility): CommunityOutcome<PublishedLap>
    suspend fun beginClip(serverId: String, bytes: Long): CommunityOutcome<ClipTicket>
    suspend fun putClipPart(
        serverId: String,
        uploadId: String,
        partNumber: Int,
        bytes: ByteArray,
    ): CommunityOutcome<ClipPart>
    suspend fun completeClip(
        serverId: String,
        uploadId: String,
        parts: List<ClipPart>,
        bytes: Long,
    ): CommunityOutcome<Long>
    suspend fun downloadClip(serverId: String, target: java.io.File): CommunityOutcome<Long>
    suspend fun fetch(serverId: String): CommunityOutcome<FetchedLap>
    suspend fun unpublish(serverId: String): CommunityOutcome<Unit>
}
