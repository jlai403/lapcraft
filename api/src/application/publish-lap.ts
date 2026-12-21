import type { AccountId } from '../domain/core/account'
import type { Result } from '../domain/core/result'
import { publish as applyPublish, type Lap } from '../domain/community/lap'
import type { Refusal } from '../domain/refusal'
import { loadOwnedLap } from './load-lap'
import { appendAudit } from './record-audit'
import { saveLap } from './save-lap'
import { isoNow } from './time'
import type { RequestServices } from './ports'

type PublishLapServices = Pick<RequestServices, 'lapRepository' | 'clock' | 'auditLog' | 'idGenerator'>

export type PublishLapInput = {
  accountId: AccountId
  lapId: string
}

export async function publishLap(services: PublishLapServices, input: PublishLapInput): Promise<Result<Lap, Refusal>> {
  const owned = await loadOwnedLap(services, input.lapId, input.accountId)
  if (!owned.ok) return owned

  const next = applyPublish(owned.value, isoNow(services))
  if (!next.ok) return next

  const saved = await saveLap(services, next.value, owned.value.state)
  if (!saved.ok) return saved

  await appendAudit(services, {
    lapId: saved.value.id,
    accountId: saved.value.ownerId,
    actorAccountId: input.accountId,
    type: 'published',
    detail: null,
  })
  return saved
}
