import { Hono, type Context } from 'hono'
import type { Deps } from '../../application/ports'
import { createLap } from '../../application/create-lap'
import { getLap, getLapTelemetry } from '../../application/get-lap'
import { publishLap } from '../../application/publish-lap'
import { storeTelemetry } from '../../application/store-telemetry'
import { unpublishLap } from '../../application/unpublish-lap'
import type { Env } from '../../config/env'
import type { AccountId } from '../../domain/core/account'
import { lapDto } from '../dto'
import { problem } from '../problem'
import { draftSchema, fieldIssues, publishSchema } from '../schemas'

type MakeDeps = (bindings: Env['Bindings']) => Deps

function accountOf(c: Context<Env>): AccountId | null {
  return c.get('account')?.id ?? null
}

async function bodyOf(c: Context<Env>): Promise<{ ok: true; value: unknown } | { ok: false }> {
  try {
    return { ok: true, value: await c.req.json() }
  } catch {
    return { ok: false }
  }
}

function tick(c: Context<Env>, name: string): number | null {
  const raw = c.req.query(name)
  if (raw === undefined) return 0
  const value = Number(raw)
  return Number.isSafeInteger(value) && value >= 0 ? value : null
}

export function lapRoutes(makeDeps: MakeDeps): Hono<Env> {
  const app = new Hono<Env>()

  app.post('/', async (c) => {
    const account = accountOf(c)
    if (account === null) return problem({ code: 'unauthorized' })

    const body = await bodyOf(c)
    if (!body.ok) return problem({ code: 'invalid_request', fields: [{ field: 'body', code: 'invalid_json' }] })

    const parsed = draftSchema.safeParse(body.value)
    if (!parsed.success) return problem({ code: 'invalid_request', fields: fieldIssues(parsed.error) })

    const result = await createLap(makeDeps(c.env), { accountId: account, input: parsed.data })
    if (!result.ok) return problem(result.error)
    return c.json({ id: result.value.id }, 201)
  })

  app.put('/:id/telemetry', async (c) => {
    const account = accountOf(c)
    if (account === null) return problem({ code: 'unauthorized' })

    const start = tick(c, 'startTickNanos')
    const end = tick(c, 'endTickNanos')
    if (start === null || end === null || end < start) {
      return problem({ code: 'invalid_request', fields: [{ field: 'startTickNanos', code: 'invalid' }] })
    }

    const bytes = new Uint8Array(await c.req.arrayBuffer())
    if (bytes.byteLength === 0) {
      return problem({ code: 'invalid_request', fields: [{ field: 'body', code: 'empty' }] })
    }

    const result = await storeTelemetry(makeDeps(c.env), {
      accountId: account,
      lapId: c.req.param('id'),
      bytes,
      startTickNanos: start,
      endTickNanos: end,
    })
    if (!result.ok) return problem(result.error)

    return c.json({
      check: result.value.check,
      spanMs: result.value.lap.spanMs,
      sampleCount: result.value.lap.telemetry?.sampleCount ?? 0,
    })
  })

  app.post('/:id/publish', async (c) => {
    const account = accountOf(c)
    if (account === null) return problem({ code: 'unauthorized' })

    const body = await bodyOf(c)
    if (!body.ok) return problem({ code: 'invalid_request', fields: [{ field: 'body', code: 'invalid_json' }] })

    const parsed = publishSchema.safeParse(body.value)
    if (!parsed.success) return problem({ code: 'invalid_request', fields: fieldIssues(parsed.error) })

    const result = await publishLap(makeDeps(c.env), {
      accountId: account,
      lapId: c.req.param('id'),
      visibility: parsed.data.visibility,
    })
    if (!result.ok) return problem(result.error)
    return c.json(lapDto(result.value))
  })

  app.get('/:id', async (c) => {
    const account = accountOf(c)
    if (account === null) return problem({ code: 'unauthorized' })

    const result = await getLap(makeDeps(c.env), { viewerId: account, lapId: c.req.param('id') })
    if (!result.ok) return problem(result.error)
    return c.json(lapDto(result.value))
  })

  app.get('/:id/telemetry', async (c) => {
    const account = accountOf(c)
    if (account === null) return problem({ code: 'unauthorized' })

    const result = await getLapTelemetry(makeDeps(c.env), { viewerId: account, lapId: c.req.param('id') })
    if (!result.ok) return problem(result.error)

    return new Response(result.value.bytes, {
      headers: {
        'Content-Type': 'application/octet-stream',
        'Cache-Control': 'private, max-age=31536000, immutable',
        ETag: `"${result.value.sha256}"`,
      },
    })
  })

  app.delete('/:id', async (c) => {
    const account = accountOf(c)
    if (account === null) return problem({ code: 'unauthorized' })

    const result = await unpublishLap(makeDeps(c.env), { accountId: account, lapId: c.req.param('id') })
    if (!result.ok) return problem(result.error)
    return c.body(null, 204)
  })

  return app
}
