package io.github.jlai403.lapcraft.app.account

import io.github.jlai403.lapcraft.community.api.CommunityApi
import io.github.jlai403.lapcraft.community.api.CommunityOutcome

suspend fun ensureAccountId(api: CommunityApi, tokens: AccountTokenStore): String? {
    tokens.accountId()?.let { return it }
    if (tokens.token() == null) return null
    return when (val result = api.me()) {
        is CommunityOutcome.Ok -> {
            tokens.saveAccountId(result.value.id)
            result.value.id
        }
        is CommunityOutcome.Refused -> {
            if (result.code == "unauthorized") tokens.clear()
            null
        }
        is CommunityOutcome.Failed -> null
    }
}
