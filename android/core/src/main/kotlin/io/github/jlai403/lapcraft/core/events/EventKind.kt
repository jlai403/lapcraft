package io.github.jlai403.lapcraft.core.events

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

@Serializable
enum class EventKind {
    @SerialName("daily") Daily,
    @SerialName("time-trial") TimeTrial,
    @SerialName("championship") Championship;

    val wire: String
        get() = when (this) {
            Daily -> "daily"
            TimeTrial -> "time-trial"
            Championship -> "championship"
        }

    val label: String
        get() = when (this) {
            Daily -> "Daily"
            TimeTrial -> "Time Trial"
            Championship -> "World Series"
        }

    companion object {
        fun fromWire(value: String): EventKind = when (value) {
            "daily" -> Daily
            "time-trial" -> TimeTrial
            else -> Championship
        }
    }
}
