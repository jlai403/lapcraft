package io.github.jlai403.lapcraft.app.ui

import android.app.Application
import androidx.compose.foundation.layout.width
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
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
        onCursorSeek: (Long) -> Unit = {},
        onStartChange: (Long) -> Unit = {},
    ) {
        compose.setContent {
            LapCraftTheme {
                TrimStrip(
                    durationMs = 60_000,
                    startMs = startMs,
                    endMs = startMs?.plus(20_000),
                    cursorMs = 12_000,
                    frames = null,
                    enabled = enabled,
                    hapticsEnabled = false,
                    onCursorSeek = onCursorSeek,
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
    fun `a drag away from the start marker moves the cursor`() {
        var seeks = 0
        strip(onCursorSeek = { seeks++ })
        compose.onNodeWithTag("trim-strip").performTouchInput { swipeRight() }
        assertTrue(seeks > 0)
    }

    @Test
    fun `a disabled strip ignores touches`() {
        var seeks = 0
        var starts = 0
        strip(enabled = false, onCursorSeek = { seeks++ }, onStartChange = { starts++ })
        compose.onNodeWithTag("trim-strip").performTouchInput { swipeRight() }
        assertEquals(0, seeks)
        assertEquals(0, starts)
    }

    @Test
    fun `a strip with no start reports no start change`() {
        var starts = 0
        strip(startMs = null, onStartChange = { starts++ })
        compose.onNodeWithTag("trim-strip").performTouchInput { swipeRight() }
        assertEquals(0, starts)
    }

    @Test
    fun `dragging the start marker reports clamped starts and never seeks`() {
        val starts = mutableListOf<Long>()
        var seeks = 0
        strip(onCursorSeek = { seeks++ }, onStartChange = { starts += it })
        val widthPx = 320f * compose.density.density
        val startX = widthPx * 10_000f / 60_000f
        compose.onNodeWithTag("trim-strip").performTouchInput {
            down(Offset(startX, center.y))
            moveTo(Offset(widthPx, center.y))
            up()
        }
        assertTrue(starts.isNotEmpty())
        assertTrue("starts $starts", starts.all { it <= 40_000L })
        assertEquals(0, seeks)
    }

    @Test
    fun `dragging from the out marker only scrubs`() {
        var starts = 0
        var seeks = 0
        strip(onCursorSeek = { seeks++ }, onStartChange = { starts++ })
        val widthPx = 320f * compose.density.density
        val outX = widthPx * 30_000f / 60_000f
        compose.onNodeWithTag("trim-strip").performTouchInput {
            down(Offset(outX, center.y))
            moveTo(Offset(outX - 40f, center.y))
            up()
        }
        assertEquals(0, starts)
        assertTrue(seeks > 0)
    }
}
