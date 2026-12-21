import type { AccountId } from '../domain/core/account'
import { ok, type Result } from '../domain/core/result'
import { storeTelemetry as applyTelemetry, type Lap } from '../domain/community/lap'
import { telemetryKey } from '../domain/community/ports'
import { checkTelemetry } from '../domain/community/validate'
import type { Refusal } from '../domain/refusal'
import { loadOwnedLap } from './load-lap'
import { appendAudit } from './record-audit'
import { saveLap } from './save-lap'
import { isoNow } from './time'
import type { RequestServices } from './ports'

type StoreTelemetryServices = Pick<
  RequestServices,
  'lapRepository' | 'objectStore' | 'policy' | 'clock' | 'auditLog' | 'idGenerator'
>

export type StoreTelemetryInput = {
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

export async function storeTelemetry(services: StoreTelemetryServices, input: StoreTelemetryInput): Promise<Result<StoredTelemetry, Refusal>> {
  const owned = await loadOwnedLap(services, input.lapId, input.accountId)
  if (!owned.ok) return owned
  const lap = owned.value

  if (lap.state !== 'draft' && lap.state !== 'stored') {
    return { ok: false, error: { code: 'conflict', current: lap.state } }
  }

  const checked = checkTelemetry(
    input.bytes,
    { startTickNanos: input.startTickNanos, endTickNanos: input.endTickNanos, lapTimeMs: lap.lapTimeMs },
    services.policy,
  )
  if (!checked.ok) return checked
  const { normalised, facts, verdict } = checked.value

  const key = telemetryKey(lap.ownerId, lap.id)
  const object = await services.objectStore.put(key, normalised)
  const next = applyTelemetry(
    lap,
    { ...object, key, sampleCount: facts.sampleCount, spanMs: facts.spanMs, rateHz: facts.rateHz },
    verdict,
    isoNow(services),
  )
  if (!next.ok) return next

  const saved = await saveLap(services, next.value, lap.state)
  if (!saved.ok) return saved
  if (verdict.status === 'flagged') {
    await appendAudit(services, {
      lapId: lap.id,
      accountId: lap.ownerId,
      actorAccountId: null,
      type: 'flagged',
      detail: { reason: verdict.reason },
    })
  }
  return ok({ lap: saved.value, check: verdict })
}
