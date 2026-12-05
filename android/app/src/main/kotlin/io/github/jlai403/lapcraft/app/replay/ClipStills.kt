package io.github.jlai403.lapcraft.app.replay

import android.graphics.Bitmap
import android.media.MediaMetadataRetriever
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.withContext
import java.io.Closeable
import java.io.File
import java.util.concurrent.Executors

/**
 * Single frames from a clip for the sync screen's start and end pictures.
 *
 * One retriever is opened per clip and every decode runs on one lane: the retriever is not
 * thread-safe, and the screen asks for two frames on each change.
 */
class ClipStills(file: File) : Closeable {
    private val executor = Executors.newSingleThreadExecutor { Thread(it, "clip-stills") }
    private val lane: CoroutineDispatcher = executor.asCoroutineDispatcher()

    private val retriever: MediaMetadataRetriever? = runCatching {
        MediaMetadataRetriever().apply { setDataSource(file.absolutePath) }
    }.getOrNull()

    suspend fun frame(ms: Long, width: Int, height: Int): Bitmap? = withContext(lane) {
        val source = retriever ?: return@withContext null
        runCatching {
            source.getScaledFrameAtTime(
                ms.coerceAtLeast(0L) * 1_000,
                MediaMetadataRetriever.OPTION_CLOSEST,
                width.coerceAtLeast(1),
                height.coerceAtLeast(1),
            )
        }.getOrNull()
    }

    override fun close() {
        retriever?.let { runCatching { it.release() } }
        runCatching { executor.shutdown() }
    }
}
