import type { Deps } from '../application/ports'
import type { Env } from '../config/env'
import { d1AccountRepository } from '../persistence/d1/account-repository'

/** The only place adapters meet ports. */
export function createContainer(bindings: Env['Bindings']): Deps {
  return {
    account: d1AccountRepository(bindings.DB),
    clock: { nowMs: () => Date.now() },
  }
}
