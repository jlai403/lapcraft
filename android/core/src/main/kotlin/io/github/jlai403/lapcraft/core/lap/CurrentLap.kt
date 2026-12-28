package io.github.jlai403.lapcraft.core.lap

sealed interface CurrentLap {
    data object None : CurrentLap
    data class FromLine(val startNanos: Long) : CurrentLap
    data class MidLap(val startNanos: Long) : CurrentLap
}
