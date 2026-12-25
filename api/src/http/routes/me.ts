import { Hono, type Context } from 'hono'
import {
  getAccountProfile,
  getAccountSettings,
  updateAccountProfile,
  updateAccountSettings,
} from '../../application/account'
import { listOwnLaps } from '../../application/own-laps'
import type { OwnLapCursor } from '../../domain/community/board'
import type { AccountId } from '../../domain/core/account'
import type { AppEnv } from '../context'
import { boardLapDto } from '../dto'
import { problem } from '../problem'
import { fieldIssues, psnSchema, settingsSchema } from '../schemas'

const ID = /^[A-Za-z0-9_-]{1,64}$/
const ISO_TIMESTAMP = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,9})?Z$/

function isTimestamp(value: string): boolean {
  if (!ISO_TIMESTAMP.test(value)) return false
  const parsed = Date.parse(value)
  if (Number.isNaN(parsed)) return false
  return new Date(parsed).toISOString().slice(0, 19) === value.slice(0, 19)
}

function limitOf(raw: string | undefined): number | undefined | null {
  if (raw === undefined || raw === '') return undefined
  const value = Number(raw)
  return Number.isSafeInteger(value) && value >= 1 && value <= 50 ? value : null
}

function cursorOf(raw: string | undefined): OwnLapCursor | null | undefined {
  if (raw === undefined || raw === '') return null
  const parts = raw.split('~')
  if (parts.length !== 2) return undefined
  const [publishedAt, id] = parts
  if (
    publishedAt === undefined ||
    id === undefined ||
    !isTimestamp(publishedAt) ||
    !ID.test(id)
  ) {
    return undefined
  }
  return { publishedAt, id }
}

function accountOf(c: Context<AppEnv>): AccountId | null {
  return c.get('account')?.id ?? null
}

function emailOf(c: Context<AppEnv>): string {
  return c.get('account')?.email ?? ''
}

async function bodyOf(c: Context<AppEnv>): Promise<{ ok: true; value: unknown } | { ok: false }> {
  try {
    return { ok: true, value: await c.req.json() }
  } catch {
    return { ok: false }
  }
}

export function meRoutes(): Hono<AppEnv> {
  const app = new Hono<AppEnv>()

  app.get('/', async (c) => {
    const account = accountOf(c)
    if (account === null) return problem({ code: 'unauthorized' })

    const profile = await getAccountProfile(c.get('services'), account)
    c.header('Cache-Control', 'no-store')
    return c.json({ id: account, email: emailOf(c), psn: profile.psn })
  })

  app.put('/', async (c) => {
    const account = accountOf(c)
    if (account === null) return problem({ code: 'unauthorized' })

    const body = await bodyOf(c)
    if (!body.ok) return problem({ code: 'invalid_request', fields: [{ field: 'body', code: 'invalid_json' }] })

    const parsed = psnSchema.safeParse(body.value)
    if (!parsed.success) return problem({ code: 'invalid_request', fields: fieldIssues(parsed.error) })

    const result = await updateAccountProfile(c.get('services'), { accountId: account, psn: parsed.data.psn })
    if (!result.ok) return problem(result.error)

    c.header('Cache-Control', 'no-store')
    return c.json({ id: account, email: emailOf(c), psn: result.value.psn })
  })

  app.get('/laps', async (c) => {
    const account = accountOf(c)
    if (account === null) return problem({ code: 'unauthorized' })

    const limit = limitOf(c.req.query('limit'))
    if (limit === null) {
      return problem({ code: 'invalid_request', fields: [{ field: 'limit', code: 'invalid' }] })
    }

    const after = cursorOf(c.req.query('cursor'))
    if (after === undefined) {
      return problem({ code: 'invalid_request', fields: [{ field: 'cursor', code: 'invalid' }] })
    }

    const page = await listOwnLaps(c.get('services'), { accountId: account, after, limit })

    c.header('Cache-Control', 'no-store')
    return c.json({
      laps: page.rows.map(boardLapDto),
      next: page.next === null ? null : `${page.next.publishedAt}~${page.next.id}`,
    })
  })

  app.get('/settings', async (c) => {
    const account = accountOf(c)
    if (account === null) return problem({ code: 'unauthorized' })

    c.header('Cache-Control', 'no-store')
    return c.json({ settings: await getAccountSettings(c.get('services'), account) })
  })

  app.put('/settings', async (c) => {
    const account = accountOf(c)
    if (account === null) return problem({ code: 'unauthorized' })

    const body = await bodyOf(c)
    if (!body.ok) return problem({ code: 'invalid_request', fields: [{ field: 'body', code: 'invalid_json' }] })

    const parsed = settingsSchema.safeParse(body.value)
    if (!parsed.success) return problem({ code: 'invalid_request', fields: fieldIssues(parsed.error) })

    const result = await updateAccountSettings(c.get('services'), {
      accountId: account,
      settings: parsed.data.settings,
    })
    if (!result.ok) return problem(result.error)

    c.header('Cache-Control', 'no-store')
    return c.json({ settings: result.value })
  })

  return app
}
