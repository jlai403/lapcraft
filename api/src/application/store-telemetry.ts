import type { AccountId } from '../domain/core/account'
import { ok, type Result } from '../domain/core/result'
import { storeTelemetry as applyTelemetry, type Lap } from '../domain/community/lap'
import { telemetryKey } from '../domain/community/ports'
import { checkTelemetry } from '../domain/community/validate'
import type { Refusal } from '../domain/refusal'
import { isoNow, ownedLap, save } from './load'
import type { Deps } from './ports'

export type StoreTelemetry = {
  accountId: AccountId
  lapId: string
  bytes: Uint8Array
  startTickNanos: number
  endTickNanos: number
}

export type StoredTelemetry = {
  lap: Lap
  check: Lap['check']
}

/**
 * Validates the bytes, stores them under the lap's key, then moves the row to `stored`.
 * A file that parses but does not add up still stores and carries a flagged verdict.
 */
export async function storeTelemetry(deps: Deps, command: StoreTelemetry): Promise<Result<StoredTelemetry, Refusal>> {
  const owned = await ownedLap(deps, command.lapId, command.accountId)
  if (!owned.ok) return owned
  const lap = owned.value

  if (lap.state !== 'draft' && lap.state !== 'stored') {
    return { ok: false, error: { code: 'conflict', current: lap.state } }
  }

  const checked = checkTelemetry(
    command.bytes,
    { startTickNanos: command.startTickNanos, endTickNanos: command.endTickNanos, lapTimeMs: lap.lapTimeMs },
    deps.policy,
  )
  if (!checked.ok) return checked
  const { normalised, facts, verdict } = checked.value

  const key = telemetryKey(lap.id)
  const object = await deps.objects.put(key, normalised)
  const next = applyTelemetry(
    lap,
    { ...object, key, sampleCount: facts.sampleCount, spanMs: facts.spanMs, rateHz: facts.rateHz },
    verdict,
    isoNow(deps),
  )
  if (!next.ok) return next

  const saved = await save(deps, next.value, lap.state)
  if (!saved.ok) return saved
  return ok({ lap: saved.value, check: verdict })
}
