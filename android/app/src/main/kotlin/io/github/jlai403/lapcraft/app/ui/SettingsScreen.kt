package io.github.jlai403.lapcraft.app.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.widget.Toast
import io.github.jlai403.lapcraft.app.Diagnostics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import io.github.jlai403.lapcraft.BuildConfig
import io.github.jlai403.lapcraft.app.account.AccountTokenStore
import io.github.jlai403.lapcraft.app.account.SettingsSync
import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.community.api.HttpCommunityApi
import io.github.jlai403.lapcraft.community.api.displayMessage
import io.github.jlai403.lapcraft.core.profile.DriverProfile
import io.github.jlai403.lapcraft.app.profile.DriverProfileLinks
import io.github.jlai403.lapcraft.app.profile.GridStatsProfileClient
import io.github.jlai403.lapcraft.app.events.EventCache
import io.github.jlai403.lapcraft.app.events.EventRefresh
import io.github.jlai403.lapcraft.app.profile.DriverProfileStore
import io.github.jlai403.lapcraft.app.settings.SettingsStore
import io.github.jlai403.lapcraft.app.telemetry.Telemetry
import io.github.jlai403.lapcraft.app.updater.UpdateManager
import io.github.jlai403.lapcraft.core.network.Ipv4
import java.text.DateFormat
import java.util.Date

@Composable
fun SettingsScreen(
    update: UpdateManager.State = UpdateManager.State.Idle,
    onCheckUpdate: () -> Unit = {},
    onOpenCommunity: () -> Unit = {},
    lookupProfile: (suspend (String) -> DriverProfile)? = null,
    accountApi: CommunityApi? = null,
    settingsSync: SettingsSync? = null,
) {
    val context = LocalContext.current
    val settings = remember { SettingsStore(context) }
    val scope = rememberCoroutineScope()
    val resolvedLookup: suspend (String) -> DriverProfile =
        lookupProfile ?: { GridStatsProfileClient { io.github.jlai403.lapcraft.app.profile.DriverProfileStore(context).apiKey }.fetch(it) }
    val tokens = remember { AccountTokenStore(context) }
    val api = accountApi ?: remember(settings.communityApiUrl) {
        HttpCommunityApi(settings.communityApiUrl) { tokens.token() }
    }

    var token by remember { mutableStateOf(tokens.token()) }
    var accountEmail by remember { mutableStateOf(settings.accountEmail) }
    var accountStatus by remember { mutableStateOf<String?>(null) }
    var accountDialog by remember { mutableStateOf(false) }
    var signInEmail by remember { mutableStateOf("") }
    var signInCode by remember { mutableStateOf("") }
    var codeSent by remember { mutableStateOf(false) }
    var authBusy by remember { mutableStateOf(false) }
    var authError by remember { mutableStateOf<String?>(null) }
    var driverReconcileKey by remember { mutableLongStateOf(0L) }
    var syncEnabled by remember { mutableStateOf(settings.syncSettings) }

    suspend fun syncAccount() {
        when (val result = api.me()) {
            is CommunityOutcome.Ok -> {
                settings.accountEmail = result.value.email
                accountEmail = result.value.email
                accountStatus = null
                val accountPsn = result.value.psn
                if (accountPsn != null) {
                    val drivers = DriverProfileStore(context)
                    val current = drivers.owner()
                    if (current?.psnId?.equals(accountPsn, ignoreCase = true) != true) {
                        val cached = drivers.profile(accountPsn)
                        drivers.setOwner(cached ?: DriverProfile(accountPsn, accountPsn, null))
                        driverReconcileKey++
                        if (cached == null) {
                            scope.launch {
                                runCatching { resolvedLookup(accountPsn) }.getOrNull()?.let { fetched ->
                                    drivers.save(fetched)
                                    drivers.setOwner(fetched)
                                    driverReconcileKey++
                                }
                            }
                        }
                    }
                } else {
                    val localPsn = DriverProfileStore(context).owner()?.psnId
                    if (localPsn != null) {
                        when (api.setPsn(localPsn)) {
                            is CommunityOutcome.Ok -> Unit
                            else -> accountStatus = "Saved the PSN on this device. The account did not update yet."
                        }
                    }
                }
                settingsSync?.merge()
            }
            is CommunityOutcome.Refused -> {
                if (result.code == "unauthorized") {
                    tokens.clear()
                    token = null
                    settings.accountEmail = ""
                    accountEmail = ""
                    accountStatus = "Signed out. Sign in again."
                } else {
                    accountStatus = result.displayMessage
                }
            }
            is CommunityOutcome.Failed -> Unit
        }
    }

    fun openAccount() {
        authError = null
        if (token == null) {
            if (signInEmail.isBlank()) signInEmail = accountEmail
            signInCode = ""
            codeSent = false
        }
        accountDialog = true
    }

    fun submitAccount() {
        if (authBusy) return
        val address = signInEmail.trim()
        if (address.isEmpty()) {
            authError = "Enter your email."
            return
        }
        authBusy = true
        authError = null
        scope.launch {
            if (!codeSent) {
                when (val result = api.requestCode(address)) {
                    is CommunityOutcome.Ok -> codeSent = true
                    is CommunityOutcome.Refused -> authError = result.displayMessage
                    is CommunityOutcome.Failed -> authError = result.message
                }
            } else {
                when (val result = api.signIn(address, signInCode.trim())) {
                    is CommunityOutcome.Ok -> {
                        tokens.save(result.value)
                        token = result.value
                        settings.accountEmail = address
                        accountEmail = address
                        signInCode = ""
                        codeSent = false
                        accountDialog = false
                    }
                    is CommunityOutcome.Refused -> authError = result.displayMessage
                    is CommunityOutcome.Failed -> authError = result.message
                }
            }
            authBusy = false
        }
    }

    fun signOut() {
        tokens.clear()
        token = null
        settings.accountEmail = ""
        accountEmail = ""
        accountStatus = "Signed out."
        accountDialog = false
    }

    fun pushPsn(psn: String?) {
        if (token == null) return
        scope.launch {
            when (val result = api.setPsn(psn)) {
                is CommunityOutcome.Ok -> {
                    accountStatus = if (psn == null) "Removed the PSN from your account." else null
                }
                is CommunityOutcome.Refused -> accountStatus = if (result.code == "invalid_request") {
                    "The PSN ID was not accepted."
                } else {
                    result.displayMessage
                }
                is CommunityOutcome.Failed -> accountStatus = "Saved on this device. The account did not update."
            }
        }
    }

    LaunchedEffect(token) {
        if (token != null) syncAccount()
    }

    var ps5Ip by remember { mutableStateOf(settings.ps5Ip) }
    var ipDialog by remember { mutableStateOf(false) }
    var ipStatus by remember { mutableStateOf<String?>(null) }
    var imperial by remember { mutableStateOf(settings.imperialUnits) }
    var haptics by remember { mutableStateOf(settings.hapticsEnabled) }
    var defaultSpeed by remember { mutableStateOf(settings.defaultPlaybackSpeed) }
    var speedMenu by remember { mutableStateOf(false) }
    var hud by remember { mutableStateOf(settings.telemetryHud) }
    var chartWindowSeconds by remember { mutableStateOf(settings.chartWindowSeconds) }
    var chartWindowMenu by remember { mutableStateOf(false) }
    var previewEmpty by remember { mutableStateOf(settings.previewEmptyLibrary) }
    var developerTools by remember { mutableStateOf(settings.developerTools) }
    var eventTags by remember { mutableStateOf(settings.eventTags) }
    var openEditAfterCapture by remember { mutableStateOf(settings.openEditAfterCapture) }
    var analyticsEnabled by remember { mutableStateOf(settings.analyticsEnabled) }
    var refreshingEvents by remember { mutableStateOf(false) }
    var eventStatus by remember { mutableStateOf<String?>(null) }
    var eventCache by remember { mutableStateOf(EventCache(context).load()) }
    var replayPreset by remember { mutableStateOf(settings.replayPreset) }
    var replayKeyframes by remember { mutableStateOf(settings.replayKeyframes) }
    var replayAudio by remember { mutableStateOf(settings.replayAudio) }
    var replayResolution by remember { mutableStateOf(settings.replayResolution) }
    var replayCodec by remember { mutableStateOf(settings.replayCodec) }
    var aboutExpanded by rememberSaveable { mutableStateOf(false) }
    var analyticsInternal by remember { mutableStateOf(settings.analyticsInternal) }
    var versionTaps by remember { mutableIntStateOf(0) }
    var tapsStartMs by remember { mutableLongStateOf(0L) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        ScreenHeader(
            title = "Settings",
            subtitle = "Account, display, capture, and data",
        )

        AccountSection(
            accountEmail = accountEmail,
            signedIn = token != null,
            accountStatus = accountStatus,
            syncSettings = syncEnabled,
            reconcileKey = driverReconcileKey,
            onAccountClick = { openAccount() },
            onSyncSettingsChange = {
                syncEnabled = it
                settings.syncSettings = it
                if (it) scope.launch { settingsSync?.merge() }
            },
            onOpenCommunity = onOpenCommunity,
            lookupProfile = resolvedLookup,
            onPsnChanged = { pushPsn(it) },
        )

        SectionCard(title = "Display & playback") {
            SettingToggleRow(
                label = "Imperial units",
                checked = imperial,
                modifier = Modifier.testTag("imperial"),
            ) {
                imperial = it
                settings.imperialUnits = it
            }
            SettingToggleRow(
                label = "Frame ruler haptics",
                supporting = "Ticks as you drag the ruler.",
                checked = haptics,
                modifier = Modifier.testTag("haptics"),
            ) {
                haptics = it
                settings.hapticsEnabled = it
            }
            SettingToggleRow(
                label = "Telemetry HUD",
                supporting = "Speed, gear, and pedal sparklines over the replay.",
                checked = hud,
                modifier = Modifier.testTag("telemetry-hud"),
            ) {
                hud = it
                settings.telemetryHud = it
            }
            Box {
                SettingRow(
                    label = "Default playback speed",
                    value = playbackSpeedLabel(defaultSpeed),
                    trailing = { ChevronDown() },
                    modifier = Modifier.testTag("default-playback-speed"),
                    onClick = { speedMenu = true },
                )
                DropdownMenu(expanded = speedMenu, onDismissRequest = { speedMenu = false }) {
                    PLAYBACK_SPEEDS.forEach { speed ->
                        DropdownMenuItem(
                            text = { Text(playbackSpeedLabel(speed)) },
                            onClick = {
                                defaultSpeed = speed
                                settings.defaultPlaybackSpeed = speed
                                speedMenu = false
                            },
                        )
                    }
                }
            }
            Box {
                SettingRow(
                    label = "Chart window",
                    value = "\u00b1${chartWindowSeconds}s",
                    trailing = { ChevronDown() },
                    modifier = Modifier.testTag("chart-window"),
                    onClick = { chartWindowMenu = true },
                )
                DropdownMenu(expanded = chartWindowMenu, onDismissRequest = { chartWindowMenu = false }) {
                    listOf(2, 3, 5, 10).forEach { seconds ->
                        DropdownMenuItem(
                            text = { Text("\u00b1${seconds}s") },
                            onClick = {
                                chartWindowSeconds = seconds
                                settings.chartWindowSeconds = seconds
                                chartWindowMenu = false
                            },
                        )
                    }
                }
            }
        }

        SectionCard(title = "Capture") {
            SettingRow(
                label = "PS5 address",
                supporting = ipStatus,
                value = (Ipv4.normalize(ps5Ip) ?: ps5Ip).ifBlank { "Not set" },
                modifier = Modifier.testTag("settings-ps5-edit"),
                onClick = { ipDialog = true },
                trailing = { ChevronDown() },
            )
            SettingToggleRow(
                label = "Open lap details after capture",
                supporting = "Opens the lap's edit sheet when a lap is saved, so you can set the driver and event tag.",
                checked = openEditAfterCapture,
                modifier = Modifier.testTag("open-edit-after-capture"),
            ) {
                openEditAfterCapture = it
                settings.openEditAfterCapture = it
            }
        }

        SectionCard(title = "Replay compression") {
            Text(
                "New imports use these. The import screen can override them for one lap; existing laps keep their clips.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            ReplayCompressionControls(
                preset = replayPreset,
                keyframes = replayKeyframes,
                audio = replayAudio,
                resolution = replayResolution,
                codec = replayCodec,
                highlightChanges = true,
                onPresetChange = {
                    replayPreset = it
                    settings.replayPreset = it
                },
                onResolutionChange = {
                    replayResolution = it
                    settings.replayResolution = it
                },
                onCodecChange = {
                    replayCodec = it
                    settings.replayCodec = it
                },
                onKeyframesChange = {
                    replayKeyframes = it
                    settings.replayKeyframes = it
                },
                onAudioChange = {
                    replayAudio = it
                    settings.replayAudio = it
                },
            )
        }

        LibrarySection()

        SectionCard(title = "Event tags") {
            SettingToggleRow(
                label = "Event tags",
                supporting = "Tag laps with Daily Races, Time Trials, and World Series rounds. Uses your GT GridStats key and the official GT championship schedule.",
                checked = eventTags,
                modifier = Modifier.testTag("event-tags"),
            ) {
                eventTags = it
                settings.eventTags = it
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                GhostPill(
                    text = if (refreshingEvents) "Refreshing…" else "Refresh events",
                    onClick = {
                        if (refreshingEvents) return@GhostPill
                        refreshingEvents = true
                        eventStatus = null
                        scope.launch {
                            try {
                                val result = EventRefresh.refresh(context, force = true)
                                eventCache = EventCache(context).load()
                                val written = buildList {
                                    if (result.polyphonyWritten) add("CDN ${result.polyphonyCount}")
                                    if (result.gridStatsWritten) add("GridStats ${result.gridStatsCount}")
                                }
                                eventStatus = if (written.isEmpty()) {
                                    "Nothing refreshed"
                                } else {
                                    "Updated · ${eventCache.events.size} events (${written.joinToString(", ")})"
                                }
                                if (result.errors.isNotEmpty()) {
                                    eventStatus = (eventStatus ?: "") + " · " + result.errors.joinToString("; ")
                                }
                            } catch (e: Exception) {
                                eventStatus = e.message ?: "Refresh failed."
                            } finally {
                                refreshingEvents = false
                            }
                        }
                    },
                    enabled = !refreshingEvents,
                    modifier = Modifier.testTag("refresh-events"),
                )
                eventStatus?.let {
                    Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
            Text(
                "Last updated: ${formatEventDate(eventCache.lastFetchedAtMs)}",
                modifier = Modifier.testTag("events-last-updated"),
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }

        if (developerTools) {
            SectionCard(title = "Developer") {
                SettingToggleRow(
                    label = "Developer tools",
                    checked = developerTools,
                    modifier = Modifier.testTag("dev-developer-tools"),
                ) {
                    developerTools = it
                    settings.developerTools = it
                }
                SettingToggleRow(
                    label = "Preview empty library",
                    supporting = "Shows the empty state while your laps stay saved.",
                    checked = previewEmpty,
                    modifier = Modifier.testTag("dev-preview-empty"),
                ) {
                    previewEmpty = it
                    settings.previewEmptyLibrary = it
                }
                SettingToggleRow(
                    label = "Mark this device as internal",
                    supporting = "Tags this install so your own usage can be filtered out in PostHog.",
                    checked = analyticsInternal,
                    modifier = Modifier.testTag("dev-analytics-internal"),
                ) {
                    analyticsInternal = it
                    Telemetry.setInternal(context, it)
                }
                if (developerTools) {
                    SectionLabel("Updates")
                    UpdatesContent(update = update, onCheckUpdate = onCheckUpdate)
                }
            }
        }

        SectionCard(title = "Privacy") {
            SettingToggleRow(
                label = "Share anonymous usage",
                supporting = "Event names and counts only. No PSN ID, lap times, car or event names, or file names.",
                checked = analyticsEnabled,
                modifier = Modifier.testTag("analytics-enabled"),
            ) {
                analyticsEnabled = it
                Telemetry.setEnabled(context, it)
            }
            SettingRow(
                label = "Copy diagnostics",
                value = "Log and clip facts",
                onClick = {
                    val report = buildString {
                        appendLine("LapCraft diagnostics")
                        Diagnostics.tail(context, 40).forEach { appendLine(it) }
                    }
                    val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                    clipboard.setPrimaryClip(ClipData.newPlainText("LapCraft diagnostics", report))
                    Toast.makeText(context, "Diagnostics copied", Toast.LENGTH_SHORT).show()
                },
            )
        }

        SectionCard(title = "About") {
            SettingRow(
                label = "Version",
                value = "${BuildConfig.VERSION_NAME} · ${BuildConfig.UPDATE_CHANNEL}",
                modifier = Modifier.testTag("about-expand"),
                onClick = {
                    aboutExpanded = !aboutExpanded
                    if (!developerTools) {
                        val now = System.currentTimeMillis()
                        if (now - tapsStartMs > TAP_WINDOW_MS) {
                            versionTaps = 0
                            tapsStartMs = now
                        }
                        versionTaps++
                        when {
                            versionTaps >= TAPS_TO_UNLOCK -> {
                                versionTaps = 0
                                developerTools = true
                                settings.developerTools = true
                                Toast.makeText(context, "Developer tools enabled", Toast.LENGTH_SHORT).show()
                            }
                            versionTaps >= 4 -> {
                                val remaining = TAPS_TO_UNLOCK - versionTaps
                                Toast.makeText(
                                    context,
                                    "$remaining more tap${if (remaining == 1) "" else "s"} to unlock developer tools",
                                    Toast.LENGTH_SHORT,
                                ).show()
                            }
                        }
                    }
                },
                trailing = { Chevron(expanded = aboutExpanded) },
            )
            if (aboutExpanded) {
                BuildRow("Version", BuildConfig.VERSION_NAME)
                BuildRow("Version code", BuildConfig.VERSION_CODE.toString())
                BuildRow("Update channel", BuildConfig.UPDATE_CHANNEL)
                BuildRow("Build number", BuildConfig.BUILD_NUMBER)
                BuildRow("Commit", BuildConfig.GIT_SHA)
            }
            DataSourcesBlock()
        }
    }

    if (accountDialog) {
        AlertDialog(
            onDismissRequest = { accountDialog = false },
            title = { Text("Account") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (token != null) {
                        Text(
                            accountEmail.ifBlank { "Signed in" },
                            style = MaterialTheme.typography.titleMedium,
                        )
                        Text(
                            "Publishing and fetching use this account.",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    } else {
                        OutlinedTextField(
                            value = signInEmail,
                            onValueChange = {
                                signInEmail = it
                                authError = null
                            },
                            label = { Text("Email") },
                            singleLine = true,
                            keyboardOptions = KeyboardOptions(
                                keyboardType = KeyboardType.Email,
                                imeAction = ImeAction.Next,
                            ),
                            modifier = Modifier.fillMaxWidth().testTag("settings-account-email"),
                        )
                        if (codeSent) {
                            OutlinedTextField(
                                value = signInCode,
                                onValueChange = {
                                    signInCode = it
                                    authError = null
                                },
                                label = { Text("Sign in code") },
                                singleLine = true,
                                keyboardOptions = KeyboardOptions(
                                    keyboardType = KeyboardType.Number,
                                    imeAction = ImeAction.Done,
                                ),
                                modifier = Modifier.fillMaxWidth().testTag("settings-account-code"),
                            )
                        }
                        authError?.let {
                            Text(
                                it,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.error,
                            )
                        }
                        Text(
                            "We email a six-digit code. No password.",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            },
            confirmButton = {
                if (token != null) {
                    TextButton(
                        onClick = { signOut() },
                        modifier = Modifier.testTag("settings-account-signout"),
                    ) {
                        Text("Sign out", color = MaterialTheme.colorScheme.error)
                    }
                } else {
                    TextButton(
                        onClick = { submitAccount() },
                        enabled = !authBusy && signInEmail.isNotBlank() &&
                            (!codeSent || signInCode.length >= 4),
                        modifier = Modifier.testTag("settings-account-primary"),
                    ) {
                        Text(if (codeSent) "Sign in" else "Send code")
                    }
                }
            },
            dismissButton = {
                TextButton(onClick = { accountDialog = false }) {
                    Text(if (token != null) "Close" else "Cancel")
                }
            },
        )
    }

    if (ipDialog) {
        var draft by remember { mutableStateOf(ps5Ip) }
        var draftError by remember { mutableStateOf(false) }
        AlertDialog(
            onDismissRequest = { ipDialog = false },
            title = { Text("PS5 address") },
            text = {
                Column {
                    OutlinedTextField(
                        value = draft,
                        onValueChange = {
                            draft = it
                            draftError = false
                        },
                        label = { Text("IPv4 address") },
                        placeholder = { Text("192.168.1.50") },
                        singleLine = true,
                        isError = draftError,
                        modifier = Modifier.fillMaxWidth().testTag("settings-ps5-ip"),
                        shape = RoundedCornerShape(12.dp),
                    )
                    Text(
                        "The app sends heartbeats to this address.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    if (draftError) {
                        Text(
                            "Enter a valid IPv4 address",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.error,
                        )
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    val normalized = Ipv4.normalize(draft)
                    if (normalized == null) {
                        draftError = true
                    } else {
                        ps5Ip = normalized
                        settings.savePs5Ip(normalized)
                        ipStatus = "Saved $normalized"
                        ipDialog = false
                    }
                }) { Text("Save IP") }
            },
            dismissButton = {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (ps5Ip.isNotBlank()) {
                        TextButton(onClick = {
                            ps5Ip = ""
                            settings.clearPs5Ip()
                            ipStatus = "Console address cleared"
                            ipDialog = false
                        }) { Text("Clear") }
                    }
                    TextButton(onClick = { ipDialog = false }) { Text("Cancel") }
                }
            },
        )
    }
}

private const val TAPS_TO_UNLOCK = 7
private const val TAP_WINDOW_MS = 3_000L

@Composable
internal fun ChevronDown() {
    Icon(
        imageVector = Icons.Filled.KeyboardArrowDown,
        contentDescription = null,
        tint = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

@Composable
internal fun Chevron(expanded: Boolean) {
    Icon(
        imageVector = if (expanded) Icons.Filled.KeyboardArrowUp else Icons.Filled.KeyboardArrowDown,
        contentDescription = null,
        tint = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

@Composable
private fun UpdatesContent(
    update: UpdateManager.State,
    onCheckUpdate: () -> Unit,
) {
    val context = LocalContext.current
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(
            updateSummary(update),
            style = MaterialTheme.typography.bodySmall,
            color = if (update is UpdateManager.State.Failed) {
                MaterialTheme.colorScheme.error
            } else {
                MaterialTheme.colorScheme.onSurfaceVariant
            },
        )
        when (update) {
            is UpdateManager.State.Available -> GhostPill(
                text = "Open releases",
                onClick = { UpdateManager.openReleasePage(context) },
            )
            is UpdateManager.State.Checking -> GhostPill(
                text = "Checking…",
                enabled = false,
                onClick = {},
            )
            else -> GhostPill("Check for updates", onClick = onCheckUpdate)
        }
    }
}

@Composable
private fun DataSourcesBlock() {
    val context = LocalContext.current
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        SectionLabel("Data sources")
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clickable {
                    val intent = Intent(Intent.ACTION_VIEW, Uri.parse(DriverProfileLinks.gridStatsHome))
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    runCatching { context.startActivity(intent) }
                }
                .testTag("ack-gridstats"),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text("GT GridStats ↗", style = MaterialTheme.typography.titleMedium)
                Text(
                    "Driver profiles, DR/SR ratings, Daily Race and Time Trial data, and the car catalogue.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Text(
                "gt-gridstats.com",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clickable {
                    val intent = Intent(Intent.ACTION_VIEW, Uri.parse(DriverProfileLinks.granTurismoHome))
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    runCatching { context.startActivity(intent) }
                }
                .testTag("ack-gt7"),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text("Gran Turismo 7 ↗", style = MaterialTheme.typography.titleMedium)
                Text(
                    "World Series championship schedule.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Text(
                "gran-turismo.com",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Text(
            "LapCraft is an independent project, not affiliated with GT GridStats, Polyphony Digital, or Sony Interactive Entertainment.",
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

private fun formatEventDate(timestampMs: Long): String =
    if (timestampMs <= 0) "never" else DateFormat.getDateTimeInstance().format(Date(timestampMs))

private fun updateSummary(update: UpdateManager.State): String = when (update) {
    is UpdateManager.State.Idle -> if (BuildConfig.UPDATE_CHANNEL == "stable") {
        "Checks GitHub releases once a day."
    } else {
        "Checks GitHub releases on every launch."
    }
    is UpdateManager.State.Checking -> "Checking for updates…"
    is UpdateManager.State.UpToDate -> "You are on the latest build."
    is UpdateManager.State.Available -> buildString {
        append("Version ${update.manifest.versionName} (build ${update.manifest.versionCode}) is available.")
        if (update.manifest.notes.isNotBlank()) append(" ${update.manifest.notes}")
    }
    is UpdateManager.State.Failed -> update.message
}

@Composable
private fun BuildRow(label: String, value: String) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(
            label,
            modifier = Modifier.weight(1f),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        NumericText(value, style = MaterialTheme.typography.bodySmall)
    }
}
