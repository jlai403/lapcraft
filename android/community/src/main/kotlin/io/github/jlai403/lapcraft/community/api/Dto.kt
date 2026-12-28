package io.github.jlai403.lapcraft.community.api

import kotlinx.serialization.Serializable

@Serializable
internal data class DraftBody(
    val id: String,
    val capturedAt: String,
    val lapTimeMs: Int,
    val sampleRateHz: Int,
    val trackId: String,
    val trackLabel: String,
    val carCode: Int,
    val carName: String,
    val driverPsnId: String?,
    val driverCountry: String? = null,
    val tyre: String?,
    val tcs: Int?,
    val brakeBalance: Int?,
    val event: EventBody?,
)

@Serializable
internal data class EventBody(
    val id: String,
    val kind: String,
    val label: String,
    val startMs: Long?,
    val endMs: Long?,
)

@Serializable
internal data class IdBody(val id: String)

@Serializable
internal data class CheckBody(val status: String, val reason: String? = null)

@Serializable
internal data class TelemetryBody(val sha256: String, val bytes: Int)

@Serializable
internal data class LapBody(
    val id: String,
    val state: String,
    val check: CheckBody,
    val lapTimeMs: Int,
    val spanMs: Int,
    val sampleRateHz: Int,
    val trackId: String,
    val trackLabel: String,
    val carCode: Int,
    val carName: String,
    val driverPsnId: String?,
    val driverCountry: String? = null,
    val capturedAt: String,
    val tyre: String?,
    val tcs: Int?,
    val brakeBalance: Int?,
    val event: EventBody?,
    val telemetry: TelemetryBody?,
    val hasClip: Boolean,
    val publishedAt: String?,
)

@Serializable
internal data class ProblemBody(
    val code: String,
    val reason: String? = null,
    val fields: List<FieldBody> = emptyList(),
)

@Serializable
internal data class FieldBody(val field: String, val code: String)
