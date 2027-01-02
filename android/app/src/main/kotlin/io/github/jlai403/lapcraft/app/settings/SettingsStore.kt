package io.github.jlai403.lapcraft.app.settings

import android.content.Context
import android.content.SharedPreferences
import io.github.jlai403.lapcraft.BuildConfig
import io.github.jlai403.lapcraft.core.network.Ipv4
import io.github.jlai403.lapcraft.core.tire.TyreCompound

enum class LibraryGrouping { Event, Track }

class SettingsStore(context: Context) {
    private val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    var ps5Ip: String
        get() = prefs.getString(KEY_IP, "").orEmpty()
        private set(value) = prefs.edit().putString(KEY_IP, value).apply()

    fun savePs5Ip(raw: String): Boolean {
        val normalized = Ipv4.normalize(raw) ?: return false
        ps5Ip = normalized
        return true
    }

    fun clearPs5Ip() {
        ps5Ip = ""
    }

    var imperialUnits: Boolean
        get() = prefs.getBoolean(KEY_IMPERIAL, false)
        set(value) = prefs.edit().putBoolean(KEY_IMPERIAL, value).apply()

    var hapticsEnabled: Boolean
        get() = prefs.getBoolean(KEY_HAPTICS, true)
        set(value) = prefs.edit().putBoolean(KEY_HAPTICS, value).apply()

    var defaultPlaybackSpeed: Float
        get() = prefs.getFloat(KEY_PLAYBACK_SPEED, 1f)
        set(value) = prefs.edit().putFloat(KEY_PLAYBACK_SPEED, value).apply()

    var telemetryHud: Boolean
        get() = prefs.getBoolean(KEY_TELEMETRY_HUD, true)
        set(value) = prefs.edit().putBoolean(KEY_TELEMETRY_HUD, value).apply()

    var chartWindowSeconds: Int
        get() = prefs.getInt(KEY_CHART_WINDOW, 5).coerceIn(2, 10)
        set(value) = prefs.edit().putInt(KEY_CHART_WINDOW, value.coerceIn(2, 10)).apply()

    var replayPreset: ReplayPreset
        get() = enumPref(KEY_REPLAY_PRESET, ReplayPreset.Balanced)
        set(value) = prefs.edit().putString(KEY_REPLAY_PRESET, value.name).apply()

    var replayKeyframes: ReplayKeyframes
        get() = enumPref(KEY_REPLAY_KEYFRAMES, ReplayKeyframes.Frame)
        set(value) = prefs.edit().putString(KEY_REPLAY_KEYFRAMES, value.name).apply()

    var replayAudio: ReplayAudio
        get() = enumPref(KEY_REPLAY_AUDIO, ReplayAudio.Stereo)
        set(value) = prefs.edit().putString(KEY_REPLAY_AUDIO, value.name).apply()

    var replayResolution: ReplayResolution
        get() = enumPref(KEY_REPLAY_RESOLUTION, ReplayResolution.FullHd)
        set(value) = prefs.edit().putString(KEY_REPLAY_RESOLUTION, value.name).apply()

    var replayCodec: ReplayCodec
        get() = enumPref(KEY_REPLAY_CODEC, ReplayCodec.Hevc)
        set(value) = prefs.edit().putString(KEY_REPLAY_CODEC, value.name).apply()

    fun replayProfile(): ReplayProfile = replayProfile(
        preset = replayPreset,
        keyframes = replayKeyframes,
        audio = replayAudio,
        resolution = replayResolution,
        codec = replayCodec,
    )

    private inline fun <reified T : Enum<T>> enumPref(key: String, default: T): T =
        runCatching { enumValueOf<T>(prefs.getString(key, null).orEmpty()) }.getOrDefault(default)

    var previewEmptyLibrary: Boolean
        get() = prefs.getBoolean(KEY_PREVIEW_EMPTY, false)
        set(value) = prefs.edit().putBoolean(KEY_PREVIEW_EMPTY, value).apply()

    var developerTools: Boolean
        get() = prefs.getBoolean(KEY_DEVELOPER_TOOLS, false)
        set(value) = prefs.edit().putBoolean(KEY_DEVELOPER_TOOLS, value).apply()

    var trackIdentificationVersion: Int
        get() = prefs.getInt(KEY_TRACK_ID_VERSION, 0)
        set(value) = prefs.edit().putInt(KEY_TRACK_ID_VERSION, value).apply()

    var seedVersion: Int
        get() = prefs.getInt(KEY_SEED_VERSION, 0)
        set(value) = prefs.edit().putInt(KEY_SEED_VERSION, value).apply()

    var eventTags: Boolean
        get() = prefs.getBoolean(KEY_EVENT_TAGS, false)
        set(value) = prefs.edit().putBoolean(KEY_EVENT_TAGS, value).apply()

    var libraryGrouping: LibraryGrouping
        get() = enumPref(KEY_LIBRARY_GROUPING, LibraryGrouping.Event)
        set(value) = prefs.edit().putString(KEY_LIBRARY_GROUPING, value.name).apply()

    var openEditAfterCapture: Boolean
        get() = prefs.getBoolean(KEY_OPEN_EDIT_AFTER_CAPTURE, true)
        set(value) = prefs.edit().putBoolean(KEY_OPEN_EDIT_AFTER_CAPTURE, value).apply()

    var analyticsEnabled: Boolean
        get() = prefs.getBoolean(KEY_ANALYTICS_ENABLED, false)
        set(value) = prefs.edit().putBoolean(KEY_ANALYTICS_ENABLED, value).apply()

    var analyticsPromptShown: Boolean
        get() = prefs.getBoolean(KEY_ANALYTICS_PROMPT_SHOWN, false)
        set(value) = prefs.edit().putBoolean(KEY_ANALYTICS_PROMPT_SHOWN, value).apply()

    var analyticsInternal: Boolean
        get() = if (prefs.contains(KEY_ANALYTICS_INTERNAL)) {
            prefs.getBoolean(KEY_ANALYTICS_INTERNAL, false)
        } else {
            BuildConfig.DEBUG
        }
        set(value) = prefs.edit().putBoolean(KEY_ANALYTICS_INTERNAL, value).apply()

    var currentTyre: TyreCompound?
        get() = runCatching { enumValueOf<TyreCompound>(prefs.getString(KEY_CURRENT_TYRE, null).orEmpty()) }.getOrNull()
        set(value) = prefs.edit().putString(KEY_CURRENT_TYRE, value?.name).apply()

    var currentTcs: Int?
        get() = nullableInt(KEY_CURRENT_TCS)
        set(value) = putNullableInt(KEY_CURRENT_TCS, value)

    var currentBrakeBalance: Int?
        get() = nullableInt(KEY_CURRENT_BRAKE_BALANCE)
        set(value) = putNullableInt(KEY_CURRENT_BRAKE_BALANCE, value)

    var accountEmail: String
        get() = prefs.getString(KEY_ACCOUNT_EMAIL, "").orEmpty()
        set(value) = prefs.edit().putString(KEY_ACCOUNT_EMAIL, value).apply()

    var syncSettings: Boolean
        get() = prefs.getBoolean(KEY_SYNC_SETTINGS, true)
        set(value) = prefs.edit().putBoolean(KEY_SYNC_SETTINGS, value).apply()

    var desktopReceiveUrl: String
        get() = prefs.getString(KEY_DESKTOP_RECEIVE_URL, "").orEmpty()
        set(value) = prefs.edit().putString(KEY_DESKTOP_RECEIVE_URL, value).apply()

    var autoPublish: Boolean
        get() = prefs.getBoolean(KEY_AUTO_PUBLISH, false)
        set(value) = prefs.edit().putBoolean(KEY_AUTO_PUBLISH, value).apply()

    var autoPublishPromptShown: Boolean
        get() = prefs.getBoolean(KEY_AUTO_PUBLISH_PROMPT_SHOWN, false)
        set(value) = prefs.edit().putBoolean(KEY_AUTO_PUBLISH_PROMPT_SHOWN, value).apply()

    var autoPublishPromptPending: Boolean
        get() = prefs.getBoolean(KEY_AUTO_PUBLISH_PROMPT_PENDING, false)
        set(value) = prefs.edit().putBoolean(KEY_AUTO_PUBLISH_PROMPT_PENDING, value).apply()

    fun registerListener(listener: SharedPreferences.OnSharedPreferenceChangeListener) {
        prefs.registerOnSharedPreferenceChangeListener(listener)
    }

    fun unregisterListener(listener: SharedPreferences.OnSharedPreferenceChangeListener) {
        prefs.unregisterOnSharedPreferenceChangeListener(listener)
    }

    private fun nullableInt(key: String): Int? =
        if (prefs.contains(key)) prefs.getInt(key, 0) else null

    private fun putNullableInt(key: String, value: Int?) {
        val editor = prefs.edit()
        if (value == null) editor.remove(key) else editor.putInt(key, value)
        editor.apply()
    }

    private companion object {
        // The pre-existing preferences file; changing it would drop the saved PS5 address.
        const val PREFS = "settings"
        const val KEY_IP = "ps5_ip"
        const val KEY_IMPERIAL = "imperial_units"
        const val KEY_HAPTICS = "frame_ruler_haptics"
        const val KEY_PLAYBACK_SPEED = "default_playback_speed"
        const val KEY_TELEMETRY_HUD = "telemetry_hud"
    const val KEY_CHART_WINDOW = "chart_window_seconds"
        const val KEY_REPLAY_PRESET = "replay_preset"
        const val KEY_REPLAY_KEYFRAMES = "replay_keyframes"
        const val KEY_REPLAY_AUDIO = "replay_audio"
        const val KEY_REPLAY_RESOLUTION = "replay_resolution"
        const val KEY_REPLAY_CODEC = "replay_codec"
        const val KEY_PREVIEW_EMPTY = "preview_empty_library"
        const val KEY_DEVELOPER_TOOLS = "developer_tools"
        const val KEY_TRACK_ID_VERSION = "track_id_version"
        const val KEY_SEED_VERSION = "seed_version"
        const val KEY_EVENT_TAGS = "event_tags"
        const val KEY_LIBRARY_GROUPING = "library_grouping"
    const val KEY_OPEN_EDIT_AFTER_CAPTURE = "open_edit_after_capture"
    const val KEY_ANALYTICS_ENABLED = "analytics_enabled"
    const val KEY_ANALYTICS_PROMPT_SHOWN = "analytics_prompt_shown"
    const val KEY_ANALYTICS_INTERNAL = "analytics_internal"
        const val KEY_CURRENT_TYRE = "current_tyre"
        const val KEY_CURRENT_TCS = "current_tcs"
        const val KEY_CURRENT_BRAKE_BALANCE = "current_brake_balance"
        const val KEY_ACCOUNT_EMAIL = "account_email"
        const val KEY_SYNC_SETTINGS = "sync_settings"
        const val KEY_DESKTOP_RECEIVE_URL = "desktop_receive_url"
        const val KEY_AUTO_PUBLISH = "auto_publish"
        const val KEY_AUTO_PUBLISH_PROMPT_SHOWN = "auto_publish_prompt_shown"
        const val KEY_AUTO_PUBLISH_PROMPT_PENDING = "auto_publish_prompt_pending"
    }
}
