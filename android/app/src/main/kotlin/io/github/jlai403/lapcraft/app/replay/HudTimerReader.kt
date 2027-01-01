package io.github.jlai403.lapcraft.app.replay

import android.graphics.Bitmap
import android.media.MediaMetadataRetriever
import io.github.jlai403.lapcraft.app.Diagnostics
import io.github.jlai403.lapcraft.core.clip.HudRead
import io.github.jlai403.lapcraft.core.clip.HudSync
import io.github.jlai403.lapcraft.core.clip.HudVote
import io.github.jlai403.lapcraft.core.hud.HudGlyphReader
import io.github.jlai403.lapcraft.core.hud.HudGlyphs
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import java.io.File
import java.util.concurrent.ConcurrentLinkedQueue
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlin.math.roundToLong

data class HudSyncTimings(
    val totalMs: Long = 0,
    val keyframesMs: Long = 0,
    val calibrationMs: Long = 0,
    val probesMs: Long = 0,
    val probeDecodeMs: Long = 0,
    val probePrepareMs: Long = 0,
    val probeReadMs: Long = 0,
    val probeBitmapMs: Long = 0,
    val probeAnalyzeMs: Long = 0,
    val voteMs: Long = 0,
    val workers: Int = 1,
    val probesDecoded: Int = 0,
)

data class HudSyncResult(
    val startMs: Long,
    val inliers: Int,
    val total: Int,
    val rmsMs: Double = 0.0,
    val reads: List<HudRead> = emptyList(),
    val keyframes: Boolean = false,
    val timings: HudSyncTimings = HudSyncTimings(),
)

data class HudProbe(
    val clipMs: Long,
    val timerMs: Int?,
    val thumb: Bitmap?,
    val timerCrop: Bitmap? = null,
    val score: Float = 0f,
    val margin: Float = 0f,
)

internal data class MergedCalibration(
    val calibration: HudGlyphReader.Calibration,
    val cropBox: HudGlyphReader.Box,
)

/** Decodes at source resolution up to 1080p; downscaling 1080p captures to 720p destroys the millisecond strokes. */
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
    private const val MAX_PROBE_WORKERS = 3
    private const val MAX_PROBE_RETRIES = 3
    private const val PROBE_RETRY_STEP_MS = 250L
    private const val INITIAL_PROBES = 10
    private const val EARLY_INLIERS = 6
    private const val EARLY_RMS_MS = 25.0
    private const val CALIBRATION_TOLERANCE = 32
    private val FIRST_CALIBRATION_FRACTIONS = floatArrayOf(0.15f, 0.43f, 0.71f)
    private val MORE_CALIBRATION_FRACTIONS = floatArrayOf(0.29f, 0.57f, 0.85f)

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
        val startedNs = System.nanoTime()
        var keyframesMs = 0L
        var calibrationMs = 0L
        var probeWallMs = 0L
        var probeDecodeMs = 0L
        var probePrepareMs = 0L
        var probeReadMs = 0L
        var probeBitmapMs = 0L
        var probeAnalyzeMs = 0L
        var voteMs = 0L
        var workers = 1
        var probesDecoded = 0
        fun elapsedMs(since: Long): Long =
            ((System.nanoTime() - since) / 1_000_000L).coerceAtLeast(0L)
        fun logFailure(reason: String) {
            Diagnostics.log(
                "hud sync: failed reason=$reason workers=$workers totalMs=${elapsedMs(startedNs)} " +
                    "keyframesMs=$keyframesMs calibrationMs=$calibrationMs probesMs=$probeWallMs " +
                    "probeDecodeMs=$probeDecodeMs probePrepareMs=$probePrepareMs " +
                    "probeReadMs=$probeReadMs probeBitmapMs=$probeBitmapMs " +
                    "probeAnalyzeMs=$probeAnalyzeMs probesDecoded=$probesDecoded voteMs=$voteMs",
            )
        }
        val retriever = MediaMetadataRetriever()
        val workerRetrievers = ArrayList<MediaMetadataRetriever>()
        try {
            retriever.setDataSource(file.absolutePath)
            val size = readSize(retriever)
            val startMax = maxOf(1_200L, clipDurationMs - spanMs + 600L)
            val glyphs = atlas
            val total = probes.coerceAtLeast(1)
            val extraTarget = minOf(
                MAX_PROBE_WORKERS - 1,
                total - 1,
                Runtime.getRuntime().availableProcessors().coerceAtLeast(1),
            )
            repeat(extraTarget.coerceAtLeast(0)) {
                val extra = MediaMetadataRetriever()
                if (runCatching { extra.setDataSource(file.absolutePath) }.isSuccess) {
                    workerRetrievers.add(extra)
                } else {
                    runCatching { extra.release() }
                }
            }
            val poolRetrievers = ArrayList<MediaMetadataRetriever>(workerRetrievers.size + 1)
            poolRetrievers.add(retriever)
            poolRetrievers.addAll(workerRetrievers)
            workers = poolRetrievers.size
            val pool = Channel<MediaMetadataRetriever>(Channel.UNLIMITED)
            poolRetrievers.forEach { pool.trySend(it) }
            val keyframesStartNs = System.nanoTime()
            val keyframes = readKeyframeTimes(file)
            keyframesMs = elapsedMs(keyframesStartNs)
            val calibrationStartNs = System.nanoTime()
            val calibrated = calibrate(pool, size, clipDurationMs, keyframes)
            calibrationMs = elapsedMs(calibrationStartNs)
            val calibration = calibrated?.calibration
            val cropBox = cropBoxFor(calibrated)
            val positions = probePositions(clipDurationMs, spanMs, total)
            val lapStart = maxOf(0L, clipDurationMs - spanMs)
            val onKeyframes = HudSync.keyframeProbes(
                positions, keyframes, lapStart, lapStart + spanMs,
            )
            val points = onKeyframes.ifEmpty { positions }
            val syncOnly = onKeyframes.isNotEmpty()
            val reads = ArrayList<HudRead>(points.size)
            val prepared = ArrayList<Pair<Long, HudGlyphReader.Prepared>>(points.size)
            val ownedPreps = ConcurrentLinkedQueue<HudGlyphReader.Prepared>()
            try {
                val probeStartNs = System.nanoTime()
                var processed = 0
                val decodeBatch: suspend (List<Int>) -> Unit = { indices ->
                    coroutineScope {
                        val tasks = indices.map { index ->
                            val clipMs = points[index]
                            val retries = probeRetryTimes(
                                clipMs, points, keyframes, syncOnly,
                                lapStart, lapStart + spanMs, clipDurationMs,
                            )
                            async {
                                val worker = pool.receive()
                                try {
                                    readProbeWithRetries(
                                        worker, clipMs, retries, size, syncOnly, calibration, glyphs,
                                        lapTimeMs, spanMs, startMax, cropBox, ownedPreps,
                                    )
                                } finally {
                                    pool.trySend(worker)
                                }
                            }
                        }
                        for (task in tasks) {
                            currentCoroutineContext().ensureActive()
                            val outcome = task.await()
                            processed += 1
                            if (outcome != null) {
                                probesDecoded += 1
                                probeDecodeMs += outcome.decodeMs
                                probePrepareMs += outcome.prepareMs
                                probeReadMs += outcome.readMs
                                probeBitmapMs += outcome.bitmapMs
                                probeAnalyzeMs += outcome.analyzeMs
                                onProbe(
                                    HudProbe(
                                        outcome.clipMs,
                                        outcome.read?.timerMs,
                                        outcome.thumb,
                                        outcome.crop,
                                        outcome.read?.score ?: 0f,
                                        outcome.read?.margin ?: 0f,
                                    ),
                                )
                                val read = outcome.read
                                val prep = outcome.prep
                                if (read != null && prep != null) {
                                    reads.add(HudRead(outcome.clipMs, read.timerMs, read.margin, read.score))
                                    prepared.add(outcome.clipMs to prep)
                                }
                            }
                            onProgress(processed, points.size)
                        }
                    }
                }
                val initialIndices = initialProbeIndices(points.size)
                val initialSet = initialIndices.toSet()
                val extraIndices = points.indices.filter { it !in initialSet }
                decodeBatch(initialIndices)
                val earlyVoteStartNs = System.nanoTime()
                val earlyVote = if (reads.size >= 3) {
                    HudSync.vote(reads, lapTimeMs, spanMs, startMaxMs = startMax.toDouble())
                } else {
                    null
                }
                var voteMsTotal = elapsedMs(earlyVoteStartNs)
                val strongEarlyVote = earlyVote != null &&
                    earlyVote.inliers >= EARLY_INLIERS &&
                    earlyVote.inliers * 3 >= earlyVote.total * 2 &&
                    earlyVote.rmsMs <= EARLY_RMS_MS
                val earlyVoteResult: HudVote? = if (strongEarlyVote) earlyVote else null
                if (strongEarlyVote) {
                    onProgress(points.size, points.size)
                } else {
                    decodeBatch(extraIndices)
                }
                probeWallMs = elapsedMs(probeStartNs)
                if (reads.size < 3) {
                    logFailure("reads")
                    return@withContext null
                }
                val voteStartNs = System.nanoTime()
                val initialVote = earlyVoteResult ?: HudSync.vote(
                    reads, lapTimeMs, spanMs, startMaxMs = startMax.toDouble(),
                )
                if (initialVote == null) {
                    voteMsTotal += elapsedMs(voteStartNs)
                    voteMs = voteMsTotal
                    logFailure("vote")
                    return@withContext null
                }
                if (initialVote.inliers < 3) {
                    voteMsTotal += elapsedMs(voteStartNs)
                    voteMs = voteMsTotal
                    logFailure("inliers")
                    return@withContext null
                }
                var voteReads = reads
                var vote = initialVote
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
                voteMsTotal += elapsedMs(voteStartNs)
                voteMs = voteMsTotal
                if (vote.startMs < 0 || vote.startMs > clipDurationMs - spanMs + 2_000L) {
                    logFailure("start-range")
                    return@withContext null
                }
                val result = HudSyncResult(
                    vote.startMs,
                    vote.inliers,
                    vote.total,
                    vote.rmsMs,
                    voteReads,
                    syncOnly,
                    HudSyncTimings(
                        totalMs = elapsedMs(startedNs),
                        keyframesMs = keyframesMs,
                        calibrationMs = calibrationMs,
                        probesMs = probeWallMs,
                        probeDecodeMs = probeDecodeMs,
                        probePrepareMs = probePrepareMs,
                        probeReadMs = probeReadMs,
                        probeBitmapMs = probeBitmapMs,
                        probeAnalyzeMs = probeAnalyzeMs,
                        voteMs = voteMs,
                        workers = workers,
                        probesDecoded = probesDecoded,
                    ),
                )
                Diagnostics.log(
                    "hud sync: ok start=${result.startMs} ms inliers=${result.inliers}/${result.total} " +
                        "rms=${"%.1f".format(result.rmsMs)} ms keyframes=${result.keyframes} " +
                        "workers=${result.timings.workers} totalMs=${result.timings.totalMs} " +
                        "keyframesMs=${result.timings.keyframesMs} " +
                        "calibrationMs=${result.timings.calibrationMs} " +
                        "probesMs=${result.timings.probesMs} " +
                        "probeDecodeMs=${result.timings.probeDecodeMs} " +
                        "probePrepareMs=${result.timings.probePrepareMs} " +
                        "probeReadMs=${result.timings.probeReadMs} " +
                        "probeBitmapMs=${result.timings.probeBitmapMs} " +
                        "probeAnalyzeMs=${result.timings.probeAnalyzeMs} " +
                        "probesDecoded=${result.timings.probesDecoded} " +
                        "voteMs=${result.timings.voteMs}",
                )
                result
            } finally {
                ownedPreps.forEach { runCatching { it.close() } }
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Diagnostics.log("hud sync: failed error=${e::class.java.simpleName}: ${e.message}")
            null
        } finally {
            workerRetrievers.forEach { runCatching { it.release() } }
            runCatching { retriever.release() }
        }
    }

    private data class ProbeOutcome(
        val clipMs: Long,
        val read: HudGlyphReader.Read?,
        val thumb: Bitmap?,
        val crop: Bitmap?,
        val prep: HudGlyphReader.Prepared?,
        val prepared: Boolean,
        val decodeMs: Long,
        val prepareMs: Long,
        val readMs: Long,
        val bitmapMs: Long,
        val analyzeMs: Long,
    )

    private fun readProbeWithRetries(
        retriever: MediaMetadataRetriever,
        clipMs: Long,
        retries: List<Long>,
        size: FrameSize,
        syncOnly: Boolean,
        calibration: HudGlyphReader.Calibration?,
        glyphs: HudGlyphs,
        lapTimeMs: Int,
        spanMs: Int,
        startMax: Long,
        cropBox: HudGlyphReader.Box,
        ownedPreps: ConcurrentLinkedQueue<HudGlyphReader.Prepared>,
    ): ProbeOutcome? {
        val primary = readProbe(
            retriever, clipMs, size, syncOnly, calibration, glyphs,
            lapTimeMs, spanMs, startMax, cropBox, ownedPreps,
        ) ?: return null
        if (primary.read != null || !primary.prepared) return primary
        var decodeMs = primary.decodeMs
        var prepareMs = primary.prepareMs
        var readMs = primary.readMs
        var bitmapMs = primary.bitmapMs
        var analyzeMs = primary.analyzeMs
        var selected: ProbeOutcome? = null
        for (candidate in retries) {
            val attempt = readProbe(
                retriever, candidate, size, syncOnly, calibration, glyphs,
                lapTimeMs, spanMs, startMax, cropBox, ownedPreps,
            ) ?: continue
            decodeMs += attempt.decodeMs
            prepareMs += attempt.prepareMs
            readMs += attempt.readMs
            bitmapMs += attempt.bitmapMs
            analyzeMs += attempt.analyzeMs
            if (attempt.read != null) {
                selected = attempt
                break
            }
            attempt.thumb?.recycle()
            attempt.crop?.recycle()
        }
        val chosen = selected ?: primary
        if (chosen !== primary) {
            primary.thumb?.recycle()
            primary.crop?.recycle()
        }
        return chosen.copy(
            decodeMs = decodeMs,
            prepareMs = prepareMs,
            readMs = readMs,
            bitmapMs = bitmapMs,
            analyzeMs = analyzeMs,
        )
    }

    private fun readProbe(
        retriever: MediaMetadataRetriever,
        clipMs: Long,
        size: FrameSize,
        syncOnly: Boolean,
        calibration: HudGlyphReader.Calibration?,
        glyphs: HudGlyphs,
        lapTimeMs: Int,
        spanMs: Int,
        startMax: Long,
        cropBox: HudGlyphReader.Box,
        ownedPreps: ConcurrentLinkedQueue<HudGlyphReader.Prepared>,
    ): ProbeOutcome? {
        val decodeStartNs = System.nanoTime()
        val frame = decodeFrame(retriever, clipMs, size, syncOnly) ?: return null
        val decodeMs = ((System.nanoTime() - decodeStartNs) / 1_000_000L).coerceAtLeast(0L)
        val analyzeStartNs = System.nanoTime()
        var prep: HudGlyphReader.Prepared? = null
        try {
            val prepareStartNs = System.nanoTime()
            prep = if (calibration != null) {
                HudGlyphReader.prepare(
                    frame.gray, frame.width, frame.height,
                    calibration.box, calibration.slots,
                )
            } else {
                HudGlyphReader.prepare(frame.gray, frame.width, frame.height)
            }
            val prepareMs = ((System.nanoTime() - prepareStartNs) / 1_000_000L).coerceAtLeast(0L)
            val opened = prep
            val readStartNs = System.nanoTime()
            val read = opened?.let {
                HudGlyphReader.read(it, glyphs, lapTimeMs, spanMs, clipMs, startMax)
            }
            val readMs = ((System.nanoTime() - readStartNs) / 1_000_000L).coerceAtLeast(0L)
            val bitmapStartNs = System.nanoTime()
            val thumb = scaleThumb(frame.bitmap)
            val crop = cropTimer(frame.bitmap, cropBox)
            val bitmapMs = ((System.nanoTime() - bitmapStartNs) / 1_000_000L).coerceAtLeast(0L)
            val analyzeMs = ((System.nanoTime() - analyzeStartNs) / 1_000_000L).coerceAtLeast(0L)
            if (opened == null || read == null) {
                opened?.close()
                prep = null
                return ProbeOutcome(
                    clipMs, read, thumb, crop, null, opened != null,
                    decodeMs, prepareMs, readMs, bitmapMs, analyzeMs,
                )
            }
            ownedPreps.add(opened)
            prep = null
            return ProbeOutcome(
                clipMs, read, thumb, crop, opened, true,
                decodeMs, prepareMs, readMs, bitmapMs, analyzeMs,
            )
        } finally {
            prep?.close()
            frame.bitmap.recycle()
        }
    }

    private class Frame(
        val gray: IntArray,
        val width: Int,
        val height: Int,
        val bitmap: Bitmap,
    )

    private data class FrameSize(val width: Int, val height: Int)

    private const val THUMB_WIDTH = 320
    private const val THUMB_HEIGHT = 180

    private const val CROP_PAD = 4
    private const val BAND_LIMIT = 1_000_000
    private val FULL_BAND_BOX = HudGlyphReader.Box(-BAND_LIMIT, -BAND_LIMIT, BAND_LIMIT, BAND_LIMIT)

    internal fun probePositions(clipDurationMs: Long, spanMs: Int, count: Int): List<Long> =
        HudSync.probePositions(clipDurationMs, spanMs, count)

    internal fun probeRetryTimes(
        pointMs: Long,
        points: List<Long>,
        keyframes: List<Long>,
        syncOnly: Boolean,
        lapStartMs: Long,
        lapEndMs: Long,
        clipDurationMs: Long,
    ): List<Long> {
        if (clipDurationMs <= 0L) return emptyList()
        val minMs = lapStartMs.coerceAtLeast(0L)
        val maxMs = minOf(lapEndMs, clipDurationMs - 1L)
        if (maxMs < minMs) return emptyList()
        val used = points.toHashSet()
        val out = ArrayList<Long>(MAX_PROBE_RETRIES)
        if (syncOnly) {
            keyframes.asSequence()
                .filter { it in minMs..maxMs && it != pointMs && it !in used }
                .distinct()
                .sortedWith(compareBy<Long> { abs(it - pointMs) }.thenBy { it })
                .take(MAX_PROBE_RETRIES)
                .forEach { out.add(it) }
            return out
        }
        for (offset in longArrayOf(PROBE_RETRY_STEP_MS, -PROBE_RETRY_STEP_MS, PROBE_RETRY_STEP_MS * 2)) {
            if (out.size >= MAX_PROBE_RETRIES) break
            val candidate = (pointMs + offset).coerceIn(minMs, maxMs)
            if (candidate == pointMs || candidate in used || candidate in out) continue
            out.add(candidate)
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

    private suspend fun calibrate(
        pool: Channel<MediaMetadataRetriever>,
        size: FrameSize,
        clipDurationMs: Long,
        keyframes: List<Long>,
    ): MergedCalibration? {
        val syncOnly = keyframes.isNotEmpty()
        val firstPoints = calibrationPoints(FIRST_CALIBRATION_FRACTIONS, clipDurationMs, keyframes)
        val first = calibrationBatch(pool, firstPoints, size, syncOnly)
        if (calibrationsAgree(first)) return mergeCalibration(first)
        val firstSet = firstPoints.toSet()
        val morePoints = calibrationPoints(MORE_CALIBRATION_FRACTIONS, clipDurationMs, keyframes)
            .filter { it !in firstSet }
        val all = ArrayList<HudGlyphReader.Calibration>(first.size + morePoints.size)
        all.addAll(first)
        all.addAll(calibrationBatch(pool, morePoints, size, syncOnly))
        if (all.isEmpty()) {
            return if (syncOnly) calibrate(pool, size, clipDurationMs, emptyList()) else null
        }
        return mergeCalibration(all)
    }

    private fun calibrationPoints(
        fractions: FloatArray,
        clipDurationMs: Long,
        keyframes: List<Long>,
    ): List<Long> {
        val syncOnly = keyframes.isNotEmpty()
        val points = ArrayList<Long>(fractions.size)
        for (fraction in fractions) {
            val target = (fraction * clipDurationMs).roundToLong()
            val clipMs = if (syncOnly) keyframes.minByOrNull { abs(it - target) } else target
            val clamped = clipMs?.coerceIn(0L, (clipDurationMs - 1).coerceAtLeast(0L))
            if (clamped != null && clamped !in points) points.add(clamped)
        }
        return points
    }

    private suspend fun calibrationBatch(
        pool: Channel<MediaMetadataRetriever>,
        points: List<Long>,
        size: FrameSize,
        syncOnly: Boolean,
    ): List<HudGlyphReader.Calibration> = coroutineScope {
        val tasks = points.map { clipMs ->
            async {
                val worker = pool.receive()
                try {
                    val frame = decodeFrame(worker, clipMs, size, syncOnly)
                    if (frame == null) {
                        null
                    } else {
                        try {
                            HudGlyphReader.calibrate(frame.gray, frame.width, frame.height)
                        } finally {
                            frame.bitmap.recycle()
                        }
                    }
                } finally {
                    pool.trySend(worker)
                }
            }
        }
        val candidates = ArrayList<HudGlyphReader.Calibration>(tasks.size)
        for (task in tasks) {
            task.await()?.let { candidates.add(it) }
        }
        candidates
    }

    internal fun calibrationsAgree(candidates: List<HudGlyphReader.Calibration>): Boolean {
        if (candidates.size < 3) return false
        fun within(values: List<Int>): Boolean = values.max() - values.min() <= CALIBRATION_TOLERANCE
        if (!within(candidates.map { it.box.x0 })) return false
        if (!within(candidates.map { it.box.y0 })) return false
        if (!within(candidates.map { it.box.x1 })) return false
        if (!within(candidates.map { it.box.y1 })) return false
        for (slot in 0 until HudGlyphReader.TIMER_CELLS) {
            if (!within(candidates.map { it.slots[slot].x0 })) return false
            if (!within(candidates.map { it.slots[slot].x1 })) return false
        }
        return true
    }

    internal fun initialProbeIndices(
        count: Int,
        initial: Int = INITIAL_PROBES,
    ): List<Int> {
        if (count <= initial || initial <= 1) return (0 until count).toList()
        return (0 until initial).map { index -> index * (count - 1) / (initial - 1) }
    }

    internal fun mergeCalibration(candidates: List<HudGlyphReader.Calibration>): MergedCalibration {
        val first = candidates.first()
        if (candidates.size == 1) return MergedCalibration(first, first.box)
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
        val cropBox = HudGlyphReader.Box(
            candidates.minOf { it.box.x0 },
            candidates.minOf { it.box.y0 },
            candidates.maxOf { it.box.x1 },
            candidates.maxOf { it.box.y1 },
        )
        return MergedCalibration(HudGlyphReader.Calibration(box, slots), cropBox)
    }

    internal fun cropBoxFor(calibrated: MergedCalibration?): HudGlyphReader.Box =
        calibrated?.cropBox ?: FULL_BAND_BOX

    private fun median(values: List<Int>): Int = values.sorted()[values.size / 2]

    private fun decodeFrame(
        retriever: MediaMetadataRetriever,
        clipMs: Long,
        size: FrameSize,
        syncOnly: Boolean,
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
        val pixels = IntArray(w * h)
        bitmap.getPixels(pixels, 0, w, 0, 0, w, h)
        val gray = IntArray(w * h)
        for (i in pixels.indices) {
            val p = pixels[i]
            val r = (p shr 16) and 0xFF
            val g = (p shr 8) and 0xFF
            val b = p and 0xFF
            gray[i] = (r * 299 + g * 587 + b * 114) / 1_000
        }
        return Frame(gray, w, h, bitmap)
    }

    private fun cropTimer(bitmap: Bitmap, box: HudGlyphReader.Box): Bitmap? {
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
