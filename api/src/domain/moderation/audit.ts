import type { AccountId } from '../core/account'

export type AuditType =
  | 'published'
  | 'unpublished'
  | 'flagged'
  | 'taken_down'
  | 'restored'
  | 'reported'
  | 'suspended'
  | 'unsuspended'
  | 'admin_granted'
  | 'admin_revoked'

export type AuditDetail = {
  reason?: string
  note?: string
}

export type AuditEntry = {
  id: string
  lapId: string | null
  accountId: AccountId | null
  actorAccountId: AccountId | null
  type: AuditType
  detail: AuditDetail | null
  at: string
}

export type AuditLog = {
  append(entry: AuditEntry): Promise<void>
}
