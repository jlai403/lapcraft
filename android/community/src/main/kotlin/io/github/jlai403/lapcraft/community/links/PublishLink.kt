package io.github.jlai403.lapcraft.community.links

/** A raw id, a link path, or a pasted URL; the id is the only part that matters. */
private val LAP_ID = Regex("lap-[A-Za-z0-9-]{8,}")
private val SAFE_SEGMENT = Regex("[A-Za-z0-9][A-Za-z0-9._-]{0,63}")

fun extractLapId(input: String): String? {
    val trimmed = input.trim()
    if (trimmed.isEmpty() || trimmed.contains("..")) return null
    LAP_ID.find(trimmed)?.let { return it.value }
    return trimmed.takeIf { SAFE_SEGMENT.matches(it) && !it.contains("..") }
}
