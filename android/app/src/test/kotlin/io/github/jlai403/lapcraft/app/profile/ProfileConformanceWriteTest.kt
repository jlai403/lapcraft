package io.github.jlai403.lapcraft.app.profile

import android.app.Application
import android.content.Context
import androidx.test.core.app.ApplicationProvider
import io.github.jlai403.lapcraft.core.profile.DriverProfile
import io.github.jlai403.lapcraft.core.session.LibraryArchive
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.nio.file.Files
import java.nio.file.Path
import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.util.Locale

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class ProfileConformanceWriteTest {
    private val json = Json { prettyPrint = true; encodeDefaults = true }
    private val context: Context get() = ApplicationProvider.getApplicationContext()

    @Serializable
    private data class NormalizeCase(
        val name: String,
        val input: DriverProfile,
        val expected: DriverProfile,
    )

    @Serializable
    private data class ArchiveCase(
        val name: String,
        val input: DriverProfile,
        val expected: Boolean,
    )

    @Serializable
    private data class SaveMergeCase(
        val name: String,
        val existing: DriverProfile?,
        val incoming: DriverProfile,
        val expected: DriverProfile,
    )

    @Serializable
    private data class RatingLabelCase(
        val name: String,
        val profile: DriverProfile,
        val expected: String?,
    )

    @Serializable
    private data class RatingAgeCase(
        val name: String,
        val profile: DriverProfile,
        val nowMs: Long,
        val offsetSeconds: Int,
        val expected: String?,
    )

    @Serializable
    private data class RefreshCase(
        val name: String,
        val profile: DriverProfile,
        val nowMs: Long,
        val expectRating: Boolean,
        val maxAgeMs: Long,
        val expected: Boolean,
    )

    @Serializable
    private data class RulesFixture(
        val normalize: List<NormalizeCase>,
        val validArchive: List<ArchiveCase>,
        val saveMerge: List<SaveMergeCase>,
        val ratingLabels: List<RatingLabelCase>,
        val ratingAgeLabels: List<RatingAgeCase>,
        val needsRefresh: List<RefreshCase>,
    )

    @Serializable
    private data class ApiBatchCase(
        val name: String,
        val json: String,
        val requested: List<String>,
        val expected: List<DriverProfile>,
    )

    @Serializable
    private data class ApiSingleCase(
        val name: String,
        val json: String,
        val psnId: String,
        val expected: DriverProfile?,
        val expectedError: String?,
    )

    @Serializable
    private data class HtmlCase(
        val name: String,
        val html: String,
        val psnId: String,
        val expected: DriverProfile?,
        val expectedError: String?,
    )

    @Serializable
    private data class ParsingFixture(
        val apiBatch: List<ApiBatchCase>,
        val apiSingle: List<ApiSingleCase>,
        val html: List<HtmlCase>,
    )

    private val normalizeMethod = DriverProfileStore::class.java
        .getDeclaredMethod("normalize", DriverProfile::class.java)
        .apply { isAccessible = true }

    private val validProfileMethod = LibraryArchive::class.java
        .getDeclaredMethod("validProfile", DriverProfile::class.java)
        .apply { isAccessible = true }

    private val parseApiProfilesMethod = GridStatsProfileClient::class.java
        .getDeclaredMethod("parseApiProfiles", String::class.java, List::class.java)
        .apply { isAccessible = true }

    private fun normalize(store: DriverProfileStore, profile: DriverProfile): DriverProfile =
        normalizeMethod.invoke(store, profile) as DriverProfile

    private fun validProfile(profile: DriverProfile): Boolean =
        validProfileMethod.invoke(LibraryArchive, profile) as Boolean

    @Suppress("UNCHECKED_CAST")
    private fun parseApiProfiles(jsonText: String, requested: List<String>): List<DriverProfile> =
        parseApiProfilesMethod.invoke(GridStatsProfileClient(), jsonText, requested) as List<DriverProfile>

    private fun normalizeCase(name: String, input: DriverProfile): NormalizeCase =
        NormalizeCase(name, input, normalize(DriverProfileStore(context), input))

    private fun archiveCase(name: String, input: DriverProfile): ArchiveCase =
        ArchiveCase(name, input, validProfile(input))

    private fun mergeCase(name: String, existing: DriverProfile?, incoming: DriverProfile): SaveMergeCase {
        val store = DriverProfileStore(context)
        store.clear()
        if (existing != null) store.save(existing)
        store.save(incoming)
        val expected = store.profiles().single()
        return SaveMergeCase(name, existing, incoming, expected)
    }

    private fun ratingLabelCase(name: String, profile: DriverProfile): RatingLabelCase =
        RatingLabelCase(name, profile, profile.ratingLabel())

    private fun ageLabelForZone(profile: DriverProfile, nowMs: Long, offsetSeconds: Int): String? {
        val rating = profile.ratingLabel() ?: return null
        val stamp = profile.fetchedAtMs ?: return rating
        val ageMs = (nowMs - stamp).coerceAtLeast(0L)
        if (ageMs < 24L * 60 * 60 * 1000) return profile.ratingWithAgeLabel(nowMs)
        val formatter = DateTimeFormatter.ofPattern("MMM d", Locale.UK)
            .withZone(ZoneOffset.ofTotalSeconds(offsetSeconds))
        return "$rating · updated ${formatter.format(Instant.ofEpochMilli(stamp))}"
    }

    private fun ratingAgeCase(name: String, profile: DriverProfile, nowMs: Long, offsetSeconds: Int): RatingAgeCase =
        RatingAgeCase(name, profile, nowMs, offsetSeconds, ageLabelForZone(profile, nowMs, offsetSeconds))

    private fun refreshCase(
        name: String,
        profile: DriverProfile,
        nowMs: Long,
        expectRating: Boolean,
        maxAgeMs: Long,
    ): RefreshCase =
        RefreshCase(name, profile, nowMs, expectRating, maxAgeMs, profile.needsRefresh(nowMs, expectRating, maxAgeMs))

    private fun rulesFixture(): RulesFixture {
        val now = Instant.parse("2026-12-24T12:00:00Z").toEpochMilli()
        val ratings = listOf("B", "S")
        val normalize = listOf(
            normalizeCase(
                "trims psn and nickname and uppercases country",
                DriverProfile("  driver_test  ", "  Driver One  ", "jp"),
            ),
            normalizeCase(
                "empty nickname falls back to trimmed psn",
                DriverProfile("  driver_test  ", "   ", null),
            ),
            normalizeCase(
                "invalid country length is dropped",
                DriverProfile("driver_test", "Driver One", "jpn"),
            ),
            normalizeCase(
                "invalid country characters are dropped",
                DriverProfile("driver_test", "Driver One", "j1"),
            ),
            normalizeCase(
                "country is trimmed and uppercased",
                DriverProfile("driver_test", "Driver One", " gb "),
            ),
            normalizeCase(
                "ratings are trimmed and uppercased",
                DriverProfile("driver_test", "Driver One", "JP", dr = " b+ ", sr = " s "),
            ),
            normalizeCase(
                "ratings longer than three characters are dropped",
                DriverProfile("driver_test", "Driver One", "JP", dr = "abcd", sr = "  "),
            ),
            normalizeCase(
                "empty ratings are dropped",
                DriverProfile("driver_test", "Driver One", "JP", dr = "", sr = "   "),
            ),
        )
        assertEquals("Driver One", normalize[0].expected.nickname)
        assertEquals("driver_test", normalize[1].expected.nickname)
        assertNull(normalize[2].expected.countryCode)
        assertNull(normalize[3].expected.countryCode)
        assertEquals("GB", normalize[4].expected.countryCode)
        assertEquals("B+", normalize[5].expected.dr)
        assertEquals("S", normalize[5].expected.sr)
        assertNull(normalize[6].expected.dr)
        assertNull(normalize[6].expected.sr)
        assertNull(normalize[7].expected.dr)

        val validArchive = listOf(
            archiveCase(
                "missing ratings and country are valid",
                DriverProfile("driver_test", "Driver One", null),
            ),
            archiveCase(
                "max length fields are valid",
                DriverProfile("p".repeat(64), "n".repeat(64), "JP", dr = "A+", sr = "S", fetchedAtMs = now),
            ),
            archiveCase(
                "blank psn is invalid",
                DriverProfile("   ", "Driver One", "JP", dr = "B", sr = "S"),
            ),
            archiveCase(
                "psn over 64 characters is invalid",
                DriverProfile("p".repeat(65), "Driver One", "JP", dr = "B", sr = "S"),
            ),
            archiveCase(
                "nickname over 64 characters is invalid",
                DriverProfile("driver_test", "n".repeat(65), "JP", dr = "B", sr = "S"),
            ),
            archiveCase(
                "lowercase country is invalid",
                DriverProfile("driver_test", "Driver One", "jp", dr = "B", sr = "S"),
            ),
            archiveCase(
                "country with non letter is invalid",
                DriverProfile("driver_test", "Driver One", "J1", dr = "B", sr = "S"),
            ),
            archiveCase(
                "empty dr is invalid",
                DriverProfile("driver_test", "Driver One", "JP", dr = "", sr = "S"),
            ),
            archiveCase(
                "dr over three characters is invalid",
                DriverProfile("driver_test", "Driver One", "JP", dr = "ABCD", sr = "S"),
            ),
            archiveCase(
                "empty sr is invalid",
                DriverProfile("driver_test", "Driver One", "JP", dr = "B", sr = ""),
            ),
            archiveCase(
                "sr over three characters is invalid",
                DriverProfile("driver_test", "Driver One", "JP", dr = "B", sr = "ABCD"),
            ),
        )
        assertTrue(validArchive[0].expected)
        assertTrue(validArchive[1].expected)
        assertTrue(validArchive.drop(2).none { it.expected })

        val saveMerge = listOf(
            mergeCase(
                "new profile is stored normalized",
                null,
                DriverProfile("  driver_test  ", " Driver One ", " jp ", dr = " b ", sr = " s "),
            ),
            mergeCase(
                "null incoming ratings and stamp preserve existing values and notFound is replaced",
                DriverProfile(
                    "driver_test",
                    "Driver One",
                    "JP",
                    dr = ratings[0],
                    sr = ratings[1],
                    fetchedAtMs = now,
                    notFound = true,
                ),
                DriverProfile("driver_test", "Updated Name", null),
            ),
            mergeCase(
                "incoming ratings and stamp replace existing values",
                DriverProfile("driver_test", "Driver One", "JP", dr = "B", sr = "S", fetchedAtMs = now),
                DriverProfile("driver_test", "Driver One", "jp", dr = " a+ ", sr = null, fetchedAtMs = now + 5_000),
            ),
            mergeCase(
                "psn matching is case insensitive",
                DriverProfile("Driver_Test", "Old Name", "JP", dr = "B", sr = "S", fetchedAtMs = now),
                DriverProfile("driver_test", "Case Updated", "jp"),
            ),
            mergeCase(
                "incoming notFound replaces existing false",
                DriverProfile("driver_test", "Driver One", "JP", dr = "B", sr = "S", fetchedAtMs = now),
                DriverProfile("driver_test", "Driver One", null, notFound = true),
            ),
        )
        assertEquals(ratings[0], saveMerge[1].expected.dr)
        assertEquals(ratings[1], saveMerge[1].expected.sr)
        assertEquals(now, saveMerge[1].expected.fetchedAtMs)
        assertEquals(false, saveMerge[1].expected.notFound)
        assertEquals("A+", saveMerge[2].expected.dr)
        assertEquals("S", saveMerge[2].expected.sr)
        assertEquals(now + 5_000, saveMerge[2].expected.fetchedAtMs)
        assertEquals("driver_test", saveMerge[3].expected.psnId)
        assertEquals("Case Updated", saveMerge[3].expected.nickname)
        assertTrue(saveMerge[4].expected.notFound)

        val ratingLabels = listOf(
            ratingLabelCase(
                "joins dr and sr",
                DriverProfile("driver_test", "Driver One", "JP", dr = "B", sr = "S"),
            ),
            ratingLabelCase(
                "dr only",
                DriverProfile("driver_test", "Driver One", "JP", dr = "B"),
            ),
            ratingLabelCase(
                "sr only",
                DriverProfile("driver_test", "Driver One", "JP", sr = "S"),
            ),
            ratingLabelCase(
                "no ratings",
                DriverProfile("driver_test", "Driver One", "JP"),
            ),
        )
        assertEquals("DR (B) · SR (S)", ratingLabels[0].expected)
        assertEquals("DR (B)", ratingLabels[1].expected)
        assertEquals("SR (S)", ratingLabels[2].expected)
        assertNull(ratingLabels[3].expected)

        val noRating = DriverProfile("driver_test", "Driver One", "JP", fetchedAtMs = now)
        val rated = DriverProfile("driver_test", "Driver One", "JP", dr = "B", sr = "S")
        val fetched = rated.copy(fetchedAtMs = now)
        val oldStamp = Instant.parse("2026-11-05T12:00:00Z").toEpochMilli()
        val boundaryStamp = Instant.parse("2026-11-30T23:30:00Z").toEpochMilli()
        val ratingAgeLabels = listOf(
            ratingAgeCase("no rating has no label", DriverProfile("driver_test", "Driver One", "JP", fetchedAtMs = now), now, 0),
            ratingAgeCase("rating without stamp has no age", rated, now, 0),
            ratingAgeCase("fresh fetch is just now", fetched, now, 0),
            ratingAgeCase("59 seconds is still just now", withStamp(fetched, now - 59_000), now, 0),
            ratingAgeCase("one minute", withStamp(fetched, now - 60_000), now, 0),
            ratingAgeCase("59 minutes", withStamp(fetched, now - 59 * 60_000), now, 0),
            ratingAgeCase("one hour", withStamp(fetched, now - 60 * 60_000), now, 0),
            ratingAgeCase("23 hours", withStamp(fetched, now - 23 * 60 * 60_000), now, 0),
            ratingAgeCase("24 hours uses month day", withStamp(fetched, oldStamp), oldStamp + 24 * 60 * 60_000, 0),
            ratingAgeCase(
                "positive offset crosses to next day",
                withStamp(fetched, boundaryStamp),
                boundaryStamp + 25 * 60 * 60_000,
                3_600,
            ),
            ratingAgeCase(
                "negative offset stays on previous day",
                withStamp(fetched, boundaryStamp),
                boundaryStamp + 25 * 60 * 60_000,
                -3_600,
            ),
            ratingAgeCase("future stamp clamps to just now", withStamp(fetched, now + 10_000), now, 0),
        )
        assertNull(ratingAgeLabels[0].expected)
        assertEquals("DR (B) · SR (S)", ratingAgeLabels[1].expected)
        assertEquals("DR (B) · SR (S) · updated just now", ratingAgeLabels[2].expected)
        assertEquals("DR (B) · SR (S) · updated 1 min ago", ratingAgeLabels[4].expected)
        assertEquals("DR (B) · SR (S) · updated 1 h ago", ratingAgeLabels[6].expected)
        assertEquals("DR (B) · SR (S) · updated Nov 5", ratingAgeLabels[8].expected)
        assertEquals("DR (B) · SR (S) · updated Dec 1", ratingAgeLabels[9].expected)
        assertEquals("DR (B) · SR (S) · updated Nov 30", ratingAgeLabels[10].expected)

        val day = 24L * 60 * 60 * 1000
        val needsRefresh = listOf(
            refreshCase(
                "missing stamp needs refresh",
                DriverProfile("driver_test", "Driver One", "JP", dr = "B", sr = "S"),
                now,
                true,
                RATING_MAX_AGE_MS,
            ),
            refreshCase(
                "notFound is fresh within 24 hours",
                DriverProfile("driver_test", "Driver One", "JP", fetchedAtMs = now - day + 1, notFound = true),
                now,
                true,
                RATING_MAX_AGE_MS,
            ),
            refreshCase(
                "notFound is fresh at 24 hours",
                DriverProfile("driver_test", "Driver One", "JP", fetchedAtMs = now - day, notFound = true),
                now,
                true,
                RATING_MAX_AGE_MS,
            ),
            refreshCase(
                "notFound is stale after 24 hours",
                DriverProfile("driver_test", "Driver One", "JP", fetchedAtMs = now - day - 1, notFound = true),
                now,
                true,
                RATING_MAX_AGE_MS,
            ),
            refreshCase(
                "missing expected rating needs refresh",
                DriverProfile("driver_test", "Driver One", "JP", fetchedAtMs = now),
                now,
                true,
                RATING_MAX_AGE_MS,
            ),
            refreshCase(
                "missing rating is fresh when rating is not expected",
                DriverProfile("driver_test", "Driver One", "JP", fetchedAtMs = now),
                now,
                false,
                RATING_MAX_AGE_MS,
            ),
            refreshCase(
                "fresh rating is fresh",
                DriverProfile("driver_test", "Driver One", "JP", dr = "B", sr = "S", fetchedAtMs = now),
                now,
                true,
                RATING_MAX_AGE_MS,
            ),
            refreshCase(
                "rating at max age is fresh",
                DriverProfile(
                    "driver_test",
                    "Driver One",
                    "JP",
                    dr = "B",
                    sr = "S",
                    fetchedAtMs = now - RATING_MAX_AGE_MS,
                ),
                now,
                true,
                RATING_MAX_AGE_MS,
            ),
            refreshCase(
                "rating older than max age needs refresh",
                DriverProfile(
                    "driver_test",
                    "Driver One",
                    "JP",
                    dr = "B",
                    sr = "S",
                    fetchedAtMs = now - RATING_MAX_AGE_MS - 1,
                ),
                now,
                true,
                RATING_MAX_AGE_MS,
            ),
            refreshCase(
                "custom max age is used",
                DriverProfile("driver_test", "Driver One", "JP", dr = "B", sr = "S", fetchedAtMs = now - 10_001),
                now,
                true,
                10_000,
            ),
        )
        assertEquals(
            listOf(true, false, false, true, true, false, false, false, true, true),
            needsRefresh.map { it.expected },
        )

        return RulesFixture(
            normalize = normalize,
            validArchive = validArchive,
            saveMerge = saveMerge,
            ratingLabels = ratingLabels,
            ratingAgeLabels = ratingAgeLabels,
            needsRefresh = needsRefresh,
        )
    }

    private fun withStamp(profile: DriverProfile, stamp: Long): DriverProfile = profile.copy(fetchedAtMs = stamp)

    private fun batchCase(name: String, jsonText: String, requested: List<String>): ApiBatchCase =
        ApiBatchCase(name, jsonText, requested, parseApiProfiles(jsonText, requested))

    private fun singleCase(name: String, jsonText: String, psnId: String): ApiSingleCase {
        val result = runCatching { parseApiProfile(jsonText, psnId) }
        return result.fold(
            onSuccess = { ApiSingleCase(name, jsonText, psnId, it, null) },
            onFailure = { ApiSingleCase(name, jsonText, psnId, null, it.message) },
        )
    }

    private fun htmlCase(name: String, html: String, psnId: String): HtmlCase {
        val result = runCatching { parseGridStatsProfile(html, psnId) }
        return result.fold(
            onSuccess = { HtmlCase(name, html, psnId, it, null) },
            onFailure = { HtmlCase(name, html, psnId, null, it.message) },
        )
    }

    private fun parsingFixture(): ParsingFixture {
        val batchJson = """
            {"status":"complete","count":2,"not_found":["missing_driver"],
             "drivers":[
               {"PSN_ID":" driver_test ","Nickname":" Driver One ","DR":" b+ ","SR":" s ",
                "country_code":" jp ","extra":"ignored"},
               {"PSN_ID":"example_player","Nickname":"   ","DR":null,"SR":"a","country_code":"gb"}
             ]}
        """.trimIndent()
        val batchBlankPsn = """
            {"status":"complete","count":1,"not_found":[],
             "drivers":[{"PSN_ID":"  ","Nickname":" Fallback ","DR":"b","SR":"S","country_code":"jp"}]}
        """.trimIndent()
        val batchDuplicates = """
            {"not_found":[],"drivers":[
              {"PSN_ID":"Driver_Test","Nickname":"First","DR":"B","SR":"S","country_code":"jp"},
              {"PSN_ID":"driver_test","Nickname":"Second","DR":"A","SR":"A","country_code":"gb"}
            ]}
        """.trimIndent()
        val batchMissing = """
            {"status":"complete","count":0,"not_found":["missing_driver"],"drivers":[]}
        """.trimIndent()
        val apiBatch = listOf(
            batchCase("maps drivers and ignores not_found", batchJson, listOf("driver_test", "example_player")),
            batchCase("blank psn falls back to first requested psn", batchBlankPsn, listOf("driver_test")),
            batchCase("duplicate psn entries map in response order", batchDuplicates, listOf("driver_test")),
            batchCase("empty drivers with not_found returns empty", batchMissing, listOf("missing_driver")),
        )
        assertEquals(
            listOf("driver_test", "example_player"),
            apiBatch[0].expected.map { it.psnId },
        )
        assertEquals("Driver One", apiBatch[0].expected[0].nickname)
        assertEquals("JP", apiBatch[0].expected[0].countryCode)
        assertEquals("B+", apiBatch[0].expected[0].dr)
        assertEquals("S", apiBatch[0].expected[0].sr)
        assertEquals("example_player", apiBatch[0].expected[1].nickname)
        assertEquals("A", apiBatch[0].expected[1].sr)
        assertEquals("GB", apiBatch[0].expected[1].countryCode)
        assertEquals("driver_test", apiBatch[1].expected.single().psnId)
        assertEquals("Fallback", apiBatch[1].expected.single().nickname)
        assertEquals(listOf("Driver_Test", "driver_test"), apiBatch[2].expected.map { it.psnId })
        assertTrue(apiBatch[3].expected.isEmpty())

        val singleJson = """
            {"status":"complete","count":3,"not_found":["missing_driver"],
             "drivers":[
               {"PSN_ID":"example_player","Nickname":"Other","DR":"C","SR":"B","country_code":"gb"},
               {"PSN_ID":"Driver_Test","Nickname":"Driver One","DR":" b ","SR":" s ","country_code":" jp "},
               {"PSN_ID":"driver_test","Nickname":"Duplicate","DR":"A","SR":"A","country_code":"us"}
             ]}
        """.trimIndent()
        val singleFallback = """
            {"not_found":[],"drivers":[
              {"PSN_ID":"driver_test","Nickname":"  ","DR":null,"SR":null,"country_code":null}
            ]}
        """.trimIndent()
        val singleMissing = """
            {"status":"complete","count":0,"not_found":["driver_test"],"drivers":[]}
        """.trimIndent()
        val apiSingle = listOf(
            singleCase("matches duplicate psn case insensitively", singleJson, "  driver_test  "),
            singleCase("missing nickname falls back to requested psn", singleFallback, " driver_test "),
            singleCase("missing driver is an error", singleMissing, "driver_test"),
        )
        assertEquals("driver_test", apiSingle[0].expected?.psnId)
        assertEquals("Driver One", apiSingle[0].expected?.nickname)
        assertEquals("JP", apiSingle[0].expected?.countryCode)
        assertEquals("B", apiSingle[0].expected?.dr)
        assertEquals("S", apiSingle[0].expected?.sr)
        assertEquals("driver_test", apiSingle[1].expected?.nickname)
        assertNull(apiSingle[1].expected?.countryCode)
        assertNull(apiSingle[2].expected)
        assertEquals("No GT GridStats profile found for that PSN ID.", apiSingle[2].expectedError)

        val htmlProfile = """
            <h1 class="name"><span>Driver</span> &amp; &#39;One&#x27;</h1>
            <p>driver_test</p>
            <img src="https://flagcdn.com/w20/jp.png" alt="JP">
        """.trimIndent()
        val htmlNoFlag = "<h1>Driver One</h1>"
        val htmlMissing = "<html><body>No profile</body></html>"
        val htmlEmpty = "<h1> <span> </span> </h1>"
        val html = listOf(
            htmlCase("strips child tags, decodes entities and reads flag", htmlProfile, "  driver_test  "),
            htmlCase("missing flag leaves country null", htmlNoFlag, "driver_test"),
            htmlCase("missing h1 is an error", htmlMissing, "driver_test"),
            htmlCase("empty h1 is an error", htmlEmpty, "driver_test"),
        )
        assertEquals("driver_test", html[0].expected?.psnId)
        assertEquals("Driver & 'One'", html[0].expected?.nickname)
        assertEquals("JP", html[0].expected?.countryCode)
        assertEquals("Driver One", html[1].expected?.nickname)
        assertNull(html[1].expected?.countryCode)
        assertNull(html[2].expected)
        assertEquals("GT GridStats profile page did not include a name.", html[2].expectedError)
        assertNull(html[3].expected)
        assertEquals("GT GridStats profile page did not include a name.", html[3].expectedError)

        return ParsingFixture(apiBatch, apiSingle, html)
    }

    private fun verifyFixture(relative: String, canonical: String) {
        val target = System.getenv("LAPCRAFT_WRITE_CONFORMANCE")
        if (target != null) {
            val file = Path.of(target, relative)
            Files.createDirectories(file.parent)
            Files.write(file, canonical.toByteArray())
            return
        }
        val resource = "/$relative"
        val existing = javaClass.getResourceAsStream(resource)?.use { it.readBytes().decodeToString() }
        assertTrue("missing conformance resource $resource", existing != null)
        assertEquals(
            "$relative differs from generated fixture",
            Json.parseToJsonElement(canonical),
            Json.parseToJsonElement(existing!!),
        )
    }

    @Test
    fun `profile rules fixture matches shared corpus`() {
        val canonical = json.encodeToString(RulesFixture.serializer(), rulesFixture()) + "\n"
        verifyFixture("profiles/rules.json", canonical)
    }

    @Test
    fun `profile parsing fixture matches shared corpus`() {
        val canonical = json.encodeToString(ParsingFixture.serializer(), parsingFixture()) + "\n"
        verifyFixture("profiles/parsing.json", canonical)
    }
}
