import type { Deps } from '../application/ports'
import { DEFAULT_POLICY } from '../config/limits'
import type { Env } from '../config/env'
import { d1AccountRepository } from '../persistence/d1/account-repository'
import { d1CommunityQuery } from '../persistence/d1/community-query'
import { d1LapRepository } from '../persistence/d1/lap-repository'
import { r2ClipStore } from '../persistence/r2/clip-store'
import { r2ObjectStore } from '../persistence/r2/object-store'

/** The only place adapters meet ports. */
export function createContainer(bindings: Env['Bindings']): Deps {
  return {
    account: d1AccountRepository(bindings.DB),
    laps: d1LapRepository(bindings.DB),
    community: d1CommunityQuery(bindings.DB),
    objects: r2ObjectStore(bindings.OBJECTS),
    clips: r2ClipStore(bindings.OBJECTS),
    clock: { nowMs: () => Date.now() },
    ids: { newId: () => crypto.randomUUID() },
    policy: DEFAULT_POLICY,
  }
}
