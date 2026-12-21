import { applyD1Migrations, env } from 'cloudflare:test'
import { beforeAll, beforeEach, describe, expect, it } from 'vitest'
import { appendAudit } from '../../src/application/record-audit'
import type { Env } from '../../src/config/env'
import { accountId } from '../../src/domain/core/account'
import { d1AdminRepository, d1AuditLog } from '../../src/persistence/d1/admin-repository'

const bindings = env as unknown as Env['Bindings'] & {
  TEST_MIGRATIONS: Array<{ name: string; queries: string[] }>
}

const owner = accountId('mod-owner')!
const target = accountId('mod-target')!
const admin = accountId('mod-admin')!
const now = '2026-12-21T00:00:00.000Z'

type AuditRow = {
  id: string
  lap_id: string | null
  account_id: string | null
  actor_account_id: string | null
  type: string
  detail: string | null
  at: string
}

async function tableColumns(table: string): Promise<string[]> {
  const { results } = await bindings.DB.prepare(`pragma table_info(${table})`).all<{ name: string }>()
  return (results ?? []).map((row) => row.name)
}

async function insertUser(id: string, email: string): Promise<void> {
  await bindings.DB.prepare(
    'insert into user (id, name, email, emailVerified, createdAt, updatedAt) values (?, ?, ?, 0, ?, ?)',
  )
    .bind(id, id, email, now, now)
    .run()
}

describe('moderation persistence', () => {
  beforeAll(async () => {
    await applyD1Migrations(bindings.DB, bindings.TEST_MIGRATIONS)
    await insertUser(owner, 'mod-owner@example.com')
    await insertUser(target, 'mod-target@example.com')
    await insertUser(admin, 'mod-admin@example.com')
  })

  beforeEach(async () => {
    await bindings.DB.batch([
      bindings.DB.prepare('delete from audit_log'),
      bindings.DB.prepare('delete from account_admin'),
      bindings.DB.prepare('delete from account_suspension'),
      bindings.DB.prepare('delete from session'),
    ])
  })

  it('creates the moderation tables with the expected columns', async () => {
    expect(await tableColumns('audit_log')).toEqual([
      'id',
      'lap_id',
      'account_id',
      'actor_account_id',
      'type',
      'detail',
      'at',
    ])
    expect(await tableColumns('account_admin')).toEqual(['account_id', 'granted_at', 'granted_by'])
    expect(await tableColumns('account_suspension')).toEqual([
      'account_id',
      'reason',
      'suspended_at',
      'suspended_by',
    ])
    const old = await bindings.DB.prepare("select name from sqlite_master where type = 'table' and name = 'lap_audit'")
      .first()
    expect(old).toBeNull()
  })

  it('grants admin once and returns false on repeat', async () => {
    const repo = d1AdminRepository(bindings.DB)

    expect(await repo.grantAdmin(owner, now, admin)).toBe(true)
    expect(await repo.grantAdmin(owner, now, admin)).toBe(false)
    expect(await repo.isAdmin(owner)).toBe(true)
    expect(await repo.isAdmin(target)).toBe(false)

    const row = await bindings.DB.prepare('select granted_at, granted_by from account_admin where account_id = ?')
      .bind(owner)
      .first<{ granted_at: string; granted_by: string | null }>()
    expect(row).toEqual({ granted_at: now, granted_by: admin })
  })

  it('finds accounts by email and checks existence', async () => {
    const repo = d1AdminRepository(bindings.DB)

    expect(await repo.findAccountByEmail('MOD-OWNER@example.com')).toBe(owner)
    expect(await repo.findAccountByEmail('missing@example.com')).toBeNull()
    expect(await repo.accountExists(target)).toBe(true)
    expect(await repo.accountExists(accountId('missing')!)).toBe(false)
  })

  it('excludes suspended admins from the active count', async () => {
    const repo = d1AdminRepository(bindings.DB)
    await repo.grantAdmin(owner, now, admin)
    await repo.grantAdmin(target, now, admin)
    expect(await repo.activeAdminCount()).toBe(2)

    await repo.suspend(target, 'cheating', now, admin)
    expect(await repo.activeAdminCount()).toBe(1)

    await repo.unsuspend(target)
    expect(await repo.activeAdminCount()).toBe(2)
  })

  it('upserts a suspension and removes it on unsuspend', async () => {
    const repo = d1AdminRepository(bindings.DB)
    expect(await repo.suspension(owner)).toBeNull()
    expect(await repo.isSuspended(owner)).toBe(false)

    await repo.suspend(owner, 'first', '2026-12-21T00:00:00.000Z', admin)
    await repo.suspend(owner, 'second', '2026-12-21T01:00:00.000Z', target)

    expect(await repo.isSuspended(owner)).toBe(true)
    expect(await repo.suspension(owner)).toEqual({
      accountId: owner,
      reason: 'second',
      suspendedAt: '2026-12-21T01:00:00.000Z',
      suspendedById: target,
    })

    await repo.unsuspend(owner)
    expect(await repo.isSuspended(owner)).toBe(false)
    expect(await repo.suspension(owner)).toBeNull()
  })

  it('deletes only the target account sessions', async () => {
    const statement = bindings.DB.prepare(
      'insert into session (id, expiresAt, token, createdAt, updatedAt, userId) values (?, ?, ?, ?, ?, ?)',
    )
    await bindings.DB.batch([
      statement.bind('session-owner', now, 'token-owner', now, now, owner),
      statement.bind('session-target', now, 'token-target', now, now, target),
    ])

    await d1AdminRepository(bindings.DB).revokeSessions(owner)

    const { results } = await bindings.DB.prepare('select id from session order by id').all<{ id: string }>()
    expect(results).toEqual([{ id: 'session-target' }])
  })

  it('stores audit detail as JSON and appends with the injected clock and id generator', async () => {
    const auditLog = d1AuditLog(bindings.DB)
    await auditLog.append({
      id: 'audit-direct',
      lapId: 'lap-1',
      accountId: owner,
      actorAccountId: admin,
      type: 'reported',
      detail: { reason: 'spam', note: 'repeated' },
      at: '2026-12-21T00:00:00.000Z',
    })

    const direct = await bindings.DB.prepare('select * from audit_log where id = ?')
      .bind('audit-direct')
      .first<AuditRow>()
    expect(direct).toEqual({
      id: 'audit-direct',
      lap_id: 'lap-1',
      account_id: owner,
      actor_account_id: admin,
      type: 'reported',
      detail: '{"reason":"spam","note":"repeated"}',
      at: '2026-12-21T00:00:00.000Z',
    })

    const fixedNow = Date.parse('2026-12-21T12:34:56.789Z')
    await appendAudit(
      {
        auditLog,
        clock: { nowMs: () => fixedNow },
        idGenerator: { newId: () => 'audit-generated' },
      },
      {
        lapId: 'lap-2',
        accountId: target,
        actorAccountId: null,
        type: 'taken_down',
        detail: { reason: 'unsafe clip' },
      },
    )

    const generated = await bindings.DB.prepare('select * from audit_log where id = ?')
      .bind('audit-generated')
      .first<AuditRow>()
    expect(generated).toEqual({
      id: 'audit-generated',
      lap_id: 'lap-2',
      account_id: target,
      actor_account_id: null,
      type: 'taken_down',
      detail: '{"reason":"unsafe clip"}',
      at: '2026-12-21T12:34:56.789Z',
    })
  })
})
