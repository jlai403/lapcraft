import type { AccountId } from '../domain/core/account'
import type { Result } from '../domain/core/result'
import { publish as applyPublish, type Lap } from '../domain/community/lap'
import type { Refusal } from '../domain/refusal'
import { loadOwnedLap } from './load-lap'
import { saveLap } from './save-lap'
import { isoNow } from './time'
import type { RequestServices } from './ports'

type PublishLapServices = Pick<RequestServices, 'lapRepository' | 'clock'>

export type PublishLapInput = {
  accountId: AccountId
  lapId: string
}

export async function publishLap(services: PublishLapServices, input: PublishLapInput): Promise<Result<Lap, Refusal>> {
  const owned = await loadOwnedLap(services, input.lapId, input.accountId)
  if (!owned.ok) return owned

  const next = applyPublish(owned.value, isoNow(services))
  if (!next.ok) return next

  return saveLap(services, next.value, owned.value.state)
}
