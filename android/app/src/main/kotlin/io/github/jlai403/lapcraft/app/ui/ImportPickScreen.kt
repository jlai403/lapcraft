package io.github.jlai403.lapcraft.app.ui

import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import io.github.jlai403.lapcraft.app.catalog.lapStore
import io.github.jlai403.lapcraft.app.profile.DriverProfileStore
import io.github.jlai403.lapcraft.app.profile.countryFlagEmoji
import io.github.jlai403.lapcraft.app.settings.SettingsStore
import io.github.jlai403.lapcraft.app.share.DesktopSender
import io.github.jlai403.lapcraft.core.profile.DriverProfile
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapSort
import io.github.jlai403.lapcraft.core.session.LapSummary
import io.github.jlai403.lapcraft.core.session.applySort
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
fun ImportPickScreen(
    uri: String,
    onPick: (LapId) -> Unit,
    onClose: () -> Unit,
) {
    val context = LocalContext.current
    val store = remember { lapStore(context) }
    val profileStore = remember { DriverProfileStore(context) }
    val settings = remember { SettingsStore(context) }
    val scope = rememberCoroutineScope()
    var laps by remember { mutableStateOf<List<LapSummary>?>(null) }
    var profiles by remember { mutableStateOf<Map<String, DriverProfile>>(emptyMap()) }
    var sendDialog by remember { mutableStateOf(false) }
    var receiverLink by remember { mutableStateOf("") }
    var sending by remember { mutableStateOf(false) }
    var sendError by remember { mutableStateOf<String?>(null) }
    var sent by remember { mutableStateOf(false) }

    fun openSendDialog() {
        receiverLink = settings.desktopReceiveUrl
        sendError = null
        sent = false
        sendDialog = true
    }

    fun sendClip() {
        if (sending) return
        val link = DesktopSender.normalizeLink(receiverLink)
        if (link == null) {
            sendError = "Paste the Shortcut link from the computer."
            return
        }
        settings.desktopReceiveUrl = link
        receiverLink = link
        sending = true
        sendError = null
        scope.launch {
            val result = withContext(Dispatchers.IO) {
                DesktopSender.send(context, Uri.parse(uri), link)
            }
            sending = false
            if (result.isSuccess) {
                sent = true
            } else {
                sendError = result.exceptionOrNull()?.message ?: "Could not send the clip."
            }
        }
    }

    LaunchedEffect(uri) {
        val loaded = withContext(Dispatchers.IO) {
            store.summaries().applySort(LapSort.Newest)
        }
        laps = loaded
        val psns = loaded.mapNotNull { it.driverPsnId }.distinct()
        if (psns.isNotEmpty()) {
            val map = withContext(Dispatchers.IO) {
                psns.mapNotNull { psn -> profileStore.profile(psn)?.let { psn to it } }.toMap()
            }
            profiles = map
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 20.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        ScreenHeader(
            title = "Choose a lap",
            subtitle = "Replay received · pick the lap it belongs to",
            actions = { GhostPill("Close", onClick = onClose) },
        )

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(20.dp))
                .background(MaterialTheme.colorScheme.surface)
                .padding(14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text("Send to computer", style = MaterialTheme.typography.titleMedium)
                Text(
                    "Send this clip to the desktop receiver.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            PrimaryPill(
                text = "Send",
                onClick = { openSendDialog() },
                modifier = Modifier.testTag("desktop-send-open"),
            )
        }

        val data = laps
        when {
            data == null -> Box(
                modifier = Modifier.fillMaxWidth().padding(top = 40.dp),
                contentAlignment = Alignment.Center,
            ) {
                CircularProgressIndicator(color = MaterialTheme.colorScheme.primary)
            }

            data.isEmpty() -> SectionCard {
                Text("No laps yet", style = MaterialTheme.typography.titleLarge)
                Text(
                    "Capture a lap first, then attach this replay.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                GhostPill("Close", onClick = onClose)
            }

            else -> LazyColumn(
                modifier = Modifier.fillMaxWidth().weight(1f),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                items(data) { lap ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(20.dp))
                            .background(MaterialTheme.colorScheme.surface)
                            .padding(14.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            NumericText(
                                lapTimeLabel(lap.lapTimeMs),
                                style = MaterialTheme.typography.titleLarge,
                            )
                            Text(
                                listOfNotNull(
                                    lap.trackLabel,
                                    lap.carName,
                                    lap.driverPsnId?.let { psn ->
                                        val profile = profiles[psn]
                                        if (profile != null) {
                                            listOfNotNull(countryFlagEmoji(profile.countryCode), profile.nickname)
                                                .joinToString(" ").ifBlank { psn }
                                        } else {
                                            psn
                                        }
                                    },
                                ).joinToString(" · "),
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            Text(
                                formatDate(lap.createdAt),
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            Text(
                                when {
                                    lap.hasReplay -> "Replaces current replay"
                                    lap.replayPending -> "Replaces the pending import"
                                    else -> "No replay"
                                },
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        PrimaryPill(
                            text = if (lap.hasReplay || lap.replayPending) "Replace" else "Attach",
                            onClick = { onPick(lap.lapId) },
                        )
                    }
                }
            }
        }
    }

    if (sendDialog) {
        AlertDialog(
            onDismissRequest = { if (!sending) sendDialog = false },
            title = { Text("Send to computer") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text(
                        if (sent) {
                            "Clip sent to the computer. Choose a lap on the computer."
                        } else {
                            "Paste the desktop Shortcut link from Set up iPhone on the computer. Keep both devices on the same Wi-Fi."
                        },
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    if (!sent) {
                        OutlinedTextField(
                            value = receiverLink,
                            onValueChange = {
                                receiverLink = it
                                sendError = null
                            },
                            label = { Text("Desktop link") },
                            enabled = !sending,
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth().testTag("desktop-link"),
                        )
                    }
                    if (sending) {
                        Text(
                            "Sending clip…",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    sendError?.let {
                        Text(
                            it,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.error,
                        )
                    }
                }
            },
            confirmButton = {
                if (sent) {
                    TextButton(onClick = {
                        sendDialog = false
                        onClose()
                    }) {
                        Text("Done")
                    }
                } else {
                    TextButton(
                        onClick = { sendClip() },
                        enabled = !sending,
                        modifier = Modifier.testTag("desktop-send-confirm"),
                    ) {
                        Text(if (sending) "Sending…" else "Send")
                    }
                }
            },
            dismissButton = {
                if (!sent) {
                    TextButton(
                        onClick = { if (!sending) sendDialog = false },
                        enabled = !sending,
                    ) {
                        Text("Cancel")
                    }
                }
            },
        )
    }
}
