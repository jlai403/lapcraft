import { Hono, type Context, type MiddlewareHandler } from 'hono'
import {
  getAdminAccount,
  getAdminLap,
  getAdminLapClip,
  getAdminLapTelemetry,
  getAdminOverview,
  listAdminRows,
  searchAdminAccounts,
  searchAdminAudit,
  searchAdminLaps,
} from '../../application/admin-queries'
import { grantAdmin, revokeAdmin } from '../../application/manage-admins'
import { suspendAccount, unsuspendAccount } from '../../application/moderate-account'
import { restoreLap, takeDownLap } from '../../application/moderate-lap'
import { isLapId } from '../../domain/community/values'
import { accountId, type AccountId } from '../../domain/core/account'
import type { AdminRepository } from '../../domain/moderation/ports'
import {
  adminAccountDetailDto,
  adminAccountSummaryDto,
  adminCursorDto,
  adminLapDetailDto,
  adminLapSummaryDto,
  adminOverviewDto,
  adminRowDto,
  auditEntryDto,
} from '../admin-dto'
import type { AppEnv } from '../context'
import { problem } from '../problem'
import { fieldIssues, grantAdminSchema, noteSchema, takeDownSchema } from '../schemas'

export function requireAdmin(
  adminRepository: Pick<AdminRepository, 'isAdmin'>,
): MiddlewareHandler<AppEnv> {
  return async (c, next) => {
    const account = c.get('account')
    if (account === undefined) return problem({ code: 'unauthorized' })
    if (!(await adminRepository.isAdmin(account.id))) return problem({ code: 'not_found' })
    await next()
  }
}

function accountOf(c: Context<AppEnv>): AccountId | null {
  return c.get('account')?.id ?? null
}

async function bodyOf(c: Context<AppEnv>): Promise<{ ok: true; value: unknown } | { ok: false }> {
  try {
    return { ok: true, value: await c.req.json() }
  } catch {
    return { ok: false }
  }
}

function invalidJson() {
  return problem({ code: 'invalid_request', fields: [{ field: 'body', code: 'invalid_json' }] })
}

function okNoStore(c: Context<AppEnv>) {
  c.header('Cache-Control', 'no-store')
  return c.json({ ok: true })
}

function noContent(c: Context<AppEnv>) {
  c.header('Cache-Control', 'no-store')
  return c.body(null, 204)
}

export function adminRoutes(): Hono<AppEnv> {
  const app = new Hono<AppEnv>()

  app.get('/overview', async (c) => {
    const overview = await getAdminOverview(c.get('services'))
    c.header('Cache-Control', 'no-store')
    return c.json(adminOverviewDto(overview))
  })

  app.get('/laps', async (c) => {
    const result = await searchAdminLaps(c.get('services'), {
      q: c.req.query('q'),
      state: c.req.query('state'),
      cursor: c.req.query('cursor'),
      limit: c.req.query('limit'),
    })
    if (!result.ok) return problem(result.error)
    c.header('Cache-Control', 'no-store')
    return c.json({
      laps: result.value.laps.map(adminLapSummaryDto),
      next: adminCursorDto(result.value.next),
    })
  })

  app.get('/laps/:id/telemetry', async (c) => {
    const id = c.req.param('id')
    if (!isLapId(id)) return problem({ code: 'not_found' })
    const result = await getAdminLapTelemetry(c.get('services'), id)
    if (!result.ok) return problem(result.error)
    return new Response(result.value.bytes, {
      headers: {
        'Content-Type': 'application/octet-stream',
        'Cache-Control': 'no-store',
        ETag: `"${result.value.sha256}"`,
      },
    })
  })

  app.get('/laps/:id/clip', async (c) => {
    const id = c.req.param('id')
    if (!isLapId(id)) return problem({ code: 'not_found' })
    const result = await getAdminLapClip(c.get('services'), id)
    if (!result.ok) return problem(result.error)
    return new Response(result.value.body, {
      headers: {
        'Content-Type': 'video/mp4',
        'Content-Length': String(result.value.bytes),
        'Cache-Control': 'no-store',
      },
    })
  })

  app.get('/laps/:id', async (c) => {
    const id = c.req.param('id')
    if (!isLapId(id)) return problem({ code: 'not_found' })
    const result = await getAdminLap(c.get('services'), id)
    if (!result.ok) return problem(result.error)
    c.header('Cache-Control', 'no-store')
    return c.json(adminLapDetailDto(result.value))
  })

  app.get('/accounts', async (c) => {
    const result = await searchAdminAccounts(c.get('services'), {
      q: c.req.query('q'),
      cursor: c.req.query('cursor'),
      limit: c.req.query('limit'),
    })
    if (!result.ok) return problem(result.error)
    c.header('Cache-Control', 'no-store')
    return c.json({
      accounts: result.value.accounts.map(adminAccountSummaryDto),
      next: adminCursorDto(result.value.next),
    })
  })

  app.get('/accounts/:id', async (c) => {
    const id = accountId(c.req.param('id'))
    if (id === null) return problem({ code: 'not_found' })
    const result = await getAdminAccount(c.get('services'), id)
    if (!result.ok) return problem(result.error)
    c.header('Cache-Control', 'no-store')
    return c.json(adminAccountDetailDto(result.value))
  })

  app.get('/admins', async (c) => {
    const rows = await listAdminRows(c.get('services'))
    c.header('Cache-Control', 'no-store')
    return c.json({ admins: rows.map(adminRowDto) })
  })

  app.get('/audit', async (c) => {
    const result = await searchAdminAudit(c.get('services'), {
      type: c.req.query('type'),
      actor: c.req.query('actor'),
      account: c.req.query('account'),
      lap: c.req.query('lap'),
      cursor: c.req.query('cursor'),
      limit: c.req.query('limit'),
    })
    if (!result.ok) return problem(result.error)
    c.header('Cache-Control', 'no-store')
    return c.json({
      entries: result.value.entries.map(auditEntryDto),
      next: adminCursorDto(result.value.next),
    })
  })

  app.post('/laps/:id/take-down', async (c) => {
    const adminId = accountOf(c)
    if (adminId === null) return problem({ code: 'unauthorized' })

    const body = await bodyOf(c)
    if (!body.ok) return invalidJson()

    const parsed = takeDownSchema.safeParse(body.value)
    if (!parsed.success) return problem({ code: 'invalid_request', fields: fieldIssues(parsed.error) })

    const result = await takeDownLap(c.get('services'), {
      adminId,
      lapId: c.req.param('id'),
      reason: parsed.data.reason,
    })
    if (!result.ok) return problem(result.error)
    return okNoStore(c)
  })

  app.post('/laps/:id/restore', async (c) => {
    const adminId = accountOf(c)
    if (adminId === null) return problem({ code: 'unauthorized' })

    const body = await bodyOf(c)
    if (!body.ok) return invalidJson()

    const parsed = noteSchema.safeParse(body.value)
    if (!parsed.success) return problem({ code: 'invalid_request', fields: fieldIssues(parsed.error) })

    const result = await restoreLap(c.get('services'), {
      adminId,
      lapId: c.req.param('id'),
      note: parsed.data.note,
    })
    if (!result.ok) return problem(result.error)
    return okNoStore(c)
  })

  app.post('/accounts/:id/suspend', async (c) => {
    const adminId = accountOf(c)
    if (adminId === null) return problem({ code: 'unauthorized' })

    const body = await bodyOf(c)
    if (!body.ok) return invalidJson()

    const parsed = takeDownSchema.safeParse(body.value)
    if (!parsed.success) return problem({ code: 'invalid_request', fields: fieldIssues(parsed.error) })

    const targetId = accountId(c.req.param('id'))
    if (targetId === null) return problem({ code: 'not_found' })

    const result = await suspendAccount(c.get('services'), {
      adminId,
      accountId: targetId,
      reason: parsed.data.reason,
    })
    if (!result.ok) return problem(result.error)
    return okNoStore(c)
  })

  app.post('/accounts/:id/unsuspend', async (c) => {
    const adminId = accountOf(c)
    if (adminId === null) return problem({ code: 'unauthorized' })

    const body = await bodyOf(c)
    if (!body.ok) return invalidJson()

    const parsed = noteSchema.safeParse(body.value)
    if (!parsed.success) return problem({ code: 'invalid_request', fields: fieldIssues(parsed.error) })

    const targetId = accountId(c.req.param('id'))
    if (targetId === null) return problem({ code: 'not_found' })

    const result = await unsuspendAccount(c.get('services'), {
      adminId,
      accountId: targetId,
      note: parsed.data.note,
    })
    if (!result.ok) return problem(result.error)
    return okNoStore(c)
  })

  app.post('/admins', async (c) => {
    const adminId = accountOf(c)
    if (adminId === null) return problem({ code: 'unauthorized' })

    const body = await bodyOf(c)
    if (!body.ok) return invalidJson()

    const parsed = grantAdminSchema.safeParse(body.value)
    if (!parsed.success) return problem({ code: 'invalid_request', fields: fieldIssues(parsed.error) })

    const result = await grantAdmin(c.get('services'), {
      adminId,
      email: parsed.data.email,
    })
    if (!result.ok) return problem(result.error)
    return okNoStore(c)
  })

  app.delete('/admins/:accountId', async (c) => {
    const adminId = accountOf(c)
    if (adminId === null) return problem({ code: 'unauthorized' })

    const targetId = accountId(c.req.param('accountId'))
    if (targetId === null) return problem({ code: 'not_found' })

    const result = await revokeAdmin(c.get('services'), { adminId, accountId: targetId })
    if (!result.ok) return problem(result.error)
    return noContent(c)
  })

  return app
}
