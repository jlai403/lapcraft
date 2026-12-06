package io.github.jlai403.lapcraft.core.hud

import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/**
 * Finds the GT7 replay lap-timer in a frame, normalizes its glyphs, and scores
 * candidate timer strings. Ported from `tools/hud/hud.py`.
 *
 * The frame is decoded at 1280x720 so the glyph scale matches the harvested atlas.
 */
object HudGlyphReader {
    const val UPSCALE = 4
    const val BLUR_RADIUS = 12
    const val MASK_THRESHOLD = 30
    const val DIFF_SCALE = 80f
    const val TIMER_CELLS = 8
    const val CELL_W = 40
    const val CELL_H = 48

    // Normalized timer band, matching the harness.
    private const val BAND_X0 = 0.36f
    private const val BAND_X1 = 0.64f
    private const val BAND_Y0 = 0.16f
    private const val BAND_Y1 = 0.32f

    data class Box(val x0: Int, val y0: Int, val x1: Int, val y1: Int)

    /** A per-clip timer box plus the eight fixed M:SS.mmm x-slots. */
    data class Calibration(val box: Box, val slots: List<Box>)

    const val SLOT_MARGIN = 3
    const val ALT_GAP_MS = 20

    data class Placement(
        val minX: Int, val minY: Int, val maxX: Int, val maxY: Int,
        val nw: Int, val nh: Int, val ox: Int, val oy: Int,
    )

    data class Prepared(
        val box: Box,
        val cellImgs: List<FloatArray>,
        val cellAspects: FloatArray,
        val holes: IntArray,
        val cellCount: Int,
        /** The eight timer cells (M:SS.mmm) in band-local coordinates. */
        val cells: List<Box>,
        val bandWidth: Int,
        val bandHeight: Int,
        val bandInk: Int,
        val placements: List<Placement>,
    )

    data class Read(val timerMs: Int, val score: Float, val margin: Float = 0f)

    /**
     * Upscales the frame, builds the glyph mask and diff, finds the timer box
     * (or uses [box]) and normalizes the eight timer cells.
     */
    private class Band(val width: Int, val height: Int, val mask: ByteArray, val diff: FloatArray)

    private fun buildBand(gray: IntArray, width: Int, height: Int): Band? {
        if (width <= 0 || height <= 0 || gray.size < width * height) return null
        val x0 = (width * BAND_X0).toInt()
        val x1 = (width * BAND_X1).toInt()
        val y0 = (height * BAND_Y0).toInt()
        val y1 = (height * BAND_Y1).toInt()
        val bw = x1 - x0
        val bh = y1 - y0
        if (bw <= 0 || bh <= 0) return null
        val uw = bw * UPSCALE
        val uh = bh * UPSCALE
        val up = cropUpscale(gray, width, x0, y0, bw, bh, UPSCALE)
        val blur = boxBlur(up, uw, uh, BLUR_RADIUS)
        val mask = ByteArray(uw * uh)
        val diff = FloatArray(uw * uh)
        for (i in mask.indices) {
            val d = up[i] - blur[i]
            mask[i] = if (d > MASK_THRESHOLD) 1 else 0
            diff[i] = (d / DIFF_SCALE).coerceIn(0f, 1f)
        }
        return Band(uw, uh, mask, diff)
    }

    fun prepare(
        gray: IntArray,
        width: Int,
        height: Int,
        box: Box? = null,
        slots: List<Box>? = null,
    ): Prepared? {
        val band = buildBand(gray, width, height) ?: return null
        val uw = band.width
        val uh = band.height
        val mask = band.mask
        val diff = band.diff
        val b = box ?: findTimerBox(mask, uw, uh) ?: return null
        val cells = slots ?: segmentCells(mask, uw, b)
        if (cells.isEmpty()) return null
        val refH = max(1, b.y1 - b.y0 + 1)
        val norms = cells.map { normalizeCell(diff, mask, uw, it, refH) }
        val imgs = norms.map { it.img }
        val aspects = FloatArray(cells.size) { cellAspect(mask, uw, cells[it]) }
        val idxs = if (slots != null) cells.indices.toList() else selectTimerCells(imgs, aspects) ?: return null
        val timerImgs = idxs.map { imgs[it] }
        val timerAspects = FloatArray(idxs.size) { aspects[idxs[it]] }
        val holes = IntArray(idxs.size) { holeCount(timerImgs[it]) }
        return Prepared(
            box = b,
            cellImgs = timerImgs,
            cellAspects = timerAspects,
            holes = holes,
            cellCount = cells.size,
            cells = idxs.map { cells[it] },
            bandWidth = uw,
            bandHeight = uh,
            bandInk = mask.count { it.toInt() != 0 },
            placements = idxs.map { norms[it].placement },
        )
    }

    /**
     * Maps a box from the band-upscaled space of [prepare] and [calibrate] back to frame pixels.
     * Anything that crops the source frame must go through this, not use the raw box.
     */
    fun frameRect(box: Box, width: Int, height: Int): Box {
        if (width <= 0 || height <= 0) return box
        val bandX = (width * BAND_X0).toInt()
        val bandY = (height * BAND_Y0).toInt()
        val bandX1 = (width * BAND_X1).toInt()
        val bandY1 = (height * BAND_Y1).toInt()
        fun mapX(value: Int): Int = (bandX + value.toFloat() / UPSCALE).roundToInt()
        fun mapY(value: Int): Int = (bandY + value.toFloat() / UPSCALE).roundToInt()
        val x0 = mapX(box.x0).coerceIn(bandX, bandX1 - 1)
        val y0 = mapY(box.y0).coerceIn(bandY, bandY1 - 1)
        val x1 = mapX(box.x1).coerceIn(x0, bandX1 - 1)
        val y1 = mapY(box.y1).coerceIn(y0, bandY1 - 1)
        return Box(x0, y0, x1, y1)
    }

    /**
     * Finds the timer box and the eight fixed x-slots from one clean frame.
     * Requires exactly eight column runs with a colon at position 1 and a dot
     * at position 4; a stray or split run makes the frame unusable.
     */
    fun calibrate(gray: IntArray, width: Int, height: Int): Calibration? {
        val band = buildBand(gray, width, height) ?: return null
        val uw = band.width
        val uh = band.height
        val mask = band.mask
        val diff = band.diff
        val b = findTimerBox(mask, uw, uh) ?: return null
        val cells = segmentCells(mask, uw, b)
        if (cells.size != TIMER_CELLS) return null
        val refH = max(1, b.y1 - b.y0 + 1)
        val imgs = cells.map { normalizeCell(diff, mask, uw, it, refH).img }
        val aspects = FloatArray(cells.size) { cellAspect(mask, uw, cells[it]) }
        if (aspects[1] >= 0.5f || aspects[4] >= 1.1f) return null
        if (!isColonLike(imgs[1], aspects[1]) || !isDotLike(imgs[4], aspects[4])) return null
        val slots = cells.map {
            Box(
                max(0, it.x0 - SLOT_MARGIN),
                it.y0,
                min(uw - 1, it.x1 + SLOT_MARGIN),
                it.y1,
            )
        }
        return Calibration(b, slots)
    }

    /**
     * Scores timer candidates inside the window implied by a start in
     * `[0, startMaxMs]`. Returns the best timer and its score.
     */
    fun read(
        prep: Prepared,
        glyphs: HudGlyphs,
        lapTimeMs: Int,
        spanMs: Int,
        clipMs: Long,
        startMaxMs: Long,
        slackMs: Long = 500L,
    ): Read? {
        if (lapTimeMs <= 0 || spanMs <= 0 || prep.cellImgs.size != TIMER_CELLS) return null
        if (glyphs.cellWidth != CELL_W || glyphs.cellHeight != CELL_H) return null
        val ratio = lapTimeMs.toDouble() / spanMs
        val lo = max(0L, ((clipMs - startMaxMs) * ratio - slackMs).toLong()).toInt()
        val hi = min(lapTimeMs.toLong(), (clipMs * ratio + slackMs).toLong()).toInt()
        if (hi < lo) return null

        val table = scoreTable(prep, glyphs)
        return scan(table, glyphs, lo, hi)
    }

    /**
     * Re-reads inside `centerMs +/- slackMs`. Used by the second pass after the
     * first vote, where the timer is known to within a frame.
     */
    fun readNear(
        prep: Prepared,
        glyphs: HudGlyphs,
        centerMs: Int,
        slackMs: Int = 30,
    ): Read? {
        if (prep.cellImgs.size != TIMER_CELLS) return null
        if (glyphs.cellWidth != CELL_W || glyphs.cellHeight != CELL_H) return null
        val table = scoreTable(prep, glyphs)
        val lo = max(0, centerMs - slackMs)
        val hi = centerMs + slackMs
        return scan(table, glyphs, lo, hi)
    }

    private fun scan(
        table: Array<FloatArray>,
        glyphs: HudGlyphs,
        loMs: Int,
        hiMs: Int,
    ): Read? {
        if (hiMs < loMs) return null
        var bestMs = loMs
        var bestScore = -1e9f
        var ms = loMs
        while (ms <= hiMs) {
            val s = scoreText(formatTimer(ms), table, glyphs)
            if (s > bestScore) {
                bestScore = s
                bestMs = ms
            }
            ms += 5
        }
        val center = bestMs
        for (m in max(loMs, center - 5)..min(hiMs, center + 5)) {
            val s = scoreText(formatTimer(m), table, glyphs)
            if (s > bestScore) {
                bestScore = s
                bestMs = m
            }
        }
        var bestAlt = -1e9f
        ms = loMs
        while (ms <= hiMs) {
            if (abs(ms - bestMs) > ALT_GAP_MS) {
                val s = scoreText(formatTimer(ms), table, glyphs)
                if (s > bestAlt) bestAlt = s
            }
            ms += 5
        }
        val margin = if (bestAlt > -1e8f) bestScore - bestAlt else 0f
        return Read(bestMs, bestScore, margin)
    }

    /** Mean of each [B]*[B] block of a normalized cell, for conformance checks. */
    internal fun cellBlocks(img: FloatArray, blocks: Int = 4, w: Int = CELL_W, h: Int = CELL_H): FloatArray {
        val out = FloatArray(blocks * blocks)
        for (by in 0 until blocks) {
            val y0 = by * h / blocks
            val y1 = (by + 1) * h / blocks
            for (bx in 0 until blocks) {
                val x0 = bx * w / blocks
                val x1 = (bx + 1) * w / blocks
                var sum = 0f
                for (y in y0 until y1) for (x in x0 until x1) sum += img[y * w + x]
                out[by * blocks + bx] = sum / max(1, (y1 - y0) * (x1 - x0))
            }
        }
        return out
    }

    private fun scoreTable(prep: Prepared, glyphs: HudGlyphs): Array<FloatArray> {
        val classes = glyphs.classCount
        val table = Array(prep.cellImgs.size) { FloatArray(classes) }
        val tmp = FloatArray(classes)
        for (j in prep.cellImgs.indices) {
            glyphs.scores(prep.cellImgs[j], prep.cellAspects[j], prep.holes[j], tmp)
            tmp.copyInto(table[j])
        }
        return table
    }

    private fun scoreText(text: String, table: Array<FloatArray>, glyphs: HudGlyphs): Float {
        if (text.length != table.size) return -1e9f
        var sum = 0f
        for (j in text.indices) {
            val ci = glyphs.indexOf(text[j])
            if (ci < 0) return -1e9f
            val s = table[j][ci]
            if (s <= -1e8f) return -1e9f
            sum += s
        }
        return sum / text.length
    }

    fun formatTimer(ms: Int): String {
        val m = ms / 60_000
        val s = (ms % 60_000) / 1_000
        val f = ms % 1_000
        return "$m:${s.toString().padStart(2, '0')}.${f.toString().padStart(3, '0')}"
    }

    /**
     * Crop a rectangle and bilinearly upscale it in one pass.
     *
     * Mirrors PIL `Image.resize(..., BILINEAR)`, which is what the atlas was
     * harvested with: destination pixel centres map to `(d + 0.5) * src / dst
     * - 0.5`, edges clamp, and the result is quantized back to 8 bits.
     */
    private fun cropUpscale(
        src: IntArray,
        stride: Int,
        srcX0: Int,
        srcY0: Int,
        srcW: Int,
        srcH: Int,
        factor: Int,
    ): IntArray {
        val dw = srcW * factor
        val dh = srcH * factor
        val ix0 = IntArray(dw)
        val ix1 = IntArray(dw)
        val wx = FloatArray(dw)
        for (dx in 0 until dw) {
            val fx = ((dx + 0.5f) * srcW / dw - 0.5f).coerceIn(0f, (srcW - 1).toFloat())
            val ix = fx.toInt()
            ix0[dx] = ix
            ix1[dx] = min(srcW - 1, ix + 1)
            wx[dx] = fx - ix
        }
        val out = IntArray(dw * dh)
        for (dy in 0 until dh) {
            val fy = ((dy + 0.5f) * srcH / dh - 0.5f).coerceIn(0f, (srcH - 1).toFloat())
            val iy = fy.toInt()
            val iy1 = min(srcH - 1, iy + 1)
            val wy = fy - iy
            val rowA = (srcY0 + iy) * stride + srcX0
            val rowB = (srcY0 + iy1) * stride + srcX0
            val drow = dy * dw
            for (dx in 0 until dw) {
                val top = src[rowA + ix0[dx]] * (1 - wx[dx]) + src[rowA + ix1[dx]] * wx[dx]
                val bot = src[rowB + ix0[dx]] * (1 - wx[dx]) + src[rowB + ix1[dx]] * wx[dx]
                out[drow + dx] = (top * (1 - wy) + bot * wy).roundToInt().coerceIn(0, 255)
            }
        }
        return out
    }

    private fun boxBlur(src: IntArray, width: Int, height: Int, radius: Int): IntArray {
        if (radius <= 0) return src.copyOf()
        val tmp = IntArray(src.size)
        val dst = IntArray(src.size)
        val div = 2 * radius + 1
        for (y in 0 until height) {
            var sum = 0
            val row = y * width
            for (x in -radius..radius) sum += src[row + x.coerceIn(0, width - 1)]
            for (x in 0 until width) {
                tmp[row + x] = sum / div
                val xOut = (x - radius).coerceIn(0, width - 1)
                val xIn = (x + radius + 1).coerceIn(0, width - 1)
                sum += src[row + xIn] - src[row + xOut]
            }
        }
        for (x in 0 until width) {
            var sum = 0
            for (y in -radius..radius) sum += tmp[y.coerceIn(0, height - 1) * width + x]
            for (y in 0 until height) {
                dst[y * width + x] = sum / div
                val yOut = (y - radius).coerceIn(0, height - 1)
                val yIn = (y + radius + 1).coerceIn(0, height - 1)
                sum += tmp[yIn * width + x] - tmp[yOut * width + x]
            }
        }
        return dst
    }

    /** Column runs as triples (x0, x1, area), bridging 1-2 column gaps. */
    private fun colRuns(
        mask: ByteArray,
        width: Int,
        y0: Int,
        y1: Int,
        x0: Int = 0,
        x1: Int = width - 1,
        gapBridge: Int = 2,
        threshFrac: Float = 0.05f,
    ): List<IntArray> {
        val h = y1 - y0 + 1
        val n = x1 - x0 + 1
        if (n <= 0) return emptyList()
        val col = IntArray(n)
        for (y in y0..y1) {
            val row = y * width
            for (x in 0 until n) col[x] += mask[row + x0 + x].toInt()
        }
        val thresh = max(1f, h * threshFrac)
        val on = BooleanArray(n) { col[it].toFloat() > thresh }
        var i = 0
        while (i < n) {
            if (on[i]) {
                i++
                continue
            }
            var j = i
            while (j < n && !on[j]) j++
            if (i > 0 && j < n && j - i <= gapBridge) {
                for (k in i until j) on[k] = true
            }
            i = j
        }
        val runs = ArrayList<IntArray>()
        i = 0
        while (i < n) {
            if (!on[i]) {
                i++
                continue
            }
            var j = i
            while (j < n && on[j]) j++
            var area = 0
            for (x in i until j) area += col[x]
            runs.add(intArrayOf(i, j - 1, area))
            i = j
        }
        return runs
    }

    private fun findTimerBox(mask: ByteArray, width: Int, height: Int): Box? {
        val rowSum = IntArray(height)
        for (y in 0 until height) {
            var s = 0
            val row = y * width
            for (x in 0 until width) s += mask[row + x].toInt()
            rowSum[y] = s
        }
        val rowOn = ArrayList<Int>(height)
        for (y in 0 until height) if (rowSum[y] >= 2) rowOn.add(y)
        if (rowOn.isEmpty()) return null
        val bands = ArrayList<IntArray>()
        var start = rowOn[0]
        var prev = rowOn[0]
        for (k in 1 until rowOn.size) {
            val r = rowOn[k]
            if (r - prev > 3) {
                bands.add(intArrayOf(start, prev))
                start = r
            }
            prev = r
        }
        bands.add(intArrayOf(start, prev))

        var best: Box? = null
        var bestScore = -1e9
        for (band in bands) {
            val y0 = band[0]
            val y1 = band[1]
            val rh = y1 - y0 + 1
            if (rh < 6 || rh > 80) continue
            val runs = colRuns(mask, width, y0, y1).filter { it[1] - it[0] + 1 >= 2 }
            if (runs.size < 7) continue
            for (nwin in intArrayOf(8, 9, 10)) {
                if (runs.size < nwin) continue
                for (s in 0..runs.size - nwin) {
                    val first = runs[s]
                    val last = runs[s + nwin - 1]
                    val span = last[1] - first[0] + 1
                    if (span > width * 0.55f) continue
                    val cx = (first[0] + last[1]) / 2.0
                    val centerPen = abs(cx - width / 2.0) / width
                    val asp1 = (runs[s + 1][1] - runs[s + 1][0] + 1).toFloat() / rh
                    val asp5 = (runs[s + 5][1] - runs[s + 5][0] + 1).toFloat() / rh
                    var sc = 10.0 - 2.0 * abs(nwin - 8) - 10.0 * centerPen
                    sc += if (asp1 < 0.5f) 2.0 else -2.0
                    sc += if (asp5 < 0.55f) 2.0 else -2.0
                    sc += 0.3 * min(rh, 30) / 30.0
                    if (sc > bestScore) {
                        bestScore = sc
                        best = Box(
                            max(0, first[0] - 2),
                            max(0, y0 - 2),
                            min(width - 1, last[1] + 2),
                            min(height - 1, y1 + 2),
                        )
                    }
                }
            }
        }
        val box = best ?: return null
        if (box.x1 - box.x0 + 1 < 30 || box.y1 - box.y0 + 1 < 8) return null
        val cx = (box.x0 + box.x1) / 2.0 / width
        if (cx < 0.15 || cx > 0.85) return null
        return box
    }

    private fun segmentCells(mask: ByteArray, width: Int, box: Box): List<Box> {
        val h = box.y1 - box.y0 + 1
        val out = ArrayList<Box>()
        for (r in colRuns(mask, width, box.y0, box.y1, box.x0, box.x1)) {
            if (r[1] - r[0] + 1 < 2 || h < 4 || r[2] < 8) continue
            out.add(Box(box.x0 + r[0], box.y0, box.x0 + r[1], box.y1))
        }
        return out
    }

    private data class Norm(val img: FloatArray, val placement: Placement)

    private fun normalizeCell(
        image: FloatArray,
        mask: ByteArray,
        width: Int,
        cell: Box,
        refH: Int,
        cellW: Int = CELL_W,
        cellH: Int = CELL_H,
    ): Norm {
        val cw = cell.x1 - cell.x0 + 1
        val ch = cell.y1 - cell.y0 + 1
        var minX = cw
        var minY = ch
        var maxX = -1
        var maxY = -1
        fun scan(useMask: Boolean): Boolean {
            for (y in 0 until ch) {
                val row = (cell.y0 + y) * width + cell.x0
                for (x in 0 until cw) {
                    val on = if (useMask) mask[row + x].toInt() != 0 else image[row + x] > 0.1f
                    if (on) {
                        if (x < minX) minX = x
                        if (y < minY) minY = y
                        if (x > maxX) maxX = x
                        if (y > maxY) maxY = y
                    }
                }
            }
            return maxX >= minX
        }
        if (!scan(useMask = true)) scan(useMask = false)
        if (maxX < minX) {
            return Norm(FloatArray(cellW * cellH), Placement(0, 0, -1, -1, 0, 0, 0, 0))
        }
        val tw = maxX - minX + 1
        val th = maxY - minY + 1
        val scale = (cellH - 2).toFloat() / max(1, refH)
        val nw = min(cellW - 2, max(1, roundEven(tw * scale)))
        val nh = min(cellH - 2, max(1, roundEven(th * scale)))
        val small = resizeAntialias(image, width, cell.x0 + minX, cell.y0 + minY, tw, th, nw, nh)
        val out = FloatArray(cellW * cellH)
        val ox = (cellW - nw) / 2
        val centerInCell = (minY + maxY) / 2.0f
        val targetCenterY = roundEven((centerInCell / max(1, ch)) * cellH)
        val oy = max(0, min(cellH - nh, targetCenterY - nh / 2))
        for (dy in 0 until nh) {
            val dstRow = (oy + dy) * cellW + ox
            val srcRow = dy * nw
            for (dx in 0 until nw) out[dstRow + dx] = small[srcRow + dx]
        }
        return Norm(out, Placement(minX, minY, maxX, maxY, nw, nh, ox, oy))
    }

    private class Filter(val start: Int, val weights: FloatArray)

    private fun axisCoeffs(inSize: Int, outSize: Int): List<Filter> {
        val scale = inSize.toDouble() / outSize
        val filterScale = if (scale > 1.0) scale else 1.0
        val support = filterScale
        val ss = 1.0 / filterScale
        val out = ArrayList<Filter>(outSize)
        for (i in 0 until outSize) {
            val center = (i + 0.5) * scale
            var start = (center - support + 0.5).toInt()
            if (start < 0) start = 0
            var end = (center + support + 0.5).toInt()
            if (end > inSize) end = inSize
            val weights = FloatArray(max(0, end - start))
            var sum = 0.0
            for (k in weights.indices) {
                val x = start + k
                val w = 1.0 - abs((x - center + 0.5) * ss)
                if (w > 0.0) {
                    weights[k] = w.toFloat()
                    sum += w
                }
            }
            if (sum != 0.0) for (k in weights.indices) weights[k] = (weights[k] / sum).toFloat()
            out.add(Filter(start, weights))
        }
        return out
    }

    /**
     * Bilinear resize with Pillow's triangle prefilter: horizontal pass first,
     * then vertical, with 8-bit rounding between passes. Mirrors
     * `PIL.Image.resize(..., BILINEAR)` used by the harness atlas build.
     */
    private fun resizeAntialias(
        src: FloatArray,
        stride: Int,
        srcX0: Int,
        srcY0: Int,
        sw: Int,
        sh: Int,
        dw: Int,
        dh: Int,
    ): FloatArray {
        val crop = FloatArray(sw * sh)
        for (y in 0 until sh) {
            val row = (srcY0 + y) * stride + srcX0
            for (x in 0 until sw) {
                crop[y * sw + x] = quantizeTrunc(src[row + x])
            }
        }
        val xs = axisCoeffs(sw, dw)
        val ys = axisCoeffs(sh, dh)
        val tmp = FloatArray(dw * sh)
        for (y in 0 until sh) {
            val row = y * sw
            val trow = y * dw
            for (dx in 0 until dw) {
                val f = xs[dx]
                var s = 0f
                for (k in f.weights.indices) s += f.weights[k] * crop[row + f.start + k]
                tmp[trow + dx] = quantizeRound(s)
            }
        }
        val out = FloatArray(dw * dh)
        for (dy in 0 until dh) {
            val f = ys[dy]
            val drow = dy * dw
            for (dx in 0 until dw) {
                var s = 0f
                for (k in f.weights.indices) s += f.weights[k] * tmp[(f.start + k) * dw + dx]
                out[drow + dx] = quantizeRound(s)
            }
        }
        return out
    }

    /** Quantize to 1/255, truncating like numpy's `astype(uint8)` on the input. */
    private fun quantizeTrunc(v: Float): Float {
        val clamped = if (v < 0f) 0f else if (v > 1f) 1f else v
        return (clamped * 255f).toInt() / 255f
    }

    /** Quantize to 1/255 with rounding, like Pillow's 8-bit resample passes. */
    private fun quantizeRound(v: Float): Float {
        val clamped = if (v < 0f) 0f else if (v > 1f) 1f else v
        return (clamped * 255f + 0.5f).toInt().coerceAtMost(255) / 255f
    }

    /** Round half to even, matching Python's `round()` used by the harness. */
    private fun roundEven(v: Float): Int = Math.rint(v.toDouble()).toInt()

    private fun cellAspect(mask: ByteArray, width: Int, cell: Box): Float {
        var minX = Int.MAX_VALUE
        var minY = Int.MAX_VALUE
        var maxX = -1
        var maxY = -1
        for (y in cell.y0..cell.y1) {
            val row = y * width
            for (x in cell.x0..cell.x1) {
                if (mask[row + x].toInt() != 0) {
                    if (x < minX) minX = x
                    if (y < minY) minY = y
                    if (x > maxX) maxX = x
                    if (y > maxY) maxY = y
                }
            }
        }
        if (maxX < minX) return 1f
        return (maxX - minX + 1).toFloat() / max(1, maxY - minY + 1)
    }

    /** Count enclosed background regions (digit counters) in a normalized cell. */
    internal fun holeCount(img: FloatArray, w: Int = CELL_W, h: Int = CELL_H, thresh: Float = 0.3f): Int {
        val ink = BooleanArray(w * h) { img[it] > thresh }
        val seen = BooleanArray(w * h)
        val stack = IntArray(w * h)
        var top = 0
        fun push(i: Int) {
            if (!ink[i] && !seen[i]) {
                seen[i] = true
                stack[top++] = i
            }
        }
        fun spill(i: Int) {
            val x = i % w
            val y = i / w
            if (x > 0) push(i - 1)
            if (x < w - 1) push(i + 1)
            if (y > 0) push(i - w)
            if (y < h - 1) push(i + w)
            if (x > 0 && y > 0) push(i - w - 1)
            if (x < w - 1 && y > 0) push(i - w + 1)
            if (x > 0 && y < h - 1) push(i + w - 1)
            if (x < w - 1 && y < h - 1) push(i + w + 1)
        }
        for (x in 0 until w) {
            push(x)
            push((h - 1) * w + x)
        }
        for (y in 0 until h) {
            push(y * w)
            push(y * w + w - 1)
        }
        while (top > 0) spill(stack[--top])
        var enclosed = 0
        val visited = BooleanArray(w * h)
        for (start in 0 until w * h) {
            if (ink[start] || seen[start] || visited[start]) continue
            enclosed++
            top = 0
            visited[start] = true
            stack[top++] = start
            while (top > 0) {
                val i = stack[--top]
                val x = i % w
                val y = i / w
                fun go(n: Int) {
                    if (!ink[n] && !seen[n] && !visited[n]) {
                        visited[n] = true
                        stack[top++] = n
                    }
                }
                if (x > 0) go(i - 1)
                if (x < w - 1) go(i + 1)
                if (y > 0) go(i - w)
                if (y < h - 1) go(i + w)
                if (x > 0 && y > 0) go(i - w - 1)
                if (x < w - 1 && y > 0) go(i - w + 1)
                if (x > 0 && y < h - 1) go(i + w - 1)
                if (x < w - 1 && y < h - 1) go(i + w + 1)
            }
        }
        return enclosed
    }

    private fun selectTimerCells(imgs: List<FloatArray>, aspects: FloatArray): List<Int>? {
        val n = imgs.size
        if (n < TIMER_CELLS) return null
        var best: List<Int>? = null
        var bestScore = -1e9
        for (start in 0..n - TIMER_CELLS) {
            val idxs = (start until start + TIMER_CELLS).toList()
            var sc = 0.0
            for (j in idxs.indices) {
                val ci = idxs[j]
                val img = imgs[ci]
                val asp = aspects[ci]
                sc += when (j) {
                    1 -> if (isColonLike(img, asp)) 2.0 else -2.0
                    5 -> if (isDotLike(img, asp)) 2.0 else -2.0
                    else -> if (isColonLike(img, asp) || isDotLike(img, asp)) -1.0 else 0.5
                }
            }
            val droppedLeft = start
            val droppedRight = n - (start + TIMER_CELLS)
            sc -= 0.1 * abs(droppedLeft - droppedRight)
            if (sc > bestScore) {
                bestScore = sc
                best = idxs
            }
        }
        return if (best == null || bestScore < -5.0) null else best
    }

    private fun isColonLike(img: FloatArray, aspect: Float, w: Int = CELL_W, h: Int = CELL_H): Boolean {
        var minX = w
        var minY = h
        var maxX = -1
        var maxY = -1
        var count = 0
        for (y in 0 until h) {
            for (x in 0 until w) {
                if (img[y * w + x] > 0.2f) {
                    count++
                    if (x < minX) minX = x
                    if (y < minY) minY = y
                    if (x > maxX) maxX = x
                    if (y > maxY) maxY = y
                }
            }
        }
        if (count < 4) return false
        val inkW = maxX - minX + 1
        if (inkW > w * 0.55f) return false
        if (aspect > 0.6f) return false
        val ih = maxY - minY + 1
        val third = max(1, ih / 3)
        var top = 0f
        var mid = 0f
        var bot = 0f
        for (y in minY..maxY) {
            for (x in minX..maxX) {
                val v = img[y * w + x]
                when {
                    y < minY + third -> top += v
                    y < minY + 2 * third -> mid += v
                    else -> bot += v
                }
            }
        }
        val total = top + mid + bot
        if (total < 1f) return false
        return top > mid * 0.8f && bot > mid * 0.8f
    }

    private fun isDotLike(img: FloatArray, aspect: Float, w: Int = CELL_W, h: Int = CELL_H): Boolean {
        var minX = w
        var minY = h
        var maxX = -1
        var maxY = -1
        var sumY = 0f
        var count = 0
        for (y in 0 until h) {
            for (x in 0 until w) {
                if (img[y * w + x] > 0.2f) {
                    count++
                    sumY += y
                    if (x < minX) minX = x
                    if (y < minY) minY = y
                    if (x > maxX) maxX = x
                    if (y > maxY) maxY = y
                }
            }
        }
        if (count < 2) return false
        val inkW = maxX - minX + 1
        val inkH = maxY - minY + 1
        if (inkH > h * 0.45f || inkW > w * 0.55f) return false
        return sumY / count > h * 0.55f
    }
}
