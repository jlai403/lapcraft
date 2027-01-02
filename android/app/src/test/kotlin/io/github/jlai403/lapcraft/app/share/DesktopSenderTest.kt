package io.github.jlai403.lapcraft.app.share

import android.app.Application
import android.net.Uri
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.InputStream
import java.net.ServerSocket
import java.util.concurrent.atomic.AtomicReference
import kotlin.concurrent.thread

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class DesktopSenderTest {
    @Test
    fun `accepts desktop receive links and rejects other links`() {
        assertEquals(
            "http://192.168.1.20:47321/receive/token-123",
            DesktopSender.normalizeLink("  http://192.168.1.20:47321/receive/token-123  "),
        )
        assertEquals(
            "https://laptop.local:47321/receive/abc",
            DesktopSender.normalizeLink("https://laptop.local:47321/receive/abc"),
        )
        assertNull(DesktopSender.normalizeLink(""))
        assertNull(DesktopSender.normalizeLink("192.168.1.20:47321/receive/token"))
        assertNull(DesktopSender.normalizeLink("http://192.168.1.20:47321/pair/token"))
        assertNull(DesktopSender.normalizeLink("http://192.168.1.20:47321/receive/"))
        assertNull(DesktopSender.normalizeLink("http://192.168.1.20:47321/receive/a/b"))
        assertNull(DesktopSender.normalizeLink("ftp://192.168.1.20/receive/token"))
    }

    @Test
    fun `maps desktop errors to plain messages`() {
        assertEquals(
            "The desktop link is not valid. Copy a new link from Set up iPhone.",
            DesktopSender.errorMessage(401),
        )
        assertEquals(
            "The computer only accepts clips from the same Wi-Fi.",
            DesktopSender.errorMessage(403),
        )
        assertEquals(
            "The computer rejected the clip because it is too large.",
            DesktopSender.errorMessage(413),
        )
        assertEquals(
            "The computer could not read this clip as a video.",
            DesktopSender.errorMessage(422),
        )
        assertEquals("Could not send the clip (HTTP 500).", DesktopSender.errorMessage(500))
    }

    @Test
    fun `uploads the raw clip with PUT`() {
        val body = "video-bytes".toByteArray()
        val method = AtomicReference("")
        val path = AtomicReference("")
        val contentType = AtomicReference("")
        val received = AtomicReference<ByteArray>()
        val server = ServerSocket(0)
        val worker = serveOnce(
            server = server,
            status = "200 OK",
            responseBody = "{\"ok\":true}",
            onRequest = { request ->
                method.set(request.method)
                path.set(request.path)
                contentType.set(request.headers["content-type"].orEmpty())
                received.set(request.body)
            },
        )
        val file = File.createTempFile("desktop-send", ".mp4").apply { writeBytes(body) }
        try {
            val result = DesktopSender.uploadFile(
                file,
                "http://127.0.0.1:${server.localPort}/receive/token-123",
            )
            worker.join(2_000)
            assertTrue(result.isSuccess)
            assertEquals("PUT", method.get())
            assertEquals("/receive/token-123", path.get())
            assertEquals("video/mp4", contentType.get())
            assertArrayEquals(body, received.get())
        } finally {
            file.delete()
            server.close()
        }
    }

    @Test
    fun `reports the desktop rejection message`() {
        val server = ServerSocket(0)
        val worker = serveOnce(
            server = server,
            status = "422 Unprocessable Content",
            responseBody = "Not a readable video",
        )
        val file = File.createTempFile("desktop-reject", ".mp4").apply { writeBytes("bad".toByteArray()) }
        try {
            val result = DesktopSender.uploadFile(
                file,
                "http://127.0.0.1:${server.localPort}/receive/token-123",
            )
            worker.join(2_000)
            assertTrue(result.isFailure)
            assertEquals(
                "The computer could not read this clip as a video.",
                result.exceptionOrNull()?.message,
            )
        } finally {
            file.delete()
            server.close()
        }
    }

    @Test
    fun `send copies and uploads the shared clip`() {
        val context = ApplicationProvider.getApplicationContext<Application>()
        val source = File.createTempFile("shared-clip", ".mp4").apply { writeBytes("shared-video".toByteArray()) }
        val received = AtomicReference<ByteArray>()
        val server = ServerSocket(0)
        val worker = serveOnce(
            server = server,
            status = "200 OK",
            responseBody = "{\"ok\":true}",
            onRequest = { received.set(it.body) },
        )
        try {
            val result = DesktopSender.send(
                context,
                Uri.fromFile(source),
                "http://127.0.0.1:${server.localPort}/receive/token-123",
            )
            worker.join(2_000)
            assertTrue(result.isSuccess)
            assertArrayEquals("shared-video".toByteArray(), received.get())
        } finally {
            source.delete()
            server.close()
        }
    }

    private data class RecordedRequest(
        val method: String,
        val path: String,
        val headers: Map<String, String>,
        val body: ByteArray,
    )

    private fun serveOnce(
        server: ServerSocket,
        status: String,
        responseBody: String,
        onRequest: (RecordedRequest) -> Unit = {},
    ): Thread = thread(start = true) {
        server.accept().use { socket ->
            val input = socket.getInputStream()
            val head = readHead(input)
            val lines = head.split("\r\n").filter { it.isNotEmpty() }
            val requestLine = lines.first().split(" ")
            val headers = lines.drop(1).associate { line ->
                line.substringBefore(':').trim().lowercase() to line.substringAfter(':').trim()
            }
            val length = headers["content-length"]?.toIntOrNull() ?: 0
            val body = ByteArray(length)
            var read = 0
            while (read < length) {
                val count = input.read(body, read, length - read)
                if (count < 0) break
                read += count
            }
            onRequest(RecordedRequest(requestLine[0], requestLine[1], headers, body.copyOf(read)))
            val response = "HTTP/1.1 $status\r\nContent-Length: ${responseBody.length}\r\nConnection: close\r\n\r\n$responseBody"
            socket.getOutputStream().use { output ->
                output.write(response.toByteArray())
                output.flush()
            }
        }
    }

    private fun readHead(input: InputStream): String {
        val bytes = ByteArrayOutputStream()
        var last = 0
        while (true) {
            val byte = input.read()
            if (byte < 0) break
            bytes.write(byte)
            last = (last shl 8) or byte
            if (last == 0x0d0a0d0a) break
        }
        return bytes.toString("US-ASCII")
    }
}
