package io.github.jlai403.lapcraft.app.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.net.Uri
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Surface
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.KeyboardArrowLeft
import androidx.compose.material.icons.filled.KeyboardArrowRight
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import io.github.jlai403.lapcraft.app.Diagnostics
import io.github.jlai403.lapcraft.app.catalog.lapStore
import io.github.jlai403.lapcraft.app.replay.ClipStills
import io.github.jlai403.lapcraft.app.replay.ClipTrimmer
import io.github.jlai403.lapcraft.app.replay.HudProbe
import io.github.jlai403.lapcraft.app.replay.HudSyncResult
import io.github.jlai403.lapcraft.app.replay.HudTimerReader
import io.github.jlai403.lapcraft.app.replay.PlayStationApp
import io.github.jlai403.lapcraft.app.publish.AutoPublish
import io.github.jlai403.lapcraft.app.replay.ReplayStore
import io.github.jlai403.lapcraft.app.replay.TrimFailureReason
import io.github.jlai403.lapcraft.app.replay.TrimOutcome
import io.github.jlai403.lapcraft.app.replay.VideoTranscoder
import io.github.jlai403.lapcraft.app.replay.probeClip
import io.github.jlai403.lapcraft.app.replay.readFrameTimes
import io.github.jlai403.lapcraft.app.replay.trimFailureMessage
import io.github.jlai403.lapcraft.app.settings.ReplayAudio
import io.github.jlai403.lapcraft.app.settings.ReplayCodec
import io.github.jlai403.lapcraft.app.settings.ReplayKeyframes
import io.github.jlai403.lapcraft.app.settings.ReplayPreset
import io.github.jlai403.lapcraft.app.settings.ReplayResolution
import io.github.jlai403.lapcraft.app.settings.SettingsStore
import io.github.jlai403.lapcraft.app.settings.estimateReplayBytes
import io.github.jlai403.lapcraft.app.settings.estimatedOriginalBytes
import io.github.jlai403.lapcraft.app.settings.replayProfile
import io.github.jlai403.lapcraft.app.telemetry.Telemetry
import io.github.jlai403.lapcraft.core.clip.FrameTimeline
import io.github.jlai403.lapcraft.core.clip.HudRead
import io.github.jlai403.lapcraft.core.clip.HudSync
import io.github.jlai403.lapcraft.core.clip.LapClock
import io.github.jlai403.lapcraft.core.clip.SyncCheck
import io.github.jlai403.lapcraft.core.clip.SyncValidator
import io.github.jlai403.lapcraft.core.clip.TrackProgress
import io.github.jlai403.lapcraft.core.clip.TrimPlan
import io.github.jlai403.lapcraft.core.clip.TrimRange
import io.github.jlai403.lapcraft.core.clip.TrimTicks
import io.github.jlai403.lapcraft.core.model.Sample
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapView
import io.github.jlai403.lapcraft.core.session.toLapView
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

private const val STILL_WIDTH = 1280
private const val STILL_HEIGHT = 720
private const val STILL_DEBOUNCE_MS = 70L

@Composable
fun ImportSyncScreen(
    lapId: LapId,
    sourceUri: String?,
    onDone: () -> Unit,
    onCancel: () -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val store = remember { lapStore(context) }
    val trimmer = remember { ClipTrimmer() }
    val transcoder = remember { VideoTranscoder(context) }
    val settings = remember { SettingsStore(context) }
    var replayPreset by remember { mutableStateOf(settings.replayPreset) }
    var replayKeyframes by remember { mutableStateOf(settings.replayKeyframes) }
    var replayAudio by remember { mutableStateOf(settings.replayAudio) }
    var replayResolution by remember { mutableStateOf(settings.replayResolution) }
    var replayCodec by remember { mutableStateOf(settings.replayCodec) }
    var qualityExpanded by remember { mutableStateOf(false) }
    val effectiveProfile = remember(
        replayPreset,
        replayKeyframes,
        replayAudio,
        replayResolution,
        replayCodec,
    ) {
        replayProfile(replayPreset, replayKeyframes, replayAudio, replayResolution, replayCodec)
    }
    val hapticsEnabled = settings.hapticsEnabled

    var lap by remember { mutableStateOf<LapView?>(null) }
    var samples by remember { mutableStateOf<List<Sample>>(emptyList()) }
    var sourceFile by remember { mutableStateOf<File?>(null) }
    var attachedUri by remember { mutableStateOf(sourceUri) }
    val importLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument(),
    ) { uri ->
        if (uri != null) attachedUri = uri.toString()
    }
    fun openPlayStationApp() {
        if (!PlayStationApp.open(context)) {
            Toast.makeText(context, "PlayStation App is not available.", Toast.LENGTH_SHORT).show()
        }
    }

    var resolvingSource by remember { mutableStateOf(true) }
    var durationMs by remember { mutableLongStateOf(0L) }
    var frameStepMs by remember { mutableLongStateOf(33L) }
    var frameDurationUs by remember { mutableLongStateOf(33_000L) }
    var frameTimeline by remember { mutableStateOf<FrameTimeline?>(null) }
    var lapStartMs by remember { mutableStateOf<Long?>(null) }
    var autoSync by remember { mutableStateOf<AutoSync>(AutoSync.Idle) }
    var autoSyncProgress by remember { mutableStateOf(0) }
    var probes by remember { mutableStateOf<List<HudProbe>>(emptyList()) }
    var retry by remember { mutableIntStateOf(0) }
    var saving by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var confirmCancel by remember { mutableStateOf(false) }
    var hadClip by remember { mutableStateOf(false) }
    var viewerIndex by remember { mutableStateOf<Int?>(null) }
    var scrubBaseMs by remember { mutableLongStateOf(0L) }
    var startStill by remember { mutableStateOf<ImageBitmap?>(null) }
    var endStill by remember { mutableStateOf<ImageBitmap?>(null) }

    val stills = remember(sourceFile) { sourceFile?.let { ClipStills(it) } }
    DisposableEffect(stills) {
        onDispose { stills?.close() }
    }

    BackHandler { confirmCancel = true }

    LaunchedEffect(lapId, attachedUri) {
        resolvingSource = true
        error = null
        sourceFile = null
        durationMs = 0L
        frameTimeline = null
        lapStartMs = null
        probes = emptyList()
        autoSync = AutoSync.Idle
        autoSyncProgress = 0
        startStill = null
        endStill = null
        val record = withContext(Dispatchers.IO) { store.load(lapId) }
        if (record == null) {
            error = "Lap not found."
            resolvingSource = false
            return@LaunchedEffect
        }
        val loaded = record.toLapView()
        val dir = store.lapDir(lapId)
        hadClip = File(dir, "replay.mp4").isFile
        lap = loaded
        samples = withContext(Dispatchers.IO) {
            runCatching { store.readSamples(lapId) }.getOrDefault(emptyList())
        }

        val file = if (attachedUri != null) {
            val destination = ReplayStore.sourceFile(dir, 1)
            val copied = withContext(Dispatchers.IO) {
                ReplayStore.copy(context, Uri.parse(attachedUri), destination)
            }
            if (!copied) {
                error = "Could not read the replay. Download it in the PS App and pick the file instead."
                resolvingSource = false
                return@LaunchedEffect
            }
            withContext(Dispatchers.IO) { store.setSource(lapId, "source.mp4") }
            destination
        } else {
            File(dir, "source.mp4").takeIf { it.isFile }
        }

        if (file == null) {
            resolvingSource = false
            if (attachedUri != null) {
                error = "Could not read the replay. Download it in the PS App and pick the file instead."
            }
            return@LaunchedEffect
        }
        sourceFile = file
        val probe = withContext(Dispatchers.IO) { probeClip(file) }
        val floor = if (probe.durationMs <= 0L) loaded.lapTimeMs + loaded.leadInMs.toLong() else 0L
        durationMs = maxOf(probe.durationMs, floor)
        frameStepMs = probe.frameMs
        frameDurationUs = probe.frameDurationUs
        frameTimeline = withContext(Dispatchers.IO) { readFrameTimes(file) }
        resolvingSource = false
    }

    LaunchedEffect(sourceFile, lap, durationMs, retry) {
        val file = sourceFile ?: return@LaunchedEffect
        val loaded = lap ?: return@LaunchedEffect
        if (durationMs <= 0L) return@LaunchedEffect
        autoSync = AutoSync.Reading
        autoSyncProgress = 0
        probes = emptyList()
        val result = try {
            HudTimerReader.sync(
                file,
                loaded.lapTimeMs,
                loaded.lapSpanMs,
                durationMs,
                onProgress = { done, total ->
                    withContext(Dispatchers.Main) {
                        autoSyncProgress = (done * 100 / total.coerceAtLeast(1)).coerceIn(0, 100)
                    }
                },
                onProbe = { probe ->
                    withContext(Dispatchers.Main) {
                        probes = (probes + probe).sortedBy { it.clipMs }
                    }
                },
            )
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            null
        }
        if (result != null) {
            autoSync = AutoSync.Hud(result)
            lapStartMs = result.startMs
        } else {
            autoSync = AutoSync.Failed
            lapStartMs = null
        }
    }

    val currentLap = lap
    val chosenStart = lapStartMs
    val sync = if (currentLap != null && chosenStart != null) {
        LapClock.forLapStart(chosenStart, currentLap.lapTimeMs, currentLap.lapSpanMs)
    } else {
        null
    }
    val range = sync?.let { TrimPlan.forSync(it, durationMs, frameTimeline) }
    val estimateMs = range?.let { (it.endMs - it.startMs).coerceAtLeast(1) }
        ?: currentLap?.lapTimeMs?.toLong()
        ?: 0L
    val estimatedBytes = estimateReplayBytes(effectiveProfile, estimateMs)
    val originalBytes = sourceFile?.length()?.let {
        estimatedOriginalBytes(it, estimateMs, durationMs)
    } ?: 0L
    val endTrackPercent = currentLap?.let {
        TrackProgress.percentAt(samples, it.startNanos, it.lapTimeMs)
    }
    val check = sync?.let {
        SyncValidator.check(it, durationMs, endTrackPercent = endTrackPercent ?: 0f)
    }

    LaunchedEffect(stills, range?.startMs, range?.endMs) {
        if (stills == null) return@LaunchedEffect
        val window = range ?: return@LaunchedEffect
        delay(STILL_DEBOUNCE_MS)
        startStill = stills.frame(window.startMs, STILL_WIDTH, STILL_HEIGHT)?.asImageBitmap()
        endStill = stills.frame(window.endMs, STILL_WIDTH, STILL_HEIGHT)?.asImageBitmap()
    }

    fun setStart(targetMs: Long) {
        val activeLap = currentLap ?: return
        autoSync = AutoSync.Manual
        lapStartMs = TrimTicks.clampStartMs(
            TrimTicks.snapMs(targetMs, frameTimeline),
            activeLap.lapSpanMs.toLong(),
            durationMs,
        )
    }

    fun stepFrames(frames: Int) {
        val base = chosenStart ?: 0L
        setStart(frameStepMs(base * 1_000, frames, frameDurationUs, frameTimeline))
    }

    fun syncReport(): String = buildString {
        appendLine("LapCraft auto-sync diagnostics")
        appendLine("Lap: ${lapId.value}")
        appendLine("Source: ${sourceFile?.name} (${sourceFile?.length() ?: 0} bytes)")
        appendLine("Duration: $durationMs ms")
        appendLine("Lap time: ${lap?.lapTimeMs} ms, span ${lap?.lapSpanMs} ms")
        when (val state = autoSync) {
            is AutoSync.Hud -> {
                val r = state.result
                val t = r.timings
                appendLine(
                    "Result: start ${r.startMs} ms, ${r.inliers}/${r.total} agreed, " +
                        "rms ${"%.1f".format(r.rmsMs)} ms, keyframes=${r.keyframes}",
                )
                appendLine(
                    "Timings: total ${t.totalMs} ms, keyframes ${t.keyframesMs} ms, " +
                        "calibration ${t.calibrationMs} ms, probes ${t.probesMs} ms wall, " +
                        "decode ${t.probeDecodeMs} ms, analyze ${t.probeAnalyzeMs} ms " +
                        "(prepare ${t.probePrepareMs} ms, read ${t.probeReadMs} ms, " +
                        "bitmap ${t.probeBitmapMs} ms), vote ${t.voteMs} ms, " +
                        "workers ${t.workers}, decoded ${t.probesDecoded}",
                )
                r.reads.forEach {
                    appendLine(
                        "  clip=${it.clipMs} timer=${it.timerMs} " +
                            "score=${"%.1f".format(it.score)} margin=${"%.2f".format(it.margin)}",
                    )
                }
            }
            AutoSync.Failed -> appendLine("Result: failed")
            AutoSync.Manual -> appendLine("Result: set by hand at $lapStartMs ms")
            AutoSync.Reading -> appendLine("Result: still reading")
            AutoSync.Idle -> appendLine("Result: not started")
        }
        appendLine("Recent log:")
        Diagnostics.tail(context, 40).forEach { appendLine(it) }
    }

    fun copyDiagnostics() {
        val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        clipboard.setPrimaryClip(ClipData.newPlainText("LapCraft sync diagnostics", syncReport()))
        Toast.makeText(context, "Diagnostics copied", Toast.LENGTH_SHORT).show()
    }

    Column(modifier = Modifier.fillMaxSize()) {
        ScreenHeader(
            title = "Sync clip",
            subtitle = currentLap?.let { "Lap ${it.index} · ${lapTimeLabel(it.lapTimeMs)}" }
                ?: "Replay",
            onBack = { confirmCancel = true },
        )
        when {
            sourceFile == null -> EmptySource(
                resolving = resolvingSource,
                error = error,
                onFiles = { importLauncher.launch(arrayOf("video/*")) },
                onPlayStation = { openPlayStationApp() },
                onDiscard = { confirmCancel = true },
            )
            autoSync is AutoSync.Reading || autoSync is AutoSync.Idle -> ReadingBody(
                probes = probes,
                progress = autoSyncProgress,
                onOpenProbe = { viewerIndex = it },
            )
            else -> ReadyBody(
                lap = currentLap,
                probes = probes,
                range = range,
                check = check,
                autoSync = autoSync,
                startStill = startStill,
                endStill = endStill,
                durationMs = durationMs,
                frameStepMs = frameStepMs,
                hapticsEnabled = hapticsEnabled,
                saving = saving,
                hadClip = hadClip,
                error = error,
                effectiveLabel = replayPreset.label,
                estimatedBytes = estimatedBytes,
                originalBytes = originalBytes,
                qualityExpanded = qualityExpanded,
                replayPreset = replayPreset,
                replayKeyframes = replayKeyframes,
                replayAudio = replayAudio,
                replayResolution = replayResolution,
                replayCodec = replayCodec,
                onPresetChange = { replayPreset = it },
                onKeyframesChange = { replayKeyframes = it },
                onAudioChange = { replayAudio = it },
                onResolutionChange = { replayResolution = it },
                onCodecChange = { replayCodec = it },
                onToggleQuality = { qualityExpanded = !qualityExpanded },
                onStep = { frames -> stepFrames(frames) },
                onScrubStart = { scrubBaseMs = chosenStart ?: 0L },
                onScrub = { frames ->
                    setStart(scrubBaseMs + frames * frameStepMs)
                },
                onScrubEnd = {},
                onSetStart = { ms -> setStart(ms) },
                onStartByHand = { autoSync = AutoSync.Manual },
                onRetry = { retry++ },
                onReview = { viewerIndex = 0 },
                onCopyDiagnostics = { copyDiagnostics() },
                onDiscard = { confirmCancel = true },
                onSave = {
                    val trimRange = range
                    val source = sourceFile
                    if (trimRange != null && source != null && !saving) {
                        saving = true
                        scope.launch {
                            val outcome = withContext(Dispatchers.IO) {
                                val output = File(store.lapDir(lapId), "replay.mp4")
                                when (val trimResult = trimmer.trim(source, output, trimRange)) {
                                    is TrimOutcome.Failure -> SaveOutcome.TrimFailed(trimResult.reason)
                                    is TrimOutcome.Success -> {
                                        val trimmed = trimResult.result
                                        val profile = effectiveProfile
                                        var compactFailed = false
                                        if (profile.transcode) {
                                            val compact = File(output.absolutePath + ".compact.mp4")
                                            if (transcoder.transcode(output, compact, profile)) {
                                                if (output.delete() && compact.renameTo(output)) {
                                                } else {
                                                    compact.delete()
                                                    compactFailed = true
                                                }
                                            } else {
                                                compactFailed = true
                                            }
                                        }
                                        store.attachClip(lapId, trimmed.startOffsetMs)
                                        SaveOutcome.Success(compactFailed)
                                    }
                                }
                            }
                            saving = false
                            when (outcome) {
                                is SaveOutcome.TrimFailed -> {
                                    Diagnostics.log("trim failed: ${outcome.reason}")
                                    Telemetry.failed(
                                        outcome.reason.name,
                                        mapOf(
                                            "codec" to effectiveProfile.videoMime,
                                            "keyframe_bytes" to (sourceFile?.length() ?: 0L),
                                            "free_bytes" to (store.lapDir(lapId).freeSpace),
                                            "duration_ms" to (range?.let { it.endMs - it.startMs } ?: 0L),
                                        ),
                                    )
                                    error = trimFailureMessage(outcome.reason, hadClip)
                                }
                                is SaveOutcome.Success -> {
                                    Telemetry.capture(
                                        "clip_saved",
                                        mapOf(
                                            "duration_ms" to (range?.let { it.endMs - it.startMs } ?: 0L),
                                            "profile" to replayPreset.name,
                                            "compacted" to effectiveProfile.transcode,
                                        ),
                                    )
                                    if (outcome.compactFailed) {
                                        Toast.makeText(
                                            context,
                                            "Compaction failed. The clip stays uncompressed.",
                                            Toast.LENGTH_SHORT,
                                        ).show()
                                    }
                                    AutoPublish.replaySaved(context, lapId)
                                    onDone()
                                }
                            }
                        }
                    }
                },
            )
        }
    }

    val viewerPage = viewerIndex
    if (viewerPage != null && probes.isNotEmpty() && currentLap != null) {
        ProbeViewer(
            probes = probes,
            startIndex = viewerPage,
            lapTimeMs = currentLap.lapTimeMs,
            spanMs = currentLap.lapSpanMs,
            decode = { ms -> stills?.frame(ms, 1280, 720)?.asImageBitmap() },
            onClose = { viewerIndex = null },
        )
    }

    if (confirmCancel) {
        AlertDialog(
            onDismissRequest = { confirmCancel = false },
            title = { Text("Discard this clip?") },
            text = {
                Text(
                    if (hadClip) {
                        "The copied clip is deleted. The current replay stays attached."
                    } else {
                        "The copied clip is deleted. The telemetry lap stays."
                    },
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    confirmCancel = false
                    scope.launch {
                        withContext(Dispatchers.IO) {
                            store.setSource(lapId, null)
                            sourceFile?.delete()
                        }
                        onCancel()
                    }
                }) {
                    Text("Discard", color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = {
                TextButton(onClick = { confirmCancel = false }) { Text("Keep") }
            },
        )
    }
}

@Composable
private fun EmptySource(
    resolving: Boolean,
    error: String?,
    onFiles: () -> Unit,
    onPlayStation: () -> Unit,
    onDiscard: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (resolving) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                CircularProgressIndicator(
                    modifier = Modifier.size(16.dp),
                    strokeWidth = 2.dp,
                    color = MaterialTheme.colorScheme.primary,
                )
                Spacer(Modifier.width(8.dp))
                Text("Reading the replay", style = MaterialTheme.typography.bodySmall)
            }
            return@Column
        }
        SectionCard(title = "Replay") {
            Text("No replay attached", style = MaterialTheme.typography.titleLarge)
            Text(
                "Telemetry plays without one. Record the single-lap replay on the " +
                    "PS5, upload it to the PS App, then add it here.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            ReplaySourcePill(
                text = "Add replay",
                primary = true,
                onFiles = onFiles,
                onPlayStation = onPlayStation,
                modifier = Modifier.fillMaxWidth().testTag("sync-attach-replay"),
            )
            error?.let { msg ->
                Text(
                    msg,
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
        GhostPill("Discard", onDiscard, Modifier.fillMaxWidth())
    }
}

@Composable
internal fun ReadingBody(probes: List<HudProbe>, progress: Int, onOpenProbe: (Int) -> Unit = {}) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            CircularProgressIndicator(
                modifier = Modifier.size(16.dp),
                strokeWidth = 2.dp,
                color = MaterialTheme.colorScheme.primary,
            )
            Spacer(Modifier.width(8.dp))
            Text(
                "Reading the lap timer… ${probes.size} of ${HudTimerReader.PROBES}",
                style = MaterialTheme.typography.titleMedium,
            )
            Spacer(Modifier.weight(1f))
            NumericText("$progress%", style = MaterialTheme.typography.labelMedium)
        }
        Text(
            "Reading the HUD timer on each frame to find where the lap starts and ends.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        ProbeGrid(probes, onOpen = onOpenProbe)
    }
}

@Composable
internal fun ProbeGrid(
    probes: List<HudProbe>,
    columns: Int = 3,
    onOpen: (Int) -> Unit = {},
) {
    Column(
        modifier = Modifier.fillMaxWidth().testTag("probe-grid"),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        probes.chunked(columns).forEachIndexed { rowIndex, row ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                row.forEachIndexed { columnIndex, probe ->
                    val index = rowIndex * columns + columnIndex
                    ProbeCell(probe, index, onOpen, Modifier.weight(1f))
                }
                repeat(columns - row.size) {
                    Spacer(Modifier.weight(1f))
                }
            }
        }
    }
}

@Composable
private fun ProbeCell(
    probe: HudProbe,
    index: Int,
    onOpen: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val read = probe.timerMs?.let(::lapTimeLabel) ?: "-"
    Column(
        modifier = modifier
            .testTag("probe-$index")
            .clickable { onOpen(index) },
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(16f / 9f)
                .clip(RoundedCornerShape(10.dp))
                .background(MaterialTheme.colorScheme.surfaceVariant),
        ) {
            val thumb = probe.thumb
            if (thumb != null) {
                Image(
                    bitmap = thumb.asImageBitmap(),
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
            }
        }
        NumericText(
            read,
            style = MaterialTheme.typography.labelMedium,
            modifier = Modifier.padding(top = 3.dp),
        )
        Text(
            formatMillis(probe.clipMs),
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun ReadyBody(
    lap: LapView?,
    probes: List<HudProbe>,
    range: TrimRange?,
    check: SyncCheck?,
    autoSync: AutoSync,
    startStill: ImageBitmap?,
    endStill: ImageBitmap?,
    durationMs: Long,
    frameStepMs: Long,
    hapticsEnabled: Boolean,
    saving: Boolean,
    hadClip: Boolean,
    error: String?,
    effectiveLabel: String,
    estimatedBytes: Long,
    originalBytes: Long,
    qualityExpanded: Boolean,
    replayPreset: ReplayPreset,
    replayKeyframes: ReplayKeyframes,
    replayAudio: ReplayAudio,
    replayResolution: ReplayResolution,
    replayCodec: ReplayCodec,
    onPresetChange: (ReplayPreset) -> Unit,
    onKeyframesChange: (ReplayKeyframes) -> Unit,
    onAudioChange: (ReplayAudio) -> Unit,
    onResolutionChange: (ReplayResolution) -> Unit,
    onCodecChange: (ReplayCodec) -> Unit,
    onToggleQuality: () -> Unit,
    onStep: (Int) -> Unit,
    onScrubStart: () -> Unit,
    onScrub: (Int) -> Unit,
    onScrubEnd: () -> Unit,
    onSetStart: (Long) -> Unit,
    onStartByHand: () -> Unit,
    onRetry: () -> Unit,
    onReview: () -> Unit,
    onCopyDiagnostics: () -> Unit,
    onDiscard: () -> Unit,
    onSave: () -> Unit,
) {
    val startMs = range?.startMs
    val endMs = range?.endMs
    val saveEnabled = range != null && check == SyncCheck.Ok && !saving

    Column(modifier = Modifier.fillMaxSize()) {
        Column(
            modifier = Modifier
                .weight(1f)
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            FramePane(label = "START", ms = startMs, still = startStill)
            FramePane(label = "END", ms = endMs, still = endStill)
            when (val state = autoSync) {
                is AutoSync.Hud -> {
                    val read = probes.count { it.timerMs != null }
                    val scanned = probes.size.coerceAtLeast(1)
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            "$read of $scanned frames scanned successfully",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.primary,
                        )
                        Spacer(Modifier.weight(1f))
                        TextButton(onClick = onReview) { Text("Review frames") }
                    }
                }
                AutoSync.Manual -> Text(
                    "Lap start set by you.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                AutoSync.Failed -> WarningBanner(
                    "Auto-sync could not read the lap timer. Set the first frame by hand.",
                )
                AutoSync.Reading, AutoSync.Idle -> Unit
            }
            if (lap != null) {
                TrimStrip(
                    durationMs = durationMs,
                    startMs = startMs,
                    endMs = endMs,
                    frames = null,
                    enabled = durationMs > 0 && range != null,
                    hapticsEnabled = hapticsEnabled,
                    onStartChange = onSetStart,
                    modifier = Modifier.fillMaxWidth(),
                )
                if (autoSync is AutoSync.Manual || autoSync is AutoSync.Failed) {
                    RulerRow(
                        startMs = startMs ?: 0L,
                        durationMs = durationMs,
                        frameStepMs = frameStepMs,
                        enabled = durationMs > 0,
                        hapticsEnabled = hapticsEnabled,
                        onStep = onStep,
                        onScrubStart = onScrubStart,
                        onScrub = onScrub,
                        onScrubEnd = onScrubEnd,
                    )
                }
                check?.let { result ->
                    if (result != SyncCheck.Ok) {
                        Text(
                            checkMessage(result),
                            color = MaterialTheme.colorScheme.error,
                            style = MaterialTheme.typography.bodySmall,
                        )
                    }
                }
            }
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                HorizontalDivider(color = Hairline)
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            "$effectiveLabel · ≈ ${formatBytes(estimatedBytes)}",
                            style = MaterialTheme.typography.titleMedium,
                        )
                        val sizeNote = when {
                            originalBytes <= 0L || estimatedBytes >= originalBytes ->
                                "Estimated stored size"
                            else -> {
                                val percent = 100 - estimatedBytes * 100 / originalBytes
                                "about $percent% smaller"
                            }
                        }
                        Text(
                            sizeNote,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    GhostPill(
                        text = if (qualityExpanded) "Hide" else "Change",
                        onClick = onToggleQuality,
                    )
                }
                if (qualityExpanded) {
                    ReplayCompressionControls(
                        preset = replayPreset,
                        keyframes = replayKeyframes,
                        audio = replayAudio,
                        resolution = replayResolution,
                        codec = replayCodec,
                        highlightChanges = false,
                        onPresetChange = onPresetChange,
                        onResolutionChange = onResolutionChange,
                        onCodecChange = onCodecChange,
                        onKeyframesChange = onKeyframesChange,
                        onAudioChange = onAudioChange,
                    )
                }
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                if (autoSync !is AutoSync.Manual) {
                    GhostPill("Set start frame manually", onStartByHand, Modifier.weight(1f))
                }
                GhostPill("Retry auto-sync", onRetry, Modifier.weight(1f))
            }
            error?.let { msg ->
                Text(
                    msg,
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                )
                GhostPill("Copy diagnostics", onCopyDiagnostics)
            }
        }
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            HorizontalDivider(color = Hairline)
            if (hadClip) {
                Text(
                    "Saving replaces the current replay. Discard keeps it.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                GhostPill("Discard", onDiscard, Modifier.weight(1f))
                PrimaryPill(
                    text = when {
                        !saving -> "Save clip"
                        else -> "Saving…"
                    },
                    onClick = onSave,
                    modifier = Modifier.weight(1f),
                    enabled = saveEnabled,
                )
            }
        }
    }
}

@Composable
private fun FramePane(
    label: String,
    ms: Long?,
    still: ImageBitmap?,
    modifier: Modifier = Modifier,
) {
    Column(modifier) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(16f / 9f)
                .clip(RoundedCornerShape(14.dp))
                .background(MaterialTheme.colorScheme.surfaceVariant)
                .semantics { contentDescription = "$label frame" },
            contentAlignment = Alignment.Center,
        ) {
            if (still != null) {
                Image(
                    bitmap = still,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
            } else {
                Text(
                    if (ms == null) "No start" else "…",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        Row(modifier = Modifier.fillMaxWidth().padding(top = 4.dp)) {
            Text(
                label,
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Spacer(Modifier.weight(1f))
            NumericText(
                ms?.let(::formatMillis) ?: "-",
                style = MaterialTheme.typography.labelMedium,
            )
        }
    }
}

@Composable
internal fun ProbeViewer(
    probes: List<HudProbe>,
    startIndex: Int,
    lapTimeMs: Int,
    spanMs: Int,
    decode: suspend (Long) -> ImageBitmap?,
    onClose: () -> Unit,
) {
    val pager = rememberPagerState(
        initialPage = startIndex.coerceIn(0, probes.lastIndex.coerceAtLeast(0)),
    ) { probes.size }
    Dialog(
        onDismissRequest = onClose,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Surface(modifier = Modifier.fillMaxSize()) {
            Column(modifier = Modifier.fillMaxSize()) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    NumericText(
                        "${pager.currentPage + 1} of ${probes.size}",
                        style = MaterialTheme.typography.labelLarge,
                    )
                    Spacer(Modifier.weight(1f))
                    TextButton(onClick = onClose) { Text("Close") }
                }
                val scope = rememberCoroutineScope()
                Box(modifier = Modifier.weight(1f)) {
                    HorizontalPager(state = pager, modifier = Modifier.fillMaxSize()) { page ->
                        ProbePage(probes[page], lapTimeMs, spanMs, decode)
                    }
                    PagerArrow(
                        left = true,
                        enabled = pager.currentPage > 0,
                        modifier = Modifier
                            .align(Alignment.CenterStart)
                            .padding(start = 8.dp),
                        onClick = {
                            scope.launch { pager.animateScrollToPage(pager.currentPage - 1) }
                        },
                    )
                    PagerArrow(
                        left = false,
                        enabled = pager.currentPage < probes.lastIndex,
                        modifier = Modifier
                            .align(Alignment.CenterEnd)
                            .padding(end = 8.dp),
                        onClick = {
                            scope.launch { pager.animateScrollToPage(pager.currentPage + 1) }
                        },
                    )
                }
            }
        }
    }
}

@Composable
private fun PagerArrow(
    left: Boolean,
    enabled: Boolean,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    IconButton(
        onClick = onClick,
        enabled = enabled,
        modifier = modifier
            .size(40.dp)
            .clip(CircleShape)
            .background(MaterialTheme.colorScheme.surface.copy(alpha = 0.7f))
            .alpha(if (enabled) 1f else 0.35f),
    ) {
        Icon(
            imageVector = if (left) Icons.Filled.KeyboardArrowLeft else Icons.Filled.KeyboardArrowRight,
            contentDescription = if (left) "Previous frame" else "Next frame",
            tint = MaterialTheme.colorScheme.onSurface,
        )
    }
}

@Composable
internal fun ProbePage(
    probe: HudProbe,
    lapTimeMs: Int,
    spanMs: Int,
    decode: suspend (Long) -> ImageBitmap?,
) {
    var still by remember(probe.clipMs) { mutableStateOf<ImageBitmap?>(null) }
    LaunchedEffect(probe.clipMs) { still = decode(probe.clipMs) }
    val hud = probe.timerMs
    val start = hud?.let {
        HudSync.impliedStartMs(HudRead(probe.clipMs, it), lapTimeMs, spanMs)
    }
    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(16f / 9f)
                .clip(RoundedCornerShape(14.dp))
                .background(MaterialTheme.colorScheme.surfaceVariant),
            contentAlignment = Alignment.Center,
        ) {
            val frame = still ?: probe.thumb?.asImageBitmap()
            if (frame != null) {
                Image(
                    bitmap = frame,
                    contentDescription = "Clip frame at ${formatMillis(probe.clipMs)}",
                    contentScale = ContentScale.Fit,
                    modifier = Modifier.fillMaxSize(),
                )
            }
        }
        Column(
            modifier = Modifier.fillMaxWidth(),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            probe.timerCrop?.let { crop ->
                Image(
                    bitmap = crop.asImageBitmap(),
                    contentDescription = "HUD timer",
                    contentScale = ContentScale.Fit,
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(max = 96.dp)
                        .clip(RoundedCornerShape(8.dp)),
                )
            }
            NumericText(
                "HUD ${hud?.let(::lapTimeLabel) ?: "-"}",
                style = MaterialTheme.typography.titleMedium,
            )
            if (hud == null) {
                Text(
                    "No timer read on this frame.",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        Column(
            modifier = Modifier.fillMaxWidth(),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Text(
                buildString {
                    append("Clip ${formatMillis(probe.clipMs)}")
                    if (start != null) append(" · Start ${formatMillis(start)}")
                },
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
            )
            if (hud != null) {
                Text(
                    "score %.2f · margin %.2f".format(probe.score, probe.margin),
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                )
                Text(
                    "Higher score is a closer digit match. Higher margin is a bigger gap to the next closest time.",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                )
            }
        }
    }
}

private fun checkMessage(result: SyncCheck): String = when (result) {
    is SyncCheck.StartAfterLine ->
        "The start is %.1f s before the clip.".format(result.missingMs / 1_000.0)
    is SyncCheck.EndBeforeLine ->
        "The clip is %.1f s short of a full lap. Record past the finish line."
            .format(result.missingMs / 1_000.0)
    is SyncCheck.ClipTooShort ->
        "The clip is %.1f s short of a full lap. Record past the finish line."
            .format(result.missingMs / 1_000.0)
    is SyncCheck.EndNotAtLine ->
        "The clip's end lands %.1f%% around the lap, not on the line.".format(result.trackPercent)
    SyncCheck.Ok -> ""
}

internal sealed interface AutoSync {
    data object Idle : AutoSync
    data object Reading : AutoSync
    data class Hud(val result: HudSyncResult) : AutoSync
    data object Failed : AutoSync
    data object Manual : AutoSync
}

private sealed interface SaveOutcome {
    data class TrimFailed(val reason: TrimFailureReason) : SaveOutcome
    data class Success(val compactFailed: Boolean) : SaveOutcome
}
