package io.github.jlai403.lapcraft.app.ui

import android.app.Application
import android.content.Context
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ApplicationProvider
import io.github.jlai403.lapcraft.app.settings.SettingsStore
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
class ImportPickScreenTest {
    @get:Rule
    val compose = createComposeRule()

    private val context: Context get() = ApplicationProvider.getApplicationContext()

    @Test
    fun `lists laps with and without replays`() {
        SessionFixtures.install(
            context,
            SessionFixtures.session(id = "with-replay", lapTimesMs = listOf(90_000)),
        )
        SessionFixtures.install(
            context,
            SessionFixtures.session(
                id = "without-replay",
                trackLabel = "Nurburgring",
                lapTimesMs = listOf(120_000),
                withReplay = false,
            ),
        )

        compose.setContent {
            LapCraftTheme {
                ImportPickScreen(uri = "content://replay", onPick = { _ -> }, onClose = {})
            }
        }

        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithText("1:30.000").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithText("Replaces current replay").assertExists()
        compose.onNodeWithText("No replay").assertExists()
        compose.onNodeWithText("Replace").assertExists()
        compose.onNodeWithText("Attach").assertExists()
    }

    @Test
    fun `a lap with a replay can be replaced`() {
        SessionFixtures.install(context, SessionFixtures.session(lapTimesMs = listOf(90_000)))
        var picked: Pair<String, Int>? = null

        compose.setContent {
            LapCraftTheme {
                ImportPickScreen(
                    uri = "content://replay",
                    onPick = { id -> picked = id.value to 1 },
                    onClose = {},
                )
            }
        }

        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithText("Replace").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithText("Replace").performClick()

        assertEquals("session-1" to 1, picked)
    }

    @Test
    fun `lap row shows the driver when one is assigned`() {
        SessionFixtures.install(
            context,
            SessionFixtures.session(id = "with-driver", lapTimesMs = listOf(90_000), driverPsnId = "alice"),
        )

        compose.setContent {
            LapCraftTheme {
                ImportPickScreen(uri = "content://replay", onPick = { _ -> }, onClose = {})
            }
        }

        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithText("1:30.000").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithText("Suzuka", substring = true).assertExists()
        compose.onNodeWithText("alice", substring = true).assertExists()
    }

    @Test
    fun `send to computer sits above laps and validates the desktop link`() {
        SessionFixtures.install(context, SessionFixtures.session(lapTimesMs = listOf(90_000)))
        SettingsStore(context).desktopReceiveUrl = ""

        compose.setContent {
            LapCraftTheme {
                ImportPickScreen(uri = "content://replay", onPick = { _ -> }, onClose = {})
            }
        }

        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithText("1:30.000").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithText("Send to computer").assertExists()
        compose.onNodeWithTag("desktop-send-open").performClick()
        compose.onNodeWithTag("desktop-link").performTextInput("http://192.168.1.20:47321/pair/token")
        compose.onNodeWithTag("desktop-send-confirm").performClick()
        compose.onNodeWithText("Paste the Shortcut link from the computer.").assertExists()
        assertEquals("", SettingsStore(context).desktopReceiveUrl)
    }

    private companion object {
        const val TIMEOUT = 10_000L
    }
}
