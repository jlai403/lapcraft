package io.github.jlai403.lapcraft.app.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.database.ContentObserver
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.provider.Settings
import androidx.core.app.NotificationCompat
import io.github.jlai403.lapcraft.BuildConfig
import io.github.jlai403.lapcraft.R
import io.github.jlai403.lapcraft.app.MainActivity

/**
 * Mirrors the demo capture script's state into an ongoing notification.
 *
 * The status bar shows the phase icon over every app, so the user can tell that the
 * script is waiting or acting while the phone is in the PlayStation App. The shade
 * carries the words and, while waiting, a countdown to the moment the script gives up.
 * Preview and debug only: this exists for the capture kit, not for users.
 */
class CaptureStatusService : Service() {
    private lateinit var manager: NotificationManager
    private var runningSince = 0L
    private var lastRaw = ""

    private val observer = object : ContentObserver(Handler(Looper.getMainLooper())) {
        override fun onChange(selfChange: Boolean) = render()
    }

    override fun onCreate() {
        super.onCreate()
        manager = getSystemService(NotificationManager::class.java)
        // IMPORTANCE_DEFAULT, not LOW: Android hides the status bar icon for silent
        // channels, and the icon is the whole point. The capture script turns DND on
        // before it sets a phase, so the single alert never makes a sound.
        // Channel importance cannot be changed after creation, so drop the old low
        // channel once. A channel the user changed themselves is left alone.
        manager.getNotificationChannel(CHANNEL_ID)
            ?.takeIf { it.importance == NotificationManager.IMPORTANCE_LOW }
            ?.let { manager.deleteNotificationChannel(CHANNEL_ID) }
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL_ID, "Capture status", NotificationManager.IMPORTANCE_DEFAULT).apply {
                description = "Shows what the capture script is doing on this phone"
                setShowBadge(false)
            },
        )
        contentResolver.registerContentObserver(
            Settings.Global.getUriFor(CapturePhase.KEY),
            false,
            observer,
        )
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val phase = phaseNow()
        if (phase == null) {
            // startForegroundService requires a foreground notification even when the
            // phase cleared between the check and this call.
            startForeground(NOTIFICATION_ID, idleNotification())
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
            return START_NOT_STICKY
        }
        trackRunningSince(phase)
        startForeground(NOTIFICATION_ID, notification(phase))
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        contentResolver.unregisterContentObserver(observer)
        stopForeground(STOP_FOREGROUND_REMOVE)
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    private fun raw(): String =
        Settings.Global.getString(contentResolver, CapturePhase.KEY).orEmpty()

    private fun phaseNow(): CapturePhase? = CapturePhase.parse(raw())

    private fun render() {
        val phase = phaseNow()
        if (phase == null) {
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
            return
        }
        trackRunningSince(phase)
        manager.notify(NOTIFICATION_ID, notification(phase))
    }

    private fun trackRunningSince(phase: CapturePhase) {
        val value = raw()
        if (value == lastRaw) return
        lastRaw = value
        runningSince = if (phase.kind == CapturePhase.Kind.Running) System.currentTimeMillis() else 0L
    }

    private fun notification(phase: CapturePhase): Notification {
        val builder = NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(
                when (phase.kind) {
                    CapturePhase.Kind.Waiting -> R.drawable.ic_stat_capture_waiting
                    CapturePhase.Kind.Running -> R.drawable.ic_stat_capture_running
                    CapturePhase.Kind.Failed -> R.drawable.ic_stat_capture_failed
                },
            )
            .setContentTitle("LapCraft capture")
            .setContentText(
                when (phase.kind) {
                    CapturePhase.Kind.Waiting -> "Waiting for the share"
                    CapturePhase.Kind.Running -> "Running the capture"
                    CapturePhase.Kind.Failed -> "Capture failed"
                },
            )
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setShowWhen(true)
            .setContentIntent(openApp())
        when {
            phase.kind == CapturePhase.Kind.Waiting && phase.budgetSeconds > 0 -> builder
                .setWhen(System.currentTimeMillis() + phase.budgetSeconds * 1000L)
                .setUsesChronometer(true)
                .setChronometerCountDown(true)

            phase.kind == CapturePhase.Kind.Running && runningSince > 0 -> builder
                .setWhen(runningSince)
                .setUsesChronometer(true)

            else -> builder.setShowWhen(false)
        }
        return builder.build()
    }

    private fun idleNotification(): Notification =
        NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_stat_capture_running)
            .setContentTitle("LapCraft capture")
            .setContentText("Stopped")
            .setOnlyAlertOnce(true)
            .build()

    private fun openApp(): PendingIntent = PendingIntent.getActivity(
        this,
        0,
        Intent(this, MainActivity::class.java),
        PendingIntent.FLAG_IMMUTABLE,
    )

    companion object {
        private const val CHANNEL_ID = "capture_status"
        private const val NOTIFICATION_ID = 0x1A9

        /** Preview and debug only, so stable never carries a capture notification. */
        val enabled: Boolean
            get() = BuildConfig.DEBUG || BuildConfig.APPLICATION_ID.endsWith(".preview")
    }
}
