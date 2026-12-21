import type { AccountId } from '../domain/core/account'
import { err, ok, type Result } from '../domain/core/result'
import type { Lap } from '../domain/community/lap'
import type { Refusal } from '../domain/refusal'
import type { RequestServices } from './ports'

type LapStore = Pick<RequestServices, 'lapRepository'>
type VisibleLapStore = Pick<RequestServices, 'lapRepository' | 'adminRepository'>

export async function loadOwnedLap(services: LapStore, lapId: string, owner: AccountId): Promise<Result<Lap, Refusal>> {
  const lap = await services.lapRepository.findById(lapId)
  if (lap === null || lap.ownerId !== owner) return err({ code: 'not_found' })
  return ok(lap)
}

export async function loadVisibleLap(
  services: VisibleLapStore,
  lapId: string,
  viewer: AccountId,
): Promise<Result<Lap, Refusal>> {
  const lap = await services.lapRepository.findById(lapId)
  if (lap === null || lap.state === 'taken_down') return err({ code: 'not_found' })
  if (lap.ownerId !== viewer) {
    if (lap.state !== 'published') return err({ code: 'not_found' })
    if (await services.adminRepository.isSuspended(lap.ownerId)) return err({ code: 'not_found' })
  }
  return ok(lap)
}
