import type { AccountId } from '../domain/core/account'
import type { Result } from '../domain/core/result'
import { publish as applyPublish, type Lap } from '../domain/community/lap'
import type { Refusal } from '../domain/refusal'
import { isoNow, ownedLap, save } from './load'
import type { Deps } from './ports'

export type PublishLapInput = {
  accountId: AccountId
  lapId: string
}

export async function publishLap(deps: Deps, input: PublishLapInput): Promise<Result<Lap, Refusal>> {
  const owned = await ownedLap(deps, input.lapId, input.accountId)
  if (!owned.ok) return owned

  const next = applyPublish(owned.value, isoNow(deps))
  if (!next.ok) return next

  return save(deps, next.value, owned.value.state)
}
