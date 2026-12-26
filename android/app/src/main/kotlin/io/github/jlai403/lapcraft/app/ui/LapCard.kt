package io.github.jlai403.lapcraft.app.ui

import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import io.github.jlai403.lapcraft.core.profile.DriverProfile
import io.github.jlai403.lapcraft.core.session.LapAction
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapSummary
import kotlin.math.roundToInt

internal enum class LapPick(val label: String) {
    Primary("Primary"),
    Reference("Reference"),
}

@Composable
internal fun LapCard(
    lap: LapSummary,
    driver: DriverProfile?,
    fastest: Boolean,
    deltaMs: Int?,
    onOpen: (LapSummary) -> Unit,
    onEdit: (LapSummary) -> Unit,
    onDelete: (LapSummary) -> Unit,
    onPublish: (LapSummary) -> Unit = {},
    onUnpublish: (LapSummary) -> Unit = {},
    modifier: Modifier = Modifier,
    compareMode: Boolean = false,
    pick: LapPick? = null,
    showTrack: Boolean = true,
    showDate: Boolean = true,
    showFastestLabel: Boolean = true,
    eventLabel: String? = null,
) {
    var width by remember { mutableIntStateOf(0) }
    var menuOpen by remember { mutableStateOf(false) }
    var dragOffset by remember { mutableFloatStateOf(0f) }
    var dragging by remember { mutableStateOf(false) }
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val offset by animateFloatAsState(
        targetValue = dragOffset,
        animationSpec = if (dragging) snap() else spring(stiffness = Spring.StiffnessMediumLow),
        label = "lap-card-swipe",
    )

    Box(
        modifier = modifier
            .fillMaxWidth()
            .onSizeChanged { width = it.width }
            .background(MaterialTheme.colorScheme.background)
            .testTag("lap-card"),
    ) {
        if (offset != 0f) {
            val edit = offset > 0f
            Box(
                modifier = Modifier
                    .matchParentSize()
                    .background(
                        if (edit) {
                            MaterialTheme.colorScheme.surfaceVariant
                        } else {
                            MaterialTheme.colorScheme.errorContainer
                        },
                    )
                    .testTag("lap-card-action")
                    .padding(horizontal = 20.dp),
                contentAlignment = if (edit) Alignment.CenterStart else Alignment.CenterEnd,
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Icon(
                        imageVector = if (edit) Icons.Filled.Edit else Icons.Filled.Delete,
                        contentDescription = null,
                        modifier = Modifier.size(18.dp),
                        tint = if (edit) {
                            MaterialTheme.colorScheme.onSurface
                        } else {
                            MaterialTheme.colorScheme.error
                        },
                    )
                    Text(
                        if (edit) "Edit" else "Delete",
                        style = MaterialTheme.typography.labelLarge,
                        color = if (edit) {
                            MaterialTheme.colorScheme.onSurface
                        } else {
                            MaterialTheme.colorScheme.error
                        },
                    )
                }
            }
        }

        Box(
            modifier = Modifier
                .fillMaxWidth()
                .offset { IntOffset(offset.roundToInt(), 0) }
                .background(if (pressed) RowPressed else MaterialTheme.colorScheme.background)
                .then(
                    if (compareMode) {
                        Modifier
                    } else {
                        Modifier.draggable(
                            state = rememberDraggableState { delta ->
                                val limit = width * 0.6f
                                dragOffset = (dragOffset + delta).coerceIn(-limit, limit)
                            },
                            orientation = Orientation.Horizontal,
                            onDragStarted = { dragging = true },
                            onDragStopped = {
                                val threshold = width * 0.35f
                                val edit = dragOffset > threshold
                                val delete = dragOffset < -threshold
                                dragging = false
                                dragOffset = 0f
                                when {
                                    edit -> onEdit(lap)
                                    delete -> onDelete(lap)
                                }
                            },
                        )
                    },
                )
                .semantics {
                    customActions = listOf(
                        CustomAccessibilityAction("Edit lap") {
                            onEdit(lap)
                            true
                        },
                        CustomAccessibilityAction("Delete lap") {
                            onDelete(lap)
                            true
                        },
                    )
                }
                .combinedClickable(
                    interactionSource = interaction,
                    indication = LocalIndication.current,
                    onClickLabel = if (compareMode) "Pick lap" else "Open lap",
                    onLongClickLabel = "Lap actions",
                    onLongClick = { if (!compareMode) menuOpen = true },
                    onClick = { onOpen(lap) },
                )
                .testTag("lap-row"),
        ) {
            val fetched = lap.origin == LapOrigin.Fetched
            if (fetched) {
                Box(
                    modifier = Modifier
                        .align(Alignment.CenterStart)
                        .fillMaxHeight()
                        .width(3.dp)
                        .background(GhostSlate)
                        .testTag("lap-fetched-rail"),
                )
            }
            LapRowContent(
                driverName = driver?.nickname ?: lap.driverPsnId ?: "Driver not set",
                driverCountry = driver?.countryCode ?: lap.driverCountry,
                trackLabel = if (showTrack) lap.trackLabel else null,
                eventLabel = eventLabel,
                carName = lap.carName,
                timeText = lapTimeLabel(lap.lapTimeMs),
                fastest = fastest,
                deltaMs = deltaMs,
                showFastestLabel = showFastestLabel,
                dateLabel = if (showDate) shortDateLabel(lap.createdAt) else null,
                published = lap.publishedHere || lap.publishedElsewhere,
                publishedElsewhere = lap.publishedElsewhere,
                fetched = fetched,
                hasReplay = lap.hasReplay,
                replayPending = lap.replayPending,
                pickLabel = pick?.label,
                trailing = if (compareMode) {
                    {
                        Checkbox(
                            checked = pick != null,
                            onCheckedChange = null,
                            modifier = Modifier.testTag("lap-pick"),
                        )
                    }
                } else {
                    null
                },
                modifier = Modifier.padding(
                    start = if (fetched) 17.dp else 20.dp,
                    end = 20.dp,
                    top = 14.dp,
                    bottom = 14.dp,
                ),
            )
        }

        DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
                if (LapAction.Publish in lap.actions) {
                    DropdownMenuItem(
                        text = { Text("Publish to community") },
                        onClick = {
                            menuOpen = false
                            onPublish(lap)
                        },
                        modifier = Modifier.testTag("lap-menu-publish"),
                    )
                }
                if (LapAction.Unpublish in lap.actions) {
                    DropdownMenuItem(
                        text = { Text("Unpublish") },
                        onClick = {
                            menuOpen = false
                            onUnpublish(lap)
                        },
                        modifier = Modifier.testTag("lap-menu-unpublish"),
                    )
                }
                if (LapAction.Edit in lap.actions) {
                    DropdownMenuItem(
                        text = { Text("Edit lap") },
                        onClick = {
                            menuOpen = false
                            onEdit(lap)
                        },
                    )
                }
                DropdownMenuItem(
                    text = { Text("Delete lap") },
                    onClick = {
                        menuOpen = false
                        onDelete(lap)
                    },
                )
            }
    }
}
