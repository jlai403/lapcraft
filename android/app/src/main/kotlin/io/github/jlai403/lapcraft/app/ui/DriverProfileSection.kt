package io.github.jlai403.lapcraft.app.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import io.github.jlai403.lapcraft.app.catalog.lapStore
import io.github.jlai403.lapcraft.app.profile.DriverProfileStore
import io.github.jlai403.lapcraft.app.profile.GridStatsProfileClient
import io.github.jlai403.lapcraft.app.profile.countryFlagEmoji
import io.github.jlai403.lapcraft.app.profile.needsRefresh
import io.github.jlai403.lapcraft.app.profile.ratingWithAgeLabel
import io.github.jlai403.lapcraft.core.profile.DriverProfile
import io.github.jlai403.lapcraft.core.session.LapStore
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/**
 * The account and the driver it drives: sign-in status, the account's PSN ID, the
 * cached GT GridStats profile, the preferences that follow the account, and the
 * less-used driver tools behind one disclosure.
 */
@Composable
internal fun AccountSection(
    accountEmail: String,
    signedIn: Boolean,
    accountStatus: String?,
    syncSettings: Boolean,
    reconcileKey: Long,
    onAccountClick: () -> Unit,
    onSyncSettingsChange: (Boolean) -> Unit,
    onOpenCommunity: () -> Unit,
    lookupProfile: (suspend (String) -> DriverProfile)? = null,
    onPsnChanged: (String?) -> Unit = {},
) {
    val context = LocalContext.current
    val store = remember { DriverProfileStore(context) }
    val sessionStore = remember { lapStore(context) }
    val resolvedLookup: suspend (String) -> DriverProfile =
        lookupProfile ?: { GridStatsProfileClient { store.apiKey }.fetch(it) }
    val scope = rememberCoroutineScope()

    var profile by remember { mutableStateOf(store.owner()) }
    var fetching by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var savedProfiles by remember { mutableStateOf(store.profiles()) }
    var removingProfile by remember { mutableStateOf<DriverProfile?>(null) }
    var pendingProfiles by remember { mutableIntStateOf(staleDriverCount(store, sessionStore)) }
    var refreshingProfiles by remember { mutableStateOf(false) }
    var refreshProgress by remember { mutableStateOf("") }
    var refreshError by remember { mutableStateOf<String?>(null) }
    var apiKey by remember { mutableStateOf(store.apiKey.orEmpty()) }
    var keyStatus by remember { mutableStateOf<String?>(null) }
    var ratingTarget by remember { mutableStateOf<DriverProfile?>(null) }
    var ratingDr by remember { mutableStateOf("") }
    var ratingSr by remember { mutableStateOf("") }

    var psnDialog by remember { mutableStateOf(false) }
    var psnDraft by remember { mutableStateOf("") }
    var psnError by remember { mutableStateOf<String?>(null) }
    var driversExpanded by rememberSaveable { mutableStateOf(false) }

    LaunchedEffect(reconcileKey) {
        profile = store.owner()
        savedProfiles = store.profiles()
        pendingProfiles = staleDriverCount(store, sessionStore)
    }

    fun refreshPending() {
        pendingProfiles = staleDriverCount(store, sessionStore)
        savedProfiles = store.profiles()
    }

    fun fetchPending() {
        if (refreshingProfiles) return
        val targets = staleDriverPsns(store, sessionStore)
        if (targets.isEmpty()) {
            refreshPending()
            return
        }
        refreshingProfiles = true
        refreshError = null
        scope.launch {
            var done = 0
            for (psn in targets) {
                refreshProgress = "${done + 1} of ${targets.size}"
                try {
                    val fetched = resolvedLookup(psn)
                    store.save(fetched)
                    done++
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    refreshError = e.message ?: "Profile lookup failed."
                }
            }
            refreshProgress = ""
            refreshingProfiles = false
            refreshPending()
        }
    }

    fun refreshOne(psn: String) {
        if (refreshingProfiles) return
        refreshingProfiles = true
        refreshError = null
        scope.launch {
            try {
                store.save(resolvedLookup(psn))
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                refreshError = e.message ?: "Profile lookup failed."
            } finally {
                refreshingProfiles = false
                refreshPending()
            }
        }
    }

    fun refreshProfile() {
        val target = profile?.psnId ?: return
        if (fetching) return
        fetching = true
        error = null
        scope.launch {
            try {
                val fetched = resolvedLookup(target)
                store.save(fetched)
                store.setOwner(fetched)
                profile = store.owner()
                savedProfiles = store.profiles()
                refreshPending()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                error = e.message ?: "Profile lookup failed."
            } finally {
                fetching = false
            }
        }
    }

    fun savePsn() {
        val target = psnDraft.trim()
        if (target.isEmpty()) {
            psnError = "Enter a PSN ID."
            return
        }
        if (target.length > 32) {
            psnError = "PSN IDs are at most 32 characters."
            return
        }
        store.setOwner(store.profile(target) ?: DriverProfile(target, target, null))
        profile = store.owner()
        psnError = null
        psnDialog = false
        refreshPending()
        onPsnChanged(target)
    }

    fun removeOwner() {
        profile?.let { store.remove(it.psnId) }
        profile = null
        psnDraft = ""
        psnError = null
        psnDialog = false
        refreshPending()
        onPsnChanged(null)
    }

    SectionCard(title = "Account") {
        SettingRow(
            label = "Account",
            supporting = accountStatus,
            value = accountEmail.ifBlank { "Not signed in" },
            trailing = { ChevronDown() },
            onClick = onAccountClick,
            modifier = Modifier.testTag("settings-account"),
        )

        SettingRow(
            label = "PSN ID",
            value = profile?.psnId ?: "Not set",
            trailing = { ChevronDown() },
            onClick = {
                psnDraft = profile?.psnId.orEmpty()
                psnError = null
                psnDialog = true
            },
            modifier = Modifier.testTag("settings-profile-psn"),
        )

        profile?.let { loaded ->
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                countryFlagEmoji(loaded.countryCode)?.let {
                    Text(it, style = MaterialTheme.typography.headlineSmall)
                }
                Column(modifier = Modifier.weight(1f)) {
                    Text(loaded.nickname, style = MaterialTheme.typography.titleMedium)
                    Text(
                        loaded.psnId,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    loaded.ratingWithAgeLabel()?.let { rating ->
                        Text(
                            rating,
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                GhostPill(
                    text = if (fetching) "Refreshing…" else "Refresh",
                    onClick = { refreshProfile() },
                    enabled = !fetching,
                    modifier = Modifier.testTag("settings-profile-fetch"),
                )
            }
            Text(
                "Profile from GT GridStats.",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }

        error?.let {
            Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
        }

        if (signedIn) {
            SettingToggleRow(
                label = "Sync settings",
                supporting = "Display, replay, and capture preferences follow your account. The console address, usage sharing, and API keys stay on this device.",
                checked = syncSettings,
                modifier = Modifier.testTag("settings-sync"),
                onCheckedChange = onSyncSettingsChange,
            )
        }

        val others = savedProfiles.filterNot { it.psnId.equals(profile?.psnId, ignoreCase = true) }
        SettingRow(
            label = "Drivers and ratings",
            value = if (others.isEmpty()) "None saved" else "${others.size} saved",
            trailing = { Chevron(expanded = driversExpanded) },
            onClick = { driversExpanded = !driversExpanded },
            modifier = Modifier.testTag("settings-drivers-expand"),
        )

        if (driversExpanded) {
            if (others.isEmpty()) {
                Text(
                    "Drivers from your laps appear here.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            others.forEach { saved ->
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    countryFlagEmoji(saved.countryCode)?.let {
                        Text(it, style = MaterialTheme.typography.titleMedium)
                    }
                    Column(modifier = Modifier.weight(1f)) {
                        Text(saved.nickname, style = MaterialTheme.typography.bodyMedium)
                        Text(
                            listOfNotNull(saved.psnId, saved.ratingWithAgeLabel()).joinToString(" · "),
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    GhostPill(
                        text = "Rating",
                        onClick = {
                            ratingTarget = saved
                            ratingDr = saved.dr.orEmpty()
                            ratingSr = saved.sr.orEmpty()
                        },
                        modifier = Modifier.testTag("settings-driver-rating-${saved.psnId.lowercase()}"),
                    )
                    if (saved.needsRefresh(System.currentTimeMillis(), !store.apiKey.isNullOrBlank())) {
                        GhostPill(
                            text = "Refresh",
                            onClick = { refreshOne(saved.psnId) },
                            enabled = !refreshingProfiles,
                            modifier = Modifier.testTag("settings-driver-refresh-${saved.psnId.lowercase()}"),
                        )
                    }
                    GhostPill(
                        text = "Remove",
                        onClick = { removingProfile = saved },
                        contentColor = MaterialTheme.colorScheme.error,
                        modifier = Modifier.testTag("settings-driver-remove-${saved.psnId.lowercase()}"),
                    )
                }
            }

            if (pendingProfiles > 0 || refreshingProfiles) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    GhostPill(
                        text = if (refreshingProfiles) {
                            if (refreshProgress.isBlank()) "Refreshing…" else "Refreshing $refreshProgress…"
                        } else {
                            "Refresh profiles ($pendingProfiles)"
                        },
                        onClick = { fetchPending() },
                        enabled = !refreshingProfiles,
                        modifier = Modifier.testTag("settings-profile-fetch-missing"),
                    )
                    refreshError?.let {
                        Text(
                            it,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.error,
                        )
                    }
                }
                Text(
                    "Refresh fetches missing profiles and ratings older than a week from GT GridStats.",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            SectionLabel("GT GridStats API key (optional)")
            Text(
                "Enables DR/SR and car names. The key stays on this device.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            OutlinedTextField(
                value = apiKey,
                onValueChange = {
                    apiKey = it
                    keyStatus = null
                },
                label = { Text("API key") },
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                modifier = Modifier.fillMaxWidth().testTag("settings-gridstats-key"),
                shape = RoundedCornerShape(12.dp),
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                GhostPill(
                    text = "Save key",
                    onClick = {
                        store.apiKey = apiKey
                        keyStatus = if (apiKey.isBlank()) "Cleared" else "Saved"
                    },
                    modifier = Modifier.testTag("settings-gridstats-key-save"),
                )
                if (store.apiKey != null) {
                    GhostPill(
                        text = "Clear",
                        onClick = {
                            store.apiKey = null
                            apiKey = ""
                            keyStatus = "Cleared"
                        },
                        contentColor = MaterialTheme.colorScheme.error,
                        modifier = Modifier.testTag("settings-gridstats-key-clear"),
                    )
                }
            }
            keyStatus?.let {
                Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            Text(
                "Fetching sends only your PSN ID to gt-gridstats.com.",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }

        SettingRow(
            label = "Publish and fetch",
            supporting = if (signedIn) null else "Sign in to publish and fetch laps.",
            trailing = { ChevronDown() },
            onClick = onOpenCommunity,
            modifier = Modifier.testTag("settings-community"),
        )
    }

    if (psnDialog) {
        AlertDialog(
            onDismissRequest = { psnDialog = false },
            title = { Text("PSN ID") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(
                        value = psnDraft,
                        onValueChange = {
                            psnDraft = it
                            psnError = null
                        },
                        label = { Text("PSN ID") },
                        placeholder = { Text("Your PlayStation Network ID") },
                        singleLine = true,
                        isError = psnError != null,
                        modifier = Modifier.fillMaxWidth().testTag("settings-profile-psn-field"),
                        shape = RoundedCornerShape(12.dp),
                    )
                    Text(
                        "Used as the default driver for new laps. Laps keep their driver if you change it later.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    psnError?.let {
                        Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
                    }
                }
            },
            confirmButton = {
                TextButton(
                    onClick = { savePsn() },
                    modifier = Modifier.testTag("settings-profile-save"),
                ) { Text("Save") }
            },
            dismissButton = {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (profile != null) {
                        TextButton(
                            onClick = { removeOwner() },
                            modifier = Modifier.testTag("settings-profile-remove"),
                        ) { Text("Remove", color = MaterialTheme.colorScheme.error) }
                    }
                    TextButton(onClick = { psnDialog = false }) { Text("Cancel") }
                }
            },
        )
    }

    removingProfile?.let { target ->
        AlertDialog(
            onDismissRequest = { removingProfile = null },
            title = { Text("Remove ${target.nickname}?") },
            text = { Text("Laps keep the PSN ID; only the cached profile is deleted.") },
            confirmButton = {
                TextButton(
                    onClick = {
                        store.remove(target.psnId)
                        removingProfile = null
                        refreshPending()
                    },
                    modifier = Modifier.testTag("settings-driver-remove-confirm"),
                ) {
                    Text("Remove", color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = {
                TextButton(onClick = { removingProfile = null }) { Text("Keep") }
            },
        )
    }

    ratingTarget?.let { target ->
        AlertDialog(
            onDismissRequest = { ratingTarget = null },
            title = { Text("Set rating for ${target.nickname}") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(
                        "Manual entry for drivers without a GT GridStats API key.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    OutlinedTextField(
                        value = ratingDr,
                        onValueChange = { ratingDr = it },
                        label = { Text("DR (A+, A, B, ...)") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    OutlinedTextField(
                        value = ratingSr,
                        onValueChange = { ratingSr = it },
                        label = { Text("SR (S, A, B, ...)") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    store.save(
                        target.copy(
                            dr = ratingDr.trim().uppercase().takeIf { it.isNotEmpty() },
                            sr = ratingSr.trim().uppercase().takeIf { it.isNotEmpty() },
                            fetchedAtMs = null,
                            notFound = false,
                        ),
                    )
                    savedProfiles = store.profiles()
                    ratingTarget = null
                }) { Text("Save") }
            },
            dismissButton = {
                TextButton(onClick = { ratingTarget = null }) { Text("Cancel") }
            },
        )
    }
}

/** Drivers on saved laps whose cached profile is missing or carries a stale rating. */
private fun staleDriverPsns(store: DriverProfileStore, sessionStore: LapStore): List<String> {
    val expectRating = !store.apiKey.isNullOrBlank()
    val now = System.currentTimeMillis()
    return sessionStore.summaries()
        .mapNotNull { it.driverPsnId }
        .distinct()
        .filter { psn ->
            val cached = store.profile(psn)
            cached == null || cached.needsRefresh(now, expectRating)
        }
}

private fun staleDriverCount(store: DriverProfileStore, sessionStore: LapStore): Int =
    staleDriverPsns(store, sessionStore).size
