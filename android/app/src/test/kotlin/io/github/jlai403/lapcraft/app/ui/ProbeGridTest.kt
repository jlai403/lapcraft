package io.github.jlai403.lapcraft.app.ui

import android.app.Application
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import io.github.jlai403.lapcraft.app.replay.HudProbe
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

    @Test
    fun `every probe shows its clip time`() {
        val probes = listOf(1_000L, 2_000L, 3_000L, 4_000L).map {
            HudProbe(clipMs = it, timerMs = null, thumb = null)
        }
        compose.setContent {
            LapCraftTheme {
                ProbeGrid(probes)
            }
        }
        compose.onNodeWithText("0:01.000").assertExists()
        compose.onNodeWithText("0:02.000").assertExists()
        compose.onNodeWithText("0:03.000").assertExists()
        compose.onNodeWithText("0:04.000").assertExists()
    }
}
