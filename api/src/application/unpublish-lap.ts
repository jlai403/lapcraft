import type { AccountId } from '../domain/core/account'
import { ok, type Result } from '../domain/core/result'
import { deleteLap as applyDelete, tombstone, type Lap } from '../domain/community/lap'
import type { Refusal } from '../domain/refusal'
import { loadOwnedLap } from './load-lap'
import { appendAudit } from './record-audit'
import { saveLap } from './save-lap'
import { isoNow } from './time'
import type { RequestServices } from './ports'

type UnpublishLapServices = Pick<
  RequestServices,
  'lapRepository' | 'objectStore' | 'clipStore' | 'clock' | 'auditLog' | 'idGenerator'
>

export async function unpublishLap(
  services: UnpublishLapServices,
  input: { accountId: AccountId; lapId: string },
): Promise<Result<null, Refusal>> {
  const owned = await loadOwnedLap(services, input.lapId, input.accountId)
  if (!owned.ok) return owned
  const lap = owned.value

  const deleted = applyDelete(lap, isoNow(services))
  if (!deleted.ok) return deleted

  const savedDeleted = await saveLap(services, deleted.value, lap.state)
  if (!savedDeleted.ok) return savedDeleted

  if (lap.telemetry !== null) {
    await services.objectStore.delete(lap.telemetry.key)
  }

  if (lap.clip !== null) {
    await services.clipStore.delete(lap.clip.key)
  }

  const cleared = await saveLap(services, tombstone(deleted.value, isoNow(services)), 'deleted')
  if (!cleared.ok) return cleared

  await appendAudit(services, {
    lapId: lap.id,
    accountId: lap.ownerId,
    actorAccountId: input.accountId,
    type: 'unpublished',
    detail: null,
  })
  return ok(null)
}
