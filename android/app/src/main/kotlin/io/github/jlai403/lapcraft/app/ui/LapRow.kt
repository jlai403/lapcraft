package io.github.jlai403.lapcraft.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.jlai403.lapcraft.app.profile.countryFlagEmoji

/**
 * The one lap row both tabs use. Three lines: who drove it and the time, the track and
 * car, then the status pills and the date. The time sits in a right-hand column so a
 * feed reads as a column of times.
 */
@Composable
internal fun LapRowContent(
    driverName: String,
    driverCountry: String?,
    trackLabel: String?,
    eventLabel: String? = null,
    carName: String,
    timeText: String,
    timeOverride: String? = null,
    fastest: Boolean = false,
    deltaMs: Int? = null,
    showFastestLabel: Boolean = true,
    dateLabel: String? = null,
    published: Boolean = false,
    fetched: Boolean = false,
    hasReplay: Boolean = false,
    replayPending: Boolean = false,
    inLibrary: Boolean = false,
    pickLabel: String? = null,
    muted: Boolean = false,
    trailing: @Composable (() -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier = modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Box(modifier = Modifier.width(24.dp)) {
            countryFlagEmoji(driverCountry)?.let {
                Text(it, style = MaterialTheme.typography.titleLarge)
            }
        }
        Column(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(3.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    driverName,
                    modifier = Modifier.weight(1f).testTag("lap-driver"),
                    style = MaterialTheme.typography.titleMedium,
                    color = if (muted) MaterialTheme.colorScheme.onSurfaceVariant else MaterialTheme.colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (timeOverride != null) {
                    Text(
                        timeOverride,
                        style = MaterialTheme.typography.labelLarge,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.testTag("lap-time"),
                    )
                } else {
                    NumericText(
                        timeText,
                        style = MaterialTheme.typography.displaySmall,
                        modifier = Modifier.testTag("lap-time"),
                    )
                }
            }

            val secondaryLine = if (trackLabel != null) {
                "$trackLabel · $carName"
            } else {
                listOfNotNull(eventLabel, carName).joinToString(" · ")
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    secondaryLine,
                    modifier = Modifier.weight(1f),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (timeOverride == null) {
                    when {
                        fastest && showFastestLabel -> Text(
                            "Fastest",
                            style = MaterialTheme.typography.labelLarge,
                            color = MaterialTheme.colorScheme.primary,
                        )
                        deltaMs != null -> NumericText(
                            "+%.3f".format(deltaMs / 1000.0),
                            style = MaterialTheme.typography.labelLarge,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }

            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(
                    modifier = Modifier.weight(1f),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    if (published) {
                        StatusPill("Published", FilterIcons.Groups, AccentCyan)
                    }
                    if (fetched) {
                        StatusPill("Fetched", FilterIcons.Download, GhostSlate)
                    }
                    if (hasReplay) {
                        StatusLabel("Replay", FilterIcons.Movie, AccentMint)
                    } else if (replayPending) {
                        StatusLabel("Sync pending", FilterIcons.Movie, AccentAmber)
                    }
                    if (inLibrary) {
                        Text(
                            "In library",
                            style = MaterialTheme.typography.labelSmall,
                            color = GhostSlate,
                        )
                    }
                }
                dateLabel?.let {
                    Text(
                        it,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }

            pickLabel?.let {
                Text(
                    it,
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.primary,
                )
            }
        }
        trailing?.invoke()
    }
}

@Composable
private fun StatusPill(text: String, icon: ImageVector, color: Color) {
    Row(
        modifier = Modifier
            .height(22.dp)
            .clip(CircleShape)
            .background(color.copy(alpha = 0.14f))
            .padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Icon(icon, contentDescription = null, tint = color, modifier = Modifier.size(12.dp))
        Text(text, style = MaterialTheme.typography.labelSmall, color = color, maxLines = 1)
    }
}

@Composable
private fun StatusLabel(text: String, icon: ImageVector, color: Color) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Icon(icon, contentDescription = null, tint = color, modifier = Modifier.size(12.dp))
        Text(text, style = MaterialTheme.typography.labelSmall, color = color, maxLines = 1)
    }
}

@Composable
internal fun LapRowSkeleton(modifier: Modifier = Modifier) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 20.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(modifier = Modifier.fillMaxWidth(0.45f).height(14.dp).clip(CircleShape).background(PanelRaised))
        Box(modifier = Modifier.fillMaxWidth(0.75f).height(10.dp).clip(CircleShape).background(PanelRaised))
        Box(modifier = Modifier.fillMaxWidth(0.35f).height(10.dp).clip(CircleShape).background(PanelRaised))
    }
}
