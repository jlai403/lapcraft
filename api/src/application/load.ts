import type { AccountId } from '../domain/core/account'
import { err, ok, type Result } from '../domain/core/result'
import type { Lap } from '../domain/community/lap'
import type { Refusal } from '../domain/refusal'
import type { RequestServices } from './ports'

export async function ownedLap(services: RequestServices, lapId: string, owner: AccountId): Promise<Result<Lap, Refusal>> {
  const lap = await services.lapRepository.findById(lapId)
  if (lap === null || lap.ownerId !== owner) return err({ code: 'not_found' })
  return ok(lap)
}

export async function visibleLap(services: RequestServices, lapId: string, viewer: AccountId): Promise<Result<Lap, Refusal>> {
  const lap = await services.lapRepository.findById(lapId)
  if (lap === null) return err({ code: 'not_found' })
  if (lap.ownerId !== viewer && lap.state !== 'published') return err({ code: 'not_found' })
  return ok(lap)
}

export function isoNow(services: RequestServices): string {
  return new Date(services.clock.nowMs()).toISOString()
}

export async function save(services: RequestServices, lap: Lap, expected: Lap['state']): Promise<Result<Lap, Refusal>> {
  const saved = await services.lapRepository.update(lap, expected)
  if (saved) return ok(lap)

  const latest = await services.lapRepository.findById(lap.id)
  return err({ code: 'conflict', current: latest?.state ?? 'deleted' })
}
