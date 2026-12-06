package io.github.jlai403.lapcraft.app.replay

import android.graphics.Bitmap
import android.media.MediaMetadataRetriever
import io.github.jlai403.lapcraft.core.clip.HudRead
import io.github.jlai403.lapcraft.core.clip.HudSync
import io.github.jlai403.lapcraft.core.hud.HudGlyphReader
import io.github.jlai403.lapcraft.core.hud.HudGlyphs
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import java.io.File
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlin.math.roundToLong

data class HudSyncResult(
    val startMs: Long,
    val inliers: Int,
    val total: Int,
    val rmsMs: Double = 0.0,
    val reads: List<HudRead> = emptyList(),
    val keyframes: Boolean = false,
)

/** One probe frame as it was read, for the sync screen's probe grid and frame viewer. */
data class HudProbe(
    val clipMs: Long,
    val timerMs: Int?,
    val thumb: Bitmap?,
    val timerCrop: Bitmap? = null,
    val score: Float = 0f,
    val margin: Float = 0f,
)

/**
 * Reads the GT7 replay lap timer on a handful of frames and recovers the lap
 * start from the timer's known slope.
 *
 * Frames are decoded at the source resolution (capped at 1080p): downscaling a
 * 1080p capture to 720p destroys the millisecond strokes.
 *
 * Probes land on keyframes and decode with `OPTION_CLOSEST_SYNC`, so a read
 * costs one frame instead of a whole GOP. The extractor's keyframe timestamp is
 * the clip time used in the vote. When the lap window holds too few keyframes,
 * the reader falls back to exact frames on the old path.
 */
object HudTimerReader {
    const val READ_MAX_WIDTH = 1920
    const val READ_MAX_HEIGHT = 1080
    const val FALLBACK_WIDTH = 1280
    const val FALLBACK_HEIGHT = 720
    const val PROBES = 20
    const val CALIBRATION_FRAMES = 6
    const val STRATA = 4
    const val VERIFY_SLACK_MS = 30
    const val VERIFY_KEEP_MS = 10

    /** Land this far past a keyframe's timestamp so the retriever cannot snap back a GOP. */
    private const val KEYFRAME_SLACK_MS = 2L

    private val atlas: HudGlyphs by lazy {
        val stream = HudGlyphs::class.java.getResourceAsStream("/hud/atlas.bin")
            ?: error("hud atlas missing from the classpath")
        HudGlyphs.fromBinary(stream.readBytes())
    }

    suspend fun sync(
        file: File,
        lapTimeMs: Int,
        spanMs: Int,
        clipDurationMs: Long,
        probes: Int = PROBES,
        onProgress: suspend (done: Int, total: Int) -> Unit = { _, _ -> },
        onProbe: suspend (HudProbe) -> Unit = {},
    ): HudSyncResult? = withContext(Dispatchers.IO) {
        if (lapTimeMs <= 0 || spanMs <= 0 || clipDurationMs <= 0) return@withContext null
        val retriever = MediaMetadataRetriever()
        try {
            retriever.setDataSource(file.absolutePath)
            val size = readSize(retriever)
            val startMax = maxOf(1_200L, clipDurationMs - spanMs + 600L)
            val glyphs = atlas
            val keyframes = readKeyframeTimes(file)
            val calibration = calibrate(retriever, size, clipDurationMs, keyframes)
            var box: HudGlyphReader.Box? = calibration?.box
            val total = probes.coerceAtLeast(1)
            val positions = probePositions(clipDurationMs, spanMs, total)
            val lapStart = maxOf(0L, clipDurationMs - spanMs)
            val onKeyframes = HudSync.keyframeProbes(
                positions, keyframes, lapStart, lapStart + spanMs,
            )
            val points = onKeyframes.ifEmpty { positions }
            val syncOnly = onKeyframes.isNotEmpty()
            val reads = ArrayList<HudRead>(points.size)
            val prepared = ArrayList<Pair<Long, HudGlyphReader.Prepared>>(points.size)
            for ((index, clipMs) in points.withIndex()) {
                currentCoroutineContext().ensureActive()
                val frame = frameGray(
                    retriever,
                    clipMs,
                    size,
                    syncOnly,
                    wantThumb = true,
                    cropBox = box,
                ) ?: continue
                val prep = if (calibration != null) {
                    HudGlyphReader.prepare(
                        frame.gray, frame.width, frame.height,
                        calibration.box, calibration.slots,
                    )
                } else {
                    HudGlyphReader.prepare(frame.gray, frame.width, frame.height, box)
                        ?.also { if (box == null) box = it.box }
                }
                val read = prep?.let {
                    HudGlyphReader.read(it, glyphs, lapTimeMs, spanMs, clipMs, startMax)
                }
                onProbe(HudProbe(clipMs, read?.timerMs, frame.thumb, frame.timerCrop, read?.score ?: 0f, read?.margin ?: 0f))
                if (prep == null || read == null) {
                    onProgress(index + 1, points.size)
                    continue
                }
                reads.add(HudRead(clipMs, read.timerMs, read.margin, read.score))
                prepared.add(clipMs to prep)
                onProgress(index + 1, points.size)
            }
            if (reads.size < 3) return@withContext null
            var voteReads = reads
            var vote = HudSync.vote(
                reads, lapTimeMs, spanMs, startMaxMs = startMax.toDouble(),
            ) ?: return@withContext null
            if (vote.inliers < 3) return@withContext null

            // Second pass: the first vote places the timer within a frame, so
            // re-read each probe in a narrow window and vote again.
            val ratio = lapTimeMs.toDouble() / spanMs
            val refined = ArrayList<HudRead>(prepared.size)
            for ((clip, prep) in prepared) {
                val center = ((clip - vote.startMs) * ratio).roundToInt()
                val r = HudGlyphReader.readNear(prep, glyphs, center, VERIFY_SLACK_MS) ?: continue
                if (abs(r.timerMs - center) <= VERIFY_KEEP_MS) {
                    refined.add(HudRead(clip, r.timerMs, r.margin, r.score))
                }
            }
            if (refined.size >= 3) {
                val second = HudSync.vote(
                    refined, lapTimeMs, spanMs, startMaxMs = startMax.toDouble(),
                )
                if (second != null && second.inliers >= 3) {
                    vote = second
                    voteReads = refined
                }
            }
            if (vote.startMs < 0 || vote.startMs > clipDurationMs - spanMs + 2_000L) {
                return@withContext null
            }
            HudSyncResult(vote.startMs, vote.inliers, vote.total, vote.rmsMs, voteReads, syncOnly)
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            null
        } finally {
            runCatching { retriever.release() }
        }
    }

    private class Frame(
        val gray: IntArray,
        val width: Int,
        val height: Int,
        val thumb: Bitmap?,
        val timerCrop: Bitmap?,
    )

    private data class FrameSize(val width: Int, val height: Int)

    private const val THUMB_WIDTH = 320
    private const val THUMB_HEIGHT = 180

    /** Room around the timer box so the crop keeps the digits off its own edge. */
    private const val CROP_PAD = 4

    /**
     * Probe positions spread over four strata of the lap window. The lead-in
     * and the tail after the line never show a running timer, and spreading
     * the probes keeps one frozen capture segment from taking the pool.
     */
    internal fun probePositions(clipDurationMs: Long, spanMs: Int, count: Int): List<Long> {
        if (count <= 0) return emptyList()
        val lapStart = maxOf(0L, clipDurationMs - spanMs)
        val lapEnd = minOf(clipDurationMs, lapStart + spanMs)
        val strata = minOf(STRATA, count)
        val stratumMs = (lapEnd - lapStart).toDouble() / strata
        val slots = (count + strata - 1) / strata
        val out = ArrayList<Long>(count)
        for (i in 0 until count) {
            val stratum = i * strata / count
            val within = i % slots.coerceAtLeast(1)
            val frac = if (slots <= 1) 0.5 else 0.1 + 0.8 * within / (slots - 1)
            val ms = lapStart + (stratum + frac) * stratumMs
            out.add(ms.roundToLong().coerceIn(0L, (clipDurationMs - 1).coerceAtLeast(0L)))
        }
        return out
    }

    private fun readSize(retriever: MediaMetadataRetriever): FrameSize {
        val w = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH)
            ?.toIntOrNull() ?: 0
        val h = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT)
            ?.toIntOrNull() ?: 0
        if (w <= 0 || h <= 0) return FrameSize(FALLBACK_WIDTH, FALLBACK_HEIGHT)
        val scale = minOf(1.0, READ_MAX_WIDTH.toDouble() / w, READ_MAX_HEIGHT.toDouble() / h)
        return FrameSize(
            (w * scale).roundToInt().coerceAtLeast(1),
            (h * scale).roundToInt().coerceAtLeast(1),
        )
    }

    /**
     * Calibrates the timer box and the eight slots from several frames. A single
     * frame can pick the wrong HUD row or split a digit, so the median across
     * candidates is used.
     *
     * Calibration frames are keyframes when the clip has them, so the whole read
     * stays at one decode per probe.
     */
    private fun calibrate(
        retriever: MediaMetadataRetriever,
        size: FrameSize,
        clipDurationMs: Long,
        keyframes: List<Long>,
    ): HudGlyphReader.Calibration? {
        val syncOnly = keyframes.isNotEmpty()
        val points = ArrayList<Long>(CALIBRATION_FRAMES)
        for (i in 0 until CALIBRATION_FRAMES) {
            val frac = 0.15 + 0.70 * i / (CALIBRATION_FRAMES - 1).coerceAtLeast(1)
            val target = (frac * clipDurationMs).roundToLong()
            val clipMs = if (syncOnly) keyframes.minByOrNull { abs(it - target) } else target
            val clamped = clipMs?.coerceIn(0L, (clipDurationMs - 1).coerceAtLeast(0L))
            if (clamped != null && clamped !in points) points.add(clamped)
        }
        val candidates = ArrayList<HudGlyphReader.Calibration>(points.size)
        for (clipMs in points) {
            val frame = frameGray(retriever, clipMs, size, syncOnly) ?: continue
            val cal = HudGlyphReader.calibrate(frame.gray, frame.width, frame.height) ?: continue
            candidates.add(cal)
        }
        if (candidates.isEmpty()) {
            return if (syncOnly) calibrate(retriever, size, clipDurationMs, emptyList()) else null
        }
        if (candidates.size == 1) return candidates.first()
        val y0 = median(candidates.map { it.box.y0 })
        val y1 = median(candidates.map { it.box.y1 })
        val slots = (0 until HudGlyphReader.TIMER_CELLS).map { j ->
            HudGlyphReader.Box(
                median(candidates.map { it.slots[j].x0 }),
                y0,
                median(candidates.map { it.slots[j].x1 }),
                y1,
            )
        }
        val box = HudGlyphReader.Box(slots.first().x0, y0, slots.last().x1, y1)
        return HudGlyphReader.Calibration(box, slots)
    }

    private fun median(values: List<Int>): Int = values.sorted()[values.size / 2]

    private fun frameGray(
        retriever: MediaMetadataRetriever,
        clipMs: Long,
        size: FrameSize,
        syncOnly: Boolean,
        wantThumb: Boolean = false,
        cropBox: HudGlyphReader.Box? = null,
    ): Frame? {
        val option = if (syncOnly) {
            MediaMetadataRetriever.OPTION_CLOSEST_SYNC
        } else {
            MediaMetadataRetriever.OPTION_CLOSEST
        }
        val timeUs = (clipMs + if (syncOnly) KEYFRAME_SLACK_MS else 0L) * 1_000
        val bitmap: Bitmap = try {
            retriever.getScaledFrameAtTime(timeUs, option, size.width, size.height)
        } catch (_: Exception) {
            null
        } ?: return null
        val w = bitmap.width
        val h = bitmap.height
        if (w <= 0 || h <= 0) {
            bitmap.recycle()
            return null
        }
        val thumb = if (wantThumb) scaleThumb(bitmap) else null
        val crop = if (wantThumb) cropTimer(bitmap, cropBox) else null
        val pixels = IntArray(w * h)
        bitmap.getPixels(pixels, 0, w, 0, 0, w, h)
        bitmap.recycle()
        val gray = IntArray(w * h)
        for (i in pixels.indices) {
            val p = pixels[i]
            val r = (p shr 16) and 0xFF
            val g = (p shr 8) and 0xFF
            val b = p and 0xFF
            gray[i] = (r * 299 + g * 587 + b * 114) / 1_000
        }
        return Frame(gray, w, h, thumb, crop)
    }

    private fun cropTimer(bitmap: Bitmap, box: HudGlyphReader.Box?): Bitmap? {
        if (box == null) return null
        // The reader's box lives in band-upscaled space; map it back before cropping the frame.
        val rect = HudGlyphReader.frameRect(box, bitmap.width, bitmap.height)
        val x = (rect.x0 - CROP_PAD).coerceAtLeast(0)
        val y = (rect.y0 - CROP_PAD).coerceAtLeast(0)
        val right = (rect.x1 + CROP_PAD).coerceAtMost(bitmap.width - 1)
        val bottom = (rect.y1 + CROP_PAD).coerceAtMost(bitmap.height - 1)
        val width = right - x + 1
        val height = bottom - y + 1
        if (width <= 0 || height <= 0) return null
        return runCatching { Bitmap.createBitmap(bitmap, x, y, width, height) }.getOrNull()
    }

    private fun scaleThumb(bitmap: Bitmap): Bitmap? {
        if (bitmap.width == THUMB_WIDTH && bitmap.height == THUMB_HEIGHT) {
            return runCatching { bitmap.copy(Bitmap.Config.ARGB_8888, false) }.getOrNull()
        }
        return runCatching {
            Bitmap.createScaledBitmap(bitmap, THUMB_WIDTH, THUMB_HEIGHT, true)
        }.getOrNull()
    }
}
