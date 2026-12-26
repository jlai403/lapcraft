package io.github.jlai403.lapcraft.app.ui

import android.app.Application
import android.content.Context
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ApplicationProvider
import io.github.jlai403.lapcraft.app.account.AccountTokenStore
import io.github.jlai403.lapcraft.community.api.AccountProfile
import io.github.jlai403.lapcraft.community.api.BoardPage
import io.github.jlai403.lapcraft.community.api.BoardSort
import io.github.jlai403.lapcraft.community.api.ClipPart
import io.github.jlai403.lapcraft.community.api.ClipTicket
import java.io.File
import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.community.api.FetchedLap
import io.github.jlai403.lapcraft.community.api.PublishedLap
import io.github.jlai403.lapcraft.core.profile.DriverProfile
import io.github.jlai403.lapcraft.app.events.EventCache
import io.github.jlai403.lapcraft.app.events.EventCacheFile
import io.github.jlai403.lapcraft.app.profile.DriverProfileStore
import io.github.jlai403.lapcraft.app.settings.ReplayPreset
import io.github.jlai403.lapcraft.app.settings.SettingsStore
import io.github.jlai403.lapcraft.app.updater.UpdateManager
import io.github.jlai403.lapcraft.core.events.EventKind
import io.github.jlai403.lapcraft.core.session.LapRecord
import io.github.jlai403.lapcraft.core.update.UpdateManifest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.IOException
import java.text.DateFormat
import java.util.Date

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class SettingsScreenTest {
    @get:Rule
    val compose = createComposeRule()

    private val context: Context get() = ApplicationProvider.getApplicationContext()

    @Before
    fun clearProfile() {
        DriverProfileStore(context).clear()
        EventCache(context).save(EventCacheFile())
        SettingsStore(context).previewEmptyLibrary = false
        SettingsStore(context).developerTools = false
        SettingsStore(context).analyticsInternal = false
        SettingsStore(context).hapticsEnabled = true
        SettingsStore(context).imperialUnits = false
        SettingsStore(context).telemetryHud = true
        SettingsStore(context).defaultPlaybackSpeed = 1f
        SettingsStore(context).chartWindowSeconds = 5
        SettingsStore(context).eventTags = false
        SettingsStore(context).openEditAfterCapture = true
        SettingsStore(context).replayPreset = ReplayPreset.Balanced
        SettingsStore(context).accountEmail = ""
        SettingsStore(context).syncSettings = true
        AccountTokenStore(context).clear()
        context.getSharedPreferences("settings_sync", Context.MODE_PRIVATE).edit().clear().commit()
    }

    @Test
    fun `acknowledgements stay visible without expanding About`() {
        compose.setContent {
            LapCraftTheme { SettingsScreen() }
        }

        compose.onNodeWithTag("ack-gridstats").performScrollTo().assertExists()
        compose.onNodeWithTag("ack-gt7").performScrollTo().assertExists()
        compose.onNodeWithTag("about-expand").performScrollTo().assertExists()
    }

    @Test
    fun `developer card sits between event tags and about`() {
        SettingsStore(context).developerTools = true
        compose.setContent {
            LapCraftTheme {
                SettingsScreen(update = UpdateManager.State.UpToDate)
            }
        }

        compose.onNodeWithText("EVENT TAGS").performScrollTo().assertExists()
        compose.onNodeWithText("DEVELOPER").performScrollTo().assertExists()
        compose.onNodeWithText("PRIVACY").performScrollTo().assertExists()
        compose.onNodeWithText("ABOUT").performScrollTo().assertExists()
    }

    @Test
    fun `replay advanced disclosure hides detail controls until opened`() {
        compose.setContent {
            LapCraftTheme { SettingsScreen() }
        }

        compose.onNodeWithTag("replay-advanced").performScrollTo()
        compose.onNodeWithTag("replay-keyframes").assertDoesNotExist()

        compose.onNodeWithTag("replay-advanced").performClick()
        compose.onNodeWithTag("replay-keyframes").performScrollTo().assertExists()
        compose.onNodeWithTag("replay-audio").performScrollTo().assertExists()
    }

    @Test
    fun `replay compression preset updates the caption`() {
        compose.setContent {
            LapCraftTheme { SettingsScreen() }
        }

        compose.onNodeWithText("REPLAY COMPRESSION").performScrollTo().assertExists()
        compose.onNodeWithText("Balanced").performScrollTo().performClick()
        compose.onNodeWithText("Compact").performClick()

        assertEquals(ReplayPreset.Compact, SettingsStore(context).replayPreset)
        compose.onNodeWithText("Changed: ~3 Mbps", substring = true).assertExists()
    }

    @Test
    fun `saving a PSN sets the owner and refreshing enriches it`() {
        compose.setContent {
            LapCraftTheme {
                SettingsScreen(
                    lookupProfile = { psn -> DriverProfile(psn, "Skino", "GB") },
                )
            }
        }

        compose.onNodeWithTag("settings-profile-psn").performScrollTo().performClick()
        compose.onNodeWithTag("settings-profile-psn-field").performTextInput("skino2024")
        compose.onNodeWithTag("settings-profile-save").performClick()
        assertEquals("skino2024", DriverProfileStore(context).owner()?.psnId)

        compose.onNodeWithTag("settings-profile-fetch").performScrollTo().performClick()
        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithText("Skino").fetchSemanticsNodes().isNotEmpty()
        }

        assertEquals("Skino", DriverProfileStore(context).owner()?.nickname)
        compose.onNodeWithText("🇬🇧").assertExists()
    }

    @Test
    fun `a failed lookup keeps the stored profile`() {
        DriverProfileStore(context).setOwner(DriverProfile("skino2024", "Skino", "GB"))
        compose.setContent {
            LapCraftTheme {
                SettingsScreen(
                    lookupProfile = { throw IOException("No GT GridStats profile found for that PSN ID.") },
                )
            }
        }

        compose.onNodeWithTag("settings-profile-fetch").performScrollTo().performClick()
        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithText("No GT GridStats profile found for that PSN ID.")
                .fetchSemanticsNodes().isNotEmpty()
        }

        assertEquals("Skino", DriverProfileStore(context).owner()?.nickname)
        compose.onNodeWithText("Skino").assertExists()
    }

    @Test
    fun `removing the profile clears it`() {
        DriverProfileStore(context).setOwner(DriverProfile("skino2024", "Skino", "GB"))
        compose.setContent {
            LapCraftTheme { SettingsScreen() }
        }

        compose.onNodeWithTag("settings-profile-psn").performScrollTo().performClick()
        compose.onNodeWithTag("settings-profile-remove").performClick()

        assertNull(DriverProfileStore(context).owner())
        compose.onNodeWithTag("settings-profile-psn").assertExists()
    }

    @Test
    fun `saved drivers can be removed from settings`() {
        val store = DriverProfileStore(context)
        store.setOwner(DriverProfile("skino2024", "Skino", "GB"))
        store.save(DriverProfile("friend", "Friend", "US"))
        compose.setContent {
            LapCraftTheme { SettingsScreen() }
        }

        compose.onNodeWithTag("settings-drivers-expand").performScrollTo().performClick()
        compose.onNodeWithTag("settings-driver-remove-friend").performScrollTo().performClick()
        compose.onNodeWithTag("settings-driver-remove-confirm").performClick()

        assertNull(store.profile("friend"))
        compose.onNodeWithText("Friend").assertDoesNotExist()
    }

    @Test
    fun `a cached rating shows when it was fetched`() {
        DriverProfileStore(context).setOwner(
            DriverProfile("skino2024", "Skino", "GB", dr = "B", sr = "S", fetchedAtMs = 1_763_000_000_000),
        )
        compose.setContent {
            LapCraftTheme { SettingsScreen() }
        }

        compose.onNodeWithText("DR (B) · SR (S) · updated", substring = true).assertExists()
    }

    @Test
    fun `event tags card shows the newest fetch from either feed`() {
        val scheduleFetchedAt = 1_764_000_000_000L
        EventCache(context).save(
            EventCacheFile(
                gridstatsFetchedAtMs = scheduleFetchedAt - 60_000,
                polyphonyFetchedAtMs = scheduleFetchedAt,
            ),
        )
        compose.setContent {
            LapCraftTheme { SettingsScreen() }
        }

        val expected = "Last updated: " + DateFormat.getDateTimeInstance().format(Date(scheduleFetchedAt))
        compose.onNodeWithTag("events-last-updated").performScrollTo().assertTextEquals(expected)
    }

    @Test
    fun `event tags card says never before the first refresh`() {
        compose.setContent {
            LapCraftTheme { SettingsScreen() }
        }

        compose.onNodeWithTag("events-last-updated").performScrollTo()
            .assertTextEquals("Last updated: never")
    }

    @Test
    fun `an available update points at the releases page`() {
        SettingsStore(context).developerTools = true
        compose.setContent {
            LapCraftTheme {
                SettingsScreen(
                    update = UpdateManager.State.Available(
                        UpdateManifest(
                            versionCode = 1035,
                            versionName = "0.1.1",
                            notes = "Build 35",
                        ),
                    ),
                )
            }
        }

        compose.onNodeWithText(
            "Version 0.1.1 (build 1035) is available. Build 35",
        ).assertExists()
        compose.onNodeWithText("Open releases").performScrollTo().assertExists()
        compose.onNodeWithText("Download 0.1.1").assertDoesNotExist()
    }

    @Test
    fun `up to date says so`() {
        SettingsStore(context).developerTools = true
        compose.setContent {
            LapCraftTheme {
                SettingsScreen(update = UpdateManager.State.UpToDate)
            }
        }

        compose.onNodeWithText("You are on the latest build.").assertExists()
        compose.onNodeWithText("Check for updates").assertExists()
    }

    @Test
    fun `update controls stay hidden while developer tools are off`() {
        compose.setContent {
            LapCraftTheme {
                SettingsScreen(update = UpdateManager.State.UpToDate)
            }
        }

        compose.onNodeWithText("You are on the latest build.").assertDoesNotExist()
        compose.onNodeWithText("Check for updates").assertDoesNotExist()
    }

    @Test
    fun `imperial units toggle persists`() {
        compose.setContent {
            LapCraftTheme { SettingsScreen() }
        }

        compose.onNodeWithTag("imperial").performScrollTo().performClick()

        assertTrue(SettingsStore(context).imperialUnits)
    }

    @Test
    fun `frame ruler haptics toggle persists`() {
        compose.setContent {
            LapCraftTheme { SettingsScreen() }
        }

        compose.onNodeWithTag("haptics").performScrollTo().performClick()

        assertFalse(SettingsStore(context).hapticsEnabled)
    }

    @Test
    fun `developer toggle previews the empty library`() {
        SettingsStore(context).developerTools = true
        compose.setContent {
            LapCraftTheme { SettingsScreen() }
        }

        compose.onNodeWithTag("dev-preview-empty").performScrollTo().performClick()
        assertTrue(SettingsStore(context).previewEmptyLibrary)

        compose.onNodeWithTag("dev-preview-empty").performClick()
        assertFalse(SettingsStore(context).previewEmptyLibrary)
    }

    @Test
    fun `default playback speed and hud persist`() {
        SettingsStore(context).defaultPlaybackSpeed = 1f
        SettingsStore(context).telemetryHud = true
        compose.setContent {
            LapCraftTheme { SettingsScreen() }
        }

        compose.onNodeWithTag("default-playback-speed").performScrollTo().performClick()
        compose.onNodeWithText("2×").performClick()

        compose.onNodeWithTag("telemetry-hud").performScrollTo().performClick()

        assertEquals(2f, SettingsStore(context).defaultPlaybackSpeed)
        assertFalse(SettingsStore(context).telemetryHud)
    }

    @Test
    fun `saving the console address normalizes it and rejects invalid input`() {
        compose.setContent {
            LapCraftTheme { SettingsScreen() }
        }

        compose.onNodeWithTag("settings-ps5-edit").performScrollTo().performClick()
        compose.onNodeWithTag("settings-ps5-ip").performTextInput("192.168.001.050")
        compose.onNodeWithText("Save IP").performClick()

        assertEquals("192.168.1.50", SettingsStore(context).ps5Ip)
        compose.onNodeWithText("Saved 192.168.1.50").assertExists()

        compose.onNodeWithTag("settings-ps5-edit").performClick()
        compose.onNodeWithTag("settings-ps5-ip").performTextClearance()
        compose.onNodeWithTag("settings-ps5-ip").performTextInput("999.1.1.1")
        compose.onNodeWithText("Save IP").performClick()

        compose.onNodeWithText("Enter a valid IPv4 address").assertExists()
        assertEquals("192.168.1.50", SettingsStore(context).ps5Ip)
    }

    @Test
    fun `developer tools stay hidden until the version row is tapped seven times`() {
        compose.setContent {
            LapCraftTheme { SettingsScreen() }
        }

        compose.onNodeWithTag("dev-developer-tools").assertDoesNotExist()

        repeat(6) { compose.onNodeWithTag("about-expand").performScrollTo().performClick() }
        compose.onNodeWithTag("dev-developer-tools").assertDoesNotExist()

        compose.onNodeWithTag("about-expand").performScrollTo().performClick()
        compose.onNodeWithTag("dev-developer-tools").assertExists()
        assertTrue(SettingsStore(context).developerTools)
    }

    @Test
    fun `internal device toggle persists the analytics marker`() {
        SettingsStore(context).developerTools = true
        compose.setContent {
            LapCraftTheme { SettingsScreen(update = UpdateManager.State.UpToDate) }
        }

        compose.onNodeWithTag("dev-analytics-internal").performScrollTo().performClick()

        assertTrue(SettingsStore(context).analyticsInternal)
    }

    @Test
    fun `signing in adopts the account PSN`() {
        val api = FakeAccountApi().apply {
            meResult = CommunityOutcome.Ok(AccountProfile("account-1", "driver@example.com", "skino2024"))
        }
        compose.setContent {
            LapCraftTheme {
                SettingsScreen(
                    accountApi = api,
                    lookupProfile = { psn -> DriverProfile(psn, "Skino", "GB") },
                )
            }
        }

        signIn()

        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithText("Skino").fetchSemanticsNodes().isNotEmpty()
        }
        assertEquals("skino2024", DriverProfileStore(context).owner()?.psnId)
        assertEquals("driver@example.com", SettingsStore(context).accountEmail)
        assertEquals("account-1", AccountTokenStore(context).accountId())
    }

    @Test
    fun `an account without a PSN takes the device PSN`() {
        DriverProfileStore(context).setOwner(DriverProfile("local_driver", "Local", "CA"))
        val api = FakeAccountApi().apply {
            meResult = CommunityOutcome.Ok(AccountProfile("account-1", "driver@example.com", null))
        }
        compose.setContent {
            LapCraftTheme { SettingsScreen(accountApi = api) }
        }

        signIn()

        compose.waitUntil(TIMEOUT) { api.pushedPsn == "local_driver" }
        assertEquals("local_driver", DriverProfileStore(context).owner()?.psnId)
    }

    @Test
    fun `saving a PSN pushes it to the account`() {
        val api = FakeAccountApi().apply {
            meResult = CommunityOutcome.Ok(AccountProfile("account-1", "driver@example.com", null))
        }
        compose.setContent {
            LapCraftTheme { SettingsScreen(accountApi = api) }
        }

        signIn()
        compose.waitUntil(TIMEOUT) { SettingsStore(context).accountEmail == "driver@example.com" }

        compose.onNodeWithTag("settings-profile-psn").performScrollTo().performClick()
        compose.onNodeWithTag("settings-profile-psn-field").performTextInput("skino2024")
        compose.onNodeWithTag("settings-profile-save").performClick()

        compose.waitUntil(TIMEOUT) { api.pushedPsn == "skino2024" }
        assertEquals("skino2024", DriverProfileStore(context).owner()?.psnId)
    }

    @Test
    fun `signing out keeps the local driver`() {
        val api = FakeAccountApi().apply {
            meResult = CommunityOutcome.Ok(AccountProfile("account-1", "driver@example.com", "skino2024"))
        }
        compose.setContent {
            LapCraftTheme {
                SettingsScreen(
                    accountApi = api,
                    lookupProfile = { psn -> DriverProfile(psn, "Skino", "GB") },
                )
            }
        }

        signIn()
        compose.waitUntil(TIMEOUT) { DriverProfileStore(context).owner()?.psnId == "skino2024" }
        assertEquals("account-1", AccountTokenStore(context).accountId())

        compose.onNodeWithTag("settings-account").performScrollTo().performClick()
        compose.onNodeWithTag("settings-account-signout").performClick()

        assertEquals("skino2024", DriverProfileStore(context).owner()?.psnId)
        assertEquals("", SettingsStore(context).accountEmail)
        assertNull(AccountTokenStore(context).accountId())
    }

    private fun signIn() {
        compose.onNodeWithTag("settings-account").performScrollTo().performClick()
        compose.onNodeWithTag("settings-account-email").performTextInput("driver@example.com")
        compose.onNodeWithTag("settings-account-primary").performClick()
        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithTag("settings-account-code").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithTag("settings-account-code").performTextInput("123456")
        compose.onNodeWithTag("settings-account-primary").performClick()
    }

    private class FakeAccountApi : CommunityApi {
        var meResult: CommunityOutcome<AccountProfile> =
            CommunityOutcome.Ok(AccountProfile("account-1", "", null))
        var pushedPsn: String? = null

        override suspend fun requestCode(email: String) = CommunityOutcome.Ok(Unit)
        override suspend fun signIn(email: String, code: String) = CommunityOutcome.Ok("token")
        override suspend fun me() = meResult

        override suspend fun setPsn(psn: String?): CommunityOutcome<AccountProfile> {
            pushedPsn = psn
            return CommunityOutcome.Ok(AccountProfile("account-1", "driver@example.com", psn))
        }

        override suspend fun settings(): CommunityOutcome<Map<String, String>> = CommunityOutcome.Ok(emptyMap())
        override suspend fun putSettings(values: Map<String, String>): CommunityOutcome<Map<String, String>> =
            CommunityOutcome.Ok(values)

        override suspend fun browse(
            q: String,
            kind: EventKind?,
            trackId: String?,
            carName: String?,
            sort: BoardSort,
            cursor: String?,
        ): CommunityOutcome<BoardPage> = CommunityOutcome.Failed("not used")
        override suspend fun ownLaps(cursor: String?) = CommunityOutcome.Ok(BoardPage(emptyList(), null))

        override suspend fun createDraft(record: LapRecord, serverId: String) = CommunityOutcome.Ok(Unit)
        override suspend fun uploadTelemetry(record: LapRecord, serverId: String, bytes: ByteArray) =
            CommunityOutcome.Ok(Unit)

        override suspend fun publish(serverId: String) =
            CommunityOutcome.Ok(PublishedLap(serverId, null))

        override suspend fun beginClip(serverId: String, bytes: Long): CommunityOutcome<ClipTicket> =
            CommunityOutcome.Failed("not used")

        override suspend fun putClipPart(
            serverId: String,
            uploadId: String,
            partNumber: Int,
            bytes: ByteArray,
        ): CommunityOutcome<ClipPart> = CommunityOutcome.Failed("not used")

        override suspend fun completeClip(
            serverId: String,
            uploadId: String,
            parts: List<ClipPart>,
            bytes: Long,
        ): CommunityOutcome<Long> = CommunityOutcome.Failed("not used")

        override suspend fun downloadClip(serverId: String, target: File): CommunityOutcome<Long> =
            CommunityOutcome.Failed("not used")

        override suspend fun fetch(serverId: String): CommunityOutcome<FetchedLap> =
            CommunityOutcome.Refused("not_found")

        override suspend fun unpublish(serverId: String) = CommunityOutcome.Ok(Unit)
    }

    private companion object {
        const val TIMEOUT = 10_000L
    }
}
