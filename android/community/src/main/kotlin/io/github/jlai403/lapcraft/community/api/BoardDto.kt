package io.github.jlai403.lapcraft.community.api

import kotlinx.serialization.Serializable

@Serializable
internal data class BoardLapBody(
    val id: String,
    val lapTimeMs: Int,
    val trackId: String,
    val trackLabel: String,
    val carName: String,
    val driverPsnId: String?,
    val driverCountry: String? = null,
    val capturedAt: String,
    val publishedAt: String?,
    val event: EventBody?,
    val hasClip: Boolean,
)

@Serializable
internal data class BoardResponse(
    val laps: List<BoardLapBody>,
    val next: String? = null,
)
