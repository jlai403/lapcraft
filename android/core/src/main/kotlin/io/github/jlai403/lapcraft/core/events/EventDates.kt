package io.github.jlai403.lapcraft.core.events

import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.time.temporal.WeekFields
import java.util.Locale

private val dayFormat = DateTimeFormatter.ofPattern("MMM d", Locale.UK).withZone(ZoneOffset.UTC)

/** GT7 Sport Mode rolls Daily Races at 07:00 UTC on Monday. */
private const val SPORT_MODE_RESET_HOUR_UTC = 7
private const val SPORT_MODE_WEEK_MS = 7L * 24 * 60 * 60 * 1000

fun sportModeWeekStart(date: LocalDate): Long =
    date.atTime(SPORT_MODE_RESET_HOUR_UTC, 0).toInstant(ZoneOffset.UTC).toEpochMilli()

fun sportModeWeekEnd(startMs: Long): Long = startMs + SPORT_MODE_WEEK_MS - 1_000

private val dailyIdDate = Regex("""(\d{4}-\d{2}-\d{2}) \d{2}:\d{2}:\d{2}$""")

fun EventTag.normalizedDaily(): EventTag {
    if (kind != EventKind.Daily) return this
    val weekStart = dailyWeekDate() ?: return this
    val start = sportModeWeekStart(weekStart)
    val end = sportModeWeekEnd(start)
    return if (startMs == start && endMs == end) this else copy(startMs = start, endMs = end)
}

private fun EventTag.dailyWeekDate(): LocalDate? {
    val start = startMs
    val date = if (start == null) {
        dailyIdDate.find(id)?.groupValues?.get(1)?.let { runCatching { LocalDate.parse(it) }.getOrNull() }
    } else {
        Instant.ofEpochMilli(start).atZone(ZoneOffset.UTC).toLocalDate()
    } ?: return null
    if (date.dayOfWeek != DayOfWeek.MONDAY) return null
    if (start != null) {
        val rawStart = date.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli()
        if (start != rawStart && start != sportModeWeekStart(date)) return null
    }
    return date
}

fun isoWeekOf(epochMs: Long): Int =
    Instant.ofEpochMilli(epochMs)
        .atZone(ZoneOffset.UTC)
        .get(WeekFields.ISO.weekOfWeekBasedYear())

fun weekStartLabel(epochMs: Long): String {
    val date = Instant.ofEpochMilli(epochMs).atZone(ZoneOffset.UTC).toLocalDate()
    val monday = date.minusDays((date.dayOfWeek.value - 1).toLong())
    return "Week of ${dayFormat.format(monday)}"
}

fun startOfIsoWeek(epochMs: Long): Long {
    val date = Instant.ofEpochMilli(epochMs).atZone(ZoneOffset.UTC).toLocalDate()
    val monday = date.minusDays((date.dayOfWeek.value - DayOfWeek.MONDAY.value).toLong())
    return monday.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli()
}

fun eventRangeLabel(startMs: Long, endMs: Long, zone: ZoneId = ZoneId.systemDefault()): String {
    val format = dayFormat.withZone(zone)
    val start = format.format(Instant.ofEpochMilli(startMs))
    val end = format.format(Instant.ofEpochMilli(endMs))
    if (endMs <= startMs || end == start) return start
    return "$start – $end"
}
