import type { AccountRepository } from '../domain/account/ports'
import type { Clock } from '../domain/core/clock'

export type Deps = {
  account: AccountRepository
  clock: Clock
}
