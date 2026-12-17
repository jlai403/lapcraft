import type { AccountId } from '../domain/core/account'
import { err, ok, type Result } from '../domain/core/result'
import { draftLap, type DraftInput } from '../domain/community/lap'
import type { Refusal } from '../domain/refusal'
import { isoNow } from './load'
import type { RequestServices } from './ports'

type CreateLapServices = Pick<RequestServices, 'lapRepository' | 'policy' | 'clock'>

export type CreateLapInput = {
  accountId: AccountId
  draft: DraftInput
}

export async function createLap(services: CreateLapServices, input: CreateLapInput): Promise<Result<{ id: string }, Refusal>> {
  const lap = draftLap(input.draft, input.accountId, isoNow(services), services.policy)
  if (!lap.ok) return lap

  const inserted = await services.lapRepository.insert(lap.value)
  if (inserted) return ok({ id: lap.value.id })

  const existing = await services.lapRepository.findById(lap.value.id)
  if (existing === null || existing.ownerId !== input.accountId) return err({ code: 'not_found' })
  return err({ code: 'conflict', current: existing.state })
}
