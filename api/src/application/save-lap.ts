import type { Lap } from '../domain/community/lap'
import { err, ok, type Result } from '../domain/core/result'
import type { Refusal } from '../domain/refusal'
import type { RequestServices } from './ports'

type LapStore = Pick<RequestServices, 'lapRepository'>

export async function saveLap(services: LapStore, lap: Lap, expected: Lap['state']): Promise<Result<Lap, Refusal>> {
  const saved = await services.lapRepository.update(lap, expected)
  if (saved) return ok(lap)

  const latest = await services.lapRepository.findById(lap.id)
  return err({ code: 'conflict', current: latest?.state ?? 'deleted' })
}
