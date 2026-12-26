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
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.jlai403.lapcraft.app.account.AccountIdentity
import io.github.jlai403.lapcraft.app.account.AccountTokenStore
import io.github.jlai403.lapcraft.app.account.resolveAccountId
import io.github.jlai403.lapcraft.app.catalog.lapStore
import io.github.jlai403.lapcraft.app.profile.DriverProfileStore
import io.github.jlai403.lapcraft.app.publish.PublishJob
import io.github.jlai403.lapcraft.app.publish.PublishKind
import io.github.jlai403.lapcraft.app.publish.PublishOrigin
import io.github.jlai403.lapcraft.app.publish.PublishRuntime
import io.github.jlai403.lapcraft.app.publish.PublishStatus
import io.github.jlai403.lapcraft.app.publish.statusLabel
import io.github.jlai403.lapcraft.app.settings.SettingsStore
import io.github.jlai403.lapcraft.community.api.BoardLap
import io.github.jlai403.lapcraft.community.api.BoardSort
import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.community.api.HttpCommunityApi
import io.github.jlai403.lapcraft.community.api.displayMessage
import io.github.jlai403.lapcraft.community.fetch.FetchLap
import io.github.jlai403.lapcraft.community.own.ReconcilePublishedRefs
import io.github.jlai403.lapcraft.community.own.RestoreOwnLap
import io.github.jlai403.lapcraft.core.events.EventKind
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapSummary
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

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
    val defaultApi = remember {
        HttpCommunityApi(io.github.jlai403.lapcraft.BuildConfig.COMMUNITY_API_URL) { tokens.token() }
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
    var identityError by remember { mutableStateOf<String?>(null) }
    var fetching by remember { mutableStateOf<String?>(null) }
    var ownLaps by remember { mutableStateOf<List<BoardLap>>(emptyList()) }
    var localLaps by remember { mutableStateOf<List<LapSummary>>(emptyList()) }
    var accountId by remember { mutableStateOf<String?>(null) }
    var uploadJobId by remember { mutableStateOf<String?>(null) }
    var reloadKey by remember { mutableStateOf(0) }
    val publishJobs by PublishRuntime.jobs.collectAsStateWithLifecycle()
    val uploadingJobs = publishJobs
        .filter { it.kind == PublishKind.Replay && it.active }
        .associateBy { it.lapId }
    val uploadJob = publishJobs.firstOrNull { it.id == uploadJobId }

    LaunchedEffect(uploadJob?.status) {
        val job = uploadJob ?: return@LaunchedEffect
        if (job.active) return@LaunchedEffect
        status = job.statusLabel()
        if (job.status == PublishStatus.Succeeded) reloadKey++
    }

    val local = remember(laps) {
        laps.filter { store.hasLap(LapId(it.id)) }.map { it.id }.toSet()
    }
    val localByPublishedId = localLaps.mapNotNull { lap ->
        val ref = lap.published ?: return@mapNotNull null
        if (!lap.publishedHere) return@mapNotNull null
        ref.id to lap
    }.toMap()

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

    LaunchedEffect(authenticated) {
        if (!authenticated) {
            token = null
            accountId = null
            identityError = null
            ownLaps = emptyList()
            localLaps = emptyList()
        }
    }

    LaunchedEffect(authenticated, segment, accountId, reloadKey) {
        if (!authenticated || segment != 1) return@LaunchedEffect
        val id = accountId
        if (id == null) {
            when (val identity = resolveAccountId(api, tokens)) {
                is AccountIdentity.Resolved -> {
                    accountId = identity.accountId
                    token = tokens.token()
                    identityError = null
                }
                AccountIdentity.SignedOut -> {
                    token = tokens.token()
                    identityError = null
                }
                is AccountIdentity.Unavailable -> {
                    token = tokens.token()
                    identityError = identity.message
                }
            }
            return@LaunchedEffect
        }
        localLaps = store.summaries(id)
        val all = mutableListOf<BoardLap>()
        var cursor: String? = null
        while (true) {
            when (val result = api.ownLaps(cursor)) {
                is CommunityOutcome.Ok -> {
                    all += result.value.laps
                    val next = result.value.next
                    if (next == null) break
                    cursor = next
                }
                else -> {
                    status = result.displayMessage.ifBlank { "The community did not answer." }
                    return@LaunchedEffect
                }
            }
        }
        ReconcilePublishedRefs(store).reconcile(id, all)
        localLaps = store.summaries(id)
        ownLaps = all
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

    fun unpublish(row: BoardLap, local: LapSummary?) {
        if (local != null) {
            PublishRuntime.cancelForLap(context, local.lapId.value)
            PublishRuntime.forgetServerId(context, local.lapId.value)
        }
        scope.launch {
            when (val result = api.unpublish(row.id)) {
                is CommunityOutcome.Ok -> {
                    local?.let { store.markPublished(it.lapId, null) }
                    reloadKey++
                    status = if (local == null) {
                        "Unpublished."
                    } else {
                        "Unpublished. The lap stays on this device."
                    }
                }
                else -> status = result.displayMessage.ifBlank { "The community did not answer." }
            }
        }
    }

    fun download(row: BoardLap) {
        val id = accountId ?: return
        scope.launch {
            when (val result = RestoreOwnLap(store, api).restore(row.id, id)) {
                is CommunityOutcome.Ok -> {
                    onOpenLap(result.value)
                    reloadKey++
                }
                else -> status = result.displayMessage.ifBlank { "The community did not answer." }
            }
        }
    }

    fun uploadReplay(lap: LapSummary) {
        if (lap.published == null) return
        status = null
        uploadJobId = PublishRuntime.enqueue(context, lap.lapId.value, PublishOrigin.Manual, PublishKind.Replay).id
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

        identityError?.let {
            Row(
                modifier = Modifier.fillMaxWidth().padding(top = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    it,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.error,
                    modifier = Modifier.weight(1f),
                )
                GhostPill(
                    text = "Retry",
                    onClick = { reloadKey++ },
                    modifier = Modifier.testTag("yours-retry"),
                )
            }
        }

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
                rows = ownLaps,
                localFor = { localByPublishedId[it] },
                profiles = profiles,
                uploadingJobs = uploadingJobs,
                onUploadReplay = ::uploadReplay,
                onUnpublish = ::unpublish,
                onDownload = ::download,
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
    rows: List<BoardLap>,
    localFor: (String) -> LapSummary?,
    profiles: DriverProfileStore,
    uploadingJobs: Map<String, PublishJob>,
    onUploadReplay: (LapSummary) -> Unit,
    onUnpublish: (BoardLap, LapSummary?) -> Unit,
    onDownload: (BoardLap) -> Unit,
) {
    if (rows.isEmpty()) {
        Text(
            "No published laps yet. Publish one from its edit sheet or the lap row menu.",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 24.dp),
        )
        return
    }

    LazyColumn(modifier = Modifier.fillMaxSize().padding(top = 4.dp)) {
        items(rows, key = { it.id }) { row ->
            val local = localFor(row.id)
            Column {
                val profile = row.driverPsnId?.let { profiles.profile(it) }
                LapRowContent(
                    driverName = profile?.nickname ?: row.driverPsnId ?: "Driver not set",
                    driverCountry = profile?.countryCode ?: row.driverCountry,
                    trackLabel = row.trackLabel,
                    eventLabel = row.event?.label,
                    carName = row.carName,
                    timeText = lapTimeLabel(row.lapTimeMs),
                    dateLabel = shortDateLabel(row.publishedAt ?: row.capturedAt),
                    published = true,
                    hasReplay = local?.hasReplay == true,
                    replayPending = local?.replayPending == true,
                    modifier = Modifier.padding(top = 12.dp),
                )
                Row(
                    modifier = Modifier.fillMaxWidth().padding(bottom = 6.dp),
                    horizontalArrangement = Arrangement.End,
                ) {
                    if (local == null) {
                        TextButton(
                            onClick = { onDownload(row) },
                            modifier = Modifier.testTag("yours-download-${row.id}"),
                        ) { Text("Download") }
                    } else {
                        if (local.hasReplay) {
                            val upload = uploadingJobs[local.lapId.value]
                            TextButton(
                                enabled = uploadingJobs.isEmpty(),
                                onClick = { onUploadReplay(local) },
                                modifier = Modifier.testTag("yours-upload-${local.lapId.value}"),
                            ) {
                                Text(upload?.statusLabel() ?: "Upload replay")
                            }
                        }
                        TextButton(
                            onClick = { onUnpublish(row, local) },
                            modifier = Modifier.testTag("yours-unpublish-${local.lapId.value}"),
                        ) { Text("Unpublish") }
                    }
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
