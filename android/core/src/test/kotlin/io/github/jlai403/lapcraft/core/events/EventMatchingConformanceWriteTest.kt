package io.github.jlai403.lapcraft.core.events

import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapSummary
import io.github.jlai403.lapcraft.core.tire.TyreCompound
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import java.nio.file.Files
import java.nio.file.Path
import java.time.Instant

class EventMatchingConformanceWriteTest {
    private val json = Json { prettyPrint = true; encodeDefaults = true }
    private val marginMs = 12L * 60 * 60 * 1000
    private val eventStart = epoch("2026-11-16T07:00:00Z")
    private val eventEnd = epoch("2026-11-23T06:59:59Z")
    private val during = epoch("2026-11-17T12:00:00Z")
    private val groupNow = epoch("2026-11-17T12:00:00Z")

    @Serializable
    private data class Facts(
        val createdAtMs: Long,
        val trackLabel: String?,
        val carName: String?,
        val carClass: String?,
        val tyreFamily: String?,
        val tyreTier: String?,
        val lapNumber: Int,
    )

    @Serializable
    private data class ExpectedSuggestion(
        val eventId: String,
        val score: Int,
        val reasons: List<String>,
    )

    @Serializable
    private data class MatchCase(
        val name: String,
        val facts: Facts,
        val events: List<CachedEvent>,
        val expectedTag: EventTag?,
        val expectedSuggestions: List<ExpectedSuggestion>,
    )

    @Serializable
    private data class MatchingFixture(
        val cases: List<MatchCase>,
    )

    @Serializable
    private data class GroupLap(
        val lapId: String,
        val event: EventTag?,
        val lapTimeMs: Int,
        val capturedAtMs: Long,
    )

    @Serializable
    private data class ExpectedLap(
        val lapId: String,
        val event: EventTag?,
        val lapTimeMs: Int,
        val capturedAtMs: Long,
    )

    @Serializable
    private data class ExpectedGroup(
        val key: String,
        val tag: EventTag?,
        val status: String,
        val laps: List<ExpectedLap>,
        val bestLapMs: Int,
    )

    @Serializable
    private data class GroupCase(
        val name: String,
        val laps: List<GroupLap>,
        val cache: List<CachedEvent>,
        val nowMs: Long,
        val groups: List<ExpectedGroup>,
    )

    @Serializable
    private data class GroupsFixture(
        val cases: List<GroupCase>,
    )

    private fun epoch(iso: String): Long = Instant.parse(iso).toEpochMilli()

    private fun facts(
        createdAtMs: Long,
        trackLabel: String? = null,
        carName: String? = null,
        carClass: String? = null,
        tyre: TyreCompound? = null,
        lapNumber: Int = 0,
    ) = Facts(
        createdAtMs = createdAtMs,
        trackLabel = trackLabel,
        carName = carName,
        carClass = carClass,
        tyreFamily = tyre?.family,
        tyreTier = tyre?.tier?.name,
        lapNumber = lapNumber,
    )

    private fun lapEventFacts(input: Facts): LapEventFacts {
        val tyre = if (input.tyreFamily != null && input.tyreTier != null) {
            TyreCompound.entries.firstOrNull {
                it.family == input.tyreFamily && it.tier.name == input.tyreTier
            }
        } else {
            null
        }
        return LapEventFacts(
            createdAtMs = input.createdAtMs,
            trackLabel = input.trackLabel,
            carName = input.carName,
            carClass = input.carClass,
            tyre = tyre,
            lapNumber = input.lapNumber,
        )
    }

    private fun cached(
        id: String,
        label: String = "Daily Race A \u00b7 W47",
        kind: EventKind = EventKind.Daily,
        series: String? = null,
        round: Int? = null,
        carClass: String? = null,
        trackName: String? = "Suzuka Circuit",
        ownerCarName: String? = null,
        startMs: Long = eventStart,
        endMs: Long = eventEnd,
        laps: Int? = null,
        tyreFamily: String? = null,
        tyreCompounds: List<String> = emptyList(),
        cars: List<String> = emptyList(),
    ) = CachedEvent(
        id = id,
        kind = kind,
        label = label,
        series = series,
        round = round,
        carClass = carClass,
        trackName = trackName,
        ownerCarName = ownerCarName,
        startMs = startMs,
        endMs = endMs,
        source = "polyphony-cdn",
        fetchedAtMs = 0,
        laps = laps,
        tyreFamily = tyreFamily,
        tyreCompounds = tyreCompounds,
        cars = cars,
    )

    private fun matchCase(name: String, facts: Facts, events: List<CachedEvent>): MatchCase {
        val result = EventMatcher.match(lapEventFacts(facts), events)
        return MatchCase(
            name = name,
            facts = facts,
            events = events,
            expectedTag = result.tag,
            expectedSuggestions = result.suggestions.map { suggestion ->
                ExpectedSuggestion(
                    eventId = suggestion.event.id,
                    score = suggestion.score,
                    reasons = suggestion.reasons.map { it.name },
                )
            },
        )
    }

    private fun matchingFixture(): MatchingFixture {
        val fullSignals = matchCase(
            name = "all signals score and order reasons",
            facts = facts(
                during,
                trackLabel = "Suzuka Circuit",
                carName = "Honda NSX",
                carClass = "Gr.3",
                tyre = TyreCompound.RACING_SOFT,
            ),
            events = listOf(
                cached(
                    id = "match-full",
                    carClass = "Gr.3",
                    cars = listOf("Honda NSX"),
                    ownerCarName = "Honda NSX",
                    tyreFamily = "Racing",
                    tyreCompounds = listOf("Soft"),
                ),
            ),
        )

        val carInCars = matchCase(
            name = "car in cars scores three",
            facts = facts(during, carName = "Honda NSX"),
            events = listOf(
                cached(id = "match-cars", trackName = null, cars = listOf("Honda NSX")),
            ),
        )

        val ownerCar = matchCase(
            name = "owner car scores three",
            facts = facts(during, carName = "Honda NSX"),
            events = listOf(
                cached(id = "match-owner", trackName = null, ownerCarName = "Honda NSX"),
            ),
        )

        val carBothSources = matchCase(
            name = "car in both sources counts once",
            facts = facts(during, carName = "Honda NSX"),
            events = listOf(
                cached(
                    id = "match-car-once",
                    trackName = null,
                    cars = listOf("Honda NSX"),
                    ownerCarName = "Honda NSX",
                ),
            ),
        )

        val carClassScore = matchCase(
            name = "car class scores two",
            facts = facts(during, carClass = "Gr.3"),
            events = listOf(cached(id = "match-class", trackName = null, carClass = "Gr.3")),
        )

        val tyreAllowed = matchCase(
            name = "tyre family and allowed compound scores two",
            facts = facts(during, tyre = TyreCompound.RACING_SOFT),
            events = listOf(
                cached(
                    id = "match-tyre",
                    trackName = null,
                    tyreFamily = "Racing",
                    tyreCompounds = listOf("Soft"),
                ),
            ),
        )

        val outsideMargin = matchCase(
            name = "outside twelve hour margin excluded",
            facts = facts(during, trackLabel = "Suzuka Circuit"),
            events = listOf(
                cached(
                    id = "match-outside-before",
                    startMs = during - 30 * 60 * 60 * 1000L,
                    endMs = during - marginMs - 1,
                ),
                cached(
                    id = "match-outside-after",
                    startMs = during + marginMs + 1,
                    endMs = during + 30 * 60 * 60 * 1000L,
                ),
            ),
        )

        val wrongTrack = matchCase(
            name = "wrong track excluded",
            facts = facts(
                during,
                trackLabel = "Suzuka Circuit",
                carName = "Honda NSX",
                carClass = "Gr.3",
            ),
            events = listOf(
                cached(
                    id = "match-wrong-track",
                    trackName = "Monza",
                    carClass = "Gr.3",
                    cars = listOf("Honda NSX"),
                ),
            ),
        )

        val roadGrN = matchCase(
            name = "road class accepts gr n",
            facts = facts(during, carClass = "Gr.N"),
            events = listOf(cached(id = "match-road-grn", trackName = null, carClass = "Road")),
        )

        val roadGrNSpelled = matchCase(
            name = "road class accepts grn spelling",
            facts = facts(during, carClass = "grn"),
            events = listOf(cached(id = "match-road-grn2", trackName = null, carClass = "Road")),
        )

        val incompatibleClass = matchCase(
            name = "incompatible class excluded",
            facts = facts(during, trackLabel = "Suzuka Circuit", carClass = "Gr.3"),
            events = listOf(
                cached(id = "match-class-mismatch", carClass = "Gr.4"),
            ),
        )

        val lapsTooFew = matchCase(
            name = "laps fewer than lap number excluded",
            facts = facts(
                during,
                trackLabel = "Suzuka Circuit",
                carClass = "Gr.3",
                lapNumber = 4,
            ),
            events = listOf(
                cached(id = "match-laps", carClass = "Gr.3", laps = 3),
            ),
        )

        val noEvents = matchCase(
            name = "no cached events",
            facts = facts(
                during,
                trackLabel = "Suzuka Circuit",
                carName = "Honda NSX",
                carClass = "Gr.3",
                tyre = TyreCompound.RACING_SOFT,
                lapNumber = 3,
            ),
            events = emptyList(),
        )

        val singleTrackOnlyCandidate = matchCase(
            name = "single track signal only candidate auto tags",
            facts = facts(during, trackLabel = "Suzuka Circuit"),
            events = listOf(cached(id = "match-track-only")),
        )

        val singleTrackMultiple = matchCase(
            name = "single track signal multiple candidates rejects auto tag",
            facts = facts(during, trackLabel = "Suzuka Circuit"),
            events = listOf(
                cached(id = "match-track-multi-early", startMs = eventStart),
                cached(id = "match-track-multi-late", startMs = eventStart + 3_600_000L),
            ),
        )

        val singleNonTrack = matchCase(
            name = "single non track signal rejects auto tag",
            facts = facts(during, carName = "Honda NSX"),
            events = listOf(cached(id = "match-car-only", trackName = null, cars = listOf("Honda NSX"))),
        )

        val leadOne = matchCase(
            name = "lead of exactly one rejects auto tag",
            facts = facts(
                during,
                trackLabel = "Suzuka Circuit",
                carName = "Honda NSX",
                carClass = "Gr.3",
            ),
            events = listOf(
                cached(
                    id = "match-lead-top",
                    carClass = null,
                    cars = listOf("Honda NSX"),
                ),
                cached(
                    id = "match-lead-second",
                    carClass = "Gr.3",
                ),
            ),
        )

        val tieOrderingCreatedAt = epoch("2026-11-20T12:00:00Z")
        val tieOrdering = matchCase(
            name = "tie ordering active window then later start",
            facts = facts(tieOrderingCreatedAt, trackLabel = "Suzuka Circuit"),
            events = listOf(
                cached(
                    id = "match-tie-future",
                    startMs = epoch("2026-11-20T16:00:00Z"),
                    endMs = epoch("2026-11-20T20:00:00Z"),
                ),
                cached(
                    id = "match-tie-active-early",
                    startMs = epoch("2026-11-20T00:00:00Z"),
                    endMs = epoch("2026-11-20T23:59:59Z"),
                ),
                cached(
                    id = "match-tie-active-late",
                    startMs = epoch("2026-11-20T10:00:00Z"),
                    endMs = epoch("2026-11-20T14:00:00Z"),
                ),
            ),
        )

        val truncatedEvents = listOf(
            cached(
                id = "match-truncate-full",
                carClass = "Gr.3",
                cars = listOf("Honda NSX"),
                ownerCarName = "Honda NSX",
                tyreFamily = "Racing",
                tyreCompounds = listOf("Soft"),
            ),
        ) + (5 downTo 1).map { index ->
            cached(
                id = "match-truncate-track-$index",
                startMs = eventStart + index * 3_600_000L,
            )
        }
        val truncated = matchCase(
            name = "suggestions truncated to five with reason order",
            facts = facts(
                during,
                trackLabel = "Suzuka Circuit",
                carName = "Honda NSX",
                carClass = "Gr.3",
                tyre = TyreCompound.RACING_SOFT,
            ),
            events = truncatedEvents,
        )

        return MatchingFixture(
            cases = listOf(
                fullSignals,
                carInCars,
                ownerCar,
                carBothSources,
                carClassScore,
                tyreAllowed,
                outsideMargin,
                wrongTrack,
                roadGrN,
                roadGrNSpelled,
                incompatibleClass,
                lapsTooFew,
                noEvents,
                singleTrackOnlyCandidate,
                singleTrackMultiple,
                singleNonTrack,
                leadOne,
                tieOrdering,
                truncated,
            ),
        )
    }

    private fun tag(
        id: String,
        label: String,
        kind: EventKind = EventKind.Daily,
        auto: Boolean = true,
        startMs: Long? = null,
        endMs: Long? = null,
    ) = EventTag(
        id = id,
        kind = kind,
        label = label,
        auto = auto,
        startMs = startMs,
        endMs = endMs,
    )

    private fun lap(
        lapId: String,
        lapTimeMs: Int,
        capturedAtMs: Long,
        event: EventTag? = null,
    ) = GroupLap(
        lapId = lapId,
        event = event,
        lapTimeMs = lapTimeMs,
        capturedAtMs = capturedAtMs,
    )

    private fun toSummary(lap: GroupLap) = LapSummary(
        lapId = LapId(lap.lapId),
        lapTimeMs = lap.lapTimeMs,
        createdAt = Instant.ofEpochMilli(lap.capturedAtMs).toString(),
        trackLabel = "Suzuka Circuit",
        carName = "Honda NSX",
        hasReplay = false,
        replayPending = false,
        event = lap.event,
    )

    private fun groupCase(
        name: String,
        laps: List<GroupLap>,
        cache: List<CachedEvent> = emptyList(),
        nowMs: Long = groupNow,
    ): GroupCase {
        val inputById = laps.associateBy { it.lapId }
        val groups = laps.map(::toSummary).eventGroups(cache, nowMs)
        return GroupCase(
            name = name,
            laps = laps,
            cache = cache,
            nowMs = nowMs,
            groups = groups.map { group ->
                ExpectedGroup(
                    key = group.key,
                    tag = group.tag,
                    status = group.status.name,
                    laps = group.laps.map { summary ->
                        val input = inputById.getValue(summary.lapId.value)
                        ExpectedLap(
                            lapId = input.lapId,
                            event = input.event,
                            lapTimeMs = input.lapTimeMs,
                            capturedAtMs = input.capturedAtMs,
                        )
                    },
                    bestLapMs = group.bestLapMs,
                )
            },
        )
    }

    private fun groupingFixture(): GroupsFixture {
        val currentLate = tag(
            id = "tt-current-late",
            label = "Time Trial \u00b7 Suzuka",
            kind = EventKind.TimeTrial,
            startMs = epoch("2026-11-16T18:00:00Z"),
            endMs = epoch("2026-11-18T06:59:59Z"),
        )
        val currentEarly = tag(
            id = "daily-current-early",
            label = "Daily Race A \u00b7 W47",
            startMs = epoch("2026-11-16T07:00:00Z"),
            endMs = epoch("2026-11-23T06:59:59Z"),
        )
        val pastLaterEnd = tag(
            id = "tt-past-later-end",
            label = "Time Trial \u00b7 Monza",
            kind = EventKind.TimeTrial,
            startMs = epoch("2026-11-10T10:00:00Z"),
            endMs = epoch("2026-11-12T12:00:00Z"),
        )
        val pastEarlierEnd = tag(
            id = "tt-past-earlier-end",
            label = "Time Trial \u00b7 Interlagos",
            kind = EventKind.TimeTrial,
            startMs = epoch("2026-11-11T10:00:00Z"),
            endMs = epoch("2026-11-12T08:00:00Z"),
        )
        val ordering = groupCase(
            name = "current and past order with untagged after current",
            laps = listOf(
                lap("past-b", 86_000, epoch("2026-11-11T12:00:00Z"), pastEarlierEnd),
                lap("untagged-old", 94_000, epoch("2026-11-01T10:00:00Z")),
                lap("current-early", 91_000, epoch("2026-11-16T08:00:00Z"), currentEarly),
                lap("past-a", 87_000, epoch("2026-11-11T11:00:00Z"), pastLaterEnd),
                lap("current-late-slow", 92_000, epoch("2026-11-17T08:00:00Z"), currentLate),
                lap("current-late-fast", 89_500, epoch("2026-11-17T09:00:00Z"), currentLate),
                lap("untagged-new", 93_000, epoch("2026-11-16T11:00:00Z")),
            ),
        )

        val legacyDaily = tag(
            id = "daily-Daily Race C-2026-11-16 00:00:00",
            label = "Daily Race C \u00b7 W47",
            startMs = epoch("2026-11-16T00:00:00Z"),
            endMs = epoch("2026-11-22T23:59:59Z"),
        )
        val legacyNormalization = groupCase(
            name = "legacy daily window normalizes to sport mode reset",
            laps = listOf(lap("legacy-daily", 90_000, epoch("2026-11-16T22:31:13Z"), legacyDaily)),
            nowMs = epoch("2026-11-23T05:00:00Z"),
        )

        val windowlessDaily = tag(
            id = "daily-group-window",
            label = "Daily Race D",
            startMs = null,
            endMs = null,
        )
        val windowedDaily = tag(
            id = "daily-group-window",
            label = "Daily Race D",
            startMs = epoch("2026-11-16T07:00:00Z"),
            endMs = epoch("2026-11-23T06:59:59Z"),
        )
        val windowFromAnyLap = groupCase(
            name = "group window comes from any lap",
            laps = listOf(
                lap("daily-windowless-first", 90_000, epoch("2026-11-16T10:00:00Z"), windowlessDaily),
                lap("daily-windowed-second", 91_000, epoch("2026-11-17T10:00:00Z"), windowedDaily),
            ),
        )

        val manualOld = tag(
            id = "manual-1700000000000",
            label = "World Series \u00b7 R3",
            kind = EventKind.Championship,
            auto = false,
        )
        val manualOldCase = groupCase(
            name = "manual tag older than current week lapses",
            laps = listOf(lap("manual-old", 90_000, epoch("2026-11-10T10:00:00Z"), manualOld)),
        )

        val manualCurrentWeek = tag(
            id = "manual-1700000000001",
            label = "World Series \u00b7 R4",
            kind = EventKind.Championship,
            auto = false,
        )
        val manualCurrentCase = groupCase(
            name = "manual tag in current week stays unknown",
            laps = listOf(lap("manual-new", 90_000, epoch("2026-11-16T10:00:00Z"), manualCurrentWeek)),
        )

        val manualWindow = tag(
            id = "manual-1700000000002",
            label = "Special Event",
            kind = EventKind.Championship,
            auto = false,
            startMs = epoch("2026-11-16T00:00:00Z"),
            endMs = epoch("2026-11-23T23:59:59Z"),
        )
        val manualWindowCase = groupCase(
            name = "manual tag with current window stays current",
            laps = listOf(lap("manual-window", 90_000, epoch("2026-11-16T10:00:00Z"), manualWindow)),
        )

        val autoCached = tag(
            id = "auto-cached",
            label = "World Series \u00b7 R1",
            kind = EventKind.Championship,
        )
        val autoMissing = tag(
            id = "auto-missing",
            label = "World Series \u00b7 R2",
            kind = EventKind.Championship,
        )
        val cacheStatus = groupCase(
            name = "auto tags follow cache ids without a window",
            laps = listOf(
                lap("auto-cached-lap", 90_000, epoch("2026-11-16T10:00:00Z"), autoCached),
                lap("auto-missing-lap", 95_000, epoch("2026-11-16T10:00:00Z"), autoMissing),
            ),
            cache = listOf(cached(id = "auto-cached", kind = EventKind.Championship)),
        )

        val sharedFirst = tag(
            id = "manual-1700000000003",
            label = "World Series \u00b7 R3",
            kind = EventKind.Championship,
            auto = false,
        )
        val sharedSecond = tag(
            id = "manual-1700000000004",
            label = "World Series: R3!",
            kind = EventKind.Championship,
            auto = false,
        )
        val sharedManual = groupCase(
            name = "manual tags with same normalized label share a group",
            laps = listOf(
                lap("manual-shared-a", 90_000, epoch("2026-11-16T10:00:00Z"), sharedFirst),
                lap("manual-shared-b", 92_000, epoch("2026-11-16T11:00:00Z"), sharedSecond),
            ),
        )

        return GroupsFixture(
            cases = listOf(
                ordering,
                legacyNormalization,
                windowFromAnyLap,
                manualOldCase,
                manualCurrentCase,
                manualWindowCase,
                cacheStatus,
                sharedManual,
            ),
        )
    }

    private fun verifyFixture(relative: String, canonical: String) {
        val target = System.getenv("LAPCRAFT_WRITE_CONFORMANCE")
        if (target != null) {
            val file = Path.of(target, relative)
            Files.createDirectories(file.parent)
            Files.writeString(file, canonical)
            return
        }
        val resource = "/$relative"
        val existing = javaClass.getResourceAsStream(resource)?.use { it.readBytes().decodeToString() }
        assertTrue(existing != null, "missing conformance resource $resource")
        assertEquals(
            Json.parseToJsonElement(canonical),
            Json.parseToJsonElement(existing!!),
            "$relative differs from generated fixture",
        )
    }

    @Test
    fun `event matching fixture matches shared corpus`() {
        val canonical = json.encodeToString(MatchingFixture.serializer(), matchingFixture()) + "\n"
        verifyFixture("events/matching.json", canonical)
    }

    @Test
    fun `event groups fixture matches shared corpus`() {
        val canonical = json.encodeToString(GroupsFixture.serializer(), groupingFixture()) + "\n"
        verifyFixture("events/groups.json", canonical)
    }
}
