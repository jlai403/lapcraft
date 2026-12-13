import type { AccountId } from '../domain/core/account'
import type { Result } from '../domain/core/result'
import { publish as applyPublish, type Lap, type Visibility } from '../domain/community/lap'
import type { Refusal } from '../domain/refusal'
import { isoNow, ownedLap, save } from './load'
import type { Deps } from './ports'

export type PublishLap = {
  accountId: AccountId
  lapId: string
  visibility: Visibility
}

export async function publishLap(deps: Deps, command: PublishLap): Promise<Result<Lap, Refusal>> {
  const owned = await ownedLap(deps, command.lapId, command.accountId)
  if (!owned.ok) return owned

  const next = applyPublish(owned.value, command.visibility, isoNow(deps))
  if (!next.ok) return next

  return save(deps, next.value, owned.value.state)
}
