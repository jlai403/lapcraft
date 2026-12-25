package io.github.jlai403.lapcraft.core.events

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import java.nio.file.Files
import java.nio.file.Path
import java.time.Instant
import java.time.ZoneOffset

class EventTagsConformanceWriteTest {
    private val json = Json { prettyPrint = true; encodeDefaults = true }

    @Serializable
    private data class MatchKeyCase(val tag: EventTag, val expected: String)

    @Serializable
    private data class NormalizedDailyCase(val tag: EventTag, val expected: EventTag)

    @Serializable
    private data class StatusCase(
        val tag: EventTag,
        val nowMs: Long,
        val cacheIds: List<String>,
        val expected: String,
    )

    @Serializable
    private data class DateCase(
        val epochMs: Long,
        val isoWeekOf: Int,
        val weekStartLabel: String,
        val startOfIsoWeek: Long,
    )

    @Serializable
    private data class RangeLabelCase(
        val startMs: Long,
        val endMs: Long,
        val offsetSeconds: Int,
        val expected: String,
    )

    @Serializable
    private data class RepairCase(
        val tag: EventTag,
        val events: List<CachedEvent>,
        val createdAtMs: Long,
        val expected: EventTag?,
    )

    @Serializable
    private data class Fixture(
        val matchKey: List<MatchKeyCase>,
        val normalizedDaily: List<NormalizedDailyCase>,
        val status: List<StatusCase>,
        val dates: List<DateCase>,
        val eventRangeLabel: List<RangeLabelCase>,
        val repairedFrom: List<RepairCase>,
    )

    private fun epoch(iso: String): Long = Instant.parse(iso).toEpochMilli()

    private fun tag(
        id: String,
        kind: EventKind = EventKind.Daily,
        label: String = "Daily Race A",
        series: String? = null,
        round: Int? = null,
        carClass: String? = null,
        auto: Boolean = false,
        startMs: Long? = null,
        endMs: Long? = null,
    ) = EventTag(
        id = id,
        kind = kind,
        label = label,
        series = series,
        round = round,
        carClass = carClass,
        auto = auto,
        startMs = startMs,
        endMs = endMs,
    )

    private fun cached(
        id: String,
        kind: EventKind = EventKind.Championship,
        label: String = "World Series 2026 - Exhibition 3 R4",
        series: String? = "Manufacturers Cup",
        round: Int? = 4,
        carClass: String? = "Gr.3",
        startMs: Long? = null,
        endMs: Long? = null,
    ) = CachedEvent(
        id = id,
        kind = kind,
        label = label,
        series = series,
        round = round,
        carClass = carClass,
        trackName = "Suzuka Circuit",
        ownerCarName = "Honda NSX",
        startMs = startMs ?: epoch("2026-11-21T15:00:00Z"),
        endMs = endMs ?: epoch("2026-11-22T04:59:59Z"),
        source = "polyphony-cdn",
        fetchedAtMs = 0,
        laps = 3,
        tyreFamily = "Racing",
        tyreCompounds = listOf("Soft"),
        cars = listOf("Honda NSX"),
    )

    private fun matchKeyCase(id: String, label: String, kind: EventKind = EventKind.Daily): MatchKeyCase {
        val event = tag(id = id, kind = kind, label = label)
        return MatchKeyCase(event, event.matchKey)
    }

    private fun normalizedDailyCase(event: EventTag): NormalizedDailyCase =
        NormalizedDailyCase(event, event.normalizedDaily())

    private fun statusCase(event: EventTag, nowMs: Long, cacheIds: Set<String> = emptySet()): StatusCase =
        StatusCase(event, nowMs, cacheIds.toList(), event.status(nowMs, cacheIds).name)

    private fun dateCase(iso: String): DateCase {
        val epochMs = epoch(iso)
        return DateCase(epochMs, isoWeekOf(epochMs), weekStartLabel(epochMs), startOfIsoWeek(epochMs))
    }

    private fun rangeCase(startMs: Long, endMs: Long, offsetSeconds: Int): RangeLabelCase = RangeLabelCase(
        startMs = startMs,
        endMs = endMs,
        offsetSeconds = offsetSeconds,
        expected = eventRangeLabel(startMs, endMs, ZoneOffset.ofTotalSeconds(offsetSeconds)),
    )

    private fun fixture(): Fixture {
        val matchKey = listOf(
            matchKeyCase("daily-Daily Race A-2026-11-16", "Daily Race A!"),
            matchKeyCase("polyphony: 2026/11 round-1 (A)", "Feed Event!", EventKind.TimeTrial),
            matchKeyCase("manual-1700000000000", "Daily Race A!"),
            matchKeyCase("manual-1700000000001", "daily-race-a"),
            matchKeyCase("manual-1700000000002", "  Sunday Cup: Stage 2! "),
        )

        val normalizedDaily = listOf(
            normalizedDailyCase(
                tag(
                    id = "daily-legacy-monday",
                    label = "Daily Race A",
                    startMs = epoch("2026-11-16T00:00:00Z"),
                    endMs = epoch("2026-11-22T23:59:59Z"),
                ),
            ),
            normalizedDailyCase(
                tag(
                    id = "daily-fixture-2026-11-16 00:00:00",
                    label = "Daily Race B",
                ),
            ),
            normalizedDailyCase(
                tag(
                    id = "daily-normalized",
                    label = "Daily Race C",
                    startMs = epoch("2026-11-16T07:00:00Z"),
                    endMs = epoch("2026-11-23T06:59:59Z"),
                ),
            ),
            normalizedDailyCase(
                tag(
                    id = "daily-tuesday",
                    label = "Daily Race D",
                    startMs = epoch("2026-11-17T00:00:00Z"),
                    endMs = epoch("2026-11-23T23:59:59Z"),
                ),
            ),
            normalizedDailyCase(
                tag(
                    id = "time-trial-monday",
                    kind = EventKind.TimeTrial,
                    label = "Time Trial A",
                    startMs = epoch("2026-11-16T00:00:00Z"),
                    endMs = epoch("2026-11-22T23:59:59Z"),
                ),
            ),
            normalizedDailyCase(
                tag(
                    id = "daily-fixture-2026-11-23 00:00:00",
                    label = "Daily Race E",
                    startMs = epoch("2026-11-23T00:00:00Z"),
                    endMs = epoch("2026-11-30T06:59:59Z"),
                ),
            ),
        )

        val now = epoch("2026-11-17T12:00:00Z")
        val autoTag = tag(id = "daily-auto", label = "Daily Race F", auto = true)
        val status = listOf(
            statusCase(
                tag(
                    id = "daily-upcoming",
                    label = "Daily Race G",
                    auto = true,
                    startMs = epoch("2026-11-23T07:00:00Z"),
                    endMs = epoch("2026-11-30T06:59:59Z"),
                ),
                now,
            ),
            statusCase(
                tag(
                    id = "daily-current",
                    label = "Daily Race H",
                    auto = true,
                    startMs = epoch("2026-11-16T07:00:00Z"),
                    endMs = epoch("2026-11-23T06:59:59Z"),
                ),
                now,
            ),
            statusCase(
                tag(
                    id = "daily-lapsed",
                    label = "Daily Race I",
                    auto = true,
                    startMs = epoch("2026-11-09T07:00:00Z"),
                    endMs = epoch("2026-11-16T06:59:59Z"),
                ),
                now,
            ),
            statusCase(autoTag, now),
            statusCase(autoTag, now, setOf(autoTag.id)),
            statusCase(
                tag(id = "manual-1700000000000", label = "Daily Race J", auto = false),
                now,
            ),
        )

        val dates = listOf(
            dateCase("2026-11-16T07:00:00Z"),
            dateCase("2026-11-17T09:00:00Z"),
            dateCase("2026-12-01T00:00:00Z"),
            dateCase("2026-12-31T23:30:00Z"),
            dateCase("2027-01-01T00:00:00Z"),
            dateCase("2027-01-04T00:00:00Z"),
        )

        val eventRangeLabel = listOf(
            rangeCase(epoch("2026-11-30T23:30:00Z"), epoch("2026-12-01T00:30:00Z"), 0),
            rangeCase(epoch("2026-12-31T23:30:00Z"), epoch("2027-01-01T00:30:00Z"), 0),
            rangeCase(epoch("2026-11-30T14:30:00Z"), epoch("2026-11-30T15:30:00Z"), 32_400),
            rangeCase(epoch("2026-12-31T14:30:00Z"), epoch("2026-12-31T15:30:00Z"), 32_400),
            rangeCase(epoch("2026-12-31T00:00:00Z"), epoch("2026-12-31T10:00:00Z"), 32_400),
            rangeCase(epoch("2026-11-16T07:00:00Z"), epoch("2026-11-22T23:00:00Z"), 0),
            rangeCase(epoch("2026-12-31T23:30:00Z"), epoch("2026-12-31T23:30:00Z"), 0),
        )

        val capturedAt = epoch("2026-11-21T18:00:00Z")
        fun repairTag(id: String = "champ-22-1800-r4", auto: Boolean = true) = tag(
            id = id,
            kind = EventKind.Championship,
            label = "World Series 2026 - Exhibition 3 R4",
            series = "Manufacturers Cup",
            round = 4,
            carClass = "Gr.3",
            auto = auto,
            startMs = epoch("2026-11-21T08:00:00Z"),
            endMs = epoch("2026-11-21T21:59:59Z"),
        )
        fun repairCase(event: EventTag, events: List<CachedEvent>) = RepairCase(
            tag = event,
            events = events,
            createdAtMs = capturedAt,
            expected = event.repairedFrom(events, capturedAt),
        )
        val matched = cached(id = "champ-22-1801-r4")
        val repairedFrom = listOf(
            repairCase(repairTag(), listOf(matched)),
            repairCase(repairTag(), listOf(matched, cached(id = "champ-22-1802-r4"))),
            repairCase(repairTag(auto = false), listOf(matched)),
            repairCase(repairTag(id = "champ-22-1801-r4"), listOf(matched)),
        )

        return Fixture(
            matchKey = matchKey,
            normalizedDaily = normalizedDaily,
            status = status,
            dates = dates,
            eventRangeLabel = eventRangeLabel,
            repairedFrom = repairedFrom,
        )
    }

    @Test
    fun `event tag fixtures match shared corpus`() {
        val canonical = json.encodeToString(Fixture.serializer(), fixture()) + "\n"
        val target = System.getenv("LAPCRAFT_WRITE_CONFORMANCE")
        if (target != null) {
            val file = Path.of(target, "events/tags.json")
            Files.createDirectories(file.parent)
            Files.writeString(file, canonical)
            return
        }
        val resource = "/events/tags.json"
        val existing = javaClass.getResourceAsStream(resource)?.use { it.readBytes().decodeToString() }
        assertTrue(existing != null, "missing conformance resource $resource")
        assertTrue(
            Json.parseToJsonElement(canonical) == Json.parseToJsonElement(existing!!),
            "events/tags.json differs from generated fixture",
        )
    }
}
