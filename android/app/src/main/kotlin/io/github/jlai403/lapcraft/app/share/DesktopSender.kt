package io.github.jlai403.lapcraft.app.share

import android.content.Context
import android.net.Uri
import io.github.jlai403.lapcraft.app.replay.ReplayStore
import java.io.File
import java.net.HttpURLConnection
import java.net.URI
import java.net.URL

object DesktopSender {
    fun normalizeLink(raw: String): String? {
        val trimmed = raw.trim()
        if (trimmed.isEmpty()) return null
        val uri = runCatching { URI(trimmed) }.getOrNull() ?: return null
        val scheme = uri.scheme?.lowercase()
        if (scheme != "http" && scheme != "https") return null
        if (uri.host.isNullOrBlank()) return null
        val path = uri.path.orEmpty()
        if (!path.startsWith("/receive/")) return null
        val token = path.removePrefix("/receive/")
        if (token.isBlank() || token.contains('/')) return null
        return trimmed
    }

    fun send(context: Context, uri: Uri, rawLink: String): Result<Unit> {
        val link = normalizeLink(rawLink)
            ?: return Result.failure(IllegalArgumentException("Paste the Shortcut link from the computer."))
        val temp = File(context.cacheDir, "desktop-send-${System.nanoTime()}.mp4")
        return try {
            if (!ReplayStore.copy(context, uri, temp)) {
                Result.failure(IllegalStateException("Could not read the shared clip."))
            } else {
                uploadFile(temp, link)
            }
        } finally {
            temp.delete()
        }
    }

    internal fun uploadFile(file: File, link: String): Result<Unit> {
        var connection: HttpURLConnection? = null
        return try {
            connection = (URL(link).openConnection() as HttpURLConnection).apply {
                requestMethod = "PUT"
                doOutput = true
                connectTimeout = 10_000
                readTimeout = 120_000
                instanceFollowRedirects = false
                setRequestProperty("Content-Type", "video/mp4")
                setFixedLengthStreamingMode(file.length())
            }
            connection.outputStream.use { output ->
                file.inputStream().use { input -> input.copyTo(output) }
            }
            val code = connection.responseCode
            if (code in 200..299) {
                Result.success(Unit)
            } else {
                val detail = runCatching {
                    (connection.errorStream ?: connection.inputStream)
                        ?.bufferedReader()
                        ?.use { it.readText() }
                        ?.take(512)
                }.getOrNull()
                Result.failure(IllegalStateException(errorMessage(code, detail)))
            }
        } catch (_: Exception) {
            Result.failure(
                IllegalStateException(
                    "Could not reach the computer. Check the Wi-Fi and that phone transfer is on.",
                ),
            )
        } finally {
            connection?.disconnect()
        }
    }

    internal fun errorMessage(code: Int, detail: String? = null): String = when (code) {
        400 -> if (detail?.contains("incomplete", ignoreCase = true) == true) {
            "The upload stopped before it finished. Try sending the clip again."
        } else {
            "The computer rejected the clip."
        }
        401, 404 -> "The desktop link is not valid. Copy a new link from Set up iPhone."
        403 -> "The computer only accepts clips from the same Wi-Fi."
        411 -> "The computer could not read the clip length."
        413 -> "The computer rejected the clip because it is too large."
        422 -> "The computer could not read this clip as a video."
        else -> "Could not send the clip (HTTP $code)."
    }
}
