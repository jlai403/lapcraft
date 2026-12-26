package io.github.jlai403.lapcraft.app.publish

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.IBinder
import androidx.core.app.NotificationCompat
import io.github.jlai403.lapcraft.BuildConfig
import io.github.jlai403.lapcraft.R
import io.github.jlai403.lapcraft.app.MainActivity
import io.github.jlai403.lapcraft.app.account.AccountIdentity
import io.github.jlai403.lapcraft.app.account.AccountTokenStore
import io.github.jlai403.lapcraft.app.account.resolveAccountId
import io.github.jlai403.lapcraft.app.catalog.lapStore
import io.github.jlai403.lapcraft.app.community.PublishFlow
import io.github.jlai403.lapcraft.app.profile.DriverProfileStore
import io.github.jlai403.lapcraft.community.api.HttpCommunityApi
import io.github.jlai403.lapcraft.core.session.LapId
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

class PublishService : Service() {
    companion object {
        const val ACTION_RUN = "io.github.jlai403.lapcraft.action.PUBLISH_RUN"
        const val ACTION_CANCEL = "io.github.jlai403.lapcraft.action.PUBLISH_CANCEL"
        const val ACTION_CANCEL_LAP = "io.github.jlai403.lapcraft.action.PUBLISH_CANCEL_LAP"
        const val ACTION_CANCEL_AUTO = "io.github.jlai403.lapcraft.action.PUBLISH_CANCEL_AUTO"
        const val EXTRA_JOB = "publish_job"
        private const val CHANNEL_ID = "publish"
        private const val NOTIFICATION_ID = 0x1AA
        private const val FINAL_NOTIFICATION_BASE = 0x2000
        private const val MAX_RETRIES = 2
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var worker: Job? = null
    private var activeRun: Job? = null
    private var activeJobId: String? = null
    private var lastNotifyNanos = 0L

    override fun onCreate() {
        super.onCreate()
        PublishRuntime.initialize(this)
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL_ID, "Publishing", NotificationManager.IMPORTANCE_LOW),
        )
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val current = activeJobId?.let(PublishRuntime::job)
            ?: PublishRuntime.jobs.value.firstOrNull { it.status == PublishStatus.Running }
            ?: PublishRuntime.jobs.value.firstOrNull { it.active }
        startForeground(
            NOTIFICATION_ID,
            progressNotification(current ?: PublishJob("", "", PublishOrigin.Manual, PublishKind.Lap)),
            ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC,
        )
        when (intent?.action) {
            ACTION_CANCEL -> {
                val id = intent.getStringExtra(EXTRA_JOB) ?: return START_NOT_STICKY
                PublishRuntime.markCanceled(id)
                if (activeJobId == id) activeRun?.cancel()
            }
            ACTION_CANCEL_LAP -> {
                val lapId = intent.getStringExtra(EXTRA_JOB) ?: return START_NOT_STICKY
                val active = activeJobId?.let(PublishRuntime::job)
                if (active?.lapId == lapId) activeRun?.cancel()
            }
            ACTION_CANCEL_AUTO -> {
                val active = activeJobId?.let(PublishRuntime::job)
                PublishRuntime.markAutoCanceled()
                if (active?.origin == PublishOrigin.Auto) activeRun?.cancel()
            }
        }
        ensureWorker()
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    private fun ensureWorker() {
        if (worker?.isActive == true) return
        worker = scope.launch {
            while (isActive) {
                val job = PublishRuntime.nextPending() ?: break
                activeJobId = job.id
                val running = scope.launch { execute(job) }
                activeRun = running
                running.join()
                activeRun = null
                activeJobId = null
                val finished = PublishRuntime.job(job.id)
                if (finished != null && (finished.status == PublishStatus.Succeeded || finished.status == PublishStatus.Failed)) {
                    postFinal(finished)
                }
            }
            if (PublishRuntime.hasPending()) {
                worker = null
                ensureWorker()
                return@launch
            }
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
        }
    }

    private suspend fun execute(job: PublishJob) {
        val tokens = AccountTokenStore(this)
        val api = HttpCommunityApi(BuildConfig.COMMUNITY_API_URL) { tokens.token() }
        val store = lapStore(this)
        val profiles = DriverProfileStore(this)
        val cachedAccountId = tokens.accountId()
        val accountId = if (cachedAccountId != null && cachedAccountId == job.accountId) {
            cachedAccountId
        } else {
            when (val identity = resolveAccountId(api, tokens)) {
                is AccountIdentity.Resolved -> identity.accountId
                AccountIdentity.SignedOut -> {
                    val message = if (job.kind == PublishKind.Replay) {
                        "Sign in from Settings to upload a replay."
                    } else {
                        "Sign in from Settings to publish."
                    }
                    PublishRuntime.finish(job.id, PublishStatus.Failed, message)
                    return
                }
                is AccountIdentity.Unavailable -> {
                    PublishRuntime.finish(job.id, PublishStatus.Failed, identity.message)
                    return
                }
            }
        }
        if (job.accountId != null && job.accountId != accountId) {
            PublishRuntime.finish(job.id, PublishStatus.Failed, "Account changed. Publish again.")
            return
        }
        val flow = PublishFlow(store, api, accountId) { psn ->
            psn?.let { profiles.profile(it)?.countryCode }
        }
        try {
            var attempt = 0
            var last: PublishFlow.Outcome? = null
            while (currentCoroutineContext().isActive) {
                val outcome = flow.publish(
                    lapId = LapId(job.lapId),
                    serverId = job.serverId,
                    replayOnly = job.kind == PublishKind.Replay,
                    onStage = { stage ->
                        PublishRuntime.updateProgress(job.id, stage)
                        updateProgressNotification(job.id, force = true)
                    },
                    onProgress = { percent ->
                        PublishRuntime.updateProgress(job.id, PublishStage.UploadingReplay, percent)
                        updateProgressNotification(job.id, force = false)
                    },
                )
                last = outcome
                if (!outcome.retryable || attempt >= MAX_RETRIES) break
                attempt++
                delay(1_500L * attempt)
            }
            val outcome = last ?: return
            val current = PublishRuntime.job(job.id) ?: return
            if (!current.active) return
            PublishRuntime.finish(
                job.id,
                if (outcome.published) PublishStatus.Succeeded else PublishStatus.Failed,
                outcome.message,
            )
        } catch (error: CancellationException) {
            PublishRuntime.markCanceled(job.id)
            throw error
        } catch (error: Exception) {
            val current = PublishRuntime.job(job.id)
            if (current?.active == true) {
                PublishRuntime.finish(job.id, PublishStatus.Failed, error.message ?: "Publish failed.")
            }
        }
    }

    @Synchronized
    private fun updateProgressNotification(jobId: String, force: Boolean) {
        val now = System.nanoTime()
        if (!force && now - lastNotifyNanos < 500_000_000L) return
        lastNotifyNanos = now
        val job = PublishRuntime.job(jobId) ?: return
        getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, progressNotification(job))
    }

    private fun progressNotification(job: PublishJob): Notification {
        val builder = NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_stat_lapcraft)
            .setContentTitle(if (job.kind == PublishKind.Replay) "Uploading replay" else "Publishing lap")
            .setContentText(job.statusLabel())
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setContentIntent(openIntent())
        if (job.stage == PublishStage.UploadingReplay) {
            val progress = job.progress
            builder.setProgress(100, progress ?: 0, progress == null)
        } else {
            builder.setProgress(0, 0, true)
        }
        if (job.id.isNotEmpty()) {
            val cancel = PendingIntent.getService(
                this,
                job.id.hashCode(),
                Intent(this, PublishService::class.java)
                    .setAction(ACTION_CANCEL)
                    .putExtra(EXTRA_JOB, job.id),
                PendingIntent.FLAG_IMMUTABLE,
            )
            builder.addAction(0, "Cancel", cancel)
        }
        return builder.build()
    }

    private fun postFinal(job: PublishJob) {
        val success = job.status == PublishStatus.Succeeded
        val title = when {
            success && job.kind == PublishKind.Replay -> "Replay uploaded"
            success -> "Published"
            job.kind == PublishKind.Replay -> "Replay upload failed"
            else -> "Publish failed"
        }
        val notification = NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_stat_lapcraft)
            .setContentTitle(title)
            .setContentText(job.message ?: job.statusLabel())
            .setStyle(NotificationCompat.BigTextStyle().bigText(job.message ?: job.statusLabel()))
            .setAutoCancel(true)
            .setContentIntent(openIntent())
            .build()
        getSystemService(NotificationManager::class.java)
            .notify(FINAL_NOTIFICATION_BASE + (job.id.hashCode() and 0x0FFF), notification)
    }

    private fun openIntent(): PendingIntent = PendingIntent.getActivity(
        this,
        0,
        Intent(this, MainActivity::class.java),
        PendingIntent.FLAG_IMMUTABLE,
    )
}
