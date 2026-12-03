package io.github.jlai403.lapcraft.core.hud

import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.sqrt

data class GlyphTemplate(
    val char: Char,
    val pixels: FloatArray, // row-major 0..1
    val aspect: Float,
)

/**
 * Multi-exemplar glyph atlas read from the compact `HUD2` binary produced by
 * `tools/hud/hud.py --export-atlas`. The atlas carries the preprocessing
 * pipeline version so a reader change can never silently pair with a stale
 * atlas: rebuild the atlas and bump [PIPELINE_VERSION] together.
 */
class HudGlyphs(
    val cellWidth: Int,
    val cellHeight: Int,
    val templates: List<GlyphTemplate>,
) {
    private val byChar: Map<Char, List<GlyphTemplate>> = templates.groupBy { it.char }
    val chars: CharArray = byChar.keys.sorted().toCharArray()
    private val index: Map<Char, Int> = chars.withIndex().associate { (i, c) -> c to i }

    val classCount: Int get() = chars.size
    val pixelCount: Int get() = cellWidth * cellHeight

    fun indexOf(char: Char): Int = index[char] ?: -1

    /** Best adjusted score per class for one cell, written into [out]. */
    fun scores(cell: FloatArray, aspect: Float, holes: Int, out: FloatArray) {
        for (i in out.indices) out[i] = -1e9f
        for (t in templates) {
            val ci = index[t.char] ?: continue
            val raw = ncc(cell, t.pixels)
            val aspectPenalty = 0.5f * abs(aspect - t.aspect) / max(0.1f, t.aspect)
            val s = raw - aspectPenalty
            if (s > out[ci]) out[ci] = s
        }
        for (ci in chars.indices) {
            val expect = holeExpectation(chars[ci])
            if (expect >= 0) out[ci] -= 0.4f * abs(holes - expect)
        }
    }

    companion object {
        private val HOLE_EXPECT = mapOf(
            '0' to 1, '1' to 0, '2' to 0, '3' to 0, '5' to 0,
            '6' to 1, '7' to 0, '8' to 2, '9' to 1,
        )

        fun holeExpectation(char: Char): Int = HOLE_EXPECT[char] ?: -1

        fun ncc(a: FloatArray, b: FloatArray): Float {
            if (a.size != b.size || a.isEmpty()) return 0f
            var sumA = 0.0
            var sumB = 0.0
            for (i in a.indices) {
                sumA += a[i]
                sumB += b[i]
            }
            val meanA = sumA / a.size
            val meanB = sumB / b.size
            var dot = 0.0
            var da = 0.0
            var db = 0.0
            for (i in a.indices) {
                val va = a[i] - meanA
                val vb = b[i] - meanB
                dot += va * vb
                da += va * va
                db += vb * vb
            }
            if (da < 1e-9 || db < 1e-9) return 0f
            return (dot / sqrt(da * db)).toFloat()
        }

        const val MAGIC = "HUD2"
        const val PIPELINE_VERSION = 2

        fun fromBinary(bytes: ByteArray): HudGlyphs {
            val buf = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN)
            val magic = ByteArray(4)
            buf.get(magic)
            require(String(magic) == MAGIC) { "bad atlas magic: expected $MAGIC" }
            val version = buf.getInt()
            require(version == PIPELINE_VERSION) {
                "atlas pipeline $version != $PIPELINE_VERSION, rebuild with tools/hud/hud-glyphs.sh"
            }
            val w = buf.getInt()
            val h = buf.getInt()
            val count = buf.getInt()
            val templates = ArrayList<GlyphTemplate>(count)
            repeat(count) {
                val char = (buf.get().toInt() and 0xFF).toChar()
                val aspect = buf.getFloat()
                val pixels = FloatArray(w * h)
                for (i in pixels.indices) {
                    pixels[i] = (buf.get().toInt() and 0xFF) / 255f
                }
                templates.add(GlyphTemplate(char, pixels, aspect))
            }
            return HudGlyphs(w, h, templates)
        }
    }
}
