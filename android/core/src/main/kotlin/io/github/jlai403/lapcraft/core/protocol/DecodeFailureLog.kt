package io.github.jlai403.lapcraft.core.protocol

class DecodeFailureLog(private val limit: Int = 5) {
    private val entries = ArrayDeque<String>()

    @Synchronized
    fun record(size: Int, reason: String): Boolean {
        val line = "$size $reason"
        if (entries.contains(line)) return false
        if (entries.size >= limit) return false
        entries.addLast(line)
        return true
    }
}
