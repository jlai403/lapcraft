package io.github.jlai403.lapcraft.core.hud

import kotlinx.serialization.Serializable
import kotlinx.serialization.decodeFromString
import kotlinx.serialization.json.Json
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNotNull
import org.junit.jupiter.api.Assertions.assertNull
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

    private fun fixtureText(path: String): String =
        HudGlyphReader::class.java.getResourceAsStream(path)
            ?.bufferedReader()
            ?.readText()
            ?: error("missing $path")

    @Test
    fun `runtime atlas matches the shared conformance atlas`() {
        val runtime = HudGlyphReader::class.java.getResourceAsStream("/hud/atlas.bin")
            ?: error("missing runtime /hud/atlas.bin")
        val shared = HudGlyphReader::class.java.getResourceAsStream("/hud/atlas-v2.bin")
            ?: error("missing shared /hud/atlas-v2.bin")
        assertTrue(runtime.use { it.readBytes() }.contentEquals(shared.use { it.readBytes() }))
    }

    @Test
    fun `atlas loads the ported templates`() {
        atlas().use { glyphs ->
            assertEquals(HudGlyphReader.CELL_W, glyphs.cellWidth)
            assertEquals(HudGlyphReader.CELL_H, glyphs.cellHeight)
            assertTrue(glyphs.classCount >= 12, "expected 10 digits plus punctuation")
            for (c in "0123456789:.") assertTrue(glyphs.indexOf(c) >= 0, "missing glyph $c")
        }
    }

    @Test
    fun `formatTimer pads fields`() {
        assertEquals("0:00.000", HudGlyphReader.formatTimer(0))
        assertEquals("1:35.842", HudGlyphReader.formatTimer(95_842))
        assertEquals("0:12.345", HudGlyphReader.formatTimer(12_345))
        assertEquals("10:59.999", HudGlyphReader.formatTimer(659_999))
    }

    @Test
    fun `calibrates slots and reads with them`() {
        atlas().use { glyphs ->
            val fixtures = Json.decodeFromString<List<FrameFixture>>(fixtureText("/hud/frames.json"))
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
            prep!!.use {
                val read = HudGlyphReader.read(
                    it, glyphs, f.lapTimeMs, f.spanMs, f.clipMs, startMaxMs = 1_200L,
                )
                assertNotNull(read, "could not read with calibrated slots")
            }
        }
    }

    @Test
    fun `readNear recovers the exact timer`() {
        atlas().use { glyphs ->
            val fixtures = Json.decodeFromString<List<FrameFixture>>(fixtureText("/hud/frames.json"))
            assertTrue(fixtures.isNotEmpty())
            val f = fixtures.first()
            val image = ImageIO.read(
                HudGlyphReader::class.java.getResourceAsStream("/hud/${f.file}")
                    ?: error("missing ${f.file}"),
            )
            val prep = HudGlyphReader.prepare(gray(image), image.width, image.height)
            assertNotNull(prep, "could not prepare ${f.file}")
            prep!!.use {
                val read = HudGlyphReader.readNear(it, glyphs, f.timerMs, slackMs = 30)
                assertNotNull(read, "could not verify ${f.file}")
                assertTrue(abs(read!!.timerMs - f.timerMs) <= 40, "narrow read ${read.timerMs} vs ${f.timerMs}")
            }
        }
    }

    @Test
    fun `blank timer frame is rejected`() {
        atlas().use { glyphs ->
            val fixtures = Json.decodeFromString<List<FrameFixture>>(fixtureText("/hud/frames.json"))
            val f = fixtures.first()
            val image = ImageIO.read(
                HudGlyphReader::class.java.getResourceAsStream("/hud/${f.file}")
                    ?: error("missing ${f.file}"),
            )
            val cal = HudGlyphReader.calibrate(gray(image), image.width, image.height)
            assertNotNull(cal, "could not calibrate ${f.file}")
            val blank = IntArray(image.width * image.height) { 120 }
            val prep = HudGlyphReader.prepare(blank, image.width, image.height, cal!!.box, cal.slots)
            assertNotNull(prep, "could not prepare blank frame")
            prep!!.use {
                assertNull(HudGlyphReader.read(it, glyphs, f.lapTimeMs, f.spanMs, f.clipMs, 1_200L))
                assertNull(HudGlyphReader.readNear(it, glyphs, f.timerMs, 30))
            }
        }
    }

    @Test
    fun `reads clean 1080p frames and recovers the start`() {
        atlas().use { glyphs ->
            val fixtures = Json.decodeFromString<List<FrameFixture>>(fixtureText("/hud1080/frames.json"))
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
                val prep = HudGlyphReader.prepare(gray(image), image.width, image.height, cal!!.box, cal.slots)
                assertNotNull(prep, "could not prepare ${f.file}")
                prep!!.use {
                    val read = HudGlyphReader.read(
                        it, glyphs, f.lapTimeMs, f.spanMs, f.clipMs, startMaxMs = 2_000L,
                    )
                    assertNotNull(read, "could not read ${f.file}")
                    assertTrue(abs(read!!.timerMs - f.timerMs) <= 2, "${f.file}: ${read.timerMs} vs ${f.timerMs}")
                    reads.add(HudReadFixture(f.clipMs, read.timerMs, f.timerMs))
                }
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
        atlas().use { glyphs ->
            val fixtures = Json.decodeFromString<List<FrameFixture>>(fixtureText("/hud/frames.json"))
            assertTrue(fixtures.isNotEmpty())
            val reads = ArrayList<HudReadFixture>()
            for (f in fixtures) {
                val image = ImageIO.read(
                    HudGlyphReader::class.java.getResourceAsStream("/hud/${f.file}")
                        ?: error("missing ${f.file}"),
                )
                val prep = HudGlyphReader.prepare(gray(image), image.width, image.height)
                assertNotNull(prep, "could not find the timer in ${f.file}")
                prep!!.use {
                    val read = HudGlyphReader.read(
                        it, glyphs, f.lapTimeMs, f.spanMs, f.clipMs, startMaxMs = 1_200L,
                    )
                    assertNotNull(read, "could not read ${f.file}")
                    reads.add(HudReadFixture(f.clipMs, read!!.timerMs, f.timerMs))
                }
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
    }

    private data class HudReadFixture(val clipMs: Long, val timerMs: Int, val truthMs: Int)
}
