import type { AccountId } from '../domain/core/account'
import { err, ok, type Result } from '../domain/core/result'
import type { Lap } from '../domain/community/lap'
import type { Refusal } from '../domain/refusal'
import type { Deps } from './ports'

export async function ownedLap(deps: Deps, lapId: string, owner: AccountId): Promise<Result<Lap, Refusal>> {
  const lap = await deps.lapRepository.findById(lapId)
  if (lap === null || lap.ownerId !== owner) return err({ code: 'not_found' })
  return ok(lap)
}

export async function visibleLap(deps: Deps, lapId: string, viewer: AccountId): Promise<Result<Lap, Refusal>> {
  const lap = await deps.lapRepository.findById(lapId)
  if (lap === null) return err({ code: 'not_found' })
  if (lap.ownerId !== viewer && lap.state !== 'published') return err({ code: 'not_found' })
  return ok(lap)
}

export function isoNow(deps: Deps): string {
  return new Date(deps.clock.nowMs()).toISOString()
}

export async function save(deps: Deps, lap: Lap, expected: Lap['state']): Promise<Result<Lap, Refusal>> {
  const saved = await deps.lapRepository.update(lap, expected)
  if (saved) return ok(lap)

  const latest = await deps.lapRepository.findById(lap.id)
  return err({ code: 'conflict', current: latest?.state ?? 'deleted' })
}
