package io.github.jlai403.lapcraft.app.ui

import android.app.Application
import androidx.compose.foundation.layout.width
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.click
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeRight
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class TrimStripTest {
    @get:Rule
    val compose = createComposeRule()

    private fun strip(
        enabled: Boolean = true,
        startMs: Long? = 10_000,
        onStartChange: (Long) -> Unit = {},
    ) {
        compose.setContent {
            LapCraftTheme {
                TrimStrip(
                    durationMs = 60_000,
                    startMs = startMs,
                    endMs = startMs?.plus(20_000),
                    frames = null,
                    enabled = enabled,
                    hapticsEnabled = false,
                    onStartChange = onStartChange,
                    modifier = Modifier.width(320.dp),
                )
            }
        }
    }

    @Test
    fun `strip names itself for accessibility`() {
        strip()
        compose.onNodeWithTag("trim-strip").assertExists()
        compose.onNodeWithContentDescription("Clip trim").assertExists()
    }

    @Test
    fun `a tap sets the start at the tapped frame`() {
        val starts = mutableListOf<Long>()
        strip(onStartChange = { starts += it })
        val widthPx = 320f * compose.density.density
        compose.onNodeWithTag("trim-strip").performTouchInput {
            click(Offset(widthPx * 0.25f, center.y))
        }
        assertEquals(listOf(15_000L), starts)
    }

    @Test
    fun `dragging the strip moves the start and stops where a lap no longer fits`() {
        val starts = mutableListOf<Long>()
        strip(onStartChange = { starts += it })
        val widthPx = 320f * compose.density.density
        compose.onNodeWithTag("trim-strip").performTouchInput {
            down(Offset(widthPx * 0.5f, center.y))
            moveTo(Offset(widthPx, center.y))
            up()
        }
        assertTrue(starts.isNotEmpty())
        assertTrue("starts $starts", starts.all { it <= 40_000L })
    }

    @Test
    fun `a disabled strip ignores touches`() {
        var starts = 0
        strip(enabled = false, onStartChange = { starts++ })
        compose.onNodeWithTag("trim-strip").performTouchInput {
            swipeRight()
        }
        assertEquals(0, starts)
    }

    @Test
    fun `a strip with no start reports no start change`() {
        var starts = 0
        strip(startMs = null, onStartChange = { starts++ })
        compose.onNodeWithTag("trim-strip").performTouchInput {
            swipeRight()
        }
        assertEquals(0, starts)
    }
}
