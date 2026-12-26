package io.github.jlai403.lapcraft.app.publish

import android.content.Context
import android.content.Intent
import androidx.core.content.ContextCompat
import io.github.jlai403.lapcraft.app.account.AccountTokenStore
import io.github.jlai403.lapcraft.app.settings.SettingsStore
import io.github.jlai403.lapcraft.core.io.AtomicFiles
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.serialization.decodeFromString
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.io.File
import java.util.UUID

object PublishRuntime {
    private val json = Json { ignoreUnknownKeys = true; encodeDefaults = true }
    private val lock = Any()
    private val _jobs = MutableStateFlow<List<PublishJob>>(emptyList())
    val jobs: StateFlow<List<PublishJob>> = _jobs.asStateFlow()

    private lateinit var appContext: Context
    private var initialized = false

    fun initialize(context: Context) {
        synchronized(lock) {
            if (initialized) return
            appContext = context.applicationContext
            val restored = readJobs().map { job ->
                if (job.status == PublishStatus.Running) job.copy(status = PublishStatus.Queued, stage = null) else job
            }.filter { it.active }
            _jobs.value = restored
            initialized = true
        }
    }

    fun enqueue(
        context: Context,
        lapId: String,
        origin: PublishOrigin,
        kind: PublishKind,
    ): PublishJob {
        initialize(context)
        val job = synchronized(lock) {
            val current = _jobs.value
            val same = current.firstOrNull { it.lapId == lapId && it.kind == kind && it.active }
            if (same != null) return@synchronized same
            if (kind == PublishKind.Replay) {
                val publishing = current.firstOrNull {
                    it.lapId == lapId &&
                        it.kind == PublishKind.Lap &&
                        it.active &&
                        it.stage != PublishStage.UploadingReplay
                }
                if (publishing != null) return@synchronized publishing
            }
            val reserved = current
                .filter {
                    it.lapId == lapId &&
                        it.kind == PublishKind.Lap &&
                        it.serverId != null &&
                        (it.status == PublishStatus.Failed || it.status == PublishStatus.Canceled)
                }
                .maxByOrNull { it.createdAt }
                ?.serverId
            val created = PublishJob(
                id = UUID.randomUUID().toString(),
                lapId = lapId,
                origin = origin,
                kind = kind,
                serverId = if (kind == PublishKind.Lap) reserved ?: "lap-${UUID.randomUUID()}" else null,
                accountId = AccountTokenStore(context).accountId(),
            )
            _jobs.value = current + created
            persistLocked()
            created
        }
        startService(context, PublishService.ACTION_RUN)
        return job
    }

    fun resume(context: Context) {
        initialize(context)
        if (_jobs.value.any { it.active }) startService(context, PublishService.ACTION_RUN)
    }

    fun hasPending(): Boolean = synchronized(lock) { _jobs.value.any { it.status == PublishStatus.Queued } }

    fun nextPending(): PublishJob? = synchronized(lock) {
        val next = _jobs.value.filter { it.status == PublishStatus.Queued }.minByOrNull { it.createdAt } ?: return null
        val running = next.copy(
            status = PublishStatus.Running,
            stage = if (next.kind == PublishKind.Replay) PublishStage.UploadingReplay else PublishStage.PublishingLap,
            progress = null,
            message = null,
        )
        replaceLocked(running)
        persistLocked()
        running
    }

    fun updateProgress(id: String, stage: PublishStage, progress: Int? = null) {
        synchronized(lock) {
            val job = _jobs.value.firstOrNull { it.id == id } ?: return
            if (job.status != PublishStatus.Running) return
            replaceLocked(job.copy(stage = stage, progress = progress))
        }
    }

    fun finish(id: String, status: PublishStatus, message: String) {
        synchronized(lock) {
            val job = _jobs.value.firstOrNull { it.id == id } ?: return
            if (job.status != PublishStatus.Running) return
            val finished = job.copy(status = status, message = message, stage = null)
            replaceLocked(finished)
            persistLocked()
            if (status == PublishStatus.Succeeded && job.kind == PublishKind.Lap && job.origin == PublishOrigin.Manual) {
                val settings = SettingsStore(appContext)
                if (!settings.autoPublish && !settings.autoPublishPromptShown) settings.autoPublishPromptPending = true
            }
        }
    }

    fun job(id: String): PublishJob? = synchronized(lock) { _jobs.value.firstOrNull { it.id == id } }

    fun requestCancel(context: Context, id: String, notifyService: Boolean = true) {
        initialize(context)
        var wasActive = false
        synchronized(lock) {
            val job = _jobs.value.firstOrNull { it.id == id } ?: return
            if (!job.active) return
            wasActive = true
            val canceled = job.copy(status = PublishStatus.Canceled, stage = null, progress = null, message = "Publish cancelled.")
            replaceLocked(canceled)
            persistLocked()
        }
        if (wasActive && notifyService) startService(context, PublishService.ACTION_CANCEL, id)
    }

    fun cancelForLap(context: Context, lapId: String) {
        initialize(context)
        val active = synchronized(lock) {
            _jobs.value.filter { it.lapId == lapId && it.active }
        }
        active.forEach { requestCancel(context, it.id, notifyService = false) }
        if (active.isNotEmpty()) startService(context, PublishService.ACTION_CANCEL_LAP, lapId)
    }

    fun forgetServerId(context: Context, lapId: String) {
        initialize(context)
        synchronized(lock) {
            _jobs.value = _jobs.value.map { if (it.lapId == lapId) it.copy(serverId = null) else it }
            persistLocked()
        }
    }

    fun cancelAuto(context: Context) {
        initialize(context)
        val active = synchronized(lock) {
            _jobs.value.filter { it.origin == PublishOrigin.Auto && it.active }
        }
        active.forEach { requestCancel(context, it.id, notifyService = false) }
        if (active.isNotEmpty()) startService(context, PublishService.ACTION_CANCEL_AUTO)
    }

    fun retry(context: Context, lapId: String, kind: PublishKind? = null): PublishJob? {
        initialize(context)
        val retried = synchronized(lock) {
            val previous = _jobs.value
                .filter {
                    it.lapId == lapId &&
                        (kind == null || it.kind == kind) &&
                        (it.status == PublishStatus.Failed || it.status == PublishStatus.Canceled)
                }
                .maxByOrNull { it.createdAt } ?: return null
            val next = previous.copy(
                status = PublishStatus.Queued,
                stage = null,
                progress = null,
                message = null,
                createdAt = System.currentTimeMillis(),
            )
            replaceLocked(next)
            persistLocked()
            next
        }
        startService(context, PublishService.ACTION_RUN)
        return retried
    }

    fun markCanceled(id: String) {
        synchronized(lock) {
            val job = _jobs.value.firstOrNull { it.id == id } ?: return
            if (!job.active) return
            replaceLocked(job.copy(status = PublishStatus.Canceled, stage = null, progress = null, message = "Publish cancelled."))
            persistLocked()
        }
    }

    fun markAutoCanceled() {
        synchronized(lock) {
            val changed = _jobs.value.map { job ->
                if (job.origin == PublishOrigin.Auto && job.active) {
                    job.copy(status = PublishStatus.Canceled, stage = null, progress = null, message = "Publish cancelled.")
                } else {
                    job
                }
            }
            if (changed != _jobs.value) {
                _jobs.value = changed
                persistLocked()
            }
        }
    }

    private fun replaceLocked(job: PublishJob) {
        _jobs.value = _jobs.value.map { if (it.id == job.id) job else it }
    }

    private fun persistLocked() {
        val pending = _jobs.value.filter { it.active }
        AtomicFiles.writeText(jobFile(), json.encodeToString(pending))
    }

    private fun readJobs(): List<PublishJob> {
        val file = jobFile()
        if (!file.isFile) return emptyList()
        return runCatching { json.decodeFromString<List<PublishJob>>(file.readText()) }.getOrDefault(emptyList())
    }

    private fun jobFile(): File = File(appContext.filesDir, JOBS_FILE)

    private fun startService(context: Context, action: String, extra: String? = null) {
        val intent = Intent(context, PublishService::class.java).setAction(action)
        if (extra != null) intent.putExtra(PublishService.EXTRA_JOB, extra)
        runCatching { ContextCompat.startForegroundService(context, intent) }
    }

    private const val JOBS_FILE = "publish-jobs.json"
}
