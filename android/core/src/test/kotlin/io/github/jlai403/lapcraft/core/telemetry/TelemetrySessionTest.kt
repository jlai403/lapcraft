package io.github.jlai403.lapcraft.core.telemetry

import io.github.jlai403.lapcraft.core.capture.CaptureState
import io.github.jlai403.lapcraft.core.capture.LapSink
import io.github.jlai403.lapcraft.core.lap.CurrentLap
import io.github.jlai403.lapcraft.core.lap.LapBoundary
import io.github.jlai403.lapcraft.core.model.Sample
import io.github.jlai403.lapcraft.core.protocol.Gt7PacketFormat
import io.github.jlai403.lapcraft.core.protocol.TestPacketFactory
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class TelemetrySessionTest {
    private class RecordingSink : LapSink {
        val saved = mutableListOf<Pair<LapBoundary, List<Sample>>>()

        override fun save(boundary: LapBoundary, samples: List<Sample>): String {
            saved += boundary to samples
            return "s1"
        }
    }

    private fun packet(lapCount: Int, packetId: Int, lastLapTimeMs: Int = 0) =
        TestPacketFactory.packet(
            format = Gt7PacketFormat.A,
            lapCount = lapCount,
            lastLapTimeMs = lastLapTimeMs,
            packetId = packetId,
        )

    @Test
    fun `decodes datagrams and tracks lap boundaries and stats`() {
        val session = TelemetrySession(sink = RecordingSink())
        val first = session.feed(packet(lapCount = 1, packetId = 1), 0L)
        assertTrue(first is TelemetryFeedResult.Success)
        assertTrue(session.currentLap is CurrentLap.MidLap)
        val second = session.feed(packet(lapCount = 2, packetId = 2, lastLapTimeMs = 90_000), 90_000_000_000L)
        assertTrue(second is TelemetryFeedResult.Success)
        val boundary = (second as TelemetryFeedResult.Success).boundary
        assertEquals(1, boundary?.lapNumber)
        assertEquals(90_000, boundary?.lapTimeMs)
        assertTrue(session.currentLap is CurrentLap.FromLine)
        assertEquals(2L, session.acceptedPackets)
        assertEquals(0L, session.decodeErrors)
        assertEquals(1.0, session.packetsPerSecond(90_000_000_000L), 0.001)
        session.close()
    }

    @Test
    fun `capture saves the requested lap with buffered samples`() {
        val sink = RecordingSink()
        val session = TelemetrySession(sink)
        session.feed(packet(lapCount = 1, packetId = 1), 0L)
        session.feed(packet(lapCount = 2, packetId = 2, lastLapTimeMs = 90_000), 90_000_000_000L)
        val start = (session.currentLap as CurrentLap.FromLine).startNanos
        session.requestCapture(start)
        assertEquals(CaptureState.Capturing, session.capture.value)
        val third = session.feed(packet(lapCount = 3, packetId = 3, lastLapTimeMs = 90_000), 180_000_000_000L)
        val boundary = (third as TelemetryFeedResult.Success).boundary!!
        session.onBoundary(boundary)
        assertEquals(1, sink.saved.size)
        assertEquals(2, sink.saved.single().second.size)
        assertEquals(CaptureState.Saved(io.github.jlai403.lapcraft.core.session.LapId("s1"), 90_000), session.capture.value)
        session.close()
    }

    @Test
    fun `capture rejects a boundary whose start was not requested`() {
        val sink = RecordingSink()
        val session = TelemetrySession(sink)
        session.requestCapture(0L)
        session.feed(packet(lapCount = 1, packetId = 1), 1_000_000_000L)
        val second = session.feed(packet(lapCount = 2, packetId = 2, lastLapTimeMs = 59_000), 60_000_000_000L)
        val boundary = (second as TelemetryFeedResult.Success).boundary!!
        session.onBoundary(boundary)
        assertTrue(sink.saved.isEmpty())
        assertTrue(session.capture.value is CaptureState.Rejected)
        session.close()
    }

    @Test
    fun `invalid datagrams update decode errors and failure text`() {
        val session = TelemetrySession(RecordingSink())
        val result = session.feed(ByteArray(123), 1L)
        assertTrue(result is TelemetryFeedResult.Invalid)
        assertEquals(1L, session.decodeErrors)
        assertEquals(0L, session.acceptedPackets)
        assertEquals("123 unsupported-size:123", session.lastFailure())
        session.close()
    }

    @Test
    fun `cancel and disconnect reset capture state`() {
        val sink = RecordingSink()
        val session = TelemetrySession(sink)
        session.requestCapture(1_000_000_000L)
        session.cancelCapture()
        assertEquals(CaptureState.Idle, session.capture.value)
        session.requestCapture(1_000_000_000L)
        session.onDisconnect()
        assertEquals(CaptureState.Idle, session.capture.value)
        assertFalse(sink.saved.isNotEmpty())
        session.close()
    }
}
