package io.github.jlai403.lapcraft.app.ui

import android.app.Application
import android.content.Context
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ApplicationProvider
import io.github.jlai403.lapcraft.app.account.AccountTokenStore
import io.github.jlai403.lapcraft.community.api.AccountProfile
import io.github.jlai403.lapcraft.community.api.BoardLap
import io.github.jlai403.lapcraft.community.api.BoardPage
import io.github.jlai403.lapcraft.community.api.BoardSort
import io.github.jlai403.lapcraft.community.api.ClipPart
import io.github.jlai403.lapcraft.community.api.ClipTicket
import java.io.File
import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.community.api.FetchedLap
import io.github.jlai403.lapcraft.community.api.PublishedLap
import io.github.jlai403.lapcraft.core.events.EventKind
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapRecord
import io.github.jlai403.lapcraft.core.session.PublishedRef
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class CommunityScreenTest {
    @get:Rule
    val compose = createComposeRule()

    private val context: Context get() = ApplicationProvider.getApplicationContext()

    @Before
    fun clearAccount() {
        AccountTokenStore(context).clear()
    }

    @Test
    fun `signed out offers sign in and no feed`() {
        compose.setContent {
            LapCraftTheme {
                CommunityScreen(onOpenLap = {}, accountApi = FakeApi(), signedIn = false)
            }
        }

        compose.onNodeWithText("See laps other drivers have published, and share yours.").assertExists()
        compose.onNodeWithTag("community-signin").assertExists()
        assertEquals(0, compose.onAllNodesWithTag("community-search").fetchSemanticsNodes().size)
    }

    @Test
    fun `the feed lists other drivers laps`() {
        compose.setContent {
            LapCraftTheme {
                CommunityScreen(onOpenLap = {}, accountApi = FakeApi(), signedIn = true)
            }
        }

        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithTag("community-lap-lap-1").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithText("Browse").assertExists()
        compose.onNodeWithText("Yours").assertExists()
        compose.onNodeWithTag("community-search").assertExists()
        compose.onNodeWithText("Replay").assertExists()
    }

    @Test
    fun `a row opens after fetching`() {
        var opened: LapId? = null
        compose.setContent {
            LapCraftTheme {
                CommunityScreen(
                    onOpenLap = { opened = it },
                    accountApi = FakeApi(),
                    signedIn = true,
                )
            }
        }

        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithTag("community-lap-lap-1").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithTag("community-lap-lap-1").performClick()

        compose.waitUntil(TIMEOUT) { opened != null }
        assertEquals(LapId("lap-1"), opened)
    }

    @Test
    fun `signing in stores the account id`() {
        val tokens = AccountTokenStore(context)
        compose.setContent {
            LapCraftTheme {
                CommunityScreen(onOpenLap = {}, accountApi = FakeApi())
            }
        }

        compose.onNodeWithTag("community-signin").performClick()
        compose.onNodeWithTag("community-account-email").performTextInput("driver@example.com")
        compose.onNodeWithTag("community-account-primary").performClick()
        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithTag("community-account-code").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithTag("community-account-code").performTextInput("123456")
        compose.onNodeWithTag("community-account-primary").performClick()

        compose.waitUntil(TIMEOUT) { tokens.accountId() == "account-1" }
        assertEquals("account-1", tokens.accountId())
    }

    @Test
    fun `search asks the server for the typed text`() {
        val api = FakeApi()
        compose.setContent {
            LapCraftTheme {
                CommunityScreen(onOpenLap = {}, accountApi = api, signedIn = true)
            }
        }

        compose.onNodeWithTag("community-search").performTextInput("monza")
        compose.mainClock.advanceTimeBy(400)

        compose.waitUntil(TIMEOUT) { api.lastQuery == "monza" }
    }

    private class FakeApi : CommunityApi {
        var lastQuery: String? = null

        override suspend fun browse(
            q: String,
            kind: EventKind?,
            trackId: String?,
            carName: String?,
            sort: BoardSort,
            cursor: String?,
        ): CommunityOutcome<BoardPage> {
            lastQuery = q
            if (q.isNotBlank() && !"Suzuka Circuit".contains(q, ignoreCase = true)) {
                return CommunityOutcome.Ok(BoardPage(emptyList(), null))
            }
            return CommunityOutcome.Ok(BoardPage(listOf(row()), null))
        }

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

        override suspend fun fetch(serverId: String): CommunityOutcome<FetchedLap> {
            assertNotNull(serverId)
            return CommunityOutcome.Ok(FetchedLap(serverId, record(serverId), byteArrayOf(0x47, 0x37)))
        }

        override suspend fun requestCode(email: String) = CommunityOutcome.Ok(Unit)
        override suspend fun signIn(email: String, code: String) = CommunityOutcome.Ok("token")
        override suspend fun me() = CommunityOutcome.Ok(AccountProfile("account-1", "driver@example.com", null))
        override suspend fun setPsn(psn: String?) =
            CommunityOutcome.Ok(AccountProfile("account-1", "driver@example.com", psn))
        override suspend fun ownLaps(cursor: String?) = CommunityOutcome.Ok(BoardPage(emptyList(), null))
        override suspend fun settings(): CommunityOutcome<Map<String, String>> = CommunityOutcome.Ok(emptyMap())
        override suspend fun putSettings(values: Map<String, String>) = CommunityOutcome.Ok(values)
        override suspend fun createDraft(record: LapRecord, serverId: String) = CommunityOutcome.Ok(Unit)
        override suspend fun uploadTelemetry(record: LapRecord, serverId: String, bytes: ByteArray) =
            CommunityOutcome.Ok(Unit)

        override suspend fun publish(serverId: String) =
            CommunityOutcome.Ok(PublishedLap(serverId, null))

        override suspend fun unpublish(serverId: String) = CommunityOutcome.Ok(Unit)

        private fun row() = BoardLap(
            id = "lap-1",
            lapTimeMs = 95_842,
            trackId = "suzuka",
            trackLabel = "Suzuka Circuit",
            carName = "Dallara SF23",
            driverPsnId = "other_driver",
            driverCountry = "GB",
            capturedAt = "2026-12-11T20:00:00.000Z",
            publishedAt = "2026-12-11T20:00:10.000Z",
            event = null,
            hasClip = true,
        )

        private fun record(id: String) = LapRecord(
            schemaVersion = 3,
            capturedAt = "2026-12-11T20:00:00.000Z",
            lapTimeMs = 95_842,
            trackId = "suzuka",
            trackLabel = "Suzuka Circuit",
            carCode = 3529,
            carName = "Dallara SF23",
            startTickNanos = 0,
            endTickNanos = 1_000_000,
            sampleRateHz = 60,
            leadInMs = 0,
            driverPsnId = "other_driver",
            origin = LapOrigin.Fetched,
            published = PublishedRef(id, "2026-12-11T20:00:10.000Z"),
        )
    }

    private companion object {
        const val TIMEOUT = 5_000L
    }
}
