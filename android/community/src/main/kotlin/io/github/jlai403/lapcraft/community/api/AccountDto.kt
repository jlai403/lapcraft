package io.github.jlai403.lapcraft.community.api

import kotlinx.serialization.Serializable

/** The account's driver identity and the preferences that follow it. */
data class AccountProfile(
    val email: String,
    val psn: String?,
)

@Serializable
internal data class AccountBody(val id: String, val email: String, val psn: String? = null)

@Serializable
internal data class PsnBody(val psn: String?)

@Serializable
internal data class SettingsBody(val settings: Map<String, String>)

@Serializable
internal data class SettingsResponse(val settings: Map<String, String>)
