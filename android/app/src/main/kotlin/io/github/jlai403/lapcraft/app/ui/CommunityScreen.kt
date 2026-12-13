package io.github.jlai403.lapcraft.app.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.jlai403.lapcraft.app.account.AccountTokenStore
import io.github.jlai403.lapcraft.app.catalog.lapStore
import io.github.jlai403.lapcraft.app.settings.SettingsStore
import io.github.jlai403.lapcraft.community.api.BoardLap
import io.github.jlai403.lapcraft.community.api.BoardSort
import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.community.api.HttpCommunityApi
import io.github.jlai403.lapcraft.community.api.displayMessage
import io.github.jlai403.lapcraft.community.fetch.FetchLap
import io.github.jlai403.lapcraft.community.publish.UploadClip
import io.github.jlai403.lapcraft.core.events.EventKind
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapSummary
import kotlinx.coroutines.delay
import java.io.File
import kotlinx.coroutines.launch

/**
 * The community tab. Signed out it is one line and a sign-in; signed in it is a
 * search-first feed of published laps. A tap fetches the lap and opens the ordinary
 * player, so there is no separate lap screen for the community.
 */
@Composable
fun CommunityScreen(
    onOpenLap: (LapId) -> Unit,
    accountApi: CommunityApi? = null,
    signedIn: Boolean? = null,
) {
    val context = LocalContext.current
    val settings = remember { SettingsStore(context) }
    val tokens = remember { AccountTokenStore(context) }
    val store = remember { lapStore(context) }
    val scope = rememberCoroutineScope()

    var token by remember { mutableStateOf(tokens.token()) }
    val defaultApi = remember(settings.communityApiUrl, token) {
        HttpCommunityApi(settings.communityApiUrl) { token }
    }
    val api = accountApi ?: defaultApi
    val authenticated = signedIn ?: (token != null)
    val fetcher = remember(store, api) { FetchLap(store, api) }

    var accountDialog by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    var kind by remember { mutableStateOf<EventKind?>(null) }
    var sort by remember { mutableStateOf(BoardSort.Fastest) }
    var laps by remember { mutableStateOf<List<BoardLap>>(emptyList()) }
    var next by remember { mutableStateOf<String?>(null) }
    var loading by remember { mutableStateOf(false) }
    var loadingMore by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var status by remember { mutableStateOf<String?>(null) }
    var fetching by remember { mutableStateOf<String?>(null) }
    var publishedOpen by remember { mutableStateOf(false) }
    var published by remember { mutableStateOf<List<LapSummary>>(emptyList()) }
    var uploadingId by remember { mutableStateOf<String?>(null) }

    /** Which board rows are already on this device, so a row never offers a fetch it does not need. */
    val local = remember(laps) {
        laps.filter { store.hasLap(LapId(it.id)) }.map { it.id }.toSet()
    }

    suspend fun load(reset: Boolean) {
        if (reset) {
            loading = true
        } else {
            if (next == null || loadingMore) return
            loadingMore = true
        }
        val result = api.browse(
            q = query.trim(),
            kind = kind,
            trackId = null,
            carName = null,
            sort = sort,
            cursor = if (reset) null else next,
        )
        when (result) {
            is CommunityOutcome.Ok -> {
                laps = if (reset) result.value.laps else laps + result.value.laps
                next = result.value.next
                error = null
            }
            else -> error = result.displayMessage.ifBlank { "The community did not answer." }
        }
        loading = false
        loadingMore = false
    }

    LaunchedEffect(query, kind, sort, authenticated) {
        if (!authenticated) return@LaunchedEffect
        delay(250)
        load(reset = true)
    }

    LaunchedEffect(authenticated, publishedOpen) {
        if (authenticated) published = store.summaries().filter { it.published != null }
    }

    fun open(lap: BoardLap) {
        if (fetching != null) return
        val id = LapId(lap.id)
        if (store.hasLap(id)) {
            onOpenLap(id)
            return
        }
        scope.launch {
            fetching = lap.id
            status = null
            when (val result = fetcher.fetch(lap.id)) {
                is CommunityOutcome.Ok -> onOpenLap(id)
                else -> status = result.displayMessage
            }
            fetching = null
        }
    }

    fun unpublish(lap: LapSummary) {
        val publishedRef = lap.published ?: return
        scope.launch {
            when (val result = api.unpublish(publishedRef.id)) {
                is CommunityOutcome.Ok -> {
                    store.markPublished(lap.lapId, null)
                    published = store.summaries().filter { it.published != null }
                    status = "Unpublished. The lap stays on this device."
                }
                else -> status = result.displayMessage
            }
        }
    }

    Column(modifier = Modifier.fillMaxSize().padding(horizontal = 20.dp, vertical = 8.dp)) {
        ScreenHeader(
            title = "Community",
            subtitle = if (!authenticated) "Not signed in" else settings.accountEmail.ifBlank { "Signed in" },
            actions = {
                if (authenticated) {
                    GhostPill(
                        text = "Published · ${published.size}",
                        onClick = { publishedOpen = true },
                        modifier = Modifier.testTag("community-published"),
                    )
                }
            },
        )

        if (!authenticated) {
            Text(
                "See laps other drivers have published, and share yours.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(top = 24.dp),
            )
            GhostPill(
                text = "Sign in",
                onClick = { accountDialog = true },
                modifier = Modifier.padding(top = 12.dp).testTag("community-signin"),
            )
            return@Column
        }

        OutlinedTextField(
            value = query,
            onValueChange = { query = it },
            label = { Text("Search") },
            placeholder = { Text("Track, car, or driver") },
            singleLine = true,
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            modifier = Modifier.fillMaxWidth().padding(top = 8.dp).testTag("community-search"),
        )

        SegmentedChoice(
            options = KINDS.map { it.label },
            selectedIndex = KINDS.indexOfFirst { it.kind == kind }.coerceAtLeast(0),
            onSelect = { kind = KINDS[it].kind },
            modifier = Modifier.padding(top = 10.dp),
        )

        Row(
            modifier = Modifier.fillMaxWidth().padding(top = 6.dp),
            horizontalArrangement = Arrangement.End,
        ) {
            GhostPill(
                text = if (sort == BoardSort.Fastest) "Fastest" else "Newest",
                onClick = { sort = if (sort == BoardSort.Fastest) BoardSort.Newest else BoardSort.Fastest },
                modifier = Modifier.testTag("community-sort"),
            )
        }

        status?.let {
            Text(
                it,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.error,
                modifier = Modifier.padding(top = 6.dp),
            )
        }

        when {
            loading && laps.isEmpty() -> Text(
                "Looking for laps…",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(top = 24.dp),
            )

            error != null && laps.isEmpty() -> Text(
                error ?: "",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.error,
                modifier = Modifier.padding(top = 24.dp),
            )

            laps.isEmpty() -> Text(
                if (query.isBlank()) "No published laps yet." else "No laps match that search.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(top = 24.dp),
            )

            else -> LazyColumn(modifier = Modifier.fillMaxSize().padding(top = 8.dp)) {
                groups(laps).forEach { (key, rows) ->
                    item(key = "header-$key") {
                        Text(
                            text = rows.first().event?.label ?: "No event",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.padding(top = 14.dp, bottom = 6.dp),
                        )
                    }
                    items(rows, key = { it.id }) { lap ->
                        CommunityLapRow(
                            lap = lap,
                            inLibrary = lap.id in local,
                            fetching = fetching == lap.id,
                            onClick = { open(lap) },
                        )
                        HorizontalDivider(color = Hairline)
                    }
                }
                if (next != null) {
                    item(key = "more") {
                        Row(
                            modifier = Modifier.fillMaxWidth().padding(vertical = 12.dp),
                            horizontalArrangement = Arrangement.Center,
                        ) {
                            GhostPill(
                                text = if (loadingMore) "Loading…" else "Load more",
                                onClick = { scope.launch { load(reset = false) } },
                                enabled = !loadingMore,
                                modifier = Modifier.testTag("community-more"),
                            )
                        }
                    }
                }
            }
        }
    }

    if (accountDialog) {
        AccountDialog(
            api = api,
            tokens = tokens,
            email = settings.accountEmail,
            signedIn = authenticated,
            tagPrefix = "community-account",
            onDismiss = { accountDialog = false },
            onSignedIn = { address, newToken ->
                settings.accountEmail = address
                token = newToken
            },
        )
    }

    if (publishedOpen) {
        AlertDialog(
            onDismissRequest = { publishedOpen = false },
            title = { Text("Published") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    if (published.isEmpty()) {
                        Text(
                            "Publish a lap from its edit sheet.",
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    status?.let {
                        Text(
                            it,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    published.forEach { lap ->
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text(lap.trackLabel, style = MaterialTheme.typography.titleSmall)
                                Text(
                                    lapTimeLabel(lap.lapTimeMs),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                            if (lap.hasReplay) {
                                TextButton(
                                    enabled = uploadingId == null,
                                    onClick = {
                                        val ref = lap.published ?: return@TextButton
                                        val replay = File(store.lapDir(lap.lapId), "replay.mp4")
                                        uploadingId = ref.id
                                        status = "Uploading replay…"
                                        scope.launch {
                                            when (val result = UploadClip(api).upload(ref.id, replay)) {
                                                is CommunityOutcome.Ok -> status = "Replay uploaded."
                                                else -> status = result.displayMessage
                                            }
                                            uploadingId = null
                                        }
                                    },
                                ) {
                                    Text(if (uploadingId == lap.published?.id) "Uploading…" else "Upload replay")
                                }
                            }
                            TextButton(onClick = { unpublish(lap) }) { Text("Unpublish") }
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { publishedOpen = false }) { Text("Close") }
            },
        )
    }
}

private data class KindOption(val label: String, val kind: EventKind?)

private val KINDS = listOf(
    KindOption("All", null),
    KindOption("Daily", EventKind.Daily),
    KindOption("Time Trial", EventKind.TimeTrial),
    KindOption("World Series", EventKind.Championship),
)

/** First-appearance order, so a page never repeats a header it already showed. */
private fun groups(laps: List<BoardLap>): List<Pair<String, List<BoardLap>>> {
    val order = mutableListOf<String>()
    val byKey = mutableMapOf<String, MutableList<BoardLap>>()
    for (lap in laps) {
        val key = lap.event?.let { it.id.ifBlank { it.label } } ?: "none"
        if (key !in byKey) order += key
        byKey.getOrPut(key) { mutableListOf() } += lap
    }
    return order.map { it to (byKey[it] ?: emptyList()) }
}

@Composable
private fun CommunityLapRow(
    lap: BoardLap,
    inLibrary: Boolean,
    fetching: Boolean,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(vertical = 12.dp)
            .testTag("community-lap-${lap.id}"),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(
                lap.driverPsnId ?: "Driver not set",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                lap.trackLabel,
                style = MaterialTheme.typography.titleSmall,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                lap.carName,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Column(horizontalAlignment = Alignment.End) {
            Text(
                if (fetching) "Fetching…" else lapTimeLabel(lap.lapTimeMs),
                style = MaterialTheme.typography.titleMedium,
                color = if (fetching) MaterialTheme.colorScheme.onSurfaceVariant else MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.testTag("community-lap-time"),
            )
            if (inLibrary) {
                Text(
                    "In your library",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.primary,
                )
            }
        }
    }
}
