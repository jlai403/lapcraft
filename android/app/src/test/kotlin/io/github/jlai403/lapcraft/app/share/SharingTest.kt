package io.github.jlai403.lapcraft.app.share

import android.app.Application
import android.content.Context
import androidx.core.content.FileProvider
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class SharingTest {
    private val context: Context get() = ApplicationProvider.getApplicationContext()

    @Test
    fun `a lap replay under files laps can be shared`() {
        val dir = File(context.filesDir, "laps/seed-suzuka-01").apply { mkdirs() }
        val replay = File(dir, "replay.mp4").apply { writeText("not really a replay") }

        val uri = FileProvider.getUriForFile(context, "${context.packageName}.files", replay)

        assertTrue(uri.toString().contains("laps"))
    }
}
