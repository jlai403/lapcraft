package io.github.jlai403.lapcraft.core.clip

import io.github.jlai403.lapcraft.core.model.Sample
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import java.nio.file.Files
import java.nio.file.Path
import kotlin.math.hypot
import kotlin.math.roundToInt

class CompareConformanceWriteTest {
    private val json = Json { prettyPrint = true; encodeDefaults = true }

    private fun sample(x: Double, z: Double, timeMs: Long) = Sample(
        timeNanos = timeMs * 1_000_000L,
        speedMps = 0f,
        throttle = 0,
        brake = 0,
        gear = 1,
        rpm = 0f,
        positionX = x.toFloat(),
        positionY = 0f,
        positionZ = z.toFloat(),
        lapCount = 1,
        bestLapTimeMs = 0,
        lastLapTimeMs = 0,
        flags = 0,
        carCode = 0,
        fuel = 0f,
        tyreTempFL = 0f,
        tyreTempFR = 0f,
        tyreTempRL = 0f,
        tyreTempRR = 0f,
        packetId = 0,
    )

    private fun lapAlong(points: List<Pair<Double, Double>>, stepM: Double): List<Sample> {
        val lengths = (1 until points.size).map { index ->
            hypot(
                points[index].first - points[index - 1].first,
                points[index].second - points[index - 1].second,
            )
        }
        val total = lengths.sum()
        val out = ArrayList<Sample>()
        out += sample(points[0].first, points[0].second, 0)
        var next = stepM
        while (next <= total) {
            var segment = 0
            var base = 0.0
            while (base + lengths[segment] < next) {
                base += lengths[segment]
                segment++
            }
            val t = (next - base) / lengths[segment]
            val start = points[segment]
            val end = points[segment + 1]
            out += sample(
                start.first + (end.first - start.first) * t,
                start.second + (end.second - start.second) * t,
                next.roundToInt().toLong(),
            )
            next += stepM
        }
        return out
    }

    private fun line(fromX: Double, toX: Double, z: Double) =
        lapAlong(listOf(fromX to z, toX to z), 2.0)

    @Test
    fun `compare fixtures match shared corpus`() {
        verifyFixture("compare/alignment.json", encode(buildJsonObject {
            put("cases", buildJsonArray {
                add(case(
                    "parallel_line",
                    line(0.0, 200.0, 0.0),
                    line(0.0, 200.0, 4.0),
                    listOf(0f, 25f, 50f, 75f, 100f),
                    2_000,
                ))
                val detour = lapAlong(
                    listOf(0.0 to 0.0, 80.0 to 0.0, 120.0 to 40.0, 160.0 to 0.0, 200.0 to 0.0),
                    2.0,
                )
                add(case(
                    "detour",
                    line(0.0, 200.0, 0.0),
                    detour,
                    listOf(0f, 20f, 50f, 100f),
                    1_166,
                ))
                add(case(
                    "broken_primary",
                    listOf(sample(0.0, 0.0, 0), sample(200.0, 0.0, 200), sample(5_000.0, 0.0, 216)),
                    line(0.0, 200.0, 0.0),
                    listOf(50f),
                    1_000,
                ))
                add(case(
                    "stationary_primary",
                    listOf(sample(10.0, 10.0, 0), sample(10.0, 10.0, 16)),
                    line(0.0, 200.0, 0.0),
                    listOf(50f),
                    1_000,
                ))
            })
        }))
    }

    private fun case(
        name: String,
        primary: List<Sample>,
        reference: List<Sample>,
        queryPercents: List<Float>,
        queryLapTimeMs: Int,
    ): JsonElement {
        val alignment = TrackProgress.align(primary, reference, 0)
        return buildJsonObject {
            put("name", name)
            put("primary", encodeSamples(primary))
            put("reference", encodeSamples(reference))
            put("has_alignment", alignment != null)
            if (alignment != null) {
                put("axis", buildJsonArray {
                    for (index in reference.indices) add(JsonPrimitive(alignment.axisPercentOfSample(index)))
                })
                put("queries", buildJsonArray {
                    for (percent in queryPercents) {
                        add(buildJsonObject {
                            put("percent", percent)
                            put("lap_time_ms", queryLapTimeMs)
                            put("time_ms", alignment.referenceTimeAt(percent, queryLapTimeMs))
                        })
                    }
                })
            }
        }
    }

    private fun encodeSamples(samples: List<Sample>): JsonElement = buildJsonArray {
        for (sample in samples) {
            add(buildJsonObject {
                put("time_ms", sample.timeNanos / 1_000_000L)
                put("x", sample.positionX)
                put("z", sample.positionZ)
            })
        }
    }

    private fun encode(element: JsonElement): String =
        json.encodeToString(JsonElement.serializer(), element) + "\n"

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
