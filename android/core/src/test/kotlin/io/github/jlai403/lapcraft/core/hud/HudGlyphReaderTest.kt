package io.github.jlai403.lapcraft.core.hud

import kotlinx.serialization.Serializable
import kotlinx.serialization.decodeFromString
import kotlinx.serialization.json.Json
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNotNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import java.awt.image.BufferedImage
import javax.imageio.ImageIO
import kotlin.math.abs

class HudGlyphReaderTest {
    @Serializable
    private data class FrameFixture(
        val file: String,
        val clipMs: Long,
        val timerMs: Int,
        val lapTimeMs: Int,
        val spanMs: Int,
        val leadInMs: Int,
    )

    @Serializable
    private data class ConformanceFrame(
        val file: String,
        val found: Boolean,
        val bandW: Int,
        val bandH: Int,
        val ink: Int,
        val box: List<Int>? = null,
        val cellCount: Int? = null,
        val cells: List<List<Int>> = emptyList(),
        val refH: Int? = null,
        val blocks: List<List<Float>> = emptyList(),
        val place: List<List<Int>> = emptyList(),
        val aspects: List<Float> = emptyList(),
    )

    private fun atlas(): HudGlyphs {
        val bytes = HudGlyphReader::class.java.getResourceAsStream("/hud/atlas.bin")
            ?: error("missing /hud/atlas.bin")
        return HudGlyphs.fromBinary(bytes.readBytes())
    }

    private fun gray(image: BufferedImage): IntArray {
        val w = image.width
        val h = image.height
        val out = IntArray(w * h)
        val row = IntArray(w)
        for (y in 0 until h) {
            image.getRGB(0, y, w, 1, row, 0, w)
            for (x in 0 until w) {
                val p = row[x]
                val r = (p shr 16) and 0xFF
                val g = (p shr 8) and 0xFF
                val b = p and 0xFF
                out[y * w + x] = (r * 299 + g * 587 + b * 114) / 1000
            }
        }
        return out
    }

    @Test
    fun `runtime atlas matches the shared conformance atlas`() {
        val runtime = HudGlyphReader::class.java.getResourceAsStream("/hud/atlas.bin")
            ?: error("missing runtime /hud/atlas.bin")
        val runtimeBytes = runtime.use { it.readBytes() }
        val shared = HudGlyphReader::class.java.getResourceAsStream("/hud/atlas-v2.bin")
            ?: error("missing shared /hud/atlas-v2.bin")
        val sharedBytes = shared.use { it.readBytes() }
        assertTrue(
            runtimeBytes.contentEquals(sharedBytes),
            "runtime atlas differs from conformance/hud/atlas-v2.bin",
        )
    }

    @Test
    fun `atlas loads the ported templates`() {
        val glyphs = atlas()
        assertEquals(HudGlyphReader.CELL_W, glyphs.cellWidth)
        assertEquals(HudGlyphReader.CELL_H, glyphs.cellHeight)
        assertTrue(glyphs.classCount >= 12, "expected 10 digits plus punctuation")
        for (c in "0123456789:.") assertTrue(glyphs.indexOf(c) >= 0, "missing glyph $c")
    }

    @Test
    fun `formatTimer pads fields`() {
        assertEquals("0:00.000", HudGlyphReader.formatTimer(0))
        assertEquals("1:35.842", HudGlyphReader.formatTimer(95_842))
        assertEquals("0:12.345", HudGlyphReader.formatTimer(12_345))
        assertEquals("10:59.999", HudGlyphReader.formatTimer(659_999))
    }

    @Test
    fun `hole count separates 0 8 and open digits`() {
        val w = HudGlyphReader.CELL_W
        val h = HudGlyphReader.CELL_H
        fun ring(holes: Int): FloatArray {
            val img = FloatArray(w * h)
            for (y in 8 until 40) for (x in 8 until 32) {
                val edge = x == 8 || x == 31 || y == 8 || y == 39
                if (edge) img[y * w + x] = 1f
            }
            if (holes >= 1) {
            }
            if (holes >= 2) {
                for (y in 9..38) for (x in 20 until 21) img[y * w + x] = 1f
            }
            return img
        }
        assertEquals(1, HudGlyphReader.holeCount(ring(1)))
        assertEquals(2, HudGlyphReader.holeCount(ring(2)))
        assertEquals(0, HudGlyphReader.holeCount(FloatArray(w * h)))
    }

    @Test
    fun `matches the harness preprocessing`() {
        val text = HudGlyphReader::class.java.getResourceAsStream("/hud/conformance.json")
            ?: error("missing /hud/conformance.json; run hud-glyphs.sh --export-conformance")
        val frames = Json { ignoreUnknownKeys = true }
            .decodeFromString<List<ConformanceFrame>>(text.bufferedReader().readText())
        assertTrue(frames.isNotEmpty())

        var worstBox = 0
        var worstInk = 0f
        var worstBlock = 0f
        var worstMean = 0f
        var worstAspect = 0f
        for (c in frames) {
            val image = ImageIO.read(
                HudGlyphReader::class.java.getResourceAsStream("/hud/${c.file}")
                    ?: error("missing ${c.file}"),
            )
            val prep = HudGlyphReader.prepare(gray(image), image.width, image.height)
            assertNotNull(prep, "could not prepare ${c.file}")
            assertEquals(c.bandW, prep!!.bandWidth, "${c.file} band width")
            assertEquals(c.bandH, prep.bandHeight, "${c.file} band height")

            val inkDelta = abs(prep.bandInk - c.ink)
            worstInk = maxOf(worstInk, inkDelta.toFloat() / maxOf(1, c.ink))
            assertTrue(
                inkDelta <= maxOf(40, c.ink * 4 / 100),
                "${c.file} ink ${prep.bandInk} vs ${c.ink}",
            )

            val ref = c.box ?: error("${c.file} has no box")
            val box = prep.box
            val boxDelta = maxOf(
                abs(box.x0 - ref[0]), abs(box.y0 - ref[1]),
                abs(box.x1 - ref[2]), abs(box.y1 - ref[3]),
            )
            worstBox = maxOf(worstBox, boxDelta)
            assertTrue(boxDelta <= 2, "${c.file} box $box vs $ref")
            assertEquals(c.cellCount, prep.cellCount, "${c.file} cell count")

            assertEquals(c.cells.size, prep.cells.size, "${c.file} timer cells")
            for (j in c.cells.indices) {
                val e = c.cells[j]
                val got = prep.cells[j]
                val d = maxOf(
                    abs(got.x0 - e[0]), abs(got.y0 - e[1]),
                    abs(got.x1 - e[2]), abs(got.y1 - e[3]),
                )
                worstBox = maxOf(worstBox, d)
                assertTrue(d <= 2, "${c.file} cell $j $got vs $e")

                val ad = abs(prep.cellAspects[j] - c.aspects[j])
                worstAspect = maxOf(worstAspect, ad)
                assertTrue(ad <= 0.15f, "${c.file} cell $j aspect ${prep.cellAspects[j]} vs ${c.aspects[j]}")

                val pl = prep.placements[j]
                val rp = c.place[j]

                if (j != 0 && j != 2 && j != 3) continue

                val pv = intArrayOf(pl.minX, pl.minY, pl.maxX, pl.maxY, pl.nw, pl.nh, pl.ox, pl.oy)
                for (i in pv.indices) {
                    assertTrue(
                        abs(pv[i] - rp[i]) <= 2,
                        "${c.file} cell $j placement ${pv.contentToString()} vs $rp",
                    )
                }

                val blocks = HudGlyphReader.cellBlocks(prep.cellImgs[j], blocks = 8)
                assertEquals(64, blocks.size)
                assertEquals(64, c.blocks[j].size, "${c.file} cell $j block count")
                var sum = 0f
                for (i in blocks.indices) {
                    val bd = abs(blocks[i] - c.blocks[j][i])
                    sum += bd
                    worstBlock = maxOf(worstBlock, bd)
                    assertTrue(
                        bd <= 0.18f,
                        "${c.file} cell $j block $i ${blocks[i]} vs ${c.blocks[j][i]}",
                    )
                }
                worstMean = maxOf(worstMean, sum / blocks.size)
                assertTrue(
                    sum / blocks.size <= 0.05f,
                    "${c.file} cell $j mean block delta ${sum / blocks.size}",
                )
            }
        }
        println(
            "conformance worst: box=${worstBox}px ink=${"%.3f".format(worstInk)} " +
                "block=${"%.3f".format(worstBlock)} mean=${"%.4f".format(worstMean)} " +
                "aspect=${"%.3f".format(worstAspect)}",
        )
    }

    @Test
    fun `calibrates slots and reads with them`() {
        val glyphs = atlas()
        val text = HudGlyphReader::class.java.getResourceAsStream("/hud/frames.json")
            ?: error("missing /hud/frames.json")
        val fixtures = Json.decodeFromString<List<FrameFixture>>(text.bufferedReader().readText())
        assertTrue(fixtures.isNotEmpty())
        val f = fixtures.first()
        val image = ImageIO.read(
            HudGlyphReader::class.java.getResourceAsStream("/hud/${f.file}")
                ?: error("missing ${f.file}"),
        )
        val gray = gray(image)
        val cal = HudGlyphReader.calibrate(gray, image.width, image.height)
        assertNotNull(cal, "could not calibrate ${f.file}")
        assertEquals(HudGlyphReader.TIMER_CELLS, cal!!.slots.size)

        val prep = HudGlyphReader.prepare(gray, image.width, image.height, cal.box, cal.slots)
        assertNotNull(prep, "could not prepare with slots")
        assertEquals(HudGlyphReader.TIMER_CELLS, prep!!.cellImgs.size)
        val read = HudGlyphReader.read(
            prep, glyphs, f.lapTimeMs, f.spanMs, f.clipMs, startMaxMs = 1_200L,
        )
        assertNotNull(read, "could not read with calibrated slots")
    }

    @Test
    fun `readNear recovers the exact timer`() {
        val glyphs = atlas()
        val text = HudGlyphReader::class.java.getResourceAsStream("/hud/frames.json")
            ?: error("missing /hud/frames.json")
        val fixtures = Json.decodeFromString<List<FrameFixture>>(text.bufferedReader().readText())
        assertTrue(fixtures.isNotEmpty())
        val f = fixtures.first()
        val image = ImageIO.read(
            HudGlyphReader::class.java.getResourceAsStream("/hud/${f.file}")
                ?: error("missing ${f.file}"),
        )
        val gray = gray(image)
        val prep = HudGlyphReader.prepare(gray, image.width, image.height)
        assertNotNull(prep, "could not prepare ${f.file}")
        val read = HudGlyphReader.readNear(prep!!, glyphs, f.timerMs, slackMs = 30)
        assertNotNull(read, "could not verify ${f.file}")
        assertTrue(
            abs(read!!.timerMs - f.timerMs) <= 40,
            "narrow read ${read.timerMs} vs ${f.timerMs}",
        )
    }

    @Test
    fun `reads clean 1080p frames and recovers the start`() {
        val glyphs = atlas()
        val text = HudGlyphReader::class.java.getResourceAsStream("/hud1080/frames.json")
            ?: error("missing /hud1080/frames.json")
        val fixtures = Json.decodeFromString<List<FrameFixture>>(text.bufferedReader().readText())
        assertTrue(fixtures.size >= 8)

        var cal: HudGlyphReader.Calibration? = null
        for (f in fixtures) {
            val image = ImageIO.read(
                HudGlyphReader::class.java.getResourceAsStream("/hud1080/${f.file}")
                    ?: error("missing ${f.file}"),
            )
            cal = HudGlyphReader.calibrate(gray(image), image.width, image.height)
            if (cal != null) break
        }
        assertNotNull(cal, "could not calibrate any 1080p frame")

        val reads = ArrayList<HudReadFixture>()
        for (f in fixtures) {
            val image = ImageIO.read(
                HudGlyphReader::class.java.getResourceAsStream("/hud1080/${f.file}")
                    ?: error("missing ${f.file}"),
            )
            val prep = HudGlyphReader.prepare(
                gray(image), image.width, image.height, cal!!.box, cal.slots,
            )
            assertNotNull(prep, "could not prepare ${f.file}")
            val read = HudGlyphReader.read(
                prep!!, glyphs, f.lapTimeMs, f.spanMs, f.clipMs, startMaxMs = 2_000L,
            )
            assertNotNull(read, "could not read ${f.file}")
            assertTrue(
                abs(read!!.timerMs - f.timerMs) <= 15,
                "${f.file}: ${read.timerMs} vs ${f.timerMs}",
            )
            reads.add(HudReadFixture(f.clipMs, read.timerMs, f.timerMs))
        }

        val vote = io.github.jlai403.lapcraft.core.clip.HudSync.vote(
            reads.map { io.github.jlai403.lapcraft.core.clip.HudRead(it.clipMs, it.timerMs) },
            fixtures.first().lapTimeMs,
            fixtures.first().spanMs,
            startMaxMs = 2_000.0,
        )
        assertNotNull(vote, "vote failed on 1080p")
        val err = abs(vote!!.startMs - fixtures.first().leadInMs)
        assertTrue(err <= 25, "start ${vote.startMs} vs ${fixtures.first().leadInMs} ($err ms)")
    }

    @Test
    fun `a calibrated box maps back inside the timer band`() {
        val image = ImageIO.read(
            HudGlyphReader::class.java.getResourceAsStream("/hud1080/frame1080_15232.jpg")
                ?: error("missing fixture"),
        )
        val calibration = HudGlyphReader.calibrate(gray(image), image.width, image.height)
        assertNotNull(calibration, "fixture did not calibrate")
        val rect = HudGlyphReader.frameRect(calibration!!.box, image.width, image.height)

        val bandX0 = (image.width * 0.36f).toInt()
        val bandX1 = (image.width * 0.64f).toInt()
        val bandY0 = (image.height * 0.16f).toInt()
        val bandY1 = (image.height * 0.32f).toInt()
        assertTrue(rect.x0 >= bandX0 && rect.x1 <= bandX1, "$rect outside x band")
        assertTrue(rect.y0 >= bandY0 && rect.y1 <= bandY1, "$rect outside y band")
        val width = rect.x1 - rect.x0 + 1
        val height = rect.y1 - rect.y0 + 1
        assertTrue(width in 100..400, "crop width $width")
        assertTrue(height in 12..80, "crop height $height")
    }

    @Test
    fun `reads real frames and recovers the lap start`() {
        val glyphs = atlas()
        val text = HudGlyphReader::class.java.getResourceAsStream("/hud/frames.json")
            ?: error("missing /hud/frames.json")
        val fixtures = Json.decodeFromString<List<FrameFixture>>(text.bufferedReader().readText())
        assertTrue(fixtures.isNotEmpty())

        val reads = ArrayList<HudReadFixture>()
        for (f in fixtures) {
            val image = ImageIO.read(
                HudGlyphReader::class.java.getResourceAsStream("/hud/${f.file}")
                    ?: error("missing ${f.file}"),
            )
            val gray = gray(image)
            val prep = HudGlyphReader.prepare(gray, image.width, image.height)
            assertNotNull(prep, "could not find the timer in ${f.file}")
            val read = HudGlyphReader.read(
                prep!!, glyphs, f.lapTimeMs, f.spanMs, f.clipMs, startMaxMs = 1_200L,
            )
            assertNotNull(read, "could not read ${f.file}")
            reads.add(HudReadFixture(f.clipMs, read!!.timerMs, f.timerMs))
        }

        val close = reads.count { abs(it.timerMs - it.truthMs) <= 50 }
        assertTrue(close >= 4, "only $close of ${reads.size} frames read within 3 frames")

        val vote = io.github.jlai403.lapcraft.core.clip.HudSync.vote(
            reads.map { io.github.jlai403.lapcraft.core.clip.HudRead(it.clipMs, it.timerMs) },
            fixtures.first().lapTimeMs,
            fixtures.first().spanMs,
        )
        assertNotNull(vote, "vote failed")
        val errMs = abs(vote!!.startMs - fixtures.first().leadInMs)
        assertTrue(errMs <= 40, "start ${vote.startMs} vs ${fixtures.first().leadInMs} ($errMs ms)")
    }

    private data class HudReadFixture(val clipMs: Long, val timerMs: Int, val truthMs: Int)
}
