package io.github.jlai403.lapcraft.community.api

import kotlinx.serialization.Serializable

@Serializable
internal data class ClipStartBody(val bytes: Long)

@Serializable
internal data class ClipTicketBody(
    val uploadId: String,
    val partBytes: Int,
    val maxBytes: Long,
)

@Serializable
internal data class ClipPartBody(
    val partNumber: Int,
    val etag: String,
)

@Serializable
internal data class ClipCompleteBody(
    val uploadId: String,
    val bytes: Long,
    val parts: List<ClipPartBody>,
)

@Serializable
internal data class ClipReceiptBody(val bytes: Long)
