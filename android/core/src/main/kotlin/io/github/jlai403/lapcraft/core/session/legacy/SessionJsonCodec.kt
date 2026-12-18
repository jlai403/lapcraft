package io.github.jlai403.lapcraft.core.session.legacy

import kotlinx.serialization.decodeFromString
import kotlinx.serialization.json.Json

object SessionJsonCodec {
    private val json = Json { ignoreUnknownKeys = true }

    fun decodeSession(text: String): SessionMetadata = json.decodeFromString(text)
}
