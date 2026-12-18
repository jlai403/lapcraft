package io.github.jlai403.lapcraft.app.replay

import android.media.MediaExtractor
import android.media.MediaFormat
import io.github.jlai403.lapcraft.core.clip.FrameTimeline
import java.io.File

fun readFrameTimes(file: File): FrameTimeline? {
    val extractor = MediaExtractor()
    return try {
        val videoIndex = extractor.openVideoTrack(file)
        if (videoIndex < 0) return null
        extractor.selectTrack(videoIndex)
        val times = ArrayList<Long>()
        while (true) {
            val time = extractor.sampleTime
            if (time < 0) break
            times.add(time)
            if (!extractor.advance()) break
        }
        FrameTimeline.of(times.toLongArray())
    } catch (_: Exception) {
        null
    } finally {
        runCatching { extractor.release() }
    }
}

fun readKeyframeTimes(file: File): List<Long> {
    val extractor = MediaExtractor()
    return try {
        val videoIndex = extractor.openVideoTrack(file)
        if (videoIndex < 0) return emptyList()
        extractor.selectTrack(videoIndex)
        val times = ArrayList<Long>()
        while (true) {
            val time = extractor.sampleTime
            if (time < 0) break
            if (extractor.sampleFlags and MediaExtractor.SAMPLE_FLAG_SYNC != 0) {
                times.add(time / 1_000)
            }
            if (!extractor.advance()) break
        }
        times
    } catch (_: Exception) {
        emptyList()
    } finally {
        runCatching { extractor.release() }
    }
}

private fun MediaExtractor.openVideoTrack(file: File): Int {
    setDataSource(file.absolutePath)
    for (i in 0 until trackCount) {
        val mime = getTrackFormat(i).getString(MediaFormat.KEY_MIME).orEmpty()
        if (mime.startsWith("video/")) return i
    }
    return -1
}
