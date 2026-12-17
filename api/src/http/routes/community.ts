import { Hono } from 'hono'
import { browseCommunity } from '../../application/browse-community'
import type { RequestServices } from '../../application/ports'
import type { Env } from '../../config/env'
import { BOARD_KINDS, type BoardCursor, type BoardKind, type BoardSort } from '../../domain/community/board'
import { boardLapDto } from '../dto'
import { problem } from '../problem'

type MakeDeps = (bindings: Env['Bindings']) => RequestServices

const ID = /^[A-Za-z0-9_-]{1,64}$/

function sortOf(raw: string | undefined): BoardSort | null {
  if (raw === undefined || raw === 'fastest') return 'fastest'
  return raw === 'newest' ? 'newest' : null
}

function kindOf(raw: string | undefined): BoardKind | null | undefined {
  if (raw === undefined || raw === '') return null
  return (BOARD_KINDS as readonly string[]).includes(raw) ? (raw as BoardKind) : undefined
}

function textOf(raw: string | undefined): string | null {
  const value = raw?.trim() ?? ''
  return value === '' ? null : value.slice(0, 128)
}

function limitOf(raw: string | undefined): number | undefined | null {
  if (raw === undefined || raw === '') return undefined
  const value = Number(raw)
  return Number.isSafeInteger(value) && value >= 1 && value <= 50 ? value : null
}

function cursorOf(raw: string | undefined, sort: BoardSort): BoardCursor | null | undefined {
  if (raw === undefined || raw === '') return null
  const parts = raw.split('~')
  if (parts.length !== 3) return undefined
  const [cursorSort, key, id] = parts
  if (cursorSort !== sort || key === undefined || key === '' || id === undefined || !ID.test(id)) {
    return undefined
  }
  return { sort, key, id }
}

export function communityRoutes(makeDeps: MakeDeps): Hono<Env> {
  const app = new Hono<Env>()

  app.get('/laps', async (c) => {
    const account = c.get('account')?.id ?? null
    if (account === null) return problem({ code: 'unauthorized' })

    const sort = sortOf(c.req.query('sort'))
    if (sort === null) return problem({ code: 'invalid_request', fields: [{ field: 'sort', code: 'invalid' }] })

    const kind = kindOf(c.req.query('kind'))
    if (kind === undefined) {
      return problem({ code: 'invalid_request', fields: [{ field: 'kind', code: 'invalid' }] })
    }

    const after = cursorOf(c.req.query('cursor'), sort)
    if (after === undefined) {
      return problem({ code: 'invalid_request', fields: [{ field: 'cursor', code: 'invalid' }] })
    }

    const limit = limitOf(c.req.query('limit'))
    if (limit === null) {
      return problem({ code: 'invalid_request', fields: [{ field: 'limit', code: 'invalid' }] })
    }

    const page = await browseCommunity(makeDeps(c.env), {
      accountId: account,
      q: c.req.query('q') ?? '',
      kind,
      trackId: textOf(c.req.query('track')),
      carName: textOf(c.req.query('car')),
      sort,
      after,
      limit,
    })

    c.header('Cache-Control', 'no-store')
    return c.json({
      laps: page.rows.map(boardLapDto),
      next: page.next === null ? null : `${page.next.sort}~${page.next.key}~${page.next.id}`,
    })
  })

  return app
}
