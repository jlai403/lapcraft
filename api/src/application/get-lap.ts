import type { AccountId } from '../domain/core/account'
import type { Result } from '../domain/core/result'
import type { Lap } from '../domain/community/lap'
import type { Refusal } from '../domain/refusal'
import { loadVisibleLap } from './load-lap'
import type { RequestServices } from './ports'

type GetLapServices = Pick<RequestServices, 'lapRepository' | 'objectStore' | 'adminRepository'>

export async function getLap(
  services: GetLapServices,
  input: { viewerId: AccountId; lapId: string },
): Promise<Result<Lap, Refusal>> {
  return loadVisibleLap(services, input.lapId, input.viewerId)
}

export type LapTelemetry = {
  bytes: Uint8Array
  sha256: string
  key: string
}

export async function getLapTelemetry(
  services: GetLapServices,
  input: { viewerId: AccountId; lapId: string },
): Promise<Result<LapTelemetry, Refusal>> {
  const lap = await loadVisibleLap(services, input.lapId, input.viewerId)
  if (!lap.ok) return lap

  const ref = lap.value.telemetry
  if (ref === null) return { ok: false, error: { code: 'not_found' } }

  const object = await services.objectStore.get(ref.key)
  if (object === null) {
    throw new Error(`telemetry object missing for ${lap.value.id}`)
  }

  return { ok: true, value: { bytes: object.bytes, sha256: object.sha256, key: ref.key } }
}
