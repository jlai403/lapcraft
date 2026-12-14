import type { AccountRepository } from '../domain/account/ports'
import type { Clock } from '../domain/core/clock'

/** What every use case is handed. Built once per request by the composition root. */
export type Deps = {
  account: AccountRepository
  clock: Clock
}
