import type { AccountId } from '../domain/core/account'
import type { Result } from '../domain/core/result'
import type { Lap } from '../domain/community/lap'
import type { Refusal } from '../domain/refusal'
import { visibleLap } from './load'
import type { Deps } from './ports'

export async function getLap(
  deps: Deps,
  command: { viewerId: AccountId; lapId: string },
): Promise<Result<Lap, Refusal>> {
  return visibleLap(deps, command.lapId, command.viewerId)
}

export type LapTelemetry = {
  bytes: Uint8Array
  sha256: string
  key: string
}

export async function getLapTelemetry(
  deps: Deps,
  command: { viewerId: AccountId; lapId: string },
): Promise<Result<LapTelemetry, Refusal>> {
  const lap = await visibleLap(deps, command.lapId, command.viewerId)
  if (!lap.ok) return lap

  const ref = lap.value.telemetry
  if (ref === null) return { ok: false, error: { code: 'not_found' } }

  const object = await deps.objects.get(ref.key)
  if (object === null) {
    // The row promises bytes that are not there. That is a server fault, not a refusal.
    throw new Error(`telemetry object missing for ${lap.value.id}`)
  }

  return { ok: true, value: { bytes: object.bytes, sha256: object.sha256, key: ref.key } }
}
