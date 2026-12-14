import { Hono, type Context } from 'hono'
import type { Deps } from '../../application/ports'
import {
  accountProfile,
  accountSettings,
  updateAccountProfile,
  updateAccountSettings,
} from '../../application/account'
import type { Env } from '../../config/env'
import type { AccountId } from '../../domain/core/account'
import { problem } from '../problem'
import { fieldIssues, psnSchema, settingsSchema } from '../schemas'

type MakeDeps = (bindings: Env['Bindings']) => Deps

function accountOf(c: Context<Env>): AccountId | null {
  return c.get('account')?.id ?? null
}

function emailOf(c: Context<Env>): string {
  return c.get('account')?.email ?? ''
}

async function bodyOf(c: Context<Env>): Promise<{ ok: true; value: unknown } | { ok: false }> {
  try {
    return { ok: true, value: await c.req.json() }
  } catch {
    return { ok: false }
  }
}

/** The signed-in account: its email, its PSN ID, and the preferences that follow it. */
export function meRoutes(makeDeps: MakeDeps): Hono<Env> {
  const app = new Hono<Env>()

  app.get('/', async (c) => {
    const account = accountOf(c)
    if (account === null) return problem({ code: 'unauthorized' })

    const profile = await accountProfile(makeDeps(c.env), account)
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

    const result = await updateAccountProfile(makeDeps(c.env), { accountId: account, psn: parsed.data.psn })
    if (!result.ok) return problem(result.error)

    c.header('Cache-Control', 'no-store')
    return c.json({ id: account, email: emailOf(c), psn: result.value.psn })
  })

  app.get('/settings', async (c) => {
    const account = accountOf(c)
    if (account === null) return problem({ code: 'unauthorized' })

    c.header('Cache-Control', 'no-store')
    return c.json({ settings: await accountSettings(makeDeps(c.env), account) })
  })

  app.put('/settings', async (c) => {
    const account = accountOf(c)
    if (account === null) return problem({ code: 'unauthorized' })

    const body = await bodyOf(c)
    if (!body.ok) return problem({ code: 'invalid_request', fields: [{ field: 'body', code: 'invalid_json' }] })

    const parsed = settingsSchema.safeParse(body.value)
    if (!parsed.success) return problem({ code: 'invalid_request', fields: fieldIssues(parsed.error) })

    const result = await updateAccountSettings(makeDeps(c.env), {
      accountId: account,
      settings: parsed.data.settings,
    })
    if (!result.ok) return problem(result.error)

    c.header('Cache-Control', 'no-store')
    return c.json({ settings: result.value })
  })

  return app
}
