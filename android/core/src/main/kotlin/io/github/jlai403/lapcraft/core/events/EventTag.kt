package io.github.jlai403.lapcraft.core.events

import kotlinx.serialization.Serializable

@Serializable
data class EventTag(
    val id: String,
    val kind: EventKind,
    val label: String,
    val series: String? = null,
    val round: Int? = null,
    val carClass: String? = null,
    val auto: Boolean = false,
    val startMs: Long? = null,
    val endMs: Long? = null,
)

val EventTag.matchKey: String
    get() = if (id.startsWith("manual-")) "manual-" + EventMatcher.normalize(label) else id

fun CachedEvent.toTag(auto: Boolean = false): EventTag =
    EventTag(id, kind, label, series, round, carClass, auto, startMs, endMs)

fun EventTag.toCachedEvent(): CachedEvent = CachedEvent(
    id = id,
    kind = kind,
    label = label,
    series = series,
    round = round,
    carClass = carClass,
    startMs = startMs ?: 0,
    endMs = endMs ?: 0,
    source = "library",
    fetchedAtMs = 0,
)