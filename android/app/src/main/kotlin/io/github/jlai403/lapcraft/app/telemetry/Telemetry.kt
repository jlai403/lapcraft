package io.github.jlai403.lapcraft.app.telemetry

import android.content.Context
import android.content.pm.PackageManager
import com.posthog.PersonProfiles
import com.posthog.PostHog
import com.posthog.android.PostHogAndroid
import com.posthog.android.PostHogAndroidConfig
import io.github.jlai403.lapcraft.BuildConfig
import io.github.jlai403.lapcraft.app.settings.SettingsStore

object Telemetry {
    private const val PROP_INTERNAL = "is_internal"

    @Volatile
    private var enabled: Boolean = false

    fun initIfEnabled(context: Context) {
        if (SettingsStore(context).analyticsEnabled) {
            enable(context)
        }
    }

    fun setEnabled(context: Context, value: Boolean) {
        SettingsStore(context).analyticsEnabled = value
        if (value) enable(context) else disable()
    }

    private fun enable(context: Context) {
        if (enabled) return
        if (BuildConfig.POSTHOG_KEY.isBlank()) return
        val installer = runCatching {
            context.packageManager.getInstallerPackageName(context.packageName)
        }.getOrNull()
        val isPlayInstall = installer == "com.android.vending"
        val config = PostHogAndroidConfig(
            apiKey = BuildConfig.POSTHOG_KEY,
            host = BuildConfig.POSTHOG_HOST,
        ).apply {
            captureApplicationLifecycleEvents = true
            personProfiles = PersonProfiles.IDENTIFIED_ONLY
            disableGeoIp = true
            // Capture uncaught exceptions only for non-Play installs; Play installs already get crash stacks through Play Console, so capturing here would double count.
            errorTrackingConfig.autoCapture = !isPlayInstall
            sessionReplay = false
            surveys = false
        }
        PostHogAndroid.setup(context.applicationContext, config)
        enabled = true
        applyInternal(context)
    }

    private fun applyInternal(context: Context) {
        val internal = SettingsStore(context).analyticsInternal
        PostHog.setPersonProperties(mapOf(PROP_INTERNAL to internal))
    }

    fun setInternal(context: Context, value: Boolean) {
        SettingsStore(context).analyticsInternal = value
        if (enabled) PostHog.setPersonProperties(mapOf(PROP_INTERNAL to value))
    }

    private fun disable() {
        if (!enabled) return
        PostHog.optOut()
        enabled = false
    }

    fun isEnabled(): Boolean = enabled

    fun capture(event: String, properties: Map<String, Any> = emptyMap()) {
        if (!enabled) return
        PostHog.capture(event, properties = properties)
    }

    fun screen(screen: String, section: String? = null) {
        if (!enabled) return
        val props = linkedMapOf<String, Any>("screen" to screen)
        section?.let { props["section"] = it }
        PostHog.capture("screen_viewed", properties = props)
    }

    fun failed(reason: String, properties: Map<String, Any> = emptyMap()) {
        if (!enabled) return
        PostHog.capture("trim_failed", properties = properties + ("reason" to reason))
    }
}