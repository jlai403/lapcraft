import type { Policy } from '../config/limits'
import type { AccountRepository } from '../domain/account/ports'
import type { CommunityQuery } from '../domain/community/board'
import type { Clock } from '../domain/core/clock'
import type { IdGen } from '../domain/core/ids'
import type { ClipStore, LapRepository, ObjectStore } from '../domain/community/ports'
import type { AuditLog } from '../domain/moderation/audit'
import type { AdminQueries, AdminRepository } from '../domain/moderation/ports'

export type RequestServices = {
  accountRepository: AccountRepository
  lapRepository: LapRepository
  communityQuery: CommunityQuery
  objectStore: ObjectStore
  clipStore: ClipStore
  adminRepository: AdminRepository
  adminQueries: AdminQueries
  auditLog: AuditLog
  clock: Clock
  idGenerator: IdGen
  policy: Policy
}
