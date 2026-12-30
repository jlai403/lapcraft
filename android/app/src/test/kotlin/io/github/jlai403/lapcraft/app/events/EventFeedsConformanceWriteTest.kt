package io.github.jlai403.lapcraft.app.events

import io.github.jlai403.lapcraft.core.events.CachedEvent
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.file.Files
import java.nio.file.Path
import java.time.Instant

class EventFeedsConformanceWriteTest {
    private val json = Json { prettyPrint = true; encodeDefaults = true }

    @Serializable
    private data class DailyCase(
        val name: String,
        val thisWeek: String?,
        val nextWeek: String?,
        val ownerDaily: String?,
        val expected: List<CachedEvent>,
    )

    @Serializable
    private data class TimeTrialCase(
        val name: String,
        val ttLive: String?,
        val ownerTt: String?,
        val expected: List<CachedEvent>,
    )

    @Serializable
    private data class PolyphonyCase(
        val name: String,
        val raw: String,
        val expected: List<CachedEvent>,
    )

    @Serializable
    private data class RegionCase(
        val country: String,
        val expected: Int,
    )

    @Serializable
    private data class Fixture(
        val dailies: List<DailyCase>,
        val timeTrials: List<TimeTrialCase>,
        val polyphonyActive: List<PolyphonyCase>,
        val regions: List<RegionCase>,
    )

    private fun epoch(iso: String): Long = Instant.parse(iso).toEpochMilli()

    private fun dailyCase(
        name: String,
        thisWeek: String?,
        nextWeek: String?,
        ownerDaily: String? = null,
    ): DailyCase {
        val parsed = GridStatsEventParser.parseDailies(thisWeek, nextWeek, "driver_test", ownerDaily)
        return DailyCase(name, thisWeek, nextWeek, ownerDaily, parsed.map { it.copy(fetchedAtMs = 0) })
    }

    private fun timeTrialCase(name: String, ttLive: String?, ownerTt: String? = null): TimeTrialCase {
        val parsed = GridStatsEventParser.parseTimeTrials(ttLive, "driver_test", ownerTt)
        return TimeTrialCase(name, ttLive, ownerTt, parsed.map { it.copy(fetchedAtMs = 0) })
    }

    private fun polyphonyCase(name: String, raw: String): PolyphonyCase =
        PolyphonyCase(name, raw, PolyphonyCdnParser.parseActive(raw).map { it.copy(fetchedAtMs = 0) })

    private fun fixture(): Fixture {
        val thisWeekDailies = """
            {"data":[
              {"race_type":"A","track_name":"Suzuka Circuit","begin_date":"2026-11-16 00:00:00",
               "end_date":"2026-11-22 23:59:59","car_class":"Gr.4","laps":5,
               "raw_payload":{"regulation":{"tire":"Racing",
                 "required_compounds":["Soft","Medium"],"compounds":["Hard"]}},
               "meta_car":{"name":"MAZDA3 Gr.4"},
               "other_cars":[{"name":"Honda Civic Type R Gr.4"}]},
              {"race_type":"B","track_name":"Deep Forest Raceway","begin_date":"2026-11-16 00:00:00",
               "end_date":"2026-11-22 23:59:59","car_class":"Gr.3","laps":"3",
               "raw_payload":{"regulation":{"tire":"Sports","compounds":["Sports Soft"]}},
               "meta_car":{"name":"Nissan GT-R NISMO GT3"},
               "other_cars":[{"name":"Toyota GR Supra Racing Concept"}]},
              {"race_type":"Daily Race C","track_name":"Monza","begin_date":"2026-11-16 00:00:00",
               "end_date":"2026-11-22 23:59:59","car_class":"Gr.1","laps":7}
            ]}
        """.trimIndent()
        val nextWeekDailies = """
            {"data":[
              {"race_type":"B","track_name":"Tsukuba Circuit","begin_date":"2026-11-23 00:00:00",
               "end_date":"2026-11-29 23:59:59","car_class":"Gr.2"}
            ]}
        """.trimIndent()
        val ownerDaily = """
            {"results":[
              {"race_type":"B","track_name":"Suzuka Circuit","car_name":"Wrong Track Car"},
              {"race_type":"A","track_name":"Suzuka Circuit","car_name":"MAZDA3 Gr.4"},
              {"race_type":"B","track_name":"Deep Forest Raceway","car_name":"Nissan GT-R NISMO GT3"},
              {"race_type":"Daily Race C","track_name":"Monza","car_name":"Toyota GR010 Hybrid"},
              {"race_type":"B","track_name":"Tsukuba Circuit","car_name":"Honda NSX GT500"}
            ]}
        """.trimIndent()
        val dailies = listOf(
            dailyCase("this week and next week dailies", thisWeekDailies, nextWeekDailies, ownerDaily),
            dailyCase("malformed week body returns empty", "{not json", null),
            dailyCase("null week inputs return empty", null, null),
            dailyCase("malformed next week keeps this week", thisWeekDailies, "[1,2,3]"),
        )
        val mainDailies = dailies.first().expected
        assertEquals(
            listOf(
                "Daily Race A · W47",
                "Daily Race B · W47",
                "Daily Race C · W47",
                "Daily Race B · W48",
            ),
            mainDailies.map { it.label },
        )
        assertEquals(epoch("2026-11-16T07:00:00Z"), mainDailies.first().startMs)
        assertEquals(epoch("2026-11-23T06:59:59Z"), mainDailies.first().endMs)
        assertEquals(epoch("2026-11-23T07:00:00Z"), mainDailies.last().startMs)
        assertEquals(epoch("2026-11-30T06:59:59Z"), mainDailies.last().endMs)
        assertEquals("MAZDA3 Gr.4", mainDailies[0].ownerCarName)
        assertEquals("Nissan GT-R NISMO GT3", mainDailies[1].ownerCarName)
        assertEquals("Toyota GR010 Hybrid", mainDailies[2].ownerCarName)
        assertEquals("Honda NSX GT500", mainDailies[3].ownerCarName)
        assertEquals("Racing", mainDailies[0].tyreFamily)
        assertEquals(listOf("Soft", "Medium"), mainDailies[0].tyreCompounds)
        assertEquals(listOf("Sports Soft"), mainDailies[1].tyreCompounds)
        assertEquals(listOf("MAZDA3 Gr.4", "Honda Civic Type R Gr.4"), mainDailies[0].cars)
        assertEquals(5, mainDailies[0].laps)

        val ttLive = """
            {"data":[
              {"event_id":901,"title":"Time Trial","track_name":"Suzuka Circuit",
               "begin_date":"2026-11-16 07:00:00","end_date":"2026-11-23 07:00:00",
               "car_name":"Honda NSX",
               "regulation":{"tire":"Racing","compounds":["Racing Soft"]}},
              {"event_id":902,"title":"Time Trial","track":"Brands Hatch",
               "begin_date":"2026-11-16 07:00:00","end_date":"2026-11-23 07:00:00",
               "car_name":"Toyota GR Supra Racing Concept",
               "regulation":{"tire":"Sports","compounds":["Sports Medium"]}},
              {"event_id":"903","title":"Time Trial 3",
               "begin_date":"2026-11-16 07:00:00","end_date":"2026-11-23 07:00:00"},
              {"event_id":904,"title":"   ","begin_date":"2026-11-16 07:00:00"}
            ]}
        """.trimIndent()
        val ownerTt = """
            {"results":[
              {"event_id":901,"car_name":"Honda NSX"},
              {"event_id":"903","car_name":"MAZDA3 Gr.4"}
            ]}
        """.trimIndent()
        val timeTrials = listOf(
            timeTrialCase("time trial tracks, labels and owner cars", ttLive, ownerTt),
            timeTrialCase("malformed time trial body returns empty", "{not json"),
            timeTrialCase("null time trial body returns empty", null),
        )
        val mainTimeTrials = timeTrials.first().expected
        assertEquals(
            listOf(
                "Time Trial · Suzuka Circuit",
                "Time Trial · Brands Hatch",
                "Time Trial 3",
                "Time Trial",
            ),
            mainTimeTrials.map { it.label },
        )
        assertEquals("Suzuka Circuit", mainTimeTrials[0].trackName)
        assertEquals("Brands Hatch", mainTimeTrials[1].trackName)
        assertEquals(listOf("Honda NSX"), mainTimeTrials[0].cars)
        assertEquals("Racing", mainTimeTrials[0].tyreFamily)
        assertEquals(listOf("Racing Soft"), mainTimeTrials[0].tyreCompounds)
        assertEquals("Honda NSX", mainTimeTrials[0].ownerCarName)
        assertNull(mainTimeTrials[1].ownerCarName)
        assertEquals("MAZDA3 Gr.4", mainTimeTrials[2].ownerCarName)
        assertEquals(mainTimeTrials[3].startMs, mainTimeTrials[3].endMs)

        val manufacturers = """
            {"result":[
              {"championship_title_map":{"GB":"World Series 2026 - Exhibition 3"},
               "season_title_map":{"GB":"Manufacturers Cup"},
               "season_id":1801,"series_id":22,
               "rounds":[
                 {"round_id":1,"car_class":"CAR_CLASS_GR1",
                  "start_date":"2026-11-21T15:00:00Z","end_date":"2026-11-21T20:59:59Z"},
                 {"round_id":2,"car_class":"CAR_CLASS_GR2",
                  "start_date":"2026-11-21T16:00:00Z","end_date":"2026-11-21T21:59:59Z"},
                 {"round_id":3,"car_class":"CAR_CLASS_GR3",
                  "start_date":"2026-11-21T17:00:00Z","end_date":"2026-11-21T22:59:59Z"},
                 {"round_id":4,"car_class":"CAR_CLASS_GR4",
                  "start_date":"2026-11-21T18:00:00Z","end_date":"2026-11-21T23:59:59Z"},
                 {"round_id":5,"car_class":"CAR_CLASS_GRB",
                  "start_date":"2026-11-21T19:00:00Z","end_date":"2026-11-22T00:59:59Z"},
                 {"round_id":6,"car_class":"CAR_CLASS_GRX",
                  "start_date":"2026-11-21T20:00:00Z","end_date":"2026-11-22T01:59:59Z"},
                 {"round_id":7,"car_class":"CAR_CLASS_GRN",
                  "start_date":"2026-11-21T21:00:00Z","end_date":"2026-11-22T02:59:59Z"},
                 {"round_id":8,"car_class":"CAR_CLASS_INVALID",
                  "start_date":"2026-11-21T22:00:00Z","end_date":"2026-11-22T03:59:59Z"}
               ]},
              {"championship_title_map":{"GB":"World Series 2026 - Exhibition 3"},
               "season_title_map":{"GB":"Manufacturers Cup"},
               "season_id":1801,"series_id":22,
               "rounds":[
                 {"round_id":3,"car_class":"CAR_CLASS_GR2",
                  "start_date":"2026-11-21T12:00:00Z","end_date":"2026-11-22T04:59:59Z"}
               ]}
            ]}
        """.trimIndent()
        val labels = """
            {"result":[
              {"championship_title_map":{"US":"World Series 2026 - Exhibition 3"},
               "season_title_map":{"US":"Nations Cup"},
               "season_id":1805,"series_id":22,
               "rounds":[
                 {"round_id":1,"car_class":"CAR_CLASS_INVALID",
                  "start_date":"2026-11-29T01:00:00Z","end_date":"2026-11-29T05:59:59Z"}
               ]},
              {"championship_title_map":{"GB":"World Series GB","US":"World Series US"},
               "season_title_map":{"GB":"Manufacturers Cup","US":"Nations Cup"},
               "season_id":1806,"series_id":23,
               "rounds":[
                 {"round_id":2,
                  "start_date":"2026-12-05T00:00:00Z","end_date":"2026-12-05T04:59:59Z"}
               ]},
              {"championship_title_map":{"GB":"World Series - Manufacturers Cup"},
               "season_title_map":{"GB":"2023/24 Exhibition Series | Season 3"},
               "season_id":858,"series_id":10,
               "rounds":[
                 {"round_id":1,"car_class":"CAR_CLASS_GR3",
                  "start_date":"2023-10-01T00:00:00Z","end_date":"2023-10-01T04:59:59Z"}
               ]},
              {"championship_title_map":{"US":"TOYOTA GAZOO Racing GT Cup"},
               "season_title_map":{"US":"2024 Series"},
               "season_id":951,"series_id":12,
               "rounds":[
                 {"round_id":2,"car_class":"CAR_CLASS_GR4",
                  "start_date":"2024-01-01T00:00:00Z","end_date":"2024-01-01T04:59:59Z"}
               ]},
              {"season_id":952,"series_id":13,
               "rounds":[
                 {"round_id":1,
                  "start_date":"2024-02-01T00:00:00Z","end_date":"2024-02-01T04:59:59Z"},
                 {"round_id":2,"end_date":"2024-02-02T04:59:59Z"}
               ]}
            ]}
        """.trimIndent()
        val polyphonyActive = listOf(
            polyphonyCase("manufacturers cup merges leagues and maps car classes", manufacturers),
            polyphonyCase("title and season maps drive labels", labels),
            polyphonyCase("malformed polyphony body returns empty", "{not json"),
            polyphonyCase("polyphony root must be an object", "[]"),
        )
        val mainPolyphony = polyphonyActive.first().expected
        assertEquals(
            listOf("Gr.1", "Gr.2", "Gr.3", "Gr.4", "Gr.B", "Gr.X", "Gr.N", null),
            mainPolyphony.map { it.carClass },
        )
        assertEquals("Manufacturers Cup 2026 - Exhibition 3 · R3", mainPolyphony[2].label)
        assertEquals(epoch("2026-11-21T12:00:00Z"), mainPolyphony[2].startMs)
        assertEquals(epoch("2026-11-22T04:59:59Z"), mainPolyphony[2].endMs)
        val labelEvents = polyphonyActive[1].expected
        assertEquals(
            listOf(
                "Nations Cup 2026 - Exhibition 3 · R1",
                "Manufacturers Cup GB · R2",
                "Manufacturers Cup · 2023/24 Exhibition Series | Season 3 · R1",
                "TOYOTA GAZOO Racing GT Cup · R2",
                "World Series · R1",
            ),
            labelEvents.map { it.label },
        )
        assertEquals("Nations Cup", labelEvents[0].series)
        assertEquals("Manufacturers Cup", labelEvents[1].series)
        assertNull(labelEvents[0].carClass)

        val regionCountries = listOf(
            "GB", "IE", "BE", "LU", "NL", "FR", "DE", "AT", "CH", "IT", "PT", "DK", "FI", "NO", "SE",
            "ES", "RU", "AE", "ZA", "PL", "GR", "SA", "CZ", "TR", "IN", "HR", "SI", "KW", "IL", "UA",
            "BG", "HU", "QA", "RO", "BH", "LB", "OM", "MT", "CY", "SK", "IS",
            "JP", "HK", "TW", "SG", "MY", "KR", "ID", "TH", "CN",
            "AU", "NZ",
            "US", "CA", "MX",
            "BR", "CL", "AR", "PE", "CO", "PA", "CR", "EC", "GT", "SV", "PY", "HN", "UY", "BO", "NI",
            "ZZ", "", "jp", "us", "br", "gb",
        )
        val regions = regionCountries.map { RegionCase(it, PolyphonyRegion.folder(it)) }
        assertEquals(2, regions.first { it.country == "GB" }.expected)
        assertEquals(4, regions.first { it.country == "JP" }.expected)
        assertEquals(5, regions.first { it.country == "AU" }.expected)
        assertEquals(6, regions.first { it.country == "US" }.expected)
        assertEquals(7, regions.first { it.country == "BR" }.expected)
        assertEquals(2, regions.first { it.country == "ZZ" }.expected)
        assertEquals(4, regions.first { it.country == "jp" }.expected)

        return Fixture(
            dailies = dailies,
            timeTrials = timeTrials,
            polyphonyActive = polyphonyActive,
            regions = regions,
        )
    }

    @Test
    fun `event feed fixtures match shared corpus`() {
        val canonical = json.encodeToString(Fixture.serializer(), fixture()) + "\n"
        val target = System.getenv("LAPCRAFT_WRITE_CONFORMANCE")
        if (target != null) {
            val file = Path.of(target, "events/feeds.json")
            Files.createDirectories(file.parent)
            Files.write(file, canonical.toByteArray())
            return
        }
        val resource = "/events/feeds.json"
        val existing = javaClass.getResourceAsStream(resource)?.use { it.readBytes().decodeToString() }
        assertTrue("missing conformance resource $resource", existing != null)
        assertEquals(
            "events/feeds.json differs from generated fixture",
            Json.parseToJsonElement(canonical),
            Json.parseToJsonElement(existing!!),
        )
    }
}
