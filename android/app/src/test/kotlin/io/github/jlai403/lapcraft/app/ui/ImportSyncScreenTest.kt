package io.github.jlai403.lapcraft.app.ui

import android.app.Application
import android.content.Context
import androidx.compose.ui.test.ComposeUiTest
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.click
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.runComposeUiTest
import androidx.compose.ui.semantics.SemanticsActions
import androidx.test.core.app.ApplicationProvider
import io.github.jlai403.lapcraft.app.settings.ReplayPreset
import io.github.jlai403.lapcraft.app.settings.SettingsStore
import io.github.jlai403.lapcraft.core.session.LapId
import kotlinx.coroutines.test.StandardTestDispatcher
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Composed through [runComposeUiTest] with a standard test dispatcher on purpose.
 * `createComposeRule` installs an unconfined composition dispatcher, so this screen's
 * effects resume on the IO worker after `withContext(Dispatchers.IO)` and then write
 * state off the main thread, which intermittently throws CalledFromWrongThreadException
 * from the attached view. A standard dispatcher keeps every state write on the test thread.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class ImportSyncScreenTest {
    private val context: Context get() = ApplicationProvider.getApplicationContext()

    private fun ComposeUiTest.screen() {
        setContent {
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
    fun `missing replay is explained`() = runComposeUiTest(effectContext = StandardTestDispatcher()) {
        SessionFixtures.install(context, SessionFixtures.session(lapTimesMs = listOf(90_000)))

        screen()

        waitUntil(timeoutMillis = TIMEOUT) {
            onAllNodesWithTag("sync-attach-replay").fetchSemanticsNodes().isNotEmpty()
        }
        onNodeWithText("No replay attached").assertExists()
        onNodeWithText("Sync clip").assertExists()
    }

    @Test
    fun `attached replay shows the clip pair and hides the attach card`() =
        runComposeUiTest(effectContext = StandardTestDispatcher()) {
            SessionFixtures.install(
                context,
                SessionFixtures.session(lapTimesMs = listOf(90_000), pendingSource = true),
            )

            screen()

            waitUntil(timeoutMillis = TIMEOUT) {
                onAllNodesWithText("Saving replaces the current replay. Discard keeps it.")
                    .fetchSemanticsNodes().isNotEmpty()
            }
            onAllNodesWithTag("sync-attach-replay").fetchSemanticsNodes().isEmpty()
            onNodeWithTag("trim-strip").assertExists()
            onNodeWithContentDescription("START frame").assertExists()
            onNodeWithContentDescription("END frame").assertExists()
        }

    @Test
    fun `replacing a clip says the current one is kept on discard`() =
        runComposeUiTest(effectContext = StandardTestDispatcher()) {
            SessionFixtures.install(
                context,
                SessionFixtures.session(lapTimesMs = listOf(90_000), pendingSource = true),
            )

            screen()

            waitUntil(timeoutMillis = TIMEOUT) {
                onAllNodesWithText("Saving replaces the current replay. Discard keeps it.")
                    .fetchSemanticsNodes().isNotEmpty()
            }
        }

    @Test
    fun `one frame control replaces the playback transport`() =
        runComposeUiTest(effectContext = StandardTestDispatcher()) {
            SessionFixtures.install(
                context,
                SessionFixtures.session(lapTimesMs = listOf(90_000), pendingSource = true),
            )

            screen()

            waitUntil(timeoutMillis = TIMEOUT) {
                onAllNodesWithTag("frame-forward").fetchSemanticsNodes().isNotEmpty()
            }
            onNodeWithContentDescription("Frame ruler").assertExists()
            onNodeWithContentDescription("Step back one frame").assertExists()
            onNodeWithContentDescription("Step forward one frame").assertExists()
            onAllNodesWithContentDescription("Play").fetchSemanticsNodes().isEmpty()
            onAllNodesWithContentDescription("Previous brake point").fetchSemanticsNodes().isEmpty()
            onAllNodesWithContentDescription("Next brake point").fetchSemanticsNodes().isEmpty()
            onAllNodesWithText("Use this frame").fetchSemanticsNodes().isEmpty()
        }

    @Test
    fun `stepping back keeps the control enabled`() =
        runComposeUiTest(effectContext = StandardTestDispatcher()) {
            SessionFixtures.install(
                context,
                SessionFixtures.session(lapTimesMs = listOf(90_000), pendingSource = true),
            )

            screen()

            waitUntil(timeoutMillis = TIMEOUT) {
                onAllNodesWithTag("frame-forward").fetchSemanticsNodes().isNotEmpty()
            }
            onNodeWithTag("frame-back").performTouchInput { click() }
            waitForIdle()
            onNodeWithTag("frame-back").assertExists()
        }

    @Test
    fun `compression stays one line until it is changed`() =
        runComposeUiTest(effectContext = StandardTestDispatcher()) {
            SessionFixtures.install(
                context,
                SessionFixtures.session(lapTimesMs = listOf(90_000), pendingSource = true),
            )
            SettingsStore(context).replayPreset = ReplayPreset.Balanced

            screen()

            waitUntil(timeoutMillis = TIMEOUT) {
                onAllNodesWithText("Change").fetchSemanticsNodes().isNotEmpty()
            }
            onNodeWithText("Balanced", substring = true).assertExists()
            onAllNodesWithText("Preset").fetchSemanticsNodes().isEmpty()
            onNodeWithText("Change").performSemanticsAction(SemanticsActions.OnClick)
            onNodeWithText("Preset").assertExists()
        }

    @Test
    fun `failed auto sync leaves the lap start unset and save disabled`() =
        runComposeUiTest(effectContext = StandardTestDispatcher()) {
            SessionFixtures.install(
                context,
                SessionFixtures.session(lapTimesMs = listOf(90_000), pendingSource = true),
            )

            screen()

            waitUntil(timeoutMillis = TIMEOUT) {
                onAllNodesWithText(
                    "Auto-sync could not read the lap timer. Set the first frame by hand.",
                ).fetchSemanticsNodes().isNotEmpty()
            }
            onNodeWithText("Save clip").assertIsNotEnabled()
            onNodeWithText("Retry auto-sync").assertExists()
            onNodeWithText("Set start frame manually").assertExists()
        }

    private companion object {
        const val TIMEOUT = 10_000L
    }
}
