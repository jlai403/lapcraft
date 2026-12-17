import type { AccountId } from '../domain/core/account'
import { err, ok, type Result } from '../domain/core/result'
import { draftLap, type DraftInput } from '../domain/community/lap'
import type { Refusal } from '../domain/refusal'
import { isoNow } from './load'
import type { Deps } from './ports'

export type CreateLapInput = {
  accountId: AccountId
  draft: DraftInput
}

export async function createLap(deps: Deps, input: CreateLapInput): Promise<Result<{ id: string }, Refusal>> {
  const lap = draftLap(input.draft, input.accountId, isoNow(deps), deps.policy)
  if (!lap.ok) return lap

  const inserted = await deps.lapRepository.insert(lap.value)
  if (inserted) return ok({ id: lap.value.id })

  const existing = await deps.lapRepository.findById(lap.value.id)
  if (existing === null || existing.ownerId !== input.accountId) return err({ code: 'not_found' })
  return err({ code: 'conflict', current: existing.state })
}
