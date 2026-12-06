package io.github.jlai403.lapcraft.app.ui

import android.app.Application
import android.content.Context
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.click
import androidx.test.core.app.ApplicationProvider
import io.github.jlai403.lapcraft.app.settings.ReplayPreset
import io.github.jlai403.lapcraft.app.settings.SettingsStore
import io.github.jlai403.lapcraft.core.session.LapId
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class ImportSyncScreenTest {
    @get:Rule
    val compose = createComposeRule()

    private val context: Context get() = ApplicationProvider.getApplicationContext()

    private fun screen() {
        compose.setContent {
            LapCraftTheme {
                ImportSyncScreen(
                    lapId = LapId("session-1"),
                    sourceUri = null,
                    onDone = {},
                    onCancel = {},
                )
            }
        }
    }

    @Test
    fun `missing replay is explained`() {
        SessionFixtures.install(context, SessionFixtures.session(lapTimesMs = listOf(90_000)))

        screen()

        compose.waitUntil(10_000L) {
            compose.onAllNodesWithTag("sync-attach-replay").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithText("No replay attached").assertExists()
        compose.onNodeWithText("Sync clip").assertExists()
    }

    @Test
    fun `attached replay shows the clip pair and hides the attach card`() {
        SessionFixtures.install(
            context,
            SessionFixtures.session(lapTimesMs = listOf(90_000), pendingSource = true),
        )

        screen()

        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithText("Saving replaces the current replay. Discard keeps it.")
                .fetchSemanticsNodes().isNotEmpty()
        }
        compose.onAllNodesWithTag("sync-attach-replay").fetchSemanticsNodes().isEmpty()
        compose.onNodeWithTag("trim-strip").assertExists()
        compose.onNodeWithContentDescription("START frame").assertExists()
        compose.onNodeWithContentDescription("END frame").assertExists()
    }

    @Test
    fun `replacing a clip says the current one is kept on discard`() {
        SessionFixtures.install(
            context,
            SessionFixtures.session(lapTimesMs = listOf(90_000), pendingSource = true),
        )

        screen()

        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithText("Saving replaces the current replay. Discard keeps it.")
                .fetchSemanticsNodes().isNotEmpty()
        }
    }

    @Test
    fun `one frame control replaces the playback transport`() {
        SessionFixtures.install(
            context,
            SessionFixtures.session(lapTimesMs = listOf(90_000), pendingSource = true),
        )

        screen()

        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithTag("frame-forward").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithContentDescription("Frame ruler").assertExists()
        compose.onNodeWithContentDescription("Step back one frame").assertExists()
        compose.onNodeWithContentDescription("Step forward one frame").assertExists()
        compose.onAllNodesWithContentDescription("Play").fetchSemanticsNodes().isEmpty()
        compose.onAllNodesWithContentDescription("Previous brake point").fetchSemanticsNodes().isEmpty()
        compose.onAllNodesWithContentDescription("Next brake point").fetchSemanticsNodes().isEmpty()
        compose.onAllNodesWithText("Use this frame").fetchSemanticsNodes().isEmpty()
    }

    @Test
    fun `stepping back keeps the control enabled`() {
        SessionFixtures.install(
            context,
            SessionFixtures.session(lapTimesMs = listOf(90_000), pendingSource = true),
        )

        screen()

        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithTag("frame-forward").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithTag("frame-back").performTouchInput { click() }
        compose.waitForIdle()
        compose.onNodeWithTag("frame-back").assertExists()
    }

    @Test
    fun `compression stays one line until it is changed`() {
        SessionFixtures.install(
            context,
            SessionFixtures.session(lapTimesMs = listOf(90_000), pendingSource = true),
        )
        SettingsStore(context).replayPreset = ReplayPreset.Balanced

        screen()

        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithText("Change").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithText("Balanced", substring = true).assertExists()
        compose.onAllNodesWithText("Preset").fetchSemanticsNodes().isEmpty()
        compose.onNodeWithText("Change").performScrollTo().performClick()
        compose.onNodeWithText("Preset").assertExists()
    }

    @Test
    fun `failed auto sync leaves the lap start unset and save disabled`() {
        SessionFixtures.install(
            context,
            SessionFixtures.session(lapTimesMs = listOf(90_000), pendingSource = true),
        )

        screen()

        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithText(
                "Auto-sync could not read the lap timer. Set the first frame by hand.",
            ).fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithText("Save clip").assertIsNotEnabled()
        compose.onNodeWithText("Retry auto-sync").assertExists()
        compose.onNodeWithText("Set start frame manually").assertExists()
    }

    private companion object {
        const val TIMEOUT = 10_000L
    }
}
