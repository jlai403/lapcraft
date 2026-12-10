package io.github.jlai403.lapcraft.app.ui

import android.app.Application
import android.content.Context
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.assertWidthIsEqualTo
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.assertWidthIsAtLeast
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ApplicationProvider
import io.github.jlai403.lapcraft.app.settings.SettingsStore
import io.github.jlai403.lapcraft.core.clip.TrackProgress
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.tire.TyreCompound
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class, qualifiers = "w800dp-h360dp-land")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class LapCompareScreenTest {
    @get:Rule
    val compose = createComposeRule()

    private val context: Context get() = ApplicationProvider.getApplicationContext()

    @Before
    fun resetSettings() {
        SettingsStore(context).telemetryHud = true
    }

    private fun installLaps(referenceClip: Boolean = true) {
        SessionFixtures.install(
            context,
            SessionFixtures.session(id = "primary", lapTimesMs = listOf(90_000)),
        )
        SessionFixtures.install(
            context,
            SessionFixtures.session(
                id = "reference",
                lapTimesMs = listOf(92_000),
                withReplay = referenceClip,
            ),
        )
    }

    private fun setCompareScreen(onAddClip: (LapId) -> Unit = { _ -> }) {
        compose.setContent {
            LapCraftTheme {
                LapCompareScreen(
                    primaryLapId = LapId("primary"),
                    referenceLapId = LapId("reference"),
                    onBack = {},
                    onAddClip = onAddClip,
                )
            }
        }
    }

    @Test
    fun `the video tab shows both panes with a hud and a readout`() {
        installLaps()
        setCompareScreen()

        waitForPanes()
        compose.onNodeWithTag("compare-cursor-primary").assertExists()
        compose.onNodeWithTag("compare-cursor-reference").assertExists()
        assertEquals(2, compose.onAllNodesWithTag("telemetry-hud").fetchSemanticsNodes().size)
        assertEquals(2, compose.onAllNodesWithTag("compare-readout").fetchSemanticsNodes().size)
        compose.onNodeWithText("\u00b15 s").assertDoesNotExist()
        compose.onNodeWithTag("compare-delta").assertExists()
        compose.onNodeWithText("1:30.000").assertExists()
        compose.onNodeWithText("1:32.000").assertExists()
    }

    @Test
    fun `the HUD switch hides only the hud`() {
        SettingsStore(context).telemetryHud = false
        installLaps()
        setCompareScreen()

        waitForPanes()
        assertEquals(0, compose.onAllNodesWithTag("telemetry-hud").fetchSemanticsNodes().size)
        assertEquals(2, compose.onAllNodesWithTag("compare-readout").fetchSemanticsNodes().size)
    }

    @Test
    fun `the telemetry tab shows the per-metric charts`() {
        installLaps()
        setCompareScreen()

        waitForPanes()
        compose.onNodeWithTag("compare-tab-telemetry").performClick()

        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithText("\u00b15 s").fetchSemanticsNodes().isNotEmpty()
        }
        listOf("BRK", "THR", "SPD", "RPM", "GEAR").forEach { label ->
            compose.onNodeWithText(label).assertExists()
        }
        compose.onNodeWithText("lap 1").assertExists()
        compose.onNodeWithText("lap 2 (reference)").assertExists()
        compose.onNodeWithTag("compare-map-pane").assertWidthIsEqualTo(COMPARE_MAP_PANE_WIDTH)
        compose.onNodeWithTag("compare-charts").assertExists()
        assertEquals(0, compose.onAllNodesWithTag("compare-readout").fetchSemanticsNodes().size)
    }

    @Test
    fun `a lap without a clip offers to add one`() {
        installLaps(referenceClip = false)
        var added: Pair<String, Int>? = null
        setCompareScreen { id -> added = id.toString() to 1 }

        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithText("No clip yet").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithTag("compare-add-clip-reference").performClick()

        assertEquals("reference" to 1, added)
    }

    @Test
    @Config(qualifiers = "w360dp-h640dp-port")
    fun `portrait stacks the clips above the reference`() {
        installLaps()
        setCompareScreen()

        waitForPanes()
        compose.onNodeWithTag("compare-rotate").assertDoesNotExist()
        compose.onNodeWithTag("compare-delta").assertExists()
        val primary = compose.onNodeWithTag("compare-cursor-primary")
            .fetchSemanticsNode().boundsInRoot
        val reference = compose.onNodeWithTag("compare-cursor-reference")
            .fetchSemanticsNode().boundsInRoot
        assertTrue(primary.bottom <= reference.top)
        assertTrue(primary.width > primary.height)
    }

    @Test
    @Config(qualifiers = "w360dp-h640dp-port")
    fun `portrait puts the map above full width charts`() {
        installLaps()
        setCompareScreen()

        waitForPanes()
        compose.onNodeWithTag("compare-tab-telemetry").performClick()

        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithText("\u00b15 s").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithTag("compare-map-pane").assertWidthIsEqualTo(336.dp)
        val map = compose.onNodeWithTag("compare-map-pane")
            .fetchSemanticsNode().boundsInRoot
        val charts = compose.onNodeWithTag("compare-charts")
            .fetchSemanticsNode().boundsInRoot
        assertTrue(map.bottom <= charts.top)
    }

    @Test
    fun `stepping the primary moves the reference cursor`() {
        installLaps()
        setCompareScreen()

        waitForPanes()
        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithTag("frame-forward").fetchSemanticsNodes()
                .any { !it.config.contains(SemanticsProperties.Disabled) }
        }
        val before = referenceCursorText()
        compose.onNodeWithTag("frame-forward").performClick()

        compose.waitUntil(TIMEOUT) { referenceCursorText() != before }
        assertNotEquals(before, referenceCursorText())
    }

    @Test
    fun `the reference cursor is interpolated from track progress`() {
        val primary = TrackProgress.table(lineSamples(lapTimeMs = 1_000), 0)
        val reference = TrackProgress.table(lineSamples(lapTimeMs = 2_000), 0)
        assertNotNull(primary)
        assertNotNull(reference)

        assertEquals(0, referenceCursor(primary, 0, reference, 2_000))
        assertEquals(1_000, referenceCursor(primary, 500, reference, 2_000))
        assertEquals(2_000, referenceCursor(primary, 1_000, reference, 2_000))
    }

    @Test
    fun `the reference cursor follows the place on track, not its own distance`() {
        val primary = lineSamples(lapTimeMs = 1_000)
        val detour = listOf(0f to 0f, 5f to 20f, 10f to 0f)
        val straight = (2..10).map { it * 10f to 0f }
        val reference = (detour + straight).mapIndexed { index, (x, z) ->
            SessionFixtures.sample(timeNanos = index * 100_000_000L, x = x, z = z)
        }
        val primaryTable = TrackProgress.table(primary, 0)
        val referenceTable = TrackProgress.table(reference, 0)
        assertNotNull(primaryTable)
        assertNotNull(referenceTable)
        val alignment = TrackProgress.align(primary, reference, 0)
        assertNotNull(alignment)

        val aligned = referenceCursor(primaryTable, 500, referenceTable, 1_000, alignment)
        val ownDistance = referenceCursor(primaryTable, 500, referenceTable, 1_000)

        assertEquals(600f, aligned.toFloat(), 60f)
        assertTrue(
            "ownDistance=$ownDistance aligned=$aligned",
            kotlin.math.abs(ownDistance - aligned) >= 30,
        )
    }

    private fun waitForPanes() {
        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithTag("compare-readout").fetchSemanticsNodes().size == 2
        }
    }

    private fun referenceCursorText(): String =
        compose.onNodeWithTag("compare-cursor-reference")
            .fetchSemanticsNode()
            .config[SemanticsProperties.StateDescription]

    private fun lineSamples(lapTimeMs: Int): List<io.github.jlai403.lapcraft.core.model.Sample> =
        (0..10).map { step ->
            SessionFixtures.sample(
                timeNanos = lapTimeMs.toLong() * step / 10 * 1_000_000L,
                x = step * 10f,
                z = 0f,
            )
        }

    @Test
    fun `displayedFrameUs ignores a stale frame on the telemetry tab`() {
        assertEquals(5_000_000L, displayedFrameUs(false, null, 9_000_000L, 5_000L))
        assertEquals(9_000_000L, displayedFrameUs(true, null, 9_000_000L, 5_000L))
        assertEquals(3_000_000L, displayedFrameUs(true, 3_000L, 9_000_000L, 5_000L))
        assertEquals(5_000_000L, displayedFrameUs(false, null, -1L, 5_000L))
    }

    @Test
    fun `each lap's setup sits beside its tyre in the speed row`() {
        SessionFixtures.install(
            context,
            SessionFixtures.session(
                id = "primary",
                lapTimesMs = listOf(90_000),
                tyre = TyreCompound.RACING_SOFT,
                tcs = 2,
                brakeBalance = 1,
            ),
        )
        SessionFixtures.install(
            context,
            SessionFixtures.session(
                id = "reference",
                lapTimesMs = listOf(92_000),
                tyre = TyreCompound.RACING_MEDIUM,
                tcs = 1,
                brakeBalance = 0,
            ),
        )
        setCompareScreen()

        waitForPanes()
        compose.onNodeWithTag("compare-tab-telemetry").performClick()
        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithText("\u00b15 s").fetchSemanticsNodes().isNotEmpty()
        }

        assertEquals(1, compose.onAllNodesWithText("TCS 2 · BB +1").fetchSemanticsNodes().size)
        assertEquals(1, compose.onAllNodesWithText("TCS 1 · BB 0").fetchSemanticsNodes().size)
    }

    private companion object {
        const val TIMEOUT = 10_000L
    }

    @Test
    fun `telemetry tab stays single line at large font scale`() {
        compose.setContent {
            androidx.compose.runtime.CompositionLocalProvider(
                LocalDensity provides Density(1f, fontScale = 1.3f),
            ) {
                LapCraftTheme {
                    androidx.compose.foundation.layout.Row(
                        modifier = androidx.compose.ui.Modifier.fillMaxWidth(),
                    ) {
                        CompareChrome(
                            deltaMs = 1234,
                            tab = 1,
                            onTabChange = {},
                            onBack = {},
                            portrait = false,
                        )
                    }
                }
            }
        }
        compose.onNodeWithTag("compare-tab-telemetry")
            .assertExists()
            .assertWidthIsAtLeast(96.dp)
            .assertTextEquals("Telemetry")
    }

}
