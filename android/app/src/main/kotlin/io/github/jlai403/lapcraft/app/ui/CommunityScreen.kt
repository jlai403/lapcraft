package io.github.jlai403.lapcraft.app.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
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
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import io.github.jlai403.lapcraft.app.account.AccountTokenStore
import io.github.jlai403.lapcraft.app.catalog.lapStore
import io.github.jlai403.lapcraft.app.settings.SettingsStore
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.community.api.HttpCommunityApi
import io.github.jlai403.lapcraft.community.api.displayMessage
import io.github.jlai403.lapcraft.community.fetch.FetchLap
import io.github.jlai403.lapcraft.community.publish.PublishLap
import io.github.jlai403.lapcraft.core.session.LapAction
import io.github.jlai403.lapcraft.core.session.LapSummary
import kotlinx.coroutines.launch

/**
 * The first community surface: account, manual publish, and fetch by link. The board
 * arrives later; everything here is account-gated and explicit.
 */
@Composable
fun CommunityScreen(onBack: () -> Unit) {
    val context = LocalContext.current
    val settings = remember { SettingsStore(context) }
    val tokens = remember { AccountTokenStore(context) }
    val store = remember { lapStore(context) }
    val scope = rememberCoroutineScope()
    val clipboard = LocalClipboardManager.current

    var apiUrl by remember { mutableStateOf(settings.communityApiUrl) }
    val token = remember { tokens.token() }
    val email = settings.accountEmail
    var busy by remember { mutableStateOf(false) }
    var status by remember { mutableStateOf<String?>(null) }
    var laps by remember { mutableStateOf(listOf<LapSummary>()) }
    var fetchId by remember { mutableStateOf("") }

    val api = remember(apiUrl, token) { HttpCommunityApi(apiUrl, { token }) }

    fun refresh() {
        laps = store.summaries().filter { it.actions.isNotEmpty() || it.published != null }
    }

    fun launchAction(block: suspend () -> String) {
        if (busy) return
        scope.launch {
            busy = true
            status = runCatching { block() }.getOrElse { it.message ?: "Something went wrong." }
            busy = false
        }
    }

    LaunchedEffect(Unit) { refresh() }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        ScreenHeader(
            title = "Community",
            subtitle = if (token == null) "Not signed in" else email.ifBlank { "Signed in" },
            onBack = onBack,
        )

        SectionCard(title = "Server") {
            OutlinedTextField(
                value = apiUrl,
                onValueChange = {
                    apiUrl = it
                    settings.communityApiUrl = it
                },
                label = { Text("API address") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
            )
            Text(
                "https://api.lapcraft.jlai.ca, or this machine's LAN address in a debug build.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
            )
        }

        SectionCard(title = "Account") {
            if (token == null) {
                Text(
                    "Sign in from Settings to publish and fetch laps.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(16.dp),
                )
                Row(
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
                    horizontalArrangement = Arrangement.End,
                ) {
                    Button(onClick = onBack) { Text("Back to Settings") }
                }
            } else {
                Text(
                    email.ifBlank { "Signed in" },
                    style = MaterialTheme.typography.bodyLarge,
                    modifier = Modifier.padding(16.dp),
                )
            }
        }

        if (token != null) {
            SectionCard(title = "Publish a lap") {
            if (laps.isEmpty()) {
                Text(
                    "No laps on this device yet.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(16.dp),
                )
            }
            for (lap in laps) {
                Row(
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(lap.trackLabel, style = MaterialTheme.typography.titleSmall)
                        Text(
                            "${lapTimeLabel(lap.lapTimeMs)} · ${lap.driverPsnId ?: "Driver not set"}",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        lap.published?.let { published ->
                            Text(
                                if (published.visibility == "listed") "Published" else "Published unlisted",
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.primary,
                            )
                        }
                    }

                    val published = lap.published
                    if (published == null) {
                        TextButton(
                            enabled = !busy && LapAction.Publish in lap.actions,
                            onClick = {
                                launchAction {
                                    when (val result = PublishLap(store, api).publish(lap.lapId, listed = true)) {
                                        is CommunityOutcome.Ok -> {
                                            refresh()
                                            val why = result.value.demotedBy?.let {
                                                CommunityOutcome.Refused(it).displayMessage
                                            }
                                            why ?: "Published. Tap Copy id to share it."
                                        }
                                        else -> result.displayMessage
                                    }
                                }
                            },
                        ) { Text("Publish") }
                    } else {
                        TextButton(
                            onClick = {
                                clipboard.setText(AnnotatedString(published.id))
                                status = "Lap id copied."
                            },
                        ) { Text("Copy id") }
                        TextButton(
                            enabled = !busy,
                            onClick = {
                                launchAction {
                                    when (val result = api.unpublish(published.id)) {
                                        is CommunityOutcome.Ok -> {
                                            store.markPublished(lap.lapId, null)
                                            refresh()
                                            "Unpublished. The old id no longer works."
                                        }
                                        else -> result.displayMessage
                                    }
                                }
                            },
                        ) { Text("Unpublish") }
                    }
                }
            }
        }

        SectionCard(title = "Fetch a lap") {
            OutlinedTextField(
                value = fetchId,
                onValueChange = { fetchId = it },
                label = { Text("Lap id or link") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth().padding(16.dp),
            )
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
                horizontalArrangement = Arrangement.End,
            ) {
                Button(
                    enabled = !busy && fetchId.isNotBlank(),
                    onClick = {
                        launchAction {
                            when (val result = FetchLap(store, api).fetch(fetchId)) {
                                is CommunityOutcome.Ok -> {
                                    refresh()
                                    if (result.value.alreadyPresent) {
                                        "That lap is already in your library."
                                    } else {
                                        "Fetched ${result.value.record?.trackLabel ?: "lap"}."
                                    }
                                }
                                else -> result.displayMessage
                            }
                        }
                    },
                ) { Text("Fetch") }
            }
        }
        }

        status?.let {
            Text(
                it,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = 4.dp, vertical = 8.dp),
            )
        }
    }
}
