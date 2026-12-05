package io.github.jlai403.lapcraft.app.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitTouchSlopOrCancellation
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import io.github.jlai403.lapcraft.app.telemetry.Telemetry
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.onClick
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import io.github.jlai403.lapcraft.core.clip.FrameTimeline
import io.github.jlai403.lapcraft.core.clip.TrimTicks
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.roundToLong

internal const val TRANSPORT_MS = 10_000L

internal val PLAYBACK_SPEEDS = listOf(0.5f, 1f, 1.5f, 2f)

internal fun playbackSpeedLabel(speed: Float): String =
    if (speed % 1f == 0f) "%.0f×".format(speed) else "%.1f×".format(speed)

internal fun nextPlaybackSpeed(speed: Float): Float {
    val current = PLAYBACK_SPEEDS.indexOf(speed).takeIf { it >= 0 }
        ?: PLAYBACK_SPEEDS.indexOf(1f)
    return PLAYBACK_SPEEDS[(current + 1) % PLAYBACK_SPEEDS.size]
}

private val FrameStepWidth = 6.dp

internal class FrameSteps(private var pxPerFrame: Float) {
    private var pendingPx = 0f

    var totalFrames = 0
        private set

    fun framesFor(dxPx: Float): Int {
        pendingPx += dxPx
        val frames = (pendingPx / pxPerFrame).toInt()
        pendingPx -= frames * pxPerFrame
        totalFrames += frames
        return frames
    }

    fun updatePxPerFrame(value: Float) {
        pxPerFrame = value
        pendingPx = 0f
    }

    fun reset(startFrames: Int = 0) {
        pendingPx = 0f
        totalFrames = startFrames
    }
}

@Composable
private fun TransportButton(
    icon: ImageVector,
    description: String,
    enabled: Boolean,
    onClick: () -> Unit,
    primary: Boolean = false,
    size: Dp = if (primary) 64.dp else 52.dp,
    iconSize: Dp = if (primary) 34.dp else 26.dp,
) {
    IconButton(
        onClick = onClick,
        enabled = enabled,
        modifier = Modifier
            .size(size)
            .clip(CircleShape)
            .background(
                if (primary) {
                    MaterialTheme.colorScheme.primary
                } else {
                    MaterialTheme.colorScheme.surfaceVariant
                },
            ),
    ) {
        Icon(
            imageVector = icon,
            contentDescription = description,
            tint = if (primary) {
                MaterialTheme.colorScheme.onPrimary
            } else {
                MaterialTheme.colorScheme.onSurface
            },
            modifier = Modifier.size(iconSize),
        )
    }
}

@Composable
internal fun PlaybackFooter(
    cursorMs: Int,
    endMs: Int,
    frameStepMs: Long,
    enabled: Boolean,
    playing: Boolean,
    looping: Boolean,
    speed: Float,
    events: List<LapEvent>,
    hapticsEnabled: Boolean,
    onScrubStart: () -> Unit,
    onScrub: (Int) -> Unit,
    onScrubEnd: () -> Unit,
    onSeekFraction: (Float) -> Unit,
    onRewind: () -> Unit,
    onPlayPause: () -> Unit,
    onForward: () -> Unit,
    onToggleLoop: () -> Unit,
    onSpeedChange: (Float) -> Unit,
    onStep: (Int) -> Unit = {},
    compact: Boolean = false,
    clockLabel: String = "Lap",
    lapMs: Int? = null,
    frameNumber: Int? = null,
    frameTotal: Int? = null,
    markersMs: List<Long> = emptyList(),
    frameSteps: Boolean = true,
    rewindEnabled: Boolean = true,
    forwardEnabled: Boolean = true,
) {
    val rewind = {
        onRewind()
        Telemetry.capture("playback_rewind")
    }
    val playPause = {
        onPlayPause()
        Telemetry.capture("playback_toggled", mapOf("playing" to !playing, "speed" to speed))
    }
    val forward = {
        onForward()
        Telemetry.capture("playback_forward")
    }
    val toggleLoop = {
        onToggleLoop()
        Telemetry.capture("playback_looped", mapOf("enabled" to !looping))
    }
    val speedChange = { newSpeed: Float ->
        onSpeedChange(newSpeed)
        Telemetry.capture("playback_speed_changed", mapOf("speed" to newSpeed))
    }
    val step = { frames: Int ->
        onStep(frames)
        Telemetry.capture("playback_stepped", mapOf("frames" to frames))
    }
    val scrubStart = {
        onScrubStart()
        Telemetry.capture("ruler_scrub_started")
    }
    val scrubEnd = {
        onScrubEnd()
        Telemetry.capture("ruler_scrub_ended")
    }
    val seekFraction = { fraction: Float ->
        onSeekFraction(fraction)
        Telemetry.capture("ruler_seeked")
    }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .background(MaterialTheme.colorScheme.background),
    ) {
        HorizontalDivider(thickness = 1.dp, color = Hairline)
        if (compact) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(48.dp)
                    .padding(horizontal = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                TransportControls(
                    playing = playing,
                    enabled = enabled,
                    hapticsEnabled = hapticsEnabled,
                    onRewind = rewind,
                    onPlayPause = playPause,
                    onForward = forward,
                    onStep = step,
                    showSteps = frameSteps,
                    rewindEnabled = rewindEnabled,
                    forwardEnabled = forwardEnabled,
                )
                FrameRuler(
                    valueMs = cursorMs.toLong(),
                    startMs = 0,
                    endMs = endMs.toLong(),
                    frameStepMs = frameStepMs,
                    enabled = enabled,
                    onScrubStart = scrubStart,
                    onScrub = onScrub,
                    onScrubEnd = scrubEnd,
                    events = events,
                    showProgress = true,
                    onSeekFraction = seekFraction,
                    markersMs = markersMs,
                    hapticsEnabled = hapticsEnabled,
                    compact = true,
                    modifier = Modifier.weight(1f),
                )
                SpeedCycle(speed = speed, enabled = enabled, onSpeedChange = speedChange)
                LoopButton(looping = looping, enabled = enabled, onToggle = toggleLoop)
            }
        } else {
            Column(
                modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Row(
                        modifier = Modifier.weight(1f),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Text(
                            clockLabel,
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        NumericText(
                            "%s / %s".format(formatMillis(cursorMs.toLong()), lapTimeLabel(endMs)),
                            style = MaterialTheme.typography.titleMedium,
                        )
                    }
                    FilterChip(
                        selected = looping,
                        onClick = toggleLoop,
                        label = { Text("Loop") },
                    )
                    SpeedStepper(speed = speed, onSpeedChange = speedChange)
                }
                lapMs?.let { ms ->
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Text(
                            "Lap",
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        NumericText(
                            lapTimeLabel(ms),
                            style = MaterialTheme.typography.titleMedium,
                        )
                        if (frameNumber != null && frameTotal != null) {
                            Spacer(Modifier.weight(1f))
                            Text(
                                framePositionLabel(frameNumber, frameTotal),
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
                FrameRuler(
                    valueMs = cursorMs.toLong(),
                    startMs = 0,
                    endMs = endMs.toLong(),
                    frameStepMs = frameStepMs,
                    enabled = enabled,
                    onScrubStart = scrubStart,
                    onScrub = onScrub,
                    onScrubEnd = scrubEnd,
                    events = events,
                    showProgress = true,
                    onSeekFraction = seekFraction,
                    markersMs = markersMs,
                    hapticsEnabled = hapticsEnabled,
                )
                Text(
                    "Drag to scrub · pinch to zoom",
                    modifier = Modifier.padding(top = 2.dp),
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.6f),
                )
                Box(modifier = Modifier.fillMaxWidth()) {
                    TransportControls(
                        modifier = Modifier.align(Alignment.Center),
                        playing = playing,
                        enabled = enabled,
                        hapticsEnabled = hapticsEnabled,
                        onRewind = rewind,
                        onPlayPause = playPause,
                        onForward = forward,
                        onStep = step,
                        showSteps = frameSteps,
                        rewindEnabled = rewindEnabled,
                        forwardEnabled = forwardEnabled,
                    )
                }
            }
        }
    }
}

@Composable
private fun TransportControls(
    playing: Boolean,
    enabled: Boolean,
    hapticsEnabled: Boolean,
    onRewind: () -> Unit,
    onPlayPause: () -> Unit,
    onForward: () -> Unit,
    onStep: (Int) -> Unit,
    modifier: Modifier = Modifier,
    showSteps: Boolean = true,
    rewindEnabled: Boolean = true,
    forwardEnabled: Boolean = true,
) {
    Row(
        modifier = modifier,
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        if (showSteps) {
            StepButton(
                text = "−1",
                onClick = { onStep(-1) },
                enabled = enabled,
                hapticsEnabled = hapticsEnabled,
                compact = true,
                description = "Step back one frame",
                modifier = Modifier.testTag("frame-back"),
            )
        }
        TransportButton(
            icon = TransportIcons.SkipPrevious,
            description = "Previous brake point",
            enabled = enabled && rewindEnabled,
            onClick = onRewind,
            size = 36.dp,
            iconSize = 20.dp,
        )
        TransportButton(
            icon = if (playing) TransportIcons.Pause else Icons.Filled.PlayArrow,
            description = if (playing) "Pause" else "Play",
            enabled = enabled,
            onClick = onPlayPause,
            primary = true,
            size = 44.dp,
            iconSize = 24.dp,
        )
        TransportButton(
            icon = TransportIcons.SkipNext,
            description = "Next brake point",
            enabled = enabled && forwardEnabled,
            onClick = onForward,
            size = 36.dp,
            iconSize = 20.dp,
        )
        if (showSteps) {
            StepButton(
                text = "+1",
                onClick = { onStep(1) },
                enabled = enabled,
                hapticsEnabled = hapticsEnabled,
                compact = true,
                description = "Step forward one frame",
                modifier = Modifier.testTag("frame-forward"),
            )
        }
    }
}

@Composable
private fun SpeedCycle(speed: Float, enabled: Boolean, onSpeedChange: (Float) -> Unit) {
    TextButton(
        onClick = { onSpeedChange(nextPlaybackSpeed(speed)) },
        enabled = enabled,
        modifier = Modifier.size(38.dp).testTag("speed-cycle"),
        contentPadding = PaddingValues(0.dp),
    ) {
        NumericText(playbackSpeedLabel(speed), style = MaterialTheme.typography.labelMedium)
    }
}

@Composable
private fun LoopButton(looping: Boolean, enabled: Boolean, onToggle: () -> Unit) {
    IconButton(
        onClick = onToggle,
        enabled = enabled,
        modifier = Modifier
            .size(36.dp)
            .clip(CircleShape)
            .then(
                if (looping) {
                    Modifier.background(MaterialTheme.colorScheme.primaryContainer)
                } else {
                    Modifier
                },
            )
            .testTag("loop-toggle"),
    ) {
        Icon(
            imageVector = TransportIcons.Loop,
            contentDescription = if (looping) "Loop on" else "Loop lap",
            tint = if (looping) {
                MaterialTheme.colorScheme.primary
            } else {
                MaterialTheme.colorScheme.onSurface
            },
            modifier = Modifier.size(20.dp),
        )
    }
}

@Composable
private fun SpeedStepper(speed: Float, onSpeedChange: (Float) -> Unit) {
    val index = PLAYBACK_SPEEDS.indexOf(speed).takeIf { it >= 0 }
        ?: PLAYBACK_SPEEDS.indexOf(1f)
    Row(
        modifier = Modifier
            .height(44.dp)
            .clip(CircleShape)
            .border(1.dp, MaterialTheme.colorScheme.outline, CircleShape),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        TextButton(
            onClick = { onSpeedChange(PLAYBACK_SPEEDS[index - 1]) },
            enabled = index > 0,
            modifier = Modifier.size(40.dp).testTag("speed-down"),
            contentPadding = PaddingValues(0.dp),
        ) {
            Text("−", style = MaterialTheme.typography.labelLarge)
        }
        Box(
            modifier = Modifier.widthIn(min = 34.dp),
            contentAlignment = Alignment.Center,
        ) {
            NumericText(
                text = playbackSpeedLabel(speed),
                style = MaterialTheme.typography.labelLarge,
            )
        }
        TextButton(
            onClick = { onSpeedChange(PLAYBACK_SPEEDS[index + 1]) },
            enabled = index < PLAYBACK_SPEEDS.lastIndex,
            modifier = Modifier.size(40.dp).testTag("speed-up"),
            contentPadding = PaddingValues(0.dp),
        ) {
            Text("+", style = MaterialTheme.typography.labelLarge)
        }
    }
}

@Composable
internal fun StepButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    hapticsEnabled: Boolean = true,
    compact: Boolean = false,
    description: String = text,
) {
    val haptics = LocalHapticFeedback.current
    val scope = rememberCoroutineScope()
    // pointerInput restarts only when its keys or the handler's class change; read callbacks through rememberUpdatedState so they stay live.
    val currentOnClick by rememberUpdatedState(onClick)
    val currentHapticsEnabled by rememberUpdatedState(hapticsEnabled)
    OutlinedButton(
        onClick = {},
        enabled = enabled,
        modifier = modifier
            .then(if (compact) Modifier.size(36.dp) else Modifier.height(42.dp))
            .semantics {
                contentDescription = description
                onClick(label = description) {
                    currentOnClick()
                    true
                }
            }
            .pointerInput(enabled) {
                if (!enabled) return@pointerInput
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    currentOnClick()
                    if (currentHapticsEnabled) {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    }
                    val repeat = scope.launch {
                        delay(400)
                        while (isActive) {
                            currentOnClick()
                            if (currentHapticsEnabled) {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            }
                            delay(80)
                        }
                    }
                    try {
                        while (true) {
                            val event = awaitPointerEvent()
                            if (event.changes.none { it.pressed }) break
                        }
                    } finally {
                        repeat.cancel()
                    }
                }
            },
        shape = CircleShape,
        contentPadding = if (compact) PaddingValues(0.dp) else PaddingValues(horizontal = 6.dp),
        colors = ButtonDefaults.outlinedButtonColors(
            contentColor = MaterialTheme.colorScheme.onSurface,
        ),
    ) {
        Text(text, style = MaterialTheme.typography.labelMedium, maxLines = 1)
    }
}


@Composable
internal fun FrameRuler(
    valueMs: Long,
    startMs: Long,
    endMs: Long,
    frameStepMs: Long,
    enabled: Boolean,
    onScrubStart: () -> Unit,
    onScrub: (framesFromStart: Int) -> Unit,
    onScrubEnd: () -> Unit = {},
    events: List<LapEvent> = emptyList(),
    showProgress: Boolean = false,
    onSeekFraction: (Float) -> Unit = {},
    hapticsEnabled: Boolean = true,
    compact: Boolean = false,
    markersMs: List<Long> = emptyList(),
    modifier: Modifier = Modifier,
) {
    val density = LocalDensity.current
    val minPxPerFrame = with(density) { 3.dp.toPx() }
    val maxPxPerFrame = with(density) { 14.dp.toPx() }
    val pxPerFrameState = remember {
        mutableFloatStateOf(with(density) { FrameStepWidth.toPx() })
    }
    val pxPerFrame = pxPerFrameState.floatValue
    val accumulator = remember { FrameSteps(pxPerFrame) }
    val haptics = LocalHapticFeedback.current
    val currentOnScrubStart by rememberUpdatedState(onScrubStart)
    val currentOnScrub by rememberUpdatedState(onScrub)
    val currentOnScrubEnd by rememberUpdatedState(onScrubEnd)
    val currentOnSeekFraction by rememberUpdatedState(onSeekFraction)
    val currentHapticsEnabled by rememberUpdatedState(hapticsEnabled)
    val textMeasurer = rememberTextMeasurer()
    val trackColor = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.35f)
    val tickColor = MaterialTheme.colorScheme.onSurfaceVariant
    val needleColor = MaterialTheme.colorScheme.primary
    val labelColor = MaterialTheme.colorScheme.onSurfaceVariant
    val eventColors = mapOf(
        LapEventType.Brake to MaterialTheme.colorScheme.error,
        LapEventType.Throttle to MaterialTheme.colorScheme.primary,
        LapEventType.Apex to MaterialTheme.colorScheme.tertiary,
        LapEventType.Exit to MaterialTheme.colorScheme.onSurfaceVariant,
    )
    val labelStyle = MaterialTheme.typography.labelSmall.copy(
        fontFamily = GeistMonoFamily,
        color = labelColor,
        letterSpacing = 0.sp,
        fontSize = if (compact) 9.sp else MaterialTheme.typography.labelSmall.fontSize,
    )
    val step = frameStepMs.coerceAtLeast(1L)
    val labelEvery = (500L / step).coerceAtLeast(1L)
    val progress = ((valueMs - startMs).toFloat() / (endMs - startMs).coerceAtLeast(1L))
        .coerceIn(0f, 1f)

    Canvas(
        modifier = modifier
            .fillMaxWidth()
            .height(if (compact) 40.dp else 52.dp)
            .clip(RoundedCornerShape(16.dp))
            .background(trackColor)
            .alpha(if (enabled) 1f else 0.5f)
            .semantics {
                contentDescription = "Frame ruler"
                progressBarRangeInfo = ProgressBarRangeInfo(progress, 0f..1f)
                if (enabled) {
                    setProgress { value ->
                        currentOnSeekFraction(value)
                        true
                    }
                }
            }
            .pointerInput(enabled) {
                if (!enabled) return@pointerInput
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    val crossed = awaitTouchSlopOrCancellation(down.id) { change, _ ->
                        change.consume()
                    } ?: return@awaitEachGesture

                    accumulator.reset()
                    currentOnScrubStart()
                    val startFrames = accumulator.framesFor(-(crossed.position.x - down.position.x))
                    if (startFrames != 0) {
                        if (currentHapticsEnabled) {
                            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        }
                        currentOnScrub(accumulator.totalFrames)
                    }
                    var zoomed = false
                    while (true) {
                        val event = awaitPointerEvent()
                        val zoom = event.calculateZoom()
                        val pan = event.calculatePan()
                        if (zoom != 1f) {
                            zoomed = true
                            val next = (pxPerFrameState.floatValue * zoom)
                                .coerceIn(minPxPerFrame, maxPxPerFrame)
                            pxPerFrameState.floatValue = next
                            accumulator.updatePxPerFrame(next)
                            event.changes.forEach { it.consume() }
                        } else if (!zoomed && pan.x != 0f) {
                            event.changes.forEach { it.consume() }
                            val frames = accumulator.framesFor(-pan.x)
                            if (frames != 0) {
                                if (currentHapticsEnabled) {
                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                }
                                currentOnScrub(accumulator.totalFrames)
                            }
                        }
                        if (event.changes.none { it.pressed }) break
                    }
                    accumulator.reset()
                    currentOnScrubEnd()
                }
            },
    ) {
        if (size.width <= 0f || size.height <= 0f) return@Canvas
        val centerX = size.width / 2f
        val baseline = size.height - (if (compact) 20.dp else 24.dp).toPx()
        val needleTop = (if (compact) 4.dp else 6.dp).toPx()
        val pxPerMs = pxPerFrame / step.toFloat()
        val halfSpan = centerX / pxPerMs
        val firstFrame = floor((valueMs - halfSpan) / step).toLong()
        val lastFrame = ceil((valueMs + halfSpan) / step).toLong()

        for (frame in firstFrame..lastFrame) {
            val time = frame * step
            if (time < startMs || time > endMs) continue
            val x = centerX + (time - valueMs) * pxPerMs
            if (x < 0f || x > size.width) continue
            val major = frame % labelEvery == 0L
            val tick = when {
                major -> (if (compact) 18.dp else 26.dp).toPx()
                frame % 5 == 0L -> (if (compact) 13.dp else 18.dp).toPx()
                else -> (if (compact) 9.dp else 12.dp).toPx()
            }
            drawLine(
                color = tickColor,
                start = Offset(x, baseline - tick),
                end = Offset(x, baseline),
                strokeWidth = 1.dp.toPx(),
            )
            if (major) {
                val layout = textMeasurer.measure(formatRulerLabel(time), labelStyle)
                val pad = 4.dp.toPx()
                val maxX = (size.width - layout.size.width - pad).coerceAtLeast(pad)
                drawText(
                    textLayoutResult = layout,
                    topLeft = Offset(
                        (x - layout.size.width / 2f).coerceIn(pad, maxX),
                        baseline + 4.dp.toPx(),
                    ),
                )
            }
        }

        drawLine(
            color = tickColor.copy(alpha = 0.5f),
            start = Offset(0f, baseline),
            end = Offset(size.width, baseline),
            strokeWidth = 1.dp.toPx(),
        )
        drawLine(
            color = needleColor,
            start = Offset(centerX, needleTop),
            end = Offset(centerX, baseline),
            strokeWidth = 2.dp.toPx(),
        )
        drawPath(
            path = Path().apply {
                moveTo(centerX - 5.dp.toPx(), needleTop)
                lineTo(centerX + 5.dp.toPx(), needleTop)
                lineTo(centerX, needleTop + 6.dp.toPx())
                close()
            },
            color = needleColor,
        )
        events.forEach { event ->
            if (event.timeMs < startMs || event.timeMs > endMs) return@forEach
            val x = centerX + (event.timeMs.toLong() - valueMs).toFloat() * pxPerMs
            if (x < 0f || x > size.width) return@forEach
            drawCircle(
                color = eventColors.getValue(event.type),
                radius = 2.dp.toPx(),
                center = Offset(x, 4.dp.toPx()),
            )
        }
        markersMs.forEach { ms ->
            if (ms < startMs || ms > endMs) return@forEach
            val x = centerX + (ms - valueMs).toFloat() * pxPerMs
            if (x < 0f || x > size.width) return@forEach
            drawLine(
                color = needleColor.copy(alpha = 0.6f),
                start = Offset(x, needleTop),
                end = Offset(x, baseline),
                strokeWidth = 2.dp.toPx(),
            )
        }
        if (showProgress) {
            val span = (endMs - startMs).coerceAtLeast(1L)
            val fraction = ((valueMs - startMs).toFloat() / span).coerceIn(0f, 1f)
            val progressHeight = if (compact) 3.dp else 4.dp
            val trackTop = size.height - progressHeight.toPx()
            val trackSize = Size(size.width, progressHeight.toPx())
            val corner = CornerRadius(progressHeight.toPx() / 2f)
            drawRoundRect(
                color = tickColor.copy(alpha = 0.25f),
                topLeft = Offset(0f, trackTop),
                size = trackSize,
                cornerRadius = corner,
            )
            drawRoundRect(
                color = needleColor.copy(alpha = 0.75f),
                topLeft = Offset(0f, trackTop),
                size = Size(size.width * fraction, progressHeight.toPx()),
                cornerRadius = corner,
            )
        }
    }
}

private val TrimStripHeight = 36.dp
private val TrimLabelGap = 40.dp
private val TrimTickSpacing = 8.dp
private val TrimMarkerInset = 4.dp

/**
 * The whole clip as ticks, edge to edge, with one draggable start marker.
 *
 * The out marker is derived from the lap span and never moves on its own: the clip is always one
 * lap long, so only the start is a decision.
 */
@Composable
internal fun TrimStrip(
    durationMs: Long,
    startMs: Long?,
    endMs: Long?,
    frames: FrameTimeline?,
    enabled: Boolean,
    hapticsEnabled: Boolean,
    onStartChange: (Long) -> Unit,
    modifier: Modifier = Modifier,
) {
    val density = LocalDensity.current
    val haptics = LocalHapticFeedback.current
    val currentOnStartChange by rememberUpdatedState(onStartChange)
    val currentStartMs by rememberUpdatedState(startMs)
    val currentEndMs by rememberUpdatedState(endMs)
    val currentFrames by rememberUpdatedState(frames)
    val currentHaptics by rememberUpdatedState(hapticsEnabled)
    val textMeasurer = rememberTextMeasurer()
    val trackColor = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.35f)
    val tickColor = MaterialTheme.colorScheme.onSurfaceVariant
    val accent = MaterialTheme.colorScheme.primary
    val labelStyle = MaterialTheme.typography.labelSmall.copy(
        fontFamily = GeistMonoFamily,
        color = tickColor.copy(alpha = 0.75f),
        letterSpacing = 0.sp,
        fontSize = 9.sp,
    )
    val spacingPx = with(density) { TrimTickSpacing.toPx() }
    val insetPx = with(density) { TrimMarkerInset.toPx() }
    val progress = if (durationMs > 0) {
        ((startMs ?: 0L).toFloat() / durationMs).coerceIn(0f, 1f)
    } else {
        0f
    }

    Canvas(
        modifier = modifier
            .fillMaxWidth()
            .height(TrimStripHeight)
            .clip(RoundedCornerShape(12.dp))
            .background(trackColor)
            .alpha(if (enabled) 1f else 0.5f)
            .testTag("trim-strip")
            .semantics {
                contentDescription = "Clip trim"
                progressBarRangeInfo = ProgressBarRangeInfo(progress, 0f..1f)
                if (enabled) {
                    setProgress { fraction ->
                        val target = TrimTicks.snapMs(
                            (fraction * durationMs).roundToLong(),
                            currentFrames,
                        )
                        currentOnStartChange(target)
                        true
                    }
                }
            }
            .pointerInput(enabled, durationMs) {
                if (!enabled) return@pointerInput
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    val width = size.width.toFloat()
                    fun snap(x: Float): Long =
                        TrimTicks.snapMs(TrimTicks.timeAt(x, durationMs, width), currentFrames)
                    var dragged = false
                    var lastValue: Long? = null
                    while (true) {
                        val event = awaitPointerEvent()
                        val change = event.changes.firstOrNull { it.id == down.id } ?: break
                        if (!change.pressed) {
                            if (!dragged) {
                                val span = currentEndMs?.let { end -> currentStartMs?.let { end - it } }
                                if (span != null) {
                                    currentOnStartChange(
                                        TrimTicks.clampStartMs(
                                            snap(change.position.x),
                                            span,
                                            durationMs,
                                        ),
                                    )
                                }
                            }
                            break
                        }
                        if (!dragged) {
                            val moved = (change.position - down.position).getDistance()
                            if (moved < viewConfiguration.touchSlop) continue
                            dragged = true
                        }
                        change.consume()
                        val span = currentEndMs?.let { end -> currentStartMs?.let { end - it } }
                        if (span == null) continue
                        val target = TrimTicks.clampStartMs(
                            snap(change.position.x),
                            span,
                            durationMs,
                        )
                        if (target != lastValue) {
                            lastValue = target
                            currentOnStartChange(target)
                            if (currentHaptics) {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            }
                        }
                    }
                }
            },
    ) {
        if (durationMs <= 0L || size.width <= 0f || size.height <= 0f) return@Canvas
        val width = size.width
        val baseline = size.height - 16.dp.toPx()
        val step = TrimTicks.intervalMs(durationMs, width, spacingPx)
        val majorSpacing = TrimTicks.xAt(step * 5, durationMs, width)
        val showLabels = majorSpacing >= TrimLabelGap.toPx()
        val startTime = startMs
        val endTime = endMs

        drawLine(
            color = tickColor.copy(alpha = 0.5f),
            start = Offset(0f, baseline),
            end = Offset(width, baseline),
            strokeWidth = 1.dp.toPx(),
        )
        if (startTime != null && endTime != null) {
            drawLine(
                color = accent,
                start = Offset(
                    TrimTicks.insetX(TrimTicks.xAt(startTime, durationMs, width), width, insetPx),
                    baseline,
                ),
                end = Offset(
                    TrimTicks.insetX(TrimTicks.xAt(endTime, durationMs, width), width, insetPx),
                    baseline,
                ),
                strokeWidth = 3.dp.toPx(),
            )
        }
        val count = durationMs / step
        for (i in 0..count) {
            val time = i * step
            val x = TrimTicks.xAt(time, durationMs, width)
            val major = i % 5 == 0L
            val half = (if (major) 12.dp else 6.dp).toPx() / 2f
            drawLine(
                color = tickColor.copy(alpha = if (major) 0.85f else 0.4f),
                start = Offset(x, baseline - half),
                end = Offset(x, baseline),
                strokeWidth = 1.dp.toPx(),
            )
            if (major && showLabels && i > 0L && i < count) {
                val layout = textMeasurer.measure(formatRulerLabel(time), labelStyle)
                val pad = 4.dp.toPx()
                val maxX = (width - layout.size.width - pad).coerceAtLeast(pad)
                drawText(
                    textLayoutResult = layout,
                    topLeft = Offset(
                        (x - layout.size.width / 2f).coerceIn(pad, maxX),
                        baseline + 2.dp.toPx(),
                    ),
                )
            }
        }
        if (endTime != null) {
            val x = TrimTicks.insetX(TrimTicks.xAt(endTime, durationMs, width), width, insetPx)
            drawLine(
                color = tickColor.copy(alpha = 0.7f),
                start = Offset(x, baseline - 14.dp.toPx()),
                end = Offset(x, baseline),
                strokeWidth = 2.dp.toPx(),
            )
        }
        if (startTime != null) {
            val x = TrimTicks.insetX(TrimTicks.xAt(startTime, durationMs, width), width, insetPx)
            drawLine(
                color = accent,
                start = Offset(x, 3.dp.toPx()),
                end = Offset(x, baseline),
                strokeWidth = 2.dp.toPx(),
            )
            drawCircle(color = accent, radius = 2.5.dp.toPx(), center = Offset(x, baseline))
        }
    }
}

/**
 * The sync screen's only frame control: step one frame, drag the ruler to walk frames, step one
 * frame. The reported frame count is relative to the point where the drag started.
 */
@Composable
internal fun RulerRow(
    startMs: Long,
    durationMs: Long,
    frameStepMs: Long,
    enabled: Boolean,
    hapticsEnabled: Boolean,
    onStep: (Int) -> Unit,
    onScrubStart: () -> Unit,
    onScrub: (Int) -> Unit,
    onScrubEnd: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier = modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        StepButton(
            text = "−1",
            onClick = { onStep(-1) },
            enabled = enabled,
            hapticsEnabled = hapticsEnabled,
            compact = true,
            description = "Step back one frame",
            modifier = Modifier.testTag("frame-back"),
        )
        FrameRuler(
            valueMs = startMs,
            startMs = 0L,
            endMs = durationMs,
            frameStepMs = frameStepMs,
            enabled = enabled,
            onScrubStart = onScrubStart,
            onScrub = onScrub,
            onScrubEnd = onScrubEnd,
            events = emptyList(),
            showProgress = false,
            onSeekFraction = {},
            markersMs = emptyList(),
            hapticsEnabled = hapticsEnabled,
            compact = true,
            modifier = Modifier.weight(1f),
        )
        StepButton(
            text = "+1",
            onClick = { onStep(1) },
            enabled = enabled,
            hapticsEnabled = hapticsEnabled,
            compact = true,
            description = "Step forward one frame",
            modifier = Modifier.testTag("frame-forward"),
        )
    }
}

internal fun formatRulerLabel(ms: Long): String {
    val tenths = (ms.coerceAtLeast(0) + 50) / 100
    val minutes = tenths / 600
    val seconds = (tenths % 600) / 10
    return "%d:%02d.%d".format(minutes, seconds, tenths % 10)
}

internal fun framePositionLabel(index: Int, total: Int): String = "frame $index / $total"

internal fun frameStepTargetMs(positionUs: Long, frames: Int, frameDurationUs: Long): Long {
    val targetUs = positionUs + frames * frameDurationUs
    return if (targetUs <= 0) 0 else (targetUs + 999) / 1_000
}

internal fun frameStepMs(
    baseUs: Long,
    frames: Int,
    frameDurationUs: Long,
    timeline: FrameTimeline? = null,
): Long = timeline?.targetUs(baseUs, frames)?.let { (it + 999) / 1_000 }
    ?: frameStepTargetMs(baseUs, frames, frameDurationUs)
