package io.github.jlai403.lapcraft.app.service

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class CapturePhaseTest {
    @Test
    fun waitingCarriesItsBudget() {
        val phase = CapturePhase.parse("waiting:240")
        assertEquals(CapturePhase(CapturePhase.Kind.Waiting, 240), phase)
    }

    @Test
    fun waitingCarriesItsMessage() {
        val phase = CapturePhase.parse("waiting:240:Share the 1:54.821 clip in the PS App")
        assertEquals("Share the 1:54.821 clip in the PS App", phase?.message)
    }

    @Test
    fun runningHasNoBudget() {
        assertEquals(CapturePhase(CapturePhase.Kind.Running), CapturePhase.parse("running"))
    }

    @Test
    fun noMessageIsNull() {
        assertNull(CapturePhase.parse("running")?.message)
        assertNull(CapturePhase.parse("waiting:240")?.message)
    }

    @Test
    fun failedParses() {
        assertEquals(CapturePhase(CapturePhase.Kind.Failed), CapturePhase.parse("failed"))
    }

    @Test
    fun offIsIdle() {
        assertNull(CapturePhase.parse("off"))
        assertNull(CapturePhase.parse(""))
        assertNull(CapturePhase.parse(null))
    }

    @Test
    fun unknownPhaseIsIdle() {
        assertNull(CapturePhase.parse("dancing:5"))
    }

    @Test
    fun negativeBudgetClampsToZero() {
        assertEquals(0, CapturePhase.parse("waiting:-5")?.budgetSeconds)
    }

    @Test
    fun unreadableBudgetFallsBackToZero() {
        assertEquals(0, CapturePhase.parse("waiting:soon")?.budgetSeconds)
    }
}
