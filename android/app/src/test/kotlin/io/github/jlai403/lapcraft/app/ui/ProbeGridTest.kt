package io.github.jlai403.lapcraft.app.ui

import android.app.Application
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import io.github.jlai403.lapcraft.app.replay.HudProbe
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class ProbeGridTest {
    @get:Rule
    val compose = createComposeRule()

    private val probes = listOf(
        HudProbe(clipMs = 1_000, timerMs = 412, thumb = null),
        HudProbe(clipMs = 2_000, timerMs = 496, thumb = null),
        HudProbe(clipMs = 3_000, timerMs = null, thumb = null),
        HudProbe(clipMs = 4_000, timerMs = 664, thumb = null),
    )

    @Test
    fun `every probe shows its HUD read and clip time`() {
        compose.setContent {
            LapCraftTheme { ProbeGrid(probes) }
        }
        compose.onNodeWithText("0:00.412").assertExists()
        compose.onNodeWithText("0:01.000").assertExists()
        compose.onNodeWithText("-").assertExists()
        compose.onNodeWithText("0:04.000").assertExists()
    }

    @Test
    fun `a probe opens at its own place`() {
        var opened = -1
        compose.setContent {
            LapCraftTheme { ProbeGrid(probes, onOpen = { opened = it }) }
        }
        compose.onNodeWithTag("probe-3").performClick()
        assertEquals(3, opened)
    }
}
