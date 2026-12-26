package io.github.jlai403.lapcraft.app.publish

import android.app.Application
import android.content.Context
import androidx.test.core.app.ApplicationProvider
import io.github.jlai403.lapcraft.app.catalog.lapStore
import io.github.jlai403.lapcraft.app.profile.DriverProfileStore
import io.github.jlai403.lapcraft.app.settings.SettingsStore
import io.github.jlai403.lapcraft.core.profile.DriverProfile
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapRecord
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class AutoPublishTest {
    private val context: Context get() = ApplicationProvider.getApplicationContext()

    @Before
    fun clearState() {
        context.getSharedPreferences("settings", Context.MODE_PRIVATE).edit().clear().commit()
        DriverProfileStore(context).clear()
        PublishRuntime.initialize(context)
    }

    @Test
    fun `auto publish is off by default and stays local`() {
        val settings = SettingsStore(context)
        assertFalse(settings.autoPublish)
        assertFalse(settings.autoPublishPromptShown)
        assertFalse(settings.autoPublishPromptPending)

        val store = lapStore(context)
        val lapId = LapId("lap-default-off")
        saveLap(store, lapId, record())
        AutoPublish.lapSaved(context, lapId)

        assertFalse(PublishRuntime.jobs.value.any { it.lapId == lapId.value })
    }

    @Test
    fun `policy accepts an owned captured lap with track and telemetry`() {
        val store = lapStore(context)
        DriverProfileStore(context).setOwner(DriverProfile("driver_one", "Driver One", null))
        val lapId = LapId("lap-eligible")
        saveLap(store, lapId, record())

        assertTrue(AutoPublish.eligibleLap(context, store, lapId, record(), "acct-a"))
    }

    @Test
    fun `policy rejects fetched published unowned and incomplete laps`() {
        val store = lapStore(context)
        DriverProfileStore(context).setOwner(DriverProfile("driver_one", "Driver One", null))
        val lapId = LapId("lap-ineligible")
        val base = record()
        saveLap(store, lapId, base)

        assertFalse(AutoPublish.eligibleLap(context, store, lapId, base.copy(origin = LapOrigin.Fetched), "acct-a"))
        assertFalse(AutoPublish.eligibleLap(context, store, lapId, base.copy(published = io.github.jlai403.lapcraft.core.session.PublishedRef("lap-remote", accountId = "acct-a")), "acct-a"))
        assertFalse(AutoPublish.eligibleLap(context, store, lapId, base.copy(trackId = ""), "acct-a"))
        assertFalse(AutoPublish.eligibleLap(context, store, lapId, base.copy(driverPsnId = "someone_else"), "acct-a"))

        File(store.lapDir(lapId), "lap.gt7lap").delete()
        assertFalse(AutoPublish.eligibleLap(context, store, lapId, base, "acct-a"))
    }

    private fun saveLap(store: io.github.jlai403.lapcraft.core.session.LapStore, lapId: LapId, record: LapRecord) {
        store.save(lapId, record)
        store.writeSamples(lapId, emptyList())
    }

    private fun record() = LapRecord(
        capturedAt = "2026-12-25T10:00:00Z",
        lapTimeMs = 95_842,
        trackId = "6e378b",
        trackLabel = "Suzuka Circuit",
        carCode = 3529,
        carName = "Dallara SF23",
        startTickNanos = 1_000,
        endTickNanos = 95_843_000_000,
        driverPsnId = "driver_one",
    )
}
