package io.github.jlai403.lapcraft.core.events

enum class EventStatus { Upcoming, Current, Lapsed, Unknown }

fun EventTag.status(nowMs: Long, cacheIds: Set<String> = emptySet()): EventStatus {
    val start = startMs
    val end = endMs
    if (start != null || end != null) {
        val s = start ?: end ?: 0L
        val e = end ?: start ?: s
        return when {
            nowMs < s -> EventStatus.Upcoming
            nowMs > e -> EventStatus.Lapsed
            else -> EventStatus.Current
        }
    }
    if (auto) {
        return if (id in cacheIds) EventStatus.Current else EventStatus.Lapsed
    }
    return EventStatus.Unknown
}