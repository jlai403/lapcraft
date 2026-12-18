package io.github.jlai403.lapcraft.core.clip

/** MediaExtractor returns samples in decode order, so a later B-frame can follow one past the trim end; read to a guard interval. */
class TrimTail(endUs: Long) {
    private val stopUs = endUs + TAIL_GUARD_US
    private var lastVideoUs = Long.MIN_VALUE

    fun onSample(video: Boolean, timeUs: Long): Boolean {
        if (!video) return false
        if (timeUs > lastVideoUs) lastVideoUs = timeUs
        return lastVideoUs > stopUs
    }

    companion object {
        const val TAIL_GUARD_US = 1_000_000L
    }
}
