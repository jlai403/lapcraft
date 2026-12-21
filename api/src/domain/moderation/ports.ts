import type { AccountId } from '../core/account'
import type {
  AdminAccountDetail,
  AdminAccountPage,
  AdminAccountQuery,
  AdminAuditPage,
  AdminAuditQuery,
  AdminLapDetail,
  AdminLapPage,
  AdminLapQuery,
  AdminOverview,
  AdminRow,
} from './queries'

export type Suspension = {
  accountId: AccountId
  reason: string
  suspendedAt: string
  suspendedById: AccountId | null
}

export type AdminRepository = {
  isAdmin(accountId: AccountId): Promise<boolean>
  isSuspended(accountId: AccountId): Promise<boolean>
  suspension(accountId: AccountId): Promise<Suspension | null>
  findAccountByEmail(email: string): Promise<AccountId | null>
  accountExists(accountId: AccountId): Promise<boolean>
  activeAdminCount(): Promise<number>
  grantAdmin(accountId: AccountId, grantedAt: string, grantedBy: AccountId | null): Promise<boolean>
  revokeAdmin(accountId: AccountId): Promise<void>
  suspend(accountId: AccountId, reason: string, suspendedAt: string, suspendedBy: AccountId | null): Promise<void>
  unsuspend(accountId: AccountId): Promise<void>
  revokeSessions(accountId: AccountId): Promise<void>
}

export type AdminQueries = {
  overview(): Promise<AdminOverview>
  searchLaps(query: AdminLapQuery): Promise<AdminLapPage>
  lapDetail(id: string): Promise<AdminLapDetail | null>
  searchAccounts(query: AdminAccountQuery): Promise<AdminAccountPage>
  accountDetail(id: AccountId): Promise<AdminAccountDetail | null>
  listAdmins(): Promise<AdminRow[]>
  listAudit(query: AdminAuditQuery): Promise<AdminAuditPage>
}
