package io.github.jlai403.lapcraft.app.ui

import android.app.Application
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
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
class ProbeViewTest {
    @get:Rule
    val compose = createComposeRule()

    @Test
    fun `the reading state explains the scan`() {
        val probes = List(3) { HudProbe(clipMs = it * 1_000L, timerMs = null, thumb = null) }
        compose.setContent {
            LapCraftTheme { ReadingBody(probes = probes, progress = 40) }
        }
        compose.onNodeWithText(
            "Reading the HUD timer on each frame to find where the lap starts and ends.",
        ).assertExists()
        compose.onNodeWithText("Reading the lap timer… 3 of 20").assertExists()
        compose.onNodeWithText("40%").assertExists()
    }

    @Test
    fun `the pager shows both arrows and disables the ends`() {
        val probes = List(4) { HudProbe(clipMs = it * 1_000L, timerMs = 400 + it, thumb = null) }
        compose.setContent {
            LapCraftTheme {
                ProbeViewer(
                    probes = probes,
                    startIndex = 0,
                    lapTimeMs = 90_000,
                    spanMs = 90_000,
                    decode = { null },
                    onClose = {},
                )
            }
        }
        compose.onNodeWithContentDescription("Previous frame")
            .assertExists()
            .assertIsNotEnabled()
        compose.onNodeWithContentDescription("Next frame")
            .assertExists()
            .assertIsEnabled()
    }

    @Test
    fun `a probe page captions the HUD read and the implied start`() {
        val probe = HudProbe(clipMs = 1_000, timerMs = 412, thumb = null, timerCrop = null)
        compose.setContent {
            LapCraftTheme {
                ProbePage(
                    probe = probe,
                    lapTimeMs = 90_000,
                    spanMs = 90_000,
                    decode = { null },
                )
            }
        }
        compose.onNodeWithText("HUD 0:00.412").assertExists()
        compose.onNodeWithText("Clip 0:01.000 · Start 0:00.588").assertExists()
        compose.onNodeWithText("score 0.00 · margin 0.00").assertExists()
    }

    @Test
    fun `the probe readout is centered under the timer crop`() {
        val probe = HudProbe(
            clipMs = 1_000,
            timerMs = 412,
            thumb = null,
            timerCrop = null,
            score = 0.83f,
            margin = 0.12f,
        )
        compose.setContent {
            LapCraftTheme {
                ProbePage(
                    probe = probe,
                    lapTimeMs = 90_000,
                    spanMs = 90_000,
                    decode = { null },
                )
            }
        }
        val root = compose.onRoot().fetchSemanticsNode().boundsInRoot

        listOf(
            "HUD 0:00.412",
            "Clip 0:01.000 · Start 0:00.588",
            "score 0.83 · margin 0.12",
            "Higher score is a closer digit match. Higher margin is a bigger gap to the next closest time.",
        ).forEach { label ->
            val node = compose.onNodeWithText(label).fetchSemanticsNode().boundsInRoot
            assertEquals(label, root.center.x, node.center.x, 1f)
        }
    }

    @Test
    fun `a probe without a read says so`() {
        val probe = HudProbe(clipMs = 2_000, timerMs = null, thumb = null)
        compose.setContent {
            LapCraftTheme {
                ProbePage(probe = probe, lapTimeMs = 90_000, spanMs = 90_000, decode = { null })
            }
        }
        compose.onNodeWithText("HUD -").assertExists()
        compose.onNodeWithText("No timer read on this frame.").assertExists()
    }
}
