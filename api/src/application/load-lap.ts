import type { AccountId } from '../domain/core/account'
import { err, ok, type Result } from '../domain/core/result'
import type { Lap } from '../domain/community/lap'
import type { Refusal } from '../domain/refusal'
import type { RequestServices } from './ports'

type LapStore = Pick<RequestServices, 'lapRepository'>

export async function loadOwnedLap(services: LapStore, lapId: string, owner: AccountId): Promise<Result<Lap, Refusal>> {
  const lap = await services.lapRepository.findById(lapId)
  if (lap === null || lap.ownerId !== owner) return err({ code: 'not_found' })
  return ok(lap)
}

export async function loadVisibleLap(services: LapStore, lapId: string, viewer: AccountId): Promise<Result<Lap, Refusal>> {
  const lap = await services.lapRepository.findById(lapId)
  if (lap === null) return err({ code: 'not_found' })
  if (lap.ownerId !== viewer && lap.state !== 'published') return err({ code: 'not_found' })
  return ok(lap)
}
