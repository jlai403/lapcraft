package io.github.jlai403.lapcraft.app.publish

import kotlinx.serialization.Serializable

@Serializable
enum class PublishOrigin { Manual, Auto }

@Serializable
enum class PublishKind { Lap, Replay }

@Serializable
enum class PublishStatus { Queued, Running, Succeeded, Failed, Canceled }

@Serializable
enum class PublishStage { PublishingLap, UploadingReplay }

@Serializable
data class PublishJob(
    val id: String,
    val lapId: String,
    val origin: PublishOrigin,
    val kind: PublishKind,
    val status: PublishStatus = PublishStatus.Queued,
    val stage: PublishStage? = null,
    val progress: Int? = null,
    val message: String? = null,
    val serverId: String? = null,
    val accountId: String? = null,
    val createdAt: Long = System.currentTimeMillis(),
) {
    val active: Boolean get() = status == PublishStatus.Queued || status == PublishStatus.Running
}

fun PublishJob.statusLabel(): String = when (status) {
    PublishStatus.Queued -> if (kind == PublishKind.Replay) "Waiting to upload replay" else "Waiting to publish"
    PublishStatus.Running -> when (stage) {
        PublishStage.PublishingLap -> "Publishing lap"
        PublishStage.UploadingReplay -> progress?.let { "Uploading replay $it%" } ?: "Uploading replay"
        null -> "Working"
    }
    PublishStatus.Succeeded -> message ?: if (kind == PublishKind.Replay) "Replay uploaded." else "Published."
    PublishStatus.Failed -> message ?: "Publish failed."
    PublishStatus.Canceled -> message ?: "Publish cancelled."
}
