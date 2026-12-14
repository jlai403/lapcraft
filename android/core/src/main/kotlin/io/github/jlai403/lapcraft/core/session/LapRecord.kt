package io.github.jlai403.lapcraft.core.session

import io.github.jlai403.lapcraft.core.lap.LapTimeSource

import io.github.jlai403.lapcraft.core.events.EventTag
import io.github.jlai403.lapcraft.core.tire.TyreCompound
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

@Serializable
enum class LapOrigin {
    @SerialName("captured") Captured,
    @SerialName("fetched") Fetched,
}

/** The server identity of a published lap. Cleared on unpublish. */
@Serializable
data class PublishedRef(
    val id: String,
    val publishedAt: String? = null,
)

@Serializable
data class LapRecord(
    val schemaVersion: Int = 3,
    val capturedAt: String,
    val lapTimeMs: Int,
    val lapTimeSource: LapTimeSource = LapTimeSource.Reported,
    @SerialName("circuitId")
    val trackId: String = "",
    @SerialName("circuitLabel")
    val trackLabel: String = "",
    val carCode: Int = 0,
    val carName: String = "",
    val startTickNanos: Long = 0L,
    val endTickNanos: Long = 0L,
    val sampleRateHz: Int = 60,
    val leadInMs: Int = 0,
    val driverPsnId: String? = null,
    val driverCountry: String? = null,
    val event: EventTag? = null,
    val tyre: TyreCompound? = null,
    val tcs: Int? = null,
    val brakeBalance: Int? = null,
    val lapCount: Int = 0,
    val origin: LapOrigin = LapOrigin.Captured,
    val published: PublishedRef? = null,
)

// toLapView() lives in LapView.kt