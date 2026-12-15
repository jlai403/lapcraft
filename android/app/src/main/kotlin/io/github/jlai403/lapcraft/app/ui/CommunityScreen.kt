package io.github.jlai403.lapcraft.app.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Clear
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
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
import io.github.jlai403.lapcraft.app.profile.DriverProfileStore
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
import kotlinx.coroutines.launch
import java.io.File

/**
 * The community tab. Signed out it is one card and a sign-in; signed in it has two
 * segments: Browse, a search-first feed of published laps, and Yours, the laps this
 * account has published. A tap on a Browse row fetches and opens the ordinary player.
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
    val profiles = remember { DriverProfileStore(context) }
    val scope = rememberCoroutineScope()

    var token by remember { mutableStateOf(tokens.token()) }
    val defaultApi = remember(token) {
        HttpCommunityApi(io.github.jlai403.lapcraft.BuildConfig.COMMUNITY_API_URL) { token }
    }
    val api = accountApi ?: defaultApi
    val authenticated = signedIn ?: (token != null)

    var accountDialog by remember { mutableStateOf(false) }
    var segment by remember { mutableStateOf(0) }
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
    var published by remember { mutableStateOf<List<LapSummary>>(emptyList()) }
    var uploadingId by remember { mutableStateOf<String?>(null) }
    var reloadKey by remember { mutableStateOf(0) }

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

    LaunchedEffect(authenticated, segment, reloadKey) {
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
            when (val result = FetchLap(store, api).fetch(lap.id)) {
                is CommunityOutcome.Ok -> onOpenLap(id)
                else -> status = result.displayMessage
            }
            fetching = null
            reloadKey++
        }
    }

    fun unpublish(lap: LapSummary) {
        val publishedRef = lap.published ?: return
        scope.launch {
            when (val result = api.unpublish(publishedRef.id)) {
                is CommunityOutcome.Ok -> {
                    store.markPublished(lap.lapId, null)
                    reloadKey++
                    status = "Unpublished. The lap stays on this device."
                }
                else -> status = result.displayMessage
            }
        }
    }

    fun uploadReplay(lap: LapSummary) {
        val publishedRef = lap.published ?: return
        val replay = File(store.lapDir(lap.lapId), "replay.mp4")
        uploadingId = publishedRef.id
        status = "Uploading replay…"
        scope.launch {
            when (val result = UploadClip(api).upload(publishedRef.id, replay)) {
                is CommunityOutcome.Ok -> status = "Replay uploaded."
                else -> status = result.displayMessage
            }
            uploadingId = null
        }
    }

    Column(modifier = Modifier.fillMaxSize().padding(horizontal = 20.dp, vertical = 8.dp)) {
        ScreenHeader(title = "Community")

        if (!authenticated) {
            SignedOutCard(onSignIn = { accountDialog = true })
            return@Column
        }

        SegmentedChoice(
            options = listOf("Browse", "Yours"),
            selectedIndex = segment,
            onSelect = { segment = it },
            modifier = Modifier.padding(top = 8.dp),
        )

        status?.let {
            Text(
                it,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(top = 8.dp),
            )
        }

        if (segment == 0) {
            BrowseContent(
                query = query,
                onQueryChange = { query = it },
                kind = kind,
                onKindChange = { kind = it },
                sort = sort,
                onSortChange = { sort = it },
                laps = laps,
                loading = loading,
                loadingMore = loadingMore,
                error = error,
                hasMore = next != null,
                local = local,
                fetching = fetching,
                onOpen = ::open,
                onLoadMore = { scope.launch { load(reset = false) } },
                onRetry = { scope.launch { load(reset = true) } },
            )
        } else {
            YoursContent(
                laps = published,
                profiles = profiles,
                uploadingId = uploadingId,
                onUploadReplay = ::uploadReplay,
                onUnpublish = ::unpublish,
            )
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
}

@Composable
private fun SignedOutCard(onSignIn: () -> Unit) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(top = 24.dp),
        horizontalAlignment = Alignment.Start,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Icon(
            FilterIcons.Groups,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.size(28.dp),
        )
        Text(
            "See laps other drivers have published, and share yours.",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        GhostPill(
            text = "Sign in",
            onClick = onSignIn,
            modifier = Modifier.testTag("community-signin"),
        )
    }
}

@Composable
private fun BrowseContent(
    query: String,
    onQueryChange: (String) -> Unit,
    kind: EventKind?,
    onKindChange: (EventKind?) -> Unit,
    sort: BoardSort,
    onSortChange: (BoardSort) -> Unit,
    laps: List<BoardLap>,
    loading: Boolean,
    loadingMore: Boolean,
    error: String?,
    hasMore: Boolean,
    local: Set<String>,
    fetching: String?,
    onOpen: (BoardLap) -> Unit,
    onLoadMore: () -> Unit,
    onRetry: () -> Unit,
) {
    OutlinedTextField(
        value = query,
        onValueChange = onQueryChange,
        placeholder = { Text("Track, car, or driver") },
        singleLine = true,
        shape = RoundedCornerShape(24.dp),
        leadingIcon = { Icon(Icons.Filled.Search, contentDescription = null) },
        trailingIcon = {
            if (query.isNotEmpty()) {
                IconButton(onClick = { onQueryChange("") }) {
                    Icon(Icons.Filled.Clear, contentDescription = "Clear search")
                }
            }
        },
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        modifier = Modifier.fillMaxWidth().padding(top = 10.dp).testTag("community-search"),
    )

    SegmentedChoice(
        options = KINDS.map { it.label },
        selectedIndex = KINDS.indexOfFirst { it.kind == kind }.coerceAtLeast(0),
        onSelect = { onKindChange(KINDS[it].kind) },
        modifier = Modifier.padding(top = 10.dp),
    )

    Row(
        modifier = Modifier.fillMaxWidth().padding(top = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            when {
                loading && laps.isEmpty() -> ""
                laps.size == 1 -> "1 lap"
                else -> "${laps.size} laps"
            },
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.weight(1f),
        )
        GhostPill(
            text = if (sort == BoardSort.Fastest) "Fastest" else "Newest",
            onClick = { onSortChange(if (sort == BoardSort.Fastest) BoardSort.Newest else BoardSort.Fastest) },
            modifier = Modifier.testTag("community-sort"),
        )
    }

    when {
        loading && laps.isEmpty() -> Column(modifier = Modifier.padding(top = 4.dp)) {
            repeat(3) {
                LapRowSkeleton()
                HorizontalDivider(color = Hairline)
            }
        }

        error != null && laps.isEmpty() -> Column(
            modifier = Modifier.padding(top = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                error,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.error,
            )
            GhostPill(text = "Retry", onClick = onRetry, modifier = Modifier.testTag("community-retry"))
        }

        laps.isEmpty() -> Column(
            modifier = Modifier.padding(top = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                if (query.isBlank()) "No published laps yet." else "No laps match that search.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            if (query.isNotBlank()) {
                GhostPill(
                    text = "Clear search",
                    onClick = { onQueryChange("") },
                    modifier = Modifier.testTag("community-clear-search"),
                )
            }
        }

        else -> LazyColumn(modifier = Modifier.fillMaxSize().padding(top = 4.dp)) {
            groups(laps).forEach { (key, rows) ->
                val best = rows.minOfOrNull { it.lapTimeMs }
                item(key = "header-$key") {
                    Column(modifier = Modifier.padding(top = 14.dp, bottom = 6.dp)) {
                        Text(
                            text = rows.first().event?.label ?: "No event",
                            style = MaterialTheme.typography.titleSmall,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        val summary = buildString {
                            append(if (rows.size == 1) "1 lap" else "${rows.size} laps")
                            if (best != null) append(" · Best ${lapTimeLabel(best)}")
                        }
                        Text(
                            summary,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                items(rows, key = { it.id }) { lap ->
                    CommunityRow(
                        lap = lap,
                        inLibrary = lap.id in local,
                        fetching = fetching == lap.id,
                        fastest = best != null && lap.lapTimeMs == best,
                        deltaMs = if (best != null && lap.lapTimeMs != best) lap.lapTimeMs - best else null,
                        onClick = { onOpen(lap) },
                    )
                    HorizontalDivider(color = Hairline)
                }
            }
            if (hasMore) {
                item(key = "more") {
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(vertical = 12.dp),
                        horizontalArrangement = Arrangement.Center,
                    ) {
                        GhostPill(
                            text = if (loadingMore) "Loading…" else "Load more",
                            onClick = onLoadMore,
                            enabled = !loadingMore,
                            modifier = Modifier.testTag("community-more"),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun CommunityRow(
    lap: BoardLap,
    inLibrary: Boolean,
    fetching: Boolean,
    fastest: Boolean,
    deltaMs: Int?,
    onClick: () -> Unit,
) {
    LapRowContent(
        driverName = lap.driverPsnId ?: "Driver not set",
        driverCountry = lap.driverCountry,
        trackLabel = lap.trackLabel,
        eventLabel = lap.event?.label,
        carName = lap.carName,
        timeText = lapTimeLabel(lap.lapTimeMs),
        timeOverride = if (fetching) "Fetching…" else null,
        fastest = fastest,
        deltaMs = deltaMs,
        showFastestLabel = false,
        dateLabel = shortDateLabel(lap.publishedAt ?: lap.capturedAt),
        hasReplay = lap.hasClip && !inLibrary,
        inLibrary = inLibrary,
        muted = false,
        modifier = Modifier
            .testTag("community-lap-${lap.id}")
            .clickable(onClick = onClick)
            .padding(horizontal = 20.dp, vertical = 12.dp),
    )
}

@Composable
private fun YoursContent(
    laps: List<LapSummary>,
    profiles: DriverProfileStore,
    uploadingId: String?,
    onUploadReplay: (LapSummary) -> Unit,
    onUnpublish: (LapSummary) -> Unit,
) {
    if (laps.isEmpty()) {
        Text(
            "No published laps yet. Publish one from its edit sheet or the lap row menu.",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 24.dp),
        )
        return
    }

    LazyColumn(modifier = Modifier.fillMaxSize().padding(top = 4.dp)) {
        items(laps, key = { it.lapId.value }) { lap ->
            Column {
                val profile = lap.driverPsnId?.let { profiles.profile(it) }
                LapRowContent(
                    driverName = profile?.nickname ?: lap.driverPsnId ?: "Driver not set",
                    driverCountry = profile?.countryCode ?: lap.driverCountry,
                    trackLabel = lap.trackLabel,
                    carName = lap.carName,
                    timeText = lapTimeLabel(lap.lapTimeMs),
                    dateLabel = shortDateLabel(lap.published?.publishedAt ?: lap.createdAt),
                    published = true,
                    hasReplay = lap.hasReplay,
                    replayPending = lap.replayPending,
                    modifier = Modifier.padding(top = 12.dp),
                )
                Row(
                    modifier = Modifier.fillMaxWidth().padding(bottom = 6.dp),
                    horizontalArrangement = Arrangement.End,
                ) {
                    if (lap.hasReplay) {
                        TextButton(
                            enabled = uploadingId == null,
                            onClick = { onUploadReplay(lap) },
                            modifier = Modifier.testTag("yours-upload-${lap.lapId.value}"),
                        ) {
                            Text(if (uploadingId == lap.published?.id) "Uploading…" else "Upload replay")
                        }
                    }
                    TextButton(
                        onClick = { onUnpublish(lap) },
                        modifier = Modifier.testTag("yours-unpublish-${lap.lapId.value}"),
                    ) { Text("Unpublish") }
                }
            }
            HorizontalDivider(color = Hairline)
        }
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
