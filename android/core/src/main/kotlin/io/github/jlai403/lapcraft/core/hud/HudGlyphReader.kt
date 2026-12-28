package io.github.jlai403.lapcraft.core.hud

import java.nio.ByteBuffer
import java.nio.ByteOrder

object HudGlyphReader {
    const val UPSCALE = 4
    const val BLUR_RADIUS = 12
    const val MASK_THRESHOLD = 30
    const val DIFF_SCALE = 80f
    const val TIMER_CELLS = 8
    const val CELL_W = 40
    const val CELL_H = 48
    const val SLOT_MARGIN = 3
    const val ALT_GAP_MS = 20

    data class Box(val x0: Int, val y0: Int, val x1: Int, val y1: Int)

    data class Calibration(val box: Box, val slots: List<Box>)

    data class Read(val timerMs: Int, val score: Float, val margin: Float = 0f)

    class Prepared internal constructor(internal val handle: Long, val box: Box) : AutoCloseable {
        private var closed = false

        override fun close() {
            if (!closed) {
                closed = true
                BloodHud.call { BloodHud.nativePreparedFree(handle) }
            }
        }
    }

    fun prepare(
        gray: IntArray,
        width: Int,
        height: Int,
        box: Box? = null,
        slots: List<Box>? = null,
    ): Prepared? {
        val out = ByteArray(24)
        val status = BloodHud.call {
            when {
                box != null && slots != null -> BloodHud.nativePrepareWith(
                    gray,
                    width,
                    height,
                    box.x0,
                    box.y0,
                    box.x1,
                    box.y1,
                    packBoxes(slots),
                    out,
                )
                box != null -> BloodHud.nativePrepareBounds(
                    gray,
                    width,
                    height,
                    box.x0,
                    box.y0,
                    box.x1,
                    box.y1,
                    out,
                )
                else -> BloodHud.nativePrepare(gray, width, height, out)
            }
        }
        if (status == 2) return null
        check(status == 1) { "blood hud prepare failed with status $status" }
        val buffer = ByteBuffer.wrap(out).order(ByteOrder.LITTLE_ENDIAN)
        val handle = buffer.getLong(0)
        val bounds = Box(buffer.getInt(8), buffer.getInt(12), buffer.getInt(16), buffer.getInt(20))
        return Prepared(handle, bounds)
    }

    fun frameRect(box: Box, width: Int, height: Int): Box {
        val out = IntArray(4)
        val status = BloodHud.call {
            BloodHud.nativeFrameRect(box.x0, box.y0, box.x1, box.y1, width, height, out)
        }
        check(status == 1) { "blood hud frame rect failed with status $status" }
        return Box(out[0], out[1], out[2], out[3])
    }

    fun calibrate(gray: IntArray, width: Int, height: Int): Calibration? {
        val out = IntArray(36)
        val status = BloodHud.call { BloodHud.nativeCalibrate(gray, width, height, out) }
        if (status == 2) return null
        check(status == 1) { "blood hud calibrate failed with status $status" }
        fun box(index: Int) = Box(out[index * 4], out[index * 4 + 1], out[index * 4 + 2], out[index * 4 + 3])
        return Calibration(box(0), (1..TIMER_CELLS).map { box(it) })
    }

    fun read(
        prep: Prepared,
        glyphs: HudGlyphs,
        lapTimeMs: Int,
        spanMs: Int,
        clipMs: Long,
        startMaxMs: Long,
        slackMs: Long = 500L,
    ): Read? {
        val out = ByteArray(12)
        val status = BloodHud.call {
            BloodHud.nativeReadPrepared(
                glyphs.handle,
                prep.handle,
                lapTimeMs,
                spanMs,
                clipMs,
                startMaxMs,
                slackMs,
                out,
            )
        }
        if (status == 2) return null
        check(status == 1) { "blood hud read failed with status $status" }
        return unpackRead(out)
    }

    fun readNear(
        prep: Prepared,
        glyphs: HudGlyphs,
        centerMs: Int,
        slackMs: Int = 30,
    ): Read? {
        val out = ByteArray(12)
        val status = BloodHud.call {
            BloodHud.nativeReadNearPrepared(glyphs.handle, prep.handle, centerMs, slackMs, out)
        }
        if (status == 2) return null
        check(status == 1) { "blood hud read near failed with status $status" }
        return unpackRead(out)
    }

    fun formatTimer(ms: Int): String =
        BloodHud.call { BloodHud.nativeFormatTimer(ms) }
            ?: error("blood hud format timer failed")

    private fun unpackRead(out: ByteArray): Read {
        val buffer = ByteBuffer.wrap(out).order(ByteOrder.LITTLE_ENDIAN)
        return Read(buffer.getInt(0), buffer.getFloat(4), buffer.getFloat(8))
    }

    private fun packBoxes(boxes: List<Box>): IntArray {
        val out = IntArray(boxes.size * 4)
        boxes.forEachIndexed { index, box ->
            out[index * 4] = box.x0
            out[index * 4 + 1] = box.y0
            out[index * 4 + 2] = box.x1
            out[index * 4 + 3] = box.y1
        }
        return out
    }
}
