package io.github.jlai403.lapcraft.core.clip

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.json.putJsonObject
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import java.nio.file.Files
import java.nio.file.Path
import kotlin.math.roundToLong

class ReplayConformanceWriteTest {
    private val json = Json { prettyPrint = true; encodeDefaults = true }

    @Test
    fun `replay fixtures match shared corpus`() {
        val clip = clipRules()
        verifyFixture("replay/clip-rules.json", encode(clip))
        val sync = hudSync()
        verifyFixture("replay/hud-sync.json", encode(sync))
    }

    private fun clipRules(): JsonElement = buildJsonObject {
        put("lap_clock", buildJsonArray {
            val specs = listOf(
                Triple(2000, 90_000, 90_000),
                Triple(1568, 123_333, 123_456),
                Triple(0, 90_000, 90_090),
            )
            for ((lead, lap, span) in specs) {
                val clock = LapClock.forTrimmedLap(lead, lap, span)
                add(buildJsonObject {
                    put("lead_in_ms", lead)
                    put("lap_time_ms", lap)
                    put("span_ms", span)
                    put("trim_in_ms", clock.trimInMs)
                    put("trim_out_ms", clock.trimOutMs)
                    put("end_clip_ms", clock.endClipMs)
                    putJsonArray("telemetry") {
                        for (clipMs in listOf(-5000L, 0L, lead.toLong(), lead + 1L, lead + span / 2L, lead + span.toLong(), lead + span + 5000L)) {
                            add(buildJsonObject {
                                put("clip_ms", clipMs)
                                put("value", clock.telemetryMs(clipMs))
                            })
                        }
                    }
                    putJsonArray("lap") {
                        for (clipMs in listOf(-5000L, 0L, lead.toLong(), lead + span / 2L, lead + span.toLong(), lead + span + 5000L)) {
                            add(buildJsonObject {
                                put("clip_ms", clipMs)
                                put("value", clock.lapMs(clipMs))
                            })
                        }
                    }
                    putJsonArray("clip") {
                        for (lapMs in listOf(-1, 0, 30_000, lap / 2, lap, lap + 1)) {
                            add(buildJsonObject {
                                put("lap_ms", lapMs)
                                put("value", clock.clipAtLapMs(lapMs))
                            })
                        }
                    }
                })
            }
        })
        put("trim_plan", buildJsonArray {
            val frames = FrameTimeline.of(longArrayOf(0, 16_683, 33_366, 50_049, 66_732, 83_415, 100_098))
            val cases: List<Triple<LapClock, Long, FrameTimeline?>> = listOf(
                Triple(LapClock.forLapStart(801, 95_842, 95_931), 120_000L, null),
                Triple(LapClock.forLapStart(801, 95_842, 95_931), 120_000L, frames),
            )
            for ((clock, duration, timeline) in cases) {
                val range = TrimPlan.forSync(clock, duration, timeline)
                add(buildJsonObject {
                    put("lead_in_ms", clock.startFrameMs)
                    put("lap_time_ms", clock.lapTimeMs)
                    put("span_ms", clock.spanMs)
                    put("source_duration_ms", duration)
                    putNullable("measured_end_ms", null)
                    if (timeline == null) {
                        put("frame_pts_us", JsonNull)
                    } else {
                        put("frame_pts_us", buildJsonArray {
                            for (index in 0 until timeline.size) add(kotlinx.serialization.json.JsonPrimitive(timeline.frameStartUs(index)))
                        })
                    }
                    putNullable("start_ms", range?.startMs)
                    putNullable("end_ms", range?.endMs)
                })
            }
            val withEnd = TrimPlan.forSync(
                LapClock.forLapStart(1200, 90_000, 90_030),
                120_000,
                frames,
                measuredEndMs = 91_500,
            )
            add(buildJsonObject {
                put("lead_in_ms", 1200)
                put("lap_time_ms", 90_000)
                put("span_ms", 90_030)
                put("source_duration_ms", 120_000)
                put("measured_end_ms", 91_500)
                put("frame_pts_us", buildJsonArray {
                    for (index in 0 until frames!!.size) add(kotlinx.serialization.json.JsonPrimitive(frames.frameStartUs(index)))
                })
                putNullable("start_ms", withEnd?.startMs)
                putNullable("end_ms", withEnd?.endMs)
            })
            for (clock in listOf(
                LapClock.forLapStart(-1, 90_000),
                LapClock.forLapStart(20_000, 90_000),
                LapClock.forLapStart(0, 90_000, 100_000),
            )) {
                val range = TrimPlan.forSync(clock, 95_000)
                add(buildJsonObject {
                    put("lead_in_ms", clock.startFrameMs)
                    put("lap_time_ms", clock.lapTimeMs)
                    put("span_ms", clock.spanMs)
                    put("source_duration_ms", 95_000)
                    putNullable("measured_end_ms", null)
                    put("frame_pts_us", JsonNull)
                    putNullable("start_ms", range?.startMs)
                    putNullable("end_ms", range?.endMs)
                })
            }
        })
        put("trim_tail", buildJsonArray {
            add(buildJsonObject {
                put("end_us", 1_000_000)
                put("steps", buildJsonArray {
                    val tail = TrimTail(1_000_000)
                    val steps = listOf(
                        true to 0L,
                        true to 500_000L,
                        true to 1_000_000L,
                        false to 2_500_000L,
                        true to 1_500_000L,
                        true to 2_000_000L,
                        true to 2_000_001L,
                    )
                    for ((video, timeUs) in steps) {
                        add(buildJsonObject {
                            put("video", video)
                            put("time_us", timeUs)
                            put("stop", tail.onSample(video, timeUs))
                        })
                    }
                })
            })
        })
        put("frame_timeline", buildJsonArray {
            val pts = longArrayOf(0, 33_333, 66_667, 100_000, 150_000)
            val timeline = FrameTimeline.of(pts)
            add(buildJsonObject {
                put("pts_us", buildJsonArray { for (value in pts) add(kotlinx.serialization.json.JsonPrimitive(value)) })
                put("queries", buildJsonArray {
                    for (us in listOf(0L, 1L, 33_333L, 50_000L, 120_000L, 999_999L)) {
                        add(buildJsonObject {
                            put("us", us)
                            put("index_at", timeline!!.indexAt(us))
                            put("frame_at", timeline.frameAt(us))
                            put("target_minus_1", nullableJson(timeline.targetUs(us, -1)))
                            put("target_0", nullableJson(timeline.targetUs(us, 0)))
                            put("target_1", nullableJson(timeline.targetUs(us, 1)))
                            put("target_2", nullableJson(timeline.targetUs(us, 2)))
                        })
                    }
                })
                put("mid_us", buildJsonArray {
                    for (index in -1..timeline!!.size) add(kotlinx.serialization.json.JsonPrimitive(timeline.midUs(index)))
                })
            })
        })
        put("trim_ticks", buildJsonArray {
            val cases = listOf(
                Triple(0L, 0f, 8f),
                Triple(60_000L, 200f, 8f),
                Triple(123_456L, 800f, 8f),
                Triple(3_600_000L, 800f, 8f),
                Triple(95_931L, 120f, 8f),
            )
            for ((duration, width, spacing) in cases) {
                add(buildJsonObject {
                    put("duration_ms", duration)
                    put("width_px", width.toDouble())
                    put("min_spacing_px", spacing.toDouble())
                    put("interval_ms", TrimTicks.intervalMs(duration, width, spacing))
                    putJsonArray("x_at") {
                        for (ms in listOf(0L, 1_000L, 30_000L, duration, duration + 5000L)) {
                            add(buildJsonObject {
                                put("ms", ms)
                                put("x", TrimTicks.xAt(ms, duration, width).toDouble())
                            })
                        }
                    }
                    putJsonArray("time_at") {
                        for (x in listOf(0f, 10f, width / 2f, width, width + 100f)) {
                            add(buildJsonObject {
                                put("x", x.toDouble())
                                put("time_ms", TrimTicks.timeAt(x, duration, width))
                            })
                        }
                    }
                    putJsonArray("snap_ms") {
                        for (ms in listOf(0L, 16_000L, 33_366L, 50_000L, 66_800L)) {
                            add(buildJsonObject {
                                put("ms", ms)
                                put("value", TrimTicks.snapMs(ms, FrameTimeline.of(longArrayOf(0, 16_683, 33_366, 50_049, 66_732, 83_415, 100_098))))
                            })
                        }
                    }
                    putJsonArray("clamp_start") {
                        for ((ms, span) in listOf(0L to 95_931L, -100L to 95_931L, 5000L to 95_931L, 99_999L to 95_931L, 50L to duration)) {
                            add(buildJsonObject {
                                put("ms", ms)
                                put("span_ms", span)
                                put("value", TrimTicks.clampStartMs(ms, span, duration))
                            })
                        }
                    }
                })
            }
        })
        put("sync_validator", buildJsonArray {
            val cases = listOf(
                Case(LapClock.forLapStart(801, 95_842, 95_931), 120_000, 100f, 2f),
                Case(LapClock.forLapStart(-50, 95_842, 95_931), 120_000, 100f, 2f),
                Case(LapClock.forLapStart(40_000, 95_842, 95_931), 120_000, 100f, 2f),
                Case(LapClock.forLapStart(801, 95_842, 95_931), 120_000, 92f, 2f),
                Case(LapClock.forLapStart(801, 95_842, 95_931), 120_000, 99f, 2f),
                Case(LapClock.forLapStart(801, 95_842, 95_931), 120_000, 0f, 2f),
            )
            for (case in cases) {
                val check = SyncValidator.check(case.clock, case.duration, case.endTrackPercent, case.tolerance)
                add(buildJsonObject {
                    put("lead_in_ms", case.clock.startFrameMs)
                    put("lap_time_ms", case.clock.lapTimeMs)
                    put("span_ms", case.clock.spanMs)
                    put("source_duration_ms", case.duration)
                    put("end_track_percent", case.endTrackPercent.toDouble())
                    put("tolerance_percent", case.tolerance.toDouble())
                    when (check) {
                        SyncCheck.Ok -> {
                            put("kind", "ok")
                            put("missing_ms", JsonNull)
                            put("track_percent", JsonNull)
                        }
                        is SyncCheck.StartAfterLine -> {
                            put("kind", "start_after_line")
                            put("missing_ms", check.missingMs)
                            put("track_percent", JsonNull)
                        }
                        is SyncCheck.EndBeforeLine -> {
                            put("kind", "end_before_line")
                            put("missing_ms", check.missingMs)
                            put("track_percent", JsonNull)
                        }
                        is SyncCheck.ClipTooShort -> {
                            put("kind", "clip_too_short")
                            put("missing_ms", check.missingMs)
                            put("track_percent", JsonNull)
                        }
                        is SyncCheck.EndNotAtLine -> {
                            put("kind", "end_not_at_line")
                            put("missing_ms", JsonNull)
                            put("track_percent", check.trackPercent.toDouble())
                        }
                    }
                })
            }
        })
    }

    private data class Case(val clock: LapClock, val duration: Long, val endTrackPercent: Float, val tolerance: Float)

    private fun hudSync(): JsonElement = buildJsonObject {
        put("implied_start", buildJsonArray {
            add(buildJsonObject {
                put("clip_ms", 30_000)
                put("timer_ms", 10_000)
                put("lap_time_ms", 90_000)
                put("span_ms", 91_000)
                put("expected", HudSync.impliedStartMs(HudRead(30_000, 10_000), 90_000, 91_000))
            })
            add(buildJsonObject {
                put("clip_ms", 50_000)
                put("timer_ms", 0)
                put("lap_time_ms", 95_842)
                put("span_ms", 95_931)
                put("expected", HudSync.impliedStartMs(HudRead(50_000, 0), 95_842, 95_931))
            })
        })
        put("keyframe_probes", buildJsonArray {
            val keyframes = (0..60).map { it * 2_000L }
            val cases = listOf(
                listOf(10_100L, 33_400L, 52_900L, 88_800L) to (10_000L to 110_000L),
                listOf(50_200L, 30_100L, 10_100L, 10_200L) to (10_000L to 110_000L),
                listOf(10_000L, 20_000L, 30_000L) to (10_000L to 110_000L),
            )
            for ((positions, window) in cases) {
                val probes = HudSync.keyframeProbes(positions, keyframes, window.first, window.second)
                add(buildJsonObject {
                    put("positions", buildJsonArray { for (value in positions) add(kotlinx.serialization.json.JsonPrimitive(value)) })
                    put("keyframes", buildJsonArray { for (value in keyframes) add(kotlinx.serialization.json.JsonPrimitive(value)) })
                    put("lap_start_ms", window.first)
                    put("lap_end_ms", window.second)
                    put("min_probes", 3)
                    put("expected", buildJsonArray { for (value in probes) add(kotlinx.serialization.json.JsonPrimitive(value)) })
                })
            }
            add(buildJsonObject {
                put("positions", buildJsonArray { for (value in listOf(10_000L, 20_000L, 30_000L)) add(kotlinx.serialization.json.JsonPrimitive(value)) })
                put("keyframes", buildJsonArray { for (value in listOf(0L, 2_000L, 4_000L, 120_000L)) add(kotlinx.serialization.json.JsonPrimitive(value)) })
                put("lap_start_ms", 10_000)
                put("lap_end_ms", 110_000)
                put("min_probes", 3)
                put("expected", buildJsonArray { })
            })
        })
        put("fit", buildJsonArray {
            val lap = 95_842
            val span = 95_931
            val frameMs = 1000.0 / 60.0
            fun truth(clipMs: Long, startMs: Long): Int =
                ((clipMs - startMs).toDouble() * lap / span).roundToLong().toInt().coerceIn(0, lap)
            val startMs = 801L
            val clean = listOf(0.25, 0.375, 0.5, 0.625, 0.75).map { p ->
                val clipMs = startMs + (span * p).roundToLong()
                HudRead(clipMs, truth(clipMs, startMs))
            }
            val noisyLapTime = 96_131
            val noisySpan = 96_215
            val noisy = listOf(0.25, 0.375, 0.5, 0.625, 0.75).mapIndexed { i, p ->
                val clipMs = startMs + (noisySpan * p).roundToLong()
                val truth = ((clipMs - startMs).toDouble() * noisyLapTime / noisySpan).roundToLong().toInt()
                val noise = if (i % 2 == 0) 16 else -16
                HudRead(clipMs, (truth + noise).coerceIn(0, noisyLapTime))
            }
            val cases = listOf(
                Triple(clean, lap, span),
                Triple(noisy, noisyLapTime, noisySpan),
                Triple(listOf(HudRead(1000, 500), HudRead(2000, 1500)), lap, span),
                Triple(listOf(HudRead(10_000, 5_000), HudRead(20_000, 10_000), HudRead(30_000, 15_000)), 90_000, 90_000),
            )
            for ((reads, lapTime, spanMs) in cases) {
                val fit = HudSync.fit(reads, lapTime, spanMs, frameMs)
                add(buildJsonObject {
                    put("reads", readsJson(reads))
                    put("lap_time_ms", lapTime)
                    put("span_ms", spanMs)
                    put("frame_ms", frameMs)
                    if (fit == null) {
                        put("expected", JsonNull)
                    } else {
                        putJsonObject("expected") {
                            put("start_ms", fit.startMs)
                            put("slope", fit.slope)
                            put("rms_residual_ms", fit.rmsResidualMs)
                        }
                    }
                })
            }
        })
        put("vote", buildJsonArray {
            fun emit(reads: List<HudRead>, lapTime: Int, span: Int, startMax: Double?, minMargin: Float? = null, dropStalled: Boolean = true) {
                val vote = HudSync.vote(
                    reads, lapTime, span,
                    toleranceMs = 40.0,
                    stepMs = 5.0,
                    startMinMs = -1_000.0,
                    startMaxMs = startMax,
                    minMargin = minMargin,
                    dropStalled = dropStalled,
                )
                add(buildJsonObject {
                    put("reads", readsJson(reads))
                    put("lap_time_ms", lapTime)
                    put("span_ms", span)
                    put("tolerance_ms", 40.0)
                    put("step_ms", 5.0)
                    put("start_min_ms", -1_000.0)
                    putNullable("start_max_ms", startMax)
                    putNullable("min_margin", minMargin?.toDouble())
                    put("drop_stalled", dropStalled)
                    if (vote == null) {
                        put("expected", JsonNull)
                    } else {
                        putJsonObject("expected") {
                            put("start_ms", vote.startMs)
                            put("inliers", vote.inliers)
                            put("total", vote.total)
                            put("rms_ms", vote.rmsMs)
                            put("slope", vote.slope)
                        }
                    }
                })
            }
            val lap = 95_842
            val span = 95_931
            fun truth(clipMs: Long, startMs: Long): Int =
                ((clipMs - startMs).toDouble() * lap / span).roundToLong().toInt().coerceIn(0, lap)
            val startMs = 801L
            val corrupt = mapOf(0 to 401, 5 to 95)
            val outlierReads = listOf(0.23, 0.40, 0.47, 0.70, 0.72, 0.77).mapIndexed { i, p ->
                val clipMs = startMs + (span * p).roundToLong()
                HudRead(clipMs, truth(clipMs, startMs) + (corrupt[i] ?: if (i % 2 == 0) 8 else -8))
            }
            emit(outlierReads, lap, span, null)
            val good = listOf(0.3, 0.5, 0.7, 0.9).map { p ->
                val clipMs = startMs + (span * p).roundToLong()
                HudRead(clipMs, truth(clipMs, startMs))
            }
            val bad = (listOf(0.3, 0.5, 0.7, 0.9) + listOf(0.4, 0.6)).map { p ->
                val clipMs = startMs + (span * p).roundToLong()
                HudRead(clipMs, truth(clipMs, startMs) - 2_000)
            }
            emit(good + bad, lap, span, null)
            emit(good + bad, lap, span, 1_200.0)
            val keyStart = 2_930L
            val keyframes = (1..31).map { it * 2_000L }
            val positions = HudSync.keyframeProbes((0 until 20).map { p -> keyStart + span * p / 20 }, keyframes, 0L, 120_000L)
            val keyReads = positions.map { clip -> HudRead(clip, truth(clip, keyStart)) }
            emit(keyReads, lap, span, 3_000.0)
            emit(listOf(HudRead(1000, 500), HudRead(2000, 1500)), lap, span, null)
        })
    }

    private fun readsJson(reads: List<HudRead>): JsonElement = buildJsonArray {
        for (read in reads) {
            add(buildJsonObject {
                put("clip_ms", read.clipMs)
                put("timer_ms", read.timerMs)
                put("margin", read.margin.toDouble())
                put("score", read.score.toDouble())
            })
        }
    }

    private fun JsonObjectBuilder.putNullable(key: String, value: Number?) {
        if (value == null) put(key, JsonNull) else put(key, value)
    }

    private fun nullableJson(value: Long?): JsonElement =
        if (value == null) JsonNull else JsonPrimitive(value)

    private fun encode(element: JsonElement): String = json.encodeToString(JsonElement.serializer(), element) + "\n"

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
        assertTrue(
            Json.parseToJsonElement(canonical) == Json.parseToJsonElement(existing!!),
            "$relative differs from generated fixture",
        )
    }
}
