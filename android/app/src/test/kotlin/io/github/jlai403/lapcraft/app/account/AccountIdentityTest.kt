package io.github.jlai403.lapcraft.app.account

import android.app.Application
import android.content.Context
import androidx.test.core.app.ApplicationProvider
import io.github.jlai403.lapcraft.community.api.AccountProfile
import io.github.jlai403.lapcraft.community.api.BoardPage
import io.github.jlai403.lapcraft.community.api.BoardSort
import io.github.jlai403.lapcraft.community.api.ClipPart
import io.github.jlai403.lapcraft.community.api.ClipTicket
import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.community.api.FetchedLap
import io.github.jlai403.lapcraft.community.api.PublishedLap
import io.github.jlai403.lapcraft.core.events.EventKind
import io.github.jlai403.lapcraft.core.session.LapRecord
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class AccountIdentityTest {
    private val context: Context get() = ApplicationProvider.getApplicationContext()
    private lateinit var tokens: AccountTokenStore
    private lateinit var api: FakeApi

    @Before
    fun setUp() {
        context.getSharedPreferences("account", Context.MODE_PRIVATE).edit().clear().commit()
        tokens = AccountTokenStore(context, PlainTokenCipher())
        api = FakeApi()
    }

    @Test
    fun `returns the stored account id without calling me`() = runBlocking {
        tokens.save("token")
        tokens.saveAccountId("account-1")

        val result = ensureAccountId(api, tokens)

        assertEquals("account-1", result)
        assertEquals(0, api.meCalls)
    }

    @Test
    fun `fetches and stores the id when only a token is stored`() = runBlocking {
        tokens.save("token")

        val result = ensureAccountId(api, tokens)

        assertEquals("account-1", result)
        assertEquals("account-1", tokens.accountId())
        assertEquals(1, api.meCalls)
    }

    @Test
    fun `unauthorized clears the token and returns null`() = runBlocking {
        tokens.save("token")
        api.meResult = CommunityOutcome.Refused("unauthorized")

        val result = ensureAccountId(api, tokens)

        assertNull(result)
        assertNull(tokens.token())
        assertNull(tokens.accountId())
    }

    @Test
    fun `no token returns null without calling me`() = runBlocking {
        val result = ensureAccountId(api, tokens)

        assertNull(result)
        assertEquals(0, api.meCalls)
    }

    @Test
    fun `a failed me resolves unavailable and keeps the token`() = runBlocking {
        tokens.save("token")
        api.meResult = CommunityOutcome.Failed("Could not reach the community.")

        val result = resolveAccountId(api, tokens)

        assertEquals(AccountIdentity.Unavailable("Could not reach the community."), result)
        assertEquals("token", tokens.token())
        assertNull(tokens.accountId())
    }

    @Test
    fun `a stored account id resolves without calling me`() = runBlocking {
        tokens.save("token")
        tokens.saveAccountId("account-1")

        val result = resolveAccountId(api, tokens)

        assertEquals(AccountIdentity.Resolved("account-1"), result)
        assertEquals(0, api.meCalls)
    }

    private class PlainTokenCipher : TokenCipher {
        override fun seal(value: String): String = "sealed:$value"
        override fun open(sealed: String): String = sealed.removePrefix("sealed:")
    }

    private class FakeApi : CommunityApi {
        var meResult: CommunityOutcome<AccountProfile> =
            CommunityOutcome.Ok(AccountProfile("account-1", "driver@example.com", null))
        var meCalls = 0

        override suspend fun me(): CommunityOutcome<AccountProfile> {
            meCalls++
            return meResult
        }

        override suspend fun requestCode(email: String) = CommunityOutcome.Ok(Unit)
        override suspend fun signIn(email: String, code: String) = CommunityOutcome.Ok("token")
        override suspend fun setPsn(psn: String?) =
            CommunityOutcome.Ok(AccountProfile("account-1", "driver@example.com", psn))
        override suspend fun settings(): CommunityOutcome<Map<String, String>> = CommunityOutcome.Ok(emptyMap())
        override suspend fun putSettings(values: Map<String, String>) = CommunityOutcome.Ok(values)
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
        override suspend fun publish(serverId: String) = CommunityOutcome.Ok(PublishedLap(serverId, null))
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
