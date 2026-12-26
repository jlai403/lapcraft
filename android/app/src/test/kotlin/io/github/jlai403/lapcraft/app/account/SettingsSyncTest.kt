package io.github.jlai403.lapcraft.app.account

import android.app.Application
import android.content.Context
import androidx.test.core.app.ApplicationProvider
import io.github.jlai403.lapcraft.app.settings.LibraryGrouping
import io.github.jlai403.lapcraft.app.settings.ReplayPreset
import io.github.jlai403.lapcraft.app.settings.SettingsStore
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
import io.github.jlai403.lapcraft.core.events.EventKind
import io.github.jlai403.lapcraft.core.session.LapRecord
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class SettingsSyncTest {
    private val context: Context get() = ApplicationProvider.getApplicationContext()
    private lateinit var settings: SettingsStore
    private lateinit var api: FakeApi

    @Before
    fun setUp() {
        context.getSharedPreferences("settings", Context.MODE_PRIVATE).edit().clear().commit()
        context.getSharedPreferences("settings_sync", Context.MODE_PRIVATE).edit().clear().commit()
        settings = SettingsStore(context)
        api = FakeApi()
    }

    private fun sync() = SettingsSync(context, settings, { true }, { api }, debounceMs = 0)

    @Test
    fun `the first sync adopts the account and pushes only unknown keys`() {
        settings.imperialUnits = true
        settings.eventTags = true
        api.remote = mutableMapOf(
            "imperial_units" to "false",
            "chart_window_seconds" to "10",
        )

        runBlocking { sync().merge() }

        assertFalse(settings.imperialUnits)
        assertEquals(10, settings.chartWindowSeconds)
        assertEquals(listOf(mapOf("event_tags" to "true")), api.puts)
    }

    @Test
    fun `a later change pushes only the changed key`() {
        runBlocking { sync().merge() }
        settings.telemetryHud = false

        runBlocking { sync().syncNow() }

        assertEquals(listOf(mapOf("telemetry_hud" to "false")), api.puts)
    }

    @Test
    fun `a merge adopts a remote change without pushing`() {
        runBlocking { sync().merge() }
        api.remote["chart_window_seconds"] = "2"

        runBlocking { sync().merge() }

        assertEquals(2, settings.chartWindowSeconds)
        assertTrue(api.puts.isEmpty())
    }

    @Test
    fun `turning sync off makes no calls`() {
        settings.syncSettings = false

        runBlocking { sync().merge() }

        assertTrue(api.calls == 0)
    }

    @Test
    fun `values from a newer build are ignored`() {
        api.remote = mutableMapOf(
            "replay_preset" to "Bogus",
            "chart_window_seconds" to "99",
            "library_grouping" to "Sideways",
        )

        runBlocking { sync().merge() }

        assertEquals(ReplayPreset.Balanced, settings.replayPreset)
        assertEquals(5, settings.chartWindowSeconds)
        assertEquals(LibraryGrouping.Event, settings.libraryGrouping)
    }

    private class FakeApi : CommunityApi {
        var remote: MutableMap<String, String> = mutableMapOf()
        val puts = mutableListOf<Map<String, String>>()
        var calls = 0

        override suspend fun settings(): CommunityOutcome<Map<String, String>> {
            calls++
            return CommunityOutcome.Ok(remote.toMap())
        }

        override suspend fun putSettings(values: Map<String, String>): CommunityOutcome<Map<String, String>> {
            calls++
            puts += values
            remote.putAll(values)
            return CommunityOutcome.Ok(remote.toMap())
        }

        override suspend fun requestCode(email: String) = CommunityOutcome.Ok(Unit)
        override suspend fun signIn(email: String, code: String) = CommunityOutcome.Ok("token")
        override suspend fun me() = CommunityOutcome.Ok(AccountProfile("account-1", "driver@example.com", null))
        override suspend fun setPsn(psn: String?) =
            CommunityOutcome.Ok(AccountProfile("account-1", "driver@example.com", psn))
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
}
