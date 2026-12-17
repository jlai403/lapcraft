import type { AccountId } from '../domain/core/account'
import { ok, type Result } from '../domain/core/result'
import { deleteLap as applyDelete, tombstone, type Lap } from '../domain/community/lap'
import type { Refusal } from '../domain/refusal'
import { isoNow, ownedLap, save } from './load'
import type { Deps } from './ports'

export async function unpublishLap(
  deps: Deps,
  input: { accountId: AccountId; lapId: string },
): Promise<Result<null, Refusal>> {
  const owned = await ownedLap(deps, input.lapId, input.accountId)
  if (!owned.ok) return owned
  const lap = owned.value

  const deleted = applyDelete(lap, isoNow(deps))
  if (!deleted.ok) return deleted

  const savedDeleted = await save(deps, deleted.value, lap.state)
  if (!savedDeleted.ok) return savedDeleted

  if (lap.telemetry !== null) {
    await deps.objectStore.delete(lap.telemetry.key)
  }

  if (lap.clip !== null) {
    await deps.clipStore.delete(lap.clip.key)
  }

  const cleared = await save(deps, tombstone(deleted.value, isoNow(deps)), 'deleted')
  if (!cleared.ok) return cleared

  return ok(null)
}
