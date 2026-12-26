package io.github.jlai403.lapcraft.app.publish

import android.content.Context
import io.github.jlai403.lapcraft.app.account.AccountTokenStore
import io.github.jlai403.lapcraft.app.catalog.lapStore
import io.github.jlai403.lapcraft.app.profile.DriverProfileStore
import io.github.jlai403.lapcraft.app.settings.SettingsStore
import io.github.jlai403.lapcraft.core.session.LapId
import io.github.jlai403.lapcraft.core.session.LapOrigin
import io.github.jlai403.lapcraft.core.session.LapRecord
import io.github.jlai403.lapcraft.core.session.LapStore
import io.github.jlai403.lapcraft.core.session.isActiveFor
import java.io.File

object AutoPublish {
    fun lapSaved(context: Context, lapId: LapId) {
        val settings = SettingsStore(context)
        if (!settings.autoPublish) return
        val tokens = AccountTokenStore(context)
        if (tokens.token() == null || tokens.accountId() == null) return
        val store = lapStore(context)
        val record = store.load(lapId) ?: return
        if (!eligibleLap(context, store, lapId, record, tokens.accountId())) return
        PublishRuntime.enqueue(context, lapId.value, PublishOrigin.Auto, PublishKind.Lap)
    }

    fun replaySaved(context: Context, lapId: LapId) {
        val settings = SettingsStore(context)
        if (!settings.autoPublish) return
        val tokens = AccountTokenStore(context)
        if (tokens.token() == null) return
        val accountId = tokens.accountId() ?: return
        val store = lapStore(context)
        val record = store.load(lapId) ?: return
        if (record.origin != LapOrigin.Captured || record.published?.isActiveFor(accountId) != true) return
        if (!File(store.lapDir(lapId), "replay.mp4").isFile) return
        PublishRuntime.enqueue(context, lapId.value, PublishOrigin.Auto, PublishKind.Replay)
    }

    fun eligibleLap(context: Context, store: LapStore, lapId: LapId, record: LapRecord, accountId: String?): Boolean {
        if (record.origin != LapOrigin.Captured || record.published?.isActiveFor(accountId) == true) return false
        if (record.trackId.isBlank()) return false
        if (record.lapTimeMs <= 0) return false
        val owner = DriverProfileStore(context).owner()?.psnId?.trim().orEmpty()
        if (owner.isEmpty() || !owner.equals(record.driverPsnId?.trim(), ignoreCase = true)) return false
        return store.readTelemetryBytes(lapId)?.isNotEmpty() == true
    }
}
