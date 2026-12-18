package io.github.jlai403.lapcraft.community.api

import kotlinx.serialization.Serializable

@Serializable
internal data class OtpBody(val email: String, val type: String = "sign-in")

@Serializable
internal data class SignInBody(val email: String, val otp: String)
