import type { Policy } from '../config/limits'
import type { AccountRepository } from '../domain/account/ports'
import type { Clock } from '../domain/core/clock'
import type { IdGen } from '../domain/core/ids'
import type { LapRepository, ObjectStore } from '../domain/community/ports'

/** What every use case is handed. Built once per request by the composition root. */
export type Deps = {
  account: AccountRepository
  laps: LapRepository
  objects: ObjectStore
  clock: Clock
  ids: IdGen
  policy: Policy
}
