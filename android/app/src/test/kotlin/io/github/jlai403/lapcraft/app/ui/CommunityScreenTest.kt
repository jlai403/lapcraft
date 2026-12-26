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
import io.github.jlai403.lapcraft.app.catalog.lapStore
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
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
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

    @Test
    fun `Yours shows a server lap with no local copy and Download restores it`() {
        signedIn()
        val api = FakeApi().apply {
            ownPages = listOf(BoardPage(listOf(sampleRow()), null))
        }
        var opened: LapId? = null
        compose.setContent {
            LapCraftTheme {
                CommunityScreen(onOpenLap = { opened = it }, accountApi = api, signedIn = true)
            }
        }

        compose.onNodeWithText("Yours").performClick()
        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithTag("yours-download-lap-1").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithTag("yours-download-lap-1").performClick()

        compose.waitUntil(TIMEOUT) { opened != null }
        assertEquals(LapId("lap-1"), opened)
        val store = lapStore(context)
        val record = store.load(LapId("lap-1"))
        assertNotNull(record)
        assertEquals(LapOrigin.Captured, record?.origin)
        assertEquals(
            PublishedRef("lap-1", "2026-12-11T20:00:10.000Z", "account-1"),
            record?.published,
        )
        assertArrayEquals(byteArrayOf(0x47, 0x37), store.readTelemetryBytes(LapId("lap-1")))
    }

    @Test
    fun `Yours shows local upload and unpublish actions`() {
        signedIn()
        seedLocal(
            "local-1",
            PublishedRef("lap-1", "2026-12-11T20:00:10.000Z", "account-1"),
        )
        val api = FakeApi().apply {
            ownPages = listOf(BoardPage(listOf(sampleRow()), null))
        }
        compose.setContent {
            LapCraftTheme {
                CommunityScreen(onOpenLap = {}, accountApi = api, signedIn = true)
            }
        }

        compose.onNodeWithText("Yours").performClick()
        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithTag("yours-unpublish-local-1").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithTag("yours-unpublish-local-1").assertExists()
        compose.onNodeWithTag("yours-upload-local-1").assertExists()
        assertEquals(0, compose.onAllNodesWithTag("yours-download-lap-1").fetchSemanticsNodes().size)
    }

    @Test
    fun `Yours loads every own-laps page before showing rows`() {
        signedIn()
        val api = FakeApi().apply {
            ownPages = listOf(
                BoardPage(listOf(sampleRow("lap-1")), "cursor-1"),
                BoardPage(listOf(sampleRow("lap-2")), null),
            )
        }
        compose.setContent {
            LapCraftTheme {
                CommunityScreen(onOpenLap = {}, accountApi = api, signedIn = true)
            }
        }

        compose.onNodeWithText("Yours").performClick()
        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithTag("yours-download-lap-1").fetchSemanticsNodes().isNotEmpty() &&
                compose.onAllNodesWithTag("yours-download-lap-2").fetchSemanticsNodes().isNotEmpty()
        }
        assertEquals(listOf(null, "cursor-1"), api.ownCursors)
    }

    @Test
    fun `a local lap published by another account is absent from Yours`() {
        signedIn("acct-b")
        seedLocal("local-1", PublishedRef("lap-1", "2026-12-11T20:00:10.000Z", "acct-a"))
        val api = FakeApi()
        compose.setContent {
            LapCraftTheme {
                CommunityScreen(onOpenLap = {}, accountApi = api, signedIn = true)
            }
        }

        compose.onNodeWithText("Yours").performClick()
        compose.waitUntil(TIMEOUT) { api.ownCursors.isNotEmpty() }
        compose.waitForIdle()
        compose.onNodeWithText("No published laps yet. Publish one from its edit sheet or the lap row menu.")
            .assertExists()
        assertEquals(0, compose.onAllNodesWithTag("yours-unpublish-local-1").fetchSemanticsNodes().size)
    }

    @Test
    fun `Unpublish from Yours clears the matching local ref and reloads the server list`() {
        signedIn()
        seedLocal(
            "local-1",
            PublishedRef("lap-1", "2026-12-11T20:00:10.000Z", "account-1"),
        )
        val api = FakeApi().apply {
            ownPages = listOf(BoardPage(listOf(sampleRow()), null))
        }
        val store = lapStore(context)
        compose.setContent {
            LapCraftTheme {
                CommunityScreen(onOpenLap = {}, accountApi = api, signedIn = true)
            }
        }

        compose.onNodeWithText("Yours").performClick()
        compose.waitUntil(TIMEOUT) {
            compose.onAllNodesWithTag("yours-unpublish-local-1").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithTag("yours-unpublish-local-1").performClick()

        compose.waitUntil(TIMEOUT) { store.load(LapId("local-1"))?.published == null }
        compose.waitUntil(TIMEOUT) { api.ownCursors.size >= 2 }
        assertNull(store.load(LapId("local-1"))?.published)
        assertTrue(api.ownCursors.size >= 2)
    }

    private fun signedIn(accountId: String = "account-1") {
        val tokens = AccountTokenStore(context)
        tokens.save("token")
        tokens.saveAccountId(accountId)
    }

    private fun seedLocal(localId: String, published: PublishedRef) {
        val store = lapStore(context)
        val id = LapId(localId)
        store.writeRestored(
            id,
            sampleRecord(published.id).copy(
                origin = LapOrigin.Captured,
                published = published,
            ),
            byteArrayOf(0x47, 0x37),
        )
        File(store.lapDir(id), "replay.mp4").writeText("video")
    }

    private class FakeApi : CommunityApi {
        var lastQuery: String? = null
        var ownPages: List<BoardPage> = emptyList()
        val ownCursors = mutableListOf<String?>()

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
            return CommunityOutcome.Ok(BoardPage(listOf(sampleRow()), null))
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
            return CommunityOutcome.Ok(FetchedLap(serverId, sampleRecord(serverId), byteArrayOf(0x47, 0x37)))
        }

        override suspend fun requestCode(email: String) = CommunityOutcome.Ok(Unit)
        override suspend fun signIn(email: String, code: String) = CommunityOutcome.Ok("token")
        override suspend fun me() = CommunityOutcome.Ok(AccountProfile("account-1", "driver@example.com", null))
        override suspend fun setPsn(psn: String?) =
            CommunityOutcome.Ok(AccountProfile("account-1", "driver@example.com", psn))

        override suspend fun ownLaps(cursor: String?): CommunityOutcome<BoardPage> {
            ownCursors += cursor
            val page = ownPages.getOrNull(ownCursors.size - 1) ?: BoardPage(emptyList(), null)
            return CommunityOutcome.Ok(page)
        }

        override suspend fun settings(): CommunityOutcome<Map<String, String>> = CommunityOutcome.Ok(emptyMap())
        override suspend fun putSettings(values: Map<String, String>) = CommunityOutcome.Ok(values)
        override suspend fun createDraft(record: LapRecord, serverId: String) = CommunityOutcome.Ok(Unit)
        override suspend fun uploadTelemetry(record: LapRecord, serverId: String, bytes: ByteArray) =
            CommunityOutcome.Ok(Unit)

        override suspend fun publish(serverId: String) =
            CommunityOutcome.Ok(PublishedLap(serverId, null))

        override suspend fun unpublish(serverId: String) = CommunityOutcome.Ok(Unit)
    }

    private companion object {
        const val TIMEOUT = 5_000L
    }
}

private fun sampleRow(id: String = "lap-1") = BoardLap(
    id = id,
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

private fun sampleRecord(id: String) = LapRecord(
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
