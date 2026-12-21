import type { AuditEntry, AuditLog } from '../../domain/moderation/audit'
import type { AdminRepository, Suspension } from '../../domain/moderation/ports'
import { accountId } from '../../domain/core/account'

type AccountRow = { id: string }
type SuspensionRow = {
  account_id: string
  reason: string
  suspended_at: string
  suspended_by: string | null
}

function toSuspension(row: SuspensionRow): Suspension | null {
  const id = accountId(row.account_id)
  if (id === null) return null
  return {
    accountId: id,
    reason: row.reason,
    suspendedAt: row.suspended_at,
    suspendedById: row.suspended_by === null ? null : accountId(row.suspended_by),
  }
}

export function d1AdminRepository(db: D1Database): AdminRepository {
  return {
    async isAdmin(accountIdValue) {
      const row = await db
        .prepare('select 1 as found from account_admin where account_id = ?')
        .bind(accountIdValue)
        .first<{ found: number }>()
      return row !== null
    },

    async isSuspended(accountIdValue) {
      const row = await db
        .prepare('select 1 as found from account_suspension where account_id = ?')
        .bind(accountIdValue)
        .first<{ found: number }>()
      return row !== null
    },

    async suspension(accountIdValue) {
      const row = await db
        .prepare(
          'select account_id, reason, suspended_at, suspended_by from account_suspension where account_id = ?',
        )
        .bind(accountIdValue)
        .first<SuspensionRow>()
      return row === null ? null : toSuspension(row)
    },

    async findAccountByEmail(email) {
      const row = await db
        .prepare('select id from user where lower(email) = lower(?)')
        .bind(email)
        .first<AccountRow>()
      return row === null ? null : accountId(row.id)
    },

    async accountExists(accountIdValue) {
      const row = await db
        .prepare('select 1 as found from user where id = ?')
        .bind(accountIdValue)
        .first<{ found: number }>()
      return row !== null
    },

    async activeAdminCount() {
      const row = await db
        .prepare(
          `select count(*) as total from account_admin a
           where not exists (select 1 from account_suspension s where s.account_id = a.account_id)`,
        )
        .first<{ total: number }>()
      return row?.total ?? 0
    },

    async grantAdmin(accountIdValue, grantedAt, grantedBy) {
      const result = await db
        .prepare('insert or ignore into account_admin (account_id, granted_at, granted_by) values (?, ?, ?)')
        .bind(accountIdValue, grantedAt, grantedBy)
        .run()
      return result.meta.changes === 1
    },

    async revokeAdmin(accountIdValue) {
      await db.prepare('delete from account_admin where account_id = ?').bind(accountIdValue).run()
    },

    async suspend(accountIdValue, reason, suspendedAt, suspendedBy) {
      await db
        .prepare(
          `insert into account_suspension (account_id, reason, suspended_at, suspended_by)
           values (?, ?, ?, ?)
           on conflict(account_id) do update set reason = excluded.reason,
             suspended_at = excluded.suspended_at, suspended_by = excluded.suspended_by`,
        )
        .bind(accountIdValue, reason, suspendedAt, suspendedBy)
        .run()
    },

    async unsuspend(accountIdValue) {
      await db.prepare('delete from account_suspension where account_id = ?').bind(accountIdValue).run()
    },

    async revokeSessions(accountIdValue) {
      await db.prepare('delete from session where userId = ?').bind(accountIdValue).run()
    },
  }
}

export function d1AuditLog(db: D1Database): AuditLog {
  return {
    async append(entry: AuditEntry) {
      await db
        .prepare(
          `insert into audit_log (id, lap_id, account_id, actor_account_id, type, detail, at)
           values (?, ?, ?, ?, ?, ?, ?)`,
        )
        .bind(
          entry.id,
          entry.lapId,
          entry.accountId,
          entry.actorAccountId,
          entry.type,
          entry.detail === null ? null : JSON.stringify(entry.detail),
          entry.at,
        )
        .run()
    },
  }
}
