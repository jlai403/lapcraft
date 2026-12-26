import { applyD1Migrations, env } from 'cloudflare:test'
import { beforeAll, beforeEach, describe, expect, it } from 'vitest'
import { appendAudit } from '../../src/application/record-audit'
import type { Env } from '../../src/config/env'
import { accountId, type AccountId } from '../../src/domain/core/account'
import { createApp } from '../../src/main/app'
import { d1AdminRepository, d1AuditLog } from '../../src/persistence/d1/admin-repository'
import { auditSql, grantAdminSql, revokeAdminSql } from '../../tools/admin-sql'

const bindings = env as unknown as Env['Bindings'] & {
  TEST_MIGRATIONS: Array<{ name: string; queries: string[] }>
  TEST_LAP_B64: string
}

const START_TICK = 92_341_166_266_699
const END_TICK = 92_437_097_348_309
const LAP_TIME = 95_842

const owner = accountId('mod-owner')!
const target = accountId('mod-target')!
const admin = accountId('mod-admin')!
const now = '2026-12-21T00:00:00.000Z'
const app = createApp()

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

function lapBytes(): Uint8Array {
  const binary = atob(bindings.TEST_LAP_B64)
  const bytes = new Uint8Array(binary.length)
  for (let index = 0; index < binary.length; index += 1) bytes[index] = binary.charCodeAt(index)
  return bytes
}

async function call(path: string, init: RequestInit = {}, token?: string): Promise<Response> {
  const headers = new Headers(init.headers)
  if (token !== undefined) headers.set('Authorization', `Bearer ${token}`)
  return app.request(path, { ...init, headers }, bindings)
}

async function post(path: string, body: unknown, token?: string): Promise<Response> {
  return call(path, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) }, token)
}

async function createSession(account: AccountId): Promise<string> {
  const token = `token-${crypto.randomUUID()}`
  await bindings.DB.prepare(
    'insert into session (id, expiresAt, token, createdAt, updatedAt, userId) values (?, ?, ?, ?, ?, ?)',
  )
    .bind(`session-${crypto.randomUUID()}`, '2030-01-01T00:00:00.000Z', token, now, now, account)
    .run()
  return token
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

  it('suspends once and removes the suspension on unsuspend', async () => {
    const repo = d1AdminRepository(bindings.DB)
    expect(await repo.suspension(owner)).toBeNull()
    expect(await repo.isSuspended(owner)).toBe(false)
    expect(await repo.suspend(owner, 'first', '2026-12-21T00:00:00.000Z', admin)).toBe('suspended')
    expect(await repo.suspend(owner, 'second', '2026-12-21T01:00:00.000Z', target)).toBe('unchanged')

    expect(await repo.isSuspended(owner)).toBe(true)
    expect(await repo.suspension(owner)).toEqual({
      accountId: owner,
      reason: 'first',
      suspendedAt: '2026-12-21T00:00:00.000Z',
      suspendedById: admin,
    })

    expect(await repo.unsuspend(owner)).toBe('unsuspended')
    expect(await repo.isSuspended(owner)).toBe(false)
    expect(await repo.suspension(owner)).toBeNull()
    expect(await repo.unsuspend(owner)).toBe('unchanged')
    expect(await repo.unsuspend(accountId('missing-account')!)).toBe('missing')
    expect(await repo.suspend(accountId('missing-account')!, 'missing', now, admin)).toBe('missing')
  })

  it('refuses revoking the last active admin and allows suspended admins to be revoked', async () => {
    const repo = d1AdminRepository(bindings.DB)

    expect(await repo.revokeAdmin(owner)).toBe('not_admin')

    expect(await repo.grantAdmin(owner, now, admin)).toBe(true)
    expect(await repo.revokeAdmin(owner)).toBe('last_admin')
    expect(await repo.isAdmin(owner)).toBe(true)

    await bindings.DB.prepare('delete from account_admin').run()
    expect(await repo.suspend(owner, 'inactive', now, admin)).toBe('suspended')
    expect(await repo.grantAdmin(owner, now, admin)).toBe(true)
    expect(await repo.activeAdminCount()).toBe(0)
    expect(await repo.revokeAdmin(owner)).toBe('revoked')
    expect(await repo.isAdmin(owner)).toBe(false)
  })

  it('revokes only one of two active admins under a concurrent race', async () => {
    const repo = d1AdminRepository(bindings.DB)
    await repo.grantAdmin(owner, now, admin)
    await repo.grantAdmin(target, now, admin)

    const outcomes = await Promise.all([repo.revokeAdmin(owner), repo.revokeAdmin(target)])

    expect(outcomes.sort()).toEqual(['last_admin', 'revoked'])
    expect(await repo.activeAdminCount()).toBe(1)
  })

  it('refuses suspending the last active admin and allows suspending an admin beside another active admin', async () => {
    const repo = d1AdminRepository(bindings.DB)
    await repo.grantAdmin(owner, now, admin)
    expect(await repo.suspend(owner, 'only', now, admin)).toBe('last_admin')
    expect(await repo.isSuspended(owner)).toBe(false)

    await repo.grantAdmin(target, now, admin)
    expect(await repo.suspend(owner, 'allowed', now, admin)).toBe('suspended')
    expect(await repo.suspend(target, 'last', now, admin)).toBe('last_admin')
    expect(await repo.isSuspended(target)).toBe(false)

    expect(await repo.unsuspend(owner)).toBe('unsuspended')
    expect(await repo.suspend(target, 'now allowed', now, admin)).toBe('suspended')
  })

  it('runs the CLI grant and revoke SQL atomically against D1', async () => {
    const runReturning = async (sql: string): Promise<string[]> => {
      const result = await bindings.DB.prepare(sql).all<{ account_id: string }>()
      return (result.results ?? []).map((row) => row.account_id)
    }

    expect(await runReturning(grantAdminSql(owner, now))).toEqual([owner])
    expect(await runReturning(grantAdminSql(owner, '2026-12-21T05:00:00.000Z'))).toEqual([])
    const granted = await bindings.DB.prepare(
      'select granted_at, granted_by from account_admin where account_id = ?',
    )
      .bind(owner)
      .first<{ granted_at: string; granted_by: string | null }>()
    expect(granted).toEqual({ granted_at: now, granted_by: null })

    expect(await runReturning(grantAdminSql(target, now))).toEqual([target])
    expect(await runReturning(revokeAdminSql(owner))).toEqual([owner])
    expect(await runReturning(revokeAdminSql(target))).toEqual([])
    expect(await d1AdminRepository(bindings.DB).isAdmin(target)).toBe(true)

    await bindings.DB.prepare(auditSql(target, 'admin_revoked', now)).run()
    const audit = await bindings.DB.prepare(
      "select account_id, actor_account_id, type, detail from audit_log where type = 'admin_revoked'",
    ).first<{ account_id: string; actor_account_id: string | null; type: string; detail: string | null }>()
    expect(audit).toEqual({ account_id: target, actor_account_id: null, type: 'admin_revoked', detail: null })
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

  it('revokes only one admin under concurrent CLI revoke statements', async () => {
    const repo = d1AdminRepository(bindings.DB)
    await repo.grantAdmin(owner, now, admin)
    await repo.grantAdmin(target, now, admin)

    const results = await Promise.all([
      bindings.DB.prepare(revokeAdminSql(owner)).all<{ account_id: string }>(),
      bindings.DB.prepare(revokeAdminSql(target)).all<{ account_id: string }>(),
    ])
    const revoked = results.flatMap((result) =>
      (result.results ?? []).map((row) => row.account_id),
    )
    expect(revoked).toHaveLength(1)

    const active = await bindings.DB.prepare(
      `select count(*) as total from account_admin a
       where not exists (select 1 from account_suspension s where s.account_id = a.account_id)`,
    ).first<{ total: number }>()
    expect(active?.total).toBe(1)
  })

  it('omits a taken-down lap from the owner own-laps list', async () => {
    const ownerToken = await createSession(owner)
    const adminToken = await createSession(admin)
    await bindings.DB.prepare(
      'insert into account_admin (account_id, granted_at, granted_by) values (?, ?, null)',
    )
      .bind(admin, now)
      .run()

    const id = `lap-${crypto.randomUUID()}`
    const created = await post(
      '/v1/laps',
      {
        id,
        capturedAt: '2026-12-11T20:00:00.000Z',
        lapTimeMs: LAP_TIME,
        sampleRateHz: 60,
        trackId: 'suzuka',
        trackLabel: 'Suzuka Circuit',
        carCode: 3529,
        carName: 'Dallara SF23 Super Formula / Toyota 23',
        driverPsnId: 'test_driver',
        tyre: 'RS',
        tcs: 0,
        brakeBalance: 0,
        event: null,
      },
      ownerToken,
    )
    expect(created.status).toBe(201)

    const uploaded = await call(
      `/v1/laps/${id}/telemetry?startTickNanos=${START_TICK}&endTickNanos=${END_TICK}`,
      { method: 'PUT', headers: { 'Content-Type': 'application/octet-stream' }, body: lapBytes() },
      ownerToken,
    )
    expect(uploaded.status).toBe(200)

    const published = await post(`/v1/laps/${id}/publish`, {}, ownerToken)
    expect(published.status).toBe(200)

    const before = (await (await call('/v1/me/laps', {}, ownerToken)).json()) as {
      laps: Array<{ id: string }>
    }
    expect(before.laps.map((lap) => lap.id)).toContain(id)

    const takenDown = await post(`/v1/admin/laps/${id}/take-down`, { reason: 'timer mismatch' }, adminToken)
    expect(takenDown.status).toBe(200)

    const after = (await (await call('/v1/me/laps', {}, ownerToken)).json()) as {
      laps: Array<{ id: string }>
    }
    expect(after.laps.map((lap) => lap.id)).not.toContain(id)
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
