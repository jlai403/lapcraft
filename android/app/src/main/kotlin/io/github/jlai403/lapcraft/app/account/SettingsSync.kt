package io.github.jlai403.lapcraft.app.account

import android.content.Context
import android.content.SharedPreferences
import io.github.jlai403.lapcraft.app.settings.LibraryGrouping
import io.github.jlai403.lapcraft.app.settings.ReplayAudio
import io.github.jlai403.lapcraft.app.settings.ReplayCodec
import io.github.jlai403.lapcraft.app.settings.ReplayKeyframes
import io.github.jlai403.lapcraft.app.settings.ReplayPreset
import io.github.jlai403.lapcraft.app.settings.ReplayResolution
import io.github.jlai403.lapcraft.app.settings.SettingsStore
import io.github.jlai403.lapcraft.app.ui.PLAYBACK_SPEEDS
import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.decodeFromString
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

/**
 * Preferences that follow the account. Device addresses, consent, developer flags,
 * and API keys are deliberately absent: they are tied to this install or are secret.
 *
 * The first sync adopts the server's values and pushes only local values that differ
 * from the defaults. Later syncs merge three ways: a key changed since the last sync
 * is pushed, every other key adopts the server value.
 */
class SettingsSync(
    context: Context,
    private val settings: SettingsStore,
    private val signedIn: () -> Boolean,
    private val api: () -> CommunityApi,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.IO),
    private val debounceMs: Long = 800,
) {
    private val prefs = context.getSharedPreferences(SYNC_PREFS, Context.MODE_PRIVATE)
    private val json = Json { ignoreUnknownKeys = true }
    private val mutex = Mutex()
    private var started = false
    private var pushJob: Job? = null

    @Volatile
    private var applying = false

    @Volatile
    private var lastSynced: Map<String, String> = readLastSynced()

    private val listener = SharedPreferences.OnSharedPreferenceChangeListener { _, _ -> changed() }

    fun start() {
        if (started) return
        started = true
        settings.registerListener(listener)
    }

    fun close() {
        if (started) {
            settings.unregisterListener(listener)
            started = false
        }
        pushJob?.cancel()
    }

    /** Pulls the account copy and merges it with this device. Online only. */
    suspend fun merge() = mutex.withLock { mergeLocked() }

    /** Pushes only the keys that changed since the last successful sync. */
    internal suspend fun syncNow() = mutex.withLock {
        if (!enabled()) return@withLock
        if (!hasLastSynced()) {
            mergeLocked()
            return@withLock
        }
        push(snapshot().filter { (key, value) -> lastSynced[key] != value })
    }

    private suspend fun mergeLocked() {
        if (!enabled()) return
        val remote = when (val result = api().settings()) {
            is CommunityOutcome.Ok -> result.value
            else -> return
        }

        val local = snapshot()
        val first = !hasLastSynced()
        val dirty: Map<String, String>
        val adopted: Map<String, String>

        if (first) {
            // A new device takes the account's values. A local-only key is pushed only
            // when it differs from the default, so untouched settings stay off the wire.
            adopted = remote
            dirty = local.filter { (key, value) -> key !in remote && value != DEFAULTS[key] }
        } else {
            val last = lastSynced
            dirty = local.filter { (key, value) -> last[key] != value && remote[key] != value }
            adopted = remote.filterKeys { it !in dirty.keys }
        }

        apply(adopted)
        // Keep the dirty keys out of lastSynced so a failed push is retried, but
        // record every other local value so defaults never look like later edits.
        writeLastSynced(snapshot().filterKeys { it !in dirty.keys })
        push(dirty)
    }

    private suspend fun push(changed: Map<String, String>) {
        if (changed.isEmpty()) return
        when (api().putSettings(changed)) {
            is CommunityOutcome.Ok -> writeLastSynced(lastSynced + changed)
            else -> Unit // Keep lastSynced short so the next merge or change retries.
        }
    }

    private fun changed() {
        if (applying || !enabled()) return
        pushJob?.cancel()
        pushJob = scope.launch {
            delay(debounceMs)
            syncNow()
        }
    }

    private fun enabled(): Boolean = settings.syncSettings && signedIn()

    private fun snapshot(): Map<String, String> = mapOf(
        IMPERIAL_UNITS to settings.imperialUnits.toString(),
        FRAME_RULER_HAPTICS to settings.hapticsEnabled.toString(),
        TELEMETRY_HUD to settings.telemetryHud.toString(),
        DEFAULT_PLAYBACK_SPEED to settings.defaultPlaybackSpeed.toString(),
        CHART_WINDOW_SECONDS to settings.chartWindowSeconds.toString(),
        REPLAY_PRESET to settings.replayPreset.name,
        REPLAY_KEYFRAMES to settings.replayKeyframes.name,
        REPLAY_AUDIO to settings.replayAudio.name,
        REPLAY_RESOLUTION to settings.replayResolution.name,
        REPLAY_CODEC to settings.replayCodec.name,
        OPEN_EDIT_AFTER_CAPTURE to settings.openEditAfterCapture.toString(),
        EVENT_TAGS to settings.eventTags.toString(),
        LIBRARY_GROUPING to settings.libraryGrouping.name,
    )

    private fun apply(values: Map<String, String>) {
        if (values.isEmpty()) return
        applying = true
        try {
            values[IMPERIAL_UNITS]?.toBooleanStrictOrNull()?.let { settings.imperialUnits = it }
            values[FRAME_RULER_HAPTICS]?.toBooleanStrictOrNull()?.let { settings.hapticsEnabled = it }
            values[TELEMETRY_HUD]?.toBooleanStrictOrNull()?.let { settings.telemetryHud = it }
            values[DEFAULT_PLAYBACK_SPEED]?.toFloatOrNull()
                ?.takeIf { it in PLAYBACK_SPEEDS }
                ?.let { settings.defaultPlaybackSpeed = it }
            values[CHART_WINDOW_SECONDS]?.toIntOrNull()
                ?.takeIf { it in CHART_WINDOWS }
                ?.let { settings.chartWindowSeconds = it }
            values[REPLAY_PRESET]?.let { name ->
                ReplayPreset.entries.firstOrNull { it.name == name }?.let { settings.replayPreset = it }
            }
            values[REPLAY_KEYFRAMES]?.let { name ->
                ReplayKeyframes.entries.firstOrNull { it.name == name }?.let { settings.replayKeyframes = it }
            }
            values[REPLAY_AUDIO]?.let { name ->
                ReplayAudio.entries.firstOrNull { it.name == name }?.let { settings.replayAudio = it }
            }
            values[REPLAY_RESOLUTION]?.let { name ->
                ReplayResolution.entries.firstOrNull { it.name == name }?.let { settings.replayResolution = it }
            }
            values[REPLAY_CODEC]?.let { name ->
                ReplayCodec.entries.firstOrNull { it.name == name }?.let { settings.replayCodec = it }
            }
            values[OPEN_EDIT_AFTER_CAPTURE]?.toBooleanStrictOrNull()
                ?.let { settings.openEditAfterCapture = it }
            values[EVENT_TAGS]?.toBooleanStrictOrNull()?.let { settings.eventTags = it }
            values[LIBRARY_GROUPING]?.let { name ->
                LibraryGrouping.entries.firstOrNull { it.name == name }?.let { settings.libraryGrouping = it }
            }
        } finally {
            applying = false
        }
    }

    private fun hasLastSynced(): Boolean = prefs.contains(KEY_LAST_SYNCED)

    private fun readLastSynced(): Map<String, String> {
        val raw = prefs.getString(KEY_LAST_SYNCED, null) ?: return emptyMap()
        return runCatching { json.decodeFromString<Map<String, String>>(raw) }.getOrDefault(emptyMap())
    }

    private fun writeLastSynced(values: Map<String, String>) {
        lastSynced = values
        prefs.edit().putString(KEY_LAST_SYNCED, json.encodeToString(values)).apply()
    }

    private companion object {
        const val SYNC_PREFS = "settings_sync"
        const val KEY_LAST_SYNCED = "last_synced"

        const val IMPERIAL_UNITS = "imperial_units"
        const val FRAME_RULER_HAPTICS = "frame_ruler_haptics"
        const val TELEMETRY_HUD = "telemetry_hud"
        const val DEFAULT_PLAYBACK_SPEED = "default_playback_speed"
        const val CHART_WINDOW_SECONDS = "chart_window_seconds"
        const val REPLAY_PRESET = "replay_preset"
        const val REPLAY_KEYFRAMES = "replay_keyframes"
        const val REPLAY_AUDIO = "replay_audio"
        const val REPLAY_RESOLUTION = "replay_resolution"
        const val REPLAY_CODEC = "replay_codec"
        const val OPEN_EDIT_AFTER_CAPTURE = "open_edit_after_capture"
        const val EVENT_TAGS = "event_tags"
        const val LIBRARY_GROUPING = "library_grouping"

        val CHART_WINDOWS = setOf(2, 3, 5, 10)

        /** Mirrors the defaults in [SettingsStore]; used to keep untouched keys off the wire. */
        val DEFAULTS = mapOf(
            IMPERIAL_UNITS to "false",
            FRAME_RULER_HAPTICS to "true",
            TELEMETRY_HUD to "true",
            DEFAULT_PLAYBACK_SPEED to "1.0",
            CHART_WINDOW_SECONDS to "5",
            REPLAY_PRESET to "Balanced",
            REPLAY_KEYFRAMES to "Frame",
            REPLAY_AUDIO to "Stereo",
            REPLAY_RESOLUTION to "FullHd",
            REPLAY_CODEC to "Hevc",
            OPEN_EDIT_AFTER_CAPTURE to "true",
            EVENT_TAGS to "false",
            LIBRARY_GROUPING to "Event",
        )
    }
}
