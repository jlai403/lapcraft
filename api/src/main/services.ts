import type { RequestServices } from '../application/ports'
import { DEFAULT_POLICY } from '../config/limits'
import type { Env } from '../config/env'
import { d1AccountRepository } from '../persistence/d1/account-repository'
import { d1AdminQueries } from '../persistence/d1/admin-queries'
import { d1AdminRepository, d1AuditLog } from '../persistence/d1/admin-repository'
import { d1CommunityQuery } from '../persistence/d1/community-query'
import { d1LapRepository } from '../persistence/d1/lap-repository'
import { r2ClipStore } from '../persistence/r2/clip-store'
import { r2ObjectStore } from '../persistence/r2/object-store'

export function createRequestServices(bindings: Env['Bindings']): RequestServices {
  return {
    accountRepository: d1AccountRepository(bindings.DB),
    lapRepository: d1LapRepository(bindings.DB),
    communityQuery: d1CommunityQuery(bindings.DB),
    objectStore: r2ObjectStore(bindings.OBJECTS),
    clipStore: r2ClipStore(bindings.OBJECTS),
    adminRepository: d1AdminRepository(bindings.DB),
    adminQueries: d1AdminQueries(bindings.DB),
    auditLog: d1AuditLog(bindings.DB),
    clock: { nowMs: () => Date.now() },
    idGenerator: { newId: () => crypto.randomUUID() },
    policy: DEFAULT_POLICY,
  }
}
