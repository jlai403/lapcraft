package io.github.jlai403.lapcraft.app.account

import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome
import io.github.jlai403.lapcraft.community.api.displayMessage

sealed interface AccountIdentity {
    data class Resolved(val accountId: String) : AccountIdentity
    data object SignedOut : AccountIdentity
    data class Unavailable(val message: String) : AccountIdentity
}

suspend fun resolveAccountId(api: CommunityApi, tokens: AccountTokenStore): AccountIdentity {
    tokens.accountId()?.let { return AccountIdentity.Resolved(it) }
    if (tokens.token() == null) return AccountIdentity.SignedOut
    return when (val result = api.me()) {
        is CommunityOutcome.Ok -> {
            tokens.saveAccountId(result.value.id)
            AccountIdentity.Resolved(result.value.id)
        }
        is CommunityOutcome.Refused -> {
            if (result.code == "unauthorized") {
                tokens.clear()
                AccountIdentity.SignedOut
            } else {
                AccountIdentity.Unavailable(result.displayMessage.ifBlank { "Could not check your account." })
            }
        }
        is CommunityOutcome.Failed -> AccountIdentity.Unavailable(result.message)
    }
}

suspend fun ensureAccountId(api: CommunityApi, tokens: AccountTokenStore): String? =
    (resolveAccountId(api, tokens) as? AccountIdentity.Resolved)?.accountId
