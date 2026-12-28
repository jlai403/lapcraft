package io.github.jlai403.lapcraft.core.capture

import io.github.jlai403.lapcraft.core.lap.LapBoundary
import io.github.jlai403.lapcraft.core.model.Sample

fun interface LapSink {
    fun save(boundary: LapBoundary, samples: List<Sample>): String
}
